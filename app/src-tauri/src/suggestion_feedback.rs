//! Stage 8 suggestion feedback workflow seam (ticket 20).
//!
//! Consumes the ticket 15 `SuggestionLearningEvent` seam (plus optional
//! accepted/custom/rejected/change inputs) and updates the Answer Bank through
//! `pipeline/scripts/suggestion_feedback.py`: accepted values raise count +
//! recency, custom answers are redacted/classified locally (LOW Safe Zone,
//! MASKED private facts only, NEVER STORE rejected), rejecting a topic 3+
//! times lowers its suggestion rank, and a newer value replacing an older one
//! records the change date. Every change snapshots `profile/` first and
//! appends `profile/CHANGELOG.md`; raw values never enter Safe Zone files.

use std::ffi::OsString;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::answer_bank::{AnswerBankSnapshot, get_answer_bank_snapshot};
use crate::draft::AcceptedSuggestion;
use crate::draft_suggestions::{
    CustomSuggestionAnswer, SuggestionLearningEvent,
};
use crate::pipeline::{self, PipelinePaths, RunError, ScriptRunOutput, VENDOR_HINT};

pub const SUGGESTION_FEEDBACK_TIMEOUT: Duration = Duration::from_secs(120);
pub const PRIVATE_LEARNING_REL: &str = "data/private/learning";
pub const MAX_SELECTED_ANSWERS: usize = 20;
pub const MAX_CUSTOM_ANSWERS: usize = 10;
pub const MAX_EVENTS: usize = 50;
pub const MAX_REJECTIONS: usize = 50;
pub const MAX_CHANGES: usize = 20;
pub const MAX_CUSTOM_ANSWER_CHARS: usize = 1000;
pub const MAX_TOPIC_CHARS: usize = 60;
pub const MAX_ANSWER_VALUE_CHARS: usize = 2000;
const MAX_RECIPIENT_CHARS: usize = 120;
const MAX_ENTRY_ID_CHARS: usize = 160;

static FEEDBACK_COUNTER: AtomicU64 = AtomicU64::new(0);

// ---------------------------------------------------------------------------
// Public types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct SuggestionRejectionInput {
    #[serde(default)]
    pub entry_id: String,
    #[serde(default)]
    pub topic: String,
    #[serde(default)]
    pub lang: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct SuggestionChangeInput {
    #[serde(default)]
    pub entry_id: String,
    #[serde(default)]
    pub topic: String,
    #[serde(default)]
    pub from: String,
    #[serde(default, alias = "to")]
    pub to_text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct SuggestionFeedbackInput {
    #[serde(default)]
    pub language: String,
    #[serde(default)]
    pub recipient: String,
    #[serde(default)]
    pub recipient_category: Option<String>,
    #[serde(default)]
    pub events: Vec<SuggestionLearningEvent>,
    #[serde(default, alias = "accepted")]
    pub selected: Vec<AcceptedSuggestion>,
    #[serde(default)]
    pub custom: Vec<CustomSuggestionAnswer>,
    #[serde(default, alias = "rejections")]
    pub rejected: Vec<SuggestionRejectionInput>,
    #[serde(default)]
    pub changes: Vec<SuggestionChangeInput>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SuggestionFeedbackCountsView {
    #[serde(default)]
    pub accepted: u32,
    #[serde(default)]
    pub custom: u32,
    #[serde(default)]
    pub changes: u32,
    #[serde(default)]
    pub total_accepted: u32,
    #[serde(default)]
    pub rejections: u32,
    #[serde(default)]
    pub never_store_rejected: u32,
    #[serde(default)]
    pub rejected_custom: u32,
    #[serde(default)]
    pub entries_updated: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SuggestionFeedbackValueView {
    #[serde(default)]
    pub entry_id: String,
    #[serde(default)]
    pub topic: String,
    #[serde(default)]
    pub lang: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub sensitivity: String,
    #[serde(default)]
    pub value: String,
    #[serde(default)]
    pub count: u32,
    #[serde(default)]
    pub last_used: String,
    #[serde(default)]
    pub change: Option<SuggestionFeedbackChangeView>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SuggestionFeedbackChangeView {
    #[serde(default)]
    pub entry_id: String,
    #[serde(default)]
    pub topic: String,
    #[serde(default)]
    pub from: String,
    #[serde(default)]
    pub to: String,
    #[serde(default)]
    pub date: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SuggestionFeedbackRejectionView {
    #[serde(default)]
    pub topic: String,
    #[serde(default)]
    pub lang: String,
    #[serde(default)]
    pub count: u32,
    #[serde(default)]
    pub last_rejected_at: String,
    #[serde(default)]
    pub rank_penalty: f64,
    #[serde(default)]
    pub rank_lowered: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SuggestionFeedbackRejectedCustomView {
    #[serde(default)]
    pub topic: String,
    #[serde(default)]
    pub reason: String,
    #[serde(default)]
    pub source: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SuggestionFeedbackResult {
    #[serde(default)]
    pub action: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub snapshot_path: String,
    #[serde(default)]
    pub changelog_path: String,
    #[serde(default)]
    pub feedback_path: String,
    #[serde(default)]
    pub language: String,
    #[serde(default)]
    pub recipient: String,
    #[serde(default)]
    pub counts: SuggestionFeedbackCountsView,
    #[serde(default)]
    pub accepted_values: Vec<SuggestionFeedbackValueView>,
    #[serde(default)]
    pub changes: Vec<SuggestionFeedbackChangeView>,
    #[serde(default)]
    pub rejections: Vec<SuggestionFeedbackRejectionView>,
    #[serde(default)]
    pub rejected_custom: Vec<SuggestionFeedbackRejectedCustomView>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SuggestionFeedbackErrorCode {
    MissingBundle,
    WorkspaceMissing,
    InvalidLanguage,
    InvalidRecipient,
    InvalidRequest,
    AnswerBankMissing,
    UnknownEntry,
    Timeout,
    MalformedOutput,
    InvocationFailed,
    StoreFailed,
}

impl SuggestionFeedbackErrorCode {
    fn parse(raw: &str) -> Self {
        match raw {
            "missing_bundle" => Self::MissingBundle,
            "workspace_missing" => Self::WorkspaceMissing,
            "invalid_language" => Self::InvalidLanguage,
            "invalid_recipient" => Self::InvalidRecipient,
            "answer_bank_missing" => Self::AnswerBankMissing,
            "unknown_entry" => Self::UnknownEntry,
            "write_failed" | "store_failed" => Self::StoreFailed,
            "invalid_payload" | "invalid_request" => Self::InvalidRequest,
            "timeout" => Self::Timeout,
            "malformed_output" => Self::MalformedOutput,
            _ => Self::InvocationFailed,
        }
    }

    pub fn presentation(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::MissingBundle => (
                "Bundled Python pipeline is missing",
                "The bundled Python interpreter, required wheels, or pipeline scripts are missing, so suggestion feedback cannot run.",
                VENDOR_HINT,
            ),
            Self::WorkspaceMissing => (
                "Workspace not ready",
                "Finish Workspace setup before recording suggestion feedback.",
                "Complete the Workspace setup steps, then open the feedback panel again.",
            ),
            Self::InvalidLanguage => (
                "Invalid language",
                "Choose English (en), Arabic (ar), or Mixed (mixed) for suggestion feedback.",
                "Pick a language from the list and try again.",
            ),
            Self::InvalidRecipient => (
                "Enter a Recipient Alias",
                "Suggestion feedback needs a Recipient Alias to apply the same-recipient MASKED rule.",
                "Enter the Recipient Alias from the recipients list and try again.",
            ),
            Self::InvalidRequest => (
                "Suggestion feedback request is incomplete",
                "Check the selected suggestions, custom answers, rejections, and changes, then try again.",
                "Reload the suggestions and choose valid feedback.",
            ),
            Self::AnswerBankMissing => (
                "No Answer Bank entries yet",
                "Extract the Answer Bank on the Answer bank screen before recording suggestion feedback.",
                "Open Answer bank, choose Extract Answer Bank, then try again.",
            ),
            Self::UnknownEntry => (
                "Answer Bank entry not found",
                "That Answer Bank entry id is not in the current bank.",
                "Reload the suggestions and try again.",
            ),
            Self::Timeout => (
                "Suggestion feedback timed out",
                "A local pipeline step did not finish in time.",
                "Try again. If it keeps timing out, check Diagnostics.",
            ),
            Self::MalformedOutput => (
                "Unexpected suggestion feedback output",
                "The pipeline returned suggestion feedback output that could not be read. No raw private data was displayed.",
                "Run Diagnostics to verify the bundled pipeline, then try again.",
            ),
            Self::InvocationFailed => (
                "Suggestion feedback could not run",
                "The pipeline stopped before returning a usable result.",
                "Open Diagnostics to verify the bundled Python pipeline, then try again.",
            ),
            Self::StoreFailed => (
                "Suggestion feedback could not be saved",
                "The Answer Bank, state, facts, snapshot, or CHANGELOG could not be written.",
                "Check that the Workspace folder is writable, then try again.",
            ),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "status",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum SuggestionFeedbackOutcome {
    Applied {
        result: SuggestionFeedbackResult,
        snapshot: AnswerBankSnapshot,
    },
    Invalid {
        field: String,
        message: String,
    },
    Failure {
        code: SuggestionFeedbackErrorCode,
        title: String,
        message: String,
        hint: String,
    },
}

fn failure(code: SuggestionFeedbackErrorCode) -> SuggestionFeedbackOutcome {
    let (title, message, hint) = code.presentation();
    SuggestionFeedbackOutcome::Failure {
        code,
        title: title.to_string(),
        message: message.to_string(),
        hint: hint.to_string(),
    }
}

fn failure_with_message(
    code: SuggestionFeedbackErrorCode,
    message: String,
) -> SuggestionFeedbackOutcome {
    let (title, _default_message, hint) = code.presentation();
    SuggestionFeedbackOutcome::Failure {
        code,
        title: title.to_string(),
        message,
        hint: hint.to_string(),
    }
}

pub fn unexpected_failure() -> SuggestionFeedbackOutcome {
    failure_with_message(
        SuggestionFeedbackErrorCode::InvocationFailed,
        "The suggestion feedback task did not complete.".to_string(),
    )
}

fn invalid(field: &str, message: impl Into<String>) -> SuggestionFeedbackOutcome {
    SuggestionFeedbackOutcome::Invalid {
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

fn validate_language(language: &str) -> Result<String, (String, String)> {
    let trimmed = language.trim().to_lowercase();
    if matches!(trimmed.as_str(), "en" | "ar" | "mixed") {
        Ok(trimmed)
    } else {
        Err((
            "language".to_string(),
            "Choose a language: English (en), Arabic (ar), or Mixed.".to_string(),
        ))
    }
}

fn validate_recipient(recipient: &str, required: bool) -> Result<String, (String, String)> {
    let trimmed = recipient.trim().to_string();
    if trimmed.is_empty() {
        if required {
            return Err((
                "recipient".to_string(),
                "Enter the recipient relationship or Recipient Alias.".to_string(),
            ));
        }
        return Ok(trimmed);
    }
    if trimmed.chars().count() > MAX_RECIPIENT_CHARS
        || trimmed.chars().any(|ch| ch.is_control())
    {
        return Err((
            "recipient".to_string(),
            format!(
                "Recipient/relationship must be at most {MAX_RECIPIENT_CHARS} characters with no control characters."
            ),
        ));
    }
    Ok(trimmed)
}

fn validate_short_field(
    value: &str,
    field: &str,
    max_chars: usize,
) -> Result<String, (String, String)> {
    let trimmed = value.trim().to_string();
    if trimmed.chars().count() > max_chars || trimmed.chars().any(|ch| ch.is_control()) {
        return Err((
            field.to_string(),
            format!("{field} must be at most {max_chars} characters with no control characters."),
        ));
    }
    Ok(trimmed)
}

fn normalize_events(
    events: &[SuggestionLearningEvent],
    selected: &[AcceptedSuggestion],
    recipient: &str,
) -> Result<Vec<Value>, SuggestionFeedbackOutcome> {
    let mut normalized: Vec<Value> = Vec::new();
    if events.len() > MAX_EVENTS {
        return Err(invalid(
            "events",
            format!("Provide at most {MAX_EVENTS} learning events."),
        ));
    }
    for event in events {
        let kind = event.kind.trim().to_lowercase();
        if !matches!(
            kind.as_str(),
            "suggestion_accepted" | "custom_answer" | "value_change"
        ) {
            return Err(invalid(
                "events",
                "Learning events must be suggestion_accepted, custom_answer, or value_change.",
            ));
        }
        let sensitivity = {
            let raw = event.sensitivity.trim().to_uppercase();
            if raw.is_empty() {
                "LOW".to_string()
            } else {
                raw
            }
        };
        if !matches!(sensitivity.as_str(), "LOW" | "MASKED") {
            return Err(invalid(
                "events",
                "Learning event sensitivity must be LOW or MASKED.",
            ));
        }
        let Some(value_raw) = event.value.as_deref() else {
            continue;
        };
        let value = value_raw.trim().to_string();
        if value.is_empty() {
            continue;
        }
        if value.chars().count() > MAX_ANSWER_VALUE_CHARS || value.contains('\0') {
            return Err(invalid(
                "events",
                "A learning event value is too long or contains a NUL character.",
            ));
        }
        if sensitivity == "MASKED" && !contains_placeholder(&value) {
            return Err(invalid(
                "events",
                "MASKED learning event values can only contain placeholders.",
            ));
        }
        let entry_id = validate_short_field(&event.entry_id, "events", MAX_ENTRY_ID_CHARS)
            .map_err(|(field, message)| invalid(&field, message))?;
        let topic = validate_short_field(&event.topic, "events", MAX_TOPIC_CHARS)
            .map_err(|(field, message)| invalid(&field, message))?;
        let event_recipient = {
            let raw = event.recipient.trim();
            if raw.is_empty() {
                recipient.to_string()
            } else {
                validate_recipient(raw, true).map_err(|(field, message)| invalid(&field, message))?
            }
        };
        if event_recipient.is_empty() && kind != "custom_answer" {
            return Err(invalid("recipient", "A recipient is required for feedback events."));
        }
        let source = if event.source.trim().is_empty() {
            "same_recipient".to_string()
        } else {
            clean_single_line(&event.source, 60)
        };
        normalized.push(json!({
            "kind": kind,
            "entryId": entry_id,
            "topic": topic,
            "sensitivity": sensitivity,
            "value": value,
            "source": source,
            "recipient": event_recipient,
        }));
    }
    if selected.len() > MAX_SELECTED_ANSWERS {
        return Err(invalid(
            "selected",
            format!("Select at most {MAX_SELECTED_ANSWERS} suggestions."),
        ));
    }
    for item in selected {
        let value = item.value.trim().to_string();
        if value.is_empty() {
            continue;
        }
        if value.chars().count() > MAX_ANSWER_VALUE_CHARS || value.contains('\0') {
            return Err(invalid(
                "selected",
                "A selected suggestion value is invalid.",
            ));
        }
        let sensitivity = {
            let raw = item
                .sensitivity
                .clone()
                .unwrap_or_default()
                .trim()
                .to_uppercase();
            if raw.is_empty() {
                "LOW".to_string()
            } else {
                raw
            }
        };
        if !matches!(sensitivity.as_str(), "LOW" | "MASKED") {
            return Err(invalid(
                "selected",
                "Selected suggestions must be LOW or MASKED.",
            ));
        }
        let source = item
            .source
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .unwrap_or("same_recipient")
            .to_string();
        if sensitivity == "MASKED" {
            if source == "other_recipients" {
                return Err(invalid(
                    "selected",
                    "MASKED suggestions are only available for the same Recipient Alias.",
                ));
            }
            if !is_placeholder_only(&value) {
                return Err(invalid(
                    "selected",
                    "MASKED suggestions can only be accepted as placeholders.",
                ));
            }
        }
        let entry_id = validate_short_field(&item.entry_id, "selected", MAX_ENTRY_ID_CHARS)
            .map_err(|(field, message)| invalid(&field, message))?;
        let topic = validate_short_field(&item.topic, "selected", MAX_TOPIC_CHARS)
            .map_err(|(field, message)| invalid(&field, message))?;
        let duplicate = normalized.iter().any(|existing| {
            existing.get("kind").and_then(Value::as_str) == Some("suggestion_accepted")
                && existing.get("entryId").and_then(Value::as_str) == Some(entry_id.as_str())
                && existing.get("value").and_then(Value::as_str) == Some(value.as_str())
                && existing.get("topic").and_then(Value::as_str) == Some(topic.as_str())
        });
        if duplicate {
            continue;
        }
        normalized.push(json!({
            "kind": "suggestion_accepted",
            "entryId": entry_id,
            "topic": topic,
            "sensitivity": sensitivity,
            "value": value,
            "source": source,
            "recipient": recipient,
        }));
    }
    Ok(normalized)
}

fn normalize_custom(custom: &[CustomSuggestionAnswer]) -> Result<Vec<Value>, SuggestionFeedbackOutcome> {
    if custom.len() > MAX_CUSTOM_ANSWERS {
        return Err(invalid(
            "custom",
            format!("Add at most {MAX_CUSTOM_ANSWERS} custom answers."),
        ));
    }
    let mut answers: Vec<Value> = Vec::new();
    for item in custom {
        let text = item.text.trim().to_string();
        if text.is_empty() {
            return Err(invalid("custom", "Enter a custom answer."));
        }
        if text.chars().count() > MAX_CUSTOM_ANSWER_CHARS || text.contains('\0') {
            return Err(invalid(
                "custom",
                format!(
                    "A custom answer must be at most {MAX_CUSTOM_ANSWER_CHARS} characters with no control characters."
                ),
            ));
        }
        let topic = item.topic.trim().to_lowercase();
        if topic.chars().count() > MAX_TOPIC_CHARS || topic.chars().any(|ch| ch.is_control()) {
            return Err(invalid(
                "custom",
                format!("Custom answer topic must be at most {MAX_TOPIC_CHARS} characters."),
            ));
        }
        answers.push(json!({"topic": topic, "text": text}));
    }
    Ok(answers)
}

fn normalize_rejections(
    rejected: &[SuggestionRejectionInput],
) -> Result<Vec<Value>, SuggestionFeedbackOutcome> {
    if rejected.len() > MAX_REJECTIONS {
        return Err(invalid(
            "rejected",
            format!("Provide at most {MAX_REJECTIONS} rejections."),
        ));
    }
    let mut items: Vec<Value> = Vec::new();
    for item in rejected {
        let entry_id = validate_short_field(&item.entry_id, "rejected", MAX_ENTRY_ID_CHARS)
            .map_err(|(field, message)| invalid(&field, message))?;
        let topic = validate_short_field(&item.topic, "rejected", MAX_TOPIC_CHARS)
            .map_err(|(field, message)| invalid(&field, message))?;
        if entry_id.is_empty() && topic.is_empty() {
            return Err(invalid(
                "rejected",
                "Each rejection needs a topic or Answer Bank entry id.",
            ));
        }
        let lang = match item.lang.as_deref().map(str::trim).filter(|v| !v.is_empty()) {
            Some(raw) => {
                let normalized = validate_language(raw).map_err(|(f, m)| invalid(&f, m))?;
                Some(normalized)
            }
            None => None,
        };
        items.push(json!({"entryId": entry_id, "topic": topic, "lang": lang}));
    }
    Ok(items)
}

fn normalize_changes(
    changes: &[SuggestionChangeInput],
) -> Result<Vec<Value>, SuggestionFeedbackOutcome> {
    if changes.len() > MAX_CHANGES {
        return Err(invalid(
            "changes",
            format!("Provide at most {MAX_CHANGES} value changes."),
        ));
    }
    let mut items: Vec<Value> = Vec::new();
    for item in changes {
        let entry_id = validate_short_field(&item.entry_id, "changes", MAX_ENTRY_ID_CHARS)
            .map_err(|(field, message)| invalid(&field, message))?;
        if entry_id.is_empty() {
            return Err(invalid(
                "changes",
                "A value change needs an Answer Bank entry id.",
            ));
        }
        let topic = validate_short_field(&item.topic, "changes", MAX_TOPIC_CHARS)
            .map_err(|(field, message)| invalid(&field, message))?;
        let from = item.from.trim().to_string();
        if from.chars().count() > MAX_ANSWER_VALUE_CHARS || from.contains('\0') {
            return Err(invalid("changes", "The previous value is invalid."));
        }
        let to_text = item.to_text.trim().to_string();
        if to_text.is_empty() {
            return Err(invalid("changes", "Enter the new value."));
        }
        if to_text.chars().count() > MAX_CUSTOM_ANSWER_CHARS || to_text.contains('\0') {
            return Err(invalid(
                "changes",
                format!(
                    "A new value must be at most {MAX_CUSTOM_ANSWER_CHARS} characters with no control characters."
                ),
            ));
        }
        items.push(json!({
            "entryId": entry_id,
            "topic": topic,
            "from": from,
            "toText": to_text,
        }));
    }
    Ok(items)
}

// ---------------------------------------------------------------------------
// Workflow entry point
// ---------------------------------------------------------------------------

/// Record suggestion feedback (accepted/custom/rejected/changed) against the
/// Answer Bank. Raw custom/change text is redacted/classified inside the
/// Python script; only safe JSON returns to the App.
pub fn record_suggestion_feedback(
    paths: &PipelinePaths,
    workspace: &Path,
    input: &SuggestionFeedbackInput,
    now: &str,
) -> SuggestionFeedbackOutcome {
    let language = match validate_language(&input.language) {
        Ok(value) => value,
        Err((field, message)) => return invalid(&field, message),
    };
    let needs_recipient = !input.selected.is_empty()
        || !input.custom.is_empty()
        || !input.changes.is_empty();
    let recipient = match validate_recipient(&input.recipient, needs_recipient) {
        Ok(value) => value,
        Err((field, message)) => return invalid(&field, message),
    };
    if needs_recipient && recipient.is_empty() {
        return invalid(
            "recipient",
            "Enter a Recipient Alias before recording suggestion feedback.",
        );
    }
    let recipient_category = input
        .recipient_category
        .as_deref()
        .map(|value| clean_single_line(value, 60))
        .filter(|value| !value.is_empty());
    let events = match normalize_events(&input.events, &input.selected, &recipient) {
        Ok(value) => value,
        Err(outcome) => return outcome,
    };
    let custom = match normalize_custom(&input.custom) {
        Ok(value) => value,
        Err(outcome) => return outcome,
    };
    let rejected = match normalize_rejections(&input.rejected) {
        Ok(value) => value,
        Err(outcome) => return outcome,
    };
    let changes = match normalize_changes(&input.changes) {
        Ok(value) => value,
        Err(outcome) => return outcome,
    };
    if events.is_empty() && custom.is_empty() && rejected.is_empty() && changes.is_empty() {
        return invalid(
            "feedback",
            "Choose at least one suggestion to accept, reject, or change.",
        );
    }
    if !workspace.is_dir() {
        return failure(SuggestionFeedbackErrorCode::WorkspaceMissing);
    }
    if let Err(missing) = pipeline::verify_bundle(paths) {
        return failure_with_message(SuggestionFeedbackErrorCode::MissingBundle, missing.message);
    }
    let private_dir = workspace.join(PRIVATE_LEARNING_REL);
    if fs::create_dir_all(&private_dir).is_err() {
        return failure(SuggestionFeedbackErrorCode::StoreFailed);
    }
    let input_path = private_dir.join(format!(
        "suggestion-feedback-{}-{}.json",
        std::process::id(),
        FEEDBACK_COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    let payload = json!({
        "language": language,
        "recipient": recipient,
        "recipientCategory": recipient_category,
        "events": events,
        "custom": custom,
        "rejected": rejected,
        "changes": changes,
    });
    if fs::write(
        &input_path,
        serde_json::to_string(&payload).unwrap_or_default(),
    )
    .is_err()
    {
        return failure_with_message(
            SuggestionFeedbackErrorCode::StoreFailed,
            "The suggestion feedback input could not be prepared in the Private Zone.".to_string(),
        );
    }
    let args: Vec<OsString> = vec![
        "--workspace".into(),
        workspace.as_os_str().to_os_string(),
        "--input-file".into(),
        input_path.as_os_str().to_os_string(),
        "--now".into(),
        now.into(),
    ];
    let script = paths.suggestion_feedback_script();
    let output = pipeline::run_pipeline_script(
        paths,
        &script,
        &args,
        workspace,
        SUGGESTION_FEEDBACK_TIMEOUT,
    );
    let _ = fs::remove_file(&input_path);
    let output = match output {
        Ok(output) => output,
        Err(RunError::Timeout { seconds }) => {
            return failure_with_message(
                SuggestionFeedbackErrorCode::Timeout,
                format!(
                    "The suggestion feedback step did not finish within {seconds} seconds."
                ),
            );
        }
        Err(RunError::Invocation(_)) => {
            return failure(SuggestionFeedbackErrorCode::InvocationFailed);
        }
        Err(RunError::Malformed(detail)) => {
            return failure_with_message(
                SuggestionFeedbackErrorCode::MalformedOutput,
                if detail.is_empty() {
                    "The pipeline script returned unexpected output.".to_string()
                } else {
                    detail
                },
            );
        }
    };
    if output.timed_out {
        return failure_with_message(
            SuggestionFeedbackErrorCode::Timeout,
            format!(
                "The suggestion feedback step did not finish within {} seconds.",
                SUGGESTION_FEEDBACK_TIMEOUT.as_secs()
            ),
        );
    }
    let Some(parsed) = last_json_line(&output.stdout) else {
        let detail = safe_failure_detail(&output);
        return if detail.is_empty() {
            failure(SuggestionFeedbackErrorCode::MalformedOutput)
        } else {
            failure_with_message(SuggestionFeedbackErrorCode::InvocationFailed, detail)
        };
    };
    let status = parsed.get("status").and_then(Value::as_str).unwrap_or("");
    if status == "error" {
        let code = parsed
            .get("code")
            .and_then(Value::as_str)
            .unwrap_or("invocation_failed");
        return failure(SuggestionFeedbackErrorCode::parse(code));
    }
    if output.exit_code != Some(0) {
        let detail = safe_failure_detail(&output);
        return if detail.is_empty() {
            failure(SuggestionFeedbackErrorCode::InvocationFailed)
        } else {
            failure_with_message(SuggestionFeedbackErrorCode::InvocationFailed, detail)
        };
    }
    if status != "ok" {
        return failure(SuggestionFeedbackErrorCode::MalformedOutput);
    }
    let Some(result_value) = parsed.get("result").cloned() else {
        return failure(SuggestionFeedbackErrorCode::MalformedOutput);
    };
    let result = match serde_json::from_value::<SuggestionFeedbackResult>(result_value) {
        Ok(result) => result,
        Err(_) => return failure(SuggestionFeedbackErrorCode::MalformedOutput),
    };
    let snapshot = get_answer_bank_snapshot(workspace);
    SuggestionFeedbackOutcome::Applied { result, snapshot }
}
