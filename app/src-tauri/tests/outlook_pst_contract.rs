//! Workflow-seam contract tests for the Outlook classic PST Source Adapter
//! (ticket 06).
//!
//! These tests run the REAL bundled CPython 3.13.17 interpreter + libpff wheel
//! against the synthetic PST fixture and temporary Workspaces. They verify the
//! Add source registry, folder preview, confirmation requirement, import
//! counts/manifests with source_id, untouched original PST, and second-source
//! readiness.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use email_style_agent_lib::pipeline::{PipelineMode, PipelinePaths, resolve_pipeline_root};
use email_style_agent_lib::sources::{
    AddSourceOutcome, PROVIDER_EML_FILES, PROVIDER_GMAIL_TAKEOUT, PROVIDER_IMAP,
    PROVIDER_MBOX_FILE, PROVIDER_MICROSOFT_GRAPH, PROVIDER_OUTLOOK_NEW_PST, PROVIDER_OUTLOOK_PST,
    PROVIDER_THUNDERBIRD, PstImportOutcome, PstPreviewOutcome, PstSourceAdapter, SOURCES_REL_PATH,
    SourceErrorCode, SourceStatus, add_source, import_pst, preview_pst, provider_catalog,
    sources_view,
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
            .join("email-style-agent-sources-tests")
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

fn added_source(outcome: AddSourceOutcome) -> email_style_agent_lib::sources::SourceView {
    match outcome {
        AddSourceOutcome::Added { source, .. } => source,
        other => panic!("expected Added outcome, got: {other:?}"),
    }
}

fn ready_preview(outcome: PstPreviewOutcome) -> email_style_agent_lib::sources::PstPreview {
    match outcome {
        PstPreviewOutcome::Ready { preview } => preview,
        other => panic!("expected Ready preview, got: {other:?}"),
    }
}

fn imported_result(
    outcome: PstImportOutcome,
) -> (
    email_style_agent_lib::sources::PstImportResult,
    email_style_agent_lib::sources::SourcesView,
) {
    match outcome {
        PstImportOutcome::Imported { result, view } => (result, view),
        other => panic!("expected Imported outcome, got: {other:?}"),
    }
}

fn expect_preview_error(outcome: PstPreviewOutcome) -> (SourceErrorCode, String, String, String) {
    match outcome {
        PstPreviewOutcome::Error {
            code,
            title,
            message,
            hint,
        } => (code, title, message, hint),
        other => panic!("expected preview Error, got: {other:?}"),
    }
}

fn expect_import_error(outcome: PstImportOutcome) -> (SourceErrorCode, String, String, String) {
    match outcome {
        PstImportOutcome::Error {
            code,
            title,
            message,
            hint,
        } => (code, title, message, hint),
        other => panic!("expected import Error, got: {other:?}"),
    }
}

fn read_manifest(path: &Path) -> Vec<serde_json::Value> {
    fs::read_to_string(path)
        .expect("read manifest")
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| serde_json::from_str(line).expect("manifest row is JSON"))
        .collect()
}

#[test]
fn classic_outlook_error_presentations_are_preserved_exactly() {
    let harness = Harness::new("classic-errors");
    let workspace = create_temp_workspace(&harness.root);
    let adapter = PstSourceAdapter::new(repo_pipeline_paths());

    let (code, title, message, hint) = expect_preview_error(preview_pst(
        &workspace,
        &adapter,
        &harness.root.join("missing.pst").to_string_lossy(),
    ));
    assert_eq!(code, SourceErrorCode::PstNotFound);
    assert_eq!(title, "PST file not found");
    assert_eq!(
        message,
        "The selected .pst file was not found. It may have been moved or renamed."
    );
    assert_eq!(
        hint,
        "Export Sent Items from Outlook classic to a .pst file, then choose that file."
    );

    let (code, title, message, hint) =
        expect_preview_error(preview_pst(&workspace, &adapter, "   "));
    assert_eq!(code, SourceErrorCode::PstNotFound);
    assert_eq!(title, "PST file not found");
    assert_eq!(
        message,
        "The selected .pst file was not found. It may have been moved or renamed. Choose a .pst file to inspect."
    );
    assert_eq!(
        hint,
        "Export Sent Items from Outlook classic to a .pst file, then choose that file."
    );

    let source = added_source(add_source(
        &workspace,
        "2026-12-15T10:00:00Z",
        PROVIDER_OUTLOOK_PST,
        "Work Outlook",
    ));
    let pst = fixture_pst();
    let pst_text = pst.to_string_lossy().into_owned();
    let (code, title, message, hint) = expect_import_error(import_pst(
        &workspace,
        &adapter,
        "2026-12-15T10:05:00Z",
        &source.source_id,
        &pst_text,
        &[],
    ));
    assert_eq!(code, SourceErrorCode::NoFoldersSelected);
    assert_eq!(title, "No folders selected");
    assert_eq!(message, "Select at least one Sent folder to import.");
    assert_eq!(
        hint,
        "Go back, select the Sent Items folder, and confirm the import."
    );

    let (code, title, message, hint) = expect_import_error(import_pst(
        &workspace,
        &adapter,
        "2026-12-15T10:05:00Z",
        &source.source_id,
        "   ",
        &["Sent Items".to_string()],
    ));
    assert_eq!(code, SourceErrorCode::PstNotFound);
    assert_eq!(title, "PST file not found");
    assert_eq!(
        message,
        "The selected .pst file was not found. It may have been moved or renamed. Choose a .pst file to import."
    );
    assert_eq!(
        hint,
        "Export Sent Items from Outlook classic to a .pst file, then choose that file."
    );
}

#[test]
fn provider_catalog_offers_both_outlook_types_first_and_keeps_agreed_order() {
    let catalog = provider_catalog();
    let ids: Vec<&str> = catalog.iter().map(|item| item.id.as_str()).collect();
    assert_eq!(
        ids,
        vec![
            PROVIDER_OUTLOOK_PST,
            PROVIDER_OUTLOOK_NEW_PST,
            PROVIDER_GMAIL_TAKEOUT,
            PROVIDER_MBOX_FILE,
            PROVIDER_EML_FILES,
            PROVIDER_THUNDERBIRD,
            PROVIDER_IMAP,
            PROVIDER_MICROSOFT_GRAPH
        ]
    );
    let labels: Vec<&str> = catalog.iter().map(|item| item.label.as_str()).collect();
    assert_eq!(
        labels,
        vec![
            "Outlook (classic desktop)",
            "Outlook (new for Windows)",
            "Gmail / Google Workspace",
            "MBOX file",
            "EML files",
            "Thunderbird",
            "IMAP (read-only)",
            "Microsoft 365 / Outlook.com (read-only)"
        ]
    );
    let outlook = catalog
        .iter()
        .find(|item| item.id == PROVIDER_OUTLOOK_PST)
        .unwrap();
    assert!(outlook.available);
    assert!(outlook.label.to_lowercase().contains("outlook"));
    assert!(outlook.availability_note.is_none());
    let outlook_new = catalog
        .iter()
        .find(|item| item.id == PROVIDER_OUTLOOK_NEW_PST)
        .unwrap();
    assert!(outlook_new.available);
    assert!(outlook_new.availability_note.is_none());
    let description = outlook_new.description.to_lowercase();
    for needle in [
        "mail-only",
        "settings",
        "files",
        "export",
        "get started",
        "calendar",
        "contacts",
    ] {
        assert!(
            description.contains(needle),
            "new Outlook description should mention {needle}: {description}"
        );
    }
    let gmail = catalog
        .iter()
        .find(|item| item.id == PROVIDER_GMAIL_TAKEOUT)
        .unwrap();
    assert!(gmail.available);
    assert!(gmail.availability_note.is_none());
    let gmail_description = gmail.description.to_lowercase();
    for needle in [
        "takeout", "mail", "sent", "all mail", ".mbox", ".zip", ".tgz",
    ] {
        assert!(
            gmail_description.contains(needle),
            "Gmail description should mention {needle}: {gmail_description}"
        );
    }
    let eml_files = catalog
        .iter()
        .find(|item| item.id == PROVIDER_EML_FILES)
        .unwrap();
    assert!(eml_files.available);
    assert!(eml_files.availability_note.is_none());
    let mbox = catalog
        .iter()
        .find(|item| item.id == PROVIDER_MBOX_FILE)
        .unwrap();
    assert!(mbox.available);
    assert!(mbox.availability_note.is_none());
    {
        let coming = PROVIDER_THUNDERBIRD;
        let provider = catalog.iter().find(|item| item.id == coming).unwrap();
        assert!(!provider.available, "{coming} must be coming later");
        assert!(
            !provider.description.trim().is_empty(),
            "{coming} needs a description"
        );
        let note = provider
            .availability_note
            .as_deref()
            .unwrap_or_default()
            .to_lowercase();
        assert!(note.contains("coming later"), "note for {coming}: {note}");
    }
    let imap = catalog
        .iter()
        .find(|item| item.id == PROVIDER_IMAP)
        .unwrap();
    assert!(imap.available);
    assert!(imap.availability_note.is_none());
    let graph = catalog
        .iter()
        .find(|item| item.id == PROVIDER_MICROSOFT_GRAPH)
        .unwrap();
    assert!(graph.available);
    assert!(graph.availability_note.is_none());
}

#[test]
fn add_source_records_type_label_and_stable_source_id_and_rejects_coming_later() {
    let harness = Harness::new("add-source");
    let workspace = create_temp_workspace(&harness.root);

    let initial = sources_view(&workspace);
    assert!(initial.problem.is_none());
    assert!(initial.sources.is_empty());
    assert_eq!(initial.providers.len(), 8);

    let first = added_source(add_source(
        &workspace,
        "2026-12-15T10:00:00Z",
        PROVIDER_OUTLOOK_PST,
        "  Work Outlook  ",
    ));
    assert_eq!(first.source_id, "src_outlook_0001");
    assert_eq!(first.source_type, PROVIDER_OUTLOOK_PST);
    assert!(first.type_label.to_lowercase().contains("outlook"));
    assert_eq!(first.label, "Work Outlook");
    assert_eq!(first.created_at, "2026-12-15T10:00:00Z");
    assert_eq!(first.status, SourceStatus::Registered);
    assert!(first.import_counts.is_none());

    // Stable across reloads.
    let reloaded = sources_view(&workspace);
    assert_eq!(reloaded.sources.len(), 1);
    assert_eq!(reloaded.sources[0], first);

    let store_path = workspace.join(SOURCES_REL_PATH);
    assert!(store_path.is_file());
    let raw: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&store_path).unwrap()).unwrap();
    assert_eq!(raw["schema"], 1);
    assert_eq!(raw["sources"][0]["source_id"], "src_outlook_0001");
    assert_eq!(raw["sources"][0]["type"], PROVIDER_OUTLOOK_PST);
    assert_eq!(raw["sources"][0]["label"], "Work Outlook");
    let raw_text = fs::read_to_string(&store_path).unwrap();
    for secret in [
        "mira@example.com",
        "mira.ar@example.org",
        "Synthetic plain sent message",
        "Synthetic attachment content",
    ] {
        assert!(!raw_text.contains(secret), "sources.json leaked {secret}");
    }

    let second = added_source(add_source(
        &workspace,
        "2026-12-15T10:01:00Z",
        PROVIDER_OUTLOOK_PST,
        "Personal Outlook",
    ));
    assert_eq!(second.source_id, "src_outlook_0002");
    assert_ne!(second.source_id, first.source_id);
    assert_eq!(sources_view(&workspace).sources.len(), 2);

    match add_source(
        &workspace,
        "2026-12-15T10:02:00Z",
        PROVIDER_THUNDERBIRD,
        "Thunderbird",
    ) {
        AddSourceOutcome::UnsupportedProvider { provider, message } => {
            assert_eq!(provider, PROVIDER_THUNDERBIRD);
            assert!(message.to_lowercase().contains("coming later"));
        }
        other => panic!("expected UnsupportedProvider, got: {other:?}"),
    }
    assert_eq!(sources_view(&workspace).sources.len(), 2);

    match add_source(
        &workspace,
        "2026-12-15T10:02:00Z",
        PROVIDER_OUTLOOK_PST,
        "   ",
    ) {
        AddSourceOutcome::Invalid { field, .. } => assert_eq!(field, "label"),
        other => panic!("expected Invalid label, got: {other:?}"),
    }
    let long_label = "x".repeat(81);
    match add_source(
        &workspace,
        "2026-12-15T10:02:00Z",
        PROVIDER_OUTLOOK_PST,
        &long_label,
    ) {
        AddSourceOutcome::Invalid { field, .. } => assert_eq!(field, "label"),
        other => panic!("expected Invalid label, got: {other:?}"),
    }
    match add_source(
        &workspace,
        "2026-12-15T10:02:00Z",
        "carrier_pigeon",
        "Birds",
    ) {
        AddSourceOutcome::Invalid { field, .. } => assert_eq!(field, "type"),
        other => panic!("expected Invalid type, got: {other:?}"),
    }
    assert_eq!(sources_view(&workspace).sources.len(), 2);
}

#[test]
fn preview_lists_sent_folder_candidates_with_counts_and_pst_errors() {
    let harness = Harness::new("preview");
    let workspace = create_temp_workspace(&harness.root);
    let adapter = PstSourceAdapter::new(repo_pipeline_paths());
    let pst = fixture_pst();
    assert!(pst.is_file(), "fixture PST missing at {}", pst.display());

    let preview = ready_preview(preview_pst(&workspace, &adapter, &pst.to_string_lossy()));
    assert_eq!(preview.pst_file_name, "synthetic_sent.pst");
    assert_eq!(preview.configured_address_count, 2);
    assert_eq!(preview.candidate_folder_count, 1);
    assert_eq!(preview.candidate_message_count, 3);
    let by_name: BTreeMap<&str, _> = preview
        .folders
        .iter()
        .map(|folder| (folder.folder.as_str(), folder))
        .collect();
    let sent = by_name.get("Sent Items").expect("Sent Items candidate");
    assert_eq!(sent.total_messages, 4);
    assert_eq!(sent.from_match_messages, 3);
    assert!(sent.candidate);
    let inbox = by_name.get("Inbox").expect("Inbox folder listed");
    assert_eq!(inbox.total_messages, 1);
    assert_eq!(inbox.from_match_messages, 0);
    assert!(!inbox.candidate);
    let archive = by_name.get("Archive").expect("Archive folder listed");
    assert_eq!(archive.total_messages, 1);
    assert_eq!(archive.from_match_messages, 1);
    assert!(!archive.candidate);

    // Preview never registers a Source or writes converted files.
    assert!(sources_view(&workspace).sources.is_empty());
    assert!(
        !workspace
            .join("data/private/eml")
            .join("src_outlook_0001")
            .exists()
    );

    let (code, title, message, hint) = expect_preview_error(preview_pst(
        &workspace,
        &adapter,
        &harness.root.join("missing.pst").to_string_lossy(),
    ));
    assert_eq!(code, SourceErrorCode::PstNotFound);
    assert!(!title.is_empty() && !message.is_empty() && !hint.is_empty());

    let empty = harness.root.join("empty.pst");
    fs::write(&empty, b"").unwrap();
    let (empty_code, empty_title, empty_message, empty_hint) =
        expect_preview_error(preview_pst(&workspace, &adapter, &empty.to_string_lossy()));
    assert_eq!(empty_code, SourceErrorCode::EmptyPst);
    assert!(!empty_title.is_empty() && !empty_message.is_empty() && !empty_hint.is_empty());

    let malformed = harness.root.join("malformed.pst");
    fs::write(&malformed, b"PRIVATE-MALFORMED-CONTENT not a pst").unwrap();
    let (bad_code, bad_title, bad_message, bad_hint) = expect_preview_error(preview_pst(
        &workspace,
        &adapter,
        &malformed.to_string_lossy(),
    ));
    assert_eq!(bad_code, SourceErrorCode::InvalidPst);
    assert_ne!(bad_title, empty_title);
    assert!(!bad_message.is_empty() && !bad_hint.is_empty());
    for text in [&bad_title, &bad_message, &bad_hint] {
        assert!(!text.contains("PRIVATE-MALFORMED-CONTENT"));
        assert!(!text.contains("malformed.pst"));
    }
}

#[test]
fn import_requires_confirmation_and_reports_imported_skipped_dropped_counts() {
    let harness = Harness::new("import-confirm");
    let workspace = create_temp_workspace(&harness.root);
    let adapter = PstSourceAdapter::new(repo_pipeline_paths());
    let pst = fixture_pst();
    let pst_text = pst.to_string_lossy().into_owned();

    let source = added_source(add_source(
        &workspace,
        "2026-12-15T10:00:00Z",
        PROVIDER_OUTLOOK_PST,
        "Work Outlook",
    ));
    let eml_dir = workspace
        .join("data")
        .join("private")
        .join("eml")
        .join(&source.source_id);

    // No confirmed folder -> no files, no manifest, source stays registered.
    let (code, title, message, hint) = expect_import_error(import_pst(
        &workspace,
        &adapter,
        "2026-12-15T10:05:00Z",
        &source.source_id,
        &pst_text,
        &[],
    ));
    assert_eq!(code, SourceErrorCode::NoFoldersSelected);
    assert!(!title.is_empty() && !message.is_empty() && !hint.is_empty());
    assert!(!eml_dir.exists());
    let view = sources_view(&workspace);
    assert_eq!(view.sources[0].status, SourceStatus::Registered);
    assert!(view.sources[0].import_counts.is_none());

    let (code, ..) = expect_import_error(import_pst(
        &workspace,
        &adapter,
        "2026-12-15T10:05:00Z",
        &source.source_id,
        &pst_text,
        &["No Such Folder".to_string()],
    ));
    assert_eq!(code, SourceErrorCode::UnknownFolder);
    assert!(!eml_dir.exists());

    let (code, ..) = expect_import_error(import_pst(
        &workspace,
        &adapter,
        "2026-12-15T10:05:00Z",
        &source.source_id,
        &pst_text,
        &["Inbox".to_string()],
    ));
    assert_eq!(code, SourceErrorCode::NotSentFolder);
    assert!(!eml_dir.exists());

    let (code, ..) = expect_import_error(import_pst(
        &workspace,
        &adapter,
        "2026-12-15T10:05:00Z",
        "src_outlook_9999",
        &pst_text,
        &["Sent Items".to_string()],
    ));
    assert_eq!(code, SourceErrorCode::UnknownSource);

    let garbage = harness.root.join("garbage.pst");
    fs::write(&garbage, b"not a pst").unwrap();
    let (code, ..) = expect_import_error(import_pst(
        &workspace,
        &adapter,
        "2026-12-15T10:05:00Z",
        &source.source_id,
        &garbage.to_string_lossy(),
        &["Sent Items".to_string()],
    ));
    assert_eq!(code, SourceErrorCode::InvalidPst);
    assert!(!eml_dir.exists());
}

#[test]
fn import_writes_eml_manifest_with_source_id_and_keeps_pst_untouched() {
    let harness = Harness::new("import-full");
    let workspace = create_temp_workspace(&harness.root);
    let adapter = PstSourceAdapter::new(repo_pipeline_paths());
    let pst = fixture_pst();
    let pst_bytes_before = fs::read(&pst).expect("read fixture PST");
    let pst_text = pst.to_string_lossy().into_owned();

    let source = added_source(add_source(
        &workspace,
        "2026-12-15T10:00:00Z",
        PROVIDER_OUTLOOK_PST,
        "Work Outlook",
    ));
    let (result, view) = imported_result(import_pst(
        &workspace,
        &adapter,
        "2026-12-15T10:05:00Z",
        &source.source_id,
        &pst_text,
        &["Sent Items".to_string()],
    ));
    assert_eq!(result.source_id, "src_outlook_0001");
    assert_eq!(result.imported, 3);
    assert_eq!(result.skipped, 1);
    assert_eq!(result.dropped, 0);
    assert_eq!(result.skip_reasons.get("from_mismatch"), Some(&1));
    assert!(result.drop_reasons.is_empty());
    assert_eq!(result.folders, vec!["Sent Items".to_string()]);
    assert_eq!(result.eml_directory, "data/private/eml/src_outlook_0001");
    assert_eq!(
        result.manifest_path,
        "data/private/eml/src_outlook_0001/import_manifest.jsonl"
    );

    let updated = &view.sources[0];
    assert_eq!(updated.source_id, "src_outlook_0001");
    assert_eq!(updated.status, SourceStatus::Imported);
    let counts = updated
        .import_counts
        .as_ref()
        .expect("import counts stored");
    assert_eq!((counts.imported, counts.skipped, counts.dropped), (3, 1, 0));
    assert_eq!(
        updated.last_imported_at.as_deref(),
        Some("2026-12-15T10:05:00Z")
    );
    assert_eq!(
        updated.manifest_path.as_deref(),
        Some("data/private/eml/src_outlook_0001/import_manifest.jsonl")
    );

    let eml_dir = workspace.join("data/private/eml/src_outlook_0001");
    let mut eml_names: Vec<String> = fs::read_dir(&eml_dir)
        .expect("read eml dir")
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name.ends_with(".eml"))
        .collect();
    eml_names.sort();
    assert_eq!(
        eml_names,
        vec![
            "msg-0001.eml".to_string(),
            "msg-0002.eml".to_string(),
            "msg-0003.eml".to_string()
        ]
    );
    for name in &eml_names {
        let bytes = fs::read(eml_dir.join(name)).unwrap();
        assert!(!bytes.is_empty(), "{name} should contain a message");
    }

    let manifest_path = workspace.join(&result.manifest_path);
    assert!(manifest_path.is_file());
    let rows = read_manifest(&manifest_path);
    assert_eq!(rows.len(), 4);
    for row in &rows {
        assert_eq!(row["source_id"], "src_outlook_0001");
        assert_eq!(row["folder"], "Sent Items");
    }
    let imported_rows: Vec<&serde_json::Value> = rows
        .iter()
        .filter(|row| row["status"] == "imported")
        .collect();
    let skipped_rows: Vec<&serde_json::Value> = rows
        .iter()
        .filter(|row| row["status"] == "skipped")
        .collect();
    assert_eq!(imported_rows.len(), 3);
    assert_eq!(skipped_rows.len(), 1);
    assert_eq!(skipped_rows[0]["reason"], "from_mismatch");
    assert!(skipped_rows[0]["eml_file"].is_null());
    for row in imported_rows {
        let file_name = row["eml_file"].as_str().expect("eml_file name");
        assert!(eml_dir.join(file_name).is_file());
        assert!(row["reason"].is_null());
    }

    // Manifest/store never contain raw mail content.
    let manifest_text = fs::read_to_string(&manifest_path).unwrap();
    let store_text = fs::read_to_string(workspace.join(SOURCES_REL_PATH)).unwrap();
    for text in [&manifest_text, &store_text] {
        for secret in [
            "mira@example.com",
            "mira.ar@example.org",
            "delegate@example.net",
            "Synthetic plain sent message",
            "Synthetic attachment content",
            "رسالة اختبار عربية",
        ] {
            assert!(!text.contains(secret), "leaked raw content: {secret}");
        }
    }

    let pst_bytes_after = fs::read(&pst).expect("re-read fixture PST");
    assert_eq!(
        pst_bytes_after, pst_bytes_before,
        "original PST must be untouched"
    );
}

#[test]
fn second_source_import_keeps_separate_manifest_rows_and_source_ids() {
    let harness = Harness::new("second-source");
    let workspace = create_temp_workspace(&harness.root);
    let adapter = PstSourceAdapter::new(repo_pipeline_paths());
    let pst = fixture_pst();
    let pst_text = pst.to_string_lossy().into_owned();
    let pst_bytes_before = fs::read(&pst).unwrap();

    let first = added_source(add_source(
        &workspace,
        "2026-12-15T10:00:00Z",
        PROVIDER_OUTLOOK_PST,
        "Work Outlook",
    ));
    let (_, _) = imported_result(import_pst(
        &workspace,
        &adapter,
        "2026-12-15T10:05:00Z",
        &first.source_id,
        &pst_text,
        &["Sent Items".to_string()],
    ));

    let second = added_source(add_source(
        &workspace,
        "2026-12-15T10:10:00Z",
        PROVIDER_OUTLOOK_PST,
        "Personal Outlook",
    ));
    assert_eq!(second.source_id, "src_outlook_0002");
    let (second_result, view) = imported_result(import_pst(
        &workspace,
        &adapter,
        "2026-12-15T10:15:00Z",
        &second.source_id,
        &pst_text,
        &["Sent Items".to_string()],
    ));
    assert_eq!(second_result.source_id, "src_outlook_0002");
    assert_eq!(second_result.imported, 3);
    assert_eq!(second_result.skipped, 1);
    assert_eq!(view.sources.len(), 2);
    assert_eq!(view.sources[0].source_id, "src_outlook_0001");
    assert_eq!(view.sources[1].source_id, "src_outlook_0002");
    assert_eq!(view.sources[1].status, SourceStatus::Imported);
    assert_eq!(
        view.sources[1]
            .import_counts
            .as_ref()
            .map(|counts| counts.imported),
        Some(3)
    );

    for source in &view.sources {
        let dir = workspace.join("data/private/eml").join(&source.source_id);
        let eml_count = fs::read_dir(&dir)
            .unwrap()
            .filter_map(|entry| entry.ok())
            .filter(|entry| entry.file_name().to_string_lossy().ends_with(".eml"))
            .count();
        assert_eq!(eml_count, 3);
        let rows = read_manifest(&dir.join("import_manifest.jsonl"));
        assert_eq!(rows.len(), 4);
        assert!(
            rows.iter()
                .all(|row| row["source_id"] == source.source_id.as_str())
        );
    }
    assert_eq!(fs::read(&pst).unwrap(), pst_bytes_before);

    let store_path = workspace.join(SOURCES_REL_PATH);
    let raw: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&store_path).unwrap()).unwrap();
    let stored = raw["sources"].as_array().expect("sources array");
    assert_eq!(stored.len(), 2);
    assert_eq!(stored[0]["source_id"], "src_outlook_0001");
    assert_eq!(stored[1]["source_id"], "src_outlook_0002");
    assert_eq!(stored[0]["type"], PROVIDER_OUTLOOK_PST);
    assert_eq!(stored[1]["type"], PROVIDER_OUTLOOK_PST);
}
