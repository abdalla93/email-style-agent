//! Free-model workflow seam: builds a writer-only invocation, runs it through
//! a `Composer`, parses OpenCode's JSON event stream, and maps failures to
//! distinct user-readable states.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::composer::{
    Composer, ComposerFailure, ComposerInvocation, FREE_MODEL_ID, ProviderErrorCode,
    ProviderFailure, WRITER_AGENT_ID,
};

/// Prompt used by Settings → "Test free model".
pub const FREE_MODEL_TEST_PROMPT: &str = "Reply with exactly: OK";

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TokenUsage {
    pub input: u64,
    pub output: u64,
    pub reasoning: u64,
    pub cache_read: u64,
    pub cache_write: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FreeModelSuccess {
    pub reply_text: String,
    pub cost_usd: f64,
    pub tokens: TokenUsage,
    pub model: String,
    pub agent: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum FreeModelErrorCode {
    OpencodeMissing,
    NotSignedIn,
    FreeLimit,
    MissingKey,
    AuthFailed,
    CreditsExhausted,
    RateLimited,
    ProviderTimeout,
    ProviderNetwork,
    CredentialStoreFailed,
    HttpError,
    MalformedOutput,
    EmptyOutput,
    InvocationFailed,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FreeModelFailure {
    pub code: FreeModelErrorCode,
    pub title: String,
    pub message: String,
    pub hint: Option<String>,
    pub can_switch_to_fallback: bool,
    #[serde(default)]
    pub can_switch_to_free: bool,
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum FreeModelTestOutcome {
    Success(FreeModelSuccess),
    Failure(FreeModelFailure),
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FreeModelProfile {
    pub id: String,
    pub display_name: String,
    pub provider: String,
    pub model: String,
    pub runtime: String,
    pub agent: String,
    pub price_note: String,
    pub context_note: String,
    pub summary: String,
    pub is_default: bool,
}

/// The default Provider profile shown in Settings: free OpenCode model through
/// the OpenCode CLI, using the stored OpenCode sign-in. No API key exists here.
pub fn free_model_profile() -> FreeModelProfile {
    FreeModelProfile {
        id: "opencode-free".to_string(),
        display_name: "OpenCode Free — DeepSeek V4.1 Flash".to_string(),
        provider: "OpenCode".to_string(),
        model: FREE_MODEL_ID.to_string(),
        runtime: "OpenCode CLI".to_string(),
        agent: WRITER_AGENT_ID.to_string(),
        price_note: "$0 while free (limited time)".to_string(),
        context_note: "200K context · zero-retention provider".to_string(),
        summary: "DeepSeek V4.1 Flash 1017 through the OpenCode CLI using your stored OpenCode sign-in. Writer-only with all tools denied. No API key needed.".to_string(),
        is_default: true,
    }
}

/// Run the free-model test workflow headlessly against any `Composer`.
pub fn run_free_model_test(composer: &dyn Composer, prompt: &str) -> FreeModelTestOutcome {
    let invocation = ComposerInvocation::writer_only(prompt);
    match composer.compose(&invocation) {
        Ok(raw) => evaluate_composer_output(&raw),
        Err(ComposerFailure::OpenCodeMissing) => opencode_missing_failure(),
        Err(ComposerFailure::SpawnFailed(detail)) => invocation_failed(Some(detail)),
        Err(ComposerFailure::Provider(failure)) => provider_failure_outcome(failure),
    }
}

/// Shared writer-only call seam used by every real workflow (Draft, Reply,
/// Analysis, Email Types). Returns the reply text or the full mapped failure.
pub fn run_writer_composer(
    composer: &dyn Composer,
    prompt: &str,
) -> Result<String, FreeModelFailure> {
    match run_free_model_test(composer, prompt) {
        FreeModelTestOutcome::Success(success) => Ok(success.reply_text),
        FreeModelTestOutcome::Failure(failure) => Err(failure),
    }
}

fn provider_failure_outcome(failure: ProviderFailure) -> FreeModelTestOutcome {
    let code = match failure.code {
        ProviderErrorCode::MissingKey => FreeModelErrorCode::MissingKey,
        ProviderErrorCode::AuthFailed => FreeModelErrorCode::AuthFailed,
        ProviderErrorCode::CreditsExhausted => FreeModelErrorCode::CreditsExhausted,
        ProviderErrorCode::RateLimited => FreeModelErrorCode::RateLimited,
        ProviderErrorCode::Timeout => FreeModelErrorCode::ProviderTimeout,
        ProviderErrorCode::Network => FreeModelErrorCode::ProviderNetwork,
        ProviderErrorCode::MalformedResponse => FreeModelErrorCode::MalformedOutput,
        ProviderErrorCode::EmptyOutput => FreeModelErrorCode::EmptyOutput,
        ProviderErrorCode::CredentialStoreFailed => FreeModelErrorCode::CredentialStoreFailed,
        ProviderErrorCode::HttpError => FreeModelErrorCode::HttpError,
        ProviderErrorCode::InvocationFailed => FreeModelErrorCode::InvocationFailed,
    };
    outcome(FreeModelFailure {
        code,
        title: failure.title,
        message: failure.message,
        hint: failure.hint,
        can_switch_to_fallback: false,
        can_switch_to_free: failure.can_switch_to_free,
        detail: failure.detail,
    })
}

/// Build a generic failure outcome for adapter-level errors (e.g. a cancelled
/// background task); keeps the command surface returning an outcome.
pub fn unexpected_failure(detail: impl Into<String>) -> FreeModelTestOutcome {
    invocation_failed(Some(detail.into()))
}

#[derive(Debug, Clone, Default)]
struct ParsedStream {
    texts: Vec<String>,
    cost_usd: Option<f64>,
    tokens: Option<TokenUsage>,
    error: Option<StreamError>,
    valid_events: usize,
    malformed: bool,
}

#[derive(Debug, Clone)]
struct StreamError {
    error_type: Option<String>,
    message: String,
    status: Option<u64>,
    body: Option<String>,
}

fn parse_stream(stdout: &str) -> ParsedStream {
    let mut parsed = ParsedStream::default();

    for line in stdout.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let value: Value = match serde_json::from_str(trimmed) {
            Ok(value) => value,
            Err(_) => {
                parsed.malformed = true;
                continue;
            }
        };
        let Some(object) = value.as_object() else {
            parsed.malformed = true;
            continue;
        };
        let Some(event_type) = object.get("type").and_then(Value::as_str) else {
            parsed.malformed = true;
            continue;
        };
        parsed.valid_events += 1;

        match event_type {
            "text" => {
                match object
                    .get("part")
                    .and_then(|part| part.get("text"))
                    .and_then(Value::as_str)
                {
                    Some(text) => parsed.texts.push(text.to_string()),
                    None => parsed.malformed = true,
                }
            }
            "step_finish" => match object.get("part").and_then(Value::as_object) {
                Some(part) => {
                    let cost = match part.get("cost") {
                        Some(value) => match value.as_f64() {
                            Some(cost) => cost,
                            None => {
                                parsed.malformed = true;
                                0.0
                            }
                        },
                        None => 0.0,
                    };
                    let tokens = match part.get("tokens") {
                        Some(value) => match parse_tokens(value) {
                            Some(tokens) => tokens,
                            None => {
                                parsed.malformed = true;
                                TokenUsage::default()
                            }
                        },
                        None => TokenUsage::default(),
                    };
                    parsed.cost_usd = Some(cost);
                    parsed.tokens = Some(tokens);
                }
                None => parsed.malformed = true,
            },
            "error" => match object.get("error").and_then(Value::as_object) {
                Some(error) => {
                    parsed.error = Some(StreamError {
                        error_type: error
                            .get("type")
                            .and_then(Value::as_str)
                            .map(str::to_string),
                        message: error
                            .get("message")
                            .and_then(Value::as_str)
                            .unwrap_or_default()
                            .to_string(),
                        status: error.get("status").and_then(Value::as_u64),
                        body: error
                            .get("response")
                            .and_then(|response| response.get("body"))
                            .and_then(Value::as_str)
                            .map(str::to_string),
                    });
                }
                None => parsed.malformed = true,
            },
            // step_start and any future non-error event types are ignored.
            _ => {}
        }
    }

    parsed
}

fn parse_tokens(value: &Value) -> Option<TokenUsage> {
    let tokens = value.as_object()?;
    let read = |key: &str| tokens.get(key).and_then(Value::as_u64).unwrap_or(0);
    let cache = tokens.get("cache").and_then(Value::as_object);
    let cache_read = cache
        .and_then(|cache| cache.get("read"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let cache_write = cache
        .and_then(|cache| cache.get("write"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    Some(TokenUsage {
        input: read("input"),
        output: read("output"),
        reasoning: read("reasoning"),
        cache_read,
        cache_write,
    })
}

fn evaluate_composer_output(raw: &crate::composer::RawComposerOutput) -> FreeModelTestOutcome {
    let parsed = parse_stream(&raw.stdout);

    if let Some(error) = &parsed.error {
        return map_stream_error(error);
    }

    if parsed.malformed {
        return malformed_output(clip_detail(&raw.stdout));
    }

    if parsed.valid_events == 0 {
        let combined = format!("{}\n{}", raw.stdout, raw.stderr);
        if let Some(mapped) = map_plain_text_error(&combined) {
            return mapped;
        }
        if raw.stdout.trim().is_empty() {
            if raw.exit_code.unwrap_or(0) != 0 && !raw.stderr.trim().is_empty() {
                return invocation_failed(clip_detail(&raw.stderr));
            }
            return empty_output(clip_detail(&raw.stderr));
        }
        return malformed_output(clip_detail(&raw.stdout));
    }

    let reply = parsed.texts.join("\n");
    if !reply.trim().is_empty() {
        return FreeModelTestOutcome::Success(FreeModelSuccess {
            reply_text: reply,
            cost_usd: parsed.cost_usd.unwrap_or(0.0),
            tokens: parsed.tokens.unwrap_or_default(),
            model: FREE_MODEL_ID.to_string(),
            agent: WRITER_AGENT_ID.to_string(),
        });
    }

    let combined = format!("{}\n{}", raw.stdout, raw.stderr);
    if let Some(mapped) = map_plain_text_error(&combined) {
        return mapped;
    }
    if raw.exit_code.unwrap_or(0) != 0 && !raw.stderr.trim().is_empty() {
        return invocation_failed(clip_detail(&raw.stderr));
    }
    empty_output(clip_detail(&raw.stderr))
}

fn map_stream_error(error: &StreamError) -> FreeModelTestOutcome {
    let error_type = error.error_type.as_deref();
    let combined = format!(
        "{} {} {}",
        error_type.unwrap_or_default(),
        error.message,
        error.body.as_deref().unwrap_or_default()
    )
    .to_lowercase();
    let detail = clip_detail(&error.message)
        .or_else(|| clip_detail(error.body.as_deref().unwrap_or_default()));

    if is_free_limit(&combined, error_type, error.status) {
        return free_limit_failure(detail);
    }
    if is_not_signed_in(&combined, error_type, error.status) {
        return not_signed_in_failure(detail);
    }
    invocation_failed(detail)
}

fn map_plain_text_error(text: &str) -> Option<FreeModelTestOutcome> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    let lower = trimmed.to_lowercase();
    if looks_free_limit(&lower) {
        return Some(free_limit_failure(clip_detail(trimmed)));
    }
    if looks_not_signed_in(&lower) {
        return Some(not_signed_in_failure(clip_detail(trimmed)));
    }
    None
}

fn is_free_limit(lower: &str, error_type: Option<&str>, status: Option<u64>) -> bool {
    matches!(
        error_type,
        Some("provider.free-limit") | Some("provider.rate-limit")
    ) || status == Some(429)
        || looks_free_limit(lower)
}

fn looks_free_limit(lower: &str) -> bool {
    lower.contains("provider.free-limit")
        || lower.contains("provider.rate-limit")
        || lower.contains("free usage limit")
        || lower.contains("freeusagelimiterror")
        || lower.contains("free-limit")
        || lower.contains("free limit")
        || lower.contains("rate limit")
        || lower.contains("too many requests")
        || lower.contains("http 429")
        || has_numeric_token(lower, "429")
}

fn is_not_signed_in(lower: &str, error_type: Option<&str>, status: Option<u64>) -> bool {
    error_type == Some("provider.auth") || status == Some(401) || looks_not_signed_in(lower)
}

fn looks_not_signed_in(lower: &str) -> bool {
    lower.contains("provider.auth")
        || lower.contains("not signed in")
        || lower.contains("not logged in")
        || lower.contains("unauthorized")
        || lower.contains("not authenticated")
        || lower.contains("authentication required")
        || lower.contains("provider authentication")
        || lower.contains("opencode auth login")
        || lower.contains("auth login")
        || lower.contains("no credentials")
        || lower.contains("missing api key")
        || lower.contains("no api key")
        || has_numeric_token(lower, "401")
}

fn has_numeric_token(text: &str, token: &str) -> bool {
    text.split(|c: char| !c.is_ascii_alphanumeric())
        .any(|part| part == token)
}

fn clip_detail(text: &str) -> Option<String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    const MAX_CHARS: usize = 400;
    let mut clipped: String = trimmed.chars().take(MAX_CHARS).collect();
    if trimmed.chars().count() > MAX_CHARS {
        clipped.push('…');
    }
    Some(clipped)
}

fn outcome(failure: FreeModelFailure) -> FreeModelTestOutcome {
    FreeModelTestOutcome::Failure(failure)
}

fn opencode_missing_failure() -> FreeModelTestOutcome {
    outcome(FreeModelFailure {
        code: FreeModelErrorCode::OpencodeMissing,
        title: "OpenCode CLI not found".to_string(),
        message: "The OpenCode CLI (`opencode`) was not found on PATH, so the free model test could not start.".to_string(),
        hint: Some("Install OpenCode v2.5.1 or newer and make sure `opencode` is on your PATH, then restart the App and try again.".to_string()),
        can_switch_to_fallback: false,
        can_switch_to_free: false,
        detail: None,
    })
}

fn not_signed_in_failure(detail: Option<String>) -> FreeModelTestOutcome {
    outcome(FreeModelFailure {
        code: FreeModelErrorCode::NotSignedIn,
        title: "Not signed in to OpenCode".to_string(),
        message: "OpenCode is installed, but it is not signed in to an OpenCode account."
            .to_string(),
        hint: Some(
            "Run `opencode auth login` in a terminal, finish signing in, then try the test again."
                .to_string(),
        ),
        can_switch_to_fallback: false,
        can_switch_to_free: false,
        detail,
    })
}

fn free_limit_failure(detail: Option<String>) -> FreeModelTestOutcome {
    outcome(FreeModelFailure {
        code: FreeModelErrorCode::FreeLimit,
        title: "Free usage limit reached".to_string(),
        message: "OpenCode's free model usage limit was reached (HTTP 429).".to_string(),
        hint: Some("Switch to the NVIDIA NIM fallback profile in Settings, or wait for the free limit to reset and try again.".to_string()),
        can_switch_to_fallback: true,
        can_switch_to_free: false,
        detail,
    })
}

fn malformed_output(detail: Option<String>) -> FreeModelTestOutcome {
    outcome(FreeModelFailure {
        code: FreeModelErrorCode::MalformedOutput,
        title: "Unexpected OpenCode output".to_string(),
        message: "OpenCode returned output that was not a valid JSON event stream, so the reply could not be read.".to_string(),
        hint: Some("Make sure OpenCode is v2.5.1 or newer (`opencode --version`), then try the test again.".to_string()),
        can_switch_to_fallback: false,
        can_switch_to_free: false,
        detail,
    })
}

fn empty_output(detail: Option<String>) -> FreeModelTestOutcome {
    outcome(FreeModelFailure {
        code: FreeModelErrorCode::EmptyOutput,
        title: "Empty reply from OpenCode".to_string(),
        message: "OpenCode finished without returning any reply text.".to_string(),
        hint: Some("Try the test again. If it keeps happening, run `opencode run --model opencode/deepseek-v4.1-flash-free \"Reply with exactly: OK\"` in a terminal to check the CLI.".to_string()),
        can_switch_to_fallback: false,
        can_switch_to_free: false,
        detail,
    })
}

fn invocation_failed(detail: Option<String>) -> FreeModelTestOutcome {
    outcome(FreeModelFailure {
        code: FreeModelErrorCode::InvocationFailed,
        title: "OpenCode test failed".to_string(),
        message: "OpenCode exited before returning a reply.".to_string(),
        hint: Some(
            "Check the OpenCode CLI in a terminal (`opencode --version`) and try the test again."
                .to_string(),
        ),
        can_switch_to_fallback: false,
        can_switch_to_free: false,
        detail,
    })
}
