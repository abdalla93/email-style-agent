//! Workflow-seam contract tests for the Outlook (new for Windows) Source Type
//! and the generalized Source-Type-driven workflow (ticket 02).
//!
//! These tests run the REAL bundled CPython interpreter + libpff wheel against
//! the synthetic PST fixture and temporary Workspaces. They cover the full
//! catalog order/availability, both Outlook Source Type ids/prefixes, preview,
//! confirmation gating, import artifacts/manifest, input errors, and safe
//! error presentations.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use email_style_agent_lib::pipeline::{PipelineMode, PipelinePaths, resolve_pipeline_root};
use email_style_agent_lib::sources::{
    AdapterError, AddSourceOutcome, PROVIDER_EML_FILES, PROVIDER_GMAIL_TAKEOUT, PROVIDER_IMAP,
    PROVIDER_MBOX_FILE, PROVIDER_MICROSOFT_GRAPH, PROVIDER_OUTLOOK_NEW_PST, PROVIDER_OUTLOOK_PST,
    PROVIDER_THUNDERBIRD, SOURCES_REL_PATH, SourceAdapter, SourceAdapterRegistry, SourceErrorCode,
    SourceImportOutcome, SourceImportResult, SourceOptions, SourcePreview, SourcePreviewOutcome,
    SourceStatus, SourceView, add_source, import_source, preview_source, provider_catalog,
    source_type_catalog, sources_view,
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
            .join("email-style-agent-outlook-new-tests")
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

fn added_source(outcome: AddSourceOutcome) -> SourceView {
    match outcome {
        AddSourceOutcome::Added { source, .. } => source,
        other => panic!("expected Added outcome, got: {other:?}"),
    }
}

fn ready_preview(outcome: SourcePreviewOutcome) -> SourcePreview {
    match outcome {
        SourcePreviewOutcome::Ready { preview } => preview,
        other => panic!("expected Ready preview, got: {other:?}"),
    }
}

fn imported_result(outcome: SourceImportOutcome) -> SourceImportResult {
    match outcome {
        SourceImportOutcome::Imported { result, .. } => result,
        other => panic!("expected Imported outcome, got: {other:?}"),
    }
}

fn expect_preview_error(
    outcome: SourcePreviewOutcome,
) -> (SourceErrorCode, String, String, String) {
    match outcome {
        SourcePreviewOutcome::Error {
            code,
            title,
            message,
            hint,
        } => (code, title, message, hint),
        other => panic!("expected preview Error, got: {other:?}"),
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

fn read_manifest(path: &Path) -> Vec<serde_json::Value> {
    fs::read_to_string(path)
        .expect("read manifest")
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| serde_json::from_str(line).expect("manifest row is JSON"))
        .collect()
}

#[test]
fn source_type_catalog_lists_all_eight_in_agreed_order_with_both_outlook_types_enabled() {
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
            PROVIDER_MICROSOFT_GRAPH,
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
            "Microsoft 365 / Outlook.com (read-only)",
        ]
    );

    let classic = catalog
        .iter()
        .find(|item| item.id == PROVIDER_OUTLOOK_PST)
        .unwrap();
    assert!(classic.available);
    assert!(classic.availability_note.is_none());
    assert_eq!(
        classic.description,
        "Export Sent Items to a .pst file, then convert Sent mail to .eml files in your Private Zone."
    );

    let new_outlook = catalog
        .iter()
        .find(|item| item.id == PROVIDER_OUTLOOK_NEW_PST)
        .unwrap();
    assert!(new_outlook.available);
    assert!(new_outlook.availability_note.is_none());
    let description = new_outlook.description.to_lowercase();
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

    let descriptors = source_type_catalog();
    assert_eq!(descriptors.len(), 8);
    let prefixes: BTreeMap<&str, &str> = descriptors
        .iter()
        .map(|descriptor| (descriptor.id, descriptor.prefix))
        .collect();
    assert_eq!(
        prefixes,
        BTreeMap::from([
            (PROVIDER_OUTLOOK_PST, "outlook"),
            (PROVIDER_OUTLOOK_NEW_PST, "outlook_new"),
            (PROVIDER_GMAIL_TAKEOUT, "gmail"),
            (PROVIDER_MBOX_FILE, "mbox"),
            (PROVIDER_EML_FILES, "eml"),
            (PROVIDER_THUNDERBIRD, "thunderbird"),
            (PROVIDER_IMAP, "imap"),
            (PROVIDER_MICROSOFT_GRAPH, "graph"),
        ])
    );
}

#[test]
fn add_source_records_new_outlook_with_outlook_new_prefix_and_schema_v1() {
    let harness = Harness::new("new-add");
    let workspace = create_temp_workspace(&harness.root);

    let initial = sources_view(&workspace);
    assert!(initial.problem.is_none());
    assert!(initial.sources.is_empty());
    assert_eq!(initial.providers.len(), 8);

    let first_new = added_source(add_source(
        &workspace,
        "2026-12-16T10:00:00Z",
        PROVIDER_OUTLOOK_NEW_PST,
        "  New Outlook  ",
    ));
    assert_eq!(first_new.source_id, "src_outlook_new_0001");
    assert_eq!(first_new.source_type, PROVIDER_OUTLOOK_NEW_PST);
    assert_eq!(first_new.type_label, "Outlook (new for Windows)");
    assert_eq!(first_new.label, "New Outlook");
    assert_eq!(first_new.created_at, "2026-12-16T10:00:00Z");
    assert_eq!(first_new.status, SourceStatus::Registered);
    assert!(first_new.import_counts.is_none());

    let second_new = added_source(add_source(
        &workspace,
        "2026-12-16T10:01:00Z",
        PROVIDER_OUTLOOK_NEW_PST,
        "New Outlook Work",
    ));
    assert_eq!(second_new.source_id, "src_outlook_new_0002");
    assert_eq!(second_new.type_label, "Outlook (new for Windows)");

    let first_classic = added_source(add_source(
        &workspace,
        "2026-12-16T10:02:00Z",
        PROVIDER_OUTLOOK_PST,
        "Classic Outlook",
    ));
    assert_eq!(first_classic.source_id, "src_outlook_0001");
    assert_eq!(first_classic.source_type, PROVIDER_OUTLOOK_PST);
    assert_eq!(first_classic.type_label, "Outlook (classic desktop)");

    let second_classic = added_source(add_source(
        &workspace,
        "2026-12-16T10:03:00Z",
        PROVIDER_OUTLOOK_PST,
        "Classic Personal",
    ));
    assert_eq!(second_classic.source_id, "src_outlook_0002");

    // Stable across reloads with friendly per-type labels.
    let reloaded = sources_view(&workspace);
    assert_eq!(reloaded.problem, None);
    assert_eq!(reloaded.sources.len(), 4);
    assert_eq!(
        reloaded
            .sources
            .iter()
            .map(|source| (source.source_id.as_str(), source.type_label.as_str()))
            .collect::<Vec<_>>(),
        vec![
            ("src_outlook_new_0001", "Outlook (new for Windows)"),
            ("src_outlook_new_0002", "Outlook (new for Windows)"),
            ("src_outlook_0001", "Outlook (classic desktop)"),
            ("src_outlook_0002", "Outlook (classic desktop)"),
        ]
    );

    let store_path = workspace.join(SOURCES_REL_PATH);
    let raw_text = fs::read_to_string(&store_path).unwrap();
    let raw: serde_json::Value = serde_json::from_str(&raw_text).unwrap();
    assert_eq!(raw["schema"], 1);
    let stored = raw["sources"].as_array().expect("sources array");
    assert_eq!(stored.len(), 4);
    assert_eq!(stored[0]["source_id"], "src_outlook_new_0001");
    assert_eq!(stored[0]["type"], PROVIDER_OUTLOOK_NEW_PST);
    assert_eq!(stored[0]["label"], "New Outlook");
    assert_eq!(stored[1]["source_id"], "src_outlook_new_0002");
    assert_eq!(stored[2]["source_id"], "src_outlook_0001");
    assert_eq!(stored[2]["type"], PROVIDER_OUTLOOK_PST);
    assert_eq!(stored[3]["source_id"], "src_outlook_0002");
    for secret in [
        "mira@example.com",
        "mira.ar@example.org",
        "Synthetic plain sent message",
        "Synthetic attachment content",
    ] {
        assert!(!raw_text.contains(secret), "sources.json leaked {secret}");
    }

    match add_source(
        &workspace,
        "2026-12-16T10:04:00Z",
        PROVIDER_THUNDERBIRD,
        "Thunderbird",
    ) {
        AddSourceOutcome::UnsupportedProvider { provider, message } => {
            assert_eq!(provider, PROVIDER_THUNDERBIRD);
            assert!(message.to_lowercase().contains("coming later"));
        }
        other => panic!("expected UnsupportedProvider, got: {other:?}"),
    }
    assert_eq!(sources_view(&workspace).sources.len(), 4);
}

#[test]
fn new_outlook_preview_uses_pst_candidates_and_reuses_safe_pst_errors() {
    let harness = Harness::new("new-preview");
    let workspace = create_temp_workspace(&harness.root);
    let registry = pst_registry();
    let pst = fixture_pst();
    assert!(pst.is_file(), "fixture PST missing at {}", pst.display());
    let pst_text = pst.to_string_lossy().into_owned();
    let options = SourceOptions::pst_path(&pst_text);

    let preview = ready_preview(preview_source(
        &workspace,
        &registry,
        PROVIDER_OUTLOOK_NEW_PST,
        &options,
    ));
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
            .join("data/private/eml/src_outlook_new_0001")
            .exists()
    );

    let classic_preview = ready_preview(preview_source(
        &workspace,
        &registry,
        PROVIDER_OUTLOOK_PST,
        &options,
    ));
    assert_eq!(classic_preview, preview);

    // Classic and new Outlook share the same safe PST error presentations.
    let missing = harness.root.join("missing-new.pst");
    let missing_text = missing.to_string_lossy().into_owned();
    let new_missing = expect_preview_error(preview_source(
        &workspace,
        &registry,
        PROVIDER_OUTLOOK_NEW_PST,
        &SourceOptions::pst_path(&missing_text),
    ));
    let classic_missing = expect_preview_error(preview_source(
        &workspace,
        &registry,
        PROVIDER_OUTLOOK_PST,
        &SourceOptions::pst_path(&missing_text),
    ));
    assert_eq!(new_missing, classic_missing);
    assert_eq!(new_missing.0, SourceErrorCode::PstNotFound);
    assert!(!new_missing.1.is_empty() && !new_missing.2.is_empty() && !new_missing.3.is_empty());

    let empty = harness.root.join("empty-new.pst");
    fs::write(&empty, b"").unwrap();
    let empty_text = empty.to_string_lossy().into_owned();
    let new_empty = expect_preview_error(preview_source(
        &workspace,
        &registry,
        PROVIDER_OUTLOOK_NEW_PST,
        &SourceOptions::pst_path(&empty_text),
    ));
    let classic_empty = expect_preview_error(preview_source(
        &workspace,
        &registry,
        PROVIDER_OUTLOOK_PST,
        &SourceOptions::pst_path(&empty_text),
    ));
    assert_eq!(new_empty, classic_empty);
    assert_eq!(new_empty.0, SourceErrorCode::EmptyPst);

    let malformed = harness.root.join("malformed-new.pst");
    fs::write(&malformed, b"PRIVATE-MALFORMED-CONTENT not a pst").unwrap();
    let malformed_text = malformed.to_string_lossy().into_owned();
    let new_bad = expect_preview_error(preview_source(
        &workspace,
        &registry,
        PROVIDER_OUTLOOK_NEW_PST,
        &SourceOptions::pst_path(&malformed_text),
    ));
    let classic_bad = expect_preview_error(preview_source(
        &workspace,
        &registry,
        PROVIDER_OUTLOOK_PST,
        &SourceOptions::pst_path(&malformed_text),
    ));
    assert_eq!(new_bad, classic_bad);
    assert_eq!(new_bad.0, SourceErrorCode::InvalidPst);
    for text in [&new_bad.1, &new_bad.2, &new_bad.3] {
        assert!(!text.contains("PRIVATE-MALFORMED-CONTENT"));
        assert!(!text.contains("malformed-new.pst"));
    }

    let empty_path = expect_preview_error(preview_source(
        &workspace,
        &registry,
        PROVIDER_OUTLOOK_NEW_PST,
        &SourceOptions::default(),
    ));
    assert_eq!(empty_path.0, SourceErrorCode::PstNotFound);
    assert!(empty_path.2.contains("Choose a .pst file to inspect."));

    let bare_workspace = harness.root.join("bare-workspace");
    fs::create_dir_all(&bare_workspace).unwrap();
    let new_setup = expect_preview_error(preview_source(
        &bare_workspace,
        &registry,
        PROVIDER_OUTLOOK_NEW_PST,
        &options,
    ));
    let classic_setup = expect_preview_error(preview_source(
        &bare_workspace,
        &registry,
        PROVIDER_OUTLOOK_PST,
        &options,
    ));
    assert_eq!(new_setup, classic_setup);
    assert_eq!(new_setup.0, SourceErrorCode::SetupMissing);
    assert!(!new_setup.1.is_empty() && !new_setup.2.is_empty() && !new_setup.3.is_empty());

    for source_type in [PROVIDER_GMAIL_TAKEOUT, "carrier_pigeon"] {
        let (code, title, message, hint) =
            expect_preview_error(preview_source(&workspace, &registry, source_type, &options));
        assert_eq!(code, SourceErrorCode::UnsupportedSourceType);
        assert!(!title.is_empty() && !message.is_empty() && !hint.is_empty());
    }
}

#[test]
fn new_outlook_import_requires_selection_and_writes_eml_manifest_under_outlook_new_id() {
    let harness = Harness::new("new-import");
    let workspace = create_temp_workspace(&harness.root);
    let registry = pst_registry();
    let pst = fixture_pst();
    let pst_bytes_before = fs::read(&pst).expect("read fixture PST");
    let pst_text = pst.to_string_lossy().into_owned();
    let options = SourceOptions::pst_path(&pst_text);

    let source = added_source(add_source(
        &workspace,
        "2026-12-16T10:00:00Z",
        PROVIDER_OUTLOOK_NEW_PST,
        "New Outlook",
    ));
    assert_eq!(source.source_id, "src_outlook_new_0001");
    let classic = added_source(add_source(
        &workspace,
        "2026-12-16T10:01:00Z",
        PROVIDER_OUTLOOK_PST,
        "Classic Outlook",
    ));
    assert_eq!(classic.source_id, "src_outlook_0001");

    let new_eml_dir = workspace
        .join("data")
        .join("private")
        .join("eml")
        .join("src_outlook_new_0001");

    // No confirmed folder -> no files, no manifest, source stays registered.
    let new_no_folders = expect_import_error(import_source(
        &workspace,
        &registry,
        "2026-12-16T10:05:00Z",
        &source.source_id,
        &options,
        &[],
    ));
    let classic_no_folders = expect_import_error(import_source(
        &workspace,
        &registry,
        "2026-12-16T10:05:00Z",
        &classic.source_id,
        &options,
        &[],
    ));
    assert_eq!(new_no_folders, classic_no_folders);
    assert_eq!(new_no_folders.0, SourceErrorCode::NoFoldersSelected);
    assert!(!new_eml_dir.exists());
    let view = sources_view(&workspace);
    let new_record = view
        .sources
        .iter()
        .find(|item| item.source_id == source.source_id)
        .unwrap();
    assert_eq!(new_record.status, SourceStatus::Registered);
    assert!(new_record.import_counts.is_none());

    let unknown_folder = expect_import_error(import_source(
        &workspace,
        &registry,
        "2026-12-16T10:05:00Z",
        &source.source_id,
        &options,
        &["No Such Folder".to_string()],
    ));
    let classic_unknown_folder = expect_import_error(import_source(
        &workspace,
        &registry,
        "2026-12-16T10:05:00Z",
        &classic.source_id,
        &options,
        &["No Such Folder".to_string()],
    ));
    assert_eq!(unknown_folder, classic_unknown_folder);
    assert_eq!(unknown_folder.0, SourceErrorCode::UnknownFolder);
    assert!(!new_eml_dir.exists());

    let not_sent = expect_import_error(import_source(
        &workspace,
        &registry,
        "2026-12-16T10:05:00Z",
        &source.source_id,
        &options,
        &["Inbox".to_string()],
    ));
    let classic_not_sent = expect_import_error(import_source(
        &workspace,
        &registry,
        "2026-12-16T10:05:00Z",
        &classic.source_id,
        &options,
        &["Inbox".to_string()],
    ));
    assert_eq!(not_sent, classic_not_sent);
    assert_eq!(not_sent.0, SourceErrorCode::NotSentFolder);
    assert!(!new_eml_dir.exists());

    let unknown_source = expect_import_error(import_source(
        &workspace,
        &registry,
        "2026-12-16T10:05:00Z",
        "src_outlook_new_9999",
        &options,
        &["Sent Items".to_string()],
    ));
    assert_eq!(unknown_source.0, SourceErrorCode::UnknownSource);

    let missing_path = expect_import_error(import_source(
        &workspace,
        &registry,
        "2026-12-16T10:05:00Z",
        &source.source_id,
        &SourceOptions::default(),
        &["Sent Items".to_string()],
    ));
    let classic_missing_path = expect_import_error(import_source(
        &workspace,
        &registry,
        "2026-12-16T10:05:00Z",
        &classic.source_id,
        &SourceOptions::default(),
        &["Sent Items".to_string()],
    ));
    assert_eq!(missing_path, classic_missing_path);
    assert_eq!(missing_path.0, SourceErrorCode::PstNotFound);
    assert!(missing_path.2.contains("Choose a .pst file to import."));
    assert!(!new_eml_dir.exists());

    let malformed = harness.root.join("malformed-import.pst");
    fs::write(&malformed, b"PRIVATE-IMPORT-CONTENT not a pst").unwrap();
    let malformed_options = SourceOptions::pst_path(malformed.to_string_lossy());
    let bad = expect_import_error(import_source(
        &workspace,
        &registry,
        "2026-12-16T10:05:00Z",
        &source.source_id,
        &malformed_options,
        &["Sent Items".to_string()],
    ));
    let classic_bad = expect_import_error(import_source(
        &workspace,
        &registry,
        "2026-12-16T10:05:00Z",
        &classic.source_id,
        &malformed_options,
        &["Sent Items".to_string()],
    ));
    assert_eq!(bad, classic_bad);
    assert_eq!(bad.0, SourceErrorCode::InvalidPst);
    for text in [&bad.1, &bad.2, &bad.3] {
        assert!(!text.contains("PRIVATE-IMPORT-CONTENT"));
        assert!(!text.contains("malformed-import.pst"));
    }
    assert!(!new_eml_dir.exists());

    let result = imported_result(import_source(
        &workspace,
        &registry,
        "2026-12-16T10:10:00Z",
        &source.source_id,
        &options,
        &["Sent Items".to_string()],
    ));
    assert_eq!(result.source_id, "src_outlook_new_0001");
    assert_eq!(result.imported, 3);
    assert_eq!(result.skipped, 1);
    assert_eq!(result.dropped, 0);
    assert_eq!(result.skip_reasons.get("from_mismatch"), Some(&1));
    assert!(result.drop_reasons.is_empty());
    assert_eq!(result.folders, vec!["Sent Items".to_string()]);
    assert_eq!(
        result.eml_directory,
        "data/private/eml/src_outlook_new_0001"
    );
    assert_eq!(
        result.manifest_path,
        "data/private/eml/src_outlook_new_0001/import_manifest.jsonl"
    );

    let updated_view = sources_view(&workspace);
    let updated_new = updated_view
        .sources
        .iter()
        .find(|item| item.source_id == "src_outlook_new_0001")
        .unwrap();
    assert_eq!(updated_new.source_type, PROVIDER_OUTLOOK_NEW_PST);
    assert_eq!(updated_new.type_label, "Outlook (new for Windows)");
    assert_eq!(updated_new.status, SourceStatus::Imported);
    let counts = updated_new
        .import_counts
        .as_ref()
        .expect("import counts stored");
    assert_eq!((counts.imported, counts.skipped, counts.dropped), (3, 1, 0));
    assert_eq!(
        updated_new.last_imported_at.as_deref(),
        Some("2026-12-16T10:10:00Z")
    );
    assert_eq!(
        updated_new.manifest_path.as_deref(),
        Some("data/private/eml/src_outlook_new_0001/import_manifest.jsonl")
    );
    let unchanged_classic = updated_view
        .sources
        .iter()
        .find(|item| item.source_id == "src_outlook_0001")
        .unwrap();
    assert_eq!(unchanged_classic.status, SourceStatus::Registered);
    assert!(unchanged_classic.import_counts.is_none());

    let mut eml_names: Vec<String> = fs::read_dir(&new_eml_dir)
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
            "msg-0003.eml".to_string(),
        ]
    );
    for name in &eml_names {
        let bytes = fs::read(new_eml_dir.join(name)).unwrap();
        assert!(!bytes.is_empty(), "{name} should contain a message");
    }

    let manifest_path = workspace.join(&result.manifest_path);
    assert!(manifest_path.is_file());
    let rows = read_manifest(&manifest_path);
    assert_eq!(rows.len(), 4);
    for row in &rows {
        assert_eq!(row["source_id"], "src_outlook_new_0001");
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
        assert!(new_eml_dir.join(file_name).is_file());
        assert!(row["reason"].is_null());
    }

    let manifest_text = fs::read_to_string(&manifest_path).unwrap();
    let store_text = fs::read_to_string(workspace.join(SOURCES_REL_PATH)).unwrap();
    let store_raw: serde_json::Value = serde_json::from_str(&store_text).unwrap();
    assert_eq!(store_raw["schema"], 1);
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

struct FailingAdapter;

impl SourceAdapter for FailingAdapter {
    fn source_types(&self) -> &'static [&'static str] {
        &[PROVIDER_OUTLOOK_NEW_PST]
    }

    fn preview(
        &self,
        _workspace: &Path,
        _source_type: &str,
        _options: &SourceOptions,
    ) -> Result<SourcePreview, AdapterError> {
        Err(AdapterError::Timeout { seconds: 7 })
    }

    fn import(
        &self,
        _workspace: &Path,
        _source_type: &str,
        _source_id: &str,
        _options: &SourceOptions,
        _selection: &[String],
        _output_dir: &Path,
    ) -> Result<SourceImportResult, AdapterError> {
        Err(AdapterError::Malformed(
            "The PST Adapter returned no output.".to_string(),
        ))
    }
}

#[test]
fn new_outlook_maps_timeout_and_malformed_adapter_failures_to_safe_presentations() {
    let harness = Harness::new("new-adapter-failures");
    let workspace = create_temp_workspace(&harness.root);
    let registry = SourceAdapterRegistry::new().register(Box::new(FailingAdapter));

    let timeout = expect_preview_error(preview_source(
        &workspace,
        &registry,
        PROVIDER_OUTLOOK_NEW_PST,
        &SourceOptions::pst_path("C:\\Mail\\private.pst"),
    ));
    assert_eq!(timeout.0, SourceErrorCode::Timeout);
    assert_eq!(timeout.1, "PST Adapter timed out");
    assert!(timeout.2.contains("7 seconds"));
    for text in [&timeout.1, &timeout.2, &timeout.3] {
        assert!(!text.contains("private.pst"));
        assert!(!text.contains("C:\\Mail"));
    }

    let source = added_source(add_source(
        &workspace,
        "2026-12-16T10:00:00Z",
        PROVIDER_OUTLOOK_NEW_PST,
        "New Outlook",
    ));
    let malformed = expect_import_error(import_source(
        &workspace,
        &registry,
        "2026-12-16T10:05:00Z",
        &source.source_id,
        &SourceOptions::default(),
        &["Sent Items".to_string()],
    ));
    assert_eq!(malformed.0, SourceErrorCode::MalformedOutput);
    assert_eq!(malformed.1, "Unexpected PST Adapter output");
    assert!(!malformed.2.is_empty() && !malformed.3.is_empty());
    assert!(
        !workspace
            .join("data/private/eml/src_outlook_new_0001")
            .exists()
    );
}
