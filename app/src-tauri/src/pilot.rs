//! Stage 2 pilot workflow seam (ticket 07).
//!
//! "Run pilot" runs the bundled pipeline test suite first, then executes
//! `pipeline/scripts/run_pilot.py` through the embedded Python interpreter over
//! a seeded random sample of imported `.eml` files (~50 by default). The
//! script parses, redacts, and audits locally and returns a safe JSON report
//! with aggregate counts and up to 10 random *redacted* samples. Raw mail is
//! never returned to the frontend, logged, or placed in the Safe Zone.
//!
//! The workflow seam (`run_pilot`) is headless-testable against temporary
//! Workspaces with synthetic `.eml` fixtures; Tauri commands are thin wrappers.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::path::Path;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::pipeline::{
    self, PipelinePaths, PipelineTestReport, RunError, ScriptRunOutput, TestStatus, VENDOR_HINT,
};

pub const PILOT_DEFAULT_LIMIT: u32 = 50;
pub const PILOT_DEFAULT_SAMPLES: u32 = 10;
pub const PILOT_TIMEOUT: Duration = Duration::from_secs(180);
pub const EML_ROOT_REL: &str = "data/private/eml";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PilotLanguageCounts {
    pub en: u32,
    pub ar: u32,
    pub mixed: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PilotDateRange {
    pub from: Option<String>,
    pub to: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PilotAuditReport {
    pub hits: u32,
    pub categories: BTreeMap<String, u32>,
    pub scanned_files: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PilotRedactedSample {
    pub id: String,
    pub language: String,
    pub subject: String,
    pub greeting: String,
    pub body: String,
    pub signoff: String,
    pub incoming_text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PilotRedactionSummary {
    pub placeholders: BTreeMap<String, u32>,
    pub candidates: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PilotPaths {
    pub parsed_raw: String,
    pub emails_redacted: String,
    pub report: String,
    pub side_by_side: String,
    pub candidates: String,
    pub names: String,
    pub placeholder_map: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PilotReport {
    pub seed: u64,
    pub limit: Option<u32>,
    pub selected: u32,
    pub kept: u32,
    pub language_counts: PilotLanguageCounts,
    pub date_range: PilotDateRange,
    pub drop_reasons: BTreeMap<String, u32>,
    pub injection_flagged: u32,
    pub audit: PilotAuditReport,
    pub redaction: PilotRedactionSummary,
    pub samples: Vec<PilotRedactedSample>,
    pub paths: PilotPaths,
    pub tests: PipelineTestReport,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawPilotReport {
    #[serde(default)]
    limit: Option<u32>,
    seed: u64,
    selected: u32,
    kept: u32,
    language_counts: PilotLanguageCounts,
    date_range: PilotDateRange,
    #[serde(default)]
    drop_reasons: BTreeMap<String, u32>,
    injection_flagged: u32,
    audit: PilotAuditReport,
    redaction: PilotRedactionSummary,
    #[serde(default)]
    samples: Vec<PilotRedactedSample>,
    paths: PilotPaths,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PilotErrorCode {
    MissingBundle,
    WorkspaceMissing,
    NoEmails,
    SetupMissing,
    SetupInvalid,
    TestsFailed,
    AuditHits,
    Timeout,
    MalformedOutput,
    InvocationFailed,
}

impl PilotErrorCode {
    fn parse(code: &str) -> Self {
        match code {
            "workspace_missing" => Self::WorkspaceMissing,
            "no_emails" => Self::NoEmails,
            "setup_missing" => Self::SetupMissing,
            "setup_invalid" => Self::SetupInvalid,
            "audit_hits" => Self::AuditHits,
            "timeout" => Self::Timeout,
            "malformed_output" => Self::MalformedOutput,
            "missing_bundle" => Self::MissingBundle,
            _ => Self::InvocationFailed,
        }
    }

    /// (title, message, hint) shown for a failed pilot run.
    pub fn presentation(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::MissingBundle => (
                "Bundled Python pipeline is missing",
                "The bundled Python interpreter, required wheels, or pipeline scripts are missing, so the pilot cannot run.",
                VENDOR_HINT,
            ),
            Self::WorkspaceMissing => (
                "Workspace not ready",
                "Finish Workspace setup before running the pilot.",
                "Complete the Workspace setup steps, then run the pilot again.",
            ),
            Self::NoEmails => (
                "No imported mail found",
                "There are no imported .eml files in this Workspace yet.",
                "Open Mail sources, add your Outlook (classic desktop) source, and import the Sent Items folder first.",
            ),
            Self::SetupMissing | Self::SetupInvalid => (
                "Workspace setup is incomplete",
                "The Workspace has no readable sending-address setup, so the pilot cannot build the name map.",
                "Finish Workspace setup with your display names and sending addresses, then run the pilot again.",
            ),
            Self::TestsFailed => (
                "Pipeline tests failed",
                "The pipeline test suite did not pass, so the pilot was not run.",
                "Open Diagnostics to see the failed test ids, fix the pipeline, then run the pilot again.",
            ),
            Self::AuditHits => (
                "Redaction audit found residual private data",
                "The Safe Zone audit found residual private values. The pilot is blocked until the audit reports 0 hits.",
                "Review the Private Zone side-by-side file and unredacted candidates, add names to names.txt, and run the pilot again.",
            ),
            Self::Timeout => (
                "Pilot timed out",
                "The pilot pipeline did not finish in time.",
                "Try again. For very large exports, import a smaller Sent Items PST first.",
            ),
            Self::MalformedOutput => (
                "Unexpected pilot output",
                "The pilot script returned output that could not be read. No raw mail was displayed.",
                "Run Diagnostics to verify the bundled pipeline, then try the pilot again.",
            ),
            Self::InvocationFailed => (
                "Pilot could not run",
                "The pipeline stopped before returning a pilot report.",
                "Open Diagnostics to verify the bundled Python pipeline, then try the pilot again.",
            ),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "status",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum PilotOutcome {
    Ran {
        report: PilotReport,
    },
    Failure {
        code: PilotErrorCode,
        title: String,
        message: String,
        hint: String,
    },
}

/// Build a failure outcome with a safe, optional extra sentence (never raw mail).
pub fn failure_without_detail(code: PilotErrorCode) -> PilotOutcome {
    let (title, message, hint) = code.presentation();
    PilotOutcome::Failure {
        code,
        title: title.to_string(),
        message: message.to_string(),
        hint: hint.to_string(),
    }
}

pub fn failure_with_message(code: PilotErrorCode, message: String) -> PilotOutcome {
    let (title, _default_message, hint) = code.presentation();
    PilotOutcome::Failure {
        code,
        title: title.to_string(),
        message,
        hint: hint.to_string(),
    }
}

/// Safe failure returned when the blocking pilot task itself cannot complete.
pub fn unexpected_failure() -> PilotOutcome {
    failure_without_detail(PilotErrorCode::InvocationFailed)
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

fn run_error_outcome(error: RunError) -> PilotOutcome {
    match error {
        RunError::Timeout { seconds } => failure_with_message(
            PilotErrorCode::Timeout,
            format!("The pilot pipeline did not finish within {seconds} seconds."),
        ),
        RunError::Invocation(_) => failure_without_detail(PilotErrorCode::InvocationFailed),
        RunError::Malformed(detail) => {
            let message = if detail.is_empty() {
                "The pilot script returned output that could not be read.".to_string()
            } else {
                format!("The pilot script returned unexpected output ({detail}).")
            };
            failure_with_message(PilotErrorCode::MalformedOutput, message)
        }
    }
}

fn parse_last_json_line(stdout: &str) -> Result<serde_json::Value, String> {
    let Some(line) = stdout.lines().rev().find(|line| !line.trim().is_empty()) else {
        return Err("The pilot script returned no output.".to_string());
    };
    serde_json::from_str(line)
        .map_err(|_| "The pilot script returned invalid output.".to_string())
}

fn script_error_failure(value: &serde_json::Value, code_text: &str) -> PilotOutcome {
    let code = PilotErrorCode::parse(code_text);
    match code {
        PilotErrorCode::AuditHits => {
            let hits = value
                .get("audit")
                .and_then(|audit| audit.get("hits"))
                .and_then(|hits| hits.as_u64())
                .unwrap_or(0);
            failure_with_message(
                code,
                format!(
                    "The Safe Zone audit found {hits} residual private match(es). The pilot is blocked until the audit reports 0 hits."
                ),
            )
        }
        _ => failure_without_detail(code),
    }
}

fn parse_pilot_script_output(
    output: &ScriptRunOutput,
    seconds: u64,
    tests: PipelineTestReport,
) -> PilotOutcome {
    if output.timed_out {
        return failure_with_message(
            PilotErrorCode::Timeout,
            format!("The pilot pipeline did not finish within {seconds} seconds."),
        );
    }
    let parsed = parse_last_json_line(&output.stdout);
    match parsed {
        Ok(value) => {
            let status = value
                .get("status")
                .and_then(|value| value.as_str())
                .unwrap_or("");
            if status == "error" {
                let code_text = value
                    .get("code")
                    .and_then(|value| value.as_str())
                    .unwrap_or("invocation_failed");
                return script_error_failure(&value, code_text);
            }
            if output.exit_code != Some(0) || status != "ok" {
                if let Some(line) = output.safe_failure_line() {
                    return failure_with_message(
                        PilotErrorCode::InvocationFailed,
                        format!("The pilot pipeline stopped ({line})."),
                    );
                }
                return failure_without_detail(PilotErrorCode::InvocationFailed);
            }
            let raw: RawPilotReport = match serde_json::from_value(value) {
                Ok(raw) => raw,
                Err(_) => {
                    return failure_with_message(
                        PilotErrorCode::MalformedOutput,
                        "The pilot script returned an unreadable report.".to_string(),
                    );
                }
            };
            if raw.audit.hits != 0 {
                return failure_with_message(
                    PilotErrorCode::AuditHits,
                    format!(
                        "The Safe Zone audit found {} residual private match(es). The pilot is blocked until the audit reports 0 hits.",
                        raw.audit.hits
                    ),
                );
            }
            if tests.status != TestStatus::Passed {
                return failure_without_detail(PilotErrorCode::TestsFailed);
            }
            PilotOutcome::Ran {
                report: PilotReport {
                    seed: raw.seed,
                    limit: raw.limit,
                    selected: raw.selected,
                    kept: raw.kept,
                    language_counts: raw.language_counts,
                    date_range: raw.date_range,
                    drop_reasons: raw.drop_reasons,
                    injection_flagged: raw.injection_flagged,
                    audit: raw.audit,
                    redaction: raw.redaction,
                    samples: raw.samples,
                    paths: raw.paths,
                    tests,
                },
            }
        }
        Err(error) => {
            if output.exit_code != Some(0) {
                if let Some(line) = output.safe_failure_line() {
                    return failure_with_message(
                        PilotErrorCode::InvocationFailed,
                        format!("The pilot pipeline stopped ({line})."),
                    );
                }
                return failure_without_detail(PilotErrorCode::InvocationFailed);
            }
            failure_with_message(PilotErrorCode::MalformedOutput, error)
        }
    }
}

/// Run the Stage 2 pilot workflow: verify bundle, gate on the pipeline test
/// suite, then run parse -> redact -> audit over a random sample of imported
/// `.eml` files and return the safe report.
pub fn run_pilot(
    paths: &PipelinePaths,
    workspace: &Path,
    limit: u32,
    seed: Option<u64>,
    samples: u32,
    tests_timeout: Duration,
    pilot_timeout: Duration,
) -> PilotOutcome {
    if let Err(missing) = pipeline::verify_bundle(paths) {
        let mut outcome = failure_without_detail(PilotErrorCode::MissingBundle);
        if let PilotOutcome::Failure { message, .. } = &mut outcome {
            *message = missing.message;
        }
        return outcome;
    }
    if !workspace.is_dir() {
        return failure_without_detail(PilotErrorCode::WorkspaceMissing);
    }
    if !has_imported_eml(workspace) {
        return failure_without_detail(PilotErrorCode::NoEmails);
    }

    let tests = match pipeline::run_pipeline_tests(paths, workspace, tests_timeout) {
        Ok(report) => report,
        Err(error) => return run_error_outcome(error),
    };
    if tests.status != TestStatus::Passed {
        return failure_with_message(
            PilotErrorCode::TestsFailed,
            format!(
                "The pipeline test suite did not pass ({} passed, {} failed, {} skipped). The pilot was not run.",
                tests.passed, tests.failed, tests.skipped
            ),
        );
    }

    let mut args: Vec<OsString> = vec![
        OsString::from("--workspace"),
        workspace.as_os_str().to_os_string(),
        OsString::from("--limit"),
        OsString::from(limit.to_string()),
        OsString::from("--samples"),
        OsString::from(samples.to_string()),
    ];
    if let Some(seed) = seed {
        args.push(OsString::from("--seed"));
        args.push(OsString::from(seed.to_string()));
    }
    let script = paths.run_pilot_script();
    let output = match pipeline::run_pipeline_script(paths, &script, &args, workspace, pilot_timeout)
    {
        Ok(output) => output,
        Err(error) => return run_error_outcome(error),
    };
    parse_pilot_script_output(&output, pilot_timeout.as_secs(), tests)
}

/// Convenience wrapper used by the Tauri command and tests with default limits.
pub fn run_default_pilot(paths: &PipelinePaths, workspace: &Path) -> PilotOutcome {
    run_pilot(
        paths,
        workspace,
        PILOT_DEFAULT_LIMIT,
        None,
        PILOT_DEFAULT_SAMPLES,
        pipeline::TEST_TIMEOUT,
        PILOT_TIMEOUT,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_tests_report(status: TestStatus) -> PipelineTestReport {
        PipelineTestReport {
            status,
            passed: 54,
            failed: 0,
            skipped: 0,
            total: 54,
            exit_code: Some(0),
            failed_ids: Vec::new(),
        }
    }

    fn sample_ok_report_json() -> serde_json::Value {
        serde_json::json!({
            "status": "ok",
            "schema": 1,
            "limit": 50,
            "seed": 42,
            "selected": 12,
            "kept": 5,
            "languageCounts": {"en": 3, "ar": 1, "mixed": 1},
            "dateRange": {"from": "2026-01-05", "to": "2026-02-12"},
            "dropReasons": {"bounce": 1},
            "injectionFlagged": 1,
            "audit": {
                "hits": 0,
                "categories": {"emails": 0, "dates": 0},
                "scannedFiles": 1
            },
            "redaction": {"placeholders": {"email": 1}, "candidates": 2},
            "samples": [{
                "id": "em_test",
                "language": "en",
                "subject": "Hello <PERSON_1>",
                "greeting": "Dear <PERSON_1>,",
                "body": "Redacted <EMAIL_1>",
                "signoff": "Best,",
                "incomingText": ""
            }],
            "paths": {
                "parsedRaw": "data/private/parsed_raw.jsonl",
                "emailsRedacted": "data/safe/emails_redacted.jsonl",
                "report": "data/safe/stats/pilot_report.json",
                "sideBySide": "data/private/review/side_by_side.html",
                "candidates": "data/private/review/unredacted_candidates.txt",
                "names": "data/private/maps/names.txt",
                "placeholderMap": "data/private/maps/placeholder_map.json"
            }
        })
    }

    #[test]
    fn parse_output_accepts_safe_ok_report_and_carries_tests() {
        let stdout = format!("{}\n", sample_ok_report_json());
        let output = ScriptRunOutput {
            exit_code: Some(0),
            stdout,
            stderr: String::new(),
            timed_out: false,
        };
        let outcome = parse_pilot_script_output(
            &output,
            180,
            sample_tests_report(TestStatus::Passed),
        );
        match outcome {
            PilotOutcome::Ran { report } => {
                assert_eq!(report.kept, 5);
                assert_eq!(report.language_counts.ar, 1);
                assert_eq!(report.audit.hits, 0);
                assert_eq!(report.samples.len(), 1);
                assert_eq!(report.tests.status, TestStatus::Passed);
            }
            other => panic!("expected Ran, got {other:?}"),
        }
    }

    #[test]
    fn parse_output_maps_domain_errors_to_clear_failures() {
        let output = ScriptRunOutput {
            exit_code: Some(1),
            stdout: "{\"status\":\"error\",\"code\":\"no_emails\"}\n".to_string(),
            stderr: String::new(),
            timed_out: false,
        };
        match parse_pilot_script_output(
            &output,
            180,
            sample_tests_report(TestStatus::Passed),
        ) {
            PilotOutcome::Failure {
                code,
                title,
                message,
                hint,
            } => {
                assert_eq!(code, PilotErrorCode::NoEmails);
                assert!(title.to_lowercase().contains("no imported mail"));
                assert!(!message.is_empty() && !hint.is_empty());
            }
            other => panic!("expected Failure, got {other:?}"),
        }

        let audit_output = ScriptRunOutput {
            exit_code: Some(1),
            stdout: "{\"status\":\"error\",\"code\":\"audit_hits\",\"audit\":{\"hits\":3}}\n"
                .to_string(),
            stderr: String::new(),
            timed_out: false,
        };
        match parse_pilot_script_output(
            &audit_output,
            180,
            sample_tests_report(TestStatus::Passed),
        ) {
            PilotOutcome::Failure {
                code, message, ..
            } => {
                assert_eq!(code, PilotErrorCode::AuditHits);
                assert!(message.contains("3 residual"));
            }
            other => panic!("expected Failure, got {other:?}"),
        }
    }

    #[test]
    fn parse_output_rejects_malformed_output_and_timeouts() {
        let malformed = ScriptRunOutput {
            exit_code: Some(0),
            stdout: "not json\n".to_string(),
            stderr: String::new(),
            timed_out: false,
        };
        match parse_pilot_script_output(
            &malformed,
            180,
            sample_tests_report(TestStatus::Passed),
        ) {
            PilotOutcome::Failure { code, .. } => {
                assert_eq!(code, PilotErrorCode::MalformedOutput)
            }
            other => panic!("expected Failure, got {other:?}"),
        }

        let timed_out = ScriptRunOutput {
            exit_code: None,
            stdout: String::new(),
            stderr: String::new(),
            timed_out: true,
        };
        match parse_pilot_script_output(
            &timed_out,
            180,
            sample_tests_report(TestStatus::Passed),
        ) {
            PilotOutcome::Failure { code, message, .. } => {
                assert_eq!(code, PilotErrorCode::Timeout);
                assert!(message.contains("180"));
            }
            other => panic!("expected Failure, got {other:?}"),
        }
    }

    #[test]
    fn parse_output_rejects_nonzero_audit_hits_even_in_ok_report() {
        let mut value = sample_ok_report_json();
        value["audit"]["hits"] = serde_json::json!(2);
        let output = ScriptRunOutput {
            exit_code: Some(0),
            stdout: format!("{value}\n"),
            stderr: String::new(),
            timed_out: false,
        };
        match parse_pilot_script_output(
            &output,
            180,
            sample_tests_report(TestStatus::Passed),
        ) {
            PilotOutcome::Failure { code, .. } => {
                assert_eq!(code, PilotErrorCode::AuditHits)
            }
            other => panic!("expected Failure, got {other:?}"),
        }
    }

    #[test]
    fn failure_messages_never_include_script_stderr_beyond_safe_line() {
        let output = ScriptRunOutput {
            exit_code: Some(1),
            stdout: String::new(),
            stderr: "SECRET-RAW-MAIL\nValueError at redact.py:42\n".to_string(),
            timed_out: false,
        };
        match parse_pilot_script_output(
            &output,
            180,
            sample_tests_report(TestStatus::Passed),
        ) {
            PilotOutcome::Failure { code, message, .. } => {
                assert_eq!(code, PilotErrorCode::InvocationFailed);
                assert!(message.contains("ValueError at redact.py:42"));
                assert!(!message.contains("SECRET-RAW-MAIL"));
            }
            other => panic!("expected Failure, got {other:?}"),
        }
    }
}
