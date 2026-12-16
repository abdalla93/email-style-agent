//! Workflow-seam contract tests for the Thunderbird Source Type (ticket 05).
//!
//! These tests run the real bundled Python interpreter against synthetic
//! temporary Thunderbird profile trees and Workspaces. They cover catalog
//! availability, profile discovery, Sent-named mbox preview counts,
//! confirmation/import artifacts and manifest, re-import atomic replacement
//! and failure preservation, safe errors, and no-leak checks. Real user
//! Thunderbird profiles are never opened.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use email_style_agent_lib::pipeline::{PipelineMode, PipelinePaths, resolve_pipeline_root};
use email_style_agent_lib::sources::{
    AddSourceOutcome, PROVIDER_MICROSOFT_GRAPH, PROVIDER_THUNDERBIRD, SOURCES_REL_PATH,
    SourceAdapterRegistry, SourceErrorCode, SourceImportOutcome, SourceImportResult, SourceOptions,
    SourcePreview, SourcePreviewOutcome, SourceStatus, SourceView, ThunderbirdProfileDiscovery,
    add_source, discover_thunderbird_profiles, import_source, preview_source, provider_catalog,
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
            .join("email-style-agent-thunderbird-tests")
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

fn write_bytes_file(path: &Path, bytes: &[u8]) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create parent");
    }
    fs::write(path, bytes).expect("write fixture file");
}

fn write_text_file(path: &Path, contents: &str) {
    write_bytes_file(path, contents.as_bytes());
}

fn write_mbox_blocks(path: &Path, blocks: &[String]) {
    let mut data = String::new();
    for block in blocks {
        data.push_str("From sender@example.com Mon Jan 01 00:00:00 2024\n");
        data.push_str(block);
        if !block.ends_with('\n') {
            data.push('\n');
        }
    }
    write_text_file(path, &data);
}

fn simple_block(from: &str, message_id: &str, body: &str) -> String {
    format!(
        "From: {from}\nTo: friend@example.net\nDate: Mon, 01 Jan 2024 10:00:00 +0000\nSubject: Synthetic Thunderbird message\nMessage-ID: {message_id}\n\n{body}\n"
    )
}

fn bodyless_block(from: &str, message_id: &str) -> String {
    format!(
        "From: {from}\nTo: friend@example.net\nDate: Mon, 01 Jan 2024 10:06:00 +0000\nSubject: Synthetic bodyless Thunderbird message\nMessage-ID: {message_id}\n\n"
    )
}

fn unicode_attachment_block() -> String {
    [
        "From: Mira <mira@example.com>",
        "To: friend@example.net",
        "Date: Mon, 01 Jan 2024 10:05:00 +0000",
        "Subject: Synthetic Thunderbird subject – رسالة سرية",
        "Message-ID: <thunderbird-unicode@example.com>",
        "MIME-Version: 1.0",
        "Content-Type: multipart/mixed; boundary=\"tb-boundary\"",
        "",
        "--tb-boundary",
        "Content-Type: text/plain; charset=\"utf-8\"",
        "Content-Transfer-Encoding: 8bit",
        "",
        "Synthetic Thunderbird body",
        "مرحباً من البريد",
        ">From the desk",
        "",
        "--tb-boundary",
        "Content-Type: text/html; charset=\"utf-8\"",
        "Content-Transfer-Encoding: 8bit",
        "",
        "<html><body><p>HTML Thunderbird part</p></body></html>",
        "",
        "--tb-boundary",
        "Content-Type: text/plain; charset=\"utf-8\"; name=\"thunderbird-attachment.txt\"",
        "Content-Disposition: attachment; filename=\"thunderbird-attachment.txt\"",
        "Content-Transfer-Encoding: base64",
        "",
        "U3ludGhldGljIFRodW5kZXJiaXJkIGF0dGFjaG1lbnQ=",
        "",
        "--tb-boundary--",
        "",
    ]
    .join("\n")
}

const RAW_SECRETS: [&str; 12] = [
    "mira@example.com",
    "mira.ar@example.org",
    "friend@example.net",
    "Synthetic Thunderbird body",
    "Synthetic Thunderbird message",
    "HTML Thunderbird part",
    "مرحباً من البريد",
    "رسالة سرية",
    "thunderbird-attachment.txt",
    "U3ludGhldGljIFRodW5kZXJiaXJkIGF0dGFjaG1lbnQ=",
    "PRIVATE-PASSWORD-STORE",
    "PRIVATE-KEY4-DATABASE",
];

fn build_thunderbird_profile(root: &Path) -> PathBuf {
    let profile = root.join("abcdef.default-release");
    let local = profile.join("Mail").join("Local Folders");
    let imap = profile.join("ImapMail").join("imap.example.com");

    write_mbox_blocks(
        &local.join("Sent"),
        &[
            unicode_attachment_block(),
            simple_block(
                "Friend <friend@example.net>",
                "<friend-sent@example.com>",
                "Friend message in Sent.",
            ),
            bodyless_block("Mira <mira@example.com>", "<mira-bodyless@example.com>"),
        ],
    );
    write_text_file(&local.join("Sent.msf"), "PRIVATE-MSFF-INDEX");
    write_mbox_blocks(
        &local.join("Inbox"),
        &[simple_block(
            "Mira <mira@example.com>",
            "<inbox@example.com>",
            "Inbox body must not be imported.",
        )],
    );
    write_mbox_blocks(
        &local.join("Unsent Messages"),
        &[simple_block(
            "Mira <mira@example.com>",
            "<draft@example.com>",
            "Draft body must not be imported.",
        )],
    );
    write_text_file(&local.join("notes.txt"), "not a mailbox\n");

    write_mbox_blocks(
        &imap.join("Sent Items"),
        &[
            simple_block(
                "Mira Hanna <MIRA@example.com>",
                "<sent-items-one@example.com>",
                "Synthetic Thunderbird message from Sent Items.",
            ),
            simple_block(
                "Friend <friend@example.net>",
                "<sent-items-friend@example.com>",
                "Friend message in Sent Items.",
            ),
        ],
    );
    write_text_file(&imap.join("Sent Items.msf"), "PRIVATE-MSFF-INDEX-2");
    write_mbox_blocks(
        &imap.join("INBOX"),
        &[simple_block(
            "Mira <mira@example.com>",
            "<imap-inbox@example.com>",
            "IMAP inbox body must not be imported.",
        )],
    );

    write_text_file(
        &profile.join("prefs.js"),
        "user_pref(\"mail.accountmanager.accounts\", \"account1\");\n",
    );
    write_text_file(
        &profile.join("logins.json"),
        "{\"logins\": [{\"password\": \"PRIVATE-PASSWORD-STORE\"}]}\n",
    );
    write_bytes_file(&profile.join("key4.db"), b"PRIVATE-KEY4-DATABASE");
    profile
}

fn build_fresh_profile(root: &Path) -> PathBuf {
    let profile = root.join("fresh.default");
    let sent = profile.join("Mail").join("Local Folders").join("Sent");
    write_mbox_blocks(
        &sent,
        &[
            simple_block(
                "Mira <mira@example.com>",
                "<fresh-thunderbird@example.com>",
                "Fresh Thunderbird body.",
            ),
            simple_block(
                "Friend <friend@example.net>",
                "<fresh-friend@example.com>",
                "Fresh friend body.",
            ),
        ],
    );
    profile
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
fn thunderbird_catalog_is_enabled_and_add_source_uses_thunderbird_prefix_and_schema_v1() {
    let catalog = provider_catalog();
    let ids: Vec<&str> = catalog.iter().map(|item| item.id.as_str()).collect();
    assert_eq!(
        ids,
        vec![
            "outlook_pst",
            "outlook_new_pst",
            "gmail_takeout",
            "mbox_file",
            "eml_files",
            PROVIDER_THUNDERBIRD,
            "imap",
            "microsoft_graph",
        ]
    );
    let thunderbird = catalog
        .iter()
        .find(|item| item.id == PROVIDER_THUNDERBIRD)
        .expect("Thunderbird catalog entry");
    assert_eq!(thunderbird.label, "Thunderbird");
    assert!(thunderbird.available, "Thunderbird must be available");
    assert!(thunderbird.availability_note.is_none());
    let description = thunderbird.description.to_lowercase();
    for needle in [
        "thunderbird",
        "local",
        "sent",
        "profile",
        "mbox",
        "close",
        "password",
    ] {
        assert!(
            description.contains(needle),
            "Thunderbird description should mention {needle}: {description}"
        );
    }
    let descriptor = source_type_catalog()
        .iter()
        .find(|item| item.id == PROVIDER_THUNDERBIRD)
        .expect("Thunderbird descriptor");
    assert_eq!(descriptor.prefix, "thunderbird");

    let harness = Harness::new("catalog-add");
    let workspace = create_temp_workspace(&harness.root);
    let first = added_source(add_source(
        &workspace,
        "2026-12-16T10:00:00Z",
        PROVIDER_THUNDERBIRD,
        "  Work Thunderbird  ",
    ));
    assert_eq!(first.source_id, "src_thunderbird_0001");
    assert_eq!(first.source_type, PROVIDER_THUNDERBIRD);
    assert_eq!(first.type_label, "Thunderbird");
    assert_eq!(first.label, "Work Thunderbird");
    assert_eq!(first.created_at, "2026-12-16T10:00:00Z");
    assert_eq!(first.status, SourceStatus::Registered);
    assert!(first.import_counts.is_none());

    let second = added_source(add_source(
        &workspace,
        "2026-12-16T10:01:00Z",
        PROVIDER_THUNDERBIRD,
        "Personal Thunderbird",
    ));
    assert_eq!(second.source_id, "src_thunderbird_0002");
    assert_eq!(second.type_label, "Thunderbird");

    let store_text = fs::read_to_string(workspace.join(SOURCES_REL_PATH)).unwrap();
    let raw: serde_json::Value = serde_json::from_str(&store_text).unwrap();
    assert_eq!(raw["schema"], 1);
    assert_eq!(raw["sources"][0]["source_id"], "src_thunderbird_0001");
    assert_eq!(raw["sources"][0]["type"], PROVIDER_THUNDERBIRD);
    assert_eq!(raw["sources"][0]["label"], "Work Thunderbird");
    for secret in RAW_SECRETS {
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
fn thunderbird_discovery_reads_injected_default_roots_safely_without_touching_mail() {
    let harness = Harness::new("discovery");
    let root = harness.root.join("Thunderbird");
    let work_profile = root.join("Profiles").join("work.default");
    let other_profile = root.join("Profiles").join("other.default");
    fs::create_dir_all(work_profile.join("Mail").join("Local Folders")).unwrap();
    fs::create_dir_all(&other_profile).unwrap();
    let sentinel_mail = work_profile.join("Mail").join("Local Folders").join("Sent");
    write_text_file(&sentinel_mail, "PRIVATE-MAIL-SENTINEL");
    let logins = work_profile.join("logins.json");
    write_text_file(&logins, "PRIVATE-PASSWORD-STORE");
    write_text_file(
        &root.join("profiles.ini"),
        "[Profile0]\nName=Work\nIsRelative=1\nPath=Profiles/work.default\nDefault=1\n\n[Profile1]\nName=Missing\nIsRelative=1\nPath=Profiles/gone.default\n",
    );

    let discovery = ThunderbirdProfileDiscovery::with_roots(vec![root.clone()]);
    let outcome = discover_thunderbird_profiles(&discovery);
    assert_eq!(outcome.profiles.len(), 2);
    let work = outcome
        .profiles
        .iter()
        .find(|profile| profile.name == "Work")
        .expect("work profile from profiles.ini");
    assert_eq!(Path::new(&work.profile_path), work_profile.as_path());
    assert!(work.is_default);
    let other = outcome
        .profiles
        .iter()
        .find(|profile| profile.name == "other.default")
        .expect("fallback-scanned profile");
    assert_eq!(Path::new(&other.profile_path), other_profile.as_path());
    assert!(!other.is_default);
    assert!(
        outcome
            .profiles
            .iter()
            .all(|profile| !profile.profile_path.contains("gone")),
        "missing profile folder must not be listed"
    );
    let problem = outcome
        .problem
        .expect("missing listed profile reports safe problem");
    assert!(!problem.is_empty());
    let root_text = root.to_string_lossy().into_owned();
    for secret in [
        "gone.default",
        "PRIVATE-MAIL-SENTINEL",
        "PRIVATE-PASSWORD-STORE",
        root_text.as_str(),
    ] {
        assert!(
            !problem.contains(secret),
            "discovery problem leaked {secret}"
        );
    }
    assert_eq!(
        fs::read_to_string(&sentinel_mail).unwrap(),
        "PRIVATE-MAIL-SENTINEL"
    );
    assert_eq!(
        fs::read_to_string(&logins).unwrap(),
        "PRIVATE-PASSWORD-STORE"
    );

    // Missing default roots are not an error and list no profiles.
    let absent = discover_thunderbird_profiles(&ThunderbirdProfileDiscovery::with_roots(vec![
        harness.root.join("does-not-exist"),
    ]));
    assert!(absent.profiles.is_empty());
    assert!(absent.problem.is_none());

    // Standard Profiles folder scanning works without profiles.ini.
    let fallback_root = harness.root.join("ThunderbirdFallback");
    let only_profile = fallback_root.join("Profiles").join("only.default");
    fs::create_dir_all(&only_profile).unwrap();
    let fallback = discover_thunderbird_profiles(&ThunderbirdProfileDiscovery::with_roots(vec![
        fallback_root,
    ]));
    assert_eq!(fallback.profiles.len(), 1);
    assert_eq!(fallback.profiles[0].name, "only.default");
    assert_eq!(Path::new(&fallback.profiles[0].profile_path), only_profile);
    assert!(fallback.problem.is_none());

    // An unreadable/non-file profiles.ini reports a safe problem and still scans.
    let bad_root = harness.root.join("ThunderbirdBadIni");
    let scan_profile = bad_root.join("Profiles").join("scan.default");
    fs::create_dir_all(&scan_profile).unwrap();
    fs::create_dir_all(bad_root.join("profiles.ini")).unwrap();
    let bad =
        discover_thunderbird_profiles(&ThunderbirdProfileDiscovery::with_roots(vec![bad_root]));
    assert_eq!(bad.profiles.len(), 1);
    assert_eq!(Path::new(&bad.profiles[0].profile_path), scan_profile);
    let bad_problem = bad
        .problem
        .expect("unreadable profiles.ini reports safe problem");
    assert!(bad_problem.to_lowercase().contains("could not be read"));
    assert!(!bad_problem.contains("PRIVATE"));
}

#[test]
fn thunderbird_preview_lists_sent_mbox_candidates_and_counts_without_writing() {
    let harness = Harness::new("preview");
    let workspace = create_temp_workspace(&harness.root);
    let registry = builtin_registry();
    let profile = build_thunderbird_profile(&harness.root);
    let before = read_tree_bytes(&profile);
    let options = SourceOptions::thunderbird_path(profile.to_string_lossy());

    let preview = ready_preview(preview_source(
        &workspace,
        &registry,
        PROVIDER_THUNDERBIRD,
        &options,
    ));
    assert_eq!(preview.pst_file_name, "abcdef.default-release");
    assert_eq!(preview.configured_address_count, 2);
    assert_eq!(preview.total_message_count, 5);
    assert_eq!(preview.from_match_message_count, 3);
    assert_eq!(preview.candidate_folder_count, 2);
    assert_eq!(preview.candidate_message_count, 3);
    assert!(preview.files.is_empty());
    assert_eq!(preview.folders.len(), 2);
    let sent = preview_folder(&preview, "Mail/Local Folders/Sent");
    assert_eq!(sent.total_messages, 3);
    assert_eq!(sent.from_match_messages, 2);
    assert_eq!(sent.candidate_messages, 2);
    assert_eq!(sent.sent_label_messages, 0);
    assert!(sent.candidate);
    let sent_items = preview_folder(&preview, "ImapMail/imap.example.com/Sent Items");
    assert_eq!(sent_items.total_messages, 2);
    assert_eq!(sent_items.from_match_messages, 1);
    assert_eq!(sent_items.candidate_messages, 1);
    assert!(sent_items.candidate);

    // Preview never registers a Source or writes converted files, and leaves the profile alone.
    assert!(sources_view(&workspace).sources.is_empty());
    assert!(only_source_dirs(&workspace).is_empty());
    assert_eq!(read_tree_bytes(&profile), before);

    // Direct mbox file selection also previews as a single Sent candidate.
    let direct_sent = profile.join("Mail").join("Local Folders").join("Sent");
    let direct_preview = ready_preview(preview_source(
        &workspace,
        &registry,
        PROVIDER_THUNDERBIRD,
        &SourceOptions::thunderbird_path(direct_sent.to_string_lossy()),
    ));
    assert_eq!(direct_preview.configured_address_count, 2);
    assert_eq!(direct_preview.total_message_count, 3);
    assert_eq!(direct_preview.from_match_message_count, 2);
    assert_eq!(direct_preview.candidate_folder_count, 1);
    assert_eq!(direct_preview.folders[0].folder, "Sent");
    assert_eq!(direct_preview.folders[0].candidate_messages, 2);
}

#[test]
fn thunderbird_import_requires_confirmed_selection_and_writes_eml_manifest_without_leaks() {
    let harness = Harness::new("import");
    let workspace = create_temp_workspace(&harness.root);
    let registry = builtin_registry();
    let profile = build_thunderbird_profile(&harness.root);
    let before = read_tree_bytes(&profile);
    let options = SourceOptions::thunderbird_path(profile.to_string_lossy());
    let preview = ready_preview(preview_source(
        &workspace,
        &registry,
        PROVIDER_THUNDERBIRD,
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
        PROVIDER_THUNDERBIRD,
        "Work Thunderbird",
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
        &["Mail/Local Folders/Inbox".to_string()],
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
    assert_eq!(result.source_id, "src_thunderbird_0001");
    assert_eq!(result.imported, 2);
    assert_eq!(result.skipped, 2);
    assert_eq!(result.dropped, 1);
    assert_eq!(result.skip_reasons.get("from_mismatch"), Some(&2));
    assert_eq!(result.drop_reasons.get("no_body"), Some(&1));
    assert_eq!(result.folders, entries);
    assert_eq!(
        result.eml_directory,
        "data/private/eml/src_thunderbird_0001"
    );
    assert_eq!(
        result.manifest_path,
        "data/private/eml/src_thunderbird_0001/import_manifest.jsonl"
    );
    assert_eq!(view.len(), 1);
    let updated = &view[0];
    assert_eq!(updated.source_id, source_id);
    assert_eq!(updated.source_type, PROVIDER_THUNDERBIRD);
    assert_eq!(updated.type_label, "Thunderbird");
    assert_eq!(updated.status, SourceStatus::Imported);
    let counts = updated.import_counts.as_ref().expect("import counts");
    assert_eq!((counts.imported, counts.skipped, counts.dropped), (2, 2, 1));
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
    let converted_emls: Vec<String> = ["msg-0001.eml", "msg-0002.eml"]
        .iter()
        .map(|name| fs::read_to_string(dir.join(name)).unwrap())
        .collect();
    let first = converted_emls
        .iter()
        .find(|text| text.contains("<thunderbird-unicode@example.com>"))
        .expect("unicode Sent message was converted");
    assert!(first.contains("Synthetic Thunderbird subject – رسالة سرية"));
    assert!(first.contains("Synthetic Thunderbird body"));
    assert!(first.contains("مرحباً من البريد"));
    assert!(first.contains("HTML Thunderbird part"));
    assert!(first.contains("thunderbird-attachment.txt"));
    assert!(first.contains("U3ludGhldGljIFRodW5kZXJiaXJkIGF0dGFjaG1lbnQ="));
    assert!(first.contains("From the desk"));
    assert!(!first.contains("\n>From the desk"));
    let second = converted_emls
        .iter()
        .find(|text| text.contains("<sent-items-one@example.com>"))
        .expect("Sent Items message was converted");
    assert!(second.contains("Synthetic Thunderbird message from Sent Items."));

    let manifest_path = dir.join("import_manifest.jsonl");
    let rows = read_manifest(&manifest_path);
    // Selected Sent-named entries only: no Inbox, drafts, or IMAP INBOX messages.
    assert_eq!(rows.len(), 5);
    for row in &rows {
        assert_eq!(row["source_id"], "src_thunderbird_0001");
        let folder = row["folder"].as_str().expect("manifest folder/entry");
        assert!(
            folder == "Mail/Local Folders/Sent" || folder == "ImapMail/imap.example.com/Sent Items",
            "unexpected manifest folder {folder}"
        );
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
    assert_eq!(imported_rows.len(), 2);
    assert_eq!(skipped_rows.len(), 2);
    assert_eq!(dropped_rows.len(), 1);
    for row in &imported_rows {
        let file_name = row["eml_file"].as_str().expect("eml_file name");
        assert!(dir.join(file_name).is_file());
        assert!(row["reason"].is_null());
    }
    for row in &skipped_rows {
        assert!(row["eml_file"].is_null());
        assert_eq!(row["reason"], "from_mismatch");
    }
    assert!(dropped_rows[0]["eml_file"].is_null());
    assert_eq!(dropped_rows[0]["reason"], "no_body");

    let manifest_text = fs::read_to_string(&manifest_path).unwrap();
    let store_text = fs::read_to_string(workspace.join(SOURCES_REL_PATH)).unwrap();
    for text in [&manifest_text, &store_text] {
        for secret in RAW_SECRETS {
            assert!(!text.contains(secret), "leaked raw content: {secret}");
        }
    }
    let converted_text: String = fs::read_dir(&dir)
        .unwrap()
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "eml"))
        .map(|entry| fs::read_to_string(entry.path()).unwrap())
        .collect();
    for secret in [
        "Inbox body must not be imported.",
        "Draft body must not be imported.",
        "IMAP inbox body must not be imported.",
        "Friend message in Sent.",
        "Friend message in Sent Items.",
        "PRIVATE-PASSWORD-STORE",
        "PRIVATE-KEY4-DATABASE",
        "<inbox@example.com>",
        "<draft@example.com>",
        "<imap-inbox@example.com>",
    ] {
        assert!(
            !converted_text.contains(secret),
            "non-matching or non-Sent content was converted: {secret}"
        );
    }
    assert_eq!(read_tree_bytes(&profile), before);
}

#[test]
fn thunderbird_reimport_replaces_atomically_and_failed_reimport_preserves_previous_import() {
    let harness = Harness::new("reimport");
    let workspace = create_temp_workspace(&harness.root);
    let registry = builtin_registry();
    let profile = build_thunderbird_profile(&harness.root);
    let profile_before = read_tree_bytes(&profile);
    let options = SourceOptions::thunderbird_path(profile.to_string_lossy());
    let preview = ready_preview(preview_source(
        &workspace,
        &registry,
        PROVIDER_THUNDERBIRD,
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
        PROVIDER_THUNDERBIRD,
        "Work Thunderbird",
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

    // Fresh profile selection with a different candidate count replaces the set.
    let fresh = build_fresh_profile(&harness.root);
    let fresh_options = SourceOptions::thunderbird_path(fresh.to_string_lossy());
    let fresh_preview = ready_preview(preview_source(
        &workspace,
        &registry,
        PROVIDER_THUNDERBIRD,
        &fresh_options,
    ));
    assert_eq!(fresh_preview.candidate_folder_count, 1);
    assert_eq!(fresh_preview.candidate_message_count, 1);
    assert_eq!(fresh_preview.total_message_count, 2);
    assert!(dir.join("msg-0002.eml").is_file());

    let (result, view) = imported_result(reimport_source(
        &workspace,
        &registry,
        "2026-12-16T11:00:00Z",
        &source_id,
        "  Work Thunderbird Refreshed  ",
        &fresh_options,
        &["Mail/Local Folders/Sent".to_string()],
    ));
    assert_eq!(result.source_id, source_id);
    assert_eq!(result.imported, 1);
    assert_eq!(result.skipped, 1);
    assert_eq!(result.dropped, 0);
    assert_eq!(result.skip_reasons.get("from_mismatch"), Some(&1));
    assert_eq!(result.folders, vec!["Mail/Local Folders/Sent".to_string()]);
    assert_eq!(view.len(), 1);
    let updated = &view[0];
    assert_eq!(updated.label, "Work Thunderbird Refreshed");
    assert_eq!(updated.created_at, "2026-12-16T10:00:00Z");
    assert_eq!(updated.type_label, "Thunderbird");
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
        "stale Thunderbird .eml files must not survive replacement"
    );
    let manifest_text = fs::read_to_string(dir.join("import_manifest.jsonl")).unwrap();
    assert!(manifest_text.contains("\"source_id\": \"src_thunderbird_0001\""));
    assert!(manifest_text.contains("\"folder\": \"Mail/Local Folders/Sent\""));
    let converted = fs::read_to_string(dir.join("msg-0001.eml")).unwrap();
    assert!(converted.contains("Fresh Thunderbird body."));
    assert!(!converted.contains("Synthetic Thunderbird body"));
    assert_eq!(only_source_dirs(&workspace), vec![source_id.clone()]);
    assert_eq!(read_tree_bytes(&profile), profile_before);

    // Failure paths keep the previous .eml set, manifest, counts, time, and store.
    let previous_files = read_tree_bytes(&dir);
    let previous_store = fs::read(workspace.join(SOURCES_REL_PATH)).unwrap();
    let previous_view = sources_view(&workspace).sources[0].clone();

    let missing = harness.root.join("missing-fresh-profile");
    let missing_error = expect_import_error(reimport_source(
        &workspace,
        &registry,
        "2026-12-16T12:00:00Z",
        &source_id,
        "Should Not Apply",
        &SourceOptions::thunderbird_path(missing.to_string_lossy()),
        &["Mail/Local Folders/Sent".to_string()],
    ));
    assert_eq!(missing_error.0, SourceErrorCode::ExportNotFound);
    assert_eq!(read_tree_bytes(&dir), previous_files);
    assert_eq!(
        fs::read(workspace.join(SOURCES_REL_PATH)).unwrap(),
        previous_store
    );
    assert_eq!(sources_view(&workspace).sources[0], previous_view);
    assert_eq!(only_source_dirs(&workspace), vec![source_id.clone()]);

    let corrupt_profile = harness.root.join("corrupt.default");
    let corrupt_sent = corrupt_profile
        .join("Mail")
        .join("Local Folders")
        .join("Sent");
    write_text_file(
        &corrupt_sent,
        "PRIVATE-NOT-MBOX-CONTENT Synthetic Thunderbird body\n",
    );
    let corrupt_error = expect_import_error(reimport_source(
        &workspace,
        &registry,
        "2026-12-16T12:05:00Z",
        &source_id,
        "Should Not Apply",
        &SourceOptions::thunderbird_path(corrupt_profile.to_string_lossy()),
        &["Mail/Local Folders/Sent".to_string()],
    ));
    assert_eq!(corrupt_error.0, SourceErrorCode::InvalidExport);
    for text in [&corrupt_error.1, &corrupt_error.2, &corrupt_error.3] {
        assert!(!text.contains("PRIVATE-NOT-MBOX-CONTENT"));
        assert!(!text.contains("Should Not Apply"));
        assert!(!text.to_lowercase().contains("takeout"));
    }
    assert_eq!(read_tree_bytes(&dir), previous_files);
    assert_eq!(
        fs::read(workspace.join(SOURCES_REL_PATH)).unwrap(),
        previous_store
    );
    assert_eq!(sources_view(&workspace).sources[0], previous_view);
    assert_eq!(only_source_dirs(&workspace), vec![source_id.clone()]);

    let no_match_profile = harness.root.join("no-match.default");
    let no_match_sent = no_match_profile
        .join("Mail")
        .join("Local Folders")
        .join("Sent");
    write_mbox_blocks(
        &no_match_sent,
        &[simple_block(
            "Friend <friend@example.net>",
            "<no-match@example.com>",
            "No matching body.",
        )],
    );
    let no_candidate_error = expect_import_error(reimport_source(
        &workspace,
        &registry,
        "2026-12-16T12:10:00Z",
        &source_id,
        "Should Not Apply",
        &SourceOptions::thunderbird_path(no_match_profile.to_string_lossy()),
        &["Mail/Local Folders/Sent".to_string()],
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
        "Work Thunderbird Final",
        &options,
        &entries,
    ));
    assert_eq!(retry.source_id, source_id);
    assert_eq!(retry.imported, 2);
    assert_eq!(retry_view.len(), 1);
    assert_eq!(retry_view[0].label, "Work Thunderbird Final");
    assert_eq!(only_source_dirs(&workspace), vec![source_id]);
}

#[test]
fn thunderbird_preview_and_import_errors_are_safe_and_clear() {
    let harness = Harness::new("errors");
    let workspace = create_temp_workspace(&harness.root);
    let registry = builtin_registry();
    let profile = build_thunderbird_profile(&harness.root);
    let options = SourceOptions::thunderbird_path(profile.to_string_lossy());

    // Missing profile/path.
    let missing = harness.root.join("missing-thunderbird-profile");
    let missing_error = expect_preview_error(preview_source(
        &workspace,
        &registry,
        PROVIDER_THUNDERBIRD,
        &SourceOptions::thunderbird_path(missing.to_string_lossy()),
    ));
    assert_eq!(missing_error.0, SourceErrorCode::ExportNotFound);
    assert!(missing_error.1.contains("Thunderbird"));
    assert!(!missing_error.2.is_empty());
    assert!(!missing_error.3.is_empty());
    assert!(!missing_error.2.to_lowercase().contains("takeout"));

    // Missing path option detail.
    let empty_options = expect_preview_error(preview_source(
        &workspace,
        &registry,
        PROVIDER_THUNDERBIRD,
        &SourceOptions::default(),
    ));
    assert_eq!(empty_options.0, SourceErrorCode::ExportNotFound);
    assert!(empty_options.2.contains("Thunderbird"));
    assert!(empty_options.2.contains("Choose"));

    // Profile with only non-Sent files has no Sent mbox candidates.
    let empty_profile = harness.root.join("empty.default");
    write_mbox_blocks(
        &empty_profile
            .join("Mail")
            .join("Local Folders")
            .join("Inbox"),
        &[simple_block(
            "Mira <mira@example.com>",
            "<empty-profile@example.com>",
            "Inbox only.",
        )],
    );
    write_text_file(&empty_profile.join("prefs.js"), "prefs");
    let empty_error = expect_preview_error(preview_source(
        &workspace,
        &registry,
        PROVIDER_THUNDERBIRD,
        &SourceOptions::thunderbird_path(empty_profile.to_string_lossy()),
    ));
    assert_eq!(empty_error.0, SourceErrorCode::EmptyExport);
    assert!(empty_error.1.contains("Thunderbird"));
    assert!(!empty_error.2.contains("Inbox only."));
    assert!(!empty_error.2.contains("mira@example.com"));

    // Malformed Sent mbox is a safe invalid_export error.
    let malformed_profile = harness.root.join("malformed.default");
    write_text_file(
        &malformed_profile
            .join("Mail")
            .join("Local Folders")
            .join("Sent"),
        "PRIVATE-NOT-MBOX-CONTENT Synthetic Thunderbird body\n",
    );
    let malformed_error = expect_preview_error(preview_source(
        &workspace,
        &registry,
        PROVIDER_THUNDERBIRD,
        &SourceOptions::thunderbird_path(malformed_profile.to_string_lossy()),
    ));
    assert_eq!(malformed_error.0, SourceErrorCode::InvalidExport);
    assert!(malformed_error.1.contains("Thunderbird"));
    for text in [&malformed_error.1, &malformed_error.2, &malformed_error.3] {
        assert!(!text.contains("PRIVATE-NOT-MBOX-CONTENT"));
        assert!(!text.contains("Synthetic Thunderbird body"));
    }

    // Sent mbox with zero configured-address From matches is a safe no-candidate error.
    let no_match_profile = harness.root.join("no-match.default");
    write_mbox_blocks(
        &no_match_profile
            .join("Mail")
            .join("Local Folders")
            .join("Sent"),
        &[simple_block(
            "Friend <friend@example.net>",
            "<no-match@example.com>",
            "Synthetic Thunderbird inbox body.",
        )],
    );
    let no_sent_error = expect_preview_error(preview_source(
        &workspace,
        &registry,
        PROVIDER_THUNDERBIRD,
        &SourceOptions::thunderbird_path(no_match_profile.to_string_lossy()),
    ));
    assert_eq!(no_sent_error.0, SourceErrorCode::NoSentCandidates);
    assert!(no_sent_error.1.contains("Thunderbird"));
    for text in [&no_sent_error.1, &no_sent_error.2, &no_sent_error.3] {
        assert!(!text.contains("mira@example.com"));
        assert!(!text.contains("friend@example.net"));
        assert!(!text.contains("Synthetic Thunderbird inbox body."));
        assert!(!text.to_lowercase().contains("gmail"));
    }

    let source = added_source(add_source(
        &workspace,
        "2026-12-16T10:00:00Z",
        PROVIDER_THUNDERBIRD,
        "Work Thunderbird",
    ));
    let import_error = expect_import_error(import_source(
        &workspace,
        &registry,
        "2026-12-16T10:05:00Z",
        &source.source_id,
        &SourceOptions::thunderbird_path(no_match_profile.to_string_lossy()),
        &["Mail/Local Folders/Sent".to_string()],
    ));
    assert_eq!(import_error.0, SourceErrorCode::NoSentCandidates);
    assert!(
        !workspace
            .join("data/private/eml/src_thunderbird_0001")
            .exists()
    );

    // Setup errors.
    let bare_workspace = harness.root.join("bare-workspace");
    fs::create_dir_all(&bare_workspace).unwrap();
    let setup_missing = expect_preview_error(preview_source(
        &bare_workspace,
        &registry,
        PROVIDER_THUNDERBIRD,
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
        PROVIDER_THUNDERBIRD,
        &options,
    ));
    assert_eq!(no_addresses.0, SourceErrorCode::NoConfiguredAddresses);
    for text in [&no_addresses.1, &no_addresses.2, &no_addresses.3] {
        assert!(!text.contains("mira@example.com"));
    }
}
