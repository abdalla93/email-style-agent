//! Workflow-seam contract tests for the EML files Source Type (ticket 07).
//!
//! These tests run the REAL bundled CPython interpreter against the committed
//! synthetic EML fixture tree, generated `.zip` fixtures, and temporary
//! Workspaces. They cover catalog enablement, preview counts, confirmation
//! gating, import artifacts/manifest fidelity, zip/traversal safety, errors,
//! and Import again with atomic replacement/failure preservation.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use email_style_agent_lib::pipeline::{PipelineMode, PipelinePaths, resolve_pipeline_root};
use email_style_agent_lib::sources::{
    AddSourceOutcome, PROVIDER_EML_FILES, SOURCES_REL_PATH, SourceAdapterRegistry, SourceErrorCode,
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
            .join("email-style-agent-eml-files-tests")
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
        .join("eml_source")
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

fn collect_fixture_files(dir: &Path, base: &Path, target: &mut Vec<(String, Vec<u8>)>) {
    let mut entries: Vec<_> = fs::read_dir(dir)
        .expect("read fixture dir")
        .filter_map(|entry| entry.ok())
        .collect();
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let path = entry.path();
        if path.is_dir() {
            collect_fixture_files(&path, base, target);
        } else {
            let relative = path
                .strip_prefix(base)
                .expect("fixture relative path")
                .to_string_lossy()
                .replace('\\', "/");
            target.push((relative, fs::read(&path).expect("read fixture file")));
        }
    }
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for &byte in data {
        crc ^= byte as u32;
        for _ in 0..8 {
            let mask = if crc & 1 != 0 { 0xedb8_8320 } else { 0 };
            crc = (crc >> 1) ^ mask;
        }
    }
    !crc
}

fn write_zip(path: &Path, entries: &[(String, Vec<u8>)]) {
    let mut out: Vec<u8> = Vec::new();
    let mut central: Vec<u8> = Vec::new();
    let mut offset: u32 = 0;
    for (name, data) in entries {
        let name_bytes = name.as_bytes();
        let crc = crc32(data);
        let size = data.len() as u32;
        out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes());
        out.extend_from_slice(&0x0800u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(name_bytes);
        out.extend_from_slice(data);

        central.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes());
        central.extend_from_slice(&0x0800u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&crc.to_le_bytes());
        central.extend_from_slice(&size.to_le_bytes());
        central.extend_from_slice(&size.to_le_bytes());
        central.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u32.to_le_bytes());
        central.extend_from_slice(&offset.to_le_bytes());
        central.extend_from_slice(name_bytes);
        offset += 30 + name_bytes.len() as u32 + size;
    }
    let central_offset = out.len() as u32;
    let central_size = central.len() as u32;
    out.extend_from_slice(&central);
    out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    out.extend_from_slice(&central_size.to_le_bytes());
    out.extend_from_slice(&central_offset.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    fs::write(path, out).expect("write zip fixture");
}

fn fixture_zip_entries() -> Vec<(String, Vec<u8>)> {
    let fixture = fixture_dir();
    let mut entries = Vec::new();
    collect_fixture_files(&fixture, &fixture, &mut entries);
    entries.push((
        "../escape.eml".to_string(),
        b"From: Mira Hanna <mira@example.com>\nSubject: Synthetic traversal\n\nMust skip.\n"
            .to_vec(),
    ));
    entries
}

const RAW_SECRETS: [&str; 12] = [
    "Synthetic plain sent message",
    "Synthetic HTML sent message",
    "Synthetic foreign sender",
    "Synthetic no match message",
    "Synthetic bodyless message",
    "رسالة اختبار عربية",
    "synthetic-attachment.txt",
    "synthetic.bin",
    "mira@example.com",
    "mira.ar@example.org",
    "delegate@example.net",
    "Synthetic attachment content",
];

#[test]
fn eml_catalog_is_enabled_in_order_with_eml_prefix_and_add_source_ids() {
    let catalog = provider_catalog();
    let ids: Vec<&str> = catalog.iter().map(|item| item.id.as_str()).collect();
    assert_eq!(
        ids,
        vec![
            "outlook_pst",
            "outlook_new_pst",
            "gmail_takeout",
            "mbox_file",
            PROVIDER_EML_FILES,
            "thunderbird",
            "imap",
            "microsoft_graph",
        ]
    );
    let eml = catalog
        .iter()
        .find(|item| item.id == PROVIDER_EML_FILES)
        .expect("EML files catalog entry");
    assert_eq!(eml.label, "EML files");
    assert!(eml.available, "EML files must be available");
    assert!(eml.availability_note.is_none());
    let description = eml.description.to_lowercase();
    for needle in ["folder", ".eml", ".zip"] {
        assert!(
            description.contains(needle),
            "EML description should mention {needle}: {description}"
        );
    }
    let descriptor = source_type_catalog()
        .iter()
        .find(|item| item.id == PROVIDER_EML_FILES)
        .expect("EML descriptor");
    assert_eq!(descriptor.prefix, "eml");

    let harness = Harness::new("eml-add");
    let workspace = create_temp_workspace(&harness.root);
    let first = added_source(add_source(
        &workspace,
        "2026-12-16T10:00:00Z",
        PROVIDER_EML_FILES,
        "  EML Export  ",
    ));
    assert_eq!(first.source_id, "src_eml_0001");
    assert_eq!(first.source_type, PROVIDER_EML_FILES);
    assert_eq!(first.type_label, "EML files");
    assert_eq!(first.label, "EML Export");
    assert_eq!(first.status, SourceStatus::Registered);
    assert!(first.import_counts.is_none());
    let second = added_source(add_source(
        &workspace,
        "2026-12-16T10:01:00Z",
        PROVIDER_EML_FILES,
        "EML Zip",
    ));
    assert_eq!(second.source_id, "src_eml_0002");
    let store_text = fs::read_to_string(workspace.join(SOURCES_REL_PATH)).unwrap();
    let store: serde_json::Value = serde_json::from_str(&store_text).unwrap();
    assert_eq!(store["schema"], 1);
    assert_eq!(store["sources"].as_array().unwrap().len(), 2);
    assert_eq!(store["sources"][0]["source_id"], "src_eml_0001");
    assert_eq!(store["sources"][0]["type"], PROVIDER_EML_FILES);
    assert!(!store_text.contains("mira@example.com"));
}

#[test]
fn eml_preview_reports_total_eml_and_from_matches_for_folder_and_zip_without_writing() {
    let harness = Harness::new("eml-preview");
    let workspace = create_temp_workspace(&harness.root);
    let registry = builtin_registry();
    let fixture = fixture_dir();
    let fixture_before = read_tree_bytes(&fixture);
    let options = SourceOptions::eml_path(fixture.to_string_lossy());

    let preview = ready_preview(preview_source(
        &workspace,
        &registry,
        PROVIDER_EML_FILES,
        &options,
    ));
    assert_eq!(preview.configured_address_count, 2);
    assert_eq!(preview.candidate_message_count, 4);
    assert!(preview.folders.is_empty());
    assert_eq!(preview.files.len(), 1);
    let file = &preview.files[0];
    assert_eq!(file.file, "eml_source");
    assert_eq!(file.total_messages, 7);
    assert_eq!(file.from_match_messages, 4);
    assert!(file.candidate);
    // Preview never registers a Source or writes converted files.
    assert!(sources_view(&workspace).sources.is_empty());
    assert!(!source_dir(&workspace, "src_eml_0001").exists());

    // A zip with the same nested EMLs plus non-EML and traversal entries
    // reports the same counts; traversal entries are skipped safely.
    let archive = harness.root.join("sent-eml.zip");
    write_zip(&archive, &fixture_zip_entries());
    let zip_options = SourceOptions::eml_path(archive.to_string_lossy());
    let zip_preview = ready_preview(preview_source(
        &workspace,
        &registry,
        PROVIDER_EML_FILES,
        &zip_options,
    ));
    assert_eq!(zip_preview.configured_address_count, 2);
    assert_eq!(zip_preview.candidate_message_count, 4);
    assert_eq!(zip_preview.files.len(), 1);
    assert_eq!(zip_preview.files[0].file, "sent-eml.zip");
    assert_eq!(zip_preview.files[0].total_messages, 7);
    assert_eq!(zip_preview.files[0].from_match_messages, 4);
    assert!(!harness.root.join("escape.eml").exists());
    assert!(!workspace.join("escape.eml").exists());

    // Missing/empty/corrupt inputs map to safe, distinct presentations.
    let missing = harness.root.join("missing-eml-input");
    let missing_options = SourceOptions::eml_path(missing.to_string_lossy());
    let (code, title, message, hint) = expect_preview_error(preview_source(
        &workspace,
        &registry,
        PROVIDER_EML_FILES,
        &missing_options,
    ));
    assert_eq!(code, SourceErrorCode::EmlNotFound);
    assert_eq!(title, "EML input not found");
    assert!(!message.is_empty() && !hint.is_empty());
    for text in [&title, &message, &hint] {
        assert!(!text.contains("missing-eml-input"));
    }

    let empty_dir = harness.root.join("empty-eml-folder");
    fs::create_dir_all(&empty_dir).unwrap();
    let (code, title, message, hint) = expect_preview_error(preview_source(
        &workspace,
        &registry,
        PROVIDER_EML_FILES,
        &SourceOptions::eml_path(empty_dir.to_string_lossy()),
    ));
    assert_eq!(code, SourceErrorCode::EmptyEml);
    assert_eq!(title, "No .eml files found");
    assert!(!message.is_empty() && !hint.is_empty());

    let non_eml_dir = harness.root.join("non-eml-folder");
    fs::create_dir_all(&non_eml_dir).unwrap();
    fs::write(non_eml_dir.join("notes.txt"), b"PRIVATE-NOTES-CONTENT").unwrap();
    let (code, ..) = expect_preview_error(preview_source(
        &workspace,
        &registry,
        PROVIDER_EML_FILES,
        &SourceOptions::eml_path(non_eml_dir.to_string_lossy()),
    ));
    assert_eq!(code, SourceErrorCode::EmptyEml);

    let corrupt = harness.root.join("corrupt-eml.zip");
    fs::write(&corrupt, b"PRIVATE-CORRUPT-ZIP-CONTENT not a zip").unwrap();
    let (code, title, message, hint) = expect_preview_error(preview_source(
        &workspace,
        &registry,
        PROVIDER_EML_FILES,
        &SourceOptions::eml_path(corrupt.to_string_lossy()),
    ));
    assert_eq!(code, SourceErrorCode::InvalidEmlArchive);
    assert_eq!(title, "EML archive could not be read");
    for text in [&title, &message, &hint] {
        assert!(!text.contains("PRIVATE-CORRUPT-ZIP-CONTENT"));
        assert!(!text.contains("corrupt-eml.zip"));
    }

    let empty_zip = harness.root.join("empty-eml.zip");
    write_zip(&empty_zip, &[]);
    let (code, ..) = expect_preview_error(preview_source(
        &workspace,
        &registry,
        PROVIDER_EML_FILES,
        &SourceOptions::eml_path(empty_zip.to_string_lossy()),
    ));
    assert_eq!(code, SourceErrorCode::EmptyEml);

    let empty_options = expect_preview_error(preview_source(
        &workspace,
        &registry,
        PROVIDER_EML_FILES,
        &SourceOptions::default(),
    ));
    assert_eq!(empty_options.0, SourceErrorCode::EmlNotFound);
    assert!(
        empty_options
            .2
            .contains("Choose an EML folder or .zip file to inspect.")
    );

    let bare_workspace = harness.root.join("bare-workspace");
    fs::create_dir_all(&bare_workspace).unwrap();
    let setup = expect_preview_error(preview_source(
        &bare_workspace,
        &registry,
        PROVIDER_EML_FILES,
        &options,
    ));
    assert_eq!(setup.0, SourceErrorCode::SetupMissing);
    assert_eq!(read_tree_bytes(&fixture), fixture_before);
}

#[test]
fn eml_import_writes_only_matching_raw_mail_manifest_and_safe_reasons() {
    let harness = Harness::new("eml-import");
    let workspace = create_temp_workspace(&harness.root);
    let registry = builtin_registry();
    let fixture = fixture_dir();
    let fixture_before = read_tree_bytes(&fixture);
    let options = SourceOptions::eml_path(fixture.to_string_lossy());

    let source = added_source(add_source(
        &workspace,
        "2026-12-16T10:00:00Z",
        PROVIDER_EML_FILES,
        "EML Export",
    ));
    assert_eq!(source.source_id, "src_eml_0001");
    let final_dir = source_dir(&workspace, &source.source_id);

    // No confirmed candidates -> no files, no manifest, source stays registered.
    let no_selection = expect_import_error(import_source(
        &workspace,
        &registry,
        "2026-12-16T10:05:00Z",
        &source.source_id,
        &options,
        &[],
    ));
    assert_eq!(no_selection.0, SourceErrorCode::NoFoldersSelected);
    assert!(!final_dir.exists());
    assert!(sources_view(&workspace).sources[0].import_counts.is_none());

    let missing = expect_import_error(import_source(
        &workspace,
        &registry,
        "2026-12-16T10:05:00Z",
        &source.source_id,
        &SourceOptions::default(),
        &["eml_source".to_string()],
    ));
    assert_eq!(missing.0, SourceErrorCode::EmlNotFound);
    assert!(
        missing
            .2
            .contains("Choose an EML folder or .zip file to import.")
    );
    assert!(!final_dir.exists());

    let corrupt = harness.root.join("corrupt-import.zip");
    fs::write(&corrupt, b"PRIVATE-IMPORT-CORRUPT not a zip").unwrap();
    let corrupt_error = expect_import_error(import_source(
        &workspace,
        &registry,
        "2026-12-16T10:05:00Z",
        &source.source_id,
        &SourceOptions::eml_path(corrupt.to_string_lossy()),
        &["corrupt-import.zip".to_string()],
    ));
    assert_eq!(corrupt_error.0, SourceErrorCode::InvalidEmlArchive);
    for text in [&corrupt_error.1, &corrupt_error.2, &corrupt_error.3] {
        assert!(!text.contains("PRIVATE-IMPORT-CORRUPT"));
        assert!(!text.contains("corrupt-import.zip"));
    }
    assert!(!final_dir.exists());

    let result = imported_result(import_source(
        &workspace,
        &registry,
        "2026-12-16T10:10:00Z",
        &source.source_id,
        &options,
        &["eml_source".to_string()],
    ));
    assert_eq!(result.source_id, "src_eml_0001");
    assert_eq!(result.imported, 3);
    assert_eq!(result.skipped, 2);
    assert_eq!(result.dropped, 2);
    assert_eq!(result.skip_reasons.get("from_mismatch"), Some(&2));
    assert_eq!(result.drop_reasons.get("no_body"), Some(&1));
    assert_eq!(result.drop_reasons.get("message_unreadable"), Some(&1));
    assert_eq!(
        result.folders,
        vec![
            "NoMatch".to_string(),
            "Sent".to_string(),
            "Sent/2025".to_string()
        ]
    );
    assert_eq!(result.eml_directory, "data/private/eml/src_eml_0001");
    assert_eq!(
        result.manifest_path,
        "data/private/eml/src_eml_0001/import_manifest.jsonl"
    );

    let view = sources_view(&workspace);
    let updated = &view.sources[0];
    assert_eq!(updated.source_id, "src_eml_0001");
    assert_eq!(updated.source_type, PROVIDER_EML_FILES);
    assert_eq!(updated.type_label, "EML files");
    assert_eq!(updated.status, SourceStatus::Imported);
    let counts = updated.import_counts.as_ref().expect("counts stored");
    assert_eq!((counts.imported, counts.skipped, counts.dropped), (3, 2, 2));
    assert_eq!(
        updated.last_imported_at.as_deref(),
        Some("2026-12-16T10:10:00Z")
    );

    let mut eml_names: Vec<String> = fs::read_dir(&final_dir)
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
    let expected_bytes: BTreeSet<Vec<u8>> = BTreeSet::from([
        fs::read(fixture.join("Sent").join("01-plain.eml")).unwrap(),
        fs::read(fixture.join("Sent").join("02-html-attachment.eml")).unwrap(),
        fs::read(fixture.join("Sent").join("2025").join("04-arabic.eml")).unwrap(),
    ]);
    let imported_bytes: BTreeSet<Vec<u8>> = eml_names
        .iter()
        .map(|name| fs::read(final_dir.join(name)).unwrap())
        .collect();
    assert_eq!(
        imported_bytes, expected_bytes,
        "imported .eml must preserve original headers, bodies, attachments, and Unicode bytes"
    );
    let arabic_body = "هذه رسالة اختبار عربية اصطناعية.".as_bytes();
    assert!(imported_bytes.iter().any(|bytes| {
        bytes
            .windows(arabic_body.len())
            .any(|window| window == arabic_body)
    }));

    let manifest_path = workspace.join(&result.manifest_path);
    assert!(manifest_path.is_file());
    let rows = read_manifest(&manifest_path);
    assert_eq!(rows.len(), 7);
    for row in &rows {
        assert_eq!(row["source_id"], "src_eml_0001");
        assert!(["NoMatch", "Sent", "Sent/2025"].contains(&row["folder"].as_str().unwrap()));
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
    assert_eq!(skipped_rows.len(), 2);
    assert_eq!(dropped_rows.len(), 2);
    for row in &imported_rows {
        let file_name = row["eml_file"].as_str().expect("eml_file name");
        assert!(final_dir.join(file_name).is_file());
        assert!(row["reason"].is_null());
    }
    for row in &skipped_rows {
        assert_eq!(row["reason"], "from_mismatch");
        assert!(row["eml_file"].is_null());
    }
    let dropped_reasons: BTreeSet<&str> = dropped_rows
        .iter()
        .map(|row| row["reason"].as_str().unwrap())
        .collect();
    assert_eq!(
        dropped_reasons,
        BTreeSet::from(["message_unreadable", "no_body"])
    );
    for row in &dropped_rows {
        assert!(row["eml_file"].is_null());
    }

    let manifest_text = fs::read_to_string(&manifest_path).unwrap();
    let store_text = fs::read_to_string(workspace.join(SOURCES_REL_PATH)).unwrap();
    let store: serde_json::Value = serde_json::from_str(&store_text).unwrap();
    assert_eq!(store["schema"], 1);
    for text in [&manifest_text, &store_text] {
        for secret in RAW_SECRETS {
            assert!(!text.contains(secret), "leaked raw content: {secret}");
        }
    }
    assert_eq!(
        read_tree_bytes(&fixture),
        fixture_before,
        "original EML inputs must be untouched"
    );
}

#[test]
fn eml_reimport_replaces_same_source_from_folder_or_zip_and_preserves_on_failure() {
    let harness = Harness::new("eml-reimport");
    let workspace = create_temp_workspace(&harness.root);
    let registry = builtin_registry();
    let fixture = fixture_dir();
    let fixture_options = SourceOptions::eml_path(fixture.to_string_lossy());

    let source = added_source(add_source(
        &workspace,
        "2026-12-16T10:00:00Z",
        PROVIDER_EML_FILES,
        "EML Export",
    ));
    let source_id = source.source_id.clone();
    let (first_result, _) = match import_source(
        &workspace,
        &registry,
        "2026-12-16T10:10:00Z",
        &source_id,
        &fixture_options,
        &["eml_source".to_string()],
    ) {
        SourceImportOutcome::Imported { result, view } => (result, view),
        other => panic!("expected Imported outcome, got: {other:?}"),
    };
    assert_eq!(first_result.imported, 3);
    assert_eq!(first_result.skipped, 2);
    assert_eq!(first_result.dropped, 2);
    let dir = source_dir(&workspace, &source_id);
    assert!(dir.join("msg-0003.eml").is_file());

    // Fresh folder export with a single matching message.
    let fresh_folder = harness.root.join("fresh-eml-folder");
    fs::create_dir_all(fresh_folder.join("Sent")).unwrap();
    let fresh_message = b"From: Mira Hanna <mira@example.com>\n\
To: Friend One <friend@example.net>\n\
Date: Wed, 07 Jan 2026 09:00:00 +0000\n\
Message-ID: <fresh-001@example.com>\n\
Subject: Synthetic fresh EML message\n\
Content-Type: text/plain; charset=\"utf-8\"\n\
Content-Transfer-Encoding: 8bit\n\
MIME-Version: 1.0\n\
\n\
Hello again,\n\
\n\
This is the fresh synthetic EML message used by re-import tests.\n";
    fs::write(fresh_folder.join("Sent").join("fresh.eml"), fresh_message).unwrap();
    let fresh_options = SourceOptions::eml_path(fresh_folder.to_string_lossy());
    let preview = ready_preview(preview_source(
        &workspace,
        &registry,
        PROVIDER_EML_FILES,
        &fresh_options,
    ));
    assert_eq!(preview.files[0].file, "fresh-eml-folder");
    assert_eq!(preview.files[0].total_messages, 1);
    assert_eq!(preview.files[0].from_match_messages, 1);
    assert!(dir.join("msg-0003.eml").is_file());

    let (result, view) = match reimport_source(
        &workspace,
        &registry,
        "2026-12-16T11:00:00Z",
        &source_id,
        "  EML Export Refreshed  ",
        &fresh_options,
        &["fresh-eml-folder".to_string()],
    ) {
        SourceImportOutcome::Imported { result, view } => (result, view.sources),
        other => panic!("expected Imported outcome, got: {other:?}"),
    };
    assert_eq!(result.source_id, source_id);
    assert_eq!(result.imported, 1);
    assert_eq!(result.skipped, 0);
    assert_eq!(result.dropped, 0);
    assert_eq!(result.folders, vec!["Sent".to_string()]);
    assert_eq!(result.eml_directory, "data/private/eml/src_eml_0001");
    assert_eq!(view.len(), 1);
    let updated = &view[0];
    assert_eq!(updated.source_id, source_id);
    assert_eq!(updated.source_type, PROVIDER_EML_FILES);
    assert_eq!(updated.type_label, "EML files");
    assert_eq!(updated.label, "EML Export Refreshed");
    assert_eq!(updated.created_at, "2026-12-16T10:00:00Z");
    assert_eq!(updated.status, SourceStatus::Imported);
    assert_eq!(
        updated.import_counts.as_ref().map(|counts| (
            counts.imported,
            counts.skipped,
            counts.dropped
        )),
        Some((1, 0, 0))
    );
    assert_eq!(
        updated.last_imported_at.as_deref(),
        Some("2026-12-16T11:00:00Z")
    );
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
    assert_eq!(
        fs::read(dir.join("msg-0001.eml")).unwrap(),
        fresh_message.to_vec()
    );
    let fresh_rows = read_manifest(&dir.join("import_manifest.jsonl"));
    assert_eq!(fresh_rows.len(), 1);
    assert_eq!(fresh_rows[0]["source_id"], source_id);
    assert_eq!(fresh_rows[0]["folder"], "Sent");
    assert_eq!(fresh_rows[0]["status"], "imported");

    // Fresh .zip export with two matching messages in separate folders.
    let zip_path = harness.root.join("fresh-eml.zip");
    let zip_message_one = b"From: Mira Hanna <mira@example.com>\n\
To: Friend One <friend@example.net>\n\
Message-ID: <zip-one@example.com>\n\
Subject: Synthetic zip one\n\
Content-Type: text/plain; charset=\"utf-8\"\n\
\n\
First synthetic zip message.\n"
        .to_vec();
    let zip_message_two = b"From: Mira Hanna <mira.ar@example.org>\n\
To: Friend Two <friend@example.net>\n\
Message-ID: <zip-two@example.org>\n\
Subject: Synthetic zip two\n\
Content-Type: text/plain; charset=\"utf-8\"\n\
\n\
Second synthetic zip message.\n"
        .to_vec();
    write_zip(
        &zip_path,
        &[
            ("One/first.eml".to_string(), zip_message_one.clone()),
            ("Two/second.eml".to_string(), zip_message_two.clone()),
            ("Two/notes.txt".to_string(), b"ignored non-eml".to_vec()),
            (
                "../zip-escape.eml".to_string(),
                b"From: Mira Hanna <mira@example.com>\n\nIgnored traversal.\n".to_vec(),
            ),
        ],
    );
    let zip_options = SourceOptions::eml_path(zip_path.to_string_lossy());
    let zip_preview = ready_preview(preview_source(
        &workspace,
        &registry,
        PROVIDER_EML_FILES,
        &zip_options,
    ));
    assert_eq!(zip_preview.files[0].file, "fresh-eml.zip");
    assert_eq!(zip_preview.files[0].total_messages, 2);
    assert_eq!(zip_preview.files[0].from_match_messages, 2);
    let zip_result = imported_result(reimport_source(
        &workspace,
        &registry,
        "2026-12-16T11:30:00Z",
        &source_id,
        "EML Zip Refreshed",
        &zip_options,
        &["fresh-eml.zip".to_string()],
    ));
    assert_eq!(zip_result.source_id, source_id);
    assert_eq!(zip_result.imported, 2);
    assert_eq!(zip_result.skipped, 0);
    assert_eq!(zip_result.dropped, 0);
    assert_eq!(
        zip_result.folders,
        vec!["One".to_string(), "Two".to_string()]
    );
    assert!(!harness.root.join("zip-escape.eml").exists());
    assert_eq!(fs::read(dir.join("msg-0001.eml")).unwrap(), zip_message_one);
    assert_eq!(fs::read(dir.join("msg-0002.eml")).unwrap(), zip_message_two);
    assert_eq!(only_source_dirs(&workspace), vec![source_id.clone()]);

    // A failed Import again keeps the previous files, manifest, counts, and
    // timestamp byte-for-byte intact and cleans up staging.
    let previous_files = read_tree_bytes(&dir);
    let previous_store = fs::read(workspace.join(SOURCES_REL_PATH)).unwrap();
    let previous_view = sources_view(&workspace);
    let missing = harness.root.join("missing-fresh-input");
    let (code, title, message, hint) = expect_import_error(reimport_source(
        &workspace,
        &registry,
        "2026-12-16T12:00:00Z",
        &source_id,
        "Should Not Apply",
        &SourceOptions::eml_path(missing.to_string_lossy()),
        &["missing".to_string()],
    ));
    assert_eq!(code, SourceErrorCode::EmlNotFound);
    assert!(!title.is_empty() && !message.is_empty() && !hint.is_empty());
    for text in [&title, &message, &hint] {
        assert!(!text.contains("missing-fresh-input"));
        assert!(!text.contains("Should Not Apply"));
    }
    assert_eq!(read_tree_bytes(&dir), previous_files);
    assert_eq!(
        fs::read(workspace.join(SOURCES_REL_PATH)).unwrap(),
        previous_store
    );
    assert_eq!(sources_view(&workspace), previous_view);
    assert_eq!(only_source_dirs(&workspace), vec![source_id.clone()]);

    let corrupt = harness.root.join("corrupt-fresh.zip");
    fs::write(&corrupt, b"PRIVATE-REIMPORT-CORRUPT-CONTENT").unwrap();
    let (code, title, message, hint) = expect_import_error(reimport_source(
        &workspace,
        &registry,
        "2026-12-16T12:05:00Z",
        &source_id,
        "Should Not Apply",
        &SourceOptions::eml_path(corrupt.to_string_lossy()),
        &["corrupt-fresh.zip".to_string()],
    ));
    assert_eq!(code, SourceErrorCode::InvalidEmlArchive);
    for text in [&title, &message, &hint] {
        assert!(!text.contains("PRIVATE-REIMPORT-CORRUPT-CONTENT"));
        assert!(!text.contains("corrupt-fresh.zip"));
        assert!(!text.contains("Should Not Apply"));
    }
    assert_eq!(read_tree_bytes(&dir), previous_files);
    assert_eq!(
        fs::read(workspace.join(SOURCES_REL_PATH)).unwrap(),
        previous_store
    );
    assert_eq!(sources_view(&workspace), previous_view);
    assert_eq!(only_source_dirs(&workspace), vec![source_id.clone()]);

    let empty_zip = harness.root.join("empty-fresh.zip");
    write_zip(&empty_zip, &[]);
    let (code, ..) = expect_import_error(reimport_source(
        &workspace,
        &registry,
        "2026-12-16T12:06:00Z",
        &source_id,
        "Should Not Apply",
        &SourceOptions::eml_path(empty_zip.to_string_lossy()),
        &["empty-fresh.zip".to_string()],
    ));
    assert_eq!(code, SourceErrorCode::EmptyEml);
    assert_eq!(read_tree_bytes(&dir), previous_files);
    assert_eq!(sources_view(&workspace), previous_view);
    assert_eq!(only_source_dirs(&workspace), vec![source_id]);
}
