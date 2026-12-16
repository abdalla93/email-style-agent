//! Workflow-seam contract tests for the generic MBOX file Source Type (ticket 06).
//!
//! These tests run the real bundled Python interpreter against committed
//! synthetic MBOX fixtures (example.* addresses only) and temporary
//! Workspaces. They cover catalog enablement, add source id/prefix, preview
//! counts, confirmation gating, import artifacts/manifest fidelity, Import
//! again atomic replacement/failure preservation, safe errors, and no-leak
//! checks.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use email_style_agent_lib::pipeline::{PipelineMode, PipelinePaths, resolve_pipeline_root};
use email_style_agent_lib::sources::{
    AddSourceOutcome, PROVIDER_EML_FILES, PROVIDER_GMAIL_TAKEOUT, PROVIDER_IMAP,
    PROVIDER_MBOX_FILE, PROVIDER_MICROSOFT_GRAPH, PROVIDER_OUTLOOK_NEW_PST, PROVIDER_OUTLOOK_PST,
    PROVIDER_THUNDERBIRD, SOURCES_REL_PATH, SourceAdapterRegistry, SourceErrorCode,
    SourceImportOutcome, SourceImportResult, SourceOptions, SourcePreview, SourcePreviewOutcome,
    SourceStatus, SourceView, add_source, import_source, preview_source, provider_catalog,
    reimport_source, source_type_catalog, sources_view,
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
            .join("email-style-agent-mbox-file-tests")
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

fn builtin_registry() -> SourceAdapterRegistry {
    SourceAdapterRegistry::with_builtin_adapters(repo_pipeline_paths())
}

fn fixture_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("pipeline")
        .join("tests")
        .join("fixtures")
        .join("mbox_file")
}

fn mbox_options(paths: &[PathBuf]) -> SourceOptions {
    SourceOptions::mbox_paths(paths.iter().map(|path| path.to_string_lossy().into_owned()))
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

fn ready_preview(outcome: SourcePreviewOutcome) -> SourcePreview {
    match outcome {
        SourcePreviewOutcome::Ready { preview } => preview,
        other => panic!("expected Ready preview, got: {other:?}"),
    }
}

fn imported_result(outcome: SourceImportOutcome) -> (SourceImportResult, Vec<SourceView>) {
    match outcome {
        SourceImportOutcome::Imported { result, view } => (result, view.sources),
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

fn write_text_file(path: &Path, contents: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create parent");
    }
    fs::write(path, contents.as_bytes()).expect("write fixture file");
}

fn write_mbox(path: &Path, entries: &[&str]) {
    let mut data = String::new();
    for entry in entries {
        data.push_str("From sender@example.com Mon Jan 01 00:00:00 2024\n");
        data.push_str(entry);
        if !entry.ends_with('\n') {
            data.push('\n');
        }
    }
    write_text_file(path, &data);
}

fn message_block(from: &str, subject: &str, message_id: &str, body: &str) -> String {
    format!(
        "From: {from}\nTo: friend@example.net\nDate: Mon, 01 Jan 2024 10:00:00 +0000\nSubject: {subject}\nMessage-ID: {message_id}\nContent-Type: text/plain; charset=utf-8\nContent-Transfer-Encoding: 8bit\n\n{body}\n"
    )
}

fn preview_folder<'a>(
    preview: &'a SourcePreview,
    folder: &str,
) -> &'a email_style_agent_lib::sources::SourceFolderInfo {
    preview
        .folders
        .iter()
        .find(|item| item.folder == folder)
        .unwrap_or_else(|| panic!("missing preview entry {folder}"))
}

const RAW_SECRETS: &[&str] = &[
    "mira@example.com",
    "mira.ar@example.org",
    "friend@example.net",
    "Synthetic MBOX body",
    "Synthetic MBOX sent",
    "Synthetic MBOX foreign",
    "Synthetic MBOX inbox",
    "Synthetic MBOX malformed body",
    "HTML MBOX part",
    "synthetic-attachment.txt",
    "U3ludGhldGljIE1CT1ggYXR0YWNobWVudA==",
    "مرحباً من صندوق البريد",
    "مرحباً مرة أخرى",
    "رسالة",
];

#[test]
fn mbox_catalog_is_enabled_in_order_with_mbox_prefix_and_add_source_ids() {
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
    let mbox = catalog
        .iter()
        .find(|item| item.id == PROVIDER_MBOX_FILE)
        .expect("MBOX catalog entry");
    assert_eq!(mbox.label, "MBOX file");
    assert!(mbox.available, "MBOX file must be available");
    assert!(mbox.availability_note.is_none());
    let description = mbox.description.to_lowercase();
    for needle in [
        "apple mail",
        "thunderbird",
        "another mail tool",
        ".mbox",
        "folder",
    ] {
        assert!(
            description.contains(needle),
            "MBOX description should mention {needle}: {description}"
        );
    }
    let descriptor = source_type_catalog()
        .iter()
        .find(|item| item.id == PROVIDER_MBOX_FILE)
        .expect("MBOX descriptor");
    assert_eq!(descriptor.prefix, "mbox");

    let harness = Harness::new("catalog-add");
    let workspace = create_temp_workspace(&harness.root);
    let first = added_source(add_source(
        &workspace,
        "2026-12-16T10:00:00Z",
        PROVIDER_MBOX_FILE,
        "  Apple Mail  ",
    ));
    assert_eq!(first.source_id, "src_mbox_0001");
    assert_eq!(first.source_type, PROVIDER_MBOX_FILE);
    assert_eq!(first.type_label, "MBOX file");
    assert_eq!(first.label, "Apple Mail");
    assert_eq!(first.created_at, "2026-12-16T10:00:00Z");
    assert_eq!(first.status, SourceStatus::Registered);
    assert!(first.import_counts.is_none());

    let second = added_source(add_source(
        &workspace,
        "2026-12-16T10:01:00Z",
        PROVIDER_MBOX_FILE,
        "Thunderbird export",
    ));
    assert_eq!(second.source_id, "src_mbox_0002");
    assert_eq!(second.type_label, "MBOX file");

    let store_text = fs::read_to_string(workspace.join(SOURCES_REL_PATH)).unwrap();
    let raw: serde_json::Value = serde_json::from_str(&store_text).unwrap();
    assert_eq!(raw["schema"], 1);
    assert_eq!(raw["sources"][0]["source_id"], "src_mbox_0001");
    assert_eq!(raw["sources"][0]["type"], PROVIDER_MBOX_FILE);
    assert_eq!(raw["sources"][0]["label"], "Apple Mail");
    for secret in RAW_SECRETS {
        assert!(!store_text.contains(secret), "sources.json leaked {secret}");
    }
    let view = sources_view(&workspace);
    assert_eq!(view.sources.len(), 2);
    assert_eq!(view.sources[0].type_label, "MBOX file");
    assert_eq!(view.sources[1].source_id, "src_mbox_0002");
}

#[test]
fn mbox_preview_lists_sent_named_candidates_and_counts_without_writing() {
    let harness = Harness::new("preview");
    let workspace = create_temp_workspace(&harness.root);
    let registry = builtin_registry();
    let folder = fixture_dir();
    let fixture_before = read_tree_bytes(&folder);
    let options = mbox_options(std::slice::from_ref(&folder));

    let preview = ready_preview(preview_source(
        &workspace,
        &registry,
        PROVIDER_MBOX_FILE,
        &options,
    ));
    assert_eq!(preview.pst_file_name, "mbox_file");
    assert_eq!(preview.configured_address_count, 2);
    assert_eq!(preview.total_message_count, 8);
    assert_eq!(preview.from_match_message_count, 5);
    assert_eq!(preview.candidate_folder_count, 2);
    assert_eq!(preview.candidate_message_count, 4);
    assert_eq!(preview.sent_label_message_count, 0);
    assert!(preview.files.is_empty());

    let inbox = preview_folder(&preview, "Inbox.mbox");
    assert_eq!(inbox.total_messages, 2);
    assert_eq!(inbox.from_match_messages, 1);
    assert_eq!(inbox.candidate_messages, 0);
    assert!(!inbox.candidate);
    let sent_two = preview_folder(&preview, "Sent-2.mbox");
    assert_eq!(sent_two.total_messages, 1);
    assert_eq!(sent_two.from_match_messages, 1);
    assert_eq!(sent_two.candidate_messages, 1);
    assert!(sent_two.candidate);
    let sent = preview_folder(&preview, "Sent.mbox");
    assert_eq!(sent.total_messages, 5);
    assert_eq!(sent.from_match_messages, 3);
    assert_eq!(sent.candidate_messages, 3);
    assert!(sent.candidate);

    // Single-file input uses the fileName shape and the legacy single-path
    // option fallback works too.
    let sent_file = folder.join("Sent.mbox");
    let single = ready_preview(preview_source(
        &workspace,
        &registry,
        PROVIDER_MBOX_FILE,
        &SourceOptions::mbox_path(sent_file.to_string_lossy().into_owned()),
    ));
    assert_eq!(single.pst_file_name, "Sent.mbox");
    assert_eq!(single.total_message_count, 5);
    assert_eq!(single.from_match_message_count, 3);
    assert_eq!(single.candidate_folder_count, 1);
    assert_eq!(single.candidate_message_count, 3);
    let single_entry = preview_folder(&single, "Sent.mbox");
    assert_eq!(single_entry.total_messages, 5);
    assert_eq!(single_entry.from_match_messages, 3);
    assert_eq!(single_entry.candidate_messages, 3);
    assert!(single_entry.candidate);

    // Multiple explicit .mbox paths are combined in one preview.
    let multi = ready_preview(preview_source(
        &workspace,
        &registry,
        PROVIDER_MBOX_FILE,
        &mbox_options(&[
            folder.join("Inbox.mbox"),
            folder.join("Sent.mbox"),
            folder.join("Sent-2.mbox"),
        ]),
    ));
    assert_eq!(multi.total_message_count, 8);
    assert_eq!(multi.from_match_message_count, 5);
    assert_eq!(multi.candidate_folder_count, 2);
    assert_eq!(multi.candidate_message_count, 4);

    // Preview never registers a Source or writes converted files.
    assert!(sources_view(&workspace).sources.is_empty());
    assert!(only_source_dirs(&workspace).is_empty());
    assert_eq!(read_tree_bytes(&folder), fixture_before);
}

#[test]
fn mbox_import_requires_confirmed_selection_and_writes_eml_manifest_without_leaks() {
    let harness = Harness::new("import");
    let workspace = create_temp_workspace(&harness.root);
    let registry = builtin_registry();
    let folder = fixture_dir();
    let fixture_before = read_tree_bytes(&folder);
    let options = mbox_options(std::slice::from_ref(&folder));
    let preview = ready_preview(preview_source(
        &workspace,
        &registry,
        PROVIDER_MBOX_FILE,
        &options,
    ));
    let entries: Vec<String> = preview
        .folders
        .iter()
        .filter(|item| item.candidate)
        .map(|item| item.folder.clone())
        .collect();
    assert_eq!(
        entries,
        vec!["Sent-2.mbox".to_string(), "Sent.mbox".to_string()]
    );

    let source = added_source(add_source(
        &workspace,
        "2026-12-16T10:00:00Z",
        PROVIDER_MBOX_FILE,
        "Apple Mail",
    ));
    let source_id = source.source_id.clone();
    let dir = source_dir(&workspace, &source_id);

    // No selected entries -> no files and no manifest.
    let no_selection = expect_import_error(import_source(
        &workspace,
        &registry,
        "2026-12-16T10:05:00Z",
        &source_id,
        &options,
        &[],
    ));
    assert_eq!(no_selection.0, SourceErrorCode::NoFoldersSelected);
    assert!(!dir.exists());

    let unknown_entry = expect_import_error(import_source(
        &workspace,
        &registry,
        "2026-12-16T10:05:00Z",
        &source_id,
        &options,
        &["NotInExport.mbox".to_string()],
    ));
    assert_eq!(unknown_entry.0, SourceErrorCode::UnknownEntry);
    assert!(!dir.exists());
    let registered = sources_view(&workspace).sources[0].clone();
    assert_eq!(registered.status, SourceStatus::Registered);
    assert!(registered.import_counts.is_none());

    let (result, view) = imported_result(import_source(
        &workspace,
        &registry,
        "2026-12-16T10:10:00Z",
        &source_id,
        &options,
        &entries,
    ));
    assert_eq!(result.source_id, "src_mbox_0001");
    assert_eq!(result.imported, 3);
    assert_eq!(result.skipped, 1);
    assert_eq!(result.dropped, 2);
    assert_eq!(result.skip_reasons.get("from_mismatch"), Some(&1));
    assert_eq!(result.drop_reasons.get("message_unreadable"), Some(&1));
    assert_eq!(result.drop_reasons.get("no_body"), Some(&1));
    assert!(!result.skip_reasons.contains_key("not_sent_named"));
    assert_eq!(result.folders, entries);
    assert_eq!(result.eml_directory, "data/private/eml/src_mbox_0001");
    assert_eq!(
        result.manifest_path,
        "data/private/eml/src_mbox_0001/import_manifest.jsonl"
    );
    assert_eq!(view.len(), 1);
    let updated = &view[0];
    assert_eq!(updated.source_id, source_id);
    assert_eq!(updated.source_type, PROVIDER_MBOX_FILE);
    assert_eq!(updated.type_label, "MBOX file");
    assert_eq!(updated.status, SourceStatus::Imported);
    let counts = updated.import_counts.as_ref().expect("import counts");
    assert_eq!((counts.imported, counts.skipped, counts.dropped), (3, 1, 2));
    assert_eq!(
        updated.last_imported_at.as_deref(),
        Some("2026-12-16T10:10:00Z")
    );

    let mut names: Vec<String> = fs::read_dir(&dir)
        .expect("read source eml dir")
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(
        names,
        vec![
            "import_manifest.jsonl".to_string(),
            "msg-0001.eml".to_string(),
            "msg-0002.eml".to_string(),
            "msg-0003.eml".to_string(),
        ]
    );

    let mut combined = String::new();
    for index in 1..=3 {
        let text = fs::read_to_string(dir.join(format!("msg-{index:04}.eml"))).unwrap();
        combined.push_str(&text);
        combined.push('\n');
    }
    for needle in [
        "Message-ID: <mbox-sent-1@example.com>",
        "Synthetic MBOX body one.",
        "مرحباً من صندوق البريد",
        "From the desk",
        ">From deep",
        ">Fromage stays",
        "HTML MBOX part",
        "رسالة",
        "synthetic-attachment.txt",
        "U3ludGhldGljIE1CT1ggYXR0YWNobWVudA==",
        "Message-ID: <mbox-sent-2@example.com>",
        "Synthetic MBOX body two.",
        "Message-ID: <mbox-sent-3@example.com>",
        "Synthetic MBOX body three.",
        "مرحباً مرة أخرى",
        "mira.ar@example.org",
    ] {
        assert!(combined.contains(needle), "imported .eml missing {needle}");
    }
    assert!(!combined.contains(">From the desk"));

    let manifest_path = dir.join("import_manifest.jsonl");
    let rows = read_manifest(&manifest_path);
    assert_eq!(rows.len(), 6);
    for row in &rows {
        assert_eq!(row["source_id"], "src_mbox_0001");
        let folder = row["folder"].as_str().expect("manifest folder/entry");
        assert!(entries.iter().any(|entry| entry == folder));
        assert!(row["status"].is_string());
    }
    let imported_rows: Vec<&serde_json::Value> = rows
        .iter()
        .filter(|row| row["status"] == "imported")
        .collect();
    let skipped_rows: Vec<&serde_json::Value> = rows
        .iter()
        .filter(|row| row["status"] == "skipped")
        .collect();
    let dropped_rows: Vec<&serde_json::Value> = rows
        .iter()
        .filter(|row| row["status"] == "dropped")
        .collect();
    assert_eq!(imported_rows.len(), 3);
    assert_eq!(skipped_rows.len(), 1);
    assert_eq!(dropped_rows.len(), 2);
    for row in &imported_rows {
        let file_name = row["eml_file"].as_str().expect("eml_file name");
        assert!(dir.join(file_name).is_file());
        assert!(row["reason"].is_null());
    }
    for row in &skipped_rows {
        assert!(row["eml_file"].is_null());
        assert_eq!(row["reason"], "from_mismatch");
    }
    for row in &dropped_rows {
        assert!(row["eml_file"].is_null());
        let reason = row["reason"].as_str().expect("drop reason");
        assert!(matches!(reason, "no_body" | "message_unreadable"));
    }

    let manifest_text = fs::read_to_string(&manifest_path).unwrap();
    let store_text = fs::read_to_string(workspace.join(SOURCES_REL_PATH)).unwrap();
    for text in [&manifest_text, &store_text] {
        for secret in RAW_SECRETS {
            assert!(!text.contains(secret), "leaked raw content: {secret}");
        }
    }
    assert_eq!(read_tree_bytes(&folder), fixture_before);
}

#[test]
fn mbox_reimport_replaces_atomically_and_failed_reimport_preserves_previous_import() {
    let harness = Harness::new("reimport");
    let workspace = create_temp_workspace(&harness.root);
    let registry = builtin_registry();
    let folder = fixture_dir();
    let options = mbox_options(std::slice::from_ref(&folder));
    let preview = ready_preview(preview_source(
        &workspace,
        &registry,
        PROVIDER_MBOX_FILE,
        &options,
    ));
    let entries: Vec<String> = preview
        .folders
        .iter()
        .filter(|item| item.candidate)
        .map(|item| item.folder.clone())
        .collect();
    let source = added_source(add_source(
        &workspace,
        "2026-12-16T10:00:00Z",
        PROVIDER_MBOX_FILE,
        "Apple Mail",
    ));
    let source_id = source.source_id.clone();
    let (first, _) = imported_result(import_source(
        &workspace,
        &registry,
        "2026-12-16T10:10:00Z",
        &source_id,
        &options,
        &entries,
    ));
    assert_eq!(first.imported, 3);
    let dir = source_dir(&workspace, &source_id);
    assert!(dir.join("msg-0003.eml").is_file());

    // Fresh .mbox with a different candidate count replaces the set.
    let fresh = harness.root.join("FreshSent.mbox");
    let fresh_match = message_block(
        "Mira <mira@example.com>",
        "Synthetic MBOX fresh",
        "<fresh-mbox-1@example.com>",
        "Fresh MBOX body one.",
    );
    let fresh_foreign = message_block(
        "Friend <friend@example.net>",
        "Synthetic MBOX fresh foreign",
        "<fresh-mbox-2@example.com>",
        "Fresh MBOX body foreign.",
    );
    write_mbox(&fresh, &[&fresh_match, &fresh_foreign]);
    let fresh_options = mbox_options(std::slice::from_ref(&fresh));
    let fresh_preview = ready_preview(preview_source(
        &workspace,
        &registry,
        PROVIDER_MBOX_FILE,
        &fresh_options,
    ));
    assert_eq!(fresh_preview.total_message_count, 2);
    assert_eq!(fresh_preview.from_match_message_count, 1);
    assert_eq!(fresh_preview.candidate_folder_count, 1);
    assert_eq!(fresh_preview.candidate_message_count, 1);
    assert!(
        dir.join("msg-0003.eml").is_file(),
        "preview must not replace existing converted mail"
    );
    let (result, view) = imported_result(reimport_source(
        &workspace,
        &registry,
        "2026-12-16T11:00:00Z",
        &source_id,
        "  Apple Mail Refreshed  ",
        &fresh_options,
        &["FreshSent.mbox".to_string()],
    ));
    assert_eq!(result.source_id, source_id);
    assert_eq!(result.imported, 1);
    assert_eq!(result.skipped, 1);
    assert_eq!(result.dropped, 0);
    assert_eq!(result.skip_reasons.get("from_mismatch"), Some(&1));
    assert_eq!(result.folders, vec!["FreshSent.mbox".to_string()]);
    assert_eq!(view.len(), 1);
    let updated = &view[0];
    assert_eq!(updated.label, "Apple Mail Refreshed");
    assert_eq!(updated.created_at, "2026-12-16T10:00:00Z");
    assert_eq!(updated.type_label, "MBOX file");
    assert_eq!(
        updated.import_counts.as_ref().map(|counts| (
            counts.imported,
            counts.skipped,
            counts.dropped
        )),
        Some((1, 1, 0))
    );
    assert_eq!(
        updated.last_imported_at.as_deref(),
        Some("2026-12-16T11:00:00Z")
    );
    let mut names: Vec<String> = fs::read_dir(&dir)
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
        ],
        "stale MBOX .eml files must not survive replacement"
    );
    let manifest_text = fs::read_to_string(dir.join("import_manifest.jsonl")).unwrap();
    assert!(manifest_text.contains("\"source_id\": \"src_mbox_0001\""));
    assert!(manifest_text.contains("\"folder\": \"FreshSent.mbox\""));
    assert_eq!(only_source_dirs(&workspace), vec![source_id.clone()]);

    // Failure paths keep the previous .eml set, manifest, counts, and time.
    let previous_files = read_tree_bytes(&dir);
    let previous_store = fs::read(workspace.join(SOURCES_REL_PATH)).unwrap();
    let previous_view = sources_view(&workspace).sources[0].clone();

    let missing = harness.root.join("missing-fresh.mbox");
    let missing_error = expect_import_error(reimport_source(
        &workspace,
        &registry,
        "2026-12-16T12:00:00Z",
        &source_id,
        "Should Not Apply",
        &mbox_options(std::slice::from_ref(&missing)),
        &["FreshSent.mbox".to_string()],
    ));
    assert_eq!(missing_error.0, SourceErrorCode::ExportNotFound);
    assert_eq!(read_tree_bytes(&dir), previous_files);
    assert_eq!(
        fs::read(workspace.join(SOURCES_REL_PATH)).unwrap(),
        previous_store
    );
    assert_eq!(sources_view(&workspace).sources[0], previous_view);
    assert_eq!(only_source_dirs(&workspace), vec![source_id.clone()]);

    let corrupt = harness.root.join("corrupt-fresh.mbox");
    fs::write(
        &corrupt,
        b"PRIVATE-CORRUPT-MBOX-CONTENT Synthetic MBOX body",
    )
    .unwrap();
    let corrupt_error = expect_import_error(reimport_source(
        &workspace,
        &registry,
        "2026-12-16T12:05:00Z",
        &source_id,
        "Should Not Apply",
        &mbox_options(std::slice::from_ref(&corrupt)),
        &["corrupt-fresh.mbox".to_string()],
    ));
    assert_eq!(corrupt_error.0, SourceErrorCode::InvalidExport);
    for text in [&corrupt_error.1, &corrupt_error.2, &corrupt_error.3] {
        assert!(!text.contains("PRIVATE-CORRUPT-MBOX-CONTENT"));
        assert!(!text.contains("Should Not Apply"));
    }
    assert_eq!(read_tree_bytes(&dir), previous_files);
    assert_eq!(
        fs::read(workspace.join(SOURCES_REL_PATH)).unwrap(),
        previous_store
    );
    assert_eq!(sources_view(&workspace).sources[0], previous_view);
    assert_eq!(only_source_dirs(&workspace), vec![source_id.clone()]);

    let no_candidates = harness.root.join("SentNoMatch.mbox");
    let foreign_only = message_block(
        "Friend <friend@example.net>",
        "Synthetic MBOX no match",
        "<no-match@example.com>",
        "No match body.",
    );
    write_mbox(&no_candidates, &[&foreign_only]);
    let no_candidate_error = expect_import_error(reimport_source(
        &workspace,
        &registry,
        "2026-12-16T12:10:00Z",
        &source_id,
        "Should Not Apply",
        &mbox_options(std::slice::from_ref(&no_candidates)),
        &["SentNoMatch.mbox".to_string()],
    ));
    assert_eq!(no_candidate_error.0, SourceErrorCode::NoSentCandidates);
    assert_eq!(read_tree_bytes(&dir), previous_files);
    assert_eq!(
        fs::read(workspace.join(SOURCES_REL_PATH)).unwrap(),
        previous_store
    );
    assert_eq!(sources_view(&workspace).sources[0], previous_view);
    assert_eq!(only_source_dirs(&workspace), vec![source_id.clone()]);

    let empty_selection = expect_import_error(reimport_source(
        &workspace,
        &registry,
        "2026-12-16T12:15:00Z",
        &source_id,
        "Should Not Apply",
        &fresh_options,
        &[],
    ));
    assert_eq!(empty_selection.0, SourceErrorCode::NoFoldersSelected);
    assert_eq!(read_tree_bytes(&dir), previous_files);
    assert_eq!(
        fs::read(workspace.join(SOURCES_REL_PATH)).unwrap(),
        previous_store
    );
    assert_eq!(sources_view(&workspace).sources[0], previous_view);
    assert_eq!(only_source_dirs(&workspace), vec![source_id.clone()]);

    // A later valid retry succeeds under the same source id.
    let (retry, retry_view) = imported_result(reimport_source(
        &workspace,
        &registry,
        "2026-12-16T12:20:00Z",
        &source_id,
        "Apple Mail Final",
        &options,
        &entries,
    ));
    assert_eq!(retry.source_id, source_id);
    assert_eq!(retry.imported, 3);
    assert_eq!(retry_view.len(), 1);
    assert_eq!(retry_view[0].label, "Apple Mail Final");
    assert_eq!(only_source_dirs(&workspace), vec![source_id]);
}

#[test]
fn mbox_preview_and_import_errors_are_safe_and_clear() {
    let harness = Harness::new("errors");
    let workspace = create_temp_workspace(&harness.root);
    let registry = builtin_registry();
    let sent = fixture_dir().join("Sent.mbox");
    let options = mbox_options(std::slice::from_ref(&sent));

    let missing = harness.root.join("missing.mbox");
    let missing_error = expect_preview_error(preview_source(
        &workspace,
        &registry,
        PROVIDER_MBOX_FILE,
        &mbox_options(std::slice::from_ref(&missing)),
    ));
    assert_eq!(missing_error.0, SourceErrorCode::ExportNotFound);
    assert_eq!(missing_error.1, "MBOX file not found");
    assert!(missing_error.2.contains(".mbox"));
    assert!(!missing_error.3.is_empty());

    let empty_options = expect_preview_error(preview_source(
        &workspace,
        &registry,
        PROVIDER_MBOX_FILE,
        &SourceOptions::default(),
    ));
    assert_eq!(empty_options.0, SourceErrorCode::ExportNotFound);
    assert!(empty_options.2.contains("Choose one or more .mbox files"));

    let empty = harness.root.join("empty.mbox");
    fs::write(&empty, b"").unwrap();
    let empty_error = expect_preview_error(preview_source(
        &workspace,
        &registry,
        PROVIDER_MBOX_FILE,
        &mbox_options(std::slice::from_ref(&empty)),
    ));
    assert_eq!(empty_error.0, SourceErrorCode::EmptyExport);
    assert_eq!(empty_error.1, "MBOX export has no mail");

    let not_mbox = harness.root.join("not-mbox.mbox");
    fs::write(&not_mbox, b"PRIVATE-NOT-MBOX Synthetic MBOX body\n").unwrap();
    let not_mbox_error = expect_preview_error(preview_source(
        &workspace,
        &registry,
        PROVIDER_MBOX_FILE,
        &mbox_options(std::slice::from_ref(&not_mbox)),
    ));
    assert_eq!(not_mbox_error.0, SourceErrorCode::InvalidExport);
    assert_eq!(not_mbox_error.1, "MBOX export could not be read");
    assert!(not_mbox_error.2.contains(".mbox"));
    for text in [&not_mbox_error.1, &not_mbox_error.2, &not_mbox_error.3] {
        assert!(!text.contains("PRIVATE-NOT-MBOX"));
        assert!(!text.contains("not-mbox.mbox"));
    }

    let unsupported = harness.root.join("export.txt");
    let valid_content = format!(
        "From sender@example.com Mon Jan 01 00:00:00 2024\n{}",
        message_block(
            "Mira <mira@example.com>",
            "Synthetic MBOX txt",
            "<txt@example.com>",
            "Synthetic MBOX body."
        )
    );
    fs::write(&unsupported, valid_content).unwrap();
    let unsupported_error = expect_preview_error(preview_source(
        &workspace,
        &registry,
        PROVIDER_MBOX_FILE,
        &mbox_options(std::slice::from_ref(&unsupported)),
    ));
    assert_eq!(unsupported_error.0, SourceErrorCode::InvalidExport);

    let empty_folder = harness.root.join("EmptyFolder");
    fs::create_dir_all(&empty_folder).unwrap();
    let empty_folder_error = expect_preview_error(preview_source(
        &workspace,
        &registry,
        PROVIDER_MBOX_FILE,
        &mbox_options(std::slice::from_ref(&empty_folder)),
    ));
    assert_eq!(empty_folder_error.0, SourceErrorCode::EmptyExport);

    let no_match = harness.root.join("SentNoMatch.mbox");
    let foreign = message_block(
        "Friend <friend@example.net>",
        "Synthetic MBOX foreign",
        "<no-match@example.com>",
        "Synthetic MBOX body foreign.",
    );
    write_mbox(&no_match, &[&foreign]);
    let no_match_error = expect_preview_error(preview_source(
        &workspace,
        &registry,
        PROVIDER_MBOX_FILE,
        &mbox_options(std::slice::from_ref(&no_match)),
    ));
    assert_eq!(no_match_error.0, SourceErrorCode::NoSentCandidates);
    assert_eq!(no_match_error.1, "No Sent mail candidates found");
    assert!(no_match_error.2.contains("Sent-named .mbox"));
    for text in [&no_match_error.1, &no_match_error.2, &no_match_error.3] {
        assert!(!text.contains("mira@example.com"));
        assert!(!text.contains("Synthetic MBOX body"));
    }

    let inbox_only = harness.root.join("InboxOnly.mbox");
    let user_inbox = message_block(
        "Mira <mira@example.com>",
        "Synthetic MBOX inbox",
        "<inbox-only@example.com>",
        "Synthetic MBOX inbox body.",
    );
    write_mbox(&inbox_only, &[&user_inbox]);
    let inbox_only_error = expect_preview_error(preview_source(
        &workspace,
        &registry,
        PROVIDER_MBOX_FILE,
        &mbox_options(std::slice::from_ref(&inbox_only)),
    ));
    assert_eq!(inbox_only_error.0, SourceErrorCode::NoSentCandidates);

    // Setup errors.
    let bare_workspace = harness.root.join("bare-workspace");
    fs::create_dir_all(&bare_workspace).unwrap();
    let setup_missing = expect_preview_error(preview_source(
        &bare_workspace,
        &registry,
        PROVIDER_MBOX_FILE,
        &options,
    ));
    assert_eq!(setup_missing.0, SourceErrorCode::SetupMissing);
    let empty_addresses_root = harness.root.join("empty-addresses");
    fs::create_dir_all(&empty_addresses_root).unwrap();
    let no_addresses_workspace = create_temp_workspace(&empty_addresses_root);
    set_addresses(&no_addresses_workspace, &[]);
    let no_addresses = expect_preview_error(preview_source(
        &no_addresses_workspace,
        &registry,
        PROVIDER_MBOX_FILE,
        &options,
    ));
    assert_eq!(no_addresses.0, SourceErrorCode::NoConfiguredAddresses);
    for text in [&no_addresses.1, &no_addresses.2, &no_addresses.3] {
        assert!(!text.contains("mira@example.com"));
    }

    let source = added_source(add_source(
        &workspace,
        "2026-12-16T10:00:00Z",
        PROVIDER_MBOX_FILE,
        "Apple Mail",
    ));
    let import_error = expect_import_error(import_source(
        &workspace,
        &registry,
        "2026-12-16T10:05:00Z",
        &source.source_id,
        &options,
        &["NotInExport.mbox".to_string()],
    ));
    assert_eq!(import_error.0, SourceErrorCode::UnknownEntry);
    assert_eq!(import_error.1, "MBOX file not found in export");
    assert!(!workspace.join("data/private/eml/src_mbox_0001").exists());

    let import_no_candidates = expect_import_error(import_source(
        &workspace,
        &registry,
        "2026-12-16T10:05:00Z",
        &source.source_id,
        &mbox_options(std::slice::from_ref(&no_match)),
        &["SentNoMatch.mbox".to_string()],
    ));
    assert_eq!(import_no_candidates.0, SourceErrorCode::NoSentCandidates);
    assert!(!workspace.join("data/private/eml/src_mbox_0001").exists());

    let import_missing = expect_import_error(import_source(
        &workspace,
        &registry,
        "2026-12-16T10:05:00Z",
        &source.source_id,
        &mbox_options(std::slice::from_ref(&missing)),
        &["missing.mbox".to_string()],
    ));
    assert_eq!(import_missing.0, SourceErrorCode::ExportNotFound);
    assert_eq!(import_missing.1, "MBOX file not found");
    assert!(!workspace.join("data/private/eml/src_mbox_0001").exists());
}
