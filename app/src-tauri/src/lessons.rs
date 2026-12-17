//! Stage 8 Lessons workflow seam (ticket 20).
//!
//! All deterministic Lesson derivation, conflict handling, snapshots, and
//! CHANGELOG updates live in `pipeline/scripts/lessons.py`. This module runs
//! the script through the bundled embedded interpreter, exposes the Safe Zone
//! Lessons view (active rules with provenance + pending confirmation
//! questions), and confirms/declines a pending "Should I remember this as a
//! general preference?" question.

use std::ffi::OsString;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::pipeline::{self, PipelinePaths, RunError, ScriptRunOutput, VENDOR_HINT};

pub const LESSONS_TIMEOUT: Duration = Duration::from_secs(120);
pub const PRIVATE_LEARNING_REL: &str = "data/private/learning";
pub const LESSONS_REL: &str = "profile/lessons.md";
pub const LESSONS_STATE_REL: &str = "profile/lessons_state.json";
pub const CHANGELOG_REL: &str = "profile/CHANGELOG.md";
const MAX_QUESTION_ID_CHARS: usize = 160;

static LESSONS_COUNTER: AtomicU64 = AtomicU64::new(0);

// ---------------------------------------------------------------------------
// Public view types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct LessonProvenanceView {
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub edit_id: String,
    #[serde(default)]
    pub mode: String,
    #[serde(default)]
    pub reason: String,
    #[serde(default)]
    pub occurrences: u32,
    #[serde(default)]
    pub first_seen_at: String,
    #[serde(default)]
    pub last_seen_at: String,
    #[serde(default)]
    pub explicit_marker: bool,
    #[serde(default)]
    pub edit_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct LessonRuleView {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub lang: String,
    #[serde(default)]
    pub topic_key: String,
    #[serde(default)]
    pub pattern_key: String,
    #[serde(default)]
    pub active: bool,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub updated_at: String,
    #[serde(default)]
    pub provenance: LessonProvenanceView,
    #[serde(default)]
    pub supersedes: Vec<String>,
    #[serde(default)]
    pub superseded_by: Option<String>,
    #[serde(default)]
    pub superseded_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct LessonPendingQuestionView {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub question: String,
    #[serde(default)]
    pub proposed_rule: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub lang: String,
    #[serde(default)]
    pub topic_key: String,
    #[serde(default)]
    pub pattern_key: String,
    #[serde(default)]
    pub edit_id: String,
    #[serde(default)]
    pub mode: String,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub occurrences: u32,
    #[serde(default)]
    pub status: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct LessonLogEntryView {
    #[serde(default)]
    pub at: String,
    #[serde(default)]
    pub edit_id: String,
    #[serde(default)]
    pub mode: String,
    #[serde(default)]
    pub outcome: String,
    #[serde(default)]
    pub reason: Option<String>,
    #[serde(default)]
    pub pattern_key: Option<String>,
    #[serde(default)]
    pub proposed_rule: Option<String>,
    #[serde(default)]
    pub rule_id: Option<String>,
    #[serde(default)]
    pub question_id: Option<String>,
    #[serde(default)]
    pub conflicts: Vec<String>,
    #[serde(default)]
    pub summary: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct LessonConflictSupersededView {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct LessonConflictView {
    #[serde(default)]
    pub superseded: Vec<LessonConflictSupersededView>,
    #[serde(default)]
    pub newer_wins: bool,
}

/// Payload embedded in the Edit learning result so the UI can show a pending
/// "Should I remember this as a general preference?" prompt immediately.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct LearningLessonView {
    #[serde(default)]
    pub action: String,
    #[serde(default)]
    pub outcome: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub rule: Option<LessonRuleView>,
    #[serde(default)]
    pub pending_question: Option<LessonPendingQuestionView>,
    #[serde(default)]
    pub conflict: Option<LessonConflictView>,
    #[serde(default)]
    pub logged_only: bool,
    #[serde(default)]
    pub snapshot_path: String,
    #[serde(default)]
    pub log_path: String,
    #[serde(default)]
    pub lessons_path: String,
    #[serde(default)]
    pub state_error: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct LessonCountsView {
    #[serde(default)]
    pub active_rules: u32,
    #[serde(default)]
    pub pending: u32,
    #[serde(default)]
    pub logged: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct LessonPathsView {
    #[serde(default)]
    pub lessons: String,
    #[serde(default)]
    pub state: String,
    #[serde(default)]
    pub changelog: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct LessonsView {
    #[serde(default)]
    pub has_state: bool,
    #[serde(default)]
    pub updated_at: String,
    #[serde(default)]
    pub rules: Vec<LessonRuleView>,
    #[serde(default)]
    pub inactive_rules: Vec<LessonRuleView>,
    #[serde(default)]
    pub pending: Vec<LessonPendingQuestionView>,
    #[serde(default)]
    pub log: Vec<LessonLogEntryView>,
    #[serde(default)]
    pub resolved_questions: Vec<Value>,
    #[serde(default)]
    pub markdown: String,
    #[serde(default)]
    pub question_text: String,
    #[serde(default)]
    pub counts: LessonCountsView,
    #[serde(default)]
    pub paths: LessonPathsView,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LessonsSnapshot {
    pub workspace_path: String,
    pub has_state: bool,
    pub updated_at: String,
    pub rules: Vec<LessonRuleView>,
    pub inactive_rules: Vec<LessonRuleView>,
    pub pending: Vec<LessonPendingQuestionView>,
    pub log: Vec<LessonLogEntryView>,
    pub markdown: String,
    pub question_text: String,
    pub counts: LessonCountsView,
    pub paths: LessonPathsView,
    pub problem: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct LessonConfirmInput {
    pub question_id: String,
    pub decision: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct LessonConfirmResult {
    #[serde(default)]
    pub action: String,
    #[serde(default)]
    pub decision: String,
    #[serde(default)]
    pub outcome: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub rule: Option<LessonRuleView>,
    #[serde(default)]
    pub pending_question: Option<LessonPendingQuestionView>,
    #[serde(default)]
    pub conflict: Option<LessonConflictView>,
    #[serde(default)]
    pub snapshot_path: String,
    #[serde(default)]
    pub changelog_path: String,
    #[serde(default)]
    pub lessons_path: String,
    #[serde(default)]
    pub log_path: String,
}

// ---------------------------------------------------------------------------
// Errors / outcomes
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LessonsErrorCode {
    MissingBundle,
    WorkspaceMissing,
    InvalidRequest,
    StateInvalid,
    UnknownQuestion,
    InvalidDecision,
    Timeout,
    MalformedOutput,
    InvocationFailed,
    StoreFailed,
}

impl LessonsErrorCode {
    fn parse(raw: &str) -> Self {
        match raw {
            "missing_bundle" => Self::MissingBundle,
            "workspace_missing" => Self::WorkspaceMissing,
            "state_invalid" | "read_failed" => Self::StateInvalid,
            "unknown_question" => Self::UnknownQuestion,
            "invalid_decision" => Self::InvalidDecision,
            "invalid_payload" | "invalid_request" => Self::InvalidRequest,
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
                "The bundled helpers are missing, so What I've learned cannot run.",
                VENDOR_HINT,
            ),
            Self::WorkspaceMissing => (
                "Your folder isn't ready yet",
                "Finish setting up your folder before viewing what you've learned.",
                "Finish setting up your folder, then open What I've learned again.",
            ),
            Self::InvalidRequest => (
                "Learned preference request is incomplete",
                "A valid learned preference confirmation is required.",
                "Reload What I've learned and try again.",
            ),
            Self::StateInvalid => (
                "Learned preferences could not be read",
                "The learned preferences file is not valid. Nothing was overwritten.",
                "Fix or remove the learned preferences file, then reload What I've learned.",
            ),
            Self::UnknownQuestion => (
                "Learned preference question not found",
                "That confirmation question is no longer pending.",
                "Reload What I've learned to see the current questions.",
            ),
            Self::InvalidDecision => (
                "Invalid learned preference decision",
                "Only accept or decline can be chosen for a pending learned preference question.",
                "Choose Remember as a general preference or Keep as log only.",
            ),
            Self::Timeout => (
                "Learned preferences step timed out",
                "A local pipeline step did not finish in time.",
                "Try again. If it keeps timing out, check Diagnostics.",
            ),
            Self::MalformedOutput => (
                "Unexpected learned preferences output",
                "The check returned output that could not be read. No private data was shown.",
                "Run Diagnostics to verify the bundled pipeline, then try again.",
            ),
            Self::InvocationFailed => (
                "Learned preferences step could not run",
                "The pipeline stopped before returning a usable result.",
                "Open Diagnostics to verify the bundled Python pipeline, then try again.",
            ),
            Self::StoreFailed => (
                "Learned preferences could not be saved",
                "The learned preferences, restore point, or history could not be saved.",
                "Check that your folder is writable, then try again.",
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
pub enum LessonsSnapshotOutcome {
    Snapshot {
        snapshot: LessonsSnapshot,
    },
    Failure {
        code: LessonsErrorCode,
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
pub enum LessonConfirmOutcome {
    Completed {
        result: LessonConfirmResult,
        snapshot: LessonsSnapshot,
    },
    Invalid {
        field: String,
        message: String,
    },
    Failure {
        code: LessonsErrorCode,
        title: String,
        message: String,
        hint: String,
    },
}

fn failure_snapshot(code: LessonsErrorCode) -> LessonsSnapshotOutcome {
    let (title, message, hint) = code.presentation();
    LessonsSnapshotOutcome::Failure {
        code,
        title: title.to_string(),
        message: message.to_string(),
        hint: hint.to_string(),
    }
}

fn failure_confirm(code: LessonsErrorCode) -> LessonConfirmOutcome {
    let (title, message, hint) = code.presentation();
    LessonConfirmOutcome::Failure {
        code,
        title: title.to_string(),
        message: message.to_string(),
        hint: hint.to_string(),
    }
}

fn failure_confirm_with_message(code: LessonsErrorCode, message: String) -> LessonConfirmOutcome {
    let (title, _default_message, hint) = code.presentation();
    LessonConfirmOutcome::Failure {
        code,
        title: title.to_string(),
        message,
        hint: hint.to_string(),
    }
}

pub fn unexpected_snapshot_failure() -> LessonsSnapshotOutcome {
    failure_snapshot(LessonsErrorCode::InvocationFailed)
}

pub fn snapshot_failure_with_message(
    code: LessonsErrorCode,
    message: String,
) -> LessonsSnapshotOutcome {
    let (title, _default_message, hint) = code.presentation();
    LessonsSnapshotOutcome::Failure {
        code,
        title: title.to_string(),
        message,
        hint: hint.to_string(),
    }
}

pub fn unexpected_confirm_failure() -> LessonConfirmOutcome {
    failure_confirm(LessonsErrorCode::InvocationFailed)
}

pub fn confirm_failure_with_message(
    code: LessonsErrorCode,
    message: String,
) -> LessonConfirmOutcome {
    failure_confirm_with_message(code, message)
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

fn run_lessons_script(
    paths: &PipelinePaths,
    workspace: &Path,
    args: &[OsString],
    timeout: Duration,
    label: &str,
) -> Result<Value, (LessonsErrorCode, String)> {
    let script = paths.lessons_script();
    let output = match pipeline::run_pipeline_script(paths, &script, args, workspace, timeout) {
        Ok(output) => output,
        Err(RunError::Timeout { seconds }) => {
            return Err((
                LessonsErrorCode::Timeout,
                format!("The {label} step did not finish within {seconds} seconds."),
            ));
        }
        Err(RunError::Invocation(_)) => {
            return Err((LessonsErrorCode::InvocationFailed, String::new()));
        }
        Err(RunError::Malformed(detail)) => {
            return Err((
                LessonsErrorCode::MalformedOutput,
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
            LessonsErrorCode::Timeout,
            format!(
                "The {label} step did not finish within {} seconds.",
                timeout.as_secs()
            ),
        ));
    }
    let Some(parsed) = last_json_line(&output.stdout) else {
        let detail = safe_failure_detail(&output);
        return Err(if detail.is_empty() {
            (
                LessonsErrorCode::MalformedOutput,
                "The pipeline script returned no usable output.".to_string(),
            )
        } else {
            (LessonsErrorCode::InvocationFailed, detail)
        });
    };
    let status = parsed.get("status").and_then(Value::as_str).unwrap_or("");
    if status == "error" {
        let code = parsed
            .get("code")
            .and_then(Value::as_str)
            .unwrap_or("invocation_failed");
        return Err((LessonsErrorCode::parse(code), String::new()));
    }
    if output.exit_code != Some(0) {
        let detail = safe_failure_detail(&output);
        return Err(if detail.is_empty() {
            (LessonsErrorCode::InvocationFailed, String::new())
        } else {
            (LessonsErrorCode::InvocationFailed, detail)
        });
    }
    if status != "ok" {
        return Err((LessonsErrorCode::MalformedOutput, String::new()));
    }
    Ok(parsed)
}

fn snapshot_from_view(workspace: &Path, view: LessonsView) -> LessonsSnapshot {
    LessonsSnapshot {
        workspace_path: workspace.to_string_lossy().into_owned(),
        has_state: view.has_state,
        updated_at: view.updated_at,
        rules: view.rules,
        inactive_rules: view.inactive_rules,
        pending: view.pending,
        log: view.log,
        markdown: view.markdown,
        question_text: view.question_text,
        counts: view.counts,
        paths: view.paths,
        problem: None,
    }
}

pub fn get_lessons_snapshot(paths: &PipelinePaths, workspace: &Path) -> LessonsSnapshotOutcome {
    if !workspace.is_dir() {
        return failure_snapshot(LessonsErrorCode::WorkspaceMissing);
    }
    if let Err(missing) = pipeline::verify_bundle(paths) {
        return LessonsSnapshotOutcome::Failure {
            code: LessonsErrorCode::MissingBundle,
            title: LessonsErrorCode::MissingBundle.presentation().0.to_string(),
            message: missing.message,
            hint: VENDOR_HINT.to_string(),
        };
    }
    let args: Vec<OsString> = vec![
        "--workspace".into(),
        workspace.as_os_str().to_os_string(),
        "--action".into(),
        "show".into(),
    ];
    match run_lessons_script(paths, workspace, &args, LESSONS_TIMEOUT, "Lessons view") {
        Ok(payload) => {
            let Some(view_value) = payload.get("view").cloned() else {
                return failure_snapshot(LessonsErrorCode::MalformedOutput);
            };
            match serde_json::from_value::<LessonsView>(view_value) {
                Ok(view) => LessonsSnapshotOutcome::Snapshot {
                    snapshot: snapshot_from_view(workspace, view),
                },
                Err(_) => failure_snapshot(LessonsErrorCode::MalformedOutput),
            }
        }
        Err((code, detail)) => {
            if detail.is_empty() {
                failure_snapshot(code)
            } else {
                match failure_snapshot(code) {
                    LessonsSnapshotOutcome::Failure {
                        code, title, hint, ..
                    } => LessonsSnapshotOutcome::Failure {
                        code,
                        title,
                        message: detail,
                        hint,
                    },
                    other => other,
                }
            }
        }
    }
}

fn validate_confirm(input: &LessonConfirmInput) -> Result<(String, String), (String, String)> {
    let question_id = input.question_id.trim().to_string();
    if question_id.is_empty()
        || question_id.chars().count() > MAX_QUESTION_ID_CHARS
        || question_id.chars().any(|ch| ch.is_control())
    {
        return Err((
            "questionId".to_string(),
            "A valid pending learned preference question id is required.".to_string(),
        ));
    }
    let decision = input.decision.trim().to_lowercase();
    if !matches!(decision.as_str(), "accept" | "decline") {
        return Err((
            "decision".to_string(),
            "Choose accept (remember as a general preference) or decline (keep as log only)."
                .to_string(),
        ));
    }
    Ok((question_id, decision))
}

/// Accept or decline a pending "Should I remember this as a general
/// preference?" question. Accept turns the proposal into an active rule
/// (resolving conflicts in favor of the newer rule + noting it in CHANGELOG);
/// decline is the log-only path and leaves profile/lessons.md untouched.
pub fn confirm_lesson_question(
    paths: &PipelinePaths,
    workspace: &Path,
    input: &LessonConfirmInput,
    now: &str,
) -> LessonConfirmOutcome {
    let (question_id, decision) = match validate_confirm(input) {
        Ok(value) => value,
        Err((field, message)) => return LessonConfirmOutcome::Invalid { field, message },
    };
    if !workspace.is_dir() {
        return failure_confirm(LessonsErrorCode::WorkspaceMissing);
    }
    if let Err(missing) = pipeline::verify_bundle(paths) {
        return failure_confirm_with_message(LessonsErrorCode::MissingBundle, missing.message);
    }
    let private_dir = workspace.join(PRIVATE_LEARNING_REL);
    if fs::create_dir_all(&private_dir).is_err() {
        return failure_confirm(LessonsErrorCode::StoreFailed);
    }
    let input_path = private_dir.join(format!(
        "lesson-confirm-{}-{}.json",
        std::process::id(),
        LESSONS_COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    let payload = json!({"questionId": question_id, "decision": decision});
    if fs::write(
        &input_path,
        serde_json::to_string(&payload).unwrap_or_default(),
    )
    .is_err()
    {
        return failure_confirm_with_message(
            LessonsErrorCode::StoreFailed,
            "The learned preference confirmation input could not be prepared on this PC."
                .to_string(),
        );
    }
    let args: Vec<OsString> = vec![
        "--workspace".into(),
        workspace.as_os_str().to_os_string(),
        "--action".into(),
        "confirm".into(),
        "--input-file".into(),
        input_path.as_os_str().to_os_string(),
        "--now".into(),
        now.into(),
    ];
    let result = run_lessons_script(
        paths,
        workspace,
        &args,
        LESSONS_TIMEOUT,
        "Learned preference confirmation",
    );
    let _ = fs::remove_file(&input_path);
    let payload = match result {
        Ok(payload) => payload,
        Err((code, detail)) => {
            return if detail.is_empty() {
                failure_confirm(code)
            } else {
                failure_confirm_with_message(code, detail)
            };
        }
    };
    let Some(result_value) = payload.get("result").cloned() else {
        return failure_confirm(LessonsErrorCode::MalformedOutput);
    };
    let parsed = match serde_json::from_value::<LessonConfirmResult>(result_value) {
        Ok(parsed) => parsed,
        Err(_) => return failure_confirm(LessonsErrorCode::MalformedOutput),
    };
    let snapshot = match get_lessons_snapshot(paths, workspace) {
        LessonsSnapshotOutcome::Snapshot { snapshot } => snapshot,
        LessonsSnapshotOutcome::Failure {
            code,
            title,
            message,
            hint,
        } => {
            return LessonConfirmOutcome::Failure {
                code,
                title,
                message,
                hint,
            };
        }
    };
    LessonConfirmOutcome::Completed {
        result: parsed,
        snapshot,
    }
}
