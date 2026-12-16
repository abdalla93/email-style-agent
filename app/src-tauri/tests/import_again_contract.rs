//! Workflow-seam contract tests for Import again with atomic replacement
//! (ticket 03).
//!
//! These tests exercise the shared Source workflow: successful re-import keeps
//! the same source_id/Source record while replacing the converted `.eml` set
//! and manifest atomically, and every failure path leaves the previous files,
//! counts, and timestamp byte-for-byte intact with staging cleaned up.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use email_style_agent_lib::pipeline::{PipelineMode, PipelinePaths, resolve_pipeline_root};
use email_style_agent_lib::sources::{
    AdapterError, AddSourceOutcome, PROVIDER_OUTLOOK_NEW_PST, PROVIDER_OUTLOOK_PST,
    SOURCES_REL_PATH, SourceAdapter, SourceAdapterRegistry, SourceErrorCode, SourceImportOutcome,
    SourceImportResult, SourceOptions, SourcePreview, SourceStatus, SourceView, add_source,
    import_source, preview_source, reimport_source, sources_view,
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
            .join("email-style-agent-import-again-tests")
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

fn pst_registry() -> SourceAdapterRegistry {
    SourceAdapterRegistry::with_pst(repo_pipeline_paths())
}

fn fixture_pst() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("pipeline")
        .join("tests")
        .join("fixtures")
        .join("synthetic_sent.pst")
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
        "2026-12-16T09:00:00Z",
        &workspace_text,
        None,
    ));
    expected_updated(submit_setup_names(
        &env,
        "2026-12-16T09:01:00Z",
        DisplayNames {
            latin: "Mira Hanna".to_string(),
            arabic: "ميرا حنا".to_string(),
        },
    ));
    expected_updated(submit_setup_addresses(
        &env,
        "2026-12-16T09:02:00Z",
        vec![
            "mira@example.com".to_string(),
            "mira.ar@example.org".to_string(),
        ],
    ));
    expected_updated(complete_setup(&env, "2026-12-16T09:03:00Z"));
    workspace
}

fn set_addresses(workspace: &Path, addresses: &[&str]) {
    let path = workspace.join("profile").join("setup_state.json");
    let mut state: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&path).expect("read setup_state.json"))
            .expect("setup_state json");
    state["addresses"] = serde_json::Value::Array(
        addresses
            .iter()
            .map(|address| serde_json::Value::String((*address).to_string()))
            .collect(),
    );
    fs::write(
        path,
        serde_json::to_string_pretty(&state).expect("serialize setup_state"),
    )
    .expect("write setup_state.json");
}

fn added_source(outcome: AddSourceOutcome) -> SourceView {
    match outcome {
        AddSourceOutcome::Added { source, .. } => source,
        other => panic!("expected Added outcome, got: {other:?}"),
    }
}

fn imported_result(outcome: SourceImportOutcome) -> (SourceImportResult, Vec<SourceView>) {
    match outcome {
        SourceImportOutcome::Imported { result, view } => (result, view.sources),
        other => panic!("expected Imported outcome, got: {other:?}"),
    }
}

fn expect_import_error(outcome: SourceImportOutcome) -> (SourceErrorCode, String, String, String) {
    match outcome {
        SourceImportOutcome::Error {
            code,
            title,
            message,
            hint,
        } => (code, title, message, hint),
        other => panic!("expected import Error, got: {other:?}"),
    }
}

fn eml_root(workspace: &Path) -> PathBuf {
    workspace.join("data").join("private").join("eml")
}

fn source_dir(workspace: &Path, source_id: &str) -> PathBuf {
    eml_root(workspace).join(source_id)
}

fn only_source_dirs(workspace: &Path) -> Vec<String> {
    let root = eml_root(workspace);
    if !root.exists() {
        return Vec::new();
    }
    let mut names: Vec<String> = fs::read_dir(root)
        .expect("read eml root")
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

fn read_tree_bytes(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut files = BTreeMap::new();
    if !dir.exists() {
        return files;
    }
    let mut stack = vec![dir.to_path_buf()];
    while let Some(current) = stack.pop() {
        for entry in fs::read_dir(&current).expect("read tree directory") {
            let entry = entry.expect("tree entry");
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else {
                let relative = path
                    .strip_prefix(dir)
                    .expect("relative path")
                    .to_string_lossy()
                    .replace('\\', "/");
                files.insert(relative, fs::read(&path).expect("read tree file"));
            }
        }
    }
    files
}

fn read_manifest(path: &Path) -> Vec<serde_json::Value> {
    fs::read_to_string(path)
        .expect("read manifest")
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| serde_json::from_str(line).expect("manifest row is JSON"))
        .collect()
}

fn source_view(workspace: &Path, source_id: &str) -> SourceView {
    sources_view(workspace)
        .sources
        .into_iter()
        .find(|source| source.source_id == source_id)
        .expect("source view exists")
}

fn seed_import(
    workspace: &Path,
    source_type: &str,
    label: &str,
    now: &str,
) -> (String, SourceImportResult, Vec<SourceView>) {
    let source = added_source(add_source(
        workspace,
        "2026-12-16T10:00:00Z",
        source_type,
        label,
    ));
    let fixture = fixture_pst();
    let options = SourceOptions::pst_path(fixture.to_string_lossy());
    let (result, view) = imported_result(import_source(
        workspace,
        &pst_registry(),
        now,
        &source.source_id,
        &options,
        &["Sent Items".to_string()],
    ));
    (source.source_id, result, view)
}

#[test]
fn reimport_replaces_same_classic_source_atomically_with_changed_counts_and_mail_set() {
    let harness = Harness::new("classic-reimport");
    let workspace = create_temp_workspace(&harness.root);
    let fixture = fixture_pst();
    let fixture_before = fs::read(&fixture).expect("read fixture pst");
    let options = SourceOptions::pst_path(fixture.to_string_lossy());

    let source = added_source(add_source(
        &workspace,
        "2026-12-16T10:00:00Z",
        PROVIDER_OUTLOOK_PST,
        "Work Outlook",
    ));
    let source_id = source.source_id.clone();
    let (first_result, first_view) = imported_result(import_source(
        &workspace,
        &pst_registry(),
        "2026-12-16T10:10:00Z",
        &source_id,
        &options,
        &["Sent Items".to_string()],
    ));
    assert_eq!(first_result.imported, 3);
    assert_eq!(first_result.skipped, 1);
    assert_eq!(first_view.len(), 1);
    let old_dir = source_dir(&workspace, &source_id);
    assert!(old_dir.join("msg-0003.eml").is_file());

    // A fresh export can have a different mail set relative to configured
    // addresses; importing again must replace rather than merge/append.
    set_addresses(&workspace, &["mira@example.com"]);
    let preview = match preview_source(&workspace, &pst_registry(), PROVIDER_OUTLOOK_PST, &options)
    {
        email_style_agent_lib::sources::SourcePreviewOutcome::Ready { preview } => preview,
        other => panic!("expected ready preview, got: {other:?}"),
    };
    assert_eq!(preview.candidate_message_count, 2);
    assert!(
        old_dir.join("msg-0003.eml").is_file(),
        "preview must not touch existing converted mail"
    );

    let (result, view) = imported_result(reimport_source(
        &workspace,
        &pst_registry(),
        "2026-12-16T11:00:00Z",
        &source_id,
        "  Work Outlook Renamed  ",
        &options,
        &["Sent Items".to_string()],
    ));

    assert_eq!(result.source_id, source_id);
    assert_eq!(result.imported, 2);
    assert_eq!(result.skipped, 2);
    assert_eq!(result.dropped, 0);
    assert_eq!(result.skip_reasons.get("from_mismatch"), Some(&2));
    assert_eq!(result.folders, vec!["Sent Items".to_string()]);
    assert_eq!(result.eml_directory, "data/private/eml/src_outlook_0001");
    assert_eq!(
        result.manifest_path,
        "data/private/eml/src_outlook_0001/import_manifest.jsonl"
    );

    assert_eq!(
        view.len(),
        1,
        "re-import must not create a duplicate Source"
    );
    let updated = &view[0];
    assert_eq!(updated.source_id, source_id);
    assert_eq!(updated.source_type, PROVIDER_OUTLOOK_PST);
    assert_eq!(updated.type_label, "Outlook (classic desktop)");
    assert_eq!(updated.label, "Work Outlook Renamed");
    assert_eq!(updated.created_at, "2026-12-16T10:00:00Z");
    assert_eq!(updated.status, SourceStatus::Imported);
    let counts = updated.import_counts.as_ref().expect("counts updated");
    assert_eq!((counts.imported, counts.skipped, counts.dropped), (2, 2, 0));
    assert_eq!(
        updated.last_imported_at.as_deref(),
        Some("2026-12-16T11:00:00Z")
    );
    assert_eq!(
        updated.eml_directory.as_deref(),
        Some("data/private/eml/src_outlook_0001")
    );
    assert_eq!(
        updated.manifest_path.as_deref(),
        Some("data/private/eml/src_outlook_0001/import_manifest.jsonl")
    );

    let mut names: Vec<String> = fs::read_dir(&old_dir)
        .expect("read eml dir")
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(
        names,
        vec![
            "import_manifest.jsonl".to_string(),
            "msg-0001.eml".to_string(),
            "msg-0002.eml".to_string()
        ],
        "stale msg-0003.eml must not survive re-import"
    );
    let rows = read_manifest(&old_dir.join("import_manifest.jsonl"));
    assert_eq!(rows.len(), 4);
    assert!(rows.iter().all(|row| row["source_id"] == source_id));
    assert_eq!(
        rows.iter()
            .filter(|row| row["status"] == "imported")
            .count(),
        2
    );
    assert_eq!(
        rows.iter().filter(|row| row["status"] == "skipped").count(),
        2
    );
    for row in rows.iter().filter(|row| row["status"] == "imported") {
        let name = row["eml_file"].as_str().expect("eml file name");
        assert!(old_dir.join(name).is_file());
    }

    let store_text = fs::read_to_string(workspace.join(SOURCES_REL_PATH)).unwrap();
    let store: serde_json::Value = serde_json::from_str(&store_text).unwrap();
    assert_eq!(store["schema"], 1);
    assert_eq!(store["sources"].as_array().unwrap().len(), 1);
    assert_eq!(store["sources"][0]["source_id"], source_id);
    assert_eq!(store["sources"][0]["type"], PROVIDER_OUTLOOK_PST);
    assert_eq!(store["sources"][0]["label"], "Work Outlook Renamed");
    assert_eq!(store["sources"][0]["created_at"], "2026-12-16T10:00:00Z");
    assert_eq!(store["sources"][0]["import"]["imported"], 2);
    assert_eq!(store["sources"][0]["import"]["skipped"], 2);
    assert_eq!(
        store["sources"][0]["import"]["imported_at"],
        "2026-12-16T11:00:00Z"
    );

    assert_eq!(only_source_dirs(&workspace), vec![source_id.clone()]);
    assert_eq!(
        fs::read(&fixture).expect("reread fixture pst"),
        fixture_before,
        "original export must stay untouched"
    );
}

#[test]
fn reimport_works_for_new_outlook_source_and_preserves_type_and_id() {
    let harness = Harness::new("new-outlook-reimport");
    let workspace = create_temp_workspace(&harness.root);
    let fixture = fixture_pst();
    let options = SourceOptions::pst_path(fixture.to_string_lossy());

    let (source_id, first_result, first_view) = seed_import(
        &workspace,
        PROVIDER_OUTLOOK_NEW_PST,
        "New Outlook",
        "2026-12-16T10:10:00Z",
    );
    assert_eq!(source_id, "src_outlook_new_0001");
    assert_eq!(first_result.imported, 3);
    assert_eq!(first_view.len(), 1);

    set_addresses(&workspace, &["mira.ar@example.org"]);
    let (result, view) = imported_result(reimport_source(
        &workspace,
        &pst_registry(),
        "2026-12-16T11:30:00Z",
        &source_id,
        "New Outlook Refreshed",
        &options,
        &["Sent Items".to_string()],
    ));
    assert_eq!(result.source_id, "src_outlook_new_0001");
    assert_eq!(result.imported, 1);
    assert_eq!(result.skipped, 3);
    assert_eq!(view.len(), 1);
    let updated = &view[0];
    assert_eq!(updated.source_id, "src_outlook_new_0001");
    assert_eq!(updated.source_type, PROVIDER_OUTLOOK_NEW_PST);
    assert_eq!(updated.type_label, "Outlook (new for Windows)");
    assert_eq!(updated.label, "New Outlook Refreshed");
    assert_eq!(
        updated.import_counts.as_ref().map(|counts| (
            counts.imported,
            counts.skipped,
            counts.dropped
        )),
        Some((1, 3, 0))
    );
    assert_eq!(
        updated.last_imported_at.as_deref(),
        Some("2026-12-16T11:30:00Z")
    );

    let dir = source_dir(&workspace, &source_id);
    let mut names: Vec<String> = fs::read_dir(&dir)
        .unwrap()
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(
        names,
        vec![
            "import_manifest.jsonl".to_string(),
            "msg-0001.eml".to_string()
        ]
    );
    let manifest = fs::read_to_string(dir.join("import_manifest.jsonl")).unwrap();
    assert!(manifest.contains("\"source_id\": \"src_outlook_new_0001\""));
    assert!(!manifest.contains("mira@example.com"));
    assert_eq!(only_source_dirs(&workspace), vec![source_id]);
}

#[test]
fn failed_reimport_preserves_previous_files_counts_and_time_byte_for_byte_and_retry_succeeds() {
    let harness = Harness::new("reimport-failure-retry");
    let workspace = create_temp_workspace(&harness.root);
    let fixture = fixture_pst();
    let fixture_before = fs::read(&fixture).unwrap();
    let valid_options = SourceOptions::pst_path(fixture.to_string_lossy());

    let (source_id, _, _) = seed_import(
        &workspace,
        PROVIDER_OUTLOOK_PST,
        "Work Outlook",
        "2026-12-16T10:10:00Z",
    );
    let dir = source_dir(&workspace, &source_id);
    let previous_files = read_tree_bytes(&dir);
    let previous_store = fs::read(workspace.join(SOURCES_REL_PATH)).unwrap();
    let previous_view = source_view(&workspace, &source_id);
    assert_eq!(previous_view.label, "Work Outlook");
    assert_eq!(
        previous_view.last_imported_at.as_deref(),
        Some("2026-12-16T10:10:00Z")
    );

    // Missing fresh export.
    let missing = harness.root.join("missing-new-export.pst");
    let (code, title, message, hint) = expect_import_error(reimport_source(
        &workspace,
        &pst_registry(),
        "2026-12-16T11:00:00Z",
        &source_id,
        "Should Not Apply",
        &SourceOptions::pst_path(missing.to_string_lossy()),
        &["Sent Items".to_string()],
    ));
    assert_eq!(code, SourceErrorCode::PstNotFound);
    assert!(!title.is_empty() && !message.is_empty() && !hint.is_empty());
    for text in [&title, &message, &hint] {
        assert!(!text.contains("missing-new-export"));
        assert!(!text.contains("Should Not Apply"));
    }
    assert_eq!(read_tree_bytes(&dir), previous_files);
    assert_eq!(
        fs::read(workspace.join(SOURCES_REL_PATH)).unwrap(),
        previous_store
    );
    assert_eq!(source_view(&workspace, &source_id), previous_view);
    assert_eq!(only_source_dirs(&workspace), vec![source_id.clone()]);

    // Malformed fresh export: adapter fails during conversion.
    let malformed = harness.root.join("malformed-new-export.pst");
    fs::write(&malformed, b"PRIVATE-REIMPORT-MALFORMED-CONTENT").unwrap();
    let (code, title, message, hint) = expect_import_error(reimport_source(
        &workspace,
        &pst_registry(),
        "2026-12-16T11:05:00Z",
        &source_id,
        "Should Not Apply",
        &SourceOptions::pst_path(malformed.to_string_lossy()),
        &["Sent Items".to_string()],
    ));
    assert_eq!(code, SourceErrorCode::InvalidPst);
    for text in [&title, &message, &hint] {
        assert!(!text.contains("PRIVATE-REIMPORT-MALFORMED-CONTENT"));
        assert!(!text.contains("malformed-new-export"));
        assert!(!text.contains("Should Not Apply"));
    }
    assert_eq!(read_tree_bytes(&dir), previous_files);
    assert_eq!(
        fs::read(workspace.join(SOURCES_REL_PATH)).unwrap(),
        previous_store
    );
    assert_eq!(source_view(&workspace, &source_id), previous_view);
    assert_eq!(only_source_dirs(&workspace), vec![source_id.clone()]);

    // Empty fresh export.
    let empty = harness.root.join("empty-new-export.pst");
    fs::write(&empty, b"").unwrap();
    let (code, ..) = expect_import_error(reimport_source(
        &workspace,
        &pst_registry(),
        "2026-12-16T11:06:00Z",
        &source_id,
        "Should Not Apply",
        &SourceOptions::pst_path(empty.to_string_lossy()),
        &["Sent Items".to_string()],
    ));
    assert_eq!(code, SourceErrorCode::EmptyPst);
    assert_eq!(read_tree_bytes(&dir), previous_files);
    assert_eq!(source_view(&workspace, &source_id), previous_view);
    assert_eq!(only_source_dirs(&workspace), vec![source_id.clone()]);

    // A later retry with a valid fresh export succeeds and updates the record.
    set_addresses(&workspace, &["mira@example.com"]);
    let (result, view) = imported_result(reimport_source(
        &workspace,
        &pst_registry(),
        "2026-12-16T11:10:00Z",
        &source_id,
        "Work Outlook",
        &valid_options,
        &["Sent Items".to_string()],
    ));
    assert_eq!(result.source_id, source_id);
    assert_eq!(result.imported, 2);
    assert_eq!(result.skipped, 2);
    assert_eq!(view.len(), 1);
    assert_eq!(
        view[0]
            .import_counts
            .as_ref()
            .map(|counts| (counts.imported, counts.skipped)),
        Some((2, 2))
    );
    assert_eq!(
        view[0].last_imported_at.as_deref(),
        Some("2026-12-16T11:10:00Z")
    );
    assert!(!dir.join("msg-0003.eml").exists());
    assert_eq!(only_source_dirs(&workspace), vec![source_id]);
    assert_eq!(fs::read(&fixture).unwrap(), fixture_before);
}

enum FakeStep {
    FailAfterPartial,
    Succeed,
}

struct ScriptedAdapter {
    steps: Arc<Mutex<Vec<FakeStep>>>,
    seen_output_dirs: Arc<Mutex<Vec<PathBuf>>>,
}

impl SourceAdapter for ScriptedAdapter {
    fn source_types(&self) -> &'static [&'static str] {
        &[PROVIDER_OUTLOOK_PST]
    }

    fn preview(
        &self,
        _workspace: &Path,
        _source_type: &str,
        _options: &SourceOptions,
    ) -> Result<SourcePreview, AdapterError> {
        Err(AdapterError::Domain(SourceErrorCode::UnsupportedSourceType))
    }

    fn import(
        &self,
        _workspace: &Path,
        _source_type: &str,
        source_id: &str,
        _options: &SourceOptions,
        _selection: &[String],
        output_dir: &Path,
    ) -> Result<SourceImportResult, AdapterError> {
        self.seen_output_dirs
            .lock()
            .unwrap()
            .push(output_dir.to_path_buf());
        let step = self.steps.lock().unwrap().remove(0);
        match step {
            FakeStep::FailAfterPartial => {
                fs::create_dir_all(output_dir).unwrap();
                fs::write(output_dir.join("msg-0001.eml"), b"PARTIAL-NEW-SET\n").unwrap();
                fs::write(output_dir.join("import_manifest.jsonl"), b"{}\n").unwrap();
                Err(AdapterError::Domain(SourceErrorCode::AdapterFailed))
            }
            FakeStep::Succeed => {
                fs::create_dir_all(output_dir).unwrap();
                fs::write(output_dir.join("msg-0001.eml"), b"NEW-SET-MSG-1\n").unwrap();
                fs::write(output_dir.join("msg-0002.eml"), b"NEW-SET-MSG-2\n").unwrap();
                let row = serde_json::json!({
                    "source_id": source_id,
                    "eml_file": "msg-0001.eml",
                    "folder": "Sent Items",
                    "status": "imported",
                    "reason": null
                });
                fs::write(output_dir.join("import_manifest.jsonl"), format!("{row}\n")).unwrap();
                Ok(SourceImportResult {
                    source_id: source_id.to_string(),
                    imported: 2,
                    skipped: 0,
                    dropped: 0,
                    skip_reasons: BTreeMap::new(),
                    drop_reasons: BTreeMap::new(),
                    folders: vec!["Sent Items".to_string()],
                    eml_directory: format!("data/private/eml/{source_id}"),
                    manifest_path: format!("data/private/eml/{source_id}/import_manifest.jsonl"),
                })
            }
        }
    }
}

#[test]
fn staged_conversion_failure_cleans_staging_and_successful_swap_uses_same_source_id() {
    let harness = Harness::new("staging-cleanup-swap");
    let workspace = create_temp_workspace(&harness.root);

    let (source_id, _, _) = seed_import(
        &workspace,
        PROVIDER_OUTLOOK_PST,
        "Work Outlook",
        "2026-12-16T10:10:00Z",
    );
    let dir = source_dir(&workspace, &source_id);
    let previous_files = read_tree_bytes(&dir);
    let previous_store = fs::read(workspace.join(SOURCES_REL_PATH)).unwrap();
    let previous_view = source_view(&workspace, &source_id);

    let steps = Arc::new(Mutex::new(vec![
        FakeStep::FailAfterPartial,
        FakeStep::Succeed,
    ]));
    let seen_output_dirs = Arc::new(Mutex::new(Vec::new()));
    let scripted = ScriptedAdapter {
        steps: steps.clone(),
        seen_output_dirs: seen_output_dirs.clone(),
    };
    let registry = SourceAdapterRegistry::new().register(Box::new(scripted));

    // Adapter writes partial output into the workflow-owned staging directory
    // and then fails. Nothing from the final set may change.
    let (code, title, message, hint) = expect_import_error(reimport_source(
        &workspace,
        &registry,
        "2026-12-16T11:00:00Z",
        &source_id,
        "Should Not Apply",
        &SourceOptions::pst_path("ignored.pst"),
        &["Sent Items".to_string()],
    ));
    assert_eq!(code, SourceErrorCode::AdapterFailed);
    assert!(!title.is_empty() && !message.is_empty() && !hint.is_empty());
    assert_eq!(read_tree_bytes(&dir), previous_files);
    assert_eq!(
        fs::read(workspace.join(SOURCES_REL_PATH)).unwrap(),
        previous_store
    );
    assert_eq!(source_view(&workspace, &source_id), previous_view);
    assert_eq!(only_source_dirs(&workspace), vec![source_id.clone()]);

    {
        let seen = seen_output_dirs.lock().unwrap();
        assert_eq!(seen.len(), 1);
        assert!(
            seen[0].starts_with(eml_root(&workspace)),
            "staging must live in the Private Zone: {}",
            seen[0].display()
        );
        let name = seen[0].file_name().unwrap().to_string_lossy().into_owned();
        assert!(
            name.starts_with(".staging-"),
            "unexpected staging name {name}"
        );
        assert!(!seen[0].exists(), "staging must be cleaned up on failure");
    }

    // Retry through the same adapter seam succeeds and swaps the staged set.
    let (result, view) = imported_result(reimport_source(
        &workspace,
        &registry,
        "2026-12-16T11:15:00Z",
        &source_id,
        "Work Outlook Again",
        &SourceOptions::pst_path("ignored.pst"),
        &["Sent Items".to_string()],
    ));
    assert_eq!(result.source_id, source_id);
    assert_eq!(result.imported, 2);
    assert_eq!(result.skipped, 0);
    assert_eq!(view.len(), 1);
    assert_eq!(view[0].source_id, source_id);
    assert_eq!(view[0].label, "Work Outlook Again");
    assert_eq!(view[0].type_label, "Outlook (classic desktop)");
    assert_eq!(
        view[0].last_imported_at.as_deref(),
        Some("2026-12-16T11:15:00Z")
    );
    assert_eq!(
        view[0].import_counts.as_ref().map(|counts| (
            counts.imported,
            counts.skipped,
            counts.dropped
        )),
        Some((2, 0, 0))
    );
    assert_eq!(only_source_dirs(&workspace), vec![source_id.clone()]);
    let files = read_tree_bytes(&dir);
    assert_eq!(
        files.keys().cloned().collect::<Vec<_>>(),
        vec![
            "import_manifest.jsonl".to_string(),
            "msg-0001.eml".to_string(),
            "msg-0002.eml".to_string()
        ]
    );
    assert_eq!(files["msg-0001.eml"], b"NEW-SET-MSG-1\n");
    assert_eq!(files["msg-0002.eml"], b"NEW-SET-MSG-2\n");
    assert!(!files.contains_key("msg-0003.eml"));
    let seen = seen_output_dirs.lock().unwrap();
    assert_eq!(seen.len(), 2);
    assert!(seen[1].starts_with(eml_root(&workspace)));
    assert_ne!(seen[0], seen[1]);
    assert!(!seen[1].exists());
}

#[test]
fn storage_failure_after_confirmation_rolls_back_new_mail_and_keeps_old_record() {
    let harness = Harness::new("storage-failure-rollback");
    let workspace = create_temp_workspace(&harness.root);
    let fixture = fixture_pst();
    let options = SourceOptions::pst_path(fixture.to_string_lossy());

    let (source_id, _, _) = seed_import(
        &workspace,
        PROVIDER_OUTLOOK_PST,
        "Work Outlook",
        "2026-12-16T10:10:00Z",
    );
    let dir = source_dir(&workspace, &source_id);
    let previous_files = read_tree_bytes(&dir);
    let store_path = workspace.join(SOURCES_REL_PATH);
    let previous_store = fs::read(&store_path).unwrap();
    let previous_view = source_view(&workspace, &source_id);

    set_addresses(&workspace, &["mira@example.com"]);
    let original_permissions = fs::metadata(&store_path).unwrap().permissions();
    let mut readonly_permissions = original_permissions.clone();
    readonly_permissions.set_readonly(true);
    fs::set_permissions(&store_path, readonly_permissions).unwrap();

    let outcome = reimport_source(
        &workspace,
        &pst_registry(),
        "2026-12-16T11:00:00Z",
        &source_id,
        "Should Not Persist",
        &options,
        &["Sent Items".to_string()],
    );

    fs::set_permissions(&store_path, original_permissions).unwrap();

    let (code, title, message, hint) = expect_import_error(outcome);
    assert_eq!(code, SourceErrorCode::StoreFailed);
    assert!(!title.is_empty() && !message.is_empty() && !hint.is_empty());
    for text in [&title, &message, &hint] {
        assert!(!text.contains("Should Not Persist"));
    }

    assert_eq!(read_tree_bytes(&dir), previous_files);
    assert_eq!(fs::read(&store_path).unwrap(), previous_store);
    assert_eq!(source_view(&workspace, &source_id), previous_view);
    assert_eq!(only_source_dirs(&workspace), vec![source_id.clone()]);

    let (result, view) = imported_result(reimport_source(
        &workspace,
        &pst_registry(),
        "2026-12-16T11:20:00Z",
        &source_id,
        "Work Outlook Retried",
        &options,
        &["Sent Items".to_string()],
    ));
    assert_eq!(result.source_id, source_id);
    assert_eq!(result.imported, 2);
    assert_eq!(result.skipped, 2);
    assert_eq!(view.len(), 1);
    assert_eq!(view[0].label, "Work Outlook Retried");
    assert_eq!(
        view[0].last_imported_at.as_deref(),
        Some("2026-12-16T11:20:00Z")
    );
    assert!(!dir.join("msg-0003.eml").exists());
    assert_eq!(only_source_dirs(&workspace), vec![source_id]);
}

#[test]
fn reimport_rejects_invalid_label_and_unknown_source_without_touching_files() {
    let harness = Harness::new("reimport-invalid");
    let workspace = create_temp_workspace(&harness.root);
    let fixture = fixture_pst();
    let options = SourceOptions::pst_path(fixture.to_string_lossy());

    let source = added_source(add_source(
        &workspace,
        "2026-12-16T10:00:00Z",
        PROVIDER_OUTLOOK_PST,
        "Work Outlook",
    ));
    let source_id = source.source_id.clone();

    for label in ["   ", &"x".repeat(81), "Bad\nName"] {
        let (code, ..) = expect_import_error(reimport_source(
            &workspace,
            &pst_registry(),
            "2026-12-16T11:00:00Z",
            &source_id,
            label,
            &options,
            &["Sent Items".to_string()],
        ));
        assert_eq!(code, SourceErrorCode::InvalidLabel);
        assert!(!source_dir(&workspace, &source_id).exists());
        assert!(sources_view(&workspace).sources[0].import_counts.is_none());
    }

    let (code, ..) = expect_import_error(reimport_source(
        &workspace,
        &pst_registry(),
        "2026-12-16T11:00:00Z",
        "src_outlook_9999",
        "Unknown",
        &options,
        &["Sent Items".to_string()],
    ));
    assert_eq!(code, SourceErrorCode::UnknownSource);
    assert!(only_source_dirs(&workspace).is_empty());
    assert_eq!(sources_view(&workspace).sources.len(), 1);
    assert_eq!(sources_view(&workspace).sources[0].label, "Work Outlook");
}
