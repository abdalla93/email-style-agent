//! Workspace setup workflow seam: guards the Workspace location against known
//! cloud-sync roots, creates the two-zone folder structure, and persists
//! resumable progress in `profile/setup_state.json`.
//!
//! All filesystem access goes through the public workflow functions so the
//! contract tests can exercise fresh creation, resume, sync-root blocking and
//! explicit override against temp directories without reading any mail.

use std::collections::HashSet;
use std::fs;
use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

/// Phrase the user must type to allow a Workspace inside a known sync root.
pub const SYNC_OVERRIDE_PHRASE: &str = "USE SYNC FOLDER";

/// Workspace folders created on completion. Raw mail stays untouched:
/// setup only creates the empty areas, never reads or writes mail files.
pub const WORKSPACE_DIRS: &[&str] = &[
    "data/private/raw",
    "data/private/eml",
    "data/private/maps",
    "data/private/inbox",
    "data/private/restored",
    "data/private/review",
    "data/private/edits",
    "data/safe",
    "profile",
    "drafts",
    "feedback",
    "tests",
    "prompts",
];

/// Relative path of the Private Zone facts file area.
pub const FACTS_REL_PATH: &str = "data/private/facts.json";
/// Relative path of the resumable setup progress file.
pub const SETUP_STATE_REL_PATH: &str = "profile/setup_state.json";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DetectedOs {
    pub id: String,
    pub label: String,
}

impl DetectedOs {
    /// Operating system auto-detected from the running platform.
    pub fn detect() -> Self {
        let id = std::env::consts::OS.to_string();
        let label = match id.as_str() {
            "windows" => "Windows",
            "macos" => "macOS",
            "linux" => "Linux",
            "ios" => "iOS",
            "android" => "Android",
            other => other,
        }
        .to_string();
        Self { id, label }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SyncRootKind {
    OneDrive,
    Dropbox,
    GoogleDrive,
    Network,
}

impl SyncRootKind {
    pub fn label(self) -> &'static str {
        match self {
            SyncRootKind::OneDrive => "OneDrive",
            SyncRootKind::Dropbox => "Dropbox",
            SyncRootKind::GoogleDrive => "Google Drive",
            SyncRootKind::Network => "Network path",
        }
    }
}

/// A sync root discovered from the environment (for example `%OneDrive%`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncRootEnv {
    pub kind: SyncRootKind,
    pub path: PathBuf,
}

#[derive(Debug, Clone)]
pub struct SetupEnvironment {
    pub os: DetectedOs,
    /// App-level settings file that remembers the chosen Workspace path.
    pub settings_path: PathBuf,
    /// Known sync roots from environment variables; tests can inject these.
    pub sync_roots: Vec<SyncRootEnv>,
}

impl SetupEnvironment {
    /// Production environment: detected OS plus sync roots from the user's env.
    pub fn for_app(settings_path: PathBuf) -> Self {
        Self {
            os: DetectedOs::detect(),
            settings_path,
            sync_roots: collect_sync_roots_from_env(),
        }
    }

    /// Headless test environment with no ambient sync roots.
    pub fn for_tests(settings_path: PathBuf) -> Self {
        Self {
            os: DetectedOs::detect(),
            settings_path,
            sync_roots: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DisplayNames {
    pub latin: String,
    pub arabic: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SetupStage {
    Location,
    Names,
    Addresses,
    Review,
    Complete,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SetupStatus {
    InProgress,
    Completed,
}

/// Contents of `profile/setup_state.json`: stage, status, timestamp, plus the
/// answers needed to resume the wizard and the sync-root override record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupState {
    pub stage: SetupStage,
    pub status: SetupStatus,
    pub timestamp: String,
    pub workspace_path: String,
    pub display_names: DisplayNames,
    pub addresses: Vec<String>,
    pub sync_override: bool,
    pub sync_root: Option<String>,
}

/// Startup view for the frontend: OS, saved Workspace, setup progress, problems.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupSnapshot {
    pub os: DetectedOs,
    pub workspace_path: Option<String>,
    pub workspace_exists: bool,
    pub state: Option<SetupState>,
    pub setup_complete: bool,
    pub problem: Option<String>,
}

/// Result of each wizard transition. The frontend renders each variant as a
/// distinct state (updated/resumed, blocked sync root, invalid field, failed).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum SetupOutcome {
    Updated {
        snapshot: SetupSnapshot,
    },
    BlockedSyncRoot {
        path: String,
        root: String,
        message: String,
        override_phrase: String,
        override_rejected: bool,
    },
    Invalid {
        field: String,
        message: String,
    },
    Failed {
        message: String,
    },
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AppSettings {
    workspace_path: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SyncRootMatch {
    kind: SyncRootKind,
}

fn invalid(field: &str, message: impl Into<String>) -> SetupOutcome {
    SetupOutcome::Invalid {
        field: field.to_string(),
        message: message.into(),
    }
}

fn failed(message: impl Into<String>) -> SetupOutcome {
    SetupOutcome::Failed {
        message: message.into(),
    }
}

fn state_path(workspace: &Path) -> PathBuf {
    workspace.join("profile").join("setup_state.json")
}

fn facts_path(workspace: &Path) -> PathBuf {
    workspace.join("data").join("private").join("facts.json")
}

fn read_settings(path: &Path) -> Result<AppSettings, String> {
    match fs::read_to_string(path) {
        Ok(text) => {
            if text.trim().is_empty() {
                return Ok(AppSettings::default());
            }
            serde_json::from_str(&text).map_err(|err| err.to_string())
        }
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(AppSettings::default()),
        Err(err) => Err(err.to_string()),
    }
}

fn write_settings(path: &Path, settings: &AppSettings) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|err| err.to_string())?;
    }
    // App settings are shared with the Provider profile selection
    // (`activeProfileId`). Merge into the existing JSON object so choosing a
    // Workspace never drops unrelated settings.
    let mut merged = match fs::read_to_string(path) {
        Ok(text) if !text.trim().is_empty() => {
            match serde_json::from_str::<serde_json::Value>(&text) {
                Ok(serde_json::Value::Object(map)) => map,
                _ => serde_json::Map::new(),
            }
        }
        _ => serde_json::Map::new(),
    };
    let serialized = serde_json::to_value(settings).map_err(|err| err.to_string())?;
    if let serde_json::Value::Object(values) = serialized {
        for (key, value) in values {
            merged.insert(key, value);
        }
    }
    let mut text = serde_json::to_string_pretty(&serde_json::Value::Object(merged))
        .map_err(|err| err.to_string())?;
    text.push('\n');
    fs::write(path, text).map_err(|err| err.to_string())
}

fn save_workspace_path(env: &SetupEnvironment, workspace_path: &str) -> Result<(), String> {
    write_settings(
        &env.settings_path,
        &AppSettings {
            workspace_path: Some(workspace_path.to_string()),
        },
    )
}

fn read_state(workspace: &Path) -> Result<Option<SetupState>, String> {
    let path = state_path(workspace);
    match fs::read_to_string(&path) {
        Ok(text) => serde_json::from_str(&text)
            .map(Some)
            .map_err(|err| err.to_string()),
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(None),
        Err(err) => Err(err.to_string()),
    }
}

fn write_state(workspace: &Path, state: &SetupState) -> Result<(), String> {
    let path = state_path(workspace);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|err| err.to_string())?;
    }
    let mut text = serde_json::to_string_pretty(state).map_err(|err| err.to_string())?;
    text.push('\n');
    fs::write(&path, text).map_err(|err| err.to_string())
}

/// Build the startup snapshot from app settings and `profile/setup_state.json`.
pub fn load_setup_snapshot(env: &SetupEnvironment) -> SetupSnapshot {
    let mut snapshot = SetupSnapshot {
        os: env.os.clone(),
        workspace_path: None,
        workspace_exists: false,
        state: None,
        setup_complete: false,
        problem: None,
    };

    let settings = match read_settings(&env.settings_path) {
        Ok(settings) => settings,
        Err(err) => {
            snapshot.problem = Some(format!(
                "The app settings file could not be read: {err}. Choose a Workspace folder to continue."
            ));
            return snapshot;
        }
    };

    let Some(workspace_path) = settings
        .workspace_path
        .map(|path| path.trim().to_string())
        .filter(|path| !path.is_empty())
    else {
        return snapshot;
    };

    snapshot.workspace_path = Some(workspace_path.clone());
    let workspace = Path::new(&workspace_path);
    snapshot.workspace_exists = workspace.is_dir();
    if !snapshot.workspace_exists {
        snapshot.problem = Some(format!(
            "Workspace folder not found: {workspace_path}. Choose a folder to continue."
        ));
        return snapshot;
    }

    let state_file = state_path(workspace);
    if !state_file.is_file() {
        snapshot.problem = Some(format!(
            "This folder has no Workspace setup record (profile/setup_state.json): {workspace_path}. Choose a folder to create or resume a Workspace."
        ));
        return snapshot;
    }

    match fs::read_to_string(&state_file)
        .map_err(|err| err.to_string())
        .and_then(|text| serde_json::from_str::<SetupState>(&text).map_err(|err| err.to_string()))
    {
        Ok(state) => {
            snapshot.setup_complete =
                state.stage == SetupStage::Complete && state.status == SetupStatus::Completed;
            snapshot.state = Some(state);
        }
        Err(err) => {
            snapshot.problem = Some(format!(
                "profile/setup_state.json could not be read: {err}. Choose a folder to continue."
            ));
        }
    }

    snapshot
}

/// Step 1: choose the local Workspace folder. Applies the sync-root guard
/// before creating anything; a valid explicit override phrase is required to
/// continue inside a known sync root. Existing Workspaces resume where saved.
pub fn submit_workspace_location(
    env: &SetupEnvironment,
    now: &str,
    location: &str,
    override_phrase: Option<&str>,
) -> SetupOutcome {
    let raw = location.trim();
    if raw.is_empty() {
        return invalid("location", "Enter a folder path for the Workspace.");
    }

    let normalized = normalize_location_path(raw);
    let path = PathBuf::from(&normalized);
    if !path.is_absolute() {
        return invalid(
            "location",
            "Enter a full folder path to a local folder, for example C:\\Users\\you\\EmailWorkspace.",
        );
    }

    let override_typed = override_phrase
        .map(str::trim)
        .filter(|text| !text.is_empty());
    let override_matches = override_typed
        .map(|text| text.eq_ignore_ascii_case(SYNC_OVERRIDE_PHRASE))
        .unwrap_or(false);

    let mut sync_override = false;
    let mut sync_root_label: Option<String> = None;
    if let Some(found) = detect_sync_root(&path, env) {
        if !override_matches {
            let label = found.kind.label();
            return SetupOutcome::BlockedSyncRoot {
                path: raw.to_string(),
                root: label.to_string(),
                message: blocked_message(found.kind, override_typed.is_some()),
                override_phrase: SYNC_OVERRIDE_PHRASE.to_string(),
                override_rejected: override_typed.is_some(),
            };
        }
        sync_override = true;
        sync_root_label = Some(found.kind.label().to_string());
    }

    if path.exists() {
        if !path.is_dir() {
            return invalid(
                "location",
                "That path is a file, not a folder. Choose a folder for the Workspace.",
            );
        }
        match read_state(&path) {
            Ok(Some(existing)) => {
                // Existing Workspace (in progress or complete): resume/open it
                // without rewriting its saved progress.
                if let Err(err) = save_workspace_path(env, &normalized) {
                    return failed(format!(
                        "Could not save the Workspace location in app settings: {err}"
                    ));
                }
                let _ = existing;
                return SetupOutcome::Updated {
                    snapshot: load_setup_snapshot(env),
                };
            }
            Ok(None) => {}
            Err(err) => {
                return invalid(
                    "location",
                    format!(
                        "profile/setup_state.json in this folder could not be read: {err}. Choose another folder or fix that file."
                    ),
                );
            }
        }
    }

    if let Err(err) = fs::create_dir_all(path.join("profile")) {
        return failed(format!("Could not create the Workspace folder: {err}"));
    }

    let state = SetupState {
        stage: SetupStage::Names,
        status: SetupStatus::InProgress,
        timestamp: now.to_string(),
        workspace_path: normalized.clone(),
        display_names: DisplayNames::default(),
        addresses: Vec::new(),
        sync_override,
        sync_root: sync_root_label,
    };
    if let Err(err) = write_state(&path, &state) {
        return failed(format!("Could not write profile/setup_state.json: {err}"));
    }
    if let Err(err) = save_workspace_path(env, &normalized) {
        return failed(format!(
            "Could not save the Workspace location in app settings: {err}"
        ));
    }

    SetupOutcome::Updated {
        snapshot: load_setup_snapshot(env),
    }
}

/// Step 2: save display names (Latin and/or Arabic) and advance to addresses.
pub fn submit_setup_names(env: &SetupEnvironment, now: &str, names: DisplayNames) -> SetupOutcome {
    let (path, mut state) = match active_workspace(env) {
        Ok(active) => active,
        Err(outcome) => return outcome,
    };
    if state.status == SetupStatus::Completed || state.stage == SetupStage::Complete {
        return SetupOutcome::Updated {
            snapshot: load_setup_snapshot(env),
        };
    }

    let latin = names.latin.trim().to_string();
    let arabic = names.arabic.trim().to_string();
    if latin.is_empty() && arabic.is_empty() {
        return invalid(
            "names",
            "Enter at least one display name in Latin or Arabic.",
        );
    }

    state.display_names = DisplayNames { latin, arabic };
    state.stage = SetupStage::Addresses;
    state.status = SetupStatus::InProgress;
    state.timestamp = now.to_string();
    if let Err(err) = write_state(&path, &state) {
        return failed(format!("Could not write profile/setup_state.json: {err}"));
    }
    SetupOutcome::Updated {
        snapshot: load_setup_snapshot(env),
    }
}

/// Step 3: validate and save all sending addresses (Latin and Arabic) and
/// advance to the review/confirm step.
pub fn submit_setup_addresses(
    env: &SetupEnvironment,
    now: &str,
    addresses: Vec<String>,
) -> SetupOutcome {
    let (path, mut state) = match active_workspace(env) {
        Ok(active) => active,
        Err(outcome) => return outcome,
    };
    if state.status == SetupStatus::Completed || state.stage == SetupStage::Complete {
        return SetupOutcome::Updated {
            snapshot: load_setup_snapshot(env),
        };
    }

    let mut cleaned = Vec::new();
    for address in addresses {
        let trimmed = address.trim();
        if trimmed.is_empty() {
            continue;
        }
        if !is_valid_email(trimmed) {
            return invalid(
                "addresses",
                format!("\"{trimmed}\" is not a valid email address."),
            );
        }
        cleaned.push(trimmed.to_string());
    }
    if cleaned.is_empty() {
        return invalid("addresses", "Enter at least one sending address.");
    }

    let mut seen = HashSet::new();
    let mut unique = Vec::new();
    for address in cleaned {
        if seen.insert(address.to_lowercase()) {
            unique.push(address);
        }
    }

    state.addresses = unique;
    state.stage = SetupStage::Review;
    state.status = SetupStatus::InProgress;
    state.timestamp = now.to_string();
    if let Err(err) = write_state(&path, &state) {
        return failed(format!("Could not write profile/setup_state.json: {err}"));
    }
    SetupOutcome::Updated {
        snapshot: load_setup_snapshot(env),
    }
}

/// Step 4: create the Workspace folder structure and mark setup complete.
/// Idempotent for existing files (never overwrites `facts.json` or raw mail).
pub fn complete_setup(env: &SetupEnvironment, now: &str) -> SetupOutcome {
    let (path, mut state) = match active_workspace(env) {
        Ok(active) => active,
        Err(outcome) => return outcome,
    };
    if state.status == SetupStatus::Completed || state.stage == SetupStage::Complete {
        return SetupOutcome::Updated {
            snapshot: load_setup_snapshot(env),
        };
    }
    if state.stage != SetupStage::Review {
        return invalid(
            "stage",
            "Finish the earlier setup steps before creating the Workspace.",
        );
    }
    if state.display_names.latin.is_empty() && state.display_names.arabic.is_empty() {
        return invalid(
            "names",
            "Enter a display name before creating the Workspace.",
        );
    }
    if state.addresses.is_empty() {
        return invalid(
            "addresses",
            "Enter at least one sending address before creating the Workspace.",
        );
    }

    for dir in WORKSPACE_DIRS {
        if let Err(err) = fs::create_dir_all(path.join(dir)) {
            return failed(format!(
                "Could not create the Workspace folder {dir}: {err}"
            ));
        }
    }
    let facts = facts_path(&path);
    if !facts.exists()
        && let Err(err) = fs::write(&facts, "{}\n")
    {
        return failed(format!("Could not create data/private/facts.json: {err}"));
    }

    state.stage = SetupStage::Complete;
    state.status = SetupStatus::Completed;
    state.timestamp = now.to_string();
    if let Err(err) = write_state(&path, &state) {
        return failed(format!("Could not write profile/setup_state.json: {err}"));
    }
    if let Err(err) = save_workspace_path(env, &state.workspace_path) {
        return failed(format!(
            "Could not save the Workspace location in app settings: {err}"
        ));
    }

    SetupOutcome::Updated {
        snapshot: load_setup_snapshot(env),
    }
}

fn active_workspace(env: &SetupEnvironment) -> Result<(PathBuf, SetupState), SetupOutcome> {
    let settings = read_settings(&env.settings_path).map_err(|err| {
        failed(format!(
            "Could not read the app settings file: {err}. Choose a Workspace folder again."
        ))
    })?;
    let Some(workspace_path) = settings
        .workspace_path
        .map(|path| path.trim().to_string())
        .filter(|path| !path.is_empty())
    else {
        return Err(invalid(
            "location",
            "Choose a Workspace folder before continuing setup.",
        ));
    };
    let path = PathBuf::from(&workspace_path);
    if !path.is_dir() {
        return Err(invalid(
            "location",
            "The saved Workspace folder was not found. Choose a Workspace folder again.",
        ));
    }
    match read_state(&path) {
        Ok(Some(state)) => Ok((path, state)),
        Ok(None) => Err(invalid(
            "location",
            "No Workspace setup record was found in the saved folder. Choose a Workspace folder again.",
        )),
        Err(err) => Err(invalid(
            "location",
            format!("profile/setup_state.json could not be read: {err}"),
        )),
    }
}

fn normalize_location_path(raw: &str) -> String {
    let mut text = raw.trim().to_string();
    #[cfg(windows)]
    {
        text = text.replace('/', "\\");
        while text.ends_with('\\') {
            let bytes = text.as_bytes();
            // Keep drive roots such as `C:\` and UNC roots usable as typed.
            if bytes.len() <= 1 || (bytes.len() == 3 && bytes[1] == b':') {
                break;
            }
            if text.starts_with(r"\\") && text.matches('\\').count() <= 3 {
                break;
            }
            text.pop();
        }
    }
    #[cfg(not(windows))]
    {
        while text.len() > 1 && text.ends_with('/') {
            text.pop();
        }
    }
    text
}

/// Known sync roots: OneDrive, Dropbox, Google Drive (folder name or env root)
/// and any UNC/network path.
fn detect_sync_root(path: &Path, env: &SetupEnvironment) -> Option<SyncRootMatch> {
    let raw = path.to_string_lossy();
    if is_network_path(&raw) {
        return Some(SyncRootMatch {
            kind: SyncRootKind::Network,
        });
    }

    for component in raw.split(['/', '\\']) {
        let lower = component.trim().to_lowercase();
        if lower.is_empty() {
            continue;
        }
        if let Some(kind) = component_sync_kind(&lower) {
            return Some(SyncRootMatch { kind });
        }
    }

    let normalized = normalize_components(path);
    for root in &env.sync_roots {
        let root_normalized = normalize_components(&root.path);
        if is_within(&normalized, &root_normalized) {
            return Some(SyncRootMatch { kind: root.kind });
        }
    }

    None
}

fn is_network_path(raw: &str) -> bool {
    let trimmed = raw.trim();
    let lower = trimmed.to_lowercase();
    if lower.starts_with(r"\\?\unc\") || lower.starts_with("//?/unc/") {
        return true;
    }
    if let Some(rest) = trimmed.strip_prefix(r"\\?\") {
        return rest.starts_with(r"\\") || rest.starts_with("//");
    }
    if let Some(rest) = trimmed.strip_prefix("//?/") {
        return rest.starts_with(r"\\") || rest.starts_with("//");
    }
    trimmed.starts_with(r"\\") || trimmed.starts_with("//")
}

fn component_sync_kind(lower: &str) -> Option<SyncRootKind> {
    let onedrive = lower == "onedrive"
        || lower.starts_with("onedrive ")
        || lower.starts_with("onedrive-")
        || lower.starts_with("onedrive_");
    if onedrive {
        return Some(SyncRootKind::OneDrive);
    }
    let dropbox = lower == "dropbox"
        || lower.starts_with("dropbox ")
        || lower.starts_with("dropbox-")
        || lower.starts_with("dropbox_");
    if dropbox {
        return Some(SyncRootKind::Dropbox);
    }
    let google_drive = lower == "google drive"
        || lower.starts_with("google drive ")
        || lower.starts_with("google-drive")
        || lower.starts_with("google_drive")
        || lower.starts_with("googledrive");
    if google_drive {
        return Some(SyncRootKind::GoogleDrive);
    }
    None
}

fn normalize_components(path: &Path) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for component in path.components() {
        match component {
            Component::Prefix(prefix) => out.push(format!(
                "prefix:{}",
                prefix.as_os_str().to_string_lossy().to_lowercase()
            )),
            Component::RootDir => out.push("root".to_string()),
            Component::CurDir => {}
            Component::ParentDir => {
                let can_pop = out
                    .last()
                    .map(|last| last != "root" && !last.starts_with("prefix:"))
                    .unwrap_or(false);
                if can_pop {
                    out.pop();
                }
            }
            Component::Normal(name) => {
                let text = name.to_string_lossy();
                #[cfg(windows)]
                out.push(text.to_lowercase());
                #[cfg(not(windows))]
                out.push(text.into_owned());
            }
        }
    }
    out
}

fn is_within(child: &[String], parent: &[String]) -> bool {
    if parent.is_empty() || child.len() < parent.len() {
        return false;
    }
    child[..parent.len()] == *parent
}

fn collect_sync_roots_from_env() -> Vec<SyncRootEnv> {
    let mut roots: Vec<SyncRootEnv> = Vec::new();
    let push_var = |var: &str, kind: SyncRootKind, roots: &mut Vec<SyncRootEnv>| {
        let Some(value) = std::env::var_os(var) else {
            return;
        };
        let text = value.to_string_lossy();
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return;
        }
        let path = PathBuf::from(trimmed);
        if !path.is_absolute() {
            return;
        }
        let normalized = normalize_components(&path);
        if roots
            .iter()
            .any(|existing| normalize_components(&existing.path) == normalized)
        {
            return;
        }
        roots.push(SyncRootEnv { kind, path });
    };

    for var in ["OneDrive", "OneDriveConsumer", "OneDriveCommercial"] {
        push_var(var, SyncRootKind::OneDrive, &mut roots);
    }
    for var in ["Dropbox", "DROPBOX"] {
        push_var(var, SyncRootKind::Dropbox, &mut roots);
    }
    for var in ["GoogleDrive", "GoogleDriveFS", "GOOGLE_DRIVE"] {
        push_var(var, SyncRootKind::GoogleDrive, &mut roots);
    }
    roots
}

fn blocked_message(kind: SyncRootKind, override_rejected: bool) -> String {
    let base = match kind {
        SyncRootKind::Network => {
            "This folder is on a network path. Workspaces on network shares can copy mail data off this PC."
                .to_string()
        }
        other => format!(
            "This folder is inside {}, a cloud-sync location. Workspaces in sync folders can copy mail data to cloud storage.",
            other.label()
        ),
    };
    if override_rejected {
        format!(
            "{base} The override phrase did not match. Type {SYNC_OVERRIDE_PHRASE} exactly to continue anyway."
        )
    } else {
        format!("{base} Choose a local folder, or type {SYNC_OVERRIDE_PHRASE} to override.")
    }
}

fn is_valid_email(address: &str) -> bool {
    if address.is_empty()
        || address
            .chars()
            .any(|ch| ch.is_whitespace() || ch.is_control())
    {
        return false;
    }
    let mut parts = address.split('@');
    let Some(local) = parts.next() else {
        return false;
    };
    let Some(domain) = parts.next() else {
        return false;
    };
    if parts.next().is_some() {
        return false;
    }
    if local.is_empty() || domain.is_empty() {
        return false;
    }
    if local.starts_with('.') || local.ends_with('.') || local.contains("..") {
        return false;
    }
    if !domain.contains('.')
        || domain.starts_with('.')
        || domain.ends_with('.')
        || domain.contains("..")
    {
        return false;
    }
    if domain
        .chars()
        .any(|ch| ch == '/' || ch == '\\' || ch == ':')
    {
        return false;
    }
    if domain.split('.').any(|label| label.is_empty()) {
        return false;
    }
    true
}

/// Current UTC time as an RFC 3339 timestamp (`YYYY-MM-DDTHH:MM:SSZ`).
pub fn utc_timestamp_now() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or(0);
    format_utc_timestamp(seconds)
}

fn format_utc_timestamp(seconds: i64) -> String {
    let days = seconds.div_euclid(86_400);
    let day_seconds = seconds.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    let hour = day_seconds / 3600;
    let minute = (day_seconds % 3600) / 60;
    let second = day_seconds % 60;
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

/// Howard Hinnant's civil-from-days algorithm (days since 1970-01-01).
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (
        if month <= 2 { year + 1 } else { year },
        month as u32,
        day as u32,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_known_utc_timestamps() {
        assert_eq!(format_utc_timestamp(0), "1970-01-01T00:00:00Z");
        assert_eq!(format_utc_timestamp(1_797_322_200), "2026-12-15T08:10:00Z");
    }

    #[test]
    fn validates_basic_latin_and_arabic_addresses() {
        assert!(is_valid_email("abd@example.com"));
        assert!(is_valid_email("منى@example.com"));
        assert!(is_valid_email("mona@مثال.مصر"));
        for bad in [
            "",
            "not-an-email",
            "a@b",
            "@example.com",
            "a@",
            "a b@example.com",
            "a@@example.com",
            "a@.com",
            "a@example..com",
        ] {
            assert!(!is_valid_email(bad), "{bad} should be rejected");
        }
    }

    #[test]
    fn detects_sync_folder_names_case_insensitively() {
        assert_eq!(
            component_sync_kind("onedrive - personal"),
            Some(SyncRootKind::OneDrive)
        );
        assert_eq!(component_sync_kind("dropbox"), Some(SyncRootKind::Dropbox));
        assert_eq!(
            component_sync_kind("google drive"),
            Some(SyncRootKind::GoogleDrive)
        );
        assert_eq!(
            component_sync_kind("googledrivefs"),
            Some(SyncRootKind::GoogleDrive)
        );
        assert_eq!(component_sync_kind("dropboxnotes"), None);
    }
}
