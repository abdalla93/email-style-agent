//! Workflow-seam contract tests for the Stage 2 "Run pilot" pipeline (ticket 07).
//!
//! These tests use a temporary Workspace, the REAL embedded CPython 3.13.17
//! interpreter plus vendored wheels, and the committed 100% synthetic `.eml`
//! fixtures under `pipeline/tests/fixtures/stage2/`. No real mail or personal
//! data is involved. They verify the report aggregates, 10 redacted samples,
//! zero-hit audit, Private Zone/Safe Zone boundaries, and clear error states.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use email_style_agent_lib::pilot::{
    PILOT_DEFAULT_LIMIT, PILOT_TIMEOUT, PilotErrorCode, PilotOutcome, run_pilot,
};
use email_style_agent_lib::pipeline::{
    PipelineMode, PipelinePaths, TEST_TIMEOUT, resolve_pipeline_root,
};
use email_style_agent_lib::workspace::{
    DisplayNames, SetupEnvironment, SetupOutcome, complete_setup, submit_setup_addresses,
    submit_setup_names, submit_workspace_location,
};

mod support;
use support::fast_test_pipeline;

static COUNTER: AtomicU64 = AtomicU64::new(0);

struct Harness {
    root: PathBuf,
}

impl Harness {
    fn new(label: &str) -> Self {
        let root = std::env::temp_dir()
            .join("email-style-agent-stage2-tests")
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

fn failure(outcome: PilotOutcome) -> (PilotErrorCode, String, String, String) {
    match outcome {
        PilotOutcome::Failure {
            code,
            title,
            message,
            hint,
        } => (code, title, message, hint),
        other => panic!("expected PilotOutcome::Failure, got: {other:?}"),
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

const RAW_SECRETS: &[&str] = &[
    "SyntheticPass-9988",
    "friend@example.net",
    "mira@example.com",
    "mira.ar@example.org",
    "khaled@example.net",
    "Acme Corporation",
    "Tarek",
    "خالد",
    "5,000",
    "12 March 2026",
    "+20 10 1234 5678",
    "010 9876 5432",
    "٠١٠١٢٣٤٥٦٧٨",
    "HIDDEN-TEXT-SENTINEL",
    "HIDDEN-SCRIPT-SENTINEL",
    "Mira Hanna",
];

#[test]
fn run_pilot_returns_safe_redacted_report_and_zero_hit_audit() {
    let harness = Harness::new("pilot-success");
    let workspace = create_temp_workspace(&harness.root);
    copy_stage2_fixtures(&workspace);
    let paths = repo_pipeline_paths();

    let outcome = run_pilot(
        &paths,
        &workspace,
        PILOT_DEFAULT_LIMIT,
        Some(42),
        10,
        TEST_TIMEOUT,
        PILOT_TIMEOUT,
    );
    let report = match outcome {
        PilotOutcome::Ran { report } => report,
        other => panic!("expected Ran outcome, got: {other:?}"),
    };

    // Tests are gated and reported.
    assert!(report.tests.passed >= 50);
    assert_eq!(report.tests.failed, 0);
    assert_eq!(
        report.tests.status,
        email_style_agent_lib::pipeline::TestStatus::Passed
    );

    // Aggregates from the 12 synthetic fixtures (5 kept, 7 dropped, 1 injected).
    assert_eq!(report.limit, Some(50));
    assert_eq!(report.seed, 42);
    assert_eq!(report.selected, 12);
    assert_eq!(report.kept, 5);
    assert_eq!(
        (
            report.language_counts.en,
            report.language_counts.ar,
            report.language_counts.mixed
        ),
        (3, 1, 1)
    );
    assert_eq!(report.date_range.from.as_deref(), Some("2026-01-05"));
    assert_eq!(report.date_range.to.as_deref(), Some("2026-02-12"));
    assert_eq!(report.injection_flagged, 1);
    for (reason, expected) in [
        ("auto_reply", 1),
        ("bounce", 1),
        ("calendar", 1),
        ("duplicate", 1),
        ("injection_flagged", 1),
        ("out_of_office", 1),
        ("too_short", 1),
    ] {
        assert_eq!(
            report.drop_reasons.get(reason).copied(),
            Some(expected),
            "drop reason {reason}"
        );
    }
    assert_eq!(report.drop_reasons.len(), 7);

    // Audit must report zero hits in every category.
    assert_eq!(report.audit.hits, 0);
    assert!(report.audit.scanned_files >= 1);
    for category in [
        "emails", "phones", "ids", "ibans", "cards", "amounts", "dates", "names",
    ] {
        assert_eq!(
            report.audit.categories.get(category).copied(),
            Some(0),
            "audit category {category}"
        );
    }

    // Samples: at most 10, redacted only, never raw mail.
    assert_eq!(report.samples.len(), 5);
    let serialized = serde_json::to_string(&report).expect("serialize report");
    for secret in RAW_SECRETS {
        assert!(
            !serialized.contains(secret),
            "pilot report leaked raw value: {secret}"
        );
    }
    assert!(serialized.contains("<PERSON_"));
    assert!(serialized.contains("<ME>"));
    assert!(serialized.contains("<EMAIL_"));
    assert!(
        report
            .samples
            .iter()
            .all(|sample| !sample.body.is_empty() && !sample.id.is_empty())
    );

    // Artifacts exist in the right zones.
    let private_files = [
        "data/private/parsed_raw.jsonl",
        "data/private/parse_stats.json",
        "data/private/maps/identity_sources.json",
        "data/private/maps/names.txt",
        "data/private/maps/my_names.txt",
        "data/private/maps/placeholder_map.json",
        "data/private/review/unredacted_candidates.txt",
        "data/private/review/side_by_side.html",
    ];
    for relative in private_files {
        assert!(
            workspace.join(relative).is_file(),
            "missing private artifact {relative}"
        );
    }
    for relative in [
        "data/safe/emails_redacted.jsonl",
        "data/safe/stats/pilot_report.json",
    ] {
        assert!(
            workspace.join(relative).is_file(),
            "missing safe artifact {relative}"
        );
    }

    // Safe Zone contains no raw values; private review files do (for the user's eyes).
    let safe_text = read_safe_zone_text(&workspace);
    for secret in RAW_SECRETS {
        assert!(
            !safe_text.contains(secret),
            "Safe Zone leaked raw value: {secret}"
        );
    }
    let side_by_side = fs::read_to_string(workspace.join("data/private/review/side_by_side.html"))
        .expect("read side-by-side");
    assert!(side_by_side.contains("Dear Friend One"));
    assert!(side_by_side.contains("&lt;PERSON_"));
    assert!(side_by_side.contains("SyntheticPass-9988"));
    let candidates =
        fs::read_to_string(workspace.join("data/private/review/unredacted_candidates.txt"))
            .expect("read candidates");
    assert!(candidates.contains("Tarek"));
    let names =
        fs::read_to_string(workspace.join("data/private/maps/names.txt")).expect("read names.txt");
    assert!(names.contains("Mira Hanna"));
    let parsed_raw = fs::read_to_string(workspace.join("data/private/parsed_raw.jsonl"))
        .expect("read parsed raw");
    assert!(parsed_raw.contains("src_outlook_0001"));
}

#[test]
fn run_pilot_respects_limit_and_seed_and_caps_samples_at_ten() {
    let harness = Harness::new("pilot-limit");
    let workspace = create_temp_workspace(&harness.root);
    copy_stage2_fixtures(&workspace);
    let paths = fast_test_pipeline(&harness.root);

    let outcome = run_pilot(
        &paths,
        &workspace,
        4,
        Some(99),
        10,
        TEST_TIMEOUT,
        PILOT_TIMEOUT,
    );
    let report = match outcome {
        PilotOutcome::Ran { report } => report,
        other => panic!("expected Ran outcome, got: {other:?}"),
    };
    assert_eq!(report.limit, Some(4));
    assert_eq!(report.seed, 99);
    assert_eq!(report.selected, 4);
    assert!(report.kept <= 4);
    assert!(report.samples.len() <= report.kept as usize);
    assert!(report.samples.len() <= 10);
    assert_eq!(report.audit.hits, 0);
    assert_eq!(report.tests.failed, 0);
}

#[test]
fn no_emails_and_missing_workspace_fail_clearly_without_raw_data() {
    let harness = Harness::new("pilot-errors");
    let workspace = create_temp_workspace(&harness.root);
    let paths = repo_pipeline_paths();

    let (code, title, message, hint) = failure(run_pilot(
        &paths,
        &workspace,
        PILOT_DEFAULT_LIMIT,
        None,
        10,
        TEST_TIMEOUT,
        PILOT_TIMEOUT,
    ));
    assert_eq!(code, PilotErrorCode::NoEmails);
    assert!(title.to_lowercase().contains("no imported mail"));
    assert!(!message.is_empty() && !hint.is_empty());

    let missing_workspace = harness.root.join("missing-workspace");
    let (code, title, message, hint) = failure(run_pilot(
        &paths,
        &missing_workspace,
        PILOT_DEFAULT_LIMIT,
        None,
        10,
        TEST_TIMEOUT,
        PILOT_TIMEOUT,
    ));
    assert_eq!(code, PilotErrorCode::WorkspaceMissing);
    assert!(!title.is_empty() && !message.is_empty() && !hint.is_empty());

    let empty_bundle = harness.root.join("empty-pipeline");
    fs::create_dir_all(&empty_bundle).unwrap();
    let (code, title, message, hint) = failure(run_pilot(
        &PipelinePaths::new(empty_bundle),
        &workspace,
        PILOT_DEFAULT_LIMIT,
        None,
        10,
        TEST_TIMEOUT,
        PILOT_TIMEOUT,
    ));
    assert_eq!(code, PilotErrorCode::MissingBundle);
    assert!(title.to_lowercase().contains("missing"));
    assert!(hint.contains("vendor_python.py"));
    assert!(message.contains("incomplete"));
}

#[test]
fn residual_safe_zone_value_blocks_pilot_with_audit_error_and_no_leak() {
    let harness = Harness::new("pilot-audit-fail");
    let workspace = create_temp_workspace(&harness.root);
    copy_stage2_fixtures(&workspace);
    let leaked_email = "residual-leak@example.com";
    let leaked_date = "2026-03-12";
    fs::write(
        workspace.join("data/safe/stray-leak.txt"),
        format!("{leaked_email} {leaked_date}"),
    )
    .expect("write stray leak");
    let paths = fast_test_pipeline(&harness.root);

    let (code, title, message, hint) = failure(run_pilot(
        &paths,
        &workspace,
        PILOT_DEFAULT_LIMIT,
        Some(7),
        10,
        TEST_TIMEOUT,
        PILOT_TIMEOUT,
    ));
    assert_eq!(code, PilotErrorCode::AuditHits);
    assert!(title.to_lowercase().contains("privacy check"));
    assert!(message.to_lowercase().contains("private details"));
    assert!(!hint.is_empty());
    let combined = format!("{title} {message} {hint}");
    assert!(!combined.contains(leaked_email));
    assert!(!combined.contains(leaked_date));
    // Local artifact paths are referenced in the hint, not raw content.
    assert!(combined.contains("side-by-side comparison"));
}
