//! Workflow-seam contract tests for native redaction review, name-map re-run,
//! Checkpoint 1 approval gate, and the seeded full run (ticket 08).
//!
//! These tests use temporary Workspaces, the real embedded CPython 3.13.17
//! interpreter plus vendored wheels, and the committed 100% synthetic `.eml`
//! fixtures under `pipeline/tests/fixtures/stage2/`. No real mail or personal
//! data is involved. Review raw content is asserted to stay out of the Safe
//! Zone and out of Composer prompts.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use email_style_agent_lib::composer::{Composer, RawComposerOutput};
use email_style_agent_lib::pilot::{PILOT_DEFAULT_LIMIT, PILOT_TIMEOUT, PilotOutcome, run_pilot};
use email_style_agent_lib::pipeline::{
    PipelineMode, PipelinePaths, TEST_TIMEOUT, TestStatus, resolve_pipeline_root,
};
use email_style_agent_lib::prompts::build_composer_invocation;
use email_style_agent_lib::review::{
    CheckpointOutcome, FULL_RUN_TIMEOUT, REVIEW_TIMEOUT, ReviewErrorCode, ReviewOutcome,
    add_name_and_rerun, approve_checkpoint1, get_review_snapshot, rerun_redaction,
};
use email_style_agent_lib::testing::FakeComposer;
use email_style_agent_lib::workspace::{
    DisplayNames, SetupEnvironment, SetupOutcome, complete_setup, submit_setup_addresses,
    submit_setup_names, submit_workspace_location,
};

static COUNTER: AtomicU64 = AtomicU64::new(0);

struct Harness {
    root: PathBuf,
}

impl Harness {
    fn new(label: &str) -> Self {
        let root = std::env::temp_dir()
            .join("email-style-agent-review-tests")
            .join(format!(
                "{label}-{}-{}",
                std::process::id(),
                COUNTER.fetch_add(1, Ordering::Relaxed)
            ));
        fs::create_dir_all(&root).expect("create test root");
        Self { root }
    }
}

impl Drop for Harness {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn repo_pipeline_paths() -> PipelinePaths {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let root = resolve_pipeline_root(PipelineMode::Dev, None, manifest_dir);
    PipelinePaths::new(root)
}

fn stage2_fixtures_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("pipeline")
        .join("tests")
        .join("fixtures")
        .join("stage2")
}

fn expected_updated(outcome: SetupOutcome) {
    match outcome {
        SetupOutcome::Updated { .. } => {}
        other => panic!("expected Updated outcome, got: {other:?}"),
    }
}

fn create_temp_workspace(root: &Path) -> PathBuf {
    let settings = root.join("app-config").join("settings.json");
    let env = SetupEnvironment::for_tests(settings);
    let workspace = root.join("Workspace");
    let workspace_text = workspace.to_string_lossy().into_owned();
    expected_updated(submit_workspace_location(
        &env,
        "2026-12-15T09:00:00Z",
        &workspace_text,
        None,
    ));
    expected_updated(submit_setup_names(
        &env,
        "2026-12-15T09:01:00Z",
        DisplayNames {
            latin: "Mira Hanna".to_string(),
            arabic: "ميرا حنا".to_string(),
        },
    ));
    expected_updated(submit_setup_addresses(
        &env,
        "2026-12-15T09:02:00Z",
        vec![
            "mira@example.com".to_string(),
            "mira.ar@example.org".to_string(),
        ],
    ));
    expected_updated(complete_setup(&env, "2026-12-15T09:03:00Z"));
    workspace
}

fn copy_stage2_fixtures(workspace: &Path) {
    let source_dir = stage2_fixtures_dir();
    let mut files: Vec<PathBuf> = fs::read_dir(&source_dir)
        .expect("read stage2 fixture dir")
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.extension().and_then(|ext| ext.to_str()) == Some("eml"))
        .collect();
    files.sort();
    assert_eq!(files.len(), 12, "expected 12 synthetic stage2 fixtures");
    let eml_dir = workspace
        .join("data")
        .join("private")
        .join("eml")
        .join("src_outlook_0001");
    fs::create_dir_all(&eml_dir).expect("create eml dir");
    for (index, source) in files.iter().enumerate() {
        let target = eml_dir.join(format!("msg-{:04}.eml", index + 1));
        fs::copy(source, &target).expect("copy fixture eml");
    }
}

fn write_sentinel_fixture(workspace: &Path) {
    let eml_dir = workspace
        .join("data")
        .join("private")
        .join("eml")
        .join("src_outlook_0001");
    fs::create_dir_all(&eml_dir).expect("create eml dir");
    let content = "From: Mira Hanna <mira@example.com>\n\
To: Friend One <friend@example.net>\n\
Date: Wed, 11 Feb 2026 10:00:00 +0000\n\
Message-ID: <stage2-review-sentinel@example.com>\n\
Subject: Private review sentinel note\n\
MIME-Version: 1.0\n\
Content-Type: text/plain; charset=\"utf-8\"\n\
Content-Transfer-Encoding: 8bit\n\
\n\
Dear Friend One,\n\
\n\
Please ask Dr. Zylophone to confirm the review-sentinel@example.org delivery details or call +20 10 9999 8888 before the meeting next week. The attached notes have the rest of the plan.\n\
\n\
Best,\n\
Mira Hanna\n";
    fs::write(eml_dir.join("msg-0099.eml"), content).expect("write sentinel eml");
}

fn run_pilot_ok(paths: &PipelinePaths, workspace: &Path, seed: u64) {
    let outcome = run_pilot(
        paths,
        workspace,
        PILOT_DEFAULT_LIMIT,
        Some(seed),
        10,
        TEST_TIMEOUT,
        PILOT_TIMEOUT,
    );
    match outcome {
        PilotOutcome::Ran { .. } => {}
        other => panic!("expected pilot Ran outcome, got: {other:?}"),
    }
}

fn copy_dir_all(src: &Path, dst: &Path) {
    fs::create_dir_all(dst).expect("create dir");
    for entry in fs::read_dir(src).expect("read dir") {
        let entry = entry.expect("dir entry");
        let target = dst.join(entry.file_name());
        if entry.file_type().expect("file type").is_dir() {
            copy_dir_all(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).expect("copy file");
        }
    }
}

/// Build a pipeline copy that passes bundle verification but whose test suite
/// contains a deliberately failing test, so the approval gate can be proven
/// to block before the full run starts.
fn failing_test_pipeline(root: &Path) -> PipelinePaths {
    let real_root = repo_pipeline_paths().root().to_path_buf();
    let temp_root = root.join("failing-pipeline");
    copy_dir_all(
        &real_root.join("vendor").join("python"),
        &temp_root.join("vendor").join("python"),
    );
    fs::create_dir_all(temp_root.join("scripts")).expect("create scripts dir");
    fs::copy(
        real_root.join("run_tests.py"),
        temp_root.join("run_tests.py"),
    )
    .expect("copy runner");
    fs::write(temp_root.join("embedding_models.json"), "{}\n").expect("write catalog stub");
    fs::copy(
        real_root.join("scripts").join("safe_print.py"),
        temp_root.join("scripts").join("safe_print.py"),
    )
    .expect("copy safe_print");
    for relative in [
        "scripts/smoke.py",
        "scripts/pst_adapter.py",
        "scripts/parse.py",
        "scripts/injection_scan.py",
        "scripts/redact.py",
        "scripts/redact_audit.py",
        "scripts/run_pilot.py",
        "scripts/run_full.py",
        "scripts/embedding_models.py",
        "scripts/build_index.py",
        "scripts/retrieve.py",
        "scripts/stats.py",
        "scripts/email_types.py",
        "scripts/email_types_common.py",
        "scripts/recipients.py",
        "scripts/people.py",
        "scripts/recipient_common.py",
        "scripts/redact_incoming.py",
        "scripts/answer_bank.py",
        "scripts/answer_bank_common.py",
        "scripts/history.py",
        "scripts/suggest.py",
        "scripts/voice_check.py",
        "scripts/fact_check.py",
        "scripts/redact_field.py",
        "scripts/suggestion_answers.py",
        "scripts/reply_coverage.py",
        "scripts/learning.py",
        "scripts/suggestion_feedback.py",
        "scripts/lessons.py",
        "scripts/embedding_smoke.py",
    ] {
        fs::write(temp_root.join(relative), "# placeholder for gate test\n").expect("write stub");
    }
    fs::create_dir_all(temp_root.join("tests")).expect("create tests dir");
    fs::write(
        temp_root.join("tests").join("test_review_gate_fail.py"),
        "import unittest\n\nclass GateFail(unittest.TestCase):\n    def test_fails(self):\n        self.fail('deliberate failure')\n",
    )
    .expect("write failing test");
    PipelinePaths::new(temp_root)
}

fn ready_snapshot(outcome: ReviewOutcome) -> email_style_agent_lib::review::ReviewSnapshot {
    match outcome {
        ReviewOutcome::Ready { snapshot } => snapshot,
        other => panic!("expected ReviewOutcome::Ready, got: {other:?}"),
    }
}

fn review_failure(outcome: ReviewOutcome) -> (ReviewErrorCode, String, String, String) {
    match outcome {
        ReviewOutcome::Failure {
            code,
            title,
            message,
            hint,
        } => (code, title, message, hint),
        other => panic!("expected ReviewOutcome::Failure, got: {other:?}"),
    }
}

fn checkpoint_failure(outcome: CheckpointOutcome) -> (ReviewErrorCode, String, String, String) {
    match outcome {
        CheckpointOutcome::Failure {
            code,
            title,
            message,
            hint,
        } => (code, title, message, hint),
        other => panic!("expected CheckpointOutcome::Failure, got: {other:?}"),
    }
}

fn read_safe_zone_text(workspace: &Path) -> String {
    fn visit(dir: &Path, out: &mut String) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                visit(&path, out);
            } else if path.is_file() {
                out.push_str(&fs::read_to_string(&path).unwrap_or_default());
                out.push('\n');
            }
        }
    }
    let mut text = String::new();
    visit(&workspace.join("data").join("safe"), &mut text);
    text
}

fn read_jsonl_ids(path: &Path) -> BTreeSet<String> {
    let Ok(text) = fs::read_to_string(path) else {
        return BTreeSet::new();
    };
    let mut ids = BTreeSet::new();
    for line in text.lines() {
        if line.trim().is_empty() {
            continue;
        }
        let value: serde_json::Value = serde_json::from_str(line).expect("jsonl row");
        if let Some(id) = value.get("id").and_then(|id| id.as_str()) {
            ids.insert(id.to_string());
        }
    }
    ids
}

fn placeholder_for_real(workspace: &Path, real: &str) -> String {
    let map: serde_json::Value = serde_json::from_str(
        &fs::read_to_string(workspace.join("data/private/maps/placeholder_map.json"))
            .expect("read placeholder map"),
    )
    .expect("parse placeholder map");
    let placeholders = map["placeholders"]
        .as_object()
        .expect("placeholders object");
    let matches: Vec<&String> = placeholders
        .iter()
        .filter(|(_, entry)| entry["real"].as_str() == Some(real))
        .map(|(key, _)| key)
        .collect();
    assert_eq!(
        matches.len(),
        1,
        "expected exactly one placeholder for {real}"
    );
    matches[0].clone()
}

fn capture_prompt(workspace: &Path, safe_excerpt: &str) -> String {
    let variables = BTreeMap::from([
        ("email_type".to_string(), "status update".to_string()),
        ("language".to_string(), "en".to_string()),
        ("recipient_category".to_string(), "client".to_string()),
        (
            "safe_zone_context".to_string(),
            format!("<safe>{safe_excerpt}</safe>"),
        ),
        ("accepted_suggestions".to_string(), "none".to_string()),
        ("request".to_string(), "confirm plan".to_string()),
    ]);
    let invocation =
        build_composer_invocation(workspace, "draft", &variables).expect("build invocation");
    let composer = FakeComposer::with_responses([Ok(RawComposerOutput {
        exit_code: Some(0),
        stdout: "{\"type\":\"text\",\"part\":{\"type\":\"text\",\"text\":\"OK\"}}\n".to_string(),
        stderr: String::new(),
    })]);
    composer
        .compose(&invocation)
        .expect("fake composer records prompt");
    let captured = composer.prompts();
    assert_eq!(captured.len(), 1);
    assert_eq!(captured[0], invocation.prompt);
    captured[0].clone()
}

const RAW_SECRETS: &[&str] = &[
    "SyntheticPass-9988",
    "friend@example.net",
    "mira@example.com",
    "khaled@example.net",
    "Acme Corporation",
    "Tarek",
    "Zylophone",
    "review-sentinel@example.org",
    "+20 10 9999 8888",
    "خالد",
    "5,000",
    "12 March 2026",
    "HIDDEN-TEXT-SENTINEL",
];

#[test]
fn review_snapshot_shows_private_side_by_side_and_never_leaks_to_safe_zone_or_prompt() {
    let harness = Harness::new("review-no-leak");
    let workspace = create_temp_workspace(&harness.root);
    copy_stage2_fixtures(&workspace);
    write_sentinel_fixture(&workspace);
    let paths = repo_pipeline_paths();
    run_pilot_ok(&paths, &workspace, 42);

    let snapshot = ready_snapshot(get_review_snapshot(&workspace));
    let pilot = snapshot.pilot.as_ref().expect("pilot summary");
    assert_eq!(pilot.selected, 13);
    assert_eq!(pilot.kept, 6);
    assert_eq!(snapshot.audit.as_ref().expect("audit").hits, 0);

    // Side-by-side viewer content comes from the Private Zone raw records and
    // the redacted Safe Zone records, paired in the app only.
    assert!(!snapshot.review.emails.is_empty());
    let sentinel = snapshot
        .review
        .emails
        .iter()
        .find(|email| email.raw.body.contains("review-sentinel@example.org"))
        .expect("raw sentinel email in review snapshot");
    assert!(sentinel.raw.body.contains("Dr. Zylophone"));
    assert!(sentinel.raw.body.contains("+20 10 9999 8888"));
    assert!(
        !sentinel
            .redacted
            .body
            .contains("review-sentinel@example.org")
    );
    assert!(!sentinel.redacted.body.contains("Zylophone"));
    assert!(!sentinel.redacted.body.contains("+20 10 9999 8888"));
    assert!(sentinel.redacted.body.contains("<EMAIL_"));
    assert!(sentinel.redacted.body.contains("<PHONE_"));
    assert!(sentinel.redacted.body.contains("<PERSON_"));
    assert!(!sentinel.redacted.body.is_empty());

    assert!(
        snapshot
            .review
            .candidates
            .iter()
            .any(|candidate| candidate == "Zylophone")
    );
    assert!(
        snapshot
            .review
            .candidates
            .iter()
            .any(|name| name == "Tarek")
    );
    assert!(
        snapshot
            .review
            .names
            .iter()
            .any(|name| name == "Mira Hanna")
    );

    // Private side-by-side HTML contains the raw sentinel for the user's eyes.
    let side_by_side = fs::read_to_string(workspace.join("data/private/review/side_by_side.html"))
        .expect("read side-by-side");
    assert!(side_by_side.contains("review-sentinel@example.org"));
    assert!(side_by_side.contains("Zylophone"));

    // Review content is never written to the Safe Zone.
    let safe_text = read_safe_zone_text(&workspace);
    for secret in RAW_SECRETS {
        assert!(
            !safe_text.contains(secret),
            "Safe Zone leaked raw review value: {secret}"
        );
    }
    assert!(safe_text.contains("<PERSON_"));
    assert!(safe_text.contains("<ME>"));

    // Review content is never included in any Composer prompt.
    let safe_excerpt = fs::read_to_string(workspace.join("data/safe/emails_redacted.jsonl"))
        .expect("read safe dataset");
    let safe_line = safe_excerpt
        .lines()
        .find(|line| line.contains("<EMAIL_"))
        .expect("redacted email line");
    let prompt = capture_prompt(&workspace, safe_line);
    assert!(prompt.contains("<EMAIL_"));
    for secret in RAW_SECRETS {
        assert!(
            !prompt.contains(secret),
            "Composer prompt leaked review value: {secret}"
        );
    }
    assert!(!prompt.contains("data/private"));
}

#[test]
fn adding_name_to_map_and_rerunning_clears_candidate_keeps_placeholder_and_audits_zero() {
    let harness = Harness::new("review-name-add");
    let workspace = create_temp_workspace(&harness.root);
    copy_stage2_fixtures(&workspace);
    let paths = repo_pipeline_paths();
    run_pilot_ok(&paths, &workspace, 42);

    let before = ready_snapshot(get_review_snapshot(&workspace));
    assert!(before.review.candidates.iter().any(|name| name == "Tarek"));
    let placeholder = placeholder_for_real(&workspace, "Tarek");
    let tarek_email = before
        .review
        .emails
        .iter()
        .find(|email| email.raw.body.contains("Dr. Tarek"))
        .expect("email mentioning Dr. Tarek");
    let original_redacted = tarek_email.redacted.clone();
    assert!(
        original_redacted
            .body
            .contains(&format!("Dr. {placeholder}"))
    );
    let names_path = workspace.join("data/private/maps/names.txt");
    let names_before = fs::read_to_string(&names_path).unwrap_or_default();

    // Invalid names are rejected without touching the private map.
    for bad in ["", "   ", "bad\nname", "bad\rus", "#comment", "<PERSON_1>"] {
        let (code, title, message, hint) = review_failure(add_name_and_rerun(
            &paths,
            &workspace,
            bad,
            REVIEW_TIMEOUT,
            REVIEW_TIMEOUT,
        ));
        assert_eq!(code, ReviewErrorCode::InvalidName, "bad name {bad:?}");
        assert!(!title.is_empty() && !message.is_empty() && !hint.is_empty());
    }
    assert_eq!(
        fs::read_to_string(&names_path).unwrap_or_default(),
        names_before
    );

    // Add the candidate name to the private map and re-run redaction + audit.
    let after = ready_snapshot(add_name_and_rerun(
        &paths,
        &workspace,
        "Tarek",
        REVIEW_TIMEOUT,
        REVIEW_TIMEOUT,
    ));
    assert!(!after.review.candidates.iter().any(|name| name == "Tarek"));
    assert!(after.review.names.iter().any(|name| name == "Tarek"));
    assert_eq!(after.audit.as_ref().expect("audit").hits, 0);
    assert!(fs::read_to_string(&names_path).unwrap().contains("Tarek"));

    let after_email = after
        .review
        .emails
        .iter()
        .find(|email| email.id == tarek_email.id)
        .expect("same email after rerun");
    assert_eq!(after_email.redacted, original_redacted);
    assert!(
        after_email
            .redacted
            .body
            .contains(&format!("Dr. {placeholder}"))
    );
    assert!(!after_email.redacted.body.contains("Tarek"));
    assert_eq!(placeholder_for_real(&workspace, "Tarek"), placeholder);

    // An explicit re-run without adding a name is also stable.
    let rerun = ready_snapshot(rerun_redaction(
        &paths,
        &workspace,
        REVIEW_TIMEOUT,
        REVIEW_TIMEOUT,
    ));
    assert_eq!(rerun.audit.as_ref().expect("audit").hits, 0);
    assert!(!rerun.review.candidates.iter().any(|name| name == "Tarek"));
    assert_eq!(placeholder_for_real(&workspace, "Tarek"), placeholder);
    let safe_text = read_safe_zone_text(&workspace);
    assert!(!safe_text.contains("Tarek"));
    assert!(!safe_text.contains("SyntheticPass-9988"));
}

#[test]
fn approval_runs_full_pipeline_with_seeded_holdout_and_records_checkpoint() {
    let harness = Harness::new("review-approve");
    let workspace = create_temp_workspace(&harness.root);
    copy_stage2_fixtures(&workspace);
    let paths = repo_pipeline_paths();
    run_pilot_ok(&paths, &workspace, 42);

    let outcome = approve_checkpoint1(
        &paths,
        &workspace,
        Some(1234),
        "2026-12-15T10:15:00Z",
        TEST_TIMEOUT,
        FULL_RUN_TIMEOUT,
        REVIEW_TIMEOUT,
    );
    let (report, tests, checkpoint) = match outcome {
        CheckpointOutcome::Approved {
            report,
            tests,
            checkpoint,
        } => (report, tests, checkpoint),
        other => panic!("expected Approved, got: {other:?}"),
    };
    assert_eq!(report.seed, 1234);
    assert_eq!(report.kept, 5);
    assert!(report.total_threads >= 2);
    assert!(report.holdout_threads >= 1);
    assert!(report.learning_emails >= 1);
    assert!(report.holdout_emails >= 1);
    assert_eq!(report.learning_emails + report.holdout_emails, report.kept);
    assert_eq!(report.audit.hits, 0);
    assert_eq!(tests.status, TestStatus::Passed);
    assert_eq!(tests.failed, 0);
    assert_eq!(checkpoint.checkpoint, 1);
    assert_eq!(checkpoint.status, "approved");
    assert_eq!(checkpoint.approved_at, "2026-12-15T10:15:00Z");
    assert_eq!(checkpoint.seed, 1234);
    assert_eq!(checkpoint.learning_emails, report.learning_emails);
    assert_eq!(checkpoint.holdout_emails, report.holdout_emails);

    // Full-run artifacts exist in the right zones.
    for relative in [
        "data/safe/emails_redacted.jsonl",
        "data/safe/holdout_redacted.jsonl",
        "data/safe/stats/full_run_report.json",
        "data/private/holdout_raw.jsonl",
        "data/private/review/audit_result.json",
        "profile/checkpoint1.json",
    ] {
        assert!(
            workspace.join(relative).is_file(),
            "missing full-run artifact {relative}"
        );
    }
    let learning_ids = read_jsonl_ids(&workspace.join("data/safe/emails_redacted.jsonl"));
    let holdout_ids = read_jsonl_ids(&workspace.join("data/safe/holdout_redacted.jsonl"));
    let holdout_raw_ids = read_jsonl_ids(&workspace.join("data/private/holdout_raw.jsonl"));
    assert!(!learning_ids.is_empty());
    assert!(!holdout_ids.is_empty());
    assert!(learning_ids.is_disjoint(&holdout_ids));
    assert_eq!(learning_ids.len() + holdout_ids.len(), 5);
    assert_eq!(holdout_raw_ids, holdout_ids);

    let stored_report: serde_json::Value = serde_json::from_str(
        &fs::read_to_string(workspace.join("data/safe/stats/full_run_report.json"))
            .expect("read full run report"),
    )
    .expect("parse full run report");
    assert_eq!(stored_report["seed"], 1234);
    assert_eq!(stored_report["audit"]["hits"], 0);
    let stored_checkpoint: serde_json::Value = serde_json::from_str(
        &fs::read_to_string(workspace.join("profile/checkpoint1.json")).expect("read checkpoint"),
    )
    .expect("parse checkpoint");
    assert_eq!(stored_checkpoint["checkpoint"], 1);
    assert_eq!(stored_checkpoint["status"], "approved");

    // Refreshing the review snapshot shows the recorded checkpoint and full run.
    let snapshot = ready_snapshot(get_review_snapshot(&workspace));
    let full_run = snapshot.full_run.as_ref().expect("full run in snapshot");
    assert_eq!(full_run.seed, 1234);
    assert_eq!(full_run.holdout_emails as usize, holdout_ids.len());
    let saved_checkpoint = snapshot
        .checkpoint
        .as_ref()
        .expect("checkpoint in snapshot");
    assert_eq!(saved_checkpoint.status, "approved");
    assert_eq!(saved_checkpoint.approved_at, "2026-12-15T10:15:00Z");
    assert!(snapshot.review.emails.iter().any(|email| email.is_holdout));
    assert!(snapshot.review.emails.iter().any(|email| !email.is_holdout));

    // No raw mail in the Safe Zone.
    let safe_text = read_safe_zone_text(&workspace);
    for secret in RAW_SECRETS {
        assert!(!safe_text.contains(secret), "Safe Zone leaked {secret}");
    }

    // Repeatability: a second Workspace with the same fixtures and seed yields
    // the identical holdout split and placeholder map.
    let harness_b = Harness::new("review-approve-repeat");
    let workspace_b = create_temp_workspace(&harness_b.root);
    copy_stage2_fixtures(&workspace_b);
    run_pilot_ok(&paths, &workspace_b, 42);
    let outcome_b = approve_checkpoint1(
        &paths,
        &workspace_b,
        Some(1234),
        "2026-12-15T10:20:00Z",
        TEST_TIMEOUT,
        FULL_RUN_TIMEOUT,
        REVIEW_TIMEOUT,
    );
    assert!(matches!(outcome_b, CheckpointOutcome::Approved { .. }));
    assert_eq!(
        holdout_ids,
        read_jsonl_ids(&workspace_b.join("data/safe/holdout_redacted.jsonl"))
    );
    assert_eq!(
        learning_ids,
        read_jsonl_ids(&workspace_b.join("data/safe/emails_redacted.jsonl"))
    );
    assert_eq!(
        fs::read_to_string(workspace.join("data/private/maps/placeholder_map.json")).unwrap(),
        fs::read_to_string(workspace_b.join("data/private/maps/placeholder_map.json")).unwrap()
    );

    // After approval, edits/re-approval are refused.
    let (code, _, _, _) = review_failure(add_name_and_rerun(
        &paths,
        &workspace,
        "Tarek",
        REVIEW_TIMEOUT,
        REVIEW_TIMEOUT,
    ));
    assert_eq!(code, ReviewErrorCode::AlreadyApproved);
    let (code, _, _, _) = review_failure(rerun_redaction(
        &paths,
        &workspace,
        REVIEW_TIMEOUT,
        REVIEW_TIMEOUT,
    ));
    assert_eq!(code, ReviewErrorCode::AlreadyApproved);
    let (code, _, _, _) = checkpoint_failure(approve_checkpoint1(
        &paths,
        &workspace,
        Some(1234),
        "2026-12-15T10:30:00Z",
        TEST_TIMEOUT,
        FULL_RUN_TIMEOUT,
        REVIEW_TIMEOUT,
    ));
    assert_eq!(code, ReviewErrorCode::AlreadyApproved);
}

#[test]
fn approval_gate_blocks_audit_hits_and_missing_preconditions_without_leaking() {
    let harness = Harness::new("review-gate");
    let paths = repo_pipeline_paths();

    // Audit hits block approval and the full run is not started.
    let workspace = create_temp_workspace(&harness.root);
    copy_stage2_fixtures(&workspace);
    run_pilot_ok(&paths, &workspace, 42);
    let leaked_email = "residual-leak@example.com";
    let leaked_date = "2026-03-12";
    fs::write(
        workspace.join("data/safe/stray-leak.txt"),
        format!("{leaked_email} {leaked_date}"),
    )
    .expect("write stray leak");
    let (code, title, message, hint) = checkpoint_failure(approve_checkpoint1(
        &paths,
        &workspace,
        Some(99),
        "2026-12-15T10:15:00Z",
        TEST_TIMEOUT,
        FULL_RUN_TIMEOUT,
        REVIEW_TIMEOUT,
    ));
    assert_eq!(code, ReviewErrorCode::AuditHits);
    assert!(title.to_lowercase().contains("audit"));
    assert!(message.contains("residual"));
    assert!(!hint.is_empty());
    let combined = format!("{title} {message} {hint}");
    assert!(!combined.contains(leaked_email));
    assert!(!combined.contains(leaked_date));
    assert!(
        !workspace
            .join("data/safe/stats/full_run_report.json")
            .exists()
    );
    assert!(!workspace.join("profile/checkpoint1.json").exists());
    assert!(!workspace.join("data/safe/holdout_redacted.jsonl").exists());

    // Missing pilot report blocks approval.
    let harness_no_pilot = Harness::new("review-no-pilot");
    let workspace_no_pilot = create_temp_workspace(&harness_no_pilot.root);
    copy_stage2_fixtures(&workspace_no_pilot);
    let (code, _, _, _) = checkpoint_failure(approve_checkpoint1(
        &paths,
        &workspace_no_pilot,
        Some(99),
        "2026-12-15T10:15:00Z",
        TEST_TIMEOUT,
        FULL_RUN_TIMEOUT,
        REVIEW_TIMEOUT,
    ));
    assert_eq!(code, ReviewErrorCode::PilotRequired);
    let (code, _, _, _) = review_failure(add_name_and_rerun(
        &paths,
        &workspace_no_pilot,
        "Tarek",
        REVIEW_TIMEOUT,
        REVIEW_TIMEOUT,
    ));
    assert_eq!(code, ReviewErrorCode::PilotRequired);

    // No imported mail blocks approval.
    let harness_empty = Harness::new("review-no-emails");
    let workspace_empty = create_temp_workspace(&harness_empty.root);
    let (code, _, _, _) = checkpoint_failure(approve_checkpoint1(
        &paths,
        &workspace_empty,
        Some(99),
        "2026-12-15T10:15:00Z",
        TEST_TIMEOUT,
        FULL_RUN_TIMEOUT,
        REVIEW_TIMEOUT,
    ));
    assert_eq!(code, ReviewErrorCode::NoEmails);

    // Failing pipeline tests block approval before the full run starts.
    let harness_tests = Harness::new("review-tests-fail");
    let workspace_tests = create_temp_workspace(&harness_tests.root);
    copy_stage2_fixtures(&workspace_tests);
    run_pilot_ok(&paths, &workspace_tests, 42);
    let failing_paths = failing_test_pipeline(&harness_tests.root);
    let (code, title, message, hint) = checkpoint_failure(approve_checkpoint1(
        &failing_paths,
        &workspace_tests,
        Some(99),
        "2026-12-15T10:15:00Z",
        TEST_TIMEOUT,
        FULL_RUN_TIMEOUT,
        REVIEW_TIMEOUT,
    ));
    assert_eq!(code, ReviewErrorCode::TestsFailed);
    assert!(title.to_lowercase().contains("tests failed"));
    assert!(message.contains("did not pass"));
    assert!(!hint.is_empty());
    assert!(
        !workspace_tests
            .join("data/safe/stats/full_run_report.json")
            .exists()
    );
    assert!(!workspace_tests.join("profile/checkpoint1.json").exists());
    assert!(
        !workspace_tests
            .join("data/safe/holdout_redacted.jsonl")
            .exists()
    );

    // Missing workspace blocks snapshot/approval clearly.
    let missing_workspace = harness.root.join("missing-workspace");
    let (code, _, _, _) = review_failure(get_review_snapshot(&missing_workspace));
    assert_eq!(code, ReviewErrorCode::WorkspaceMissing);
    let (code, _, _, _) = checkpoint_failure(approve_checkpoint1(
        &paths,
        &missing_workspace,
        Some(99),
        "2026-12-15T10:15:00Z",
        TEST_TIMEOUT,
        FULL_RUN_TIMEOUT,
        REVIEW_TIMEOUT,
    ));
    assert_eq!(code, ReviewErrorCode::WorkspaceMissing);

    // Missing bundle blocks approval with the vendor hint.
    let empty_bundle = harness.root.join("empty-pipeline");
    fs::create_dir_all(&empty_bundle).unwrap();
    let (code, title, message, hint) = checkpoint_failure(approve_checkpoint1(
        &PipelinePaths::new(empty_bundle),
        &workspace,
        Some(99),
        "2026-12-15T10:15:00Z",
        TEST_TIMEOUT,
        FULL_RUN_TIMEOUT,
        REVIEW_TIMEOUT,
    ));
    assert_eq!(code, ReviewErrorCode::MissingBundle);
    assert!(title.to_lowercase().contains("missing"));
    assert!(message.contains("incomplete"));
    assert!(hint.contains("vendor_python.py"));
}
