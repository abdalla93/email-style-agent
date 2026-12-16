//! Workflow-seam contract tests for the IMAP (read-only) Network Source
//! (ticket 08).
//!
//! These tests run the real bundled CPython interpreter plus the real
//! `scripts/imap_adapter.py` against a deterministic scripted fake transport
//! and an injected in-memory credential store. No socket, DNS lookup, live
//! account, or real mailbox is ever touched.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use email_style_agent_lib::credential_store::{
    CredentialError, CredentialStore, InMemoryCredentialStore, source_credential_target,
};
use email_style_agent_lib::pipeline::{PipelineMode, PipelinePaths, resolve_pipeline_root};
use email_style_agent_lib::sources::{
    AddSourceOutcome, ForgetCredentialsOutcome, PROVIDER_IMAP, PROVIDER_OUTLOOK_NEW_PST,
    PROVIDER_OUTLOOK_PST, SOURCES_REL_PATH, SourceAdapterRegistry, SourceCredentialsStatusOutcome,
    SourceErrorCode, SourceImportOutcome, SourceImportResult, SourceOptions, SourcePreview,
    SourcePreviewOutcome, SourceStatus, SourceView, add_source, forget_source_credentials,
    import_source_with_credentials, preview_source_with_credentials, provider_catalog,
    reimport_source_with_credentials, source_credentials_status, source_type_catalog, sources_view,
    sources_view_with_credentials,
};
use email_style_agent_lib::workspace::{
    DisplayNames, SetupEnvironment, SetupOutcome, complete_setup, submit_setup_addresses,
    submit_setup_names, submit_workspace_location,
};

const PASSWORD: &str = "synthetic-imap-app-password-9f3a";
const UPDATED_PASSWORD: &str = "synthetic-updated-app-password-4c7d";
const USERNAME: &str = "mira@example.com";

static COUNTER: AtomicU64 = AtomicU64::new(0);

struct Harness {
    root: PathBuf,
}

impl Harness {
    fn new(label: &str) -> Self {
        let root = std::env::temp_dir()
            .join("email-style-agent-imap-tests")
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

fn imported(outcome: SourceImportOutcome) -> (SourceImportResult, Vec<SourceView>) {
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

fn credentials_status(outcome: SourceCredentialsStatusOutcome) -> bool {
    match outcome {
        SourceCredentialsStatusOutcome::Status { status } => status.saved,
        other => panic!("expected credential status, got: {other:?}"),
    }
}

fn forgotten(outcome: ForgetCredentialsOutcome) -> (String, Vec<SourceView>) {
    match outcome {
        ForgetCredentialsOutcome::Forgotten { source_id, view } => (source_id, view.sources),
        other => panic!("expected Forgotten outcome, got: {other:?}"),
    }
}

fn expect_forget_error(
    outcome: ForgetCredentialsOutcome,
) -> (SourceErrorCode, String, String, String) {
    match outcome {
        ForgetCredentialsOutcome::Error {
            code,
            title,
            message,
            hint,
        } => (code, title, message, hint),
        other => panic!("expected forget Error, got: {other:?}"),
    }
}

fn profile_path(workspace: &Path, source_id: &str) -> PathBuf {
    workspace
        .join("data")
        .join("private")
        .join("sources")
        .join(format!("{source_id}.json"))
}

fn eml_dir(workspace: &Path, source_id: &str) -> PathBuf {
    workspace
        .join("data")
        .join("private")
        .join("eml")
        .join(source_id)
}

fn only_source_dirs(workspace: &Path) -> Vec<String> {
    let root = workspace.join("data").join("private").join("eml");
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

const RAW_ONE: &str = "From: Mira Hanna <mira@example.com>\r\nTo: Friend One <friend@example.net>\r\nSubject: Synthetic IMAP sent one\r\nMessage-ID: <imap-one@example.com>\r\nDate: Wed, 16 Dec 2026 09:00:00 +0000\r\nContent-Type: text/plain; charset=utf-8\r\n\r\nرسالة اختبار عربية للـ IMAP.\r\n";
const RAW_TWO: &str = "From: Mira <mira.ar@example.org>\r\nTo: Friend Two <friend2@example.net>\r\nSubject: Synthetic IMAP sent two\r\nMessage-ID: <imap-two@example.org>\r\nDate: Wed, 16 Dec 2026 09:05:00 +0000\r\nContent-Type: text/plain; charset=utf-8\r\n\r\nSecond synthetic sent message.\r\n";

fn default_folders() -> serde_json::Value {
    serde_json::json!([
        {
            "name": "Sent",
            "flags": ["\\HasNoChildren"],
            "messages": [
                {"from": "Mira Hanna <mira@example.com>", "raw": "From: Mira Hanna <mira@example.com>\r\nSubject: Named only\r\n\r\nNamed only folder.\r\n"}
            ]
        },
        {
            "name": "Sent Items",
            "flags": ["\\Sent", "\\HasNoChildren"],
            "messages": [
                {"from": "Mira Hanna <mira@example.com>", "raw": RAW_ONE},
                {"from": "Friend <friend@example.net>", "raw": "From: Friend <friend@example.net>\r\nSubject: Foreign synthetic\r\n\r\nNot from a configured address.\r\n"},
                {"from": "Mira <mira.ar@example.org>", "raw": RAW_TWO},
                {"from": "Mira Hanna <mira@example.com>", "raw": "From: Mira Hanna <mira@example.com>\r\nSubject: Bodyless synthetic\r\n\r\n"}
            ]
        },
        {
            "name": "Archive",
            "flags": ["\\Archive"],
            "messages": [
                {"from": "Mira Hanna <mira@example.com>", "raw": "From: mira@example.com\r\nSubject: Archive should be ignored\r\n\r\nIgnored.\r\n"}
            ]
        }
    ])
}

fn scenario(
    password: &str,
    errors: Option<serde_json::Value>,
    folders: serde_json::Value,
) -> serde_json::Value {
    let mut value = serde_json::json!({
        "expected": {
            "host": "imap.gmail.com",
            "port": 993,
            "security": "tls",
            "username": USERNAME,
            "password": password
        },
        "folders": folders
    });
    if let Some(errors) = errors {
        value["errors"] = errors;
    }
    value
}

fn write_scenario(
    harness: &Harness,
    name: &str,
    password: &str,
    errors: Option<serde_json::Value>,
    folders: serde_json::Value,
) -> (PathBuf, PathBuf) {
    let command_log = harness.root.join(format!("{name}-commands.log"));
    let mut value = scenario(password, errors, folders);
    value["commandLog"] = serde_json::Value::String(command_log.to_string_lossy().into_owned());
    let scenario_path = harness.root.join(format!("{name}-scenario.json"));
    fs::write(
        &scenario_path,
        serde_json::to_string_pretty(&value).expect("serialize scenario"),
    )
    .expect("write scenario");
    (scenario_path, command_log)
}

fn imap_registry(scenario_path: &Path) -> SourceAdapterRegistry {
    SourceAdapterRegistry::new().register(Box::new(
        email_style_agent_lib::sources::ImapSourceAdapter::with_test_transport(
            repo_pipeline_paths(),
            scenario_path,
        ),
    ))
}

fn add_options(password: &str) -> SourceOptions {
    SourceOptions::new()
        .with("host", "imap.gmail.com")
        .with("port", 993)
        .with("security", "tls")
        .with("username", USERNAME)
        .with("password", password)
}

fn add_options_without_password() -> SourceOptions {
    SourceOptions::new()
        .with("host", "imap.gmail.com")
        .with("port", 993)
        .with("security", "tls")
        .with("username", USERNAME)
}

fn reimport_options(source_id: &str, password: Option<&str>) -> SourceOptions {
    let mut options = SourceOptions::new().with("sourceId", source_id);
    if let Some(password) = password {
        options = options.with("password", password);
    }
    options
}

fn command_lines(command_log: &Path) -> Vec<String> {
    fs::read_to_string(command_log)
        .unwrap_or_default()
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_string)
        .collect()
}

fn assert_read_only_commands(commands: &[String]) {
    assert!(commands.iter().any(|command| command == "LOGIN"));
    assert!(commands.iter().any(|command| command == "LIST"));
    assert!(commands.iter().any(|command| command == "LOGOUT"));
    assert!(
        commands
            .iter()
            .any(|command| command.starts_with("EXAMINE"))
    );
    for command in commands {
        let upper = command.to_uppercase();
        for forbidden in ["STORE", "EXPUNGE", "APPEND", "COPY", "MOVE", "SELECT"] {
            assert!(
                !(upper == forbidden || upper.starts_with(&format!("{forbidden} "))),
                "unexpected mutating/non-read-only command: {command}"
            );
        }
        if upper.starts_with("FETCH") {
            assert!(
                command.contains("BODY.PEEK"),
                "FETCH must use BODY.PEEK: {command}"
            );
        }
        assert!(!command.contains(PASSWORD));
        assert!(!command.contains(UPDATED_PASSWORD));
    }
}

fn seed_import(
    harness: &Harness,
    workspace: &Path,
    name: &str,
    password: &str,
) -> (
    String,
    SourceImportResult,
    PathBuf,
    PathBuf,
    InMemoryCredentialStore,
) {
    let source = added_source(add_source(
        workspace,
        "2026-12-16T10:00:00Z",
        PROVIDER_IMAP,
        "Mira Gmail",
    ));
    let (scenario_path, command_log) =
        write_scenario(harness, name, password, None, default_folders());
    let store = InMemoryCredentialStore::new();
    let (result, view) = imported(import_source_with_credentials(
        workspace,
        &imap_registry(&scenario_path),
        &store,
        "2026-12-16T10:05:00Z",
        &source.source_id,
        &add_options(password),
        &["Sent Items".to_string()],
    ));
    assert_eq!(view.len(), 1);
    (source.source_id, result, scenario_path, command_log, store)
}

struct ScriptedStore {
    inner: InMemoryCredentialStore,
    fail_save: bool,
    fail_delete: bool,
}

impl ScriptedStore {
    fn wrapping(inner: InMemoryCredentialStore) -> Self {
        Self {
            inner,
            fail_save: false,
            fail_delete: false,
        }
    }

    fn failing_save() -> Self {
        Self {
            inner: InMemoryCredentialStore::new(),
            fail_save: true,
            fail_delete: false,
        }
    }

    fn failing_delete(inner: InMemoryCredentialStore) -> Self {
        Self {
            inner,
            fail_save: false,
            fail_delete: true,
        }
    }
}

impl CredentialStore for ScriptedStore {
    fn save(&self, target: &str, secret: &str) -> Result<(), CredentialError> {
        if self.fail_save {
            return Err(CredentialError(
                "synthetic credential store save failure".to_string(),
            ));
        }
        self.inner.save(target, secret)
    }

    fn load(&self, target: &str) -> Result<Option<String>, CredentialError> {
        self.inner.load(target)
    }

    fn delete(&self, target: &str) -> Result<(), CredentialError> {
        if self.fail_delete {
            return Err(CredentialError(
                "synthetic credential store delete failure".to_string(),
            ));
        }
        self.inner.delete(target)
    }
}

#[test]
fn catalog_enables_imap_in_order_with_prefix_and_registers_source_without_private_connection_details()
 {
    let catalog = provider_catalog();
    let ids: Vec<&str> = catalog.iter().map(|item| item.id.as_str()).collect();
    assert_eq!(
        ids,
        vec![
            PROVIDER_OUTLOOK_PST,
            PROVIDER_OUTLOOK_NEW_PST,
            "gmail_takeout",
            "mbox_file",
            "eml_files",
            "thunderbird",
            PROVIDER_IMAP,
            "microsoft_graph"
        ]
    );
    let imap = catalog
        .iter()
        .find(|item| item.id == PROVIDER_IMAP)
        .expect("imap catalog entry");
    assert!(imap.available);
    assert!(imap.availability_note.is_none());
    assert_eq!(imap.label, "IMAP (read-only)");
    let descriptor = source_type_catalog()
        .iter()
        .find(|item| item.id == PROVIDER_IMAP)
        .expect("imap descriptor");
    assert_eq!(descriptor.prefix, "imap");
    assert_eq!(
        source_credential_target("src_imap_0001"),
        "email-style-agent/source/src_imap_0001"
    );
    let options_debug = format!("{:?}", add_options(PASSWORD));
    assert!(!options_debug.contains(PASSWORD));
    assert!(options_debug.contains("***"));

    let harness = Harness::new("catalog-add");
    let workspace = create_temp_workspace(&harness.root);
    let first = added_source(add_source(
        &workspace,
        "2026-12-16T10:00:00Z",
        PROVIDER_IMAP,
        "  Mira Gmail  ",
    ));
    assert_eq!(first.source_id, "src_imap_0001");
    assert_eq!(first.source_type, PROVIDER_IMAP);
    assert_eq!(first.type_label, "IMAP (read-only)");
    assert_eq!(first.label, "Mira Gmail");
    assert_eq!(first.status, SourceStatus::Registered);
    assert_eq!(first.credentials_saved, Some(false));

    let second = added_source(add_source(
        &workspace,
        "2026-12-16T10:01:00Z",
        PROVIDER_IMAP,
        "Second IMAP",
    ));
    assert_eq!(second.source_id, "src_imap_0002");

    let store_path = workspace.join(SOURCES_REL_PATH);
    let raw_text = fs::read_to_string(&store_path).expect("read sources.json");
    let raw: serde_json::Value = serde_json::from_str(&raw_text).expect("sources json");
    assert_eq!(raw["schema"], 1);
    let stored = raw["sources"].as_array().expect("sources array");
    assert_eq!(stored.len(), 2);
    assert_eq!(stored[0]["source_id"], "src_imap_0001");
    assert_eq!(stored[0]["type"], PROVIDER_IMAP);
    assert_eq!(stored[0]["label"], "Mira Gmail");
    assert_eq!(stored[1]["source_id"], "src_imap_0002");
    for sensitive in [
        PASSWORD,
        USERNAME,
        "imap.gmail.com",
        "993",
        "mira@example.org",
        "host",
        "username",
        "connection",
    ] {
        assert!(
            !raw_text.contains(sensitive),
            "sources.json leaked connection/secret detail: {sensitive}"
        );
    }
    assert!(
        !profile_path(&workspace, "src_imap_0001").exists(),
        "adding a Source must not create a Private Zone profile"
    );
    assert!(!eml_dir(&workspace, "src_imap_0001").exists());

    let registry = SourceAdapterRegistry::with_pst_and_imap(repo_pipeline_paths());
    assert!(registry.adapter_for(PROVIDER_IMAP).is_some());
    assert!(registry.adapter_for(PROVIDER_OUTLOOK_PST).is_some());
    assert!(registry.adapter_for(PROVIDER_OUTLOOK_NEW_PST).is_some());
}

#[test]
fn preview_discovers_sent_special_use_folders_read_only_and_stores_nothing() {
    let harness = Harness::new("preview");
    let workspace = create_temp_workspace(&harness.root);
    let (scenario_path, command_log) =
        write_scenario(&harness, "preview", PASSWORD, None, default_folders());
    let registry = imap_registry(&scenario_path);
    let store = InMemoryCredentialStore::new();

    let preview = ready_preview(preview_source_with_credentials(
        &workspace,
        &registry,
        &store,
        PROVIDER_IMAP,
        &add_options(PASSWORD),
    ));
    assert_eq!(preview.pst_file_name, "IMAP (read-only)");
    assert_eq!(preview.configured_address_count, 2);
    assert_eq!(preview.candidate_folder_count, 1);
    assert_eq!(preview.candidate_message_count, 3);
    assert_eq!(preview.folders.len(), 1);
    let sent = &preview.folders[0];
    assert_eq!(sent.folder, "Sent Items");
    assert_eq!(sent.total_messages, 4);
    assert_eq!(sent.from_match_messages, 3);
    assert!(sent.candidate);

    // Preview stores no Source, profile, credential, or .eml output.
    assert!(sources_view(&workspace).sources.is_empty());
    assert!(!workspace.join(SOURCES_REL_PATH).exists());
    assert!(!profile_path(&workspace, "src_imap_0001").exists());
    assert!(!workspace.join("data/private/sources").exists());
    assert!(only_source_dirs(&workspace).is_empty());
    assert_eq!(
        store
            .load(&source_credential_target("src_imap_0001"))
            .expect("load"),
        None
    );

    let commands = command_lines(&command_log);
    assert_read_only_commands(&commands);
    assert!(commands.contains(&"EXAMINE \"Sent Items\"".to_string()));
    assert!(!commands.contains(&"EXAMINE \"Sent\"".to_string()));
    assert!(!commands.contains(&"EXAMINE \"Archive\"".to_string()));
    assert!(
        commands
            .iter()
            .any(|command| command.contains("BODY.PEEK[HEADER.FIELDS (FROM)]"))
    );
    let preview_json = serde_json::to_string(&preview).expect("preview json");
    for secret in [
        PASSWORD,
        USERNAME,
        "imap.gmail.com",
        "Synthetic IMAP sent one",
    ] {
        assert!(!preview_json.contains(secret));
        assert!(!fs::read_to_string(&command_log).unwrap().contains(secret));
    }
}

#[test]
fn preview_validates_settings_and_maps_network_errors_without_leaking_secrets() {
    let harness = Harness::new("preview-errors");
    let workspace = create_temp_workspace(&harness.root);
    let (scenario_path, command_log) =
        write_scenario(&harness, "preview-ok", PASSWORD, None, default_folders());
    let registry = imap_registry(&scenario_path);
    let store = InMemoryCredentialStore::new();

    let missing = expect_preview_error(preview_source_with_credentials(
        &workspace,
        &registry,
        &store,
        PROVIDER_IMAP,
        &add_options_without_password(),
    ));
    assert_eq!(missing.0, SourceErrorCode::MissingCredentials);
    assert!(command_lines(&command_log).is_empty());

    for options in [
        SourceOptions::new()
            .with("host", "")
            .with("port", 993)
            .with("security", "tls")
            .with("username", USERNAME)
            .with("password", PASSWORD),
        SourceOptions::new()
            .with("host", "imap.gmail.com")
            .with("port", 70000)
            .with("security", "tls")
            .with("username", USERNAME)
            .with("password", PASSWORD),
        SourceOptions::new()
            .with("host", "imap.gmail.com")
            .with("port", 993)
            .with("security", "ssl")
            .with("username", USERNAME)
            .with("password", PASSWORD),
    ] {
        let error = expect_preview_error(preview_source_with_credentials(
            &workspace,
            &registry,
            &store,
            PROVIDER_IMAP,
            &options,
        ));
        assert_eq!(error.0, SourceErrorCode::InvalidSettings);
        for text in [&error.1, &error.2, &error.3] {
            assert!(!text.contains(PASSWORD));
        }
    }
    assert!(!profile_path(&workspace, "src_imap_0001").exists());
    assert!(only_source_dirs(&workspace).is_empty());

    for (stage, code, expected) in [
        ("login", "auth_failed", SourceErrorCode::AuthFailed),
        (
            "login",
            "imap_access_disabled",
            SourceErrorCode::ImapAccessDisabled,
        ),
        ("connect", "tls_failed", SourceErrorCode::TlsFailed),
        (
            "connect",
            "network_timeout",
            SourceErrorCode::NetworkTimeout,
        ),
        ("connect", "network_failed", SourceErrorCode::NetworkFailed),
        ("list", "network_failed", SourceErrorCode::NetworkFailed),
    ] {
        let (path, log) = write_scenario(
            &harness,
            &format!("preview-{stage}-{code}"),
            PASSWORD,
            Some(serde_json::json!({stage: code})),
            default_folders(),
        );
        let error = expect_preview_error(preview_source_with_credentials(
            &workspace,
            &imap_registry(&path),
            &store,
            PROVIDER_IMAP,
            &add_options(PASSWORD),
        ));
        assert_eq!(error.0, expected, "stage {stage} code {code}");
        assert!(!error.1.is_empty() && !error.2.is_empty() && !error.3.is_empty());
        for text in [&error.1, &error.2, &error.3] {
            assert!(!text.contains(PASSWORD));
            assert!(!text.contains(USERNAME));
            assert!(!text.contains("imap.gmail.com"));
        }
        if stage != "connect" {
            let commands = command_lines(&log);
            assert_eq!(commands.last().map(String::as_str), Some("LOGOUT"));
        }
    }

    let named_only = serde_json::json!([
        {
            "name": "Sent",
            "flags": ["\\HasNoChildren"],
            "messages": [
                {"from": "Mira Hanna <mira@example.com>", "raw": "From: mira@example.com\r\n\r\nHi\r\n"}
            ]
        }
    ]);
    let (path, _log) = write_scenario(&harness, "preview-no-sent", PASSWORD, None, named_only);
    let no_sent = expect_preview_error(preview_source_with_credentials(
        &workspace,
        &imap_registry(&path),
        &store,
        PROVIDER_IMAP,
        &add_options(PASSWORD),
    ));
    assert_eq!(no_sent.0, SourceErrorCode::NoSentCandidates);
    for text in [&no_sent.1, &no_sent.2, &no_sent.3] {
        assert!(!text.contains(PASSWORD));
    }
    assert!(!profile_path(&workspace, "src_imap_0001").exists());
    assert!(only_source_dirs(&workspace).is_empty());
    assert_eq!(
        store
            .load(&source_credential_target("src_imap_0001"))
            .expect("load"),
        None
    );
}

#[test]
fn confirmed_import_saves_profile_and_credential_before_writing_readonly_eml_manifest() {
    let harness = Harness::new("import");
    let workspace = create_temp_workspace(&harness.root);
    let source = added_source(add_source(
        &workspace,
        "2026-12-16T10:00:00Z",
        PROVIDER_IMAP,
        "Mira Gmail",
    ));
    assert_eq!(source.source_id, "src_imap_0001");
    let (scenario_path, command_log) =
        write_scenario(&harness, "import", PASSWORD, None, default_folders());
    let store = InMemoryCredentialStore::new();
    let (result, view) = imported(import_source_with_credentials(
        &workspace,
        &imap_registry(&scenario_path),
        &store,
        "2026-12-16T10:05:00Z",
        &source.source_id,
        &add_options(PASSWORD),
        &["Sent Items".to_string()],
    ));

    assert_eq!(result.source_id, "src_imap_0001");
    assert_eq!(result.imported, 2);
    assert_eq!(result.skipped, 1);
    assert_eq!(result.dropped, 1);
    assert_eq!(result.skip_reasons.get("from_mismatch"), Some(&1));
    assert_eq!(result.drop_reasons.get("no_body"), Some(&1));
    assert_eq!(result.folders, vec!["Sent Items".to_string()]);
    assert_eq!(result.eml_directory, "data/private/eml/src_imap_0001");
    assert_eq!(
        result.manifest_path,
        "data/private/eml/src_imap_0001/import_manifest.jsonl"
    );

    assert_eq!(view.len(), 1);
    let updated = &view[0];
    assert_eq!(updated.source_id, "src_imap_0001");
    assert_eq!(updated.source_type, PROVIDER_IMAP);
    assert_eq!(updated.type_label, "IMAP (read-only)");
    assert_eq!(updated.label, "Mira Gmail");
    assert_eq!(updated.created_at, "2026-12-16T10:00:00Z");
    assert_eq!(updated.status, SourceStatus::Imported);
    assert_eq!(updated.credentials_saved, Some(true));
    let counts = updated.import_counts.as_ref().expect("import counts");
    assert_eq!((counts.imported, counts.skipped, counts.dropped), (2, 1, 1));
    assert_eq!(
        updated.last_imported_at.as_deref(),
        Some("2026-12-16T10:05:00Z")
    );
    assert_eq!(
        updated.eml_directory.as_deref(),
        Some("data/private/eml/src_imap_0001")
    );
    assert_eq!(
        updated.manifest_path.as_deref(),
        Some("data/private/eml/src_imap_0001/import_manifest.jsonl")
    );

    // Safe Zone registry has schema 1 and never carries connection details,
    // addresses, secrets, or mail content.
    let store_text = fs::read_to_string(workspace.join(SOURCES_REL_PATH)).unwrap();
    let store_raw: serde_json::Value = serde_json::from_str(&store_text).unwrap();
    assert_eq!(store_raw["schema"], 1);
    assert_eq!(store_raw["sources"].as_array().unwrap().len(), 1);
    assert_eq!(store_raw["sources"][0]["source_id"], "src_imap_0001");
    assert_eq!(store_raw["sources"][0]["type"], PROVIDER_IMAP);
    for needle in [
        PASSWORD,
        USERNAME,
        "imap.gmail.com",
        "993",
        "mira@example.org",
        "Synthetic IMAP",
        "رسالة اختبار",
        "credentialsSaved",
        "credentials_saved",
    ] {
        assert!(
            !store_text.contains(needle),
            "sources.json leaked {needle}: {store_text}"
        );
    }
    let safe_zone = read_safe_zone_text(&workspace);
    for needle in [PASSWORD, USERNAME, "imap.gmail.com", "سynthetic"] {
        assert!(!safe_zone.contains(needle));
    }

    // Private Zone connection profile holds only non-secret fields.
    let profile_file = profile_path(&workspace, "src_imap_0001");
    assert!(
        profile_file.is_file(),
        "profile missing at {}",
        profile_file.display()
    );
    let profile_text = fs::read_to_string(&profile_file).unwrap();
    let profile_raw: serde_json::Value = serde_json::from_str(&profile_text).unwrap();
    assert_eq!(profile_raw["host"], "imap.gmail.com");
    assert_eq!(profile_raw["port"], 993);
    assert_eq!(profile_raw["security"], "tls");
    assert_eq!(profile_raw["username"], USERNAME);
    assert_eq!(profile_raw.as_object().unwrap().len(), 4);
    assert!(!profile_text.contains(PASSWORD));

    // Credential is stored only in the injected per-Source credential target.
    assert_eq!(
        store
            .load(&source_credential_target("src_imap_0001"))
            .expect("load credential")
            .as_deref(),
        Some(PASSWORD)
    );
    assert_eq!(
        store
            .load(&source_credential_target("src_imap_0002"))
            .expect("other target"),
        None
    );

    // Output layout and manifest contract.
    let dir = eml_dir(&workspace, "src_imap_0001");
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
            "msg-0002.eml".to_string()
        ]
    );
    assert_eq!(
        fs::read(dir.join("msg-0001.eml")).unwrap(),
        RAW_ONE.as_bytes()
    );
    assert_eq!(
        fs::read(dir.join("msg-0002.eml")).unwrap(),
        RAW_TWO.as_bytes()
    );
    let rows = read_manifest(&dir.join("import_manifest.jsonl"));
    assert_eq!(rows.len(), 4);
    for row in &rows {
        assert_eq!(row["source_id"], "src_imap_0001");
        assert_eq!(row["folder"], "Sent Items");
    }
    assert_eq!(
        rows.iter()
            .filter(|row| row["status"] == "imported")
            .count(),
        2
    );
    assert_eq!(
        rows.iter().filter(|row| row["status"] == "skipped").count(),
        1
    );
    assert_eq!(
        rows.iter().filter(|row| row["status"] == "dropped").count(),
        1
    );
    let manifest_text = fs::read_to_string(dir.join("import_manifest.jsonl")).unwrap();
    for needle in [
        PASSWORD,
        USERNAME,
        "mira@example.org",
        "Synthetic IMAP",
        "رسالة اختبار",
        "friend@example.net",
    ] {
        assert!(!manifest_text.contains(needle));
    }
    assert_eq!(only_source_dirs(&workspace), vec!["src_imap_0001"]);

    let commands = command_lines(&command_log);
    assert_read_only_commands(&commands);
    assert!(commands.contains(&"EXAMINE \"Sent Items\"".to_string()));
    assert!(
        commands
            .iter()
            .any(|command| command.contains("BODY.PEEK[]"))
    );
    assert!(
        commands
            .iter()
            .any(|command| command.contains("BODY.PEEK[HEADER.FIELDS (FROM)]"))
    );
    assert!(!commands.contains(&"EXAMINE \"Archive\"".to_string()));
    for secret in [PASSWORD, USERNAME, RAW_ONE, RAW_TWO] {
        assert!(!fs::read_to_string(&command_log).unwrap().contains(secret));
    }
}

#[test]
fn credential_store_failure_prevents_profile_and_eml_replacement() {
    let harness = Harness::new("credential-failure");
    let workspace = create_temp_workspace(&harness.root);
    let source = added_source(add_source(
        &workspace,
        "2026-12-16T10:00:00Z",
        PROVIDER_IMAP,
        "Mira Gmail",
    ));
    let (scenario_path, command_log) = write_scenario(
        &harness,
        "cred-save-fail",
        PASSWORD,
        None,
        default_folders(),
    );
    let store = ScriptedStore::failing_save();
    let error = expect_import_error(import_source_with_credentials(
        &workspace,
        &imap_registry(&scenario_path),
        &store,
        "2026-12-16T10:05:00Z",
        &source.source_id,
        &add_options(PASSWORD),
        &["Sent Items".to_string()],
    ));
    assert_eq!(error.0, SourceErrorCode::CredentialStoreFailed);
    for text in [&error.1, &error.2, &error.3] {
        assert!(!text.is_empty());
        assert!(!text.contains(PASSWORD));
        assert!(!text.contains(USERNAME));
    }
    assert!(
        command_lines(&command_log).is_empty(),
        "adapter must not connect when credential storage fails"
    );
    assert!(
        !profile_path(&workspace, "src_imap_0001").exists(),
        "new profile must be rolled back when credential storage fails"
    );
    assert!(only_source_dirs(&workspace).is_empty());
    let view = sources_view(&workspace);
    assert_eq!(view.sources.len(), 1);
    assert_eq!(view.sources[0].status, SourceStatus::Registered);
    assert!(view.sources[0].import_counts.is_none());
    assert_eq!(view.sources[0].credentials_saved, Some(false));

    // Profile write failure also stops before credential/adapter work.
    let blocker = workspace.join("data").join("private").join("sources");
    let _ = fs::remove_dir_all(&blocker);
    fs::create_dir_all(blocker.parent().unwrap()).unwrap();
    fs::write(&blocker, b"not a directory").unwrap();
    let store2 = InMemoryCredentialStore::new();
    let error2 = expect_import_error(import_source_with_credentials(
        &workspace,
        &imap_registry(&scenario_path),
        &store2,
        "2026-12-16T10:06:00Z",
        &source.source_id,
        &add_options(PASSWORD),
        &["Sent Items".to_string()],
    ));
    assert_eq!(error2.0, SourceErrorCode::ProfileWriteFailed);
    for text in [&error2.1, &error2.2, &error2.3] {
        assert!(!text.contains(PASSWORD));
    }
    assert_eq!(
        store2
            .load(&source_credential_target("src_imap_0001"))
            .expect("load"),
        None
    );
    assert!(only_source_dirs(&workspace).is_empty());
}

#[test]
fn reimport_reuses_stored_profile_and_credentials_and_replaces_atomically() {
    let harness = Harness::new("reimport-reuse");
    let workspace = create_temp_workspace(&harness.root);
    let (source_id, first_result, _first_scenario, _first_log, store) =
        seed_import(&harness, &workspace, "reuse-initial", PASSWORD);
    assert_eq!(first_result.imported, 2);
    let profile_before = fs::read(profile_path(&workspace, &source_id)).unwrap();
    let eml_before = read_tree_bytes(&eml_dir(&workspace, &source_id));
    let store_before = fs::read(workspace.join(SOURCES_REL_PATH)).unwrap();

    // Re-import preview with only the sourceId reuses stored profile/credential.
    let (preview_scenario, preview_log) =
        write_scenario(&harness, "reuse-preview", PASSWORD, None, default_folders());
    let preview_store = ScriptedStore::wrapping(store);
    let preview = ready_preview(preview_source_with_credentials(
        &workspace,
        &imap_registry(&preview_scenario),
        &preview_store,
        PROVIDER_IMAP,
        &reimport_options(&source_id, None),
    ));
    assert_eq!(preview.candidate_folder_count, 1);
    assert_eq!(preview.candidate_message_count, 3);
    assert_eq!(
        fs::read(profile_path(&workspace, &source_id)).unwrap(),
        profile_before
    );
    assert_eq!(
        read_tree_bytes(&eml_dir(&workspace, &source_id)),
        eml_before,
        "preview must not touch existing eml files"
    );
    assert_eq!(
        fs::read(workspace.join(SOURCES_REL_PATH)).unwrap(),
        store_before
    );
    assert_read_only_commands(&command_lines(&preview_log));
    assert_eq!(
        preview_store
            .load(&source_credential_target(&source_id))
            .expect("load"),
        Some(PASSWORD.to_string())
    );

    // Re-import import reuses stored credentials/profile and replaces the set.
    set_addresses(&workspace, &["mira@example.com"]);
    let (reuse_scenario, reuse_log) =
        write_scenario(&harness, "reuse-import", PASSWORD, None, default_folders());
    let (result, view) = imported(reimport_source_with_credentials(
        &workspace,
        &imap_registry(&reuse_scenario),
        &preview_store,
        "2026-12-16T11:00:00Z",
        &source_id,
        "Mira Gmail Refreshed",
        &reimport_options(&source_id, None),
        &["Sent Items".to_string()],
    ));
    assert_eq!(result.source_id, source_id);
    assert_eq!(result.imported, 1);
    assert_eq!(result.skipped, 2);
    assert_eq!(result.dropped, 1);
    assert_eq!(result.skip_reasons.get("from_mismatch"), Some(&2));
    assert_eq!(result.drop_reasons.get("no_body"), Some(&1));
    assert_eq!(view.len(), 1);
    let updated = &view[0];
    assert_eq!(updated.source_id, source_id);
    assert_eq!(updated.label, "Mira Gmail Refreshed");
    assert_eq!(updated.created_at, "2026-12-16T10:00:00Z");
    assert_eq!(updated.status, SourceStatus::Imported);
    assert_eq!(updated.credentials_saved, Some(true));
    let counts = updated.import_counts.as_ref().unwrap();
    assert_eq!((counts.imported, counts.skipped, counts.dropped), (1, 2, 1));
    assert_eq!(
        updated.last_imported_at.as_deref(),
        Some("2026-12-16T11:00:00Z")
    );
    let mut eml_names: Vec<String> = fs::read_dir(eml_dir(&workspace, &source_id))
        .unwrap()
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    eml_names.sort();
    assert_eq!(
        eml_names,
        vec![
            "import_manifest.jsonl".to_string(),
            "msg-0001.eml".to_string()
        ],
        "stale msg-0002.eml must not survive re-import"
    );
    let rows = read_manifest(&eml_dir(&workspace, &source_id).join("import_manifest.jsonl"));
    assert_eq!(rows.len(), 4);
    assert!(rows.iter().all(|row| row["source_id"] == source_id));
    assert_eq!(
        fs::read(profile_path(&workspace, &source_id)).unwrap(),
        profile_before
    );
    assert_eq!(only_source_dirs(&workspace), vec![source_id.clone()]);
    assert_read_only_commands(&command_lines(&reuse_log));
    let profile_text = fs::read_to_string(profile_path(&workspace, &source_id)).unwrap();
    assert!(!profile_text.contains(PASSWORD));
    let store_text = fs::read_to_string(workspace.join(SOURCES_REL_PATH)).unwrap();
    assert!(!store_text.contains(PASSWORD));
}

#[test]
fn reimport_can_update_password_only_after_confirmed_import() {
    let harness = Harness::new("reimport-password");
    let workspace = create_temp_workspace(&harness.root);
    let (source_id, _result, _scenario, _log, store) =
        seed_import(&harness, &workspace, "pw-initial", PASSWORD);

    let (new_scenario, new_log) = write_scenario(
        &harness,
        "pw-updated",
        UPDATED_PASSWORD,
        None,
        default_folders(),
    );
    let registry = imap_registry(&new_scenario);

    // Preview with the updated password is transient and stores nothing.
    let preview = ready_preview(preview_source_with_credentials(
        &workspace,
        &registry,
        &store,
        PROVIDER_IMAP,
        &reimport_options(&source_id, Some(UPDATED_PASSWORD)),
    ));
    assert_eq!(preview.candidate_message_count, 3);
    assert_eq!(
        store
            .load(&source_credential_target(&source_id))
            .expect("load"),
        Some(PASSWORD.to_string()),
        "preview must not persist an updated password"
    );

    let (result, view) = imported(reimport_source_with_credentials(
        &workspace,
        &registry,
        &store,
        "2026-12-16T11:15:00Z",
        &source_id,
        "Mira Gmail",
        &reimport_options(&source_id, Some(UPDATED_PASSWORD)),
        &["Sent Items".to_string()],
    ));
    assert_eq!(result.source_id, source_id);
    assert_eq!(result.imported, 2);
    assert_eq!(
        store
            .load(&source_credential_target(&source_id))
            .expect("load"),
        Some(UPDATED_PASSWORD.to_string()),
        "confirmed import saves the updated credential before conversion"
    );
    assert_eq!(view.len(), 1);
    assert_eq!(view[0].credentials_saved, Some(true));
    let outcome_json = serde_json::to_string(&view).unwrap();
    for secret in [PASSWORD, UPDATED_PASSWORD, USERNAME, "imap.gmail.com"] {
        assert!(!outcome_json.contains(secret));
    }
    let store_text = fs::read_to_string(workspace.join(SOURCES_REL_PATH)).unwrap();
    assert!(!store_text.contains(UPDATED_PASSWORD));
    assert!(!store_text.contains(PASSWORD));
    let profile_text = fs::read_to_string(profile_path(&workspace, &source_id)).unwrap();
    assert!(!profile_text.contains(UPDATED_PASSWORD));
    assert_read_only_commands(&command_lines(&new_log));
}

#[test]
fn reimport_failures_preserve_previous_import_and_handle_missing_or_rejected_credentials() {
    let harness = Harness::new("reimport-failures");
    let workspace = create_temp_workspace(&harness.root);
    let (source_id, _result, _scenario, _log, store) =
        seed_import(&harness, &workspace, "fail-initial", PASSWORD);
    let dir = eml_dir(&workspace, &source_id);
    let previous_files = read_tree_bytes(&dir);
    let previous_store = fs::read(workspace.join(SOURCES_REL_PATH)).unwrap();
    let previous_profile = fs::read(profile_path(&workspace, &source_id)).unwrap();
    let previous_view = sources_view_with_credentials(&workspace, &store)
        .sources
        .into_iter()
        .find(|source| source.source_id == source_id)
        .unwrap();

    // Rejected/expired credential: auth_failed preview/import keep old mail.
    let (auth_scenario, auth_log) = write_scenario(
        &harness,
        "fail-auth",
        PASSWORD,
        Some(serde_json::json!({"login": "auth_failed"})),
        default_folders(),
    );
    let auth_error = expect_preview_error(preview_source_with_credentials(
        &workspace,
        &imap_registry(&auth_scenario),
        &store,
        PROVIDER_IMAP,
        &reimport_options(&source_id, None),
    ));
    assert_eq!(auth_error.0, SourceErrorCode::AuthFailed);
    let auth_import = expect_import_error(reimport_source_with_credentials(
        &workspace,
        &imap_registry(&auth_scenario),
        &store,
        "2026-12-16T11:30:00Z",
        &source_id,
        "Should Not Apply",
        &reimport_options(&source_id, None),
        &["Sent Items".to_string()],
    ));
    assert_eq!(auth_import.0, SourceErrorCode::AuthFailed);
    for text in [&auth_import.1, &auth_import.2, &auth_import.3] {
        assert!(!text.contains(PASSWORD));
        assert!(!text.contains("Should Not Apply"));
    }
    assert_eq!(
        command_lines(&auth_log).last().map(String::as_str),
        Some("LOGOUT")
    );

    // Network failure during fetch also preserves previous files.
    let (net_scenario, _net_log) = write_scenario(
        &harness,
        "fail-network",
        PASSWORD,
        Some(serde_json::json!({"fetch": "network_timeout"})),
        default_folders(),
    );
    let net_import = expect_import_error(reimport_source_with_credentials(
        &workspace,
        &imap_registry(&net_scenario),
        &store,
        "2026-12-16T11:31:00Z",
        &source_id,
        "Should Not Apply",
        &reimport_options(&source_id, None),
        &["Sent Items".to_string()],
    ));
    assert_eq!(net_import.0, SourceErrorCode::NetworkTimeout);
    for text in [&net_import.1, &net_import.2, &net_import.3] {
        assert!(!text.contains(PASSWORD));
    }

    assert_eq!(read_tree_bytes(&dir), previous_files);
    assert_eq!(
        fs::read(workspace.join(SOURCES_REL_PATH)).unwrap(),
        previous_store
    );
    assert_eq!(
        fs::read(profile_path(&workspace, &source_id)).unwrap(),
        previous_profile
    );
    assert_eq!(only_source_dirs(&workspace), vec![source_id.clone()]);
    assert_eq!(
        store
            .load(&source_credential_target(&source_id))
            .expect("load"),
        Some(PASSWORD.to_string()),
        "failed re-import must keep stored credential"
    );
    assert_eq!(
        sources_view_with_credentials(&workspace, &store)
            .sources
            .into_iter()
            .find(|source| source.source_id == source_id)
            .unwrap(),
        previous_view
    );

    // Missing credentials prompt for password update without touching files.
    let empty_store = InMemoryCredentialStore::new();
    let missing_preview = expect_preview_error(preview_source_with_credentials(
        &workspace,
        &imap_registry(&auth_scenario),
        &empty_store,
        PROVIDER_IMAP,
        &reimport_options(&source_id, None),
    ));
    assert_eq!(missing_preview.0, SourceErrorCode::MissingCredentials);
    let missing_import = expect_import_error(reimport_source_with_credentials(
        &workspace,
        &imap_registry(&auth_scenario),
        &empty_store,
        "2026-12-16T11:32:00Z",
        &source_id,
        "Should Not Apply",
        &reimport_options(&source_id, None),
        &["Sent Items".to_string()],
    ));
    assert_eq!(missing_import.0, SourceErrorCode::MissingCredentials);
    for text in [&missing_import.1, &missing_import.2, &missing_import.3] {
        assert!(!text.contains(PASSWORD));
    }
    assert_eq!(read_tree_bytes(&dir), previous_files);
    assert_eq!(
        fs::read(workspace.join(SOURCES_REL_PATH)).unwrap(),
        previous_store
    );

    // Password-updated retry succeeds with the same source id.
    let (retry_scenario, _retry_log) = write_scenario(
        &harness,
        "fail-retry",
        UPDATED_PASSWORD,
        None,
        default_folders(),
    );
    let (result, view) = imported(reimport_source_with_credentials(
        &workspace,
        &imap_registry(&retry_scenario),
        &empty_store,
        "2026-12-16T11:35:00Z",
        &source_id,
        "Mira Gmail",
        &reimport_options(&source_id, Some(UPDATED_PASSWORD)),
        &["Sent Items".to_string()],
    ));
    assert_eq!(result.source_id, source_id);
    assert_eq!(result.imported, 2);
    assert_eq!(view[0].credentials_saved, Some(true));
    assert_eq!(
        empty_store
            .load(&source_credential_target(&source_id))
            .expect("load"),
        Some(UPDATED_PASSWORD.to_string())
    );

    // Missing profile is reported safely and leaves existing mail intact.
    let profile_file = profile_path(&workspace, &source_id);
    fs::remove_file(&profile_file).unwrap();
    let profile_error = expect_preview_error(preview_source_with_credentials(
        &workspace,
        &imap_registry(&retry_scenario),
        &empty_store,
        PROVIDER_IMAP,
        &reimport_options(&source_id, None),
    ));
    assert_eq!(profile_error.0, SourceErrorCode::ProfileMissing);
    for text in [&profile_error.1, &profile_error.2, &profile_error.3] {
        assert!(!text.contains(UPDATED_PASSWORD));
    }
    assert!(only_source_dirs(&workspace) == vec![source_id.clone()]);
}

#[test]
fn forget_credentials_is_idempotent_keeps_source_and_eml_and_allows_reimport_reauth() {
    let harness = Harness::new("forget");
    let workspace = create_temp_workspace(&harness.root);
    let (source_id, _result, _scenario, _log, store) =
        seed_import(&harness, &workspace, "forget-initial", PASSWORD);
    let dir = eml_dir(&workspace, &source_id);
    let previous_files = read_tree_bytes(&dir);
    let previous_store = fs::read(workspace.join(SOURCES_REL_PATH)).unwrap();
    let previous_profile = fs::read(profile_path(&workspace, &source_id)).unwrap();

    let before = sources_view_with_credentials(&workspace, &store);
    assert_eq!(before.sources.len(), 1);
    assert_eq!(before.sources[0].credentials_saved, Some(true));
    assert!(credentials_status(source_credentials_status(
        &workspace, &store, &source_id,
    )));

    let (forgotten_id, view) = forgotten(forget_source_credentials(&workspace, &store, &source_id));
    assert_eq!(forgotten_id, source_id);
    assert_eq!(view.len(), 1);
    let after = &view[0];
    assert_eq!(after.source_id, source_id);
    assert_eq!(after.status, SourceStatus::Imported);
    assert_eq!(after.import_counts, before.sources[0].import_counts);
    assert_eq!(after.last_imported_at, before.sources[0].last_imported_at);
    assert_eq!(after.eml_directory, before.sources[0].eml_directory);
    assert_eq!(after.manifest_path, before.sources[0].manifest_path);
    assert_eq!(after.label, before.sources[0].label);
    assert_eq!(after.credentials_saved, Some(false));
    assert_eq!(
        store
            .load(&source_credential_target(&source_id))
            .expect("load"),
        None
    );
    assert!(!credentials_status(source_credentials_status(
        &workspace, &store, &source_id,
    )));
    assert_eq!(read_tree_bytes(&dir), previous_files);
    assert_eq!(
        fs::read(workspace.join(SOURCES_REL_PATH)).unwrap(),
        previous_store
    );
    assert_eq!(
        fs::read(profile_path(&workspace, &source_id)).unwrap(),
        previous_profile,
        "Forget credentials keeps the Private Zone profile for re-auth"
    );

    // Calling Forget credentials again is harmless/idempotent.
    let (forgotten_again, view_again) =
        forgotten(forget_source_credentials(&workspace, &store, &source_id));
    assert_eq!(forgotten_again, source_id);
    assert_eq!(view_again[0].credentials_saved, Some(false));
    assert_eq!(read_tree_bytes(&dir), previous_files);
    assert_eq!(
        fs::read(workspace.join(SOURCES_REL_PATH)).unwrap(),
        previous_store
    );

    // Import again after forgetting prompts for the password, then succeeds.
    let (scenario_path, _log) =
        write_scenario(&harness, "forget-reauth", PASSWORD, None, default_folders());
    let registry = imap_registry(&scenario_path);
    let missing = expect_preview_error(preview_source_with_credentials(
        &workspace,
        &registry,
        &store,
        PROVIDER_IMAP,
        &reimport_options(&source_id, None),
    ));
    assert_eq!(missing.0, SourceErrorCode::MissingCredentials);
    let (result, reimported_view) = imported(reimport_source_with_credentials(
        &workspace,
        &registry,
        &store,
        "2026-12-16T12:00:00Z",
        &source_id,
        "Mira Gmail Re-authed",
        &reimport_options(&source_id, Some(PASSWORD)),
        &["Sent Items".to_string()],
    ));
    assert_eq!(result.source_id, source_id);
    assert_eq!(reimported_view[0].credentials_saved, Some(true));
    assert_eq!(
        store
            .load(&source_credential_target(&source_id))
            .expect("load"),
        Some(PASSWORD.to_string())
    );

    // Credential-store delete failure is reported safely without touching files.
    let files_after_reauth = read_tree_bytes(&dir);
    let store_after_reauth = fs::read(workspace.join(SOURCES_REL_PATH)).unwrap();
    let failing_delete = ScriptedStore::failing_delete(
        InMemoryCredentialStore::with_source_secret(&source_id, PASSWORD),
    );
    let error = expect_forget_error(forget_source_credentials(
        &workspace,
        &failing_delete,
        &source_id,
    ));
    assert_eq!(error.0, SourceErrorCode::CredentialStoreFailed);
    for text in [&error.1, &error.2, &error.3] {
        assert!(!text.contains(PASSWORD));
    }
    assert_eq!(read_tree_bytes(&dir), files_after_reauth);
    assert_eq!(
        fs::read(workspace.join(SOURCES_REL_PATH)).unwrap(),
        store_after_reauth
    );
    assert_eq!(only_source_dirs(&workspace), vec![source_id.clone()]);

    // Local Sources and unknown Sources have safe forget/status errors.
    let local = added_source(add_source(
        &workspace,
        "2026-12-16T12:05:00Z",
        PROVIDER_OUTLOOK_PST,
        "Local Outlook",
    ));
    let local_error = expect_forget_error(forget_source_credentials(
        &workspace,
        &store,
        &local.source_id,
    ));
    assert_eq!(local_error.0, SourceErrorCode::NotNetworkSource);
    let local_status = source_credentials_status(&workspace, &store, &local.source_id);
    assert!(matches!(
        local_status,
        SourceCredentialsStatusOutcome::Error {
            code: SourceErrorCode::NotNetworkSource,
            ..
        }
    ));
    let unknown_error = expect_forget_error(forget_source_credentials(
        &workspace,
        &store,
        "src_imap_9999",
    ));
    assert_eq!(unknown_error.0, SourceErrorCode::UnknownSource);
    let unknown_status = source_credentials_status(&workspace, &store, "src_imap_9999");
    assert!(matches!(
        unknown_status,
        SourceCredentialsStatusOutcome::Error {
            code: SourceErrorCode::UnknownSource,
            ..
        }
    ));
}
