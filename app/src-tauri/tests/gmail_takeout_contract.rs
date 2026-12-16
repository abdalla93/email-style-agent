//! Workflow-seam contract tests for the Gmail / Google Workspace Takeout
//! Source Type (ticket 04).
//!
//! These tests run the real bundled Python interpreter against committed
//! synthetic Takeout fixtures (example.* addresses only) and temporary
//! Workspaces. They cover catalog availability, add source id/prefix, preview
//! counts, confirmation gating, import artifacts/manifest, re-import atomic
//! replacement/failure preservation, safe errors, and no-leak checks.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use email_style_agent_lib::pipeline::{PipelineMode, PipelinePaths, resolve_pipeline_root};
use email_style_agent_lib::sources::{
    AddSourceOutcome, PROVIDER_GMAIL_TAKEOUT, PROVIDER_MICROSOFT_GRAPH, SOURCES_REL_PATH,
    SourceAdapterRegistry, SourceErrorCode, SourceImportOutcome, SourceImportResult, SourceOptions,
    SourcePreview, SourcePreviewOutcome, SourceStatus, SourceView, add_source, import_source,
    preview_source, provider_catalog, reimport_source, sources_view,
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
            .join("email-style-agent-gmail-takeout-tests")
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

fn gmail_fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("pipeline")
        .join("tests")
        .join("fixtures")
        .join("gmail_takeout")
}

fn build_takeout_archive(root: &Path, kind: &str) -> PathBuf {
    let output = root.join(format!("takeout_split.{kind}"));
    let sent = fixture_sent_mbox();
    let all = gmail_fixtures().join("AllMail.mbox");
    let script = r#"
import io, sys, tarfile, zipfile
kind, output, sent_path, all_path = sys.argv[1:5]
sent = open(sent_path, "rb").read()
all_mail = open(all_path, "rb").read()
entries = [
    ("Takeout/Mail/Sent.mbox", sent),
    ("Takeout/Mail/AllMail.mbox", all_mail),
]
if kind == "zip":
    with zipfile.ZipFile(output, "w") as archive:
        for name, data in entries:
            archive.writestr(name, data)
else:
    with tarfile.open(output, "w:gz") as archive:
        for name, data in entries:
            info = tarfile.TarInfo(name)
            info.size = len(data)
            info.mtime = 0
            archive.addfile(info, io.BytesIO(data))
"#;
    let status = std::process::Command::new(repo_pipeline_paths().python_exe())
        .arg("-c")
        .arg(script)
        .arg(kind)
        .arg(&output)
        .arg(&sent)
        .arg(&all)
        .status()
        .expect("run embedded python to build synthetic archive");
    assert!(status.success(), "archive builder failed for {kind}");
    assert!(output.is_file(), "archive fixture was not created");
    output
}

fn build_zip(root: &Path) -> PathBuf {
    build_takeout_archive(root, "zip")
}

fn build_tgz(root: &Path) -> PathBuf {
    build_takeout_archive(root, "tgz")
}

fn fixture_sent_mbox() -> PathBuf {
    gmail_fixtures().join("Sent.mbox")
}

fn fixture_sent_no_labels_mbox() -> PathBuf {
    gmail_fixtures().join("SentNoLabels.mbox")
}

fn gmail_options(paths: &[PathBuf]) -> SourceOptions {
    SourceOptions::gmail_paths(paths.iter().map(|path| path.to_string_lossy().into_owned()))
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

fn message_block(from: &str, labels: Option<&str>, message_id: Option<&str>, body: &str) -> String {
    let mut lines = vec![
        format!("From: {from}"),
        "To: friend@example.net".to_string(),
        "Date: Mon, 01 Jan 2024 10:00:00 +0000".to_string(),
        "Subject: Synthetic Gmail message".to_string(),
    ];
    if let Some(message_id) = message_id {
        lines.push(format!("Message-ID: {message_id}"));
    }
    if let Some(labels) = labels {
        lines.push(format!("X-Gmail-Labels: {labels}"));
    }
    format!("{}\n\n{}\n", lines.join("\n"), body)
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

#[test]
fn gmail_catalog_is_enabled_and_add_source_uses_gmail_prefix_and_schema_v1() {
    let catalog = provider_catalog();
    let ids: Vec<&str> = catalog.iter().map(|item| item.id.as_str()).collect();
    assert_eq!(
        ids,
        vec![
            "outlook_pst",
            "outlook_new_pst",
            PROVIDER_GMAIL_TAKEOUT,
            "mbox_file",
            "eml_files",
            "thunderbird",
            "imap",
            "microsoft_graph",
        ]
    );
    let gmail = catalog
        .iter()
        .find(|item| item.id == PROVIDER_GMAIL_TAKEOUT)
        .expect("Gmail catalog entry");
    assert_eq!(gmail.label, "Gmail / Google Workspace");
    assert!(gmail.available);
    assert!(gmail.availability_note.is_none());
    let description = gmail.description.to_lowercase();
    for needle in [
        "takeout", "mail", "sent", "all mail", "download", "unzip", ".mbox", ".zip", ".tgz",
    ] {
        assert!(
            description.contains(needle),
            "Gmail catalog description should mention {needle}: {description}"
        );
    }

    let harness = Harness::new("catalog-add");
    let workspace = create_temp_workspace(&harness.root);
    let first = added_source(add_source(
        &workspace,
        "2026-12-16T10:00:00Z",
        PROVIDER_GMAIL_TAKEOUT,
        "  Work Gmail  ",
    ));
    assert_eq!(first.source_id, "src_gmail_0001");
    assert_eq!(first.source_type, PROVIDER_GMAIL_TAKEOUT);
    assert_eq!(first.type_label, "Gmail / Google Workspace");
    assert_eq!(first.label, "Work Gmail");
    assert_eq!(first.created_at, "2026-12-16T10:00:00Z");
    assert_eq!(first.status, SourceStatus::Registered);
    assert!(first.import_counts.is_none());

    let second = added_source(add_source(
        &workspace,
        "2026-12-16T10:01:00Z",
        PROVIDER_GMAIL_TAKEOUT,
        "Personal Gmail",
    ));
    assert_eq!(second.source_id, "src_gmail_0002");
    assert_eq!(second.type_label, "Gmail / Google Workspace");

    let store_text = fs::read_to_string(workspace.join(SOURCES_REL_PATH)).unwrap();
    let raw: serde_json::Value = serde_json::from_str(&store_text).unwrap();
    assert_eq!(raw["schema"], 1);
    assert_eq!(raw["sources"][0]["source_id"], "src_gmail_0001");
    assert_eq!(raw["sources"][0]["type"], PROVIDER_GMAIL_TAKEOUT);
    assert_eq!(raw["sources"][0]["label"], "Work Gmail");
    for secret in [
        "mira@example.com",
        "mira.ar@example.org",
        "Synthetic Gmail body",
        "synthetic-attachment",
    ] {
        assert!(!store_text.contains(secret), "sources.json leaked {secret}");
    }

    match add_source(
        &workspace,
        "2026-12-16T10:02:00Z",
        PROVIDER_MICROSOFT_GRAPH,
        "Graph",
    ) {
        AddSourceOutcome::UnsupportedProvider { provider, message } => {
            assert_eq!(provider, PROVIDER_MICROSOFT_GRAPH);
            assert!(message.to_lowercase().contains("coming later"));
        }
        other => panic!("expected UnsupportedProvider, got: {other:?}"),
    }
    assert_eq!(sources_view(&workspace).sources.len(), 2);
}

#[test]
fn gmail_preview_lists_takeout_archive_entries_and_counts_without_writing() {
    let harness = Harness::new("preview");
    let workspace = create_temp_workspace(&harness.root);
    let registry = builtin_registry();
    let zip = build_zip(&harness.root);
    let zip_before = fs::read(&zip).expect("read zip fixture");
    let options = gmail_options(std::slice::from_ref(&zip));

    let preview = ready_preview(preview_source(
        &workspace,
        &registry,
        PROVIDER_GMAIL_TAKEOUT,
        &options,
    ));
    assert_eq!(preview.configured_address_count, 2);
    assert_eq!(preview.total_message_count, 8);
    assert_eq!(preview.sent_label_message_count, 5);
    assert_eq!(preview.from_match_message_count, 6);
    assert_eq!(preview.candidate_folder_count, 2);
    assert_eq!(preview.candidate_message_count, 2);

    let sent = preview_folder(&preview, "takeout_split.zip/Takeout/Mail/Sent.mbox");
    assert_eq!(sent.total_messages, 4);
    assert_eq!(sent.sent_label_messages, 3);
    assert_eq!(sent.from_match_messages, 3);
    assert_eq!(sent.candidate_messages, 2);
    assert!(sent.candidate);
    let all = preview_folder(&preview, "takeout_split.zip/Takeout/Mail/AllMail.mbox");
    assert_eq!(all.total_messages, 4);
    assert_eq!(all.sent_label_messages, 2);
    assert_eq!(all.from_match_messages, 3);
    assert_eq!(all.candidate_messages, 2);
    assert!(all.candidate);

    // Preview never registers a Source or writes converted files.
    assert!(sources_view(&workspace).sources.is_empty());
    assert!(only_source_dirs(&workspace).is_empty());

    // The .tgz archive is accepted with the same counts.
    let tgz_preview = ready_preview(preview_source(
        &workspace,
        &registry,
        PROVIDER_GMAIL_TAKEOUT,
        &gmail_options(&[build_tgz(&harness.root)]),
    ));
    assert_eq!(tgz_preview.total_message_count, 8);
    assert_eq!(tgz_preview.candidate_message_count, 2);
    assert_eq!(tgz_preview.candidate_folder_count, 2);

    // Fallback without labels header requires a Sent-named export.
    let fallback = ready_preview(preview_source(
        &workspace,
        &registry,
        PROVIDER_GMAIL_TAKEOUT,
        &gmail_options(&[fixture_sent_no_labels_mbox()]),
    ));
    assert_eq!(fallback.total_message_count, 2);
    assert_eq!(fallback.sent_label_message_count, 0);
    assert_eq!(fallback.from_match_message_count, 1);
    assert_eq!(fallback.candidate_message_count, 1);
    let fallback_entry = preview_folder(&fallback, "SentNoLabels.mbox");
    assert_eq!(fallback_entry.candidate_messages, 1);
    assert_eq!(fallback_entry.from_match_messages, 1);
    assert_eq!(fallback_entry.sent_label_messages, 0);

    assert_eq!(
        fs::read(&zip).expect("reread zip fixture"),
        zip_before,
        "original archive must not be modified"
    );
}

#[test]
fn gmail_import_requires_confirmed_selection_and_writes_eml_manifest_without_leaks() {
    let harness = Harness::new("import");
    let workspace = create_temp_workspace(&harness.root);
    let registry = builtin_registry();
    let zip = build_zip(&harness.root);
    let zip_before = fs::read(&zip).expect("read zip fixture");
    let options = gmail_options(std::slice::from_ref(&zip));
    let preview = ready_preview(preview_source(
        &workspace,
        &registry,
        PROVIDER_GMAIL_TAKEOUT,
        &options,
    ));
    let entries: Vec<String> = preview
        .folders
        .iter()
        .filter(|item| item.candidate)
        .map(|item| item.folder.clone())
        .collect();
    assert_eq!(entries.len(), 2);

    let source = added_source(add_source(
        &workspace,
        "2026-12-16T10:00:00Z",
        PROVIDER_GMAIL_TAKEOUT,
        "Work Gmail",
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
        &["NotInArchive.mbox".to_string()],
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
    assert_eq!(result.source_id, "src_gmail_0001");
    assert_eq!(result.imported, 2);
    assert_eq!(result.skipped, 6);
    assert_eq!(result.dropped, 0);
    assert_eq!(result.skip_reasons.get("from_mismatch"), Some(&2));
    assert_eq!(result.skip_reasons.get("sent_label_mismatch"), Some(&2));
    assert_eq!(result.skip_reasons.get("duplicate_message"), Some(&2));
    assert!(result.drop_reasons.is_empty());
    assert_eq!(result.eml_directory, "data/private/eml/src_gmail_0001");
    assert_eq!(
        result.manifest_path,
        "data/private/eml/src_gmail_0001/import_manifest.jsonl"
    );
    assert_eq!(view.len(), 1);
    let updated = &view[0];
    assert_eq!(updated.source_id, source_id);
    assert_eq!(updated.source_type, PROVIDER_GMAIL_TAKEOUT);
    assert_eq!(updated.type_label, "Gmail / Google Workspace");
    assert_eq!(updated.status, SourceStatus::Imported);
    let counts = updated.import_counts.as_ref().expect("import counts");
    assert_eq!((counts.imported, counts.skipped, counts.dropped), (2, 6, 0));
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
        ]
    );
    let first = fs::read_to_string(dir.join("msg-0001.eml")).unwrap();
    assert!(first.contains("Message-ID: <gmail-sent-1@example.com>"));
    assert!(first.contains("Synthetic Gmail body one."));
    assert!(first.contains("مرحباً من البريد"));
    assert!(first.contains("HTML sent part"));
    assert!(first.contains("synthetic-attachment.txt"));
    assert!(first.contains("U3ludGhldGljIEdtYWlsIGF0dGFjaG1lbnQ="));
    assert!(first.contains("Label, With Comma"));
    let second = fs::read_to_string(dir.join("msg-0002.eml")).unwrap();
    assert!(second.contains("Message-ID: <gmail-sent-2@example.com>"));
    assert!(second.contains("Synthetic Gmail body two."));

    let manifest_path = dir.join("import_manifest.jsonl");
    let rows = read_manifest(&manifest_path);
    assert_eq!(rows.len(), 8);
    for row in &rows {
        assert_eq!(row["source_id"], "src_gmail_0001");
        let folder = row["folder"].as_str().expect("manifest folder/entry");
        assert!(folder.starts_with("takeout_split.zip/Takeout/Mail/"));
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
    assert_eq!(imported_rows.len(), 2);
    assert_eq!(skipped_rows.len(), 6);
    for row in &imported_rows {
        let file_name = row["eml_file"].as_str().expect("eml_file name");
        assert!(dir.join(file_name).is_file());
        assert!(row["reason"].is_null());
    }
    for row in &skipped_rows {
        assert!(row["eml_file"].is_null());
        let reason = row["reason"].as_str().expect("skip reason");
        assert!(
            matches!(
                reason,
                "from_mismatch" | "sent_label_mismatch" | "duplicate_message"
            ),
            "unexpected skip reason {reason}"
        );
    }

    let manifest_text = fs::read_to_string(&manifest_path).unwrap();
    let store_text = fs::read_to_string(workspace.join(SOURCES_REL_PATH)).unwrap();
    for text in [&manifest_text, &store_text] {
        for secret in [
            "mira@example.com",
            "mira.ar@example.org",
            "friend@example.net",
            "Synthetic Gmail body",
            "Synthetic Gmail sent",
            "HTML sent part",
            "U3ludGhldGljIEdtYWlsIGF0dGFjaG1lbnQ=",
            "synthetic-attachment",
            "مرحباً من البريد",
            "Label, With Comma",
        ] {
            assert!(!text.contains(secret), "leaked raw content: {secret}");
        }
    }
    assert_eq!(fs::read(&zip).expect("reread zip"), zip_before);
}

#[test]
fn gmail_reimport_replaces_atomically_and_failed_reimport_preserves_previous_import() {
    let harness = Harness::new("reimport");
    let workspace = create_temp_workspace(&harness.root);
    let registry = builtin_registry();
    let zip = build_zip(&harness.root);
    let options = gmail_options(std::slice::from_ref(&zip));
    let preview = ready_preview(preview_source(
        &workspace,
        &registry,
        PROVIDER_GMAIL_TAKEOUT,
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
        PROVIDER_GMAIL_TAKEOUT,
        "Work Gmail",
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
    assert_eq!(first.imported, 2);
    let dir = source_dir(&workspace, &source_id);
    assert!(dir.join("msg-0002.eml").is_file());

    // Fresh extracted .mbox with a different candidate count replaces the set.
    let fresh = harness.root.join("Fresh.mbox");
    write_mbox(
        &fresh,
        &[
            &message_block(
                "Mira <mira@example.com>",
                Some("Sent"),
                Some("<fresh-1@example.com>"),
                "Fresh Gmail body one.",
            ),
            &message_block(
                "Mira <mira@example.com>",
                Some("Inbox"),
                Some("<fresh-inbox@example.com>"),
                "Fresh Gmail inbox body.",
            ),
        ],
    );
    let fresh_options = gmail_options(std::slice::from_ref(&fresh));
    let fresh_preview = ready_preview(preview_source(
        &workspace,
        &registry,
        PROVIDER_GMAIL_TAKEOUT,
        &fresh_options,
    ));
    assert_eq!(fresh_preview.candidate_message_count, 1);
    assert!(dir.join("msg-0002.eml").is_file());
    let (result, view) = imported_result(reimport_source(
        &workspace,
        &registry,
        "2026-12-16T11:00:00Z",
        &source_id,
        "  Work Gmail Refreshed  ",
        &fresh_options,
        &["Fresh.mbox".to_string()],
    ));
    assert_eq!(result.source_id, source_id);
    assert_eq!(result.imported, 1);
    assert_eq!(result.skipped, 1);
    assert_eq!(result.dropped, 0);
    assert_eq!(result.skip_reasons.get("sent_label_mismatch"), Some(&1));
    assert_eq!(result.folders, vec!["Fresh.mbox".to_string()]);
    assert_eq!(view.len(), 1);
    let updated = &view[0];
    assert_eq!(updated.label, "Work Gmail Refreshed");
    assert_eq!(updated.created_at, "2026-12-16T10:00:00Z");
    assert_eq!(updated.type_label, "Gmail / Google Workspace");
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
        "stale Gmail .eml files must not survive replacement"
    );
    let manifest_text = fs::read_to_string(dir.join("import_manifest.jsonl")).unwrap();
    assert!(manifest_text.contains("\"source_id\": \"src_gmail_0001\""));
    assert!(manifest_text.contains("\"folder\": \"Fresh.mbox\""));
    assert_eq!(only_source_dirs(&workspace), vec![source_id.clone()]);

    // Failure paths keep the previous .eml set, manifest, counts, and time.
    let previous_files = read_tree_bytes(&dir);
    let previous_store = fs::read(workspace.join(SOURCES_REL_PATH)).unwrap();
    let previous_view = sources_view(&workspace).sources[0].clone();
    let previous_entries = ["Fresh.mbox".to_string()];

    let missing = harness.root.join("missing-fresh.zip");
    let missing_error = expect_import_error(reimport_source(
        &workspace,
        &registry,
        "2026-12-16T12:00:00Z",
        &source_id,
        "Should Not Apply",
        &gmail_options(&[missing]),
        &previous_entries,
    ));
    assert_eq!(missing_error.0, SourceErrorCode::ExportNotFound);
    assert_eq!(read_tree_bytes(&dir), previous_files);
    assert_eq!(
        fs::read(workspace.join(SOURCES_REL_PATH)).unwrap(),
        previous_store
    );
    assert_eq!(sources_view(&workspace).sources[0], previous_view);
    assert_eq!(only_source_dirs(&workspace), vec![source_id.clone()]);

    let corrupt_zip = harness.root.join("corrupt-fresh.zip");
    fs::write(
        &corrupt_zip,
        b"PRIVATE-CORRUPT-ARCHIVE-CONTENT Synthetic Gmail body",
    )
    .unwrap();
    let corrupt_error = expect_import_error(reimport_source(
        &workspace,
        &registry,
        "2026-12-16T12:05:00Z",
        &source_id,
        "Should Not Apply",
        &gmail_options(&[corrupt_zip]),
        &previous_entries,
    ));
    assert_eq!(corrupt_error.0, SourceErrorCode::InvalidArchive);
    for text in [&corrupt_error.1, &corrupt_error.2, &corrupt_error.3] {
        assert!(!text.contains("PRIVATE-CORRUPT-ARCHIVE-CONTENT"));
        assert!(!text.contains("Should Not Apply"));
    }
    assert_eq!(read_tree_bytes(&dir), previous_files);
    assert_eq!(
        fs::read(workspace.join(SOURCES_REL_PATH)).unwrap(),
        previous_store
    );
    assert_eq!(sources_view(&workspace).sources[0], previous_view);
    assert_eq!(only_source_dirs(&workspace), vec![source_id.clone()]);

    let no_candidates = harness.root.join("NoSent.mbox");
    write_mbox(
        &no_candidates,
        &[&message_block(
            "Mira <mira@example.com>",
            Some("Inbox"),
            Some("<no-sent@example.com>"),
            "Inbox only body.",
        )],
    );
    let no_candidate_error = expect_import_error(reimport_source(
        &workspace,
        &registry,
        "2026-12-16T12:10:00Z",
        &source_id,
        "Should Not Apply",
        &gmail_options(&[no_candidates]),
        &["NoSent.mbox".to_string()],
    ));
    assert_eq!(no_candidate_error.0, SourceErrorCode::NoSentCandidates);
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
        "Work Gmail Final",
        &options,
        &entries,
    ));
    assert_eq!(retry.source_id, source_id);
    assert_eq!(retry.imported, 2);
    assert_eq!(retry_view.len(), 1);
    assert_eq!(retry_view[0].label, "Work Gmail Final");
    assert_eq!(only_source_dirs(&workspace), vec![source_id]);
}

#[test]
fn gmail_preview_and_import_errors_are_safe_and_clear() {
    let harness = Harness::new("errors");
    let workspace = create_temp_workspace(&harness.root);
    let registry = builtin_registry();
    let sent = fixture_sent_mbox();
    let options = gmail_options(std::slice::from_ref(&sent));

    // Missing input path.
    let missing = harness.root.join("missing-takeout.mbox");
    let missing_error = expect_preview_error(preview_source(
        &workspace,
        &registry,
        PROVIDER_GMAIL_TAKEOUT,
        &gmail_options(&[missing]),
    ));
    assert_eq!(missing_error.0, SourceErrorCode::ExportNotFound);
    assert!(!missing_error.1.is_empty());
    assert!(!missing_error.2.is_empty());
    assert!(!missing_error.3.is_empty());

    // Missing path option detail.
    let empty_options = expect_preview_error(preview_source(
        &workspace,
        &registry,
        PROVIDER_GMAIL_TAKEOUT,
        &SourceOptions::default(),
    ));
    assert_eq!(empty_options.0, SourceErrorCode::ExportNotFound);
    assert!(empty_options.2.contains("Choose a Takeout export"));

    // Empty export.
    let empty = harness.root.join("empty.mbox");
    fs::write(&empty, b"").unwrap();
    let empty_error = expect_preview_error(preview_source(
        &workspace,
        &registry,
        PROVIDER_GMAIL_TAKEOUT,
        &gmail_options(&[empty]),
    ));
    assert_eq!(empty_error.0, SourceErrorCode::EmptyExport);

    // Corrupt archive.
    let corrupt = harness.root.join("corrupt.zip");
    fs::write(&corrupt, b"PRIVATE-CORRUPT-ZIP Synthetic Gmail body").unwrap();
    let corrupt_error = expect_preview_error(preview_source(
        &workspace,
        &registry,
        PROVIDER_GMAIL_TAKEOUT,
        &gmail_options(&[corrupt]),
    ));
    assert_eq!(corrupt_error.0, SourceErrorCode::InvalidArchive);
    for text in [&corrupt_error.1, &corrupt_error.2, &corrupt_error.3] {
        assert!(!text.contains("PRIVATE-CORRUPT-ZIP"));
        assert!(!text.contains("corrupt.zip"));
    }

    // Non-mbox .mbox content.
    let not_mbox = harness.root.join("not-mbox.mbox");
    fs::write(&not_mbox, b"PRIVATE-NOT-MBOX Synthetic Gmail body\n").unwrap();
    let not_mbox_error = expect_preview_error(preview_source(
        &workspace,
        &registry,
        PROVIDER_GMAIL_TAKEOUT,
        &gmail_options(&[not_mbox]),
    ));
    assert_eq!(not_mbox_error.0, SourceErrorCode::InvalidExport);

    // Zero Sent candidates.
    let no_sent = harness.root.join("InboxOnly.mbox");
    write_mbox(
        &no_sent,
        &[&message_block(
            "Mira <mira@example.com>",
            Some("Inbox"),
            Some("<inbox-only@example.com>"),
            "Synthetic Gmail inbox body.",
        )],
    );
    let no_sent_error = expect_preview_error(preview_source(
        &workspace,
        &registry,
        PROVIDER_GMAIL_TAKEOUT,
        &gmail_options(std::slice::from_ref(&no_sent)),
    ));
    assert_eq!(no_sent_error.0, SourceErrorCode::NoSentCandidates);
    assert!(!no_sent_error.1.is_empty());
    assert!(!no_sent_error.2.is_empty());
    assert!(!no_sent_error.3.is_empty());
    for text in [&no_sent_error.2, &no_sent_error.3] {
        assert!(!text.contains("mira@example.com"));
        assert!(!text.contains("Synthetic Gmail inbox body"));
    }

    let source = added_source(add_source(
        &workspace,
        "2026-12-16T10:00:00Z",
        PROVIDER_GMAIL_TAKEOUT,
        "Work Gmail",
    ));
    let import_error = expect_import_error(import_source(
        &workspace,
        &registry,
        "2026-12-16T10:05:00Z",
        &source.source_id,
        &gmail_options(&[no_sent]),
        &["InboxOnly.mbox".to_string()],
    ));
    assert_eq!(import_error.0, SourceErrorCode::NoSentCandidates);
    assert!(!workspace.join("data/private/eml/src_gmail_0001").exists());

    // Setup errors.
    let bare_workspace = harness.root.join("bare-workspace");
    fs::create_dir_all(&bare_workspace).unwrap();
    let setup_missing = expect_preview_error(preview_source(
        &bare_workspace,
        &registry,
        PROVIDER_GMAIL_TAKEOUT,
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
        PROVIDER_GMAIL_TAKEOUT,
        &options,
    ));
    assert_eq!(no_addresses.0, SourceErrorCode::NoConfiguredAddresses);
    for text in [&no_addresses.1, &no_addresses.2, &no_addresses.3] {
        assert!(!text.contains("mira@example.com"));
    }
}
