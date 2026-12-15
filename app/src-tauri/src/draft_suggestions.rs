//! Stage 6 suggestion picker workflow seam (ticket 15).
//!
//! Runs `suggest.py` + `history.py` for the facts a Draft Request leaves
//! undetermined (typed context is redacted locally first through
//! `redact_field.py`; scripts read only the Safe Zone Answer Bank), returns up
//! to five Suggestions with provenance plus the one-line "Previous with this
//! recipient" history summary, and applies accepted/custom answers:
//! custom text goes through `suggestion_answers.py` for local redaction +
//! sensitivity classification (LOW stays Safe Zone, MASKED real values go only
//! to Private Zone facts, NEVER STORE is rejected and never persisted), then
//! the normalized answers are stored in `feedback/pending.json`.
//!
//! The App is the privacy boundary: MASKED suggestions are accepted only as
//! placeholders, cross-recipient MASKED answers are refused, and no Private
//! Zone real value ever enters prompts, pending.json, or Safe Zone files.

use std::ffi::OsString;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::answer_bank::{
    AnswerSuggestionView, SuggestionChangeView, SuggestionValueView, topic_label,
};
use crate::draft::{AcceptedSuggestion, PENDING_REL, PRIVATE_DRAFTS_REL};
use crate::pipeline::{self, PipelinePaths, RunError, ScriptRunOutput, VENDOR_HINT};

pub const MAX_SUGGESTIONS: usize = 5;
pub const MAX_SELECTED_ANSWERS: usize = 20;
pub const MAX_CUSTOM_ANSWERS: usize = 10;
pub const MAX_CUSTOM_ANSWER_CHARS: usize = 1000;
pub const MAX_TOPIC_CHARS: usize = 60;
pub const MAX_ANSWER_VALUE_CHARS: usize = 2000;
pub const SUGGEST_TIMEOUT: Duration = Duration::from_secs(120);
pub const ANSWERS_TIMEOUT: Duration = Duration::from_secs(120);
const MAX_CONTEXT_CHARS: usize = 20_000;
const MAX_RECIPIENT_CHARS: usize = 120;

static SUGGESTION_COUNTER: AtomicU64 = AtomicU64::new(0);

// ---------------------------------------------------------------------------
// Errors / outcomes
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DraftSuggestionErrorCode {
    MissingBundle,
    WorkspaceMissing,
    InvalidRequest,
    RedactionFailed,
    AuditHits,
    AnswerBankMissing,
    Timeout,
    MalformedOutput,
    InvocationFailed,
    StoreFailed,
}

impl DraftSuggestionErrorCode {
    fn parse(raw: &str) -> Self {
        match raw {
            "workspace_missing" => Self::WorkspaceMissing,
            "audit_hits" => Self::AuditHits,
            "answer_bank_missing" => Self::AnswerBankMissing,
            "timeout" => Self::Timeout,
            "malformed_output" => Self::MalformedOutput,
            "missing_bundle" => Self::MissingBundle,
            "write_failed" | "store_failed" => Self::StoreFailed,
            "invalid_language" | "invalid_recipient" | "invalid_query" | "invalid_k"
            | "invalid_payload" => Self::InvalidRequest,
            _ => Self::RedactionFailed,
        }
    }

    pub fn presentation(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::MissingBundle => (
                "Bundled Python pipeline is missing",
                "The bundled Python interpreter, required wheels, or pipeline scripts are missing, so suggestions cannot run.",
                VENDOR_HINT,
            ),
            Self::WorkspaceMissing => (
                "Workspace not ready",
                "Finish Workspace setup before loading suggestions.",
                "Complete the Workspace setup steps, then open Draft again.",
            ),
            Self::InvalidRequest => (
                "Draft Request is incomplete",
                "Fill in language, recipient/relationship, and context before loading suggestions or applying answers.",
                "Check the highlighted field and try again.",
            ),
            Self::RedactionFailed => (
                "Local redaction could not run",
                "The typed context or custom answer could not be redacted locally. Nothing raw was sent or stored.",
                "Open Diagnostics to verify the bundled pipeline, then try again.",
            ),
            Self::AuditHits => (
                "Redaction audit found residual private data",
                "Local redaction left private values in the suggestion text, so nothing raw was stored or shown.",
                "Review your private name map and placeholder settings, then try again.",
            ),
            Self::AnswerBankMissing => (
                "No Answer Bank entries yet",
                "Extract the Answer Bank on the Answer bank screen to see suggestions.",
                "Open Answer bank, choose Extract Answer Bank, then return to Draft.",
            ),
            Self::Timeout => (
                "Suggestions timed out",
                "A local pipeline step did not finish in time.",
                "Try again. If it keeps timing out, check Diagnostics.",
            ),
            Self::MalformedOutput => (
                "Unexpected suggestion output",
                "The pipeline returned output that could not be read. No raw private data was displayed.",
                "Run Diagnostics to verify the bundled pipeline, then try again.",
            ),
            Self::InvocationFailed => (
                "Suggestions could not run",
                "A pipeline step stopped before returning a usable result.",
                "Open Diagnostics to verify the bundled Python pipeline, then try again.",
            ),
            Self::StoreFailed => (
                "Suggestion answers could not be saved",
                "The answers could not be written to feedback/pending.json or private facts.",
                "Check that the Workspace folder is writable, then try again.",
            ),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DraftHistoryExchangeView {
    #[serde(default)]
    pub date: String,
    #[serde(default)]
    pub topic: String,
    #[serde(default)]
    pub answer_pattern: String,
    #[serde(default)]
    pub email_id: String,
    #[serde(default)]
    pub source_id: String,
    #[serde(default)]
    pub sensitivity: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DraftSuggestionsView {
    pub language: String,
    pub recipient: String,
    pub suggestions: Vec<AnswerSuggestionView>,
    pub history_line: Option<String>,
    pub history: Vec<DraftHistoryExchangeView>,
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "status",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum DraftSuggestionsOutcome {
    Suggested {
        view: DraftSuggestionsView,
    },
    Invalid {
        field: String,
        message: String,
    },
    Failure {
        code: DraftSuggestionErrorCode,
        title: String,
        message: String,
        hint: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct CustomSuggestionAnswer {
    #[serde(default)]
    pub topic: String,
    #[serde(default)]
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct SuggestionAnswersInput {
    pub language: String,
    pub recipient: String,
    #[serde(default)]
    pub selected: Vec<AcceptedSuggestion>,
    #[serde(default)]
    pub custom: Vec<CustomSuggestionAnswer>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct RejectedSuggestionAnswer {
    pub topic: String,
    pub reason: String,
}

/// Clean seam for ticket 20 (Answer Bank count/recency updates): one safe event
/// per accepted/custom answer; MASKED values are placeholders only.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct SuggestionLearningEvent {
    pub kind: String,
    pub entry_id: String,
    pub topic: String,
    pub sensitivity: String,
    pub value: Option<String>,
    pub source: String,
    pub recipient: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "status",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum SuggestionAnswersOutcome {
    Applied {
        accepted_suggestions: Vec<AcceptedSuggestion>,
        custom_answers: Vec<AcceptedSuggestion>,
        rejected: Vec<RejectedSuggestionAnswer>,
        events: Vec<SuggestionLearningEvent>,
        pending_path: String,
    },
    Invalid {
        field: String,
        message: String,
    },
    Failure {
        code: DraftSuggestionErrorCode,
        title: String,
        message: String,
        hint: String,
    },
}

pub fn failure(code: DraftSuggestionErrorCode) -> DraftSuggestionsOutcome {
    let (title, message, hint) = code.presentation();
    DraftSuggestionsOutcome::Failure {
        code,
        title: title.to_string(),
        message: message.to_string(),
        hint: hint.to_string(),
    }
}

pub fn failure_with_message(
    code: DraftSuggestionErrorCode,
    message: String,
) -> DraftSuggestionsOutcome {
    let (title, _default_message, hint) = code.presentation();
    DraftSuggestionsOutcome::Failure {
        code,
        title: title.to_string(),
        message,
        hint: hint.to_string(),
    }
}

pub fn unexpected_failure() -> DraftSuggestionsOutcome {
    failure_with_message(
        DraftSuggestionErrorCode::InvocationFailed,
        "The suggestion task did not complete.".to_string(),
    )
}

fn answers_failure(code: DraftSuggestionErrorCode) -> SuggestionAnswersOutcome {
    let (title, message, hint) = code.presentation();
    SuggestionAnswersOutcome::Failure {
        code,
        title: title.to_string(),
        message: message.to_string(),
        hint: hint.to_string(),
    }
}

pub fn answers_failure_with_message(
    code: DraftSuggestionErrorCode,
    message: String,
) -> SuggestionAnswersOutcome {
    let (title, _default_message, hint) = code.presentation();
    SuggestionAnswersOutcome::Failure {
        code,
        title: title.to_string(),
        message,
        hint: hint.to_string(),
    }
}

pub fn unexpected_answers_failure() -> SuggestionAnswersOutcome {
    answers_failure_with_message(
        DraftSuggestionErrorCode::InvocationFailed,
        "The suggestion answer task did not complete.".to_string(),
    )
}

fn invalid_suggestions(field: &str, message: impl Into<String>) -> DraftSuggestionsOutcome {
    DraftSuggestionsOutcome::Invalid {
        field: field.to_string(),
        message: message.into(),
    }
}

fn invalid_answers(field: &str, message: impl Into<String>) -> SuggestionAnswersOutcome {
    SuggestionAnswersOutcome::Invalid {
        field: field.to_string(),
        message: message.into(),
    }
}

// ---------------------------------------------------------------------------
// Small helpers
// ---------------------------------------------------------------------------

fn last_json_line(stdout: &str) -> Option<Value> {
    let line = stdout.lines().rev().find(|line| !line.trim().is_empty())?;
    serde_json::from_str(line).ok()
}

fn safe_failure_detail(output: &ScriptRunOutput) -> String {
    match output.safe_failure_line() {
        Some(line) => format!("The pipeline script stopped ({line})."),
        None => String::new(),
    }
}

fn validate_language(language: &str) -> Result<String, (&'static str, &'static str)> {
    let trimmed = language.trim().to_lowercase();
    if matches!(trimmed.as_str(), "en" | "ar" | "mixed") {
        Ok(trimmed)
    } else {
        Err((
            "language",
            "Choose a language: English (en), Arabic (ar), or Mixed.",
        ))
    }
}

fn validate_recipient(recipient: &str) -> Result<String, (&'static str, String)> {
    let trimmed = recipient.trim().to_string();
    if trimmed.is_empty() {
        return Err((
            "recipient",
            "Enter the recipient relationship or Recipient Alias.".to_string(),
        ));
    }
    if trimmed.chars().count() > MAX_RECIPIENT_CHARS
        || trimmed.chars().any(|ch| ch.is_control())
    {
        return Err((
            "recipient",
            format!(
                "Recipient/relationship must be at most {MAX_RECIPIENT_CHARS} characters with no control characters."
            ),
        ));
    }
    Ok(trimmed)
}

fn validate_context(context: &str) -> Result<String, (&'static str, String)> {
    let trimmed = context.trim().to_string();
    if trimmed.is_empty() {
        return Err((
            "context",
            "Describe what the email should say.".to_string(),
        ));
    }
    if trimmed.chars().count() > MAX_CONTEXT_CHARS {
        return Err((
            "context",
            format!("Context is too long (maximum {MAX_CONTEXT_CHARS} characters)."),
        ));
    }
    if trimmed.contains('\0') {
        return Err(("context", "Context contains a NUL character.".to_string()));
    }
    Ok(trimmed)
}

fn placeholder_spans(text: &str) -> Vec<(usize, usize)> {
    let bytes = text.as_bytes();
    let mut spans = Vec::new();
    let mut index = 0usize;
    while index < bytes.len() {
        let expected_close = match bytes[index] {
            b'<' => b'>',
            b'[' => b']',
            _ => {
                index += 1;
                continue;
            }
        };
        let Some(relative) = bytes[index + 1..].iter().position(|byte| *byte == expected_close)
        else {
            break;
        };
        let end = index + 1 + relative;
        let inner = &text[index + 1..end];
        let valid = !inner.is_empty()
            && inner
                .chars()
                .all(|ch| ch.is_ascii_uppercase() || ch.is_ascii_digit() || ch == '_')
            && inner
                .chars()
                .next()
                .map(|ch| ch.is_ascii_uppercase())
                .unwrap_or(false);
        if valid {
            spans.push((index, end + 1));
            index = end + 1;
        } else {
            index += 1;
        }
    }
    spans
}

fn is_placeholder_only(value: &str) -> bool {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return false;
    }
    let spans = placeholder_spans(trimmed);
    if spans.is_empty() {
        return false;
    }
    let mut rest = String::new();
    let mut cursor = 0usize;
    for (start, end) in spans {
        rest.push_str(&trimmed[cursor..start]);
        cursor = end;
    }
    rest.push_str(&trimmed[cursor..]);
    rest.trim().is_empty()
}

fn contains_placeholder(value: &str) -> bool {
    !placeholder_spans(value).is_empty()
}

fn clean_single_line(value: &str, max_chars: usize) -> String {
    let collapsed = value
        .replace(['\r', '\n', '\t'], " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if collapsed.chars().count() <= max_chars {
        collapsed
    } else {
        collapsed.chars().take(max_chars).collect()
    }
}

fn unique_run_id(prefix: &str) -> String {
    format!(
        "{prefix}-{}-{}",
        std::process::id(),
        SUGGESTION_COUNTER.fetch_add(1, Ordering::Relaxed)
    )
}

fn run_json_script(
    paths: &PipelinePaths,
    script: &Path,
    args: &[OsString],
    workspace: &Path,
    timeout: Duration,
    label: &str,
) -> Result<Value, (DraftSuggestionErrorCode, String)> {
    let output = match pipeline::run_pipeline_script(paths, script, args, workspace, timeout) {
        Ok(output) => output,
        Err(RunError::Timeout { seconds }) => {
            return Err((
                DraftSuggestionErrorCode::Timeout,
                format!("The {label} step did not finish within {seconds} seconds."),
            ));
        }
        Err(RunError::Invocation(_)) => {
            return Err((DraftSuggestionErrorCode::InvocationFailed, String::new()));
        }
        Err(RunError::Malformed(detail)) => {
            return Err((
                DraftSuggestionErrorCode::MalformedOutput,
                if detail.is_empty() {
                    "The pipeline script returned unexpected output.".to_string()
                } else {
                    detail
                },
            ));
        }
    };
    if output.timed_out {
        return Err((
            DraftSuggestionErrorCode::Timeout,
            format!(
                "The {label} step did not finish within {} seconds.",
                timeout.as_secs()
            ),
        ));
    }
    let parsed = match last_json_line(&output.stdout) {
        Some(value) => value,
        None => {
            let detail = safe_failure_detail(&output);
            return Err(if detail.is_empty() {
                (
                    DraftSuggestionErrorCode::MalformedOutput,
                    "The pipeline script returned no usable output.".to_string(),
                )
            } else {
                (DraftSuggestionErrorCode::InvocationFailed, detail)
            });
        }
    };
    let status = parsed.get("status").and_then(Value::as_str).unwrap_or("");
    if status == "error" {
        let code = parsed
            .get("code")
            .and_then(Value::as_str)
            .unwrap_or("invocation_failed");
        return Err((DraftSuggestionErrorCode::parse(code), String::new()));
    }
    if output.exit_code != Some(0) {
        let detail = safe_failure_detail(&output);
        return Err(if detail.is_empty() {
            (DraftSuggestionErrorCode::InvocationFailed, String::new())
        } else {
            (DraftSuggestionErrorCode::InvocationFailed, detail)
        });
    }
    if status != "ok" {
        return Err((DraftSuggestionErrorCode::MalformedOutput, String::new()));
    }
    Ok(parsed)
}

// ---------------------------------------------------------------------------
// Raw script shapes
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Deserialize, Default)]
struct RawSuggestionValue {
    #[serde(default)]
    value: String,
    #[serde(default)]
    count: u32,
    #[serde(default)]
    first_used: String,
    #[serde(default)]
    last_used: String,
    #[serde(default)]
    recipient_aliases: Vec<String>,
    #[serde(default)]
    recipient_categories: Vec<String>,
    #[serde(default)]
    source_ids: Vec<String>,
    #[serde(default)]
    used_with_recipient: bool,
    #[serde(default)]
    from_other_recipients: bool,
    #[serde(default)]
    outdated: bool,
    #[serde(default)]
    outdated_note: Option<String>,
    #[serde(default)]
    most_recent: bool,
}

#[derive(Debug, Clone, Deserialize, Default)]
struct RawChange {
    #[serde(default)]
    from: String,
    #[serde(default)]
    to: String,
    #[serde(default)]
    date: String,
}

#[derive(Debug, Clone, Deserialize, Default)]
struct RawSuggestion {
    #[serde(default)]
    entry_id: String,
    #[serde(default)]
    topic: String,
    #[serde(default)]
    lang: String,
    #[serde(default)]
    sensitivity: String,
    #[serde(default)]
    answer_pattern: String,
    #[serde(default)]
    source: String,
    #[serde(default)]
    label: String,
    #[serde(default)]
    from_other_recipients: bool,
    #[serde(default)]
    pattern_level: bool,
    #[serde(default)]
    times_used: u32,
    #[serde(default)]
    first_used: String,
    #[serde(default)]
    last_used: String,
    #[serde(default)]
    recipient_categories: Vec<String>,
    #[serde(default)]
    recipient_aliases: Vec<String>,
    #[serde(default)]
    source_ids: Vec<String>,
    #[serde(default)]
    outdated: bool,
    #[serde(default)]
    outdated_note: Option<String>,
    #[serde(default)]
    changed: bool,
    #[serde(default)]
    change: Option<RawChange>,
    #[serde(default)]
    change_note: Option<String>,
    #[serde(default)]
    values: Vec<RawSuggestionValue>,
    #[serde(default)]
    score: f64,
    #[serde(default)]
    rank_penalty: f64,
    #[serde(default)]
    rank_lowered: bool,
    #[serde(default)]
    rejection_count: u32,
}

#[derive(Debug, Clone, Deserialize, Default)]
struct RawSuggestionResult {
    #[serde(default)]
    status: String,
    #[serde(default)]
    suggestions: Vec<RawSuggestion>,
}

#[derive(Debug, Clone, Deserialize, Default)]
struct RawHistoryExchange {
    #[serde(default)]
    date: String,
    #[serde(default)]
    topic: String,
    #[serde(default)]
    answer_pattern: String,
    #[serde(default)]
    email_id: String,
    #[serde(default)]
    source_id: String,
    #[serde(default)]
    sensitivity: String,
}

#[derive(Debug, Clone, Deserialize, Default)]
struct RawHistoryResult {
    #[serde(default)]
    status: String,
    #[serde(default)]
    summary: String,
    #[serde(default)]
    count: u32,
    #[serde(default)]
    exchanges: Vec<RawHistoryExchange>,
}

fn to_answer_suggestion(raw: RawSuggestion) -> Option<AnswerSuggestionView> {
    let sensitivity = raw.sensitivity.trim().to_uppercase();
    if !matches!(sensitivity.as_str(), "LOW" | "MASKED") {
        return None;
    }
    if sensitivity == "MASKED" && raw.from_other_recipients {
        // Defense in depth: MASKED suggestions never cross Recipient Aliases.
        return None;
    }
    let mut values: Vec<SuggestionValueView> = Vec::new();
    for item in raw.values {
        let value = item.value.trim().to_string();
        if value.is_empty() {
            continue;
        }
        if sensitivity == "MASKED" {
            if !is_placeholder_only(&value) {
                continue;
            }
        }
        values.push(SuggestionValueView {
            value,
            count: item.count,
            first_used: item.first_used,
            last_used: item.last_used,
            recipient_aliases: item.recipient_aliases,
            recipient_categories: item.recipient_categories,
            source_ids: item.source_ids,
            used_with_recipient: item.used_with_recipient,
            from_other_recipients: item.from_other_recipients,
            outdated: item.outdated,
            outdated_note: item.outdated_note,
            most_recent: item.most_recent,
        });
    }
    if values.is_empty() {
        return None;
    }
    Some(AnswerSuggestionView {
        topic_label: topic_label(&raw.topic),
        entry_id: raw.entry_id,
        topic: raw.topic,
        lang: raw.lang,
        sensitivity,
        answer_pattern: raw.answer_pattern,
        source: raw.source,
        label: raw.label,
        from_other_recipients: raw.from_other_recipients,
        pattern_level: raw.pattern_level,
        times_used: raw.times_used,
        first_used: raw.first_used,
        last_used: raw.last_used,
        recipient_categories: raw.recipient_categories,
        recipient_aliases: raw.recipient_aliases,
        source_ids: raw.source_ids,
        outdated: raw.outdated,
        outdated_note: raw.outdated_note,
        changed: raw.changed,
        change: raw.change.map(|change| SuggestionChangeView {
            from: change.from,
            to: change.to,
            date: change.date,
        }),
        change_note: raw.change_note,
        values,
        score: raw.score,
        rank_penalty: raw.rank_penalty,
        rank_lowered: raw.rank_lowered,
        rejection_count: raw.rejection_count,
    })
}

// ---------------------------------------------------------------------------
// Local context redaction
// ---------------------------------------------------------------------------

fn redact_context_for_suggestions(
    paths: &PipelinePaths,
    workspace: &Path,
    raw_context: &str,
) -> Result<String, DraftSuggestionsOutcome> {
    let private_dir = workspace.join(PRIVATE_DRAFTS_REL);
    fs::create_dir_all(&private_dir).map_err(|_| {
        failure_with_message(
            DraftSuggestionErrorCode::StoreFailed,
            "The Private Zone drafts folder could not be created.".to_string(),
        )
    })?;
    let input_path = private_dir.join(format!("{}.input.json", unique_run_id("suggest")));
    let payload = json!({"text": raw_context});
    if fs::write(&input_path, serde_json::to_string(&payload).unwrap_or_default()).is_err() {
        return Err(failure_with_message(
            DraftSuggestionErrorCode::StoreFailed,
            "The typed context could not be prepared for local redaction.".to_string(),
        ));
    }
    let args: Vec<OsString> = vec![
        "--workspace".into(),
        workspace.as_os_str().to_os_string(),
        "--input-file".into(),
        input_path.as_os_str().to_os_string(),
    ];
    let output = pipeline::run_pipeline_script(
        paths,
        &paths.redact_field_script(),
        &args,
        workspace,
        SUGGEST_TIMEOUT,
    );
    let _ = fs::remove_file(&input_path);
    let output = match output {
        Ok(output) => output,
        Err(RunError::Timeout { seconds }) => {
            return Err(failure_with_message(
                DraftSuggestionErrorCode::Timeout,
                format!("Local context redaction did not finish within {seconds} seconds."),
            ));
        }
        Err(RunError::Invocation(_)) => {
            return Err(failure(DraftSuggestionErrorCode::InvocationFailed));
        }
        Err(RunError::Malformed(detail)) => {
            return Err(failure_with_message(
                DraftSuggestionErrorCode::MalformedOutput,
                if detail.is_empty() {
                    "The redaction script returned unexpected output.".to_string()
                } else {
                    detail
                },
            ));
        }
    };
    if output.timed_out {
        return Err(failure_with_message(
            DraftSuggestionErrorCode::Timeout,
            format!(
                "Local context redaction did not finish within {} seconds.",
                SUGGEST_TIMEOUT.as_secs()
            ),
        ));
    }
    let Some(parsed) = last_json_line(&output.stdout) else {
        return Err(failure(DraftSuggestionErrorCode::RedactionFailed));
    };
    let status = parsed.get("status").and_then(Value::as_str).unwrap_or("");
    if status == "error" {
        let code = parsed
            .get("code")
            .and_then(Value::as_str)
            .unwrap_or("redaction_failed");
        return Err(failure(DraftSuggestionErrorCode::parse(code)));
    }
    if status != "ok" || output.exit_code != Some(0) {
        return Err(failure(DraftSuggestionErrorCode::RedactionFailed));
    }
    let redacted = parsed
        .get("redacted")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    if redacted.trim().is_empty() {
        return Err(failure(DraftSuggestionErrorCode::RedactionFailed));
    }
    Ok(redacted)
}

// ---------------------------------------------------------------------------
// Suggestions preview workflow
// ---------------------------------------------------------------------------

fn parse_suggestions(payload: &Value) -> Result<Vec<AnswerSuggestionView>, DraftSuggestionsOutcome> {
    let raw = serde_json::from_value::<RawSuggestionResult>(payload.clone())
        .map_err(|_| failure(DraftSuggestionErrorCode::MalformedOutput))?;
    if raw.status != "ok" {
        return Err(failure(DraftSuggestionErrorCode::MalformedOutput));
    }
    let mut suggestions: Vec<AnswerSuggestionView> = raw
        .suggestions
        .into_iter()
        .filter_map(to_answer_suggestion)
        .collect();
    suggestions.truncate(MAX_SUGGESTIONS);
    Ok(suggestions)
}

fn parse_history(payload: &Value) -> (Option<String>, Vec<DraftHistoryExchangeView>) {
    let Ok(raw) = serde_json::from_value::<RawHistoryResult>(payload.clone()) else {
        return (None, Vec::new());
    };
    if raw.status != "ok" {
        return (None, Vec::new());
    }
    let exchanges: Vec<DraftHistoryExchangeView> = raw
        .exchanges
        .into_iter()
        .map(|item| DraftHistoryExchangeView {
            date: item.date,
            topic: item.topic,
            answer_pattern: item.answer_pattern,
            email_id: item.email_id,
            source_id: item.source_id,
            sensitivity: item.sensitivity,
        })
        .collect();
    let line = if raw.count > 0 && !raw.summary.trim().is_empty() {
        Some(raw.summary)
    } else {
        None
    };
    (line, exchanges)
}

/// Run `suggest.py` + `history.py` for the undetermined facts of a Draft
/// Request. The typed context is redacted locally before either script runs;
/// scripts read only the Safe Zone Answer Bank.
pub fn get_draft_suggestions(
    paths: &PipelinePaths,
    workspace: &Path,
    language: &str,
    recipient: &str,
    context: &str,
    now: &str,
) -> DraftSuggestionsOutcome {
    let language = match validate_language(language) {
        Ok(value) => value,
        Err((field, message)) => return invalid_suggestions(field, message),
    };
    let recipient = match validate_recipient(recipient) {
        Ok(value) => value,
        Err((field, message)) => return invalid_suggestions(field, message),
    };
    let context = match validate_context(context) {
        Ok(value) => value,
        Err((field, message)) => return invalid_suggestions(field, message),
    };
    if !workspace.is_dir() {
        return failure(DraftSuggestionErrorCode::WorkspaceMissing);
    }
    if let Err(missing) = pipeline::verify_bundle(paths) {
        return failure_with_message(DraftSuggestionErrorCode::MissingBundle, missing.message);
    }

    let redacted_context = match redact_context_for_suggestions(paths, workspace, &context) {
        Ok(value) => value,
        Err(outcome) => return outcome,
    };
    let query: String = redacted_context.chars().take(600).collect();

    let suggest_args: Vec<OsString> = vec![
        "--workspace".into(),
        workspace.as_os_str().to_os_string(),
        "--lang".into(),
        language.clone().into(),
        "--query".into(),
        query.into(),
        "--request".into(),
        redacted_context.into(),
        "--recipient".into(),
        recipient.clone().into(),
        "--k".into(),
        MAX_SUGGESTIONS.to_string().into(),
        "--now".into(),
        now.to_string().into(),
    ];
    let mut note: Option<String> = None;
    let suggestions = match run_json_script(
        paths,
        &paths.suggest_script(),
        &suggest_args,
        workspace,
        SUGGEST_TIMEOUT,
        "suggestion lookup",
    ) {
        Ok(payload) => match parse_suggestions(&payload) {
            Ok(suggestions) => suggestions,
            Err(outcome) => return outcome,
        },
        Err((DraftSuggestionErrorCode::InvocationFailed, detail)) => {
            return failure_with_message(DraftSuggestionErrorCode::InvocationFailed, detail);
        }
        Err((DraftSuggestionErrorCode::MalformedOutput, _)) => {
            return failure(DraftSuggestionErrorCode::MalformedOutput);
        }
        Err((DraftSuggestionErrorCode::Timeout, detail)) => {
            return failure_with_message(DraftSuggestionErrorCode::Timeout, detail);
        }
        Err((DraftSuggestionErrorCode::AnswerBankMissing, _)) => {
            // Answer Bank not extracted yet: suggestions are graceful empty.
            note = Some(
                "No Answer Bank entries are available yet; extract the Answer Bank on the Answer bank screen to see suggestions."
                    .to_string(),
            );
            Vec::new()
        }
        Err((code, detail)) => {
            return if detail.is_empty() {
                failure(code)
            } else {
                failure_with_message(code, detail)
            };
        }
    };

    let mut history_line: Option<String> = None;
    let mut history: Vec<DraftHistoryExchangeView> = Vec::new();
    if note.is_none() {
        let history_args: Vec<OsString> = vec![
            "--workspace".into(),
            workspace.as_os_str().to_os_string(),
            "--alias".into(),
            recipient.clone().into(),
            "--limit".into(),
            "5".into(),
            "--now".into(),
            now.to_string().into(),
        ];
        match run_json_script(
            paths,
            &paths.history_script(),
            &history_args,
            workspace,
            SUGGEST_TIMEOUT,
            "recipient history",
        ) {
            Ok(payload) => {
                let (line, exchanges) = parse_history(&payload);
                history_line = line;
                history = exchanges;
            }
            Err((DraftSuggestionErrorCode::Timeout, detail)) => {
                return failure_with_message(DraftSuggestionErrorCode::Timeout, detail);
            }
            Err((DraftSuggestionErrorCode::InvocationFailed, detail))
                if !detail.is_empty() =>
            {
                return failure_with_message(DraftSuggestionErrorCode::InvocationFailed, detail);
            }
            Err((DraftSuggestionErrorCode::MalformedOutput, _)) => {
                return failure(DraftSuggestionErrorCode::MalformedOutput);
            }
            Err(_) => {
                // Missing Answer Bank / unknown history alias: empty history.
            }
        }
    }

    DraftSuggestionsOutcome::Suggested {
        view: DraftSuggestionsView {
            language,
            recipient,
            suggestions,
            history_line,
            history,
            note,
        },
    }
}

// ---------------------------------------------------------------------------
// Apply accepted/custom answers workflow
// ---------------------------------------------------------------------------

fn normalize_selected(
    selected: &[AcceptedSuggestion],
) -> Result<Vec<AcceptedSuggestion>, SuggestionAnswersOutcome> {
    if selected.len() > MAX_SELECTED_ANSWERS {
        return Err(invalid_answers(
            "selected",
            format!("Select at most {MAX_SELECTED_ANSWERS} suggestions."),
        ));
    }
    let mut normalized: Vec<AcceptedSuggestion> = Vec::new();
    for item in selected {
        let value = item.value.trim().to_string();
        if value.is_empty() {
            continue;
        }
        if value.chars().count() > MAX_ANSWER_VALUE_CHARS || value.contains('\0') {
            return Err(invalid_answers(
                "selected",
                "A selected suggestion value is invalid.",
            ));
        }
        let mut sensitivity = item
            .sensitivity
            .clone()
            .unwrap_or_default()
            .trim()
            .to_uppercase();
        if sensitivity.is_empty() {
            sensitivity = "LOW".to_string();
        }
        if !matches!(sensitivity.as_str(), "LOW" | "MASKED") {
            return Err(invalid_answers(
                "selected",
                "Selected suggestions must be LOW or MASKED.",
            ));
        }
        let source = item
            .source
            .as_ref()
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty());
        if sensitivity == "MASKED" {
            if source.as_deref() == Some("other_recipients") {
                return Err(invalid_answers(
                    "selected",
                    "MASKED suggestions are only available for the same Recipient Alias.",
                ));
            }
            if !is_placeholder_only(&value) {
                return Err(invalid_answers(
                    "selected",
                    "MASKED suggestions can only be accepted as placeholders.",
                ));
            }
        }
        let entry_id = clean_single_line(&item.entry_id, 120);
        let topic = clean_single_line(&item.topic, MAX_TOPIC_CHARS);
        if normalized.iter().any(|existing| {
            existing.entry_id == entry_id
                && existing.value == value
                && existing.topic == topic
        }) {
            continue;
        }
        normalized.push(AcceptedSuggestion {
            entry_id,
            topic,
            value,
            source,
            sensitivity: Some(sensitivity),
        });
    }
    Ok(normalized)
}

struct CustomScriptOutcome {
    accepted: Vec<AcceptedSuggestion>,
    events: Vec<SuggestionLearningEvent>,
    rejected: Vec<RejectedSuggestionAnswer>,
}

fn run_custom_answers(
    paths: &PipelinePaths,
    workspace: &Path,
    language: &str,
    recipient: &str,
    custom: &[CustomSuggestionAnswer],
    now: &str,
) -> Result<CustomScriptOutcome, SuggestionAnswersOutcome> {
    if custom.len() > MAX_CUSTOM_ANSWERS {
        return Err(invalid_answers(
            "custom",
            format!("Add at most {MAX_CUSTOM_ANSWERS} custom answers."),
        ));
    }
    let mut script_answers: Vec<Value> = Vec::new();
    for item in custom {
        let text = item.text.trim().to_string();
        if text.is_empty() {
            return Err(invalid_answers("custom", "Enter a custom answer."));
        }
        if text.chars().count() > MAX_CUSTOM_ANSWER_CHARS || text.contains('\0') {
            return Err(invalid_answers(
                "custom",
                format!(
                    "A custom answer must be at most {MAX_CUSTOM_ANSWER_CHARS} characters with no control characters."
                ),
            ));
        }
        let topic = item.topic.trim().to_lowercase();
        if topic.chars().count() > MAX_TOPIC_CHARS || topic.chars().any(|ch| ch.is_control()) {
            return Err(invalid_answers(
                "custom",
                format!("Custom answer topic must be at most {MAX_TOPIC_CHARS} characters."),
            ));
        }
        script_answers.push(json!({"topic": topic, "text": text}));
    }
    let private_dir = workspace.join(PRIVATE_DRAFTS_REL);
    fs::create_dir_all(&private_dir).map_err(|_| {
        answers_failure_with_message(
            DraftSuggestionErrorCode::StoreFailed,
            "The Private Zone drafts folder could not be created.".to_string(),
        )
    })?;
    let input_path = private_dir.join(format!("{}.json", unique_run_id("suggestion-answers")));
    let payload = json!({
        "language": language,
        "recipient": recipient,
        "answers": script_answers,
    });
    if fs::write(&input_path, serde_json::to_string(&payload).unwrap_or_default()).is_err() {
        return Err(answers_failure(DraftSuggestionErrorCode::StoreFailed));
    }
    let args: Vec<OsString> = vec![
        "--workspace".into(),
        workspace.as_os_str().to_os_string(),
        "--input-file".into(),
        input_path.as_os_str().to_os_string(),
        "--now".into(),
        now.to_string().into(),
    ];
    let result = run_json_script(
        paths,
        &paths.suggestion_answers_script(),
        &args,
        workspace,
        ANSWERS_TIMEOUT,
        "custom answer classification",
    );
    let _ = fs::remove_file(&input_path);
    let payload = match result {
        Ok(payload) => payload,
        Err((code, detail)) => {
            return Err(if detail.is_empty() {
                answers_failure(code)
            } else {
                answers_failure_with_message(code, detail)
            });
        }
    };
    let failing = |code, message: String| -> SuggestionAnswersOutcome {
        answers_failure_with_message(code, message)
    };
    let answers = payload
        .get("answers")
        .and_then(Value::as_array)
        .cloned()
        .ok_or_else(|| failing(DraftSuggestionErrorCode::MalformedOutput, String::new()))?;
    let mut accepted = Vec::new();
    let mut events = Vec::new();
    let mut rejected = Vec::new();
    for item in answers {
        let status = item.get("status").and_then(Value::as_str).unwrap_or("");
        let topic = clean_single_line(
            item.get("topic").and_then(Value::as_str).unwrap_or(""),
            MAX_TOPIC_CHARS,
        );
        if status == "rejected" {
            rejected.push(RejectedSuggestionAnswer {
                topic,
                reason: item
                    .get("reason")
                    .and_then(Value::as_str)
                    .unwrap_or("rejected")
                    .to_string(),
            });
            continue;
        }
        if status != "accepted" {
            return Err(failing(DraftSuggestionErrorCode::MalformedOutput, String::new()));
        }
        let entry_id = item
            .get("entryId")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        let value = item
            .get("value")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        let sensitivity = item
            .get("sensitivity")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_uppercase();
        if entry_id.is_empty()
            || value.is_empty()
            || !matches!(sensitivity.as_str(), "LOW" | "MASKED")
        {
            return Err(failing(DraftSuggestionErrorCode::MalformedOutput, String::new()));
        }
        if sensitivity == "MASKED" && !contains_placeholder(&value) {
            return Err(failing(DraftSuggestionErrorCode::MalformedOutput, String::new()));
        }
        let accepted_item = AcceptedSuggestion {
            entry_id: entry_id.clone(),
            topic: topic.clone(),
            value: value.clone(),
            source: Some("custom".to_string()),
            sensitivity: Some(sensitivity.clone()),
        };
        accepted.push(accepted_item);
        events.push(SuggestionLearningEvent {
            kind: "custom_answer".to_string(),
            entry_id,
            topic,
            sensitivity,
            value: Some(value),
            source: "custom".to_string(),
            recipient: recipient.to_string(),
        });
    }
    Ok(CustomScriptOutcome {
        accepted,
        events,
        rejected,
    })
}

fn persist_pending_suggestions(
    workspace: &Path,
    language: &str,
    recipient: &str,
    now: &str,
    accepted: &[AcceptedSuggestion],
    custom_answers: &[AcceptedSuggestion],
    rejected: &[RejectedSuggestionAnswer],
    events: &[SuggestionLearningEvent],
) -> Result<(), ()> {
    let pending_path = workspace.join(PENDING_REL);
    if let Some(parent) = pending_path.parent() {
        fs::create_dir_all(parent).map_err(|_| ())?;
    }
    let payload = json!({
        "schema": 1,
        "mode": "suggestions",
        "updatedAt": now,
        "language": language,
        "recipient": recipient,
        "acceptedSuggestions": accepted,
        "customAnswers": custom_answers,
        "rejected": rejected,
        "events": events,
        "paths": {"pending": PENDING_REL},
    });
    let text = serde_json::to_string_pretty(&payload).map_err(|_| ())?;
    fs::write(&pending_path, format!("{text}\n")).map_err(|_| ())
}

/// Apply selected + custom picker answers: classify/redact custom answers,
/// normalize selected suggestions (MASKED placeholder-only), persist the
/// normalized values in `feedback/pending.json`, and return the accepted list
/// for the Draft Request.
pub fn apply_suggestion_answers(
    paths: &PipelinePaths,
    workspace: &Path,
    input: &SuggestionAnswersInput,
    now: &str,
) -> SuggestionAnswersOutcome {
    let language = match validate_language(&input.language) {
        Ok(value) => value,
        Err((field, message)) => return invalid_answers(field, message),
    };
    let recipient = match validate_recipient(&input.recipient) {
        Ok(value) => value,
        Err((field, message)) => return invalid_answers(field, message),
    };
    let selected = match normalize_selected(&input.selected) {
        Ok(value) => value,
        Err(outcome) => return outcome,
    };
    if input.custom.len() > MAX_CUSTOM_ANSWERS {
        return invalid_answers(
            "custom",
            format!("Add at most {MAX_CUSTOM_ANSWERS} custom answers."),
        );
    }
    if !workspace.is_dir() {
        return answers_failure(DraftSuggestionErrorCode::WorkspaceMissing);
    }
    if let Err(missing) = pipeline::verify_bundle(paths) {
        return answers_failure_with_message(DraftSuggestionErrorCode::MissingBundle, missing.message);
    }

    let custom_outcome = if input.custom.is_empty() {
        CustomScriptOutcome {
            accepted: Vec::new(),
            events: Vec::new(),
            rejected: Vec::new(),
        }
    } else {
        match run_custom_answers(paths, workspace, &language, &recipient, &input.custom, now) {
            Ok(outcome) => outcome,
            Err(outcome) => return outcome,
        }
    };

    let mut accepted_suggestions: Vec<AcceptedSuggestion> = Vec::new();
    let mut events: Vec<SuggestionLearningEvent> = Vec::new();
    for item in selected {
        let sensitivity = item
            .sensitivity
            .clone()
            .unwrap_or_else(|| "LOW".to_string());
        let source = item
            .source
            .clone()
            .unwrap_or_else(|| "same_recipient".to_string());
        events.push(SuggestionLearningEvent {
            kind: "suggestion_accepted".to_string(),
            entry_id: item.entry_id.clone(),
            topic: item.topic.clone(),
            sensitivity: sensitivity.clone(),
            value: Some(item.value.clone()),
            source,
            recipient: recipient.clone(),
        });
        accepted_suggestions.push(item);
    }
    let custom_answers = custom_outcome.accepted.clone();
    for item in custom_outcome.accepted {
        if !accepted_suggestions.iter().any(|existing| {
            existing.entry_id == item.entry_id && existing.value == item.value
        }) {
            accepted_suggestions.push(item);
        }
    }
    events.extend(custom_outcome.events);
    let rejected = custom_outcome.rejected;

    if let Err(()) = persist_pending_suggestions(
        workspace,
        &language,
        &recipient,
        now,
        &accepted_suggestions,
        &custom_answers,
        &rejected,
        &events,
    ) {
        return answers_failure(DraftSuggestionErrorCode::StoreFailed);
    }

    SuggestionAnswersOutcome::Applied {
        accepted_suggestions,
        custom_answers,
        rejected,
        events,
        pending_path: PENDING_REL.to_string(),
    }
}


