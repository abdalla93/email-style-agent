//! NVIDIA NIM fallback workflow seam.
//!
//! The fallback calls the OpenAI-compatible NVIDIA NIM endpoint directly over
//! HTTPS with the key read from Windows Credential Manager. It reuses the same
//! writer-only prompt path as the free OpenCode profile:
//! `ComposerInvocation::writer_only(prompt)` -> `prompt` + the deny-all writer
//! agent description. The HTTP transport and credential store are traits so
//! the whole workflow is tested headlessly without network or real secrets.

use std::fmt;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::composer::ComposerInvocation;
use crate::credential_store::{CREDENTIAL_STORAGE_LABEL, CredentialStore, NIM_CREDENTIAL_TARGET};
use crate::free_model::TokenUsage;

/// Direct OpenAI-compatible NVIDIA NIM chat completions endpoint.
pub const NIM_ENDPOINT_URL: &str = "https://integrate.api.nvidia.com/v1/chat/completions";

/// DeepSeek V4.1 Flash model on NVIDIA NIM.
pub const NIM_MODEL_ID: &str = "deepseek-ai/deepseek-v4.1-flash";

/// NVIDIA NIM API keys start with this prefix.
pub const NIM_KEY_PREFIX: &str = "nvapi-";

/// Per-request timeout for the fallback test call.
pub const NIM_REQUEST_TIMEOUT_MS: u64 = 60_000;

/// Max output tokens for the Settings test call.
pub const NIM_TEST_MAX_TOKENS: u32 = 512;

/// Max output tokens for real writer-only Composer calls (drafts, replies,
/// profiles, labels). The test call keeps the small cap above.
pub const NIM_COMPOSER_MAX_TOKENS: u32 = 4096;

/// Cost note shown in Settings: NIM reports token usage, not a per-call dollar cost.
pub const NIM_COST_NOTE: &str =
    "NVIDIA NIM free trial credits — no per-call dollar cost is reported.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpRequest {
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: String,
    pub timeout_ms: u64,
}

impl HttpRequest {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(header_name, _)| header_name.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpResponse {
    pub status: u16,
    pub body: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TransportError {
    Timeout,
    Network(String),
}

/// Mockable HTTP seam: one JSON POST over HTTPS.
pub trait HttpTransport {
    fn post_json(&self, request: &HttpRequest) -> Result<HttpResponse, TransportError>;
}

/// Real HTTPS transport backed by `ureq` (rustls).
#[derive(Debug, Default)]
pub struct UreqHttpTransport;

impl UreqHttpTransport {
    pub fn new() -> Self {
        Self
    }
}

impl HttpTransport for UreqHttpTransport {
    fn post_json(&self, request: &HttpRequest) -> Result<HttpResponse, TransportError> {
        let agent = ureq::AgentBuilder::new()
            .timeout(Duration::from_millis(request.timeout_ms))
            .build();
        let mut builder = agent.post(&request.url);
        for (name, value) in &request.headers {
            builder = builder.set(name, value);
        }
        match builder.send_string(&request.body) {
            Ok(response) => {
                let status = response.status();
                let body = response.into_string().map_err(|err| {
                    TransportError::Network(format!("could not read response: {err}"))
                })?;
                Ok(HttpResponse { status, body })
            }
            Err(ureq::Error::Status(status, response)) => Ok(HttpResponse {
                status,
                body: response.into_string().unwrap_or_default(),
            }),
            Err(ureq::Error::Transport(transport)) => {
                let message = transport.to_string();
                let lower = message.to_lowercase();
                if lower.contains("timed out") || lower.contains("timeout") {
                    Err(TransportError::Timeout)
                } else {
                    Err(TransportError::Network(message))
                }
            }
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum NimKeyErrorCode {
    InvalidFormat,
    CredentialStoreFailed,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct NimKeyError {
    pub code: NimKeyErrorCode,
    pub message: String,
}

impl fmt::Display for NimKeyError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for NimKeyError {}

impl NimKeyError {
    fn invalid(message: impl Into<String>) -> Self {
        Self {
            code: NimKeyErrorCode::InvalidFormat,
            message: message.into(),
        }
    }

    fn store(message: impl Into<String>) -> Self {
        Self {
            code: NimKeyErrorCode::CredentialStoreFailed,
            message: message.into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct NimKeyStatus {
    pub saved: bool,
    pub storage: String,
}

impl NimKeyStatus {
    fn from_store(credentials: &dyn CredentialStore) -> Self {
        Self {
            saved: nim_key_saved(credentials),
            storage: CREDENTIAL_STORAGE_LABEL.to_string(),
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum NimErrorCode {
    MissingKey,
    AuthFailed,
    CreditsExhausted,
    RateLimited,
    Timeout,
    Network,
    MalformedResponse,
    EmptyOutput,
    CredentialStoreFailed,
    HttpError,
    InvocationFailed,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct NimSuccess {
    pub reply_text: String,
    pub tokens: TokenUsage,
    pub cost_note: String,
    pub model: String,
    pub endpoint: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct NimFailure {
    pub code: NimErrorCode,
    pub title: String,
    pub message: String,
    pub hint: Option<String>,
    pub can_switch_to_free: bool,
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum NimTestOutcome {
    Success(NimSuccess),
    Failure(NimFailure),
}

/// Validate and normalize a pasted `nvapi-` key. Error messages never include
/// the pasted text.
pub fn validate_nim_key(key: &str) -> Result<String, NimKeyError> {
    let trimmed = key.trim();
    if trimmed.is_empty() {
        return Err(NimKeyError::invalid(
            "Paste your NVIDIA NIM API key (it starts with nvapi-).",
        ));
    }
    if !trimmed.starts_with(NIM_KEY_PREFIX) {
        return Err(NimKeyError::invalid(
            "NVIDIA NIM API keys start with nvapi-. Paste the full key and try again.",
        ));
    }
    let remainder = &trimmed[NIM_KEY_PREFIX.len()..];
    if remainder.len() < 4 {
        return Err(NimKeyError::invalid(
            "That does not look like a complete NVIDIA NIM API key (it should start with nvapi-).",
        ));
    }
    if trimmed
        .chars()
        .any(|ch| ch.is_whitespace() || ch.is_control())
    {
        return Err(NimKeyError::invalid(
            "The NVIDIA NIM API key contains spaces or line breaks. Paste only the nvapi- key.",
        ));
    }
    Ok(trimmed.to_string())
}

/// True when a non-empty key exists in the credential store.
pub fn nim_key_saved(credentials: &dyn CredentialStore) -> bool {
    credentials
        .load(NIM_CREDENTIAL_TARGET)
        .ok()
        .flatten()
        .map(|secret| !secret.trim().is_empty())
        .unwrap_or(false)
}

/// Save a pasted `nvapi-` key in the credential store. The returned status
/// carries only `saved` and the storage label, never the key.
pub fn save_nim_key(
    credentials: &dyn CredentialStore,
    key: &str,
) -> Result<NimKeyStatus, NimKeyError> {
    let normalized = validate_nim_key(key)?;
    credentials
        .save(NIM_CREDENTIAL_TARGET, &normalized)
        .map_err(|err| {
            NimKeyError::store(scrub_secret(
                &format!("Could not save the key: {err}"),
                &normalized,
            ))
        })?;
    Ok(NimKeyStatus::from_store(credentials))
}

/// Remove the saved key from the credential store.
pub fn clear_nim_key(credentials: &dyn CredentialStore) -> Result<NimKeyStatus, NimKeyError> {
    credentials
        .delete(NIM_CREDENTIAL_TARGET)
        .map_err(|err| NimKeyError::store(format!("Could not remove the key: {err}")))?;
    Ok(NimKeyStatus::from_store(credentials))
}

/// Build the OpenAI-compatible chat completions request for a writer-only
/// invocation with an explicit output-token cap. The API key travels only in
/// the Authorization header.
pub fn build_chat_request_with_max_tokens(
    invocation: &ComposerInvocation,
    api_key: &str,
    max_tokens: u32,
) -> HttpRequest {
    let body = json!({
        "model": NIM_MODEL_ID,
        "messages": [
            {"role": "system", "content": invocation.agent.description},
            {"role": "user", "content": invocation.prompt}
        ],
        "temperature": 0.2,
        "max_tokens": max_tokens,
        "stream": false
    });
    HttpRequest {
        url: NIM_ENDPOINT_URL.to_string(),
        headers: vec![
            ("Authorization".to_string(), format!("Bearer {api_key}")),
            ("Content-Type".to_string(), "application/json".to_string()),
            ("Accept".to_string(), "application/json".to_string()),
        ],
        body: serde_json::to_string(&body).expect("NIM request body is serializable"),
        timeout_ms: NIM_REQUEST_TIMEOUT_MS,
    }
}

/// Build the Settings/fallback test request (small output cap).
pub fn build_chat_request(invocation: &ComposerInvocation, api_key: &str) -> HttpRequest {
    build_chat_request_with_max_tokens(invocation, api_key, NIM_TEST_MAX_TOKENS)
}

/// Run the fallback test call headlessly against any transport + credential store.
pub fn run_nim_test_call(
    http: &dyn HttpTransport,
    credentials: &dyn CredentialStore,
    prompt: &str,
) -> NimTestOutcome {
    // Same writer-only invocation constructor the free OpenCode path uses.
    let invocation = ComposerInvocation::writer_only(prompt);
    run_nim_call(http, credentials, &invocation, NIM_TEST_MAX_TOKENS)
}

/// Run a real writer-only Composer call through NVIDIA NIM direct HTTP.
pub fn run_nim_completion(
    http: &dyn HttpTransport,
    credentials: &dyn CredentialStore,
    invocation: &ComposerInvocation,
) -> NimTestOutcome {
    run_nim_call(http, credentials, invocation, NIM_COMPOSER_MAX_TOKENS)
}

fn run_nim_call(
    http: &dyn HttpTransport,
    credentials: &dyn CredentialStore,
    invocation: &ComposerInvocation,
    max_tokens: u32,
) -> NimTestOutcome {
    let api_key = match credentials.load(NIM_CREDENTIAL_TARGET) {
        Ok(Some(secret)) if !secret.trim().is_empty() => secret,
        Ok(_) => return failure(missing_key_failure()),
        Err(err) => {
            return failure(NimFailure {
                code: NimErrorCode::CredentialStoreFailed,
                title: "Could not read the NVIDIA NIM key".to_string(),
                message: format!(
                    "Windows Credential Manager could not be read: {}",
                    clip_detail(&err.to_string()).unwrap_or_default()
                ),
                hint: Some(
                    "Paste your nvapi- key again in the NVIDIA NIM profile settings and save it."
                        .to_string(),
                ),
                can_switch_to_free: false,
                detail: None,
            });
        }
    };

    let request = build_chat_request_with_max_tokens(invocation, &api_key, max_tokens);
    match http.post_json(&request) {
        Ok(response) => evaluate_response(&response, &api_key),
        Err(TransportError::Timeout) => failure(NimFailure {
            code: NimErrorCode::Timeout,
            title: "NVIDIA NIM request timed out".to_string(),
            message: "NVIDIA NIM did not respond before the request timed out.".to_string(),
            hint: Some(
                "Check your internet connection and try again. The free built-in AI service is still available if NVIDIA NIM stays unreachable."
                    .to_string(),
            ),
            can_switch_to_free: false,
            detail: None,
        }),
        Err(TransportError::Network(detail)) => failure(NimFailure {
            code: NimErrorCode::Network,
            title: "Could not reach NVIDIA NIM".to_string(),
            message: "The network request to NVIDIA NIM failed before a response was received."
                .to_string(),
            hint: Some(
                "Check your internet connection and try again, or switch back to the free built-in AI service."
                    .to_string(),
            ),
            can_switch_to_free: false,
            detail: clip_detail(&scrub_secret(&detail, &api_key)),
        }),
    }
}

/// Generic failure for adapter/task errors (e.g. a cancelled blocking task).
pub fn unexpected_nim_failure(detail: impl Into<String>) -> NimTestOutcome {
    failure(NimFailure {
        code: NimErrorCode::InvocationFailed,
        title: "NVIDIA NIM test failed".to_string(),
        message: "The NVIDIA NIM test could not run.".to_string(),
        hint: Some("Try the test again from Settings.".to_string()),
        can_switch_to_free: false,
        detail: clip_detail(&detail.into()),
    })
}

fn evaluate_response(response: &HttpResponse, api_key: &str) -> NimTestOutcome {
    let detail = || clip_detail(&scrub_secret(&response.body, api_key));

    match response.status {
        200..=299 => evaluate_success_body(&response.body, api_key),
        401 => failure(NimFailure {
            code: NimErrorCode::AuthFailed,
            title: "NVIDIA NIM rejected the API key (401)".to_string(),
            message: "The saved NVIDIA NIM key was not accepted (HTTP 401 unauthorized)."
                .to_string(),
            hint: Some(
                "Replace the key in the NVIDIA NIM AI service settings with a valid nvapi- key, save it, and test again."
                    .to_string(),
            ),
            can_switch_to_free: false,
            detail: detail(),
        }),
        402 => failure(NimFailure {
            code: NimErrorCode::CreditsExhausted,
            title: "NVIDIA NIM credits exhausted (402)".to_string(),
            message: "NVIDIA NIM reported that the account has no credits left (HTTP 402 payment required)."
                .to_string(),
            hint: Some(
                "Switch to the free built-in AI service in Settings to keep drafting, or check your NVIDIA NIM trial credits."
                    .to_string(),
            ),
            can_switch_to_free: true,
            detail: detail(),
        }),
        429 => failure(NimFailure {
            code: NimErrorCode::RateLimited,
            title: "NVIDIA NIM rate limit reached (429)".to_string(),
            message: "NVIDIA NIM is rate limiting requests right now (HTTP 429 too many requests)."
                .to_string(),
            hint: Some(
                "Switch to the free built-in AI service in Settings, or wait a moment and test again (the NIM trial allows about 40 requests per minute)."
                    .to_string(),
            ),
            can_switch_to_free: true,
            detail: detail(),
        }),
        status => failure(NimFailure {
            code: NimErrorCode::HttpError,
            title: format!("NVIDIA NIM returned HTTP {status}"),
            message: format!("NVIDIA NIM responded with an unexpected HTTP {status} error."),
            hint: Some(
                "Try the test again. If it keeps failing, switch back to the free OpenCode profile while NVIDIA NIM recovers."
                    .to_string(),
            ),
            can_switch_to_free: false,
            detail: detail(),
        }),
    }
}

fn evaluate_success_body(body: &str, api_key: &str) -> NimTestOutcome {
    let scrubbed_body = scrub_secret(body, api_key);
    let parsed: Value = match serde_json::from_str(body) {
        Ok(value) => value,
        Err(_) => {
            return failure(NimFailure {
                code: NimErrorCode::MalformedResponse,
                title: "Unexpected NVIDIA NIM response".to_string(),
                message: "NVIDIA NIM returned a response that was not valid JSON, so the reply could not be read."
                    .to_string(),
                hint: Some("Try the test again. If it keeps happening, check that the endpoint and model are unchanged.".to_string()),
                can_switch_to_free: false,
                detail: clip_detail(&scrubbed_body),
            });
        }
    };

    let content = parsed
        .get("choices")
        .and_then(Value::as_array)
        .and_then(|choices| choices.first())
        .and_then(|choice| choice.get("message"))
        .and_then(|message| message.get("content"))
        .and_then(Value::as_str);

    let Some(content) = content else {
        return failure(NimFailure {
            code: NimErrorCode::MalformedResponse,
            title: "Unexpected NVIDIA NIM response".to_string(),
            message: "NVIDIA NIM returned JSON without a readable reply choice.".to_string(),
            hint: Some("Try the test again. If it keeps happening, check that the endpoint and model are unchanged.".to_string()),
            can_switch_to_free: false,
            detail: clip_detail(&scrubbed_body),
        });
    };

    if content.trim().is_empty() {
        return failure(NimFailure {
            code: NimErrorCode::EmptyOutput,
            title: "Empty reply from NVIDIA NIM".to_string(),
            message: "NVIDIA NIM finished without returning any reply text.".to_string(),
            hint: Some("Try the test again.".to_string()),
            can_switch_to_free: false,
            detail: None,
        });
    }

    let model = parsed
        .get("model")
        .and_then(Value::as_str)
        .filter(|model| !model.trim().is_empty())
        .unwrap_or(NIM_MODEL_ID)
        .to_string();

    NimTestOutcome::Success(NimSuccess {
        reply_text: content.to_string(),
        tokens: parse_usage(parsed.get("usage")),
        cost_note: NIM_COST_NOTE.to_string(),
        model,
        endpoint: NIM_ENDPOINT_URL.to_string(),
    })
}

fn parse_usage(usage: Option<&Value>) -> TokenUsage {
    let Some(usage) = usage.and_then(Value::as_object) else {
        return TokenUsage::default();
    };
    let count = |key: &str| usage.get(key).and_then(Value::as_u64).unwrap_or(0);
    let reasoning = usage
        .get("completion_tokens_details")
        .and_then(|details| details.get("reasoning_tokens"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let cache_read = usage
        .get("prompt_tokens_details")
        .and_then(|details| details.get("cached_tokens"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    TokenUsage {
        input: count("prompt_tokens"),
        output: count("completion_tokens"),
        reasoning,
        cache_read,
        cache_write: 0,
    }
}

fn missing_key_failure() -> NimFailure {
    NimFailure {
        code: NimErrorCode::MissingKey,
        title: "NVIDIA NIM key not saved".to_string(),
        message: "No NVIDIA NIM API key is stored in Windows Credential Manager yet.".to_string(),
        hint: Some(
            "Paste your nvapi- key in the NVIDIA NIM AI service settings, save it, and test again."
                .to_string(),
        ),
        can_switch_to_free: false,
        detail: None,
    }
}

fn failure(failure: NimFailure) -> NimTestOutcome {
    NimTestOutcome::Failure(failure)
}

/// Replace every occurrence of the secret in text surfaced to the UI or logs.
pub fn scrub_secret(text: &str, secret: &str) -> String {
    if secret.is_empty() {
        return text.to_string();
    }
    text.replace(secret, "[redacted]")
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
