//! Workflow-seam contract tests for the Microsoft 365 / Outlook.com
//! (read-only) Network Source (ticket 09).
//!
//! These tests run the real bundled CPython interpreter plus the real
//! `scripts/graph_adapter.py` against a deterministic scripted fake HTTP
//! transport and an injected in-memory credential store. No socket, DNS
//! lookup, live Microsoft account, or real mailbox is ever touched.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use email_style_agent_lib::credential_store::{
    CredentialError, CredentialStore, InMemoryCredentialStore, source_credential_target,
};
use email_style_agent_lib::pipeline::{PipelineMode, PipelinePaths, resolve_pipeline_root};
use email_style_agent_lib::source_profiles::{GraphConnectionProfile, save_graph_profile};
use email_style_agent_lib::sources::{
    AddSourceOutcome, ForgetCredentialsOutcome, GraphDeviceCodeInfo, GraphSignInCancelOutcome,
    GraphSignInPollOutcome, GraphSignInStartOutcome, GraphSourceAdapter, PROVIDER_MICROSOFT_GRAPH,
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

const CLIENT_ID: &str = "11111111-2222-3333-4444-555555555555";
const DEVICE_CODE: &str = "synthetic-device-code-secret-7f2a";
const ACCESS_TOKEN: &str = "synthetic-graph-access-token-9a1b";
const REFRESH_TOKEN: &str = "synthetic-graph-refresh-token-4c7d";
const NEW_ACCESS_TOKEN: &str = "synthetic-refreshed-access-token-2e5f";
const NEW_REFRESH_TOKEN: &str = "synthetic-rotated-refresh-token-8b3c";
const ACCOUNT: &str = "mira@example.com";
const USER_CODE: &str = "ABCD-EFGH";
const VERIFICATION_URI: &str = "https://microsoft.com/devicelogin";

const RAW_ONE: &str = "From: Mira Hanna <mira@example.com>\r\nTo: Friend One <friend@example.net>\r\nSubject: Synthetic Graph sent one\r\nMessage-ID: <graph-one@example.com>\r\nDate: Wed, 16 Dec 2026 09:00:00 +0000\r\nContent-Type: text/plain; charset=utf-8\r\n\r\nرسالة اختبار عربية للـ Microsoft Graph.\r\n";
const RAW_TWO: &str = "From: Mira <mira.ar@example.org>\r\nTo: Friend Two <friend2@example.net>\r\nSubject: Synthetic Graph sent two\r\nMessage-ID: <graph-two@example.org>\r\nDate: Wed, 16 Dec 2026 09:05:00 +0000\r\nContent-Type: text/plain; charset=utf-8\r\n\r\nSecond synthetic Graph sent message.\r\n";

static COUNTER: AtomicU64 = AtomicU64::new(0);

struct Harness {
    root: PathBuf,
}

impl Harness {
    fn new(label: &str) -> Self {
        let root = std::env::temp_dir()
            .join("email-style-agent-graph-tests")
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

fn sample_messages(throttle_first: bool) -> Vec<serde_json::Value> {
    let first_throttle = if throttle_first {
        serde_json::json!([429, 503])
    } else {
        serde_json::json!([])
    };
    vec![
        serde_json::json!({
            "id": "graph-msg-1",
            "from": "Mira Hanna <mira@example.com>",
            "throttle": first_throttle,
            "raw": RAW_ONE,
        }),
        serde_json::json!({
            "id": "graph-msg-2",
            "from": "Friend <friend@example.net>",
            "raw": "From: Friend <friend@example.net>\r\nSubject: Foreign\r\n\r\nNot mine.\r\n",
        }),
        serde_json::json!({
            "id": "graph-msg-3",
            "from": "Mira Hanna <mira@example.com>",
            "raw": "From: Mira Hanna <mira@example.com>\r\nSubject: No body\r\n\r\n",
        }),
        serde_json::json!({
            "id": "graph-msg-4",
            "from": "Mira <mira.ar@example.org>",
            "fetchStatus": 404,
            "raw": "",
        }),
        serde_json::json!({
            "id": "graph-msg-5",
            "from": "Mira <mira.ar@example.org>",
            "raw": RAW_TWO,
        }),
    ]
}

fn decomposed_pages(throttle_first: bool) -> serde_json::Value {
    let messages = sample_messages(throttle_first);
    serde_json::json!([messages[..3], messages[3..]])
}

fn base_scenario() -> serde_json::Value {
    serde_json::json!({
        "clientId": CLIENT_ID,
        "deviceCode": DEVICE_CODE,
        "userCode": USER_CODE,
        "verificationUri": VERIFICATION_URI,
        "expiresIn": 900,
        "interval": 5,
        "accessToken": ACCESS_TOKEN,
        "refreshToken": REFRESH_TOKEN,
        "account": ACCOUNT,
        "pollResults": ["approved"],
        "pages": decomposed_pages(false),
    })
}

fn scenario_with_overrides(overrides: serde_json::Value) -> serde_json::Value {
    let mut value = base_scenario();
    if let (Some(target), Some(source)) = (value.as_object_mut(), overrides.as_object()) {
        for (key, item) in source {
            target.insert(key.clone(), item.clone());
        }
    }
    value
}

fn write_scenario(harness: &Harness, name: &str, value: serde_json::Value) -> (PathBuf, PathBuf) {
    let command_log = harness.root.join(format!("{name}-commands.log"));
    let scenario_path = harness.root.join(format!("{name}-scenario.json"));
    let mut value = value;
    value["commandLog"] = serde_json::Value::String(command_log.to_string_lossy().into_owned());
    fs::write(
        &scenario_path,
        serde_json::to_string_pretty(&value).expect("serialize scenario"),
    )
    .expect("write scenario");
    (scenario_path, command_log)
}

fn graph_rig(scenario_path: &Path) -> (GraphSourceAdapter, SourceAdapterRegistry) {
    let auth = email_style_agent_lib::sources::GraphAuthState::new();
    let adapter = GraphSourceAdapter::with_test_transport_and_auth(
        repo_pipeline_paths(),
        scenario_path.to_path_buf(),
        auth.clone(),
    );
    let registry = SourceAdapterRegistry::new().register(Box::new(
        GraphSourceAdapter::with_test_transport_and_auth(
            repo_pipeline_paths(),
            scenario_path.to_path_buf(),
            auth,
        ),
    ));
    (adapter, registry)
}

fn graph_registry_with_auth(
    scenario_path: &Path,
    auth: email_style_agent_lib::sources::GraphAuthState,
) -> SourceAdapterRegistry {
    SourceAdapterRegistry::new().register(Box::new(
        GraphSourceAdapter::with_test_transport_and_auth(
            repo_pipeline_paths(),
            scenario_path.to_path_buf(),
            auth,
        ),
    ))
}

fn started(outcome: GraphSignInStartOutcome) -> GraphDeviceCodeInfo {
    match outcome {
        GraphSignInStartOutcome::Started { sign_in } => sign_in,
        other => panic!("expected Started, got: {other:?}"),
    }
}

fn expect_start_error(
    outcome: GraphSignInStartOutcome,
) -> (SourceErrorCode, String, String, String) {
    match outcome {
        GraphSignInStartOutcome::Error {
            code,
            title,
            message,
            hint,
        } => (code, title, message, hint),
        other => panic!("expected start Error, got: {other:?}"),
    }
}

fn approved_poll(outcome: GraphSignInPollOutcome) -> String {
    match outcome {
        GraphSignInPollOutcome::Approved { sign_in_id } => sign_in_id,
        other => panic!("expected Approved, got: {other:?}"),
    }
}

fn pending_poll(outcome: GraphSignInPollOutcome) -> (String, u64) {
    match outcome {
        GraphSignInPollOutcome::Pending {
            sign_in_id,
            interval_seconds,
        } => (sign_in_id, interval_seconds),
        other => panic!("expected Pending, got: {other:?}"),
    }
}

fn expect_poll_error(outcome: GraphSignInPollOutcome) -> (SourceErrorCode, String, String, String) {
    match outcome {
        GraphSignInPollOutcome::Error {
            code,
            title,
            message,
            hint,
        } => (code, title, message, hint),
        other => panic!("expected poll Error, got: {other:?}"),
    }
}

fn approve(adapter: &GraphSourceAdapter, workspace: &Path) -> String {
    let sign_in = started(adapter.start_sign_in(workspace, CLIENT_ID));
    assert_eq!(sign_in.user_code, USER_CODE);
    assert_eq!(sign_in.verification_url, VERIFICATION_URI);
    assert_eq!(
        approved_poll(adapter.poll_sign_in(workspace, &sign_in.sign_in_id)),
        sign_in.sign_in_id
    );
    sign_in.sign_in_id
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

fn command_lines(command_log: &Path) -> Vec<String> {
    fs::read_to_string(command_log)
        .unwrap_or_default()
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_string)
        .collect()
}

fn graph_options(client_id: &str, sign_in_id: &str) -> SourceOptions {
    SourceOptions::new()
        .with("clientId", client_id)
        .with("signInId", sign_in_id)
}

fn reimport_options(source_id: &str) -> SourceOptions {
    SourceOptions::new().with("sourceId", source_id)
}

fn forget_outcome_error(
    outcome: ForgetCredentialsOutcome,
) -> (SourceErrorCode, String, String, String) {
    expect_forget_error(outcome)
}

struct ScriptedStore {
    inner: InMemoryCredentialStore,
    fail_save: bool,
    fail_delete: bool,
}

impl ScriptedStore {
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
fn catalog_enables_graph_in_order_with_graph_prefix_and_add_source_schema_v1() {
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
            "thunderbird",
            "imap",
            PROVIDER_MICROSOFT_GRAPH
        ]
    );
    let graph = catalog
        .iter()
        .find(|item| item.id == PROVIDER_MICROSOFT_GRAPH)
        .expect("graph catalog entry");
    assert!(graph.available);
    assert!(graph.availability_note.is_none());
    assert!(graph.network);
    assert_eq!(graph.label, "Microsoft 365 / Outlook.com (read-only)");
    let outlook = catalog
        .iter()
        .find(|item| item.id == PROVIDER_OUTLOOK_PST)
        .expect("outlook catalog entry");
    assert!(!outlook.network);
    let imap = catalog
        .iter()
        .find(|item| item.id == "imap")
        .expect("imap catalog entry");
    assert!(imap.network);
    let descriptor = source_type_catalog()
        .iter()
        .find(|item| item.id == PROVIDER_MICROSOFT_GRAPH)
        .expect("graph descriptor");
    assert_eq!(descriptor.prefix, "graph");
    assert!(descriptor.network);
    assert!(
        !source_type_catalog()
            .iter()
            .find(|item| item.id == PROVIDER_OUTLOOK_PST)
            .expect("outlook descriptor")
            .network
    );
    assert_eq!(
        source_credential_target("src_graph_0001"),
        "email-style-agent/source/src_graph_0001"
    );

    let options_debug = format!("{:?}", graph_options(CLIENT_ID, "graph-1"));
    assert!(!options_debug.contains(CLIENT_ID));
    assert!(options_debug.contains("***"));
    let token_options = SourceOptions::new()
        .with("accessToken", ACCESS_TOKEN)
        .with("refreshToken", REFRESH_TOKEN)
        .with("password", "synthetic-password");
    let debug = format!("{token_options:?}");
    for secret in [ACCESS_TOKEN, REFRESH_TOKEN, "synthetic-password"] {
        assert!(!debug.contains(secret));
    }

    let harness = Harness::new("catalog");
    let workspace = create_temp_workspace(&harness.root);
    let first = added_source(add_source(
        &workspace,
        "2026-12-16T10:00:00Z",
        PROVIDER_MICROSOFT_GRAPH,
        "  Mira Graph  ",
    ));
    assert_eq!(first.source_id, "src_graph_0001");
    assert_eq!(first.source_type, PROVIDER_MICROSOFT_GRAPH);
    assert_eq!(first.type_label, "Microsoft 365 / Outlook.com (read-only)");
    assert_eq!(first.label, "Mira Graph");
    assert_eq!(first.status, SourceStatus::Registered);
    assert_eq!(first.credentials_saved, Some(false));
    let second = added_source(add_source(
        &workspace,
        "2026-12-16T10:01:00Z",
        PROVIDER_MICROSOFT_GRAPH,
        "Second Graph",
    ));
    assert_eq!(second.source_id, "src_graph_0002");

    let store_text = fs::read_to_string(workspace.join(SOURCES_REL_PATH)).unwrap();
    let raw: serde_json::Value = serde_json::from_str(&store_text).unwrap();
    assert_eq!(raw["schema"], 1);
    assert_eq!(raw["sources"].as_array().unwrap().len(), 2);
    assert_eq!(raw["sources"][0]["source_id"], "src_graph_0001");
    assert_eq!(raw["sources"][0]["type"], PROVIDER_MICROSOFT_GRAPH);
    for sensitive in [
        CLIENT_ID,
        ACCOUNT,
        ACCESS_TOKEN,
        REFRESH_TOKEN,
        "credentialsSaved",
        "credentials_saved",
    ] {
        assert!(
            !store_text.contains(sensitive),
            "sources.json leaked {sensitive}"
        );
    }
    assert!(!profile_path(&workspace, "src_graph_0001").exists());
    assert!(!eml_dir(&workspace, "src_graph_0001").exists());

    let registry = SourceAdapterRegistry::with_builtin_adapters(repo_pipeline_paths());
    assert!(registry.adapter_for(PROVIDER_MICROSOFT_GRAPH).is_some());
    assert!(registry.adapter_for(PROVIDER_OUTLOOK_PST).is_some());

    // Invalid client ID input is rejected safely before any network call.
    let adapter = GraphSourceAdapter::new(repo_pipeline_paths());
    let error = expect_start_error(adapter.start_sign_in(&workspace, "not-a-guid"));
    assert_eq!(error.0, SourceErrorCode::InvalidSettings);
    for text in [&error.1, &error.2, &error.3] {
        assert!(!text.is_empty());
    }
}

#[test]
fn device_code_sign_in_polls_to_approval_and_cancel_drops_tokens_safely() {
    let harness = Harness::new("device-code");
    let workspace = create_temp_workspace(&harness.root);
    let state_file = harness.root.join("poll-state.json");
    let scenario = scenario_with_overrides(serde_json::json!({
        "pollResults": ["pending", "approved"],
        "stateFile": state_file.to_string_lossy(),
    }));
    let (scenario_path, command_log) = write_scenario(&harness, "device", scenario);
    let (adapter, _registry) = graph_rig(&scenario_path);

    let sign_in = started(adapter.start_sign_in(&workspace, CLIENT_ID));
    assert!(!sign_in.sign_in_id.is_empty());
    assert_eq!(sign_in.verification_url, VERIFICATION_URI);
    assert_eq!(sign_in.user_code, USER_CODE);
    assert_eq!(sign_in.expires_in_seconds, 900);
    assert_eq!(sign_in.interval_seconds, 5);
    let started_json = serde_json::to_string(&GraphSignInStartOutcome::Started {
        sign_in: sign_in.clone(),
    })
    .unwrap();
    for secret in [CLIENT_ID, DEVICE_CODE, ACCESS_TOKEN, REFRESH_TOKEN, ACCOUNT] {
        assert!(!started_json.contains(secret));
    }

    let (pending_id, interval) =
        pending_poll(adapter.poll_sign_in(&workspace, &sign_in.sign_in_id));
    assert_eq!(pending_id, sign_in.sign_in_id);
    assert_eq!(interval, 5);
    let approved = approved_poll(adapter.poll_sign_in(&workspace, &sign_in.sign_in_id));
    assert_eq!(approved, sign_in.sign_in_id);
    for outcome in [
        GraphSignInPollOutcome::Approved {
            sign_in_id: sign_in.sign_in_id.clone(),
        },
        GraphSignInPollOutcome::Pending {
            sign_in_id: sign_in.sign_in_id.clone(),
            interval_seconds: 5,
        },
    ] {
        let json = serde_json::to_string(&outcome).unwrap();
        for secret in [CLIENT_ID, DEVICE_CODE, ACCESS_TOKEN, REFRESH_TOKEN, ACCOUNT] {
            assert!(!json.contains(secret));
        }
    }

    let commands = command_lines(&command_log);
    assert!(commands.contains(
        &"POST https://login.microsoftonline.com/common/oauth2/v2.0/devicecode scope=offline_access Mail.Read User.Read"
            .to_string()
    ));
    assert_eq!(
        commands
            .iter()
            .filter(|line| line.as_str()
                == "POST https://login.microsoftonline.com/common/oauth2/v2.0/token grant_type=device_code")
            .count(),
        2
    );
    assert!(commands.contains(
        &"GET https://graph.microsoft.com/v1.0/me?$select=mail,userPrincipalName".to_string()
    ));
    let logged = commands.join("\n");
    for secret in [CLIENT_ID, DEVICE_CODE, ACCESS_TOKEN, REFRESH_TOKEN, ACCOUNT] {
        assert!(!logged.contains(secret), "command log leaked {secret}");
    }

    // Cancellation clears the pending session and later polls expire safely.
    let second = started(adapter.start_sign_in(&workspace, CLIENT_ID));
    match adapter.cancel_sign_in(&second.sign_in_id) {
        GraphSignInCancelOutcome::Cancelled { sign_in_id } => {
            assert_eq!(sign_in_id, second.sign_in_id)
        }
    }
    let expired = expect_poll_error(adapter.poll_sign_in(&workspace, &second.sign_in_id));
    assert_eq!(expired.0, SourceErrorCode::SignInExpired);
    for text in [&expired.1, &expired.2, &expired.3] {
        assert!(!text.contains(ACCESS_TOKEN));
        assert!(!text.contains(REFRESH_TOKEN));
    }
}

#[test]
fn device_code_errors_map_to_distinct_secret_free_admin_and_expiry_hints() {
    let harness = Harness::new("device-errors");
    let workspace = create_temp_workspace(&harness.root);
    for (item, expected, needle) in [
        ("expired", SourceErrorCode::SignInExpired, "code expired"),
        ("declined", SourceErrorCode::SignInDeclined, "declined"),
        (
            "invalid_client",
            SourceErrorCode::InvalidClient,
            "client ID",
        ),
        (
            "admin_consent_required",
            SourceErrorCode::AdminConsentRequired,
            "administrator",
        ),
        (
            "consent_required",
            SourceErrorCode::AdminConsentRequired,
            "administrator",
        ),
    ] {
        let scenario = scenario_with_overrides(serde_json::json!({"pollResults": [item]}));
        let (scenario_path, command_log) =
            write_scenario(&harness, &format!("error-{item}"), scenario);
        let (adapter, _registry) = graph_rig(&scenario_path);
        let sign_in = started(adapter.start_sign_in(&workspace, CLIENT_ID));
        let error = expect_poll_error(adapter.poll_sign_in(&workspace, &sign_in.sign_in_id));
        assert_eq!(error.0, expected, "{item}");
        assert!(!error.1.is_empty() && !error.2.is_empty() && !error.3.is_empty());
        let needle_lower = needle.to_lowercase();
        assert!(
            error.3.to_lowercase().contains(&needle_lower)
                || error.2.to_lowercase().contains(&needle_lower)
                || error.1.to_lowercase().contains(&needle_lower),
            "{item} presentation missing hint {needle}: {error:?}"
        );
        let rendered = format!("{:?}", (&error.1, &error.2, &error.3, &error.0,));
        for secret in [CLIENT_ID, DEVICE_CODE, ACCESS_TOKEN, REFRESH_TOKEN, ACCOUNT] {
            assert!(!rendered.contains(secret), "{item} leaked {secret}");
            assert!(!fs::read_to_string(&command_log).unwrap().contains(secret));
        }
        let next = expect_poll_error(adapter.poll_sign_in(&workspace, &sign_in.sign_in_id));
        assert_eq!(next.0, SourceErrorCode::SignInExpired);
    }

    let scenario =
        scenario_with_overrides(serde_json::json!({"deviceStartError": "invalid_client"}));
    let (scenario_path, _log) = write_scenario(&harness, "start-invalid", scenario);
    let (adapter, _registry) = graph_rig(&scenario_path);
    let error = expect_start_error(adapter.start_sign_in(&workspace, CLIENT_ID));
    assert_eq!(error.0, SourceErrorCode::InvalidClient);
    assert!(!error.2.contains(ACCESS_TOKEN));
}

#[test]
fn preview_pages_sentitems_counts_total_and_from_matches_and_stores_nothing() {
    let harness = Harness::new("preview");
    let workspace = create_temp_workspace(&harness.root);
    let (scenario_path, command_log) = write_scenario(&harness, "preview", base_scenario());
    let (adapter, registry) = graph_rig(&scenario_path);
    let store = InMemoryCredentialStore::new();
    let sign_in_id = approve(&adapter, &workspace);

    let preview = ready_preview(preview_source_with_credentials(
        &workspace,
        &registry,
        &store,
        PROVIDER_MICROSOFT_GRAPH,
        &graph_options(CLIENT_ID, &sign_in_id),
    ));
    assert_eq!(
        preview.pst_file_name,
        "Microsoft 365 / Outlook.com (read-only)"
    );
    assert_eq!(preview.configured_address_count, 2);
    assert_eq!(preview.candidate_folder_count, 1);
    assert_eq!(preview.candidate_message_count, 4);
    assert_eq!(preview.total_message_count, 5);
    assert_eq!(preview.from_match_message_count, 4);
    assert_eq!(preview.folders.len(), 1);
    assert_eq!(preview.folders[0].folder, "Sent Items");
    assert_eq!(preview.folders[0].total_messages, 5);
    assert_eq!(preview.folders[0].from_match_messages, 4);
    assert!(preview.folders[0].candidate);

    // Preview stores no Source, profile, credential, or .eml output.
    assert!(sources_view(&workspace).sources.is_empty());
    assert!(!workspace.join(SOURCES_REL_PATH).exists());
    assert!(!profile_path(&workspace, "src_graph_0001").exists());
    assert!(only_source_dirs(&workspace).is_empty());
    assert_eq!(
        store
            .load(&source_credential_target("src_graph_0001"))
            .expect("load"),
        None
    );

    let commands = command_lines(&command_log);
    let graph_lines: Vec<&String> = commands
        .iter()
        .filter(|line| line.contains("graph.microsoft.com"))
        .collect();
    let sent_items_lines: Vec<&&String> = graph_lines
        .iter()
        .filter(|line| line.contains("/me/mailFolders/sentitems/messages"))
        .collect();
    assert_eq!(sent_items_lines.len(), 2);
    assert!(
        graph_lines
            .iter()
            .any(|line| line.contains("/me?$select=mail,userPrincipalName"))
    );
    for line in &graph_lines {
        assert!(line.starts_with("GET "), "Graph must be GET-only: {line}");
        assert!(
            !line.contains("/$value"),
            "preview must not fetch MIME: {line}"
        );
        assert!(
            !line.contains("/mailFolders/sentitems/messages/graph-"),
            "preview must not use folder-scoped message routes: {line}"
        );
    }
    let graph_text = graph_lines
        .iter()
        .map(|line| line.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(graph_text.contains("/me/mailFolders/sentitems/messages?"));
    assert!(graph_text.contains("$select=id,from"));
    assert!(graph_text.contains("$skiptoken=page-2"));
    let logged = commands.join("\n");
    let preview_json = serde_json::to_string(&preview).unwrap();
    for secret in [
        CLIENT_ID,
        DEVICE_CODE,
        ACCESS_TOKEN,
        REFRESH_TOKEN,
        ACCOUNT,
        "mira.ar@example.org",
        "Synthetic Graph sent one",
        "Friend <friend@example.net>",
        AUTHORIZATION_MARKER,
    ] {
        assert!(!preview_json.contains(secret));
        assert!(!logged.contains(secret), "command log leaked {secret}");
    }
}

const AUTHORIZATION_MARKER: &str = "Authorization";

#[test]
fn confirmed_import_saves_private_profile_and_refresh_token_and_writes_get_only_eml_manifest() {
    let harness = Harness::new("import");
    let workspace = create_temp_workspace(&harness.root);
    let source = added_source(add_source(
        &workspace,
        "2026-12-16T10:00:00Z",
        PROVIDER_MICROSOFT_GRAPH,
        "Mira Graph",
    ));
    assert_eq!(source.source_id, "src_graph_0001");
    let scenario = scenario_with_overrides(serde_json::json!({
        "pages": decomposed_pages(true),
    }));
    let (scenario_path, command_log) = write_scenario(&harness, "import", scenario);
    let (adapter, registry) = graph_rig(&scenario_path);
    let store = InMemoryCredentialStore::new();
    let sign_in_id = approve(&adapter, &workspace);

    let (result, view) = imported(import_source_with_credentials(
        &workspace,
        &registry,
        &store,
        "2026-12-16T10:05:00Z",
        &source.source_id,
        &graph_options(CLIENT_ID, &sign_in_id),
        &["Sent Items".to_string()],
    ));
    assert_eq!(result.source_id, "src_graph_0001");
    assert_eq!(result.imported, 2);
    assert_eq!(result.skipped, 1);
    assert_eq!(result.dropped, 2);
    assert_eq!(result.skip_reasons.get("from_mismatch"), Some(&1));
    assert_eq!(result.drop_reasons.get("no_body"), Some(&1));
    assert_eq!(result.drop_reasons.get("message_unreadable"), Some(&1));
    assert_eq!(result.folders, vec!["Sent Items".to_string()]);
    assert_eq!(result.eml_directory, "data/private/eml/src_graph_0001");
    assert_eq!(
        result.manifest_path,
        "data/private/eml/src_graph_0001/import_manifest.jsonl"
    );
    assert_eq!(view.len(), 1);
    let updated = &view[0];
    assert_eq!(updated.source_id, "src_graph_0001");
    assert_eq!(updated.source_type, PROVIDER_MICROSOFT_GRAPH);
    assert_eq!(
        updated.type_label,
        "Microsoft 365 / Outlook.com (read-only)"
    );
    assert_eq!(updated.status, SourceStatus::Imported);
    assert_eq!(updated.credentials_saved, Some(true));
    assert_eq!(
        updated
            .import_counts
            .as_ref()
            .map(|c| (c.imported, c.skipped, c.dropped)),
        Some((2, 1, 2))
    );
    assert_eq!(
        updated.last_imported_at.as_deref(),
        Some("2026-12-16T10:05:00Z")
    );
    assert_eq!(
        updated.eml_directory.as_deref(),
        Some("data/private/eml/src_graph_0001")
    );

    // Output layout and raw MIME fidelity.
    let dir = eml_dir(&workspace, "src_graph_0001");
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
            "msg-0001.eml".to_string(),
            "msg-0002.eml".to_string(),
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
    assert_eq!(rows.len(), 5);
    for row in &rows {
        assert_eq!(row["source_id"], "src_graph_0001");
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
        2
    );

    // Private Zone profile has only client ID and account; credential is only
    // in the injected store under the per-Source target.
    let profile_file = profile_path(&workspace, "src_graph_0001");
    let profile_text = fs::read_to_string(&profile_file).unwrap();
    let profile_raw: serde_json::Value = serde_json::from_str(&profile_text).unwrap();
    assert_eq!(profile_raw["client_id"], CLIENT_ID);
    assert_eq!(profile_raw["account"], ACCOUNT);
    assert_eq!(profile_raw.as_object().unwrap().len(), 2);
    assert_eq!(
        store
            .load(&source_credential_target("src_graph_0001"))
            .unwrap()
            .as_deref(),
        Some(REFRESH_TOKEN)
    );
    assert_eq!(
        store
            .load(&source_credential_target("src_graph_0002"))
            .unwrap(),
        None
    );

    // Safe Zone, profile, outcomes, manifest, and logs never leak tokens,
    // account, client ID, addresses, or raw mail.
    let store_text = fs::read_to_string(workspace.join(SOURCES_REL_PATH)).unwrap();
    let raw_store: serde_json::Value = serde_json::from_str(&store_text).unwrap();
    assert_eq!(raw_store["schema"], 1);
    let manifest_text = fs::read_to_string(dir.join("import_manifest.jsonl")).unwrap();
    let outcome_json = serde_json::to_string(&(&SourceImportOutcome::Imported {
        result: result.clone(),
        view: sources_view_with_credentials(&workspace, &store),
    },))
    .unwrap();
    let commands = command_lines(&command_log);
    let logged = commands.join("\n");
    for needle in [
        CLIENT_ID,
        ACCOUNT,
        DEVICE_CODE,
        ACCESS_TOKEN,
        REFRESH_TOKEN,
        "mira@example.com",
        "mira.ar@example.org",
        "friend@example.net",
        "رسالة اختبار",
        "Not mine.",
        AUTHORIZATION_MARKER,
    ] {
        assert!(!store_text.contains(needle), "sources.json leaked {needle}");
        assert!(!profile_text.contains(needle) || needle == ACCOUNT || needle == CLIENT_ID);
        assert!(!manifest_text.contains(needle), "manifest leaked {needle}");
        assert!(!outcome_json.contains(needle), "outcome leaked {needle}");
        assert!(!logged.contains(needle), "command log leaked {needle}");
    }
    let graph_gets: Vec<&String> = commands
        .iter()
        .filter(|line| line.starts_with("GET https://graph.microsoft.com"))
        .collect();
    assert!(graph_gets.len() >= 4);
    for line in &graph_gets {
        assert!(line.starts_with("GET "));
    }
    assert!(commands.contains(
        &"GET https://graph.microsoft.com/v1.0/me/messages/graph-msg-1/$value".to_string()
    ));
    assert!(commands.contains(
        &"GET https://graph.microsoft.com/v1.0/me/messages/graph-msg-5/$value".to_string()
    ));
    assert!(!logged.contains("/mailFolders/sentitems/messages/graph-msg-1/$value"));
    assert!(!logged.contains("/me/messages/graph-msg-2/$value"));
    assert!(
        !commands
            .iter()
            .any(|line| line.starts_with("POST ") && line.contains("graph.microsoft.com"))
    );
    assert!(commands.iter().any(|line| line == "SLEEP 0.5"));
    assert!(commands.iter().any(|line| line == "SLEEP 1"));
    assert!(only_source_dirs(&workspace) == vec!["src_graph_0001".to_string()]);

    // The in-memory sign-in session is removed once the confirmed import has
    // saved its refresh token and succeeded.
    let after_import = expect_poll_error(adapter.poll_sign_in(&workspace, &sign_in_id));
    assert_eq!(after_import.0, SourceErrorCode::SignInExpired);
    assert_eq!(adapter.auth_state().session_count(), 0);
}

fn prepared_reimport_source(workspace: &Path) -> SourceView {
    let source = added_source(add_source(
        workspace,
        "2026-12-16T10:00:00Z",
        PROVIDER_MICROSOFT_GRAPH,
        "Mira Graph",
    ));
    save_graph_profile(
        workspace,
        &source.source_id,
        &GraphConnectionProfile {
            client_id: CLIENT_ID.to_string(),
            account: ACCOUNT.to_string(),
        },
    )
    .expect("save graph profile");
    source
}

#[test]
fn rotated_refresh_token_carries_from_preview_to_confirmed_import_in_memory_only() {
    let harness = Harness::new("rotation");
    let workspace = create_temp_workspace(&harness.root);
    let source = prepared_reimport_source(&workspace);
    let store = InMemoryCredentialStore::with_source_secret(&source.source_id, REFRESH_TOKEN);
    let preview_scenario = scenario_with_overrides(serde_json::json!({
        "expectedRefreshToken": REFRESH_TOKEN,
        "refreshResponse": {
            "accessToken": NEW_ACCESS_TOKEN,
            "refreshToken": NEW_REFRESH_TOKEN,
            "expiresIn": 3600,
        },
    }));
    let (scenario_path, _log) = write_scenario(&harness, "rotation", preview_scenario);
    let (adapter, registry) = graph_rig(&scenario_path);
    let profile_before = fs::read(profile_path(&workspace, &source.source_id)).unwrap();
    let sources_before = fs::read(workspace.join(SOURCES_REL_PATH)).unwrap();

    let preview = ready_preview(preview_source_with_credentials(
        &workspace,
        &registry,
        &store,
        PROVIDER_MICROSOFT_GRAPH,
        &reimport_options(&source.source_id),
    ));
    assert_eq!(preview.total_message_count, 5);
    // Preview must not persist the rotated refresh token, profile, or mail.
    assert_eq!(
        store
            .load(&source_credential_target(&source.source_id))
            .unwrap()
            .as_deref(),
        Some(REFRESH_TOKEN)
    );
    assert_eq!(adapter.auth_state().pending_rotation_count(), 1);
    assert_eq!(
        fs::read(profile_path(&workspace, &source.source_id)).unwrap(),
        profile_before
    );
    assert_eq!(
        fs::read(workspace.join(SOURCES_REL_PATH)).unwrap(),
        sources_before
    );
    assert!(only_source_dirs(&workspace).is_empty());

    // Confirmed import must exchange the in-memory rotated token, not the
    // stale stored token (the scripted server rejects a mismatched token).
    let import_scenario = scenario_with_overrides(serde_json::json!({
        "expectedRefreshToken": NEW_REFRESH_TOKEN,
        "refreshResponse": {
            "accessToken": NEW_ACCESS_TOKEN,
            "refreshToken": NEW_REFRESH_TOKEN,
            "expiresIn": 3600,
        },
    }));
    write_scenario(&harness, "rotation", import_scenario);
    let (result, view) = imported(reimport_source_with_credentials(
        &workspace,
        &registry,
        &store,
        "2026-12-16T11:00:00Z",
        &source.source_id,
        "Mira Graph",
        &reimport_options(&source.source_id),
        &["Sent Items".to_string()],
    ));
    assert_eq!(result.source_id, "src_graph_0001");
    assert_eq!(result.imported, 2);
    assert_eq!(view[0].credentials_saved, Some(true));
    assert_eq!(
        store
            .load(&source_credential_target(&source.source_id))
            .unwrap()
            .as_deref(),
        Some(NEW_REFRESH_TOKEN)
    );
    assert_eq!(adapter.auth_state().pending_rotation_count(), 0);
    assert_eq!(
        fs::read(profile_path(&workspace, &source.source_id)).unwrap(),
        profile_before
    );
}

#[test]
fn preview_rotation_cancel_keeps_credentials_unchanged_and_clears_pending_rotation() {
    let harness = Harness::new("rotation-cancel");
    let workspace = create_temp_workspace(&harness.root);
    let source = prepared_reimport_source(&workspace);
    let store = InMemoryCredentialStore::with_source_secret(&source.source_id, REFRESH_TOKEN);
    let preview_scenario = scenario_with_overrides(serde_json::json!({
        "expectedRefreshToken": REFRESH_TOKEN,
        "refreshResponse": {
            "accessToken": NEW_ACCESS_TOKEN,
            "refreshToken": NEW_REFRESH_TOKEN,
            "expiresIn": 3600,
        },
    }));
    let (scenario_path, _log) = write_scenario(&harness, "rotation-cancel", preview_scenario);
    let (adapter, registry) = graph_rig(&scenario_path);
    let profile_before = fs::read(profile_path(&workspace, &source.source_id)).unwrap();

    let _ = ready_preview(preview_source_with_credentials(
        &workspace,
        &registry,
        &store,
        PROVIDER_MICROSOFT_GRAPH,
        &reimport_options(&source.source_id),
    ));
    assert_eq!(adapter.auth_state().pending_rotation_count(), 1);
    assert_eq!(
        store
            .load(&source_credential_target(&source.source_id))
            .unwrap()
            .as_deref(),
        Some(REFRESH_TOKEN)
    );
    assert_eq!(
        fs::read(profile_path(&workspace, &source.source_id)).unwrap(),
        profile_before
    );
    assert!(only_source_dirs(&workspace).is_empty());

    // Cancelling the preview clears the pending rotation; a later confirmed
    // import falls back to the unchanged stored credential.
    adapter
        .auth_state()
        .clear_pending_rotation(&source.source_id);
    assert_eq!(adapter.auth_state().pending_rotation_count(), 0);
    let import_scenario = scenario_with_overrides(serde_json::json!({
        "expectedRefreshToken": REFRESH_TOKEN,
    }));
    write_scenario(&harness, "rotation-cancel", import_scenario);
    let (result, _view) = imported(reimport_source_with_credentials(
        &workspace,
        &registry,
        &store,
        "2026-12-16T11:00:00Z",
        &source.source_id,
        "Mira Graph",
        &reimport_options(&source.source_id),
        &["Sent Items".to_string()],
    ));
    assert_eq!(result.source_id, "src_graph_0001");
    assert_eq!(
        store
            .load(&source_credential_target(&source.source_id))
            .unwrap()
            .as_deref(),
        Some(REFRESH_TOKEN)
    );
    assert_eq!(adapter.auth_state().pending_rotation_count(), 0);
}

#[test]
fn expired_sign_in_sessions_and_pending_rotations_are_pruned_and_ignored() {
    let harness = Harness::new("rotation-expired");
    let workspace = create_temp_workspace(&harness.root);
    let source = prepared_reimport_source(&workspace);
    let store = InMemoryCredentialStore::with_source_secret(&source.source_id, REFRESH_TOKEN);
    let scenario = scenario_with_overrides(serde_json::json!({
        "expiresIn": 1,
        "expectedRefreshToken": REFRESH_TOKEN,
        "refreshResponse": {
            "accessToken": NEW_ACCESS_TOKEN,
            "refreshToken": NEW_REFRESH_TOKEN,
            "expiresIn": 1,
        },
    }));
    let (scenario_path, _log) = write_scenario(&harness, "rotation-expired", scenario);
    let (adapter, registry) = graph_rig(&scenario_path);
    let _sign_in = started(adapter.start_sign_in(&workspace, CLIENT_ID));
    assert_eq!(adapter.auth_state().session_count(), 1);
    let _ = ready_preview(preview_source_with_credentials(
        &workspace,
        &registry,
        &store,
        PROVIDER_MICROSOFT_GRAPH,
        &reimport_options(&source.source_id),
    ));
    assert_eq!(adapter.auth_state().pending_rotation_count(), 1);

    std::thread::sleep(Duration::from_millis(1150));
    // Ordinary GraphAuthState operations prune expired entries.
    let cancelled = adapter.cancel_sign_in("unrelated-sign-in-id");
    match cancelled {
        GraphSignInCancelOutcome::Cancelled { sign_in_id } => {
            assert_eq!(sign_in_id, "unrelated-sign-in-id")
        }
    }
    assert_eq!(adapter.auth_state().session_count(), 0);
    assert_eq!(adapter.auth_state().pending_rotation_count(), 0);

    // The expired pending rotation is ignored; import uses the stored token.
    let import_scenario = scenario_with_overrides(serde_json::json!({
        "expectedRefreshToken": REFRESH_TOKEN,
    }));
    write_scenario(&harness, "rotation-expired", import_scenario);
    let (result, _view) = imported(reimport_source_with_credentials(
        &workspace,
        &registry,
        &store,
        "2026-12-16T11:00:00Z",
        &source.source_id,
        "Mira Graph",
        &reimport_options(&source.source_id),
        &["Sent Items".to_string()],
    ));
    assert_eq!(result.source_id, "src_graph_0001");
    assert_eq!(
        store
            .load(&source_credential_target(&source.source_id))
            .unwrap()
            .as_deref(),
        Some(REFRESH_TOKEN)
    );
}

#[test]
fn credential_store_failure_leaves_no_new_profile_or_eml_and_blocks_conversion() {
    let harness = Harness::new("credential-failure");
    let workspace = create_temp_workspace(&harness.root);
    let source = added_source(add_source(
        &workspace,
        "2026-12-16T10:00:00Z",
        PROVIDER_MICROSOFT_GRAPH,
        "Mira Graph",
    ));
    let (scenario_path, command_log) = write_scenario(&harness, "cred-fail", base_scenario());
    let (adapter, registry) = graph_rig(&scenario_path);
    let store = ScriptedStore::failing_save();
    let sign_in_id = approve(&adapter, &workspace);
    let error = expect_import_error(import_source_with_credentials(
        &workspace,
        &registry,
        &store,
        "2026-12-16T10:05:00Z",
        &source.source_id,
        &graph_options(CLIENT_ID, &sign_in_id),
        &["Sent Items".to_string()],
    ));
    assert_eq!(error.0, SourceErrorCode::CredentialStoreFailed);
    for text in [&error.1, &error.2, &error.3] {
        assert!(!text.is_empty());
        assert!(!text.contains(REFRESH_TOKEN));
        assert!(!text.contains(ACCESS_TOKEN));
        assert!(!text.contains(CLIENT_ID));
    }
    assert!(!profile_path(&workspace, "src_graph_0001").exists());
    assert!(only_source_dirs(&workspace).is_empty());
    let view = sources_view(&workspace);
    assert_eq!(view.sources.len(), 1);
    assert_eq!(view.sources[0].status, SourceStatus::Registered);
    assert_eq!(view.sources[0].credentials_saved, Some(false));
    assert_eq!(
        store
            .load(&source_credential_target("src_graph_0001"))
            .unwrap(),
        None
    );
    let commands = command_lines(&command_log);
    assert!(
        !commands
            .iter()
            .any(|line| line.contains("/me/mailFolders/sentitems/messages"))
    );
    assert!(!commands.iter().any(|line| line.contains("/$value")));
}

#[test]
fn reimport_reuses_stored_profile_and_refresh_token_and_replaces_atomically() {
    let harness = Harness::new("reimport");
    let workspace = create_temp_workspace(&harness.root);
    let source = added_source(add_source(
        &workspace,
        "2026-12-16T10:00:00Z",
        PROVIDER_MICROSOFT_GRAPH,
        "Mira Graph",
    ));
    let (initial_scenario, _initial_log) =
        write_scenario(&harness, "reimport-initial", base_scenario());
    let (initial_adapter, initial_registry) = graph_rig(&initial_scenario);
    let store = InMemoryCredentialStore::new();
    let sign_in_id = approve(&initial_adapter, &workspace);
    let (initial_result, _) = imported(import_source_with_credentials(
        &workspace,
        &initial_registry,
        &store,
        "2026-12-16T10:05:00Z",
        &source.source_id,
        &graph_options(CLIENT_ID, &sign_in_id),
        &["Sent Items".to_string()],
    ));
    assert_eq!(initial_result.imported, 2);
    let profile_before = fs::read(profile_path(&workspace, &source.source_id)).unwrap();
    let eml_before = read_tree_bytes(&eml_dir(&workspace, &source.source_id));
    let store_before = fs::read(workspace.join(SOURCES_REL_PATH)).unwrap();

    // Narrow configured addresses for the re-import counts.
    set_addresses(&workspace, &["mira@example.com"]);
    let reimport_scenario = scenario_with_overrides(serde_json::json!({
        "expectedRefreshToken": REFRESH_TOKEN,
    }));
    let (reimport_path, reimport_log) =
        write_scenario(&harness, "reimport-reuse", reimport_scenario);
    let (_adapter, reimport_registry) = graph_rig(&reimport_path);

    // Preview reuses stored profile/refresh token and leaves everything untouched.
    let preview = ready_preview(preview_source_with_credentials(
        &workspace,
        &reimport_registry,
        &store,
        PROVIDER_MICROSOFT_GRAPH,
        &reimport_options(&source.source_id),
    ));
    assert_eq!(preview.total_message_count, 5);
    assert_eq!(preview.candidate_message_count, 2);
    assert_eq!(
        fs::read(profile_path(&workspace, &source.source_id)).unwrap(),
        profile_before
    );
    assert_eq!(
        read_tree_bytes(&eml_dir(&workspace, &source.source_id)),
        eml_before
    );
    assert_eq!(
        fs::read(workspace.join(SOURCES_REL_PATH)).unwrap(),
        store_before
    );
    let preview_commands = command_lines(&reimport_log);
    assert!(preview_commands.contains(
        &"POST https://login.microsoftonline.com/common/oauth2/v2.0/token grant_type=refresh_token scope=offline_access Mail.Read User.Read"
            .to_string()
    ));
    assert!(preview_commands.iter().any(|line| {
        line.starts_with("GET https://graph.microsoft.com/v1.0/me/mailFolders/sentitems/messages")
    }));

    // Confirmed re-import refreshes, replaces same source id, updates counts.
    let (result, view) = imported(reimport_source_with_credentials(
        &workspace,
        &reimport_registry,
        &store,
        "2026-12-16T11:00:00Z",
        &source.source_id,
        "Mira Graph Refreshed",
        &reimport_options(&source.source_id),
        &["Sent Items".to_string()],
    ));
    assert_eq!(result.source_id, "src_graph_0001");
    assert_eq!(result.imported, 1);
    assert_eq!(result.skipped, 3);
    assert_eq!(result.dropped, 1);
    assert_eq!(view.len(), 1);
    assert_eq!(view[0].source_id, "src_graph_0001");
    assert_eq!(view[0].label, "Mira Graph Refreshed");
    assert_eq!(view[0].created_at, "2026-12-16T10:00:00Z");
    assert_eq!(view[0].status, SourceStatus::Imported);
    assert_eq!(view[0].credentials_saved, Some(true));
    assert_eq!(
        view[0]
            .import_counts
            .as_ref()
            .map(|c| (c.imported, c.skipped, c.dropped)),
        Some((1, 3, 1))
    );
    assert_eq!(
        view[0].last_imported_at.as_deref(),
        Some("2026-12-16T11:00:00Z")
    );
    let mut names: Vec<String> = fs::read_dir(eml_dir(&workspace, &source.source_id))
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
        fs::read(profile_path(&workspace, &source.source_id)).unwrap(),
        profile_before
    );
    assert_eq!(
        store
            .load(&source_credential_target(&source.source_id))
            .unwrap()
            .as_deref(),
        Some(REFRESH_TOKEN)
    );
    assert_eq!(
        only_source_dirs(&workspace),
        vec!["src_graph_0001".to_string()]
    );
}

#[test]
fn reimport_failed_refresh_or_expired_credential_preserves_previous_import_and_prompts_reauth() {
    let harness = Harness::new("reimport-failures");
    let workspace = create_temp_workspace(&harness.root);
    let source = added_source(add_source(
        &workspace,
        "2026-12-16T10:00:00Z",
        PROVIDER_MICROSOFT_GRAPH,
        "Mira Graph",
    ));
    let (initial_scenario, _log) = write_scenario(&harness, "fail-initial", base_scenario());
    let (adapter, registry) = graph_rig(&initial_scenario);
    let store = InMemoryCredentialStore::new();
    let sign_in_id = approve(&adapter, &workspace);
    let _ = imported(import_source_with_credentials(
        &workspace,
        &registry,
        &store,
        "2026-12-16T10:05:00Z",
        &source.source_id,
        &graph_options(CLIENT_ID, &sign_in_id),
        &["Sent Items".to_string()],
    ));
    let dir = eml_dir(&workspace, &source.source_id);
    let previous_files = read_tree_bytes(&dir);
    let previous_store = fs::read(workspace.join(SOURCES_REL_PATH)).unwrap();
    let previous_profile = fs::read(profile_path(&workspace, &source.source_id)).unwrap();

    // Refresh token expired/revoked: prompt re-sign-in, preserve files/profile/credential.
    let expired_scenario = scenario_with_overrides(serde_json::json!({
        "refreshError": "invalid_grant",
    }));
    let (expired_path, expired_log) = write_scenario(&harness, "fail-refresh", expired_scenario);
    let (_expired_adapter, expired_registry) = graph_rig(&expired_path);
    let error = expect_preview_error(preview_source_with_credentials(
        &workspace,
        &expired_registry,
        &store,
        PROVIDER_MICROSOFT_GRAPH,
        &reimport_options(&source.source_id),
    ));
    assert_eq!(error.0, SourceErrorCode::CredentialExpired);
    assert!(error.3.to_lowercase().contains("sign in"));
    assert!(!error.1.contains(REFRESH_TOKEN) && !error.2.contains(REFRESH_TOKEN));
    let error = expect_import_error(reimport_source_with_credentials(
        &workspace,
        &expired_registry,
        &store,
        "2026-12-16T11:10:00Z",
        &source.source_id,
        "Should Not Apply",
        &reimport_options(&source.source_id),
        &["Sent Items".to_string()],
    ));
    assert_eq!(error.0, SourceErrorCode::CredentialExpired);
    assert_eq!(read_tree_bytes(&dir), previous_files);
    assert_eq!(
        fs::read(workspace.join(SOURCES_REL_PATH)).unwrap(),
        previous_store
    );
    assert_eq!(
        fs::read(profile_path(&workspace, &source.source_id)).unwrap(),
        previous_profile
    );
    assert_eq!(
        store
            .load(&source_credential_target(&source.source_id))
            .unwrap()
            .as_deref(),
        Some(REFRESH_TOKEN)
    );
    assert!(
        !fs::read_to_string(&expired_log)
            .unwrap()
            .contains(REFRESH_TOKEN)
    );

    // Graph 401 during re-import fetch aborts and preserves previous files.
    let unauthorized = scenario_with_overrides(serde_json::json!({"graphStatus": 401}));
    let (unauth_path, _log) = write_scenario(&harness, "fail-401", unauthorized);
    let (_unauth_adapter, unauth_registry) = graph_rig(&unauth_path);
    let error = expect_import_error(reimport_source_with_credentials(
        &workspace,
        &unauth_registry,
        &store,
        "2026-12-16T11:11:00Z",
        &source.source_id,
        "Should Not Apply",
        &reimport_options(&source.source_id),
        &["Sent Items".to_string()],
    ));
    assert_eq!(error.0, SourceErrorCode::CredentialExpired);
    assert_eq!(read_tree_bytes(&dir), previous_files);
    assert_eq!(
        fs::read(workspace.join(SOURCES_REL_PATH)).unwrap(),
        previous_store
    );
    assert_eq!(
        only_source_dirs(&workspace),
        vec!["src_graph_0001".to_string()]
    );

    // Admin-consent-required during refresh is distinct and safe.
    let consent =
        scenario_with_overrides(serde_json::json!({"refreshError": "admin_consent_required"}));
    let (consent_path, _log) = write_scenario(&harness, "fail-consent", consent);
    let (_consent_adapter, consent_registry) = graph_rig(&consent_path);
    let error = expect_preview_error(preview_source_with_credentials(
        &workspace,
        &consent_registry,
        &store,
        PROVIDER_MICROSOFT_GRAPH,
        &reimport_options(&source.source_id),
    ));
    assert_eq!(error.0, SourceErrorCode::AdminConsentRequired);
    assert!(error.3.to_lowercase().contains("administrator"));
    assert_eq!(read_tree_bytes(&dir), previous_files);

    // Re-authenticate via stored client ID profile without exposing it; confirmed
    // re-import saves the rotated refresh token and succeeds under the same id.
    let reauth_scenario = scenario_with_overrides(serde_json::json!({
        "accessToken": NEW_ACCESS_TOKEN,
        "refreshToken": NEW_REFRESH_TOKEN,
        "pollResults": ["approved"],
    }));
    let (reauth_path, _log) = write_scenario(&harness, "reauth", reauth_scenario);
    let auth = email_style_agent_lib::sources::GraphAuthState::new();
    let reauth_adapter = GraphSourceAdapter::with_test_transport_and_auth(
        repo_pipeline_paths(),
        reauth_path.clone(),
        auth.clone(),
    );
    let reauth_registry = graph_registry_with_auth(&reauth_path, auth);
    let sign_in = started(reauth_adapter.start_sign_in_for_source(&workspace, &source.source_id));
    assert_eq!(
        approved_poll(reauth_adapter.poll_sign_in(&workspace, &sign_in.sign_in_id)),
        sign_in.sign_in_id
    );
    let options = SourceOptions::new()
        .with("sourceId", source.source_id.clone())
        .with("signInId", sign_in.sign_in_id.clone());
    let preview = ready_preview(preview_source_with_credentials(
        &workspace,
        &reauth_registry,
        &store,
        PROVIDER_MICROSOFT_GRAPH,
        &options,
    ));
    assert_eq!(preview.candidate_folder_count, 1);
    let (result, view) = imported(reimport_source_with_credentials(
        &workspace,
        &reauth_registry,
        &store,
        "2026-12-16T11:30:00Z",
        &source.source_id,
        "Mira Graph Reauthed",
        &options,
        &["Sent Items".to_string()],
    ));
    assert_eq!(result.source_id, "src_graph_0001");
    assert_eq!(result.imported, 2);
    assert_eq!(view[0].credentials_saved, Some(true));
    assert_eq!(
        store
            .load(&source_credential_target(&source.source_id))
            .unwrap()
            .as_deref(),
        Some(NEW_REFRESH_TOKEN)
    );
    assert_eq!(
        fs::read(profile_path(&workspace, &source.source_id)).unwrap(),
        previous_profile
    );
}

#[test]
fn forget_credentials_is_idempotent_keeps_source_profile_and_eml_and_allows_reimport_reauth() {
    let harness = Harness::new("forget");
    let workspace = create_temp_workspace(&harness.root);
    let source = added_source(add_source(
        &workspace,
        "2026-12-16T10:00:00Z",
        PROVIDER_MICROSOFT_GRAPH,
        "Mira Graph",
    ));
    let (scenario_path, _log) = write_scenario(&harness, "forget-initial", base_scenario());
    let (adapter, registry) = graph_rig(&scenario_path);
    let store = InMemoryCredentialStore::new();
    let sign_in_id = approve(&adapter, &workspace);
    let _ = imported(import_source_with_credentials(
        &workspace,
        &registry,
        &store,
        "2026-12-16T10:05:00Z",
        &source.source_id,
        &graph_options(CLIENT_ID, &sign_in_id),
        &["Sent Items".to_string()],
    ));
    let dir = eml_dir(&workspace, &source.source_id);
    let previous_files = read_tree_bytes(&dir);
    let previous_store = fs::read(workspace.join(SOURCES_REL_PATH)).unwrap();
    let previous_profile = fs::read(profile_path(&workspace, &source.source_id)).unwrap();
    let before = sources_view_with_credentials(&workspace, &store);
    assert_eq!(before.sources[0].credentials_saved, Some(true));
    assert!(credentials_status(source_credentials_status(
        &workspace,
        &store,
        &source.source_id
    )));

    let (forgotten_id, view) = forgotten(forget_source_credentials(
        &workspace,
        &store,
        &source.source_id,
    ));
    assert_eq!(forgotten_id, source.source_id);
    assert_eq!(view.len(), 1);
    assert_eq!(view[0].source_id, source.source_id);
    assert_eq!(view[0].status, SourceStatus::Imported);
    assert_eq!(view[0].import_counts, before.sources[0].import_counts);
    assert_eq!(view[0].last_imported_at, before.sources[0].last_imported_at);
    assert_eq!(view[0].eml_directory, before.sources[0].eml_directory);
    assert_eq!(view[0].manifest_path, before.sources[0].manifest_path);
    assert_eq!(view[0].label, before.sources[0].label);
    assert_eq!(view[0].credentials_saved, Some(false));
    assert_eq!(
        store
            .load(&source_credential_target(&source.source_id))
            .unwrap(),
        None
    );
    assert!(!credentials_status(source_credentials_status(
        &workspace,
        &store,
        &source.source_id
    )));
    assert_eq!(read_tree_bytes(&dir), previous_files);
    assert_eq!(
        fs::read(workspace.join(SOURCES_REL_PATH)).unwrap(),
        previous_store
    );
    assert_eq!(
        fs::read(profile_path(&workspace, &source.source_id)).unwrap(),
        previous_profile
    );

    // Second forget is harmless/idempotent.
    let (again_id, again_view) = forgotten(forget_source_credentials(
        &workspace,
        &store,
        &source.source_id,
    ));
    assert_eq!(again_id, source.source_id);
    assert_eq!(again_view[0].credentials_saved, Some(false));
    assert_eq!(read_tree_bytes(&dir), previous_files);

    // Import again after forgetting prompts re-sign-in and preserves files.
    let missing = expect_preview_error(preview_source_with_credentials(
        &workspace,
        &registry,
        &store,
        PROVIDER_MICROSOFT_GRAPH,
        &reimport_options(&source.source_id),
    ));
    assert_eq!(missing.0, SourceErrorCode::MissingCredentials);
    assert!(missing.3.to_lowercase().contains("sign in"));
    assert_eq!(read_tree_bytes(&dir), previous_files);
    let missing_import = expect_import_error(reimport_source_with_credentials(
        &workspace,
        &registry,
        &store,
        "2026-12-16T11:40:00Z",
        &source.source_id,
        "Should Not Apply",
        &reimport_options(&source.source_id),
        &["Sent Items".to_string()],
    ));
    assert_eq!(missing_import.0, SourceErrorCode::MissingCredentials);
    assert_eq!(read_tree_bytes(&dir), previous_files);

    // Re-sign-in reuses stored client ID and saves a new refresh token on confirm.
    let auth = email_style_agent_lib::sources::GraphAuthState::new();
    let reauth_adapter = GraphSourceAdapter::with_test_transport_and_auth(
        repo_pipeline_paths(),
        scenario_path.clone(),
        auth.clone(),
    );
    let reauth_registry = graph_registry_with_auth(&scenario_path, auth);
    let sign_in = started(reauth_adapter.start_sign_in_for_source(&workspace, &source.source_id));
    assert_eq!(
        approved_poll(reauth_adapter.poll_sign_in(&workspace, &sign_in.sign_in_id)),
        sign_in.sign_in_id
    );
    let options = SourceOptions::new()
        .with("sourceId", source.source_id.clone())
        .with("signInId", sign_in.sign_in_id.clone());
    let (result, view) = imported(reimport_source_with_credentials(
        &workspace,
        &reauth_registry,
        &store,
        "2026-12-16T11:45:00Z",
        &source.source_id,
        "Mira Graph",
        &options,
        &["Sent Items".to_string()],
    ));
    assert_eq!(result.source_id, "src_graph_0001");
    assert_eq!(view[0].credentials_saved, Some(true));
    assert_eq!(
        store
            .load(&source_credential_target(&source.source_id))
            .unwrap()
            .as_deref(),
        Some(REFRESH_TOKEN)
    );

    // Delete failure is reported safely without touching files/profile/secret.
    let files_after_reauth = read_tree_bytes(&dir);
    let profile_after_reauth = fs::read(profile_path(&workspace, &source.source_id)).unwrap();
    let failing_delete = ScriptedStore::failing_delete(
        InMemoryCredentialStore::with_source_secret(&source.source_id, REFRESH_TOKEN),
    );
    let error = forget_outcome_error(forget_source_credentials(
        &workspace,
        &failing_delete,
        &source.source_id,
    ));
    assert_eq!(error.0, SourceErrorCode::CredentialStoreFailed);
    for text in [&error.1, &error.2, &error.3] {
        assert!(!text.contains(REFRESH_TOKEN));
    }
    assert_eq!(read_tree_bytes(&dir), files_after_reauth);
    assert_eq!(
        fs::read(profile_path(&workspace, &source.source_id)).unwrap(),
        profile_after_reauth
    );
    assert_eq!(
        failing_delete
            .load(&source_credential_target(&source.source_id))
            .unwrap()
            .as_deref(),
        Some(REFRESH_TOKEN)
    );
}

#[test]
fn local_sources_still_reject_forget_credentials_for_network_action() {
    let harness = Harness::new("forget-local");
    let workspace = create_temp_workspace(&harness.root);
    let local = added_source(add_source(
        &workspace,
        "2026-12-16T10:00:00Z",
        PROVIDER_OUTLOOK_PST,
        "Local Outlook",
    ));
    let store = InMemoryCredentialStore::new();
    let error = expect_forget_error(forget_source_credentials(
        &workspace,
        &store,
        &local.source_id,
    ));
    assert_eq!(error.0, SourceErrorCode::NotNetworkSource);
    let status = source_credentials_status(&workspace, &store, &local.source_id);
    assert!(matches!(
        status,
        SourceCredentialsStatusOutcome::Error {
            code: SourceErrorCode::NotNetworkSource,
            ..
        }
    ));
}
