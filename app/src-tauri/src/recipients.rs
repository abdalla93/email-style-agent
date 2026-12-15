//! Stage 4 recipient categories + people notes workflow seam (ticket 11).
//!
//! The deterministic pipeline scripts (`recipients.py` and `people.py`) run
//! through the bundled embedded interpreter. Only Safe Zone artifacts are read
//! here: `profile/recipients_state.json` (canonical category map + evidence),
//! `profile/recipients.md`, `profile/people.json` (alias-keyed notes), and the
//! index tags updated by `recipients.py`. No output contains names or
//! addresses: the scripts resolve private identities locally and emit aliases
//! + aggregate notes only. Workflow functions are headless-testable against
//! temporary Workspaces; Tauri commands in `lib.rs` are thin wrappers.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::io::ErrorKind;
use std::path::Path;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::pipeline::{self, PipelinePaths, RunError, ScriptRunOutput, VENDOR_HINT};

pub const RECIPIENTS_STATE_REL: &str = "profile/recipients_state.json";
pub const RECIPIENTS_MARKDOWN_REL: &str = "profile/recipients.md";
pub const PEOPLE_REL: &str = "profile/people.json";
pub const RECIPIENTS_TIMEOUT: Duration = Duration::from_secs(120);
pub const STANDARD_CATEGORIES: [&str; 7] = [
    "manager",
    "colleague",
    "client",
    "vendor",
    "friend",
    "official",
    "unknown",
];

// ---------------------------------------------------------------------------
// Error codes / outcome
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecipientsErrorCode {
    MissingBundle,
    WorkspaceMissing,
    NoEmails,
    NoRecipients,
    StateMissing,
    StateInvalid,
    UnknownAlias,
    UnknownCategory,
    CategoryExists,
    InvalidCategory,
    Timeout,
    MalformedOutput,
    InvocationFailed,
    StoreFailed,
}

impl RecipientsErrorCode {
    fn parse(code: &str) -> Self {
        match code {
            "missing_bundle" => Self::MissingBundle,
            "workspace_missing" => Self::WorkspaceMissing,
            "no_emails" => Self::NoEmails,
            "no_recipients" => Self::NoRecipients,
            "state_missing" => Self::StateMissing,
            "state_invalid" => Self::StateInvalid,
            "unknown_alias" => Self::UnknownAlias,
            "unknown_category" => Self::UnknownCategory,
            "category_exists" => Self::CategoryExists,
            "invalid_category" => Self::InvalidCategory,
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
                "The bundled Python interpreter, required wheels, or pipeline scripts are missing, so recipient categories cannot run.",
                VENDOR_HINT,
            ),
            Self::WorkspaceMissing => (
                "Workspace not ready",
                "Finish Workspace setup before working with recipient categories.",
                "Complete the Workspace setup steps, then open Recipients again.",
            ),
            Self::NoEmails => (
                "No redacted Safe Zone emails found",
                "There are no redacted learning emails in data/safe/emails_redacted.jsonl yet.",
                "Run the pilot, approve Checkpoint 1, and finish the full redaction run before inferring recipient categories.",
            ),
            Self::NoRecipients => (
                "No Recipient Aliases found",
                "The redacted emails do not carry any Recipient Aliases yet.",
                "Re-run the pilot/full redaction run, then infer recipient categories again.",
            ),
            Self::StateMissing => (
                "No recipient categories inferred yet",
                "Run inference first to create the canonical category state.",
                "Choose Infer categories on the Recipients screen, then confirm, rename, or adjust categories.",
            ),
            Self::StateInvalid => (
                "Recipient category state could not be read",
                "The profile/recipients_state.json file is not valid. Nothing was overwritten.",
                "Fix or remove the state file, then run inference again.",
            ),
            Self::UnknownAlias => (
                "Unknown Recipient Alias",
                "That Recipient Alias is not in the current category state.",
                "Reload the Recipients screen and try again.",
            ),
            Self::UnknownCategory => (
                "Unknown Recipient Category",
                "That category is not in the current category state.",
                "Reload the Recipients screen and pick an existing category.",
            ),
            Self::CategoryExists => (
                "Category name already in use",
                "Another category already has that name; categories cannot be merged by renaming.",
                "Choose a different name, or reassign aliases individually with the category selector.",
            ),
            Self::InvalidCategory => (
                "Invalid category name",
                "Category names must be 1-40 characters, start with a letter or number, and use only letters, numbers, spaces, - & ' or .",
                "Enter a different name. Reserved names (unknown, uncategorized) cannot be used.",
            ),
            Self::Timeout => (
                "Recipient categories step timed out",
                "The pipeline script did not finish in time.",
                "Try again. For very large exports, check that the pipeline is healthy in Diagnostics.",
            ),
            Self::MalformedOutput => (
                "Unexpected pipeline output",
                "The pipeline script returned output that could not be read. No raw mail was displayed.",
                "Run Diagnostics to verify the bundled pipeline, then try again.",
            ),
            Self::InvocationFailed => (
                "Recipient categories step could not run",
                "The pipeline stopped before returning a usable result.",
                "Open Diagnostics to verify the bundled Python pipeline, then try again.",
            ),
            Self::StoreFailed => (
                "Recipient category files could not be saved",
                "The recipient state, Markdown, people notes, or index tags could not be written.",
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
pub enum RecipientsOutcome {
    Updated { snapshot: RecipientsSnapshot },
    Failure {
        code: RecipientsErrorCode,
        title: String,
        message: String,
        hint: String,
    },
}

pub fn failure(code: RecipientsErrorCode) -> RecipientsOutcome {
    let (title, message, hint) = code.presentation();
    RecipientsOutcome::Failure {
        code,
        title: title.to_string(),
        message: message.to_string(),
        hint: hint.to_string(),
    }
}

pub fn failure_with_message(code: RecipientsErrorCode, message: String) -> RecipientsOutcome {
    let (title, _default_message, hint) = code.presentation();
    RecipientsOutcome::Failure {
        code,
        title: title.to_string(),
        message,
        hint: hint.to_string(),
    }
}

// ---------------------------------------------------------------------------
// Public snapshot types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecipientNotesView {
    pub language: String,
    #[serde(default)]
    pub languages: BTreeMap<String, u32>,
    pub register: String,
    pub greeting_pattern: String,
    pub signoff_pattern: String,
    pub status: String,
    pub identity_resolved: bool,
    #[serde(default)]
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecipientAliasView {
    pub alias: String,
    pub category: String,
    pub inferred_category: String,
    pub confirmed: bool,
    pub source: String,
    pub confidence: String,
    pub status: String,
    pub email_count: u32,
    pub domain_type: String,
    #[serde(default)]
    pub languages: BTreeMap<String, u32>,
    #[serde(default)]
    pub evidence: Vec<String>,
    #[serde(default)]
    pub notes: Option<RecipientNotesView>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecipientCategoryView {
    pub label: String,
    #[serde(default)]
    pub aliases: Vec<String>,
    pub alias_count: u32,
    pub email_count: u32,
    pub confidence: String,
    pub status: String,
    pub confirmed: bool,
    #[serde(default)]
    pub evidence: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecipientsSnapshot {
    pub workspace_path: String,
    pub has_state: bool,
    pub has_people: bool,
    pub state_path: String,
    pub markdown_path: String,
    pub people_path: String,
    pub markdown: Option<String>,
    pub generated_at: Option<String>,
    pub updated_at: Option<String>,
    pub people_generated_at: Option<String>,
    pub people_no_data: bool,
    pub problem: Option<String>,
    pub standard_categories: Vec<String>,
    pub categories: Vec<RecipientCategoryView>,
    pub aliases: Vec<RecipientAliasView>,
    pub total_aliases: u32,
    pub total_emails: u32,
}

// ---------------------------------------------------------------------------
// On-disk Safe Zone profile shapes
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct StoredAlias {
    #[serde(default)]
    alias: String,
    #[serde(default)]
    inferred_category: String,
    #[serde(default)]
    category: String,
    #[serde(default)]
    source: String,
    #[serde(default)]
    confirmed: bool,
    #[serde(default)]
    confidence: String,
    #[serde(default)]
    status: String,
    #[serde(default)]
    email_count: u32,
    #[serde(default)]
    domain_type: String,
    #[serde(default)]
    languages: BTreeMap<String, u32>,
    #[serde(default)]
    evidence: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct StoredCategory {
    #[serde(default)]
    label: String,
    #[serde(default)]
    aliases: Vec<String>,
    #[serde(default)]
    alias_count: u32,
    #[serde(default)]
    email_count: u32,
    #[serde(default)]
    confidence: String,
    #[serde(default)]
    status: String,
    #[serde(default)]
    confirmed: bool,
    #[serde(default)]
    evidence: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct StoredState {
    #[serde(default)]
    generated_at: String,
    #[serde(default)]
    updated_at: String,
    #[serde(default)]
    aliases: BTreeMap<String, StoredAlias>,
    #[serde(default)]
    categories: Vec<StoredCategory>,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct StoredPersonNotes {
    #[serde(default)]
    language: String,
    #[serde(default)]
    languages: BTreeMap<String, u32>,
    #[serde(default)]
    register: String,
    #[serde(default)]
    greeting_pattern: String,
    #[serde(default)]
    signoff_pattern: String,
    #[serde(default)]
    status: String,
    #[serde(default)]
    identity_resolved: bool,
    #[serde(default)]
    notes: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct StoredPeopleFile {
    #[serde(default)]
    generated_at: String,
    #[serde(default)]
    no_data: bool,
    #[serde(default)]
    people: BTreeMap<String, StoredPersonNotes>,
}

fn optional_nonempty(value: String) -> Option<String> {
    if value.trim().is_empty() {
        None
    } else {
        Some(value)
    }
}

/// Read the Safe Zone recipients snapshot from the Workspace profile files.
pub fn get_recipients_snapshot(workspace: &Path) -> RecipientsSnapshot {
    let mut problem: Option<String> = None;
    let mut has_state = false;
    let mut generated_at: Option<String> = None;
    let mut updated_at: Option<String> = None;
    let mut categories: Vec<RecipientCategoryView> = Vec::new();
    let mut aliases: Vec<RecipientAliasView> = Vec::new();

    match fs::read_to_string(workspace.join(RECIPIENTS_STATE_REL)) {
        Ok(text) => match serde_json::from_str::<StoredState>(&text) {
            Ok(state) => {
                has_state = true;
                generated_at = optional_nonempty(state.generated_at);
                updated_at = optional_nonempty(state.updated_at);
                categories = state
                    .categories
                    .into_iter()
                    .filter(|category| !category.label.trim().is_empty())
                    .map(|category| RecipientCategoryView {
                        label: category.label,
                        aliases: category.aliases,
                        alias_count: category.alias_count,
                        email_count: category.email_count,
                        confidence: category.confidence,
                        status: category.status,
                        confirmed: category.confirmed,
                        evidence: category.evidence,
                    })
                    .collect();
                for (alias_key, entry) in state.aliases {
                    aliases.push(RecipientAliasView {
                        alias: if entry.alias.trim().is_empty() {
                            alias_key
                        } else {
                            entry.alias
                        },
                        category: entry.category,
                        inferred_category: entry.inferred_category,
                        confirmed: entry.confirmed,
                        source: entry.source,
                        confidence: entry.confidence,
                        status: entry.status,
                        email_count: entry.email_count,
                        domain_type: entry.domain_type,
                        languages: entry.languages,
                        evidence: entry.evidence,
                        notes: None,
                    });
                }
            }
            Err(_) => {
                problem = Some(
                    "The recipient categories state file could not be read. Run inference again."
                        .to_string(),
                );
            }
        },
        Err(err) if err.kind() == ErrorKind::NotFound => {}
        Err(_) => {
            problem = Some("The recipient categories state file could not be read.".to_string());
        }
    }

    let mut has_people = false;
    let mut people_generated_at: Option<String> = None;
    let mut people_no_data = false;
    let mut people_by_alias: BTreeMap<String, RecipientNotesView> = BTreeMap::new();
    match fs::read_to_string(workspace.join(PEOPLE_REL)) {
        Ok(text) => match serde_json::from_str::<StoredPeopleFile>(&text) {
            Ok(people) => {
                has_people = true;
                people_generated_at = optional_nonempty(people.generated_at);
                people_no_data = people.no_data;
                for (alias, notes) in people.people {
                    people_by_alias.insert(
                        alias,
                        RecipientNotesView {
                            language: notes.language,
                            languages: notes.languages,
                            register: notes.register,
                            greeting_pattern: notes.greeting_pattern,
                            signoff_pattern: notes.signoff_pattern,
                            status: notes.status,
                            identity_resolved: notes.identity_resolved,
                            notes: notes.notes,
                        },
                    );
                }
            }
            Err(_) => {
                if problem.is_none() {
                    problem = Some(
                        "The people notes file could not be read. Run inference again.".to_string(),
                    );
                }
            }
        },
        Err(err) if err.kind() == ErrorKind::NotFound => {}
        Err(_) => {
            if problem.is_none() {
                problem = Some("The people notes file could not be read.".to_string());
            }
        }
    }

    for alias in aliases.iter_mut() {
        alias.notes = people_by_alias.remove(&alias.alias);
    }

    let markdown = match fs::read_to_string(workspace.join(RECIPIENTS_MARKDOWN_REL)) {
        Ok(text) => Some(text),
        Err(err) if err.kind() == ErrorKind::NotFound => None,
        Err(_) => {
            if problem.is_none() {
                problem = Some("The recipients Markdown file could not be read.".to_string());
            }
            None
        }
    };

    let total_aliases = aliases.len() as u32;
    let total_emails = aliases.iter().map(|entry| entry.email_count).sum();

    RecipientsSnapshot {
        workspace_path: workspace.to_string_lossy().into_owned(),
        has_state,
        has_people,
        state_path: RECIPIENTS_STATE_REL.to_string(),
        markdown_path: RECIPIENTS_MARKDOWN_REL.to_string(),
        people_path: PEOPLE_REL.to_string(),
        markdown,
        generated_at,
        updated_at,
        people_generated_at,
        people_no_data,
        problem,
        standard_categories: STANDARD_CATEGORIES
            .iter()
            .map(|item| (*item).to_string())
            .collect(),
        categories,
        aliases,
        total_aliases,
        total_emails,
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

fn run_error_outcome(error: RunError, label: &str) -> RecipientsOutcome {
    match error {
        RunError::Timeout { seconds } => failure_with_message(
            RecipientsErrorCode::Timeout,
            format!("The {label} step did not finish within {seconds} seconds."),
        ),
        RunError::Invocation(_) => failure(RecipientsErrorCode::InvocationFailed),
        RunError::Malformed(detail) => {
            if detail.is_empty() {
                failure(RecipientsErrorCode::MalformedOutput)
            } else {
                failure_with_message(
                    RecipientsErrorCode::MalformedOutput,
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
) -> Result<Value, RecipientsOutcome> {
    let output = match pipeline::run_pipeline_script(paths, script, args, workspace, timeout) {
        Ok(output) => output,
        Err(error) => return Err(run_error_outcome(error, label)),
    };
    if output.timed_out {
        return Err(failure_with_message(
            RecipientsErrorCode::Timeout,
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
                failure_with_message(RecipientsErrorCode::MalformedOutput, message)
            } else {
                failure_with_message(RecipientsErrorCode::InvocationFailed, detail)
            });
        }
    };
    let status_text = parsed
        .get("status")
        .and_then(Value::as_str)
        .unwrap_or("");
    if status_text == "error" {
        let code_text = parsed
            .get("code")
            .and_then(Value::as_str)
            .unwrap_or("invocation_failed");
        return Err(failure(RecipientsErrorCode::parse(code_text)));
    }
    if output.exit_code != Some(0) {
        let detail = safe_failure_detail(&output);
        return Err(if detail.is_empty() {
            failure(RecipientsErrorCode::InvocationFailed)
        } else {
            failure_with_message(RecipientsErrorCode::InvocationFailed, detail)
        });
    }
    if status_text != "ok" {
        return Err(failure(RecipientsErrorCode::MalformedOutput));
    }
    Ok(parsed)
}

fn recipients_args(workspace: &Path, now: &str, action: &str) -> Vec<OsString> {
    vec![
        OsString::from("--workspace"),
        workspace.as_os_str().to_os_string(),
        OsString::from("--action"),
        OsString::from(action),
        OsString::from("--now"),
        OsString::from(now),
    ]
}

fn run_mutation(
    paths: &PipelinePaths,
    workspace: &Path,
    now: &str,
    action: &str,
    extra: Vec<(&str, String)>,
) -> RecipientsOutcome {
    if let Err(missing) = pipeline::verify_bundle(paths) {
        return failure_with_message(RecipientsErrorCode::MissingBundle, missing.message);
    }
    if !workspace.is_dir() {
        return failure(RecipientsErrorCode::WorkspaceMissing);
    }
    let mut args = recipients_args(workspace, now, action);
    for (flag, value) in extra {
        args.push(OsString::from(flag));
        args.push(OsString::from(value));
    }
    let script = paths.recipients_script();
    if let Err(outcome) = run_json_script(
        paths,
        &script,
        &args,
        workspace,
        RECIPIENTS_TIMEOUT,
        "recipient categories",
    ) {
        return outcome;
    }
    RecipientsOutcome::Updated {
        snapshot: get_recipients_snapshot(workspace),
    }
}

// ---------------------------------------------------------------------------
// Workflow
// ---------------------------------------------------------------------------

/// Infer Recipient Categories from Safe Zone aggregates + domain TYPE metadata,
/// write profile/recipients_state.json + profile/recipients.md, tag the Safe
/// Zone index, and generate per-alias people notes via people.py.
pub fn run_recipients_inference(
    paths: &PipelinePaths,
    workspace: &Path,
    now: &str,
) -> RecipientsOutcome {
    if let Err(missing) = pipeline::verify_bundle(paths) {
        return failure_with_message(RecipientsErrorCode::MissingBundle, missing.message);
    }
    if !workspace.is_dir() {
        return failure(RecipientsErrorCode::WorkspaceMissing);
    }
    let recipients_script = paths.recipients_script();
    let args = recipients_args(workspace, now, "infer");
    if let Err(outcome) = run_json_script(
        paths,
        &recipients_script,
        &args,
        workspace,
        RECIPIENTS_TIMEOUT,
        "recipient categories",
    ) {
        return outcome;
    }
    let people_script = paths.people_script();
    let people_args = vec![
        OsString::from("--workspace"),
        workspace.as_os_str().to_os_string(),
        OsString::from("--now"),
        OsString::from(now),
    ];
    if let Err(outcome) = run_json_script(
        paths,
        &people_script,
        &people_args,
        workspace,
        RECIPIENTS_TIMEOUT,
        "people notes",
    ) {
        return outcome;
    }
    RecipientsOutcome::Updated {
        snapshot: get_recipients_snapshot(workspace),
    }
}

pub fn confirm_recipient_category(
    paths: &PipelinePaths,
    workspace: &Path,
    category: &str,
    now: &str,
) -> RecipientsOutcome {
    run_mutation(
        paths,
        workspace,
        now,
        "confirm",
        vec![("--category", category.to_string())],
    )
}

pub fn rename_recipient_category(
    paths: &PipelinePaths,
    workspace: &Path,
    from: &str,
    to: &str,
    now: &str,
) -> RecipientsOutcome {
    run_mutation(
        paths,
        workspace,
        now,
        "rename",
        vec![
            ("--from", from.to_string()),
            ("--to", to.to_string()),
        ],
    )
}

pub fn assign_recipient_alias_category(
    paths: &PipelinePaths,
    workspace: &Path,
    alias: &str,
    category: &str,
    now: &str,
) -> RecipientsOutcome {
    run_mutation(
        paths,
        workspace,
        now,
        "assign",
        vec![
            ("--alias", alias.to_string()),
            ("--category", category.to_string()),
        ],
    )
}
