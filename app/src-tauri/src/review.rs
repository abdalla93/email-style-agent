//! Stage 2 native review and Checkpoint 1 approval workflow seam (ticket 08).
//!
//! The App is the trusted privacy boundary: review commands may read the
//! Private Zone (`data/private/parsed_raw.jsonl`, `unredacted_candidates.txt`,
//! `names.txt`) to display raw-vs-redacted review content to the user in-app
//! only. Review content is never written to the Safe Zone and is never placed
//! into a Composer prompt.
//!
//! Workflow functions are headless-testable against temporary Workspaces with
//! synthetic `.eml` fixtures and the real embedded Python interpreter; Tauri
//! commands in `lib.rs` are thin wrappers.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::ffi::OsString;
use std::fs;
use std::io::ErrorKind;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::pilot::{
    PilotAuditReport, PilotDateRange, PilotLanguageCounts, PilotPaths, PilotRedactedSample,
    PilotRedactionSummary,
};
use crate::pipeline::{
    self, PipelinePaths, PipelineTestReport, RunError, TestStatus, VENDOR_HINT,
};

pub const PARSED_RAW_REL: &str = "data/private/parsed_raw.jsonl";
pub const NAMES_REL: &str = "data/private/maps/names.txt";
pub const PLACEHOLDER_MAP_REL: &str = "data/private/maps/placeholder_map.json";
pub const CANDIDATES_REL: &str = "data/private/review/unredacted_candidates.txt";
pub const REDACT_STATS_REL: &str = "data/private/redact_stats.json";
pub const AUDIT_RESULT_REL: &str = "data/private/review/audit_result.json";
pub const PILOT_REPORT_REL: &str = "data/safe/stats/pilot_report.json";
pub const FULL_RUN_REPORT_REL: &str = "data/safe/stats/full_run_report.json";
pub const EMAILS_REDACTED_REL: &str = "data/safe/emails_redacted.jsonl";
pub const HOLDOUT_REDACTED_REL: &str = "data/safe/holdout_redacted.jsonl";
pub const HOLDOUT_RAW_REL: &str = "data/private/holdout_raw.jsonl";
pub const CHECKPOINT_REL: &str = "profile/checkpoint1.json";
pub const EML_ROOT_REL: &str = "data/private/eml";
pub const MAX_NAME_CHARS: usize = 120;
pub const REVIEW_TIMEOUT: Duration = Duration::from_secs(180);
pub const FULL_RUN_TIMEOUT: Duration = Duration::from_secs(600);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewErrorCode {
    MissingBundle,
    WorkspaceMissing,
    NoEmails,
    SetupMissing,
    SetupInvalid,
    PilotRequired,
    AlreadyApproved,
    InvalidName,
    TestsFailed,
    AuditHits,
    Timeout,
    MalformedOutput,
    InvocationFailed,
    RedactionFailed,
    AuditFailed,
    StoreFailed,
}

impl ReviewErrorCode {
    fn parse(code: &str) -> Self {
        match code {
            "workspace_missing" => Self::WorkspaceMissing,
            "no_emails" => Self::NoEmails,
            "setup_missing" => Self::SetupMissing,
            "setup_invalid" => Self::SetupInvalid,
            "parsed_missing" => Self::PilotRequired,
            "audit_hits" => Self::AuditHits,
            "invalid_name" => Self::InvalidName,
            "timeout" => Self::Timeout,
            "malformed_output" => Self::MalformedOutput,
            "missing_bundle" => Self::MissingBundle,
            _ => Self::InvocationFailed,
        }
    }

    /// (title, message, hint) shown for a review / checkpoint failure.
    pub fn presentation(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::MissingBundle => (
                "Bundled Python pipeline is missing",
                "The bundled Python interpreter, required wheels, or pipeline scripts are missing, so the review step cannot run.",
                VENDOR_HINT,
            ),
            Self::WorkspaceMissing => (
                "Workspace not ready",
                "Finish Workspace setup before reviewing redaction.",
                "Complete the Workspace setup steps, then open the review screen again.",
            ),
            Self::NoEmails => (
                "No imported mail found",
                "There are no imported .eml files in this Workspace yet.",
                "Open Mail sources, add your Outlook (classic desktop) source, and import the Sent Items folder first.",
            ),
            Self::SetupMissing | Self::SetupInvalid => (
                "Workspace setup is incomplete",
                "The Workspace has no readable sending-address setup, so email cannot be parsed for review.",
                "Finish Workspace setup with your display names and sending addresses, then try again.",
            ),
            Self::PilotRequired => (
                "Run the pilot first",
                "No pilot redaction data exists yet, so there is nothing to review or approve.",
                "Open Pilot, run a pilot batch, then return to the review screen.",
            ),
            Self::AlreadyApproved => (
                "Checkpoint 1 already passed",
                "Checkpoint 1 was already approved and the full run is recorded for this Workspace.",
                "Review the full-run summary below; name-map edits are frozen after approval.",
            ),
            Self::InvalidName => (
                "Invalid name or alias",
                "Enter a non-empty name or alias without line breaks, control characters, or angle brackets.",
                "Type the name or alias exactly as it appears in the candidate list.",
            ),
            Self::TestsFailed => (
                "Pipeline tests failed",
                "The pipeline test suite did not pass, so approval is blocked and the full run was not started.",
                "Open Diagnostics to see the failed test ids, fix the pipeline, then return to Checkpoint 1.",
            ),
            Self::AuditHits => (
                "Redaction audit found residual private data",
                "The Safe Zone audit found residual private values. Approval and the full run are blocked until the audit reports 0 hits.",
                "Review the side-by-side viewer and unknown-name candidates, add names to the map, and re-run redaction.",
            ),
            Self::Timeout => (
                "Pipeline step timed out",
                "The pipeline script did not finish in time.",
                "Try again. For very large exports, check that the pipeline is healthy in Diagnostics.",
            ),
            Self::MalformedOutput => (
                "Unexpected pipeline output",
                "The pipeline script returned output that could not be read. No raw mail was displayed.",
                "Run Diagnostics to verify the bundled pipeline, then try again.",
            ),
            Self::InvocationFailed => (
                "Pipeline step could not run",
                "The pipeline stopped before returning a usable result.",
                "Open Diagnostics to verify the bundled Python pipeline, then try again.",
            ),
            Self::RedactionFailed => (
                "Redaction re-run failed",
                "The redaction script could not re-run over the parsed pilot data.",
                "Run the pilot again to rebuild parsed data, then retry the redaction re-run.",
            ),
            Self::AuditFailed => (
                "Redaction audit could not run",
                "The audit script stopped before reporting a result.",
                "Open Diagnostics to verify the bundled pipeline, then retry.",
            ),
            Self::StoreFailed => (
                "Checkpoint outcome could not be saved",
                "The Checkpoint 1 record could not be written to profile/checkpoint1.json.",
                "Check that the Workspace folder is writable, then try again.",
            ),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ReviewFields {
    pub subject: String,
    pub greeting: String,
    pub body: String,
    pub signoff: String,
    pub incoming_text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewEmail {
    pub id: String,
    pub thread_id: String,
    pub language: String,
    pub date: Option<String>,
    pub raw: ReviewFields,
    pub redacted: ReviewFields,
    pub is_holdout: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ReviewContent {
    pub emails: Vec<ReviewEmail>,
    pub candidates: Vec<String>,
    pub names: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FullRunPaths {
    pub parsed_raw: String,
    pub holdout_raw: String,
    pub emails_redacted: String,
    pub holdout_redacted: String,
    pub report: String,
    pub side_by_side: String,
    pub candidates: String,
    pub names: String,
    pub placeholder_map: String,
    pub audit_result: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FullRunReport {
    pub seed: u64,
    pub holdout_fraction: f64,
    pub selected: u32,
    pub kept: u32,
    pub total_threads: u32,
    pub learning_threads: u32,
    pub holdout_threads: u32,
    pub learning_emails: u32,
    pub holdout_emails: u32,
    pub language_counts: PilotLanguageCounts,
    pub date_range: PilotDateRange,
    #[serde(default)]
    pub drop_reasons: BTreeMap<String, u32>,
    pub injection_flagged: u32,
    pub audit: PilotAuditReport,
    pub redaction: PilotRedactionSummary,
    pub paths: FullRunPaths,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckpointRecord {
    pub schema: u32,
    pub checkpoint: u32,
    pub status: String,
    pub approved_at: String,
    pub seed: u64,
    pub holdout_fraction: f64,
    pub tests: PipelineTestReport,
    pub audit: PilotAuditReport,
    pub total_emails: u32,
    pub learning_emails: u32,
    pub holdout_emails: u32,
    pub learning_threads: u32,
    pub holdout_threads: u32,
}

/// Stored pilot report as written by `run_pilot.py` (aggregate counts, paths,
/// and up to 10 redacted samples; no raw mail). The pipeline test result is
/// not persisted by the pilot script, so `tests` is optional here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PilotSnapshot {
    pub seed: u64,
    #[serde(default)]
    pub limit: Option<u32>,
    pub selected: u32,
    pub kept: u32,
    pub language_counts: PilotLanguageCounts,
    pub date_range: PilotDateRange,
    #[serde(default)]
    pub drop_reasons: BTreeMap<String, u32>,
    pub injection_flagged: u32,
    pub audit: PilotAuditReport,
    pub redaction: PilotRedactionSummary,
    #[serde(default)]
    pub samples: Vec<PilotRedactedSample>,
    pub paths: PilotPaths,
    #[serde(default)]
    pub tests: Option<PipelineTestReport>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewSnapshot {
    pub pilot: Option<PilotSnapshot>,
    pub redaction: Option<PilotRedactionSummary>,
    pub audit: Option<PilotAuditReport>,
    pub tests: Option<PipelineTestReport>,
    pub review: ReviewContent,
    pub full_run: Option<FullRunReport>,
    pub checkpoint: Option<CheckpointRecord>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "status",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum ReviewOutcome {
    Ready { snapshot: ReviewSnapshot },
    Failure {
        code: ReviewErrorCode,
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
pub enum CheckpointOutcome {
    Approved {
        report: FullRunReport,
        tests: PipelineTestReport,
        checkpoint: CheckpointRecord,
    },
    Failure {
        code: ReviewErrorCode,
        title: String,
        message: String,
        hint: String,
    },
}

pub fn review_failure_with_message(code: ReviewErrorCode, message: String) -> ReviewOutcome {
    let (title, _default_message, hint) = code.presentation();
    ReviewOutcome::Failure {
        code,
        title: title.to_string(),
        message,
        hint: hint.to_string(),
    }
}

pub fn review_failure(code: ReviewErrorCode) -> ReviewOutcome {
    let (title, message, hint) = code.presentation();
    ReviewOutcome::Failure {
        code,
        title: title.to_string(),
        message: message.to_string(),
        hint: hint.to_string(),
    }
}

pub fn review_unexpected_failure() -> ReviewOutcome {
    review_failure(ReviewErrorCode::InvocationFailed)
}

pub fn checkpoint_failure_with_message(
    code: ReviewErrorCode,
    message: String,
) -> CheckpointOutcome {
    let (title, _default_message, hint) = code.presentation();
    CheckpointOutcome::Failure {
        code,
        title: title.to_string(),
        message,
        hint: hint.to_string(),
    }
}

pub fn checkpoint_failure(code: ReviewErrorCode) -> CheckpointOutcome {
    let (title, message, hint) = code.presentation();
    CheckpointOutcome::Failure {
        code,
        title: title.to_string(),
        message: message.to_string(),
        hint: hint.to_string(),
    }
}

pub fn checkpoint_unexpected_failure() -> CheckpointOutcome {
    checkpoint_failure(ReviewErrorCode::InvocationFailed)
}

fn read_optional_json<T: DeserializeOwned>(path: &Path) -> Result<Option<T>, ()> {
    match fs::read_to_string(path) {
        Ok(text) => serde_json::from_str::<T>(&text).map(Some).map_err(|_| ()),
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(None),
        Err(_) => Err(()),
    }
}

fn text_field(value: &serde_json::Value, key: &str) -> String {
    value
        .get(key)
        .and_then(|field| field.as_str())
        .unwrap_or("")
        .to_string()
}

fn fields_from(value: &serde_json::Value) -> ReviewFields {
    ReviewFields {
        subject: text_field(value, "subject"),
        greeting: text_field(value, "greeting"),
        body: text_field(value, "body"),
        signoff: text_field(value, "signoff"),
        incoming_text: text_field(value, "incoming_text"),
    }
}

fn read_jsonl_values(path: &Path) -> Vec<serde_json::Value> {
    let Ok(text) = fs::read_to_string(path) else {
        return Vec::new();
    };
    let mut rows = Vec::new();
    for line in text.lines() {
        if line.trim().is_empty() {
            continue;
        }
        if let Ok(value) = serde_json::from_str::<serde_json::Value>(line) {
            if value.is_object() {
                rows.push(value);
            }
        }
    }
    rows
}

fn read_text_lines(path: &Path) -> Vec<String> {
    let Ok(text) = fs::read_to_string(path) else {
        return Vec::new();
    };
    let mut lines: Vec<String> = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if !lines.iter().any(|existing| existing == trimmed) {
            lines.push(trimmed.to_string());
        }
    }
    lines
}

fn read_review_content(workspace: &Path) -> ReviewContent {
    let raw_rows = read_jsonl_values(&workspace.join(PARSED_RAW_REL));
    let holdout_rows = read_jsonl_values(&workspace.join(HOLDOUT_REDACTED_REL));
    let holdout_ids: HashSet<String> = holdout_rows
        .iter()
        .map(|row| text_field(row, "id"))
        .filter(|id| !id.is_empty())
        .collect();
    let mut redacted_by_id: HashMap<String, serde_json::Value> = HashMap::new();
    for row in read_jsonl_values(&workspace.join(EMAILS_REDACTED_REL))
        .into_iter()
        .chain(holdout_rows.into_iter())
    {
        let id = text_field(&row, "id");
        if !id.is_empty() {
            redacted_by_id.entry(id).or_insert(row);
        }
    }
    let mut emails = Vec::with_capacity(raw_rows.len());
    for raw in &raw_rows {
        let id = text_field(raw, "id");
        let redacted = redacted_by_id.get(&id);
        let empty = serde_json::Value::Null;
        emails.push(ReviewEmail {
            id: id.clone(),
            thread_id: text_field(raw, "thread_id"),
            language: text_field(raw, "language"),
            date: raw
                .get("date")
                .and_then(|value| value.as_str())
                .map(str::to_string),
            raw: fields_from(raw),
            redacted: fields_from(redacted.unwrap_or(&empty)),
            is_holdout: holdout_ids.contains(&id),
        });
    }
    ReviewContent {
        emails,
        candidates: read_text_lines(&workspace.join(CANDIDATES_REL)),
        names: read_text_lines(&workspace.join(NAMES_REL)),
    }
}

fn build_snapshot(workspace: &Path) -> Result<ReviewSnapshot, ReviewErrorCode> {
    let pilot: Option<PilotSnapshot> =
        read_optional_json(&workspace.join(PILOT_REPORT_REL)).map_err(|_| {
            ReviewErrorCode::MalformedOutput
        })?;
    let audit_state: Option<PilotAuditReport> = read_optional_json::<AuditStateFile>(
        &workspace.join(AUDIT_RESULT_REL),
    )
    .map_err(|_| ReviewErrorCode::MalformedOutput)?
    .map(|state| PilotAuditReport {
        hits: state.hits,
        categories: state.categories,
        scanned_files: state.scanned_files,
    });
    let redaction_state: Option<PilotRedactionSummary> =
        read_optional_json(&workspace.join(REDACT_STATS_REL)).map_err(|_| {
            ReviewErrorCode::MalformedOutput
        })?;
    let full_run: Option<FullRunReport> =
        read_optional_json(&workspace.join(FULL_RUN_REPORT_REL)).map_err(|_| {
            ReviewErrorCode::MalformedOutput
        })?;
    let checkpoint: Option<CheckpointRecord> =
        read_optional_json(&workspace.join(CHECKPOINT_REL)).map_err(|_| {
            ReviewErrorCode::MalformedOutput
        })?;
    let tests = pilot.as_ref().and_then(|report| report.tests.clone());
    let audit = audit_state.or_else(|| pilot.as_ref().map(|report| report.audit.clone()));
    let redaction = redaction_state
        .or_else(|| pilot.as_ref().map(|report| report.redaction.clone()));
    Ok(ReviewSnapshot {
        pilot,
        redaction,
        audit,
        tests,
        review: read_review_content(workspace),
        full_run,
        checkpoint,
    })
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AuditStateFile {
    hits: u32,
    #[serde(default)]
    categories: BTreeMap<String, u32>,
    #[serde(default)]
    scanned_files: u32,
}

/// Load the in-app review snapshot: private raw-vs-redacted emails, unknown
/// name candidates, names map, pilot summary, latest audit/redaction state,
/// full-run report, and Checkpoint 1 record.
pub fn get_review_snapshot(workspace: &Path) -> ReviewOutcome {
    if !workspace.is_dir() {
        return review_failure(ReviewErrorCode::WorkspaceMissing);
    }
    match build_snapshot(workspace) {
        Ok(snapshot) => ReviewOutcome::Ready { snapshot },
        Err(code) => review_failure_with_message(
            code,
            "A stored review or pilot report could not be read. Re-run the pilot to rebuild it."
                .to_string(),
        ),
    }
}

fn has_imported_eml(workspace: &Path) -> bool {
    let root = workspace.join(EML_ROOT_REL);
    fn visit(dir: &Path) -> bool {
        let Ok(entries) = fs::read_dir(dir) else {
            return false;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            if file_type.is_dir() {
                if visit(&path) {
                    return true;
                }
            } else if file_type.is_file()
                && path
                    .extension()
                    .and_then(|ext| ext.to_str())
                    .map(|ext| ext.eq_ignore_ascii_case("eml"))
                    .unwrap_or(false)
            {
                return true;
            }
        }
        false
    }
    root.is_dir() && visit(&root)
}

fn validate_private_name(name: &str) -> Result<String, String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("Enter a name or alias to add to the private names map.".to_string());
    }
    if trimmed.chars().count() > MAX_NAME_CHARS {
        return Err(format!(
            "Names and aliases must be {MAX_NAME_CHARS} characters or fewer."
        ));
    }
    if trimmed.chars().any(|ch| ch.is_control()) {
        return Err("Names and aliases cannot contain control characters or line breaks.".to_string());
    }
    if trimmed.starts_with('#') {
        return Err("Names and aliases cannot start with '#'.".to_string());
    }
    if trimmed.contains('<') || trimmed.contains('>') {
        return Err("Names and aliases cannot contain angle brackets.".to_string());
    }
    Ok(trimmed.to_string())
}

fn append_private_name(workspace: &Path, name: &str) -> Result<(), String> {
    let path = workspace.join(NAMES_REL);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|_| "Could not create the private maps folder.".to_string())?;
    }
    let existing = fs::read_to_string(&path).unwrap_or_default();
    let folded = name.to_lowercase();
    let already_present = existing
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .any(|line| line.to_lowercase() == folded);
    if already_present {
        return Ok(());
    }
    let mut next = existing;
    if !next.is_empty() && !next.ends_with('\n') {
        next.push('\n');
    }
    next.push_str(name);
    next.push('\n');
    fs::write(&path, next).map_err(|_| "Could not write the private names map.".to_string())
}

fn last_json_line(stdout: &str) -> Result<serde_json::Value, String> {
    let Some(line) = stdout.lines().rev().find(|line| !line.trim().is_empty()) else {
        return Err("The pipeline script returned no output.".to_string());
    };
    serde_json::from_str(line).map_err(|_| "The pipeline script returned invalid output.".to_string())
}

struct ScriptResult {
    exit_code: Option<i32>,
    value: serde_json::Value,
}

fn run_review_script(
    paths: &PipelinePaths,
    script: &Path,
    workspace: &Path,
    timeout: Duration,
) -> Result<ScriptResult, ReviewOutcome> {
    let args = vec![
        OsString::from("--workspace"),
        workspace.as_os_str().to_os_string(),
    ];
    let output = match pipeline::run_pipeline_script(paths, script, &args, workspace, timeout) {
        Ok(output) => output,
        Err(RunError::Timeout { seconds }) => {
            return Err(review_failure_with_message(
                ReviewErrorCode::Timeout,
                format!("The pipeline script did not finish within {seconds} seconds."),
            ))
        }
        Err(RunError::Invocation(_)) => return Err(review_failure(ReviewErrorCode::InvocationFailed)),
        Err(RunError::Malformed(detail)) => {
            return Err(review_failure_with_message(
                ReviewErrorCode::MalformedOutput,
                format!("The pipeline script returned unexpected output ({detail})."),
            ))
        }
    };
    if output.timed_out {
        return Err(review_failure_with_message(
            ReviewErrorCode::Timeout,
            format!(
                "The pipeline script did not finish within {} seconds.",
                timeout.as_secs()
            ),
        ));
    }
    match last_json_line(&output.stdout) {
        Ok(value) => Ok(ScriptResult {
            exit_code: output.exit_code,
            value,
        }),
        Err(_) => {
            if output.exit_code != Some(0) {
                if let Some(line) = output.safe_failure_line() {
                    return Err(review_failure_with_message(
                        ReviewErrorCode::InvocationFailed,
                        format!("The pipeline script stopped ({line})."),
                    ));
                }
                return Err(review_failure(ReviewErrorCode::InvocationFailed));
            }
            Err(review_failure_with_message(
                ReviewErrorCode::MalformedOutput,
                "The pipeline script returned output that could not be read. No raw mail was displayed."
                    .to_string(),
            ))
        }
    }
}

fn run_redaction_and_audit(
    paths: &PipelinePaths,
    workspace: &Path,
    redact_timeout: Duration,
    audit_timeout: Duration,
) -> Result<(), ReviewOutcome> {
    let redact = run_review_script(
        paths,
        &paths.redact_script(),
        workspace,
        redact_timeout,
    )?;
    let redact_status = redact
        .value
        .get("status")
        .and_then(|value| value.as_str())
        .unwrap_or("");
    if redact_status == "error" {
        let code_text = redact
            .value
            .get("code")
            .and_then(|value| value.as_str())
            .unwrap_or("redaction_failed");
        let code = ReviewErrorCode::parse(code_text);
        return Err(match code {
            ReviewErrorCode::PilotRequired => review_failure(ReviewErrorCode::PilotRequired),
            _ => review_failure(ReviewErrorCode::RedactionFailed),
        });
    }
    if redact.exit_code != Some(0) || redact_status != "ok" {
        return Err(review_failure(ReviewErrorCode::RedactionFailed));
    }

    let audit = run_review_script(
        paths,
        &paths.redact_audit_script(),
        workspace,
        audit_timeout,
    )?;
    let audit_status = audit
        .value
        .get("status")
        .and_then(|value| value.as_str())
        .unwrap_or("");
    if audit_status == "error" {
        return Err(review_failure(ReviewErrorCode::AuditFailed));
    }
    if audit_status != "ok" && audit_status != "hits_found" {
        return Err(review_failure(ReviewErrorCode::AuditFailed));
    }
    Ok(())
}

fn ensure_editable_review_workspace(
    paths: &PipelinePaths,
    workspace: &Path,
) -> Result<(), ReviewOutcome> {
    if let Err(missing) = pipeline::verify_bundle(paths) {
        return Err(review_failure_with_message(
            ReviewErrorCode::MissingBundle,
            missing.message,
        ));
    }
    if !workspace.is_dir() {
        return Err(review_failure(ReviewErrorCode::WorkspaceMissing));
    }
    if workspace.join(CHECKPOINT_REL).is_file() {
        return Err(review_failure(ReviewErrorCode::AlreadyApproved));
    }
    if !workspace.join(PARSED_RAW_REL).is_file() {
        return Err(review_failure(ReviewErrorCode::PilotRequired));
    }
    Ok(())
}

/// Add a name or alias to the Private Zone names map and re-run redaction +
/// audit over the parsed pilot data. The updated review snapshot is returned
/// for in-app display only.
pub fn add_name_and_rerun(
    paths: &PipelinePaths,
    workspace: &Path,
    name: &str,
    redact_timeout: Duration,
    audit_timeout: Duration,
) -> ReviewOutcome {
    if let Err(outcome) = ensure_editable_review_workspace(paths, workspace) {
        return outcome;
    }
    let cleaned = match validate_private_name(name) {
        Ok(cleaned) => cleaned,
        Err(message) => {
            return ReviewOutcome::Failure {
                code: ReviewErrorCode::InvalidName,
                title: ReviewErrorCode::InvalidName.presentation().0.to_string(),
                message,
                hint: ReviewErrorCode::InvalidName.presentation().2.to_string(),
            }
        }
    };
    if append_private_name(workspace, &cleaned).is_err() {
        return review_failure_with_message(
            ReviewErrorCode::StoreFailed,
            "The private names map (data/private/maps/names.txt) could not be written.".to_string(),
        );
    }
    if let Err(outcome) = run_redaction_and_audit(paths, workspace, redact_timeout, audit_timeout) {
        return outcome;
    }
    get_review_snapshot(workspace)
}

/// Re-run redaction + audit without changing the names map.
pub fn rerun_redaction(
    paths: &PipelinePaths,
    workspace: &Path,
    redact_timeout: Duration,
    audit_timeout: Duration,
) -> ReviewOutcome {
    if let Err(outcome) = ensure_editable_review_workspace(paths, workspace) {
        return outcome;
    }
    if let Err(outcome) = run_redaction_and_audit(paths, workspace, redact_timeout, audit_timeout) {
        return outcome;
    }
    get_review_snapshot(workspace)
}

fn generate_seed() -> u64 {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    (((nanos ^ (std::process::id() as u128)) % 2_147_483_646) + 1) as u64
}

fn audit_hits_from_value(value: &serde_json::Value) -> u32 {
    value
        .get("audit")
        .and_then(|audit| audit.get("hits"))
        .and_then(|hits| hits.as_u64())
        .or_else(|| value.get("hits").and_then(|hits| hits.as_u64()))
        .unwrap_or(0) as u32
}

fn checkpoint_from_report(
    report: &FullRunReport,
    tests: &PipelineTestReport,
    now: &str,
) -> CheckpointRecord {
    CheckpointRecord {
        schema: 1,
        checkpoint: 1,
        status: "approved".to_string(),
        approved_at: now.to_string(),
        seed: report.seed,
        holdout_fraction: report.holdout_fraction,
        tests: tests.clone(),
        audit: report.audit.clone(),
        total_emails: report.kept,
        learning_emails: report.learning_emails,
        holdout_emails: report.holdout_emails,
        learning_threads: report.learning_threads,
        holdout_threads: report.holdout_threads,
    }
}

/// Approve Checkpoint 1: re-run the pipeline test suite, verify the current
/// Safe Zone audit is at 0 hits, run the full pipeline over all imported mail
/// with a recorded holdout seed, audit both Safe Zone datasets, and record the
/// Checkpoint 1 outcome in profile/checkpoint1.json.
pub fn approve_checkpoint1(
    paths: &PipelinePaths,
    workspace: &Path,
    seed: Option<u64>,
    now: &str,
    tests_timeout: Duration,
    full_run_timeout: Duration,
    audit_timeout: Duration,
) -> CheckpointOutcome {
    if let Err(missing) = pipeline::verify_bundle(paths) {
        return checkpoint_failure_with_message(ReviewErrorCode::MissingBundle, missing.message);
    }
    if !workspace.is_dir() {
        return checkpoint_failure(ReviewErrorCode::WorkspaceMissing);
    }
    if !has_imported_eml(workspace) {
        return checkpoint_failure(ReviewErrorCode::NoEmails);
    }
    if !workspace.join(PILOT_REPORT_REL).is_file() {
        return checkpoint_failure(ReviewErrorCode::PilotRequired);
    }
    if workspace.join(CHECKPOINT_REL).is_file() {
        return checkpoint_failure(ReviewErrorCode::AlreadyApproved);
    }

    let tests = match pipeline::run_pipeline_tests(paths, workspace, tests_timeout) {
        Ok(report) => report,
        Err(RunError::Timeout { seconds }) => {
            return checkpoint_failure_with_message(
                ReviewErrorCode::Timeout,
                format!("The pipeline test suite did not finish within {seconds} seconds."),
            )
        }
        Err(_) => return checkpoint_failure(ReviewErrorCode::InvocationFailed),
    };
    if tests.status != TestStatus::Passed {
        return checkpoint_failure_with_message(
            ReviewErrorCode::TestsFailed,
            format!(
                "The pipeline test suite did not pass ({} passed, {} failed, {} skipped). Approval is blocked and the full run was not started.",
                tests.passed, tests.failed, tests.skipped
            ),
        );
    }

    // Fresh pre-approval audit gate: residual hits anywhere in data/safe block approval.
    let pre_audit = match run_review_script(
        paths,
        &paths.redact_audit_script(),
        workspace,
        audit_timeout,
    ) {
        Ok(result) => result,
        Err(ReviewOutcome::Failure { message, .. }) => {
            return checkpoint_failure_with_message(ReviewErrorCode::AuditFailed, message)
        }
        Err(_) => return checkpoint_failure(ReviewErrorCode::AuditFailed),
    };
    let pre_status = pre_audit
        .value
        .get("status")
        .and_then(|value| value.as_str())
        .unwrap_or("");
    if pre_status == "error" {
        return checkpoint_failure(ReviewErrorCode::AuditFailed);
    }
    let pre_hits = pre_audit
        .value
        .get("hits")
        .and_then(|hits| hits.as_u64())
        .unwrap_or(0);
    if pre_hits > 0 {
        return checkpoint_failure_with_message(
            ReviewErrorCode::AuditHits,
            format!(
                "The Safe Zone audit found {pre_hits} residual private match(es). Approval is blocked until the audit reports 0 hits."
            ),
        );
    }

    let seed_used = seed.unwrap_or_else(generate_seed);
    let args = vec![
        OsString::from("--workspace"),
        workspace.as_os_str().to_os_string(),
        OsString::from("--seed"),
        OsString::from(seed_used.to_string()),
    ];
    let output = match pipeline::run_pipeline_script(
        paths,
        &paths.run_full_script(),
        &args,
        workspace,
        full_run_timeout,
    ) {
        Ok(output) => output,
        Err(RunError::Timeout { seconds }) => {
            return checkpoint_failure_with_message(
                ReviewErrorCode::Timeout,
                format!("The full run did not finish within {seconds} seconds."),
            )
        }
        Err(_) => return checkpoint_failure(ReviewErrorCode::InvocationFailed),
    };
    if output.timed_out {
        return checkpoint_failure_with_message(
            ReviewErrorCode::Timeout,
            format!(
                "The full run did not finish within {} seconds.",
                full_run_timeout.as_secs()
            ),
        );
    }
    let value = match last_json_line(&output.stdout) {
        Ok(value) => value,
        Err(_) => {
            if output.exit_code != Some(0) {
                if let Some(line) = output.safe_failure_line() {
                    return checkpoint_failure_with_message(
                        ReviewErrorCode::InvocationFailed,
                        format!("The full run stopped ({line})."),
                    );
                }
                return checkpoint_failure(ReviewErrorCode::InvocationFailed);
            }
            return checkpoint_failure_with_message(
                ReviewErrorCode::MalformedOutput,
                "The full run returned output that could not be read. No raw mail was displayed."
                    .to_string(),
            );
        }
    };
    let status = value
        .get("status")
        .and_then(|value| value.as_str())
        .unwrap_or("");
    if status == "error" {
        let code_text = value
            .get("code")
            .and_then(|value| value.as_str())
            .unwrap_or("invocation_failed");
        let code = ReviewErrorCode::parse(code_text);
        return match code {
            ReviewErrorCode::AuditHits => {
                let hits = audit_hits_from_value(&value);
                checkpoint_failure_with_message(
                    ReviewErrorCode::AuditHits,
                    format!(
                        "The Safe Zone audit found {hits} residual private match(es) after the full run. Both redacted datasets must audit at 0 hits."
                    ),
                )
            }
            ReviewErrorCode::NoEmails => checkpoint_failure(ReviewErrorCode::NoEmails),
            ReviewErrorCode::SetupMissing => checkpoint_failure(ReviewErrorCode::SetupMissing),
            ReviewErrorCode::SetupInvalid => checkpoint_failure(ReviewErrorCode::SetupInvalid),
            ReviewErrorCode::WorkspaceMissing => {
                checkpoint_failure(ReviewErrorCode::WorkspaceMissing)
            }
            _ => checkpoint_failure(ReviewErrorCode::InvocationFailed),
        };
    }
    if output.exit_code != Some(0) || status != "ok" {
        if let Some(line) = output.safe_failure_line() {
            return checkpoint_failure_with_message(
                ReviewErrorCode::InvocationFailed,
                format!("The full run stopped ({line})."),
            );
        }
        return checkpoint_failure(ReviewErrorCode::InvocationFailed);
    }
    let report: FullRunReport = match serde_json::from_value(value) {
        Ok(report) => report,
        Err(_) => {
            return checkpoint_failure_with_message(
                ReviewErrorCode::MalformedOutput,
                "The full run returned an unreadable report.".to_string(),
            )
        }
    };
    if report.seed != seed_used {
        return checkpoint_failure_with_message(
            ReviewErrorCode::MalformedOutput,
            "The full run report did not record the requested holdout seed.".to_string(),
        );
    }
    if report.audit.hits != 0 {
        return checkpoint_failure_with_message(
            ReviewErrorCode::AuditHits,
            format!(
                "The Safe Zone audit found {} residual private match(es) after the full run. Both redacted datasets must audit at 0 hits.",
                report.audit.hits
            ),
        );
    }
    if tests.status != TestStatus::Passed {
        return checkpoint_failure(ReviewErrorCode::TestsFailed);
    }
    let checkpoint = checkpoint_from_report(&report, &tests, now);
    let checkpoint_path = workspace.join(CHECKPOINT_REL);
    if let Some(parent) = checkpoint_path.parent() {
        if fs::create_dir_all(parent).is_err() {
            return checkpoint_failure(ReviewErrorCode::StoreFailed);
        }
    }
    let serialized = match serde_json::to_string_pretty(&checkpoint) {
        Ok(mut text) => {
            text.push('\n');
            text
        }
        Err(_) => return checkpoint_failure(ReviewErrorCode::StoreFailed),
    };
    if fs::write(&checkpoint_path, serialized).is_err() {
        return checkpoint_failure(ReviewErrorCode::StoreFailed);
    }
    CheckpointOutcome::Approved {
        report,
        tests,
        checkpoint,
    }
}

/// Convenience wrapper used by the Tauri command and contract tests.
pub fn approve_checkpoint1_defaults(
    paths: &PipelinePaths,
    workspace: &Path,
    seed: Option<u64>,
    now: &str,
) -> CheckpointOutcome {
    approve_checkpoint1(
        paths,
        workspace,
        seed,
        now,
        pipeline::TEST_TIMEOUT,
        FULL_RUN_TIMEOUT,
        REVIEW_TIMEOUT,
    )
}
