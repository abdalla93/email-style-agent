//! Stage 8 learning loop workflow seam (ticket 19): Pick, Edit, and Final.
//!
//! All deterministic logic lives in `pipeline/scripts/learning.py`; this module
//! loads the saved Draft (Safe Zone `drafts/`), prepares a Private Zone input
//! payload for the script (raw edited/final text and critique never leave the
//! Private Zone except through the script's own redaction), runs the script
//! through the bundled embedded interpreter, and parses the safe JSON result.
//!
//! Privacy rules enforced here:
//! - Raw edited/final text is written only to the Private Zone input payload
//!   (removed after the run); the script persists the raw pair only under
//!   `data/private/edits/` / `data/private/finals/` and returns only redacted
//!   text, diffs, counts, ids, and paths.
//! - Safe Zone/feedback artifacts (`feedback/choices.jsonl`,
//!   `feedback/edits.jsonl`, `feedback/finals.jsonl`,
//!   `data/safe/approved_drafts.jsonl`, the index, `profile/avoid_phrases.txt`,
//!   `profile/CHANGELOG.md`) receive redacted copies only.
//! - No Composer call is made for Pick, Edit, or Final.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::draft::{self, Draft};
use crate::lessons::LearningLessonView;
use crate::pipeline::{self, PipelinePaths, RunError, ScriptRunOutput, VENDOR_HINT};

pub const PRIVATE_LEARNING_REL: &str = "data/private/learning";
pub const DRAFTS_DIR_REL: &str = "drafts";
pub const LEARNING_TIMEOUT: Duration = Duration::from_secs(120);
const MAX_DRAFT_ID_CHARS: usize = 128;
const MAX_SUBJECT_CHARS: usize = 5_000;
const MAX_BODY_CHARS: usize = 100_000;
const MAX_CRITIQUE_CHARS: usize = 8_000;

static LEARNING_COUNTER: AtomicU64 = AtomicU64::new(0);

// ---------------------------------------------------------------------------
// Inputs / outcomes
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct PickInput {
    pub draft_id: String,
    pub option_index: u32,
    #[serde(default)]
    pub critique: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct EditInput {
    pub draft_id: String,
    pub option_index: u32,
    #[serde(default)]
    pub subject: String,
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub critique: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct FinalInput {
    pub draft_id: String,
    pub option_index: u32,
    #[serde(default)]
    pub subject: String,
    #[serde(default)]
    pub body: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LearningErrorCode {
    MissingBundle,
    WorkspaceMissing,
    InvalidRequest,
    DraftNotFound,
    DraftInvalid,
    WeightsMissing,
    WeightsInvalid,
    AuditHits,
    IndexInvalid,
    Timeout,
    MalformedOutput,
    InvocationFailed,
    StoreFailed,
}

impl LearningErrorCode {
    fn parse(raw: &str) -> Self {
        match raw {
            "missing_bundle" => Self::MissingBundle,
            "workspace_missing" => Self::WorkspaceMissing,
            "draft_not_found" => Self::DraftNotFound,
            "draft_invalid" => Self::DraftInvalid,
            "invalid_payload" | "invalid_request" => Self::InvalidRequest,
            "weights_missing" => Self::WeightsMissing,
            "weights_invalid" => Self::WeightsInvalid,
            "audit_hits" => Self::AuditHits,
            "index_invalid" => Self::IndexInvalid,
            "write_failed" | "store_failed" => Self::StoreFailed,
            "timeout" => Self::Timeout,
            "malformed_output" => Self::MalformedOutput,
            _ => Self::InvocationFailed,
        }
    }

    pub fn presentation(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::MissingBundle => (
                "Bundled Python pipeline is missing",
                "The bundled Python interpreter, required wheels, or pipeline scripts are missing, so learning actions cannot run.",
                VENDOR_HINT,
            ),
            Self::WorkspaceMissing => (
                "Workspace not ready",
                "Finish Workspace setup before using Pick, Edit, or Final.",
                "Complete the Workspace setup steps, then open Draft or Reply again.",
            ),
            Self::InvalidRequest => (
                "Learning request is incomplete",
                "Check the Draft, Option, subject/body, and critique fields, then try again.",
                "Reopen the saved Draft and choose a valid Option before trying again.",
            ),
            Self::DraftNotFound => (
                "Draft not found",
                "That Draft is not saved in drafts/ anymore.",
                "Reload the Draft screen and open a saved Draft before logging feedback.",
            ),
            Self::DraftInvalid => (
                "Draft could not be read",
                "The saved Draft file could not be parsed. Nothing was changed.",
                "Regenerate the Draft or fix drafts/<draft_id>.json, then try again.",
            ),
            Self::WeightsMissing => (
                "Variation weights are missing",
                "profile/weights.json does not exist yet, so the Pick weight update could not run.",
                "Run Email types analysis first to create profile/weights.json, then try Pick again.",
            ),
            Self::WeightsInvalid => (
                "Variation weights could not be read",
                "profile/weights.json is not valid. Nothing was overwritten.",
                "Fix or remove profile/weights.json and run Email types analysis again.",
            ),
            Self::AuditHits => (
                "Redaction audit found residual private data",
                "Local redaction left private values in the learning text, so nothing was written to feedback or the Safe Zone.",
                "Review your private name map and placeholder settings, then try again.",
            ),
            Self::IndexInvalid => (
                "Safe Zone index could not be updated",
                "The promoted Final could not be written into data/safe/index.sqlite.",
                "Rebuild the index on the Index screen, then try Final again.",
            ),
            Self::Timeout => (
                "Learning action timed out",
                "A local pipeline step did not finish in time.",
                "Try again. If it keeps timing out, check Diagnostics.",
            ),
            Self::MalformedOutput => (
                "Unexpected learning output",
                "The pipeline returned learning output that could not be read. No raw private data was displayed.",
                "Run Diagnostics to verify the bundled pipeline, then try again.",
            ),
            Self::InvocationFailed => (
                "Learning action could not run",
                "The pipeline step stopped before returning a usable result.",
                "Open Diagnostics to verify the bundled Python pipeline, then try again.",
            ),
            Self::StoreFailed => (
                "Learning state could not be saved",
                "The learning logs, snapshot, CHANGELOG, or profile files could not be written.",
                "Check that the Workspace folder is writable, then try again.",
            ),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct LearningTextPair {
    #[serde(default)]
    pub subject: String,
    #[serde(default)]
    pub body: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct LearningDiff {
    #[serde(default)]
    pub original_words: u32,
    #[serde(default)]
    pub final_words: u32,
    #[serde(default)]
    pub word_delta: i32,
    #[serde(default)]
    pub removed_phrases: Vec<String>,
    #[serde(default)]
    pub added_phrases: Vec<String>,
    #[serde(default)]
    pub greeting_before: String,
    #[serde(default)]
    pub greeting_after: String,
    #[serde(default)]
    pub greeting_changed: bool,
    #[serde(default)]
    pub signoff_before: String,
    #[serde(default)]
    pub signoff_after: String,
    #[serde(default)]
    pub signoff_changed: bool,
    #[serde(default)]
    pub subject_changed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct LearningWeightChange {
    #[serde(default)]
    pub variation_id: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub before: f64,
    #[serde(default)]
    pub after: f64,
    #[serde(default)]
    pub picks: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct LearningCategoryPreference {
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub variation_id: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub streak: u32,
    #[serde(default)]
    pub weights: BTreeMap<String, f64>,
}

fn default_min_share() -> f64 {
    0.1
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LearningWeightsView {
    #[serde(default)]
    pub updated: bool,
    #[serde(default = "default_min_share")]
    pub min_share: f64,
    #[serde(default)]
    pub changes: Vec<LearningWeightChange>,
    #[serde(default)]
    pub category_preference: Option<LearningCategoryPreference>,
}

impl Default for LearningWeightsView {
    fn default() -> Self {
        Self {
            updated: false,
            min_share: default_min_share(),
            changes: Vec::new(),
            category_preference: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct LearningEditResult {
    #[serde(default)]
    pub edit_id: String,
    #[serde(default)]
    pub private_path: String,
    #[serde(default)]
    pub feedback_path: String,
    #[serde(default)]
    pub original: LearningTextPair,
    #[serde(rename = "final", default)]
    pub final_text: LearningTextPair,
    #[serde(default)]
    pub diff: LearningDiff,
    #[serde(default)]
    pub critique_provided: bool,
    #[serde(default)]
    pub critique: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct LearningFinalResult {
    #[serde(default)]
    pub final_id: String,
    #[serde(default)]
    pub index_id: String,
    #[serde(default)]
    pub private_path: String,
    #[serde(default)]
    pub feedback_path: String,
    #[serde(default)]
    pub approved_drafts_path: String,
    #[serde(default)]
    pub index_path: String,
    #[serde(default)]
    pub promoted: bool,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub subject: String,
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub greeting: String,
    #[serde(default)]
    pub signoff: String,
    #[serde(default)]
    pub cap_fraction: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct LearningResult {
    #[serde(default)]
    pub action: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub draft_id: String,
    #[serde(default)]
    pub mode: String,
    #[serde(rename = "type", default)]
    pub email_type: String,
    #[serde(default)]
    pub language: String,
    #[serde(default)]
    pub recipient_category: String,
    #[serde(default)]
    pub chosen_option: u32,
    #[serde(default)]
    pub chosen_variation_id: Option<String>,
    #[serde(default)]
    pub chosen_variation_label: String,
    #[serde(default)]
    pub snapshot_path: String,
    #[serde(default)]
    pub changelog_path: String,
    #[serde(default)]
    pub choices_path: Option<String>,
    #[serde(default)]
    pub edits_path: Option<String>,
    #[serde(default)]
    pub finals_path: Option<String>,
    #[serde(default)]
    pub avoided_phrases_added: Vec<String>,
    #[serde(default)]
    pub weights: LearningWeightsView,
    #[serde(default)]
    pub lesson: Option<LearningLessonView>,
    #[serde(default)]
    pub edit: Option<LearningEditResult>,
    #[serde(rename = "final", default)]
    pub final_result: Option<LearningFinalResult>,
}

// The Python script emits the edit result under `edit` and the final result
// under `final`; map those keys onto the Rust field names above.
fn parse_learning_result(value: Value) -> Result<LearningResult, ()> {
    let mut object = match value {
        Value::Object(map) => map,
        _ => return Err(()),
    };
    if let Some(final_value) = object.remove("final") {
        if !final_value.is_null() {
            let parsed: LearningFinalResult =
                serde_json::from_value(final_value).map_err(|_| ())?;
            let wrapped = serde_json::to_value(parsed).map_err(|_| ())?;
            object.insert("final".to_string(), wrapped);
        }
    }
    serde_json::from_value(Value::Object(object)).map_err(|_| ())
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(
    tag = "status",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum LearningOutcome {
    Completed {
        result: LearningResult,
    },
    Invalid {
        field: String,
        message: String,
    },
    Failure {
        code: LearningErrorCode,
        title: String,
        message: String,
        hint: String,
    },
}

pub fn failure(code: LearningErrorCode) -> LearningOutcome {
    let (title, message, hint) = code.presentation();
    LearningOutcome::Failure {
        code,
        title: title.to_string(),
        message: message.to_string(),
        hint: hint.to_string(),
    }
}

pub fn failure_with_message(code: LearningErrorCode, message: String) -> LearningOutcome {
    let (title, _default_message, hint) = code.presentation();
    LearningOutcome::Failure {
        code,
        title: title.to_string(),
        message,
        hint: hint.to_string(),
    }
}

pub fn unexpected_failure() -> LearningOutcome {
    failure_with_message(
        LearningErrorCode::InvocationFailed,
        "The learning task did not complete.".to_string(),
    )
}

fn invalid(field: &str, message: impl Into<String>) -> LearningOutcome {
    LearningOutcome::Invalid {
        field: field.to_string(),
        message: message.into(),
    }
}

// ---------------------------------------------------------------------------
// Draft loading + shared payload preparation
// ---------------------------------------------------------------------------

fn validate_draft_id(draft_id: &str) -> Option<String> {
    let trimmed = draft_id.trim();
    if trimmed.is_empty()
        || trimmed.chars().count() > MAX_DRAFT_ID_CHARS
        || !trimmed
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '-')
    {
        return None;
    }
    Some(trimmed.to_string())
}

fn load_draft(workspace: &Path, draft_id: &str) -> Result<Draft, LearningOutcome> {
    let Some(draft_id) = validate_draft_id(draft_id) else {
        return Err(invalid(
            "draftId",
            "Learning actions need a valid saved Draft id.",
        ));
    };
    let path = workspace
        .join(DRAFTS_DIR_REL)
        .join(format!("{draft_id}.json"));
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            return Err(failure(LearningErrorCode::DraftNotFound))
        }
        Err(_) => return Err(failure(LearningErrorCode::DraftInvalid)),
    };
    let draft = serde_json::from_str::<Draft>(&text)
        .map_err(|_| failure(LearningErrorCode::DraftInvalid))?;
    if draft.id != draft_id {
        return Err(failure(LearningErrorCode::DraftInvalid));
    }
    Ok(draft)
}

fn recipient_category_for(workspace: &Path, draft: &Draft) -> String {
    if let Some(category) = draft
        .request
        .recipient_category
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        return category.to_string();
    }
    if let Some(reply) = draft.reply.as_ref() {
        let category = reply.incoming_summary.sender_category.trim();
        if !category.is_empty() {
            return category.to_string();
        }
    }
    let resolved = draft::resolve_recipient(workspace, &draft.request.recipient);
    if let Some(category) = resolved.category {
        if !category.trim().is_empty() {
            return category.trim().to_string();
        }
    }
    "uncategorized".to_string()
}

fn recipient_alias_for(workspace: &Path, draft: &Draft) -> Option<String> {
    if let Some(alias) = draft
        .request
        .recipient_alias
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        return Some(alias.to_string());
    }
    draft::resolve_recipient(workspace, &draft.request.recipient).alias
}

fn option_by_index<'a>(draft: &'a Draft, option_index: u32) -> Option<&'a draft::DraftOption> {
    draft.options.iter().find(|option| option.index == option_index)
}

fn option_json(option: &draft::DraftOption) -> Value {
    json!({
        "index": option.index,
        "variationId": option.variation_id,
        "variationLabel": option.variation_label,
        "subject": option.subject,
        "body": option.body,
    })
}

fn chosen_json(option: &draft::DraftOption) -> Value {
    json!({
        "index": option.index,
        "variationId": option.variation_id,
        "variationLabel": option.variation_label,
        "subject": option.subject,
        "body": option.body,
        "signature": option.signature,
    })
}

fn base_payload(workspace: &Path, draft: &Draft, option: &draft::DraftOption) -> Value {
    let category = recipient_category_for(workspace, draft);
    json!({
        "draftId": draft.id,
        "mode": draft.mode,
        "type": draft.effective_type,
        "language": draft.request.language,
        "recipientCategory": category,
        "recipientAlias": recipient_alias_for(workspace, draft),
        "contextSummary": draft.request.context,
        "optionsShown": draft.options.iter().map(option_json).collect::<Vec<_>>(),
        "chosen": chosen_json(option),
        "optionIndex": option.index,
        "acceptedSuggestions": draft.accepted_suggestions,
        "exemplarIds": draft.exemplar_ids,
    })
}

fn validate_optional_critique(critique: &Option<String>) -> Result<Option<String>, LearningOutcome> {
    let Some(raw) = critique else {
        return Ok(None);
    };
    let trimmed = raw.trim().to_string();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if trimmed.chars().count() > MAX_CRITIQUE_CHARS {
        return Err(invalid(
            "critique",
            format!("Critique must be at most {MAX_CRITIQUE_CHARS} characters."),
        ));
    }
    if trimmed.contains('\0') {
        return Err(invalid("critique", "Critique contains a NUL character."));
    }
    Ok(Some(trimmed))
}

fn validate_edit_text(subject: &str, body: &str) -> Result<(), LearningOutcome> {
    if subject.trim().is_empty() {
        return Err(invalid("subject", "Enter a subject for the edited email."));
    }
    if subject.chars().count() > MAX_SUBJECT_CHARS {
        return Err(invalid(
            "subject",
            format!("Subject must be at most {MAX_SUBJECT_CHARS} characters."),
        ));
    }
    if subject.contains('\0') {
        return Err(invalid("subject", "Subject contains a NUL character."));
    }
    if body.trim().is_empty() {
        return Err(invalid("body", "Enter the edited email body."));
    }
    if body.chars().count() > MAX_BODY_CHARS {
        return Err(invalid(
            "body",
            format!("Body must be at most {MAX_BODY_CHARS} characters."),
        ));
    }
    if body.contains('\0') {
        return Err(invalid("body", "Body contains a NUL character."));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Script runner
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

fn run_action(
    paths: &PipelinePaths,
    workspace: &Path,
    action: &str,
    payload: &Value,
    now: &str,
) -> LearningOutcome {
    if !workspace.is_dir() {
        return failure(LearningErrorCode::WorkspaceMissing);
    }
    if let Err(missing) = pipeline::verify_bundle(paths) {
        return failure_with_message(LearningErrorCode::MissingBundle, missing.message);
    }
    let private_dir = workspace.join(PRIVATE_LEARNING_REL);
    if fs::create_dir_all(&private_dir).is_err() {
        return failure(LearningErrorCode::StoreFailed);
    }
    let input_path = private_dir.join(format!(
        "{action}-{}-{}.json",
        std::process::id(),
        LEARNING_COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    if fs::write(
        &input_path,
        serde_json::to_string(payload).unwrap_or_default(),
    )
    .is_err()
    {
        return failure_with_message(
            LearningErrorCode::StoreFailed,
            "The learning input could not be prepared in the Private Zone.".to_string(),
        );
    }
    let args: Vec<OsString> = vec![
        "--workspace".into(),
        workspace.as_os_str().to_os_string(),
        "--action".into(),
        action.into(),
        "--input-file".into(),
        input_path.as_os_str().to_os_string(),
        "--now".into(),
        now.into(),
    ];
    let result = pipeline::run_pipeline_script(
        paths,
        &paths.learning_script(),
        &args,
        workspace,
        LEARNING_TIMEOUT,
    );
    let _ = fs::remove_file(&input_path);
    let output = match result {
        Ok(output) => output,
        Err(RunError::Timeout { seconds }) => {
            return failure_with_message(
                LearningErrorCode::Timeout,
                format!("The learning step did not finish within {seconds} seconds."),
            )
        }
        Err(RunError::Invocation(_)) => return failure(LearningErrorCode::InvocationFailed),
        Err(RunError::Malformed(detail)) => {
            return failure_with_message(
                LearningErrorCode::MalformedOutput,
                if detail.is_empty() {
                    "The pipeline script returned unexpected output.".to_string()
                } else {
                    detail
                },
            )
        }
    };
    if output.timed_out {
        return failure_with_message(
            LearningErrorCode::Timeout,
            format!(
                "The learning step did not finish within {} seconds.",
                LEARNING_TIMEOUT.as_secs()
            ),
        );
    }
    let Some(parsed) = last_json_line(&output.stdout) else {
        let detail = safe_failure_detail(&output);
        return if detail.is_empty() {
            failure(LearningErrorCode::MalformedOutput)
        } else {
            failure_with_message(LearningErrorCode::InvocationFailed, detail)
        };
    };
    let status_text = parsed.get("status").and_then(Value::as_str).unwrap_or("");
    if status_text == "error" {
        let code_text = parsed
            .get("code")
            .and_then(Value::as_str)
            .unwrap_or("invocation_failed");
        return failure(LearningErrorCode::parse(code_text));
    }
    if output.exit_code != Some(0) {
        let detail = safe_failure_detail(&output);
        return if detail.is_empty() {
            failure(LearningErrorCode::InvocationFailed)
        } else {
            failure_with_message(LearningErrorCode::InvocationFailed, detail)
        };
    }
    if status_text != "ok" {
        return failure(LearningErrorCode::MalformedOutput);
    }
    let Some(result_value) = parsed.get("result").cloned() else {
        return failure(LearningErrorCode::MalformedOutput);
    };
    match parse_learning_result(result_value) {
        Ok(result) => LearningOutcome::Completed { result },
        Err(()) => failure(LearningErrorCode::MalformedOutput),
    }
}

// ---------------------------------------------------------------------------
// Workflow entry points
// ---------------------------------------------------------------------------

/// Log a Pick for a saved Draft/Reply Draft Option: raises the chosen
/// Variation's weight (Laplace-smoothed, floored), records a category preference
/// on consistent picks, snapshots + appends CHANGELOG, and logs the choice.
pub fn pick_option(
    paths: &PipelinePaths,
    workspace: &Path,
    input: &PickInput,
    now: &str,
) -> LearningOutcome {
    if !workspace.is_dir() {
        return failure(LearningErrorCode::WorkspaceMissing);
    }
    let draft = match load_draft(workspace, &input.draft_id) {
        Ok(draft) => draft,
        Err(outcome) => return outcome,
    };
    let Some(option) = option_by_index(&draft, input.option_index) else {
        return invalid("optionIndex", "Choose Option 1, 2, or 3 from this Draft.");
    };
    let critique = match validate_optional_critique(&input.critique) {
        Ok(value) => value,
        Err(outcome) => return outcome,
    };
    let mut payload = base_payload(workspace, &draft, option);
    if let Some(critique) = critique {
        payload["critique"] = Value::String(critique);
    }
    run_action(paths, workspace, "pick", &payload, now)
}

/// Apply the user's edited subject/body for a saved Draft Option: returns the
/// redacted new version + deterministic draft -> final diff, stores the raw pair
/// only in the Private Zone, logs a redacted copy to feedback/edits.jsonl,
/// feeds criticized/removed phrases to profile/avoid_phrases.txt, snapshots
/// before changing profile state, and appends CHANGELOG.md.
pub fn apply_edit(
    paths: &PipelinePaths,
    workspace: &Path,
    input: &EditInput,
    now: &str,
) -> LearningOutcome {
    if !workspace.is_dir() {
        return failure(LearningErrorCode::WorkspaceMissing);
    }
    let draft = match load_draft(workspace, &input.draft_id) {
        Ok(draft) => draft,
        Err(outcome) => return outcome,
    };
    let Some(option) = option_by_index(&draft, input.option_index) else {
        return invalid("optionIndex", "Choose Option 1, 2, or 3 from this Draft.");
    };
    if let Err(outcome) = validate_edit_text(&input.subject, &input.body) {
        return outcome;
    }
    let critique = match validate_optional_critique(&input.critique) {
        Ok(value) => value,
        Err(outcome) => return outcome,
    };
    let mut payload = base_payload(workspace, &draft, option);
    payload["final"] = json!({
        "subject": input.subject,
        "body": input.body,
    });
    if let Some(critique) = critique {
        payload["critique"] = Value::String(critique);
    }
    run_action(paths, workspace, "edit", &payload, now)
}

/// Redact the final text locally first, promote it into the Safe Zone index as
/// `source=approved_draft` (retrieval enforces the 40% cap), save the Final
/// (raw in the Private Zone, redacted copy in feedback/finals.jsonl +
/// data/safe/approved_drafts.jsonl), snapshot + append CHANGELOG.
pub fn finalize_draft(
    paths: &PipelinePaths,
    workspace: &Path,
    input: &FinalInput,
    now: &str,
) -> LearningOutcome {
    if !workspace.is_dir() {
        return failure(LearningErrorCode::WorkspaceMissing);
    }
    let draft = match load_draft(workspace, &input.draft_id) {
        Ok(draft) => draft,
        Err(outcome) => return outcome,
    };
    let Some(option) = option_by_index(&draft, input.option_index) else {
        return invalid("optionIndex", "Choose Option 1, 2, or 3 from this Draft.");
    };
    if let Err(outcome) = validate_edit_text(&input.subject, &input.body) {
        return outcome;
    }
    let mut payload = base_payload(workspace, &draft, option);
    payload["final"] = json!({
        "subject": input.subject,
        "body": input.body,
    });
    // A Final may follow an edit; pass the most recent edit id for traceability.
    if let Some(edit_id) = latest_edit_id(workspace, &draft.id) {
        payload["editId"] = Value::String(edit_id);
    }
    run_action(paths, workspace, "final", &payload, now)
}

fn latest_edit_id(workspace: &Path, draft_id: &str) -> Option<String> {
    let text = fs::read_to_string(workspace.join("feedback/edits.jsonl")).ok()?;
    let mut found: Option<String> = None;
    for line in text.lines() {
        if line.trim().is_empty() {
            continue;
        }
        let Ok(value) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if value.get("draftId").and_then(Value::as_str) == Some(draft_id) {
            if let Some(edit_id) = value.get("editId").and_then(Value::as_str) {
                if !edit_id.trim().is_empty() {
                    found = Some(edit_id.to_string());
                }
            }
        }
    }
    found
}
