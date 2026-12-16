//! Workflow-seam contract tests for the embedded Python pipeline runner.
//!
//! These tests run the REAL bundled CPython 3.13.17 interpreter against a
//! temporary Workspace, and check that a missing interpreter or required
//! wheel is reported clearly before any script is started.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use email_style_agent_lib::pipeline::{
    BundleInfo, EXPECTED_PYTHON_VERSION, PipelineBundleView, PipelineDiagnosticsOutcome,
    PipelineFailureCode, PipelineMode, PipelinePaths, PipelineSmokeReport, PipelineTestReport,
    RunError, SmokeStatus, TestStatus, bundle_view, parse_test_runner_output,
    resolve_pipeline_root, run_diagnostics, run_pipeline_smoke, verify_bundle,
};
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
            .join("email-style-agent-pipeline-tests")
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
            latin: "Test User".to_string(),
            arabic: "مستخدم اختبار".to_string(),
        },
    ));
    expected_updated(submit_setup_addresses(
        &env,
        "2026-12-15T09:02:00Z",
        vec!["test@example.com".to_string()],
    ));
    expected_updated(complete_setup(&env, "2026-12-15T09:03:00Z"));
    assert!(workspace.join("profile").join("setup_state.json").is_file());
    workspace
}

fn empty_manifest_json() -> String {
    serde_json::json!({
        "schema": 1,
        "pythonVersion": "3.13.17",
        "requirements": [],
        "requiredImports": [],
        "verifiedImports": [],
        "installed": []
    })
    .to_string()
}

fn write_fake_bundle(root: &Path, manifest: Option<&str>) -> PipelinePaths {
    fs::create_dir_all(
        root.join("vendor")
            .join("python")
            .join("Lib")
            .join("site-packages"),
    )
    .expect("create fake site-packages");
    fs::write(root.join("vendor").join("python").join("python.exe"), b"MZ")
        .expect("write fake python.exe");
    fs::write(
        root.join("vendor").join("python").join("python313._pth"),
        "python313.zip\n.\nLib\\site-packages\nimport site\n",
    )
    .expect("write fake pth");
    if let Some(manifest) = manifest {
        fs::write(
            root.join("vendor")
                .join("python")
                .join("Lib")
                .join("site-packages")
                .join(".vendor-manifest.json"),
            manifest,
        )
        .expect("write fake manifest");
    }
    fs::write(root.join("run_tests.py"), "# fake runner\n").expect("write fake runner");
    fs::write(root.join("embedding_models.json"), "{}\n").expect("write fake catalog");
    fs::create_dir_all(root.join("scripts")).expect("create fake scripts");
    for script in [
        "smoke.py",
        "pst_adapter.py",
        "imap_adapter.py",
        "graph_adapter.py",
        "eml_adapter.py",
        "gmail_takeout_adapter.py",
        "thunderbird_adapter.py",
        "mbox_file_adapter.py",
        "mbox_common.py",
        "parse.py",
        "injection_scan.py",
        "redact.py",
        "redact_audit.py",
        "run_pilot.py",
        "run_full.py",
        "embedding_models.py",
        "build_index.py",
        "retrieve.py",
        "stats.py",
        "email_types.py",
        "email_types_common.py",
        "recipients.py",
        "people.py",
        "recipient_common.py",
        "redact_incoming.py",
        "answer_bank.py",
        "answer_bank_common.py",
        "history.py",
        "suggest.py",
        "voice_check.py",
        "fact_check.py",
        "redact_field.py",
        "suggestion_answers.py",
        "reply_coverage.py",
        "learning.py",
        "suggestion_feedback.py",
        "lessons.py",
        "embedding_smoke.py",
    ] {
        fs::write(
            root.join("scripts").join(script),
            "# fake pipeline script\n",
        )
        .expect("write fake script");
    }
    fs::create_dir_all(root.join("tests")).expect("create fake tests");
    PipelinePaths::new(root.to_path_buf())
}

#[test]
fn real_bundle_verifies_with_bundled_interpreter_and_manifest() {
    let paths = repo_pipeline_paths();
    assert!(
        paths.python_exe().is_file(),
        "bundled Python missing at {}; run `python pipeline/scripts/vendor_python.py` and `python pipeline/scripts/vendor_wheels.py`",
        paths.python_exe().display()
    );

    let bundle = verify_bundle(&paths).expect("real pipeline bundle must be complete");
    assert_eq!(bundle.python_version, EXPECTED_PYTHON_VERSION);
    assert!(bundle.python_exe.to_lowercase().ends_with("python.exe"));
    assert!(bundle.python_exe.contains("pipeline"));
    assert!(Path::new(&bundle.pipeline_root).is_dir());

    let view = bundle_view(&paths);
    match view {
        PipelineBundleView::Ready { bundle: viewed } => assert_eq!(viewed, bundle),
        other => panic!("expected Ready bundle view, got: {other:?}"),
    }
}

#[test]
fn real_embedded_interpreter_runs_tests_and_smoke_against_temp_workspace() {
    let paths = repo_pipeline_paths();
    let harness = Harness::new("success");
    let workspace = create_temp_workspace(&harness.root);

    let outcome = run_diagnostics(&paths, &workspace);

    let (bundle, tests, smoke): (BundleInfo, PipelineTestReport, PipelineSmokeReport) =
        match outcome {
            PipelineDiagnosticsOutcome::Ran {
                bundle,
                tests,
                smoke,
            } => (bundle, tests, smoke),
            other => panic!("expected Ran outcome, got: {other:?}"),
        };

    assert_eq!(bundle.python_version, EXPECTED_PYTHON_VERSION);
    assert_eq!(tests.status, TestStatus::Passed);
    assert_eq!(tests.failed, 0);
    assert_eq!(tests.failed_ids, Vec::<String>::new());
    assert!(
        tests.passed >= 20,
        "expected the starter suite to run, got {tests:?}"
    );
    assert_eq!(tests.total, tests.passed + tests.failed + tests.skipped);
    assert_eq!(tests.exit_code, Some(0));

    assert_eq!(smoke.status, SmokeStatus::Passed);
    assert_eq!(
        smoke.python_version.as_deref(),
        Some(EXPECTED_PYTHON_VERSION)
    );
    assert!(
        smoke
            .sqlite_version
            .as_deref()
            .map(|v| v.starts_with("3."))
            .unwrap_or(false),
        "unexpected sqlite version: {:?}",
        smoke.sqlite_version
    );
    assert!(smoke.fts5, "FTS5 must work in the bundled interpreter");
    assert!(smoke.workspace_roundtrip);
    assert!(smoke.nonce_verified);
    assert_eq!(smoke.exit_code, Some(0));
    assert_eq!(smoke.error, None);

    let safe_dir = workspace.join("data").join("safe");
    let leftovers: Vec<_> = fs::read_dir(&safe_dir)
        .expect("read data/safe")
        .filter_map(|entry| entry.ok())
        .filter(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with(".pipeline-smoke-")
        })
        .collect();
    assert!(leftovers.is_empty(), "smoke probe should be cleaned up");
}

#[test]
fn missing_bundle_fails_clearly_before_running_scripts() {
    let harness = Harness::new("missing-bundle");
    let paths = PipelinePaths::new(harness.root.join("empty-pipeline"));
    fs::create_dir_all(paths.root()).expect("create empty pipeline root");

    let missing = verify_bundle(&paths).expect_err("empty bundle must fail verification");
    assert!(
        missing
            .missing
            .iter()
            .any(|item| item == "vendor/python/python.exe"),
        "missing interpreter path should be listed: {:?}",
        missing.missing
    );
    assert!(missing.missing.iter().any(|item| item == "run_tests.py"));
    assert!(
        missing
            .missing
            .iter()
            .any(|item| item == "scripts/smoke.py")
    );
    assert!(missing.message.contains("incomplete"));
    assert!(missing.hint.contains("vendor_python.py"));
    assert!(missing.hint.contains("vendor_wheels.py"));

    let outcome = run_diagnostics(&paths, &harness.root);
    match outcome {
        PipelineDiagnosticsOutcome::Failure {
            code,
            title,
            message,
            hint,
            missing: listed,
        } => {
            assert_eq!(code, PipelineFailureCode::MissingBundle);
            assert!(title.to_lowercase().contains("missing"));
            assert!(!message.is_empty());
            assert!(hint.contains("vendor_python.py"));
            assert!(!listed.is_empty());
        }
        other => panic!("expected MissingBundle failure, got: {other:?}"),
    }

    match bundle_view(&paths) {
        PipelineBundleView::Missing {
            missing: listed,
            hint,
            ..
        } => {
            assert!(!listed.is_empty());
            assert!(hint.contains("vendor_python.py"));
        }
        other => panic!("expected Missing bundle view, got: {other:?}"),
    }
}

#[test]
fn bundle_with_disabled_site_packages_is_rejected() {
    let harness = Harness::new("pth-disabled");
    let paths = write_fake_bundle(&harness.root.join("bundle"), Some(&empty_manifest_json()));
    fs::write(
        paths
            .root()
            .join("vendor")
            .join("python")
            .join("python313._pth"),
        "python313.zip\n.\n#import site\n",
    )
    .expect("write disabled pth");

    let missing = verify_bundle(&paths).expect_err("pth without site-packages must fail");
    assert!(
        missing
            .missing
            .iter()
            .any(|item| item.contains("python313._pth")),
        "pth problem should be listed: {:?}",
        missing.missing
    );

    fs::write(
        paths
            .root()
            .join("vendor")
            .join("python")
            .join("python313._pth"),
        "python313.zip\n.\nLib\\site-packages\nimport site\n",
    )
    .expect("write enabled pth");
    assert!(verify_bundle(&paths).is_ok());
}

#[test]
fn bundle_missing_manifest_or_required_wheel_is_rejected() {
    let harness = Harness::new("missing-wheel");
    let paths = write_fake_bundle(&harness.root.join("bundle-no-manifest"), None);
    let missing = verify_bundle(&paths).expect_err("missing manifest must fail");
    assert!(
        missing
            .missing
            .iter()
            .any(|item| item.contains(".vendor-manifest.json")),
        "manifest should be listed: {:?}",
        missing.missing
    );

    let manifest_path = paths
        .root()
        .join("vendor")
        .join("python")
        .join("Lib")
        .join("site-packages")
        .join(".vendor-manifest.json");
    let unverified = serde_json::json!({
        "schema": 1,
        "pythonVersion": "3.13.17",
        "requirements": ["libpff-python==20261030"],
        "requiredImports": [{"requirement": "libpff-python==20261030", "module": "pypff"}],
        "verifiedImports": [],
        "installed": []
    })
    .to_string();
    fs::write(&manifest_path, &unverified).expect("write unverified manifest");
    let missing = verify_bundle(&paths).expect_err("unverified wheel must fail");
    assert!(
        missing
            .missing
            .iter()
            .any(|item| item.contains("libpff-python") && item.contains("pypff")),
        "required wheel should be listed: {:?}",
        missing.missing
    );

    let verified_but_not_installed = serde_json::json!({
        "schema": 1,
        "pythonVersion": "3.13.17",
        "requirements": ["libpff-python==20261030"],
        "requiredImports": [{"requirement": "libpff-python==20261030", "module": "pypff"}],
        "verifiedImports": ["pypff"],
        "installed": []
    })
    .to_string();
    fs::write(&manifest_path, &verified_but_not_installed).expect("write manifest");
    let missing = verify_bundle(&paths).expect_err("missing installed wheel must fail");
    assert!(
        missing
            .missing
            .iter()
            .any(|item| item.contains("libpff-python")),
        "installed wheel should be listed: {:?}",
        missing.missing
    );

    let complete = serde_json::json!({
        "schema": 1,
        "pythonVersion": "3.13.17",
        "requirements": ["libpff-python==20261030"],
        "requiredImports": [{"requirement": "libpff-python==20261030", "module": "pypff"}],
        "verifiedImports": ["pypff"],
        "installed": [{"name": "libpff-python", "version": "20261030"}]
    })
    .to_string();
    fs::write(&manifest_path, complete).expect("write complete manifest");
    let bundle = verify_bundle(&paths).expect("complete fake bundle should verify");
    assert_eq!(bundle.required_imports, vec!["pypff".to_string()]);
    assert_eq!(
        bundle.installed_packages,
        vec!["libpff-python 20261030".to_string()]
    );
}

#[test]
fn resolve_pipeline_root_uses_dev_repo_or_packaged_resource_dir() {
    let harness = Harness::new("resolve");
    let manifest_dir = harness.root.join("app").join("src-tauri");
    fs::create_dir_all(&manifest_dir).expect("create manifest dir");
    fs::create_dir_all(harness.root.join("pipeline")).expect("create dev pipeline");
    let resource_dir = harness.root.join("resources");
    fs::create_dir_all(&resource_dir).expect("create resource dir");

    let dev = resolve_pipeline_root(PipelineMode::Dev, Some(&resource_dir), &manifest_dir);
    assert_eq!(dev, harness.root.join("pipeline"));

    let packaged =
        resolve_pipeline_root(PipelineMode::Packaged, Some(&resource_dir), &manifest_dir);
    assert_eq!(packaged, resource_dir.join("pipeline"));
}

#[test]
fn test_runner_output_parser_reports_failed_counts_and_rejects_bad_output() {
    let failing = "PASSED test_a\n\
FAILED test_b\n\
PIPELINE_RESULT {\"passed\":1,\"failed\":1,\"skipped\":1,\"total\":3,\"tests\":[\
{\"id\":\"test_a\",\"status\":\"passed\"},\
{\"id\":\"test_b\",\"status\":\"failed\"},\
{\"id\":\"test_c\",\"status\":\"skipped\"}]}\n";
    let report = parse_test_runner_output(failing, Some(1)).expect("parse failing runner output");
    assert_eq!(report.status, TestStatus::Failed);
    assert_eq!(report.passed, 1);
    assert_eq!(report.failed, 1);
    assert_eq!(report.skipped, 1);
    assert_eq!(report.total, 3);
    assert_eq!(report.exit_code, Some(1));
    assert_eq!(report.failed_ids, vec!["test_b".to_string()]);

    let passing = "PIPELINE_RESULT {\"passed\":2,\"failed\":0,\"skipped\":0,\"total\":2,\
\"tests\":[{\"id\":\"a\",\"status\":\"passed\"},{\"id\":\"b\",\"status\":\"passed\"}]}\n";
    let report = parse_test_runner_output(passing, Some(0)).expect("parse passing runner output");
    assert_eq!(report.status, TestStatus::Passed);
    assert_eq!(report.passed, 2);
    assert_eq!(report.failed, 0);

    assert!(matches!(
        parse_test_runner_output("no result line here\n", Some(1)),
        Err(RunError::Malformed(_))
    ));

    let inconsistent = "PIPELINE_RESULT {\"passed\":5,\"failed\":0,\"skipped\":0,\"total\":1,\
\"tests\":[{\"id\":\"a\",\"status\":\"passed\"}]}\n";
    assert!(matches!(
        parse_test_runner_output(inconsistent, Some(0)),
        Err(RunError::Malformed(_))
    ));
}

#[test]
fn real_smoke_script_failure_is_reported_with_only_safe_error_line() {
    let paths = repo_pipeline_paths();
    let harness = Harness::new("smoke-fail");
    let missing_workspace = harness.root.join("private-name-workspace-does-not-exist");

    let report = run_pipeline_smoke(
        &paths,
        &missing_workspace,
        "nonce-safe-check",
        Duration::from_secs(30),
    )
    .expect("smoke runner should return a report for a script failure");

    assert_eq!(report.status, SmokeStatus::Failed);
    assert_eq!(report.exit_code, Some(1));
    assert!(!report.fts5);
    assert!(!report.workspace_roundtrip);
    assert!(!report.nonce_verified);
    let error = report
        .error
        .expect("failure should include a safe error line");
    assert!(
        error.starts_with("FileNotFoundError at smoke.py:"),
        "unexpected smoke error: {error}"
    );
    assert!(!error.contains("private-name-workspace-does-not-exist"));
    assert!(!error.contains("No such file"));
}

#[test]
fn diagnostics_requires_an_existing_workspace() {
    let paths = repo_pipeline_paths();
    let harness = Harness::new("workspace-missing");
    let missing_workspace = harness.root.join("no-workspace");

    match run_diagnostics(&paths, &missing_workspace) {
        PipelineDiagnosticsOutcome::Failure {
            code,
            title,
            hint,
            missing,
            ..
        } => {
            assert_eq!(code, PipelineFailureCode::WorkspaceMissing);
            assert!(title.to_lowercase().contains("workspace"));
            assert!(!hint.is_empty());
            assert!(missing.is_empty());
        }
        other => panic!("expected WorkspaceMissing failure, got: {other:?}"),
    }
}
