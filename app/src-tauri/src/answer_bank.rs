//! Stage 4 Answer Bank + history + suggestion engine workflow seam (ticket 13).
//!
//! `answer_bank.py` extracts candidate answers/commitments from redacted Safe
//! Zone emails into `profile/answer_bank.jsonl` and
//! `profile/answer_bank_state.json`, assigns the fixed sensitivity policy
//! (LOW values in the Safe Zone; MASKED placeholders only with real values in
//! `data/private/facts.json` keyed by (entry id, recipient_alias); NEVER STORE
//! excluded), and migrates/removes facts when the user moves an entry between
//! LOW and MASKED. `suggest.py` returns up to five relevant same-language
//! entries with provenance and enforces the same-recipient MASKED,
//! cross-recipient LOW, outdated, and newest-first rules. This module reads
//! only Safe Zone files for snapshots and suggestions; Tauri commands in
//! `lib.rs` are thin wrappers.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::io::ErrorKind;
use std::path::Path;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::pipeline::{self, PipelinePaths, RunError, ScriptRunOutput, VENDOR_HINT};

pub const ANSWER_BANK_REL: &str = "profile/answer_bank.jsonl";
pub const ANSWER_BANK_STATE_REL: &str = "profile/answer_bank_state.json";
pub const ANSWER_BANK_TIMEOUT: Duration = Duration::from_secs(120);
pub const MAX_SUGGESTIONS: u32 = 5;

// ---------------------------------------------------------------------------
// Errors / outcome
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnswerBankErrorCode {
    MissingBundle,
    WorkspaceMissing,
    NoEmails,
    StateMissing,
    StateInvalid,
    UnknownEntry,
    InvalidSensitivity,
    InvalidLanguage,
    InvalidQuery,
    InvalidRecipient,
    InvalidK,
    Timeout,
    MalformedOutput,
    InvocationFailed,
    StoreFailed,
}

impl AnswerBankErrorCode {
    fn parse(code: &str) -> Self {
        match code {
            "missing_bundle" => Self::MissingBundle,
            "workspace_missing" => Self::WorkspaceMissing,
            "no_emails" => Self::NoEmails,
            "answer_bank_missing" | "state_missing" => Self::StateMissing,
            "state_invalid" | "read_failed" => Self::StateInvalid,
            "unknown_entry" => Self::UnknownEntry,
            "invalid_sensitivity" => Self::InvalidSensitivity,
            "invalid_language" => Self::InvalidLanguage,
            "invalid_query" => Self::InvalidQuery,
            "invalid_recipient" => Self::InvalidRecipient,
            "invalid_k" => Self::InvalidK,
            "timeout" => Self::Timeout,
            "malformed_output" => Self::MalformedOutput,
            "write_failed" => Self::StoreFailed,
            _ => Self::InvocationFailed,
        }
    }

    pub fn presentation(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::MissingBundle => (
                "Bundled Python pipeline is missing",
                "The bundled Python interpreter, required wheels, or pipeline scripts are missing, so the Answer Bank cannot run.",
                VENDOR_HINT,
            ),
            Self::WorkspaceMissing => (
                "Workspace not ready",
                "Finish Workspace setup before working with the Answer Bank.",
                "Complete the Workspace setup steps, then open Answer bank again.",
            ),
            Self::NoEmails => (
                "No redacted Safe Zone emails found",
                "There are no redacted learning emails in data/safe/emails_redacted.jsonl yet.",
                "Run the pilot, approve Checkpoint 1, and finish the full redaction run before extracting the Answer Bank.",
            ),
            Self::StateMissing => (
                "No Answer Bank entries yet",
                "Run extraction first to create profile/answer_bank.jsonl.",
                "Choose Extract Answer Bank on the Answer bank screen.",
            ),
            Self::StateInvalid => (
                "Answer Bank files could not be read",
                "The Answer Bank file is not valid. Nothing was overwritten.",
                "Fix or remove profile/answer_bank.jsonl, then extract again.",
            ),
            Self::UnknownEntry => (
                "Answer Bank entry not found",
                "That Answer Bank entry id is not in the current bank.",
                "Reload the Answer bank screen and try again.",
            ),
            Self::InvalidSensitivity => (
                "Invalid Sensitivity Class",
                "Only LOW and MASKED can be assigned from the class editor.",
                "Choose LOW or MASKED. NEVER STORE material is always excluded.",
            ),
            Self::InvalidLanguage => (
                "Invalid language",
                "Choose English (en), Arabic (ar), or Mixed (mixed) for suggestions.",
                "Pick a language from the list and try again.",
            ),
            Self::InvalidQuery => (
                "Enter a suggestion query",
                "The suggestion preview needs a non-empty context query.",
                "Type what the draft is about, then preview suggestions again.",
            ),
            Self::InvalidRecipient => (
                "Enter a Recipient Alias",
                "The suggestion preview needs a Recipient Alias to enforce the same-recipient MASKED rule.",
                "Enter the Recipient Alias from the recipients list and try again.",
            ),
            Self::InvalidK => (
                "Invalid suggestion count",
                "The number of suggestions must be between 1 and 5.",
                "Use k=5 or a smaller positive number.",
            ),
            Self::Timeout => (
                "Answer Bank step timed out",
                "The pipeline script did not finish in time.",
                "Try again. For very large exports, check that the pipeline is healthy in Diagnostics.",
            ),
            Self::MalformedOutput => (
                "Unexpected Answer Bank output",
                "The pipeline script returned output that could not be read. No raw mail was displayed.",
                "Run Diagnostics to verify the bundled pipeline, then try again.",
            ),
            Self::InvocationFailed => (
                "Answer Bank step could not run",
                "The pipeline stopped before returning a usable result.",
                "Open Diagnostics to verify the bundled Python pipeline, then try again.",
            ),
            Self::StoreFailed => (
                "Answer Bank files could not be saved",
                "The Answer Bank, state, or private facts file could not be written.",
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
pub enum AnswerBankOutcome {
    Extracted {
        result: AnswerBankResult,
        snapshot: AnswerBankSnapshot,
    },
    Updated {
        result: AnswerBankResult,
        snapshot: AnswerBankSnapshot,
    },
    Failure {
        code: AnswerBankErrorCode,
        title: String,
        message: String,
        hint: String,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "status",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum SuggestionOutcome {
    Suggested {
        result: SuggestionResult,
    },
    Failure {
        code: AnswerBankErrorCode,
        title: String,
        message: String,
        hint: String,
    },
}

pub fn failure(code: AnswerBankErrorCode) -> AnswerBankOutcome {
    let (title, message, hint) = code.presentation();
    AnswerBankOutcome::Failure {
        code,
        title: title.to_string(),
        message: message.to_string(),
        hint: hint.to_string(),
    }
}

pub fn failure_with_message(code: AnswerBankErrorCode, message: String) -> AnswerBankOutcome {
    let (title, _default_message, hint) = code.presentation();
    AnswerBankOutcome::Failure {
        code,
        title: title.to_string(),
        message,
        hint: hint.to_string(),
    }
}

pub fn suggestion_failure(code: AnswerBankErrorCode) -> SuggestionOutcome {
    let (title, message, hint) = code.presentation();
    SuggestionOutcome::Failure {
        code,
        title: title.to_string(),
        message: message.to_string(),
        hint: hint.to_string(),
    }
}

pub fn unexpected_failure() -> AnswerBankOutcome {
    failure(AnswerBankErrorCode::InvocationFailed)
}

pub fn unexpected_suggestion_failure() -> SuggestionOutcome {
    suggestion_failure(AnswerBankErrorCode::InvocationFailed)
}

// ---------------------------------------------------------------------------
// Public snapshot types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AnswerBankValueView {
    #[serde(default)]
    pub value: String,
    #[serde(default)]
    pub count: u32,
    #[serde(default)]
    pub first_used: String,
    #[serde(default)]
    pub last_used: String,
    #[serde(default)]
    pub recipient_aliases: Vec<String>,
    #[serde(default)]
    pub recipient_categories: Vec<String>,
    #[serde(default)]
    pub source_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SensitivityChangeView {
    #[serde(default)]
    pub from: String,
    #[serde(default)]
    pub to: String,
    #[serde(default)]
    pub at: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AnswerBankEntryView {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub topic: String,
    #[serde(default)]
    pub topic_label: String,
    #[serde(default)]
    pub lang: String,
    #[serde(default)]
    pub answer_pattern: String,
    #[serde(default)]
    pub values_seen: Vec<AnswerBankValueView>,
    #[serde(default)]
    pub last_used: String,
    #[serde(default)]
    pub first_used: String,
    #[serde(default)]
    pub recipient_categories: Vec<String>,
    #[serde(default)]
    pub recipient_aliases: Vec<String>,
    #[serde(default)]
    pub source_ids: Vec<String>,
    #[serde(default)]
    pub sensitivity: String,
    #[serde(default)]
    pub count: u32,
    #[serde(default)]
    pub class_source: String,
    #[serde(default)]
    pub sensitivity_history: Vec<SensitivityChangeView>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Checkpoint2RowView {
    #[serde(default)]
    pub entry_id: String,
    #[serde(default)]
    pub topic: String,
    #[serde(default)]
    pub topic_label: String,
    #[serde(default)]
    pub lang: String,
    #[serde(default)]
    pub count: u32,
    #[serde(default)]
    pub sensitivity: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AnswerBankCounts {
    #[serde(default)]
    pub entries: u32,
    #[serde(default)]
    pub low: u32,
    #[serde(default)]
    pub masked: u32,
    #[serde(default)]
    pub values: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnswerBankSnapshot {
    pub workspace_path: String,
    pub has_bank: bool,
    pub bank_path: String,
    pub state_path: String,
    pub generated_at: Option<String>,
    pub updated_at: Option<String>,
    pub problem: Option<String>,
    pub entries: Vec<AnswerBankEntryView>,
    pub summary: Vec<Checkpoint2RowView>,
    pub counts: AnswerBankCounts,
    pub never_store_skipped: u32,
    pub languages: BTreeMap<String, u32>,
    pub policy: BTreeMap<String, Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AnswerBankResult {
    #[serde(default)]
    pub action: String,
    #[serde(default)]
    pub generated_at: String,
    #[serde(default)]
    pub updated_at: String,
    #[serde(default)]
    pub counts: AnswerBankCounts,
    #[serde(default)]
    pub never_store_skipped: u32,
    #[serde(default)]
    pub languages: BTreeMap<String, u32>,
    #[serde(default)]
    pub entry_id: Option<String>,
    #[serde(default)]
    pub sensitivity: Option<String>,
    #[serde(default)]
    pub facts_migrated: Option<u32>,
    #[serde(default)]
    pub facts_removed: Option<u32>,
}

// ---------------------------------------------------------------------------
// Suggestion public types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SuggestionValueView {
    #[serde(default)]
    pub value: String,
    #[serde(default)]
    pub count: u32,
    #[serde(default)]
    pub first_used: String,
    #[serde(default)]
    pub last_used: String,
    #[serde(default)]
    pub recipient_aliases: Vec<String>,
    #[serde(default)]
    pub recipient_categories: Vec<String>,
    #[serde(default)]
    pub source_ids: Vec<String>,
    #[serde(default)]
    pub used_with_recipient: bool,
    #[serde(default)]
    pub from_other_recipients: bool,
    #[serde(default)]
    pub outdated: bool,
    #[serde(default)]
    pub outdated_note: Option<String>,
    #[serde(default)]
    pub most_recent: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SuggestionChangeView {
    #[serde(default)]
    pub from: String,
    #[serde(default)]
    pub to: String,
    #[serde(default)]
    pub date: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AnswerSuggestionView {
    #[serde(default)]
    pub entry_id: String,
    #[serde(default)]
    pub topic: String,
    #[serde(default)]
    pub topic_label: String,
    #[serde(default)]
    pub lang: String,
    #[serde(default)]
    pub sensitivity: String,
    #[serde(default)]
    pub answer_pattern: String,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub from_other_recipients: bool,
    #[serde(default)]
    pub pattern_level: bool,
    #[serde(default)]
    pub times_used: u32,
    #[serde(default)]
    pub first_used: String,
    #[serde(default)]
    pub last_used: String,
    #[serde(default)]
    pub recipient_categories: Vec<String>,
    #[serde(default)]
    pub recipient_aliases: Vec<String>,
    #[serde(default)]
    pub source_ids: Vec<String>,
    #[serde(default)]
    pub outdated: bool,
    #[serde(default)]
    pub outdated_note: Option<String>,
    #[serde(default)]
    pub changed: bool,
    #[serde(default)]
    pub change: Option<SuggestionChangeView>,
    #[serde(default)]
    pub change_note: Option<String>,
    #[serde(default)]
    pub values: Vec<SuggestionValueView>,
    #[serde(default)]
    pub score: f64,
    #[serde(default)]
    pub rank_penalty: f64,
    #[serde(default)]
    pub rank_lowered: bool,
    #[serde(default)]
    pub rejection_count: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SuggestionResult {
    pub status: String,
    pub lang: String,
    pub query: String,
    pub recipient: String,
    pub k: u32,
    pub count: u32,
    pub candidates: u32,
    pub suggestions: Vec<AnswerSuggestionView>,
}

// ---------------------------------------------------------------------------
// On-disk Safe Zone shapes
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Deserialize, Default)]
struct StoredValue {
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
}

#[derive(Debug, Clone, Deserialize, Default)]
struct StoredEntry {
    #[serde(default)]
    id: String,
    #[serde(default)]
    topic: String,
    #[serde(default)]
    lang: String,
    #[serde(default)]
    answer_pattern: String,
    #[serde(default)]
    values_seen: Vec<StoredValue>,
    #[serde(default)]
    last_used: String,
    #[serde(default)]
    first_used: String,
    #[serde(default)]
    recipient_categories: Vec<String>,
    #[serde(default)]
    recipient_aliases: Vec<String>,
    #[serde(default)]
    source_ids: Vec<String>,
    #[serde(default)]
    sensitivity: String,
    #[serde(default)]
    count: Option<u32>,
    #[serde(default, rename = "classSource")]
    class_source: String,
    #[serde(default, rename = "sensitivityHistory")]
    sensitivity_history: Vec<SensitivityChangeView>,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct StoredState {
    #[serde(default)]
    generated_at: String,
    #[serde(default)]
    updated_at: String,
    #[serde(default)]
    never_store_skipped: u32,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct ScriptPayload {
    #[serde(default)]
    action: String,
    #[serde(default)]
    generated_at: String,
    #[serde(default)]
    updated_at: String,
    #[serde(default)]
    counts: AnswerBankCounts,
    #[serde(default)]
    never_store_skipped: u32,
    #[serde(default)]
    languages: BTreeMap<String, u32>,
    #[serde(default)]
    entry_id: Option<String>,
    #[serde(default)]
    sensitivity: Option<String>,
    #[serde(default)]
    facts_migrated: Option<u32>,
    #[serde(default)]
    facts_removed: Option<u32>,
}

fn optional_nonempty(value: String) -> Option<String> {
    if value.trim().is_empty() {
        None
    } else {
        Some(value)
    }
}

pub fn topic_label(topic: &str) -> String {
    match topic {
        "durations" => "Durations",
        "relative_dates" => "Relative dates",
        "availability" => "Availability habits",
        "policies" => "Policies",
        "payment_terms" => "Payment terms",
        "quotes_prices" => "Quotes / prices",
        "reasons" => "Reasons for declining or delaying",
        "commitments" => "Standard commitments",
        "deadlines" => "Deadlines / absolute dates",
        "quantities" => "Business quantities",
        "contacts" => "People / organization references",
        _ => topic,
    }
    .to_string()
}

pub fn default_policy() -> BTreeMap<String, Vec<String>> {
    let mut policy = BTreeMap::new();
    policy.insert(
        "LOW".to_string(),
        vec![
            "durations".to_string(),
            "policies".to_string(),
            "availability habits".to_string(),
            "standard reasons/phrases".to_string(),
            "relative dates".to_string(),
        ],
    );
    policy.insert(
        "MASKED".to_string(),
        vec![
            "money amounts".to_string(),
            "absolute dates/deadlines".to_string(),
            "quantities with business meaning".to_string(),
            "people/org names".to_string(),
        ],
    );
    policy.insert(
        "NEVER STORE".to_string(),
        vec![
            "IBAN".to_string(),
            "card numbers".to_string(),
            "IDs".to_string(),
            "passwords".to_string(),
        ],
    );
    policy
}

fn entry_from_stored(stored: StoredEntry) -> AnswerBankEntryView {
    let values: Vec<AnswerBankValueView> = stored
        .values_seen
        .into_iter()
        .map(|value| AnswerBankValueView {
            value: value.value,
            count: value.count,
            first_used: value.first_used,
            last_used: value.last_used,
            recipient_aliases: value.recipient_aliases,
            recipient_categories: value.recipient_categories,
            source_ids: value.source_ids,
        })
        .collect();
    let derived_count = values.iter().map(|value| value.count).sum::<u32>();
    AnswerBankEntryView {
        id: stored.id,
        topic: stored.topic.clone(),
        topic_label: topic_label(&stored.topic),
        lang: stored.lang,
        answer_pattern: stored.answer_pattern,
        values_seen: values,
        last_used: stored.last_used,
        first_used: stored.first_used,
        recipient_categories: stored.recipient_categories,
        recipient_aliases: stored.recipient_aliases,
        source_ids: stored.source_ids,
        sensitivity: stored.sensitivity,
        count: stored.count.unwrap_or(derived_count),
        class_source: if stored.class_source.trim().is_empty() {
            "policy".to_string()
        } else {
            stored.class_source
        },
        sensitivity_history: stored.sensitivity_history,
    }
}

/// Read the Safe Zone Answer Bank snapshot from the Workspace profile files.
/// Never reads `data/private/facts.json` or any Private Zone file.
pub fn get_answer_bank_snapshot(workspace: &Path) -> AnswerBankSnapshot {
    let mut problem: Option<String> = None;
    let mut has_bank = false;
    let mut entries: Vec<AnswerBankEntryView> = Vec::new();

    match fs::read_to_string(workspace.join(ANSWER_BANK_REL)) {
        Ok(text) => {
            has_bank = true;
            let mut invalid_lines = 0usize;
            for line in text.lines() {
                if line.trim().is_empty() {
                    continue;
                }
                match serde_json::from_str::<StoredEntry>(line) {
                    Ok(stored) => {
                        if !stored.id.trim().is_empty() {
                            entries.push(entry_from_stored(stored));
                        }
                    }
                    Err(_) => invalid_lines += 1,
                }
            }
            if invalid_lines > 0 {
                problem = Some(format!(
                    "{invalid_lines} Answer Bank line(s) could not be read. Nothing was overwritten."
                ));
            }
        }
        Err(err) if err.kind() == ErrorKind::NotFound => {}
        Err(_) => {
            problem = Some("The Answer Bank file could not be read.".to_string());
        }
    }

    let mut generated_at: Option<String> = None;
    let mut updated_at: Option<String> = None;
    let mut never_store_skipped: u32 = 0;
    match fs::read_to_string(workspace.join(ANSWER_BANK_STATE_REL)) {
        Ok(text) => match serde_json::from_str::<StoredState>(&text) {
            Ok(state) => {
                generated_at = optional_nonempty(state.generated_at);
                updated_at = optional_nonempty(state.updated_at);
                never_store_skipped = state.never_store_skipped;
            }
            Err(_) => {
                if problem.is_none() {
                    problem = Some(
                        "The Answer Bank state file could not be read. Run extraction again."
                            .to_string(),
                    );
                }
            }
        },
        Err(err) if err.kind() == ErrorKind::NotFound => {}
        Err(_) => {
            if problem.is_none() {
                problem = Some("The Answer Bank state file could not be read.".to_string());
            }
        }
    }

    let mut languages: BTreeMap<String, u32> = BTreeMap::new();
    let mut summary: Vec<Checkpoint2RowView> = Vec::new();
    let mut counts = AnswerBankCounts {
        entries: entries.len() as u32,
        ..Default::default()
    };
    let mut total_values = 0u32;
    for entry in &entries {
        *languages.entry(entry.lang.clone()).or_insert(0) += 1;
        match entry.sensitivity.as_str() {
            "LOW" => counts.low += 1,
            "MASKED" => counts.masked += 1,
            _ => {}
        }
        total_values += entry.values_seen.len() as u32;
        summary.push(Checkpoint2RowView {
            entry_id: entry.id.clone(),
            topic: entry.topic.clone(),
            topic_label: entry.topic_label.clone(),
            lang: entry.lang.clone(),
            count: entry.count,
            sensitivity: entry.sensitivity.clone(),
        });
    }
    counts.values = total_values;

    AnswerBankSnapshot {
        workspace_path: workspace.to_string_lossy().into_owned(),
        has_bank,
        bank_path: ANSWER_BANK_REL.to_string(),
        state_path: ANSWER_BANK_STATE_REL.to_string(),
        generated_at,
        updated_at,
        problem,
        entries,
        summary,
        counts,
        never_store_skipped,
        languages,
        policy: default_policy(),
    }
}

// ---------------------------------------------------------------------------
// Script runner
// ---------------------------------------------------------------------------

fn last_json_line(stdout: &str) -> Result<Value, String> {
    let Some(line) = stdout.lines().rev().find(|line| !line.trim().is_empty()) else {
        return Err("The pipeline script returned no output.".to_string());
    };
    serde_json::from_str(line)
        .map_err(|_| "The pipeline script returned invalid output.".to_string())
}

fn safe_failure_detail(output: &ScriptRunOutput) -> String {
    match output.safe_failure_line() {
        Some(line) => format!("The pipeline script stopped ({line})."),
        None => String::new(),
    }
}

fn run_error_outcome(error: RunError, label: &str) -> AnswerBankOutcome {
    match error {
        RunError::Timeout { seconds } => failure_with_message(
            AnswerBankErrorCode::Timeout,
            format!("The {label} step did not finish within {seconds} seconds."),
        ),
        RunError::Invocation(_) => failure(AnswerBankErrorCode::InvocationFailed),
        RunError::Malformed(detail) => {
            if detail.is_empty() {
                failure(AnswerBankErrorCode::MalformedOutput)
            } else {
                failure_with_message(
                    AnswerBankErrorCode::MalformedOutput,
                    format!("The pipeline script returned unexpected output ({detail})."),
                )
            }
        }
    }
}

fn run_json_script(
    paths: &PipelinePaths,
    script: &Path,
    args: &[OsString],
    workspace: &Path,
    timeout: Duration,
    label: &str,
) -> Result<Value, AnswerBankOutcome> {
    let output = match pipeline::run_pipeline_script(paths, script, args, workspace, timeout) {
        Ok(output) => output,
        Err(error) => return Err(run_error_outcome(error, label)),
    };
    if output.timed_out {
        return Err(failure_with_message(
            AnswerBankErrorCode::Timeout,
            format!(
                "The {label} step did not finish within {} seconds.",
                timeout.as_secs()
            ),
        ));
    }
    let parsed = match last_json_line(&output.stdout) {
        Ok(value) => value,
        Err(message) => {
            let detail = safe_failure_detail(&output);
            return Err(if detail.is_empty() {
                failure_with_message(AnswerBankErrorCode::MalformedOutput, message)
            } else {
                failure_with_message(AnswerBankErrorCode::InvocationFailed, detail)
            });
        }
    };
    let status_text = parsed.get("status").and_then(Value::as_str).unwrap_or("");
    if status_text == "error" {
        let code_text = parsed
            .get("code")
            .and_then(Value::as_str)
            .unwrap_or("invocation_failed");
        return Err(failure(AnswerBankErrorCode::parse(code_text)));
    }
    if output.exit_code != Some(0) {
        let detail = safe_failure_detail(&output);
        return Err(if detail.is_empty() {
            failure(AnswerBankErrorCode::InvocationFailed)
        } else {
            failure_with_message(AnswerBankErrorCode::InvocationFailed, detail)
        });
    }
    if status_text != "ok" {
        return Err(failure(AnswerBankErrorCode::MalformedOutput));
    }
    Ok(parsed)
}

fn payload_to_result(payload: &Value) -> Result<AnswerBankResult, AnswerBankOutcome> {
    serde_json::from_value::<ScriptPayload>(payload.clone())
        .map(|parsed| AnswerBankResult {
            action: parsed.action,
            generated_at: parsed.generated_at,
            updated_at: parsed.updated_at,
            counts: parsed.counts,
            never_store_skipped: parsed.never_store_skipped,
            languages: parsed.languages,
            entry_id: parsed.entry_id,
            sensitivity: parsed.sensitivity,
            facts_migrated: parsed.facts_migrated,
            facts_removed: parsed.facts_removed,
        })
        .map_err(|_| failure(AnswerBankErrorCode::MalformedOutput))
}

// ---------------------------------------------------------------------------
// Workflow
// ---------------------------------------------------------------------------

/// Extract the Answer Bank from Safe Zone redacted emails and write the Safe
/// Zone bank/state plus private facts for MASKED entries.
pub fn run_answer_bank_extraction(
    paths: &PipelinePaths,
    workspace: &Path,
    now: &str,
) -> AnswerBankOutcome {
    if let Err(missing) = pipeline::verify_bundle(paths) {
        return failure_with_message(AnswerBankErrorCode::MissingBundle, missing.message);
    }
    if !workspace.is_dir() {
        return failure(AnswerBankErrorCode::WorkspaceMissing);
    }
    let args = vec![
        OsString::from("--workspace"),
        workspace.as_os_str().to_os_string(),
        OsString::from("--action"),
        OsString::from("extract"),
        OsString::from("--now"),
        OsString::from(now),
    ];
    let script = paths.answer_bank_script();
    let payload = match run_json_script(
        paths,
        &script,
        &args,
        workspace,
        ANSWER_BANK_TIMEOUT,
        "Answer Bank extraction",
    ) {
        Ok(payload) => payload,
        Err(outcome) => return outcome,
    };
    let result = match payload_to_result(&payload) {
        Ok(result) => result,
        Err(outcome) => return outcome,
    };
    let snapshot = get_answer_bank_snapshot(workspace);
    AnswerBankOutcome::Extracted { result, snapshot }
}

/// Move one Answer Bank entry between LOW and MASKED with fact migration or
/// removal performed by the script inside the Private Zone.
pub fn set_answer_bank_sensitivity(
    paths: &PipelinePaths,
    workspace: &Path,
    entry_id: &str,
    sensitivity: &str,
    now: &str,
) -> AnswerBankOutcome {
    if let Err(missing) = pipeline::verify_bundle(paths) {
        return failure_with_message(AnswerBankErrorCode::MissingBundle, missing.message);
    }
    if !workspace.is_dir() {
        return failure(AnswerBankErrorCode::WorkspaceMissing);
    }
    if !matches!(sensitivity, "LOW" | "MASKED") {
        return failure(AnswerBankErrorCode::InvalidSensitivity);
    }
    let entry_id = entry_id.trim();
    if entry_id.is_empty() {
        return failure(AnswerBankErrorCode::UnknownEntry);
    }
    let args = vec![
        OsString::from("--workspace"),
        workspace.as_os_str().to_os_string(),
        OsString::from("--action"),
        OsString::from("set-class"),
        OsString::from("--entry-id"),
        OsString::from(entry_id),
        OsString::from("--sensitivity"),
        OsString::from(sensitivity),
        OsString::from("--now"),
        OsString::from(now),
    ];
    let script = paths.answer_bank_script();
    let payload = match run_json_script(
        paths,
        &script,
        &args,
        workspace,
        ANSWER_BANK_TIMEOUT,
        "Answer Bank class change",
    ) {
        Ok(payload) => payload,
        Err(outcome) => return outcome,
    };
    let result = match payload_to_result(&payload) {
        Ok(result) => result,
        Err(outcome) => return outcome,
    };
    let snapshot = get_answer_bank_snapshot(workspace);
    AnswerBankOutcome::Updated { result, snapshot }
}

// ---------------------------------------------------------------------------
// Suggestions (Safe Zone answer_bank.jsonl only)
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
    lang: String,
    #[serde(default)]
    query: String,
    #[serde(default)]
    recipient: String,
    #[serde(default)]
    k: u32,
    #[serde(default)]
    count: u32,
    #[serde(default)]
    candidates: u32,
    #[serde(default)]
    suggestions: Vec<RawSuggestion>,
}

/// Preview up to five Safe Zone suggestions for a Draft context.
pub fn preview_answer_suggestions(
    paths: &PipelinePaths,
    workspace: &Path,
    lang: &str,
    query: &str,
    recipient: &str,
    k: u32,
    now: &str,
) -> SuggestionOutcome {
    if let Err(missing) = pipeline::verify_bundle(paths) {
        let code = AnswerBankErrorCode::parse("missing_bundle");
        return SuggestionOutcome::Failure {
            code,
            title: code.presentation().0.to_string(),
            message: missing.message,
            hint: VENDOR_HINT.to_string(),
        };
    }
    if !workspace.is_dir() {
        return suggestion_failure(AnswerBankErrorCode::WorkspaceMissing);
    }
    let clamped_k = if k == 0 {
        return suggestion_failure(AnswerBankErrorCode::InvalidK);
    } else {
        k.min(MAX_SUGGESTIONS)
    };
    let args = vec![
        OsString::from("--workspace"),
        workspace.as_os_str().to_os_string(),
        OsString::from("--lang"),
        OsString::from(lang),
        OsString::from("--query"),
        OsString::from(query),
        OsString::from("--recipient"),
        OsString::from(recipient),
        OsString::from("--k"),
        OsString::from(clamped_k.to_string()),
        OsString::from("--now"),
        OsString::from(now),
    ];
    let script = paths.suggest_script();
    let payload = match run_json_script(
        paths,
        &script,
        &args,
        workspace,
        ANSWER_BANK_TIMEOUT,
        "suggestion preview",
    ) {
        Ok(payload) => payload,
        Err(AnswerBankOutcome::Failure {
            code,
            title,
            message,
            hint,
        }) => {
            return SuggestionOutcome::Failure {
                code,
                title,
                message,
                hint,
            };
        }
        Err(_) => return unexpected_suggestion_failure(),
    };
    let raw = match serde_json::from_value::<RawSuggestionResult>(payload) {
        Ok(raw) if raw.status == "ok" => raw,
        _ => return suggestion_failure(AnswerBankErrorCode::MalformedOutput),
    };
    let suggestions = raw
        .suggestions
        .into_iter()
        .map(|item| AnswerSuggestionView {
            entry_id: item.entry_id,
            topic_label: topic_label(&item.topic),
            topic: item.topic,
            lang: item.lang,
            sensitivity: item.sensitivity,
            answer_pattern: item.answer_pattern,
            source: item.source,
            label: item.label,
            from_other_recipients: item.from_other_recipients,
            pattern_level: item.pattern_level,
            times_used: item.times_used,
            first_used: item.first_used,
            last_used: item.last_used,
            recipient_categories: item.recipient_categories,
            recipient_aliases: item.recipient_aliases,
            source_ids: item.source_ids,
            outdated: item.outdated,
            outdated_note: item.outdated_note,
            changed: item.changed,
            change: item.change.map(|change| SuggestionChangeView {
                from: change.from,
                to: change.to,
                date: change.date,
            }),
            change_note: item.change_note,
            values: item
                .values
                .into_iter()
                .map(|value| SuggestionValueView {
                    value: value.value,
                    count: value.count,
                    first_used: value.first_used,
                    last_used: value.last_used,
                    recipient_aliases: value.recipient_aliases,
                    recipient_categories: value.recipient_categories,
                    source_ids: value.source_ids,
                    used_with_recipient: value.used_with_recipient,
                    from_other_recipients: value.from_other_recipients,
                    outdated: value.outdated,
                    outdated_note: value.outdated_note,
                    most_recent: value.most_recent,
                })
                .collect(),
            score: item.score,
            rank_penalty: item.rank_penalty,
            rank_lowered: item.rank_lowered,
            rejection_count: item.rejection_count,
        })
        .collect();
    SuggestionOutcome::Suggested {
        result: SuggestionResult {
            status: raw.status,
            lang: raw.lang,
            query: raw.query,
            recipient: raw.recipient,
            k: raw.k,
            count: raw.count,
            candidates: raw.candidates,
            suggestions,
        },
    }
}
