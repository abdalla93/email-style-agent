pub mod analysis;
pub mod answer_bank;
pub mod compat_artifacts;
pub mod composer;
pub mod credential_store;
pub mod draft;
pub mod draft_suggestions;
pub mod email_types;
pub mod free_model;
pub mod index;
pub mod learning;
pub mod lessons;
pub mod nim;
pub mod pilot;
pub mod pipeline;
pub mod prompts;
pub mod provider_profiles;
pub mod provider_routing;
pub mod recipients;
pub mod reply;
pub mod reply_draft;
pub mod restore;
pub mod review;
mod script_helpers;
pub mod source_profiles;
pub mod sources;
pub mod suggestion_feedback;
pub mod testing;
mod validation;
pub mod workspace;

use std::path::Path;

use analysis::AnalysisOutcome;
use composer::OpenCodeComposer;
use credential_store::WindowsCredentialStore;
use free_model::{
    FREE_MODEL_TEST_PROMPT, FreeModelProfile, FreeModelTestOutcome, free_model_profile,
    run_free_model_test, unexpected_failure,
};
use nim::{
    NimKeyStatus, NimTestOutcome, UreqHttpTransport, clear_nim_key, run_nim_test_call,
    save_nim_key, unexpected_nim_failure,
};
use prompts::PromptOutcome;
use provider_profiles::{
    FileSettingsStore, ProviderProfilesView, activate_provider_profile, provider_profiles_view,
    settings_path_in,
};
use provider_routing::RoutedComposer;
use review::{CheckpointOutcome, ReviewErrorCode, ReviewOutcome};
use sources::{
    AddSourceOutcome, ForgetCredentialsOutcome, GraphSignInCancelOutcome, GraphSignInPollOutcome,
    GraphSignInStartOutcome, SourceCredentialsStatusOutcome, SourceErrorCode, SourceImportOutcome,
    SourcePreviewOutcome, SourcesView,
};
use tauri::Emitter;
use tauri::Manager;
use workspace::{DisplayNames, SetupEnvironment, SetupOutcome, SetupSnapshot};

/// Thin Tauri adapter: Settings profile read.
#[tauri::command]
fn get_free_model_profile() -> FreeModelProfile {
    free_model_profile()
}

/// Thin Tauri adapter: Settings → "Test free model".
///
/// Runs the blocking CLI spawn off the UI thread and delegates all parsing and
/// failure mapping to the core workflow.
#[tauri::command]
async fn test_free_model() -> FreeModelTestOutcome {
    let result = tauri::async_runtime::spawn_blocking(|| {
        let composer = OpenCodeComposer::default();
        run_free_model_test(&composer, FREE_MODEL_TEST_PROMPT)
    })
    .await;

    match result {
        Ok(outcome) => outcome,
        Err(err) => unexpected_failure(format!("free model test task failed: {err}")),
    }
}

fn setup_environment(app: &tauri::AppHandle) -> Result<SetupEnvironment, String> {
    let config_dir = app
        .path()
        .app_config_dir()
        .map_err(|err| format!("Could not resolve the app config folder: {err}"))?;
    Ok(SetupEnvironment::for_app(settings_path_in(&config_dir)))
}

/// Thin Tauri adapter: startup Workspace/setup snapshot.
/// Opening a completed Workspace regenerates its compatibility artifacts from
/// the resolved prompt sources (best effort; conflicts are surfaced in the
/// Prompt editor).
#[tauri::command]
fn get_setup_snapshot(app: tauri::AppHandle) -> Result<SetupSnapshot, String> {
    let env = setup_environment(&app)?;
    let snapshot = workspace::load_setup_snapshot(&env);
    if snapshot.setup_complete
        && let Some(path) = snapshot.workspace_path.as_deref()
    {
        let workspace = std::path::Path::new(path);
        if workspace.is_dir() {
            let _ = prompts::load_prompt_workspace(workspace);
        }
    }
    Ok(snapshot)
}

/// Thin Tauri adapter: wizard step 1 (Workspace location + sync-root guard).
#[tauri::command]
fn submit_workspace_location(
    app: tauri::AppHandle,
    path: String,
    override_phrase: Option<String>,
) -> Result<SetupOutcome, String> {
    let env = setup_environment(&app)?;
    let now = workspace::utc_timestamp_now();
    Ok(workspace::submit_workspace_location(
        &env,
        &now,
        &path,
        override_phrase.as_deref(),
    ))
}

/// Thin Tauri adapter: wizard step 2 (display names).
#[tauri::command]
fn submit_setup_names(app: tauri::AppHandle, names: DisplayNames) -> Result<SetupOutcome, String> {
    let env = setup_environment(&app)?;
    let now = workspace::utc_timestamp_now();
    Ok(workspace::submit_setup_names(&env, &now, names))
}

/// Thin Tauri adapter: wizard step 3 (sending addresses).
#[tauri::command]
fn submit_setup_addresses(
    app: tauri::AppHandle,
    addresses: Vec<String>,
) -> Result<SetupOutcome, String> {
    let env = setup_environment(&app)?;
    let now = workspace::utc_timestamp_now();
    Ok(workspace::submit_setup_addresses(&env, &now, addresses))
}

/// Thin Tauri adapter: wizard step 4 (create the Workspace structure).
#[tauri::command]
fn complete_workspace_setup(app: tauri::AppHandle) -> Result<SetupOutcome, String> {
    let env = setup_environment(&app)?;
    let now = workspace::utc_timestamp_now();
    let outcome = workspace::complete_setup(&env, &now);
    if let SetupOutcome::Updated { snapshot } = &outcome
        && snapshot.setup_complete
        && let Some(path) = snapshot.workspace_path.as_deref()
    {
        let workspace = std::path::Path::new(path);
        if workspace.is_dir() {
            let _ = prompts::load_prompt_workspace(workspace);
        }
    }
    Ok(outcome)
}

fn prompt_workspace_from_app(app: &tauri::AppHandle) -> Result<std::path::PathBuf, String> {
    let env = setup_environment(app)?;
    let snapshot = workspace::load_setup_snapshot(&env);
    if !snapshot.setup_complete {
        return Err(snapshot.problem.unwrap_or_else(|| {
            "Finish setting up your folder before editing AI instructions.".to_string()
        }));
    }
    let Some(path) = snapshot.workspace_path else {
        return Err("Choose your folder before editing AI instructions.".to_string());
    };
    let workspace = std::path::PathBuf::from(&path);
    if !workspace.is_dir() {
        return Err(format!("Your folder couldn't be found: {path}"));
    }
    Ok(workspace)
}

/// Thin Tauri adapter: Prompt editor read (also regenerates compatibility files).
#[tauri::command]
fn get_prompt_workspace(app: tauri::AppHandle) -> PromptOutcome {
    match prompt_workspace_from_app(&app) {
        Ok(workspace) => PromptOutcome::Updated {
            view: prompts::load_prompt_workspace(&workspace),
        },
        Err(message) => PromptOutcome::Failed { message },
    }
}

/// Thin Tauri adapter: save a per-Workspace prompt override and regenerate.
#[tauri::command]
fn save_prompt_override(app: tauri::AppHandle, key: String, template: String) -> PromptOutcome {
    match prompt_workspace_from_app(&app) {
        Ok(workspace) => prompts::save_prompt_override(&workspace, &key, &template),
        Err(message) => PromptOutcome::Failed { message },
    }
}

/// Thin Tauri adapter: reset a prompt override to the App default and regenerate.
#[tauri::command]
fn reset_prompt_override(app: tauri::AppHandle, key: String) -> PromptOutcome {
    match prompt_workspace_from_app(&app) {
        Ok(workspace) => prompts::reset_prompt_override(&workspace, &key),
        Err(message) => PromptOutcome::Failed { message },
    }
}

fn app_settings_store(app: &tauri::AppHandle) -> FileSettingsStore {
    let config_dir = app.path().app_config_dir().unwrap_or_else(|_| {
        std::env::temp_dir()
            .join("email-style-agent")
            .join("config")
    });
    FileSettingsStore::new(settings_path_in(&config_dir))
}

/// Thin Tauri adapter: Settings Provider profile list + active profile + key status.
#[tauri::command]
fn get_provider_profiles(app: tauri::AppHandle) -> ProviderProfilesView {
    let settings = app_settings_store(&app);
    let credentials = WindowsCredentialStore::new();
    provider_profiles_view(&settings, &credentials)
}

/// Thin Tauri adapter: explicit Provider profile switch, persisted in app settings.
#[tauri::command]
fn set_active_profile(
    profile_id: String,
    app: tauri::AppHandle,
) -> Result<ProviderProfilesView, String> {
    let settings = app_settings_store(&app);
    let credentials = WindowsCredentialStore::new();
    activate_provider_profile(&profile_id, &settings, &credentials).map_err(|err| err.to_string())
}

/// Thin Tauri adapter: store a pasted nvapi- key in Windows Credential Manager.
/// The response never echoes the key.
#[tauri::command]
fn save_nim_api_key(api_key: String) -> Result<NimKeyStatus, String> {
    let credentials = WindowsCredentialStore::new();
    save_nim_key(&credentials, &api_key).map_err(|err| err.message)
}

/// Thin Tauri adapter: remove the saved NVIDIA NIM key.
#[tauri::command]
fn clear_nim_api_key() -> Result<NimKeyStatus, String> {
    let credentials = WindowsCredentialStore::new();
    clear_nim_key(&credentials).map_err(|err| err.message)
}

/// Thin Tauri adapter: Settings → "Test NIM fallback".
///
/// Runs the direct HTTPS call off the UI thread and delegates request building,
/// parsing, and failure mapping to the core workflow.
#[tauri::command]
async fn test_nim_model() -> NimTestOutcome {
    let result = tauri::async_runtime::spawn_blocking(|| {
        let http = UreqHttpTransport::new();
        let credentials = WindowsCredentialStore::new();
        run_nim_test_call(&http, &credentials, FREE_MODEL_TEST_PROMPT)
    })
    .await;

    match result {
        Ok(outcome) => outcome,
        Err(err) => unexpected_nim_failure(format!("NIM test task failed: {err}")),
    }
}

fn pipeline_paths(app: &tauri::AppHandle) -> pipeline::PipelinePaths {
    let resource_dir = app.path().resource_dir().ok();
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mode = if cfg!(debug_assertions) {
        pipeline::PipelineMode::Dev
    } else {
        pipeline::PipelineMode::Packaged
    };
    pipeline::PipelinePaths::new(pipeline::resolve_pipeline_root(
        mode,
        resource_dir.as_deref(),
        manifest_dir,
    ))
}

/// Thin Tauri adapter: Diagnostics bundle status (interpreter, wheels, scripts).
#[tauri::command]
fn get_pipeline_bundle(app: tauri::AppHandle) -> pipeline::PipelineBundleView {
    pipeline::bundle_view(&pipeline_paths(&app))
}

/// Thin Tauri adapter: Diagnostics → run the pipeline test suite and smoke roundtrip.
#[tauri::command]
async fn run_pipeline_diagnostics(app: tauri::AppHandle) -> pipeline::PipelineDiagnosticsOutcome {
    let paths = pipeline_paths(&app);
    let workspace_path = setup_environment(&app).ok().and_then(|env| {
        let snapshot = workspace::load_setup_snapshot(&env);
        if snapshot.setup_complete && snapshot.workspace_exists {
            snapshot.workspace_path
        } else {
            None
        }
    });
    let Some(workspace_path) = workspace_path else {
        return pipeline::PipelineDiagnosticsOutcome::Failure {
            code: pipeline::PipelineFailureCode::WorkspaceMissing,
            title: "Your folder isn't ready yet".to_string(),
            message: "Finish setting up your folder before running pipeline diagnostics."
                .to_string(),
            hint: "Finish setting up your folder, then run diagnostics again.".to_string(),
            missing: Vec::new(),
        };
    };

    let result = tauri::async_runtime::spawn_blocking(move || {
        pipeline::run_diagnostics(&paths, Path::new(&workspace_path))
    })
    .await;

    match result {
        Ok(outcome) => outcome,
        Err(_) => pipeline::PipelineDiagnosticsOutcome::Failure {
            code: pipeline::PipelineFailureCode::InvocationFailed,
            title: "Pipeline could not start".to_string(),
            message: "The diagnostics task did not complete.".to_string(),
            hint: pipeline::VENDOR_HINT.to_string(),
            missing: Vec::new(),
        },
    }
}

fn pilot_workspace_from_app(app: &tauri::AppHandle) -> Result<std::path::PathBuf, String> {
    let env = setup_environment(app)?;
    let snapshot = workspace::load_setup_snapshot(&env);
    if !snapshot.setup_complete {
        return Err(snapshot.problem.unwrap_or_else(|| {
            "Finish setting up your folder before trying a few emails.".to_string()
        }));
    }
    let Some(path) = snapshot.workspace_path else {
        return Err("Choose your folder before trying a few emails.".to_string());
    };
    let workspace = std::path::PathBuf::from(&path);
    if !workspace.is_dir() {
        return Err(
            "Your folder couldn't be found. Choose a valid folder and try again.".to_string(),
        );
    }
    Ok(workspace)
}

/// Thin Tauri adapter: Stage 2 → "Run pilot" (~50 random imported emails).
///
/// Runs the pipeline tests, parse/redact/audit scripts, and returns only
/// aggregate counts and redacted samples. Raw mail stays in the Private Zone.
#[tauri::command]
async fn run_pilot(app: tauri::AppHandle) -> pilot::PilotOutcome {
    let workspace = match pilot_workspace_from_app(&app) {
        Ok(path) => path,
        Err(message) => {
            return pilot::failure_with_message(pilot::PilotErrorCode::WorkspaceMissing, message);
        }
    };
    let paths = pipeline_paths(&app);
    let result =
        tauri::async_runtime::spawn_blocking(move || pilot::run_default_pilot(&paths, &workspace))
            .await;
    match result {
        Ok(outcome) => outcome,
        Err(_) => pilot::unexpected_failure(),
    }
}

fn review_workspace_from_app(app: &tauri::AppHandle) -> Result<std::path::PathBuf, String> {
    let env = setup_environment(app)?;
    let snapshot = workspace::load_setup_snapshot(&env);
    if !snapshot.setup_complete {
        return Err(snapshot.problem.unwrap_or_else(|| {
            "Finish setting up your folder before checking what's hidden.".to_string()
        }));
    }
    let Some(path) = snapshot.workspace_path else {
        return Err("Choose your folder before checking what's hidden.".to_string());
    };
    let workspace = std::path::PathBuf::from(&path);
    if !workspace.is_dir() {
        return Err(
            "Your folder couldn't be found. Choose a valid folder and try again.".to_string(),
        );
    }
    Ok(workspace)
}

/// Thin Tauri adapter: load the in-app redaction review snapshot (raw-vs-
/// redacted viewer, unknown-name candidates, names map, pilot summary, latest
/// audit/redaction state, full-run report, and Checkpoint 1 record).
#[tauri::command]
fn get_redaction_review(app: tauri::AppHandle) -> ReviewOutcome {
    match review_workspace_from_app(&app) {
        Ok(workspace) => review::get_review_snapshot(&workspace),
        Err(message) => {
            review::review_failure_with_message(ReviewErrorCode::WorkspaceMissing, message)
        }
    }
}

/// Thin Tauri adapter: add a name or alias to the Private Zone names map and
/// re-run redaction + audit over the parsed pilot data.
#[tauri::command]
async fn add_private_name(app: tauri::AppHandle, name: String) -> ReviewOutcome {
    let workspace = match review_workspace_from_app(&app) {
        Ok(path) => path,
        Err(message) => {
            return review::review_failure_with_message(ReviewErrorCode::WorkspaceMissing, message);
        }
    };
    let paths = pipeline_paths(&app);
    let result = tauri::async_runtime::spawn_blocking(move || {
        review::add_name_and_rerun(
            &paths,
            &workspace,
            &name,
            review::REVIEW_TIMEOUT,
            review::REVIEW_TIMEOUT,
        )
    })
    .await;
    match result {
        Ok(outcome) => outcome,
        Err(_) => review::review_unexpected_failure(),
    }
}

/// Thin Tauri adapter: re-run redaction + audit over the parsed pilot data and
/// return the refreshed review snapshot.
#[tauri::command]
async fn rerun_redaction(app: tauri::AppHandle) -> ReviewOutcome {
    let workspace = match review_workspace_from_app(&app) {
        Ok(path) => path,
        Err(message) => {
            return review::review_failure_with_message(ReviewErrorCode::WorkspaceMissing, message);
        }
    };
    let paths = pipeline_paths(&app);
    let result = tauri::async_runtime::spawn_blocking(move || {
        review::rerun_redaction(
            &paths,
            &workspace,
            review::REVIEW_TIMEOUT,
            review::REVIEW_TIMEOUT,
        )
    })
    .await;
    match result {
        Ok(outcome) => outcome,
        Err(_) => review::review_unexpected_failure(),
    }
}

/// Thin Tauri adapter: approve Checkpoint 1 and run the full redaction
/// pipeline over all imported mail, holding out ~10% of threads with a
/// recorded seed.
#[tauri::command]
async fn approve_checkpoint1(app: tauri::AppHandle, seed: Option<u64>) -> CheckpointOutcome {
    let workspace = match review_workspace_from_app(&app) {
        Ok(path) => path,
        Err(message) => {
            return review::checkpoint_failure_with_message(
                ReviewErrorCode::WorkspaceMissing,
                message,
            );
        }
    };
    let paths = pipeline_paths(&app);
    let now = workspace::utc_timestamp_now();
    let result = tauri::async_runtime::spawn_blocking(move || {
        review::approve_checkpoint1_defaults(&paths, &workspace, seed, &now)
    })
    .await;
    match result {
        Ok(outcome) => outcome,
        Err(_) => review::checkpoint_unexpected_failure(),
    }
}

fn source_workspace_from_app(app: &tauri::AppHandle) -> Result<std::path::PathBuf, String> {
    let env = setup_environment(app)?;
    let snapshot = workspace::load_setup_snapshot(&env);
    if !snapshot.setup_complete {
        return Err(snapshot
            .problem
            .unwrap_or_else(|| "Finish setting up your folder before adding mail.".to_string()));
    }
    let Some(path) = snapshot.workspace_path else {
        return Err("Choose your folder before adding mail.".to_string());
    };
    let workspace = std::path::PathBuf::from(&path);
    if !workspace.is_dir() {
        return Err(format!("Your folder couldn't be found: {path}"));
    }
    Ok(workspace)
}

fn preview_setup_failure() -> SourcePreviewOutcome {
    let code = SourceErrorCode::SetupMissing;
    let (title, message, hint) = code.presentation();
    SourcePreviewOutcome::Error {
        code,
        title: title.to_string(),
        message: message.to_string(),
        hint: hint.to_string(),
    }
}

fn import_setup_failure() -> SourceImportOutcome {
    let code = SourceErrorCode::SetupMissing;
    let (title, message, hint) = code.presentation();
    SourceImportOutcome::Error {
        code,
        title: title.to_string(),
        message: message.to_string(),
        hint: hint.to_string(),
    }
}

/// Thin Tauri adapter: Mail sources list (providers + registered Sources).
#[tauri::command]
fn get_sources(app: tauri::AppHandle) -> SourcesView {
    match source_workspace_from_app(&app) {
        Ok(workspace) => {
            let credentials = WindowsCredentialStore::new();
            sources::sources_view_with_credentials(&workspace, &credentials)
        }
        Err(message) => SourcesView {
            providers: sources::provider_catalog(),
            sources: Vec::new(),
            problem: Some(message),
        },
    }
}

/// Thin Tauri adapter: discover default local Thunderbird profiles on Windows
/// (profiles.ini / standard Profiles folders). Read-only and secret-free.
#[tauri::command]
fn discover_thunderbird_profiles() -> sources::ThunderbirdDiscoveryView {
    sources::discover_thunderbird_profiles(&sources::ThunderbirdProfileDiscovery::for_current_user())
}

/// Thin Tauri adapter: "Add source" → register a Source with a stable id.
#[tauri::command]
fn add_source(app: tauri::AppHandle, source_type: String, label: String) -> AddSourceOutcome {
    match source_workspace_from_app(&app) {
        Ok(workspace) => sources::add_source(
            &workspace,
            &workspace::utc_timestamp_now(),
            &source_type,
            &label,
        ),
        Err(message) => AddSourceOutcome::Failed { message },
    }
}

/// Thin Tauri adapter: inspect a Source Type input and list candidates.
#[tauri::command]
async fn preview_source(
    app: tauri::AppHandle,
    source_type: String,
    options: sources::SourceOptions,
) -> SourcePreviewOutcome {
    let workspace = match source_workspace_from_app(&app) {
        Ok(path) => path,
        Err(_) => return preview_setup_failure(),
    };
    let graph_auth = app.state::<sources::GraphAuthState>().inner().clone();
    let adapters = sources::SourceAdapterRegistry::with_builtin_adapters_with_graph_auth(
        pipeline_paths(&app),
        graph_auth,
    );
    let credentials = WindowsCredentialStore::new();
    let result = tauri::async_runtime::spawn_blocking(move || {
        sources::preview_source_with_credentials(
            &workspace,
            &adapters,
            &credentials,
            &source_type,
            &options,
        )
    })
    .await;
    match result {
        Ok(outcome) => outcome,
        Err(_) => {
            let code = SourceErrorCode::AdapterFailed;
            let (title, message, hint) = code.presentation();
            SourcePreviewOutcome::Error {
                code,
                title: title.to_string(),
                message: message.to_string(),
                hint: hint.to_string(),
            }
        }
    }
}

/// Thin Tauri adapter: confirm candidates and convert Sent mail into .eml files.
#[tauri::command]
async fn import_source(
    app: tauri::AppHandle,
    source_id: String,
    options: sources::SourceOptions,
    selection: Vec<String>,
) -> SourceImportOutcome {
    let workspace = match source_workspace_from_app(&app) {
        Ok(path) => path,
        Err(_) => return import_setup_failure(),
    };
    let graph_auth = app.state::<sources::GraphAuthState>().inner().clone();
    let adapters = sources::SourceAdapterRegistry::with_builtin_adapters_with_graph_auth(
        pipeline_paths(&app),
        graph_auth,
    );
    let credentials = WindowsCredentialStore::new();
    let now = workspace::utc_timestamp_now();
    let result = tauri::async_runtime::spawn_blocking(move || {
        sources::import_source_with_credentials(
            &workspace,
            &adapters,
            &credentials,
            &now,
            &source_id,
            &options,
            &selection,
        )
    })
    .await;
    match result {
        Ok(outcome) => outcome,
        Err(_) => import_setup_failure(),
    }
}

/// Thin Tauri adapter: Import again for an existing Source using a fresh
/// Adapter input/selection, keeping the same source_id and updating the record
/// only after atomic replacement succeeds.
#[tauri::command]
async fn reimport_source(
    app: tauri::AppHandle,
    source_id: String,
    label: String,
    options: sources::SourceOptions,
    selection: Vec<String>,
) -> SourceImportOutcome {
    let workspace = match source_workspace_from_app(&app) {
        Ok(path) => path,
        Err(_) => return import_setup_failure(),
    };
    let graph_auth = app.state::<sources::GraphAuthState>().inner().clone();
    let adapters = sources::SourceAdapterRegistry::with_builtin_adapters_with_graph_auth(
        pipeline_paths(&app),
        graph_auth,
    );
    let credentials = WindowsCredentialStore::new();
    let now = workspace::utc_timestamp_now();
    let result = tauri::async_runtime::spawn_blocking(move || {
        sources::reimport_source_with_credentials(
            &workspace,
            &adapters,
            &credentials,
            &now,
            &source_id,
            &label,
            &options,
            &selection,
        )
    })
    .await;
    match result {
        Ok(outcome) => outcome,
        Err(_) => import_setup_failure(),
    }
}

fn source_credentials_setup_error() -> (SourceErrorCode, String, String, String) {
    let code = SourceErrorCode::SetupMissing;
    let (title, message, hint) = code.presentation();
    (
        code,
        title.to_string(),
        message.to_string(),
        hint.to_string(),
    )
}

/// Thin Tauri adapter: report whether a Network Source has saved credentials.
#[tauri::command]
fn get_source_credentials_status(
    app: tauri::AppHandle,
    source_id: String,
) -> SourceCredentialsStatusOutcome {
    let workspace = match source_workspace_from_app(&app) {
        Ok(workspace) => workspace,
        Err(_) => {
            let (code, title, message, hint) = source_credentials_setup_error();
            return SourceCredentialsStatusOutcome::Error {
                code,
                title,
                message,
                hint,
            };
        }
    };
    let credentials = WindowsCredentialStore::new();
    sources::source_credentials_status(&workspace, &credentials, &source_id)
}

/// Thin Tauri adapter: Forget credentials for a Network Source (idempotent).
#[tauri::command]
fn forget_source_credentials(app: tauri::AppHandle, source_id: String) -> ForgetCredentialsOutcome {
    let workspace = match source_workspace_from_app(&app) {
        Ok(workspace) => workspace,
        Err(_) => {
            let (code, title, message, hint) = source_credentials_setup_error();
            return ForgetCredentialsOutcome::Error {
                code,
                title,
                message,
                hint,
            };
        }
    };
    let credentials = WindowsCredentialStore::new();
    let outcome = sources::forget_source_credentials(&workspace, &credentials, &source_id);
    if matches!(&outcome, ForgetCredentialsOutcome::Forgotten { .. }) {
        app.state::<sources::GraphAuthState>()
            .inner()
            .clear_pending_rotation(&source_id);
    }
    outcome
}

fn graph_start_failure() -> GraphSignInStartOutcome {
    let code = SourceErrorCode::SetupMissing;
    let (title, message, hint) = code.presentation_for(sources::PROVIDER_MICROSOFT_GRAPH);
    GraphSignInStartOutcome::Error {
        code,
        title: title.to_string(),
        message: message.to_string(),
        hint: hint.to_string(),
    }
}

fn graph_poll_failure(code: SourceErrorCode) -> GraphSignInPollOutcome {
    let (title, message, hint) = code.presentation_for(sources::PROVIDER_MICROSOFT_GRAPH);
    GraphSignInPollOutcome::Error {
        code,
        title: title.to_string(),
        message: message.to_string(),
        hint: hint.to_string(),
    }
}

/// Thin Tauri adapter: start Microsoft Graph device-code sign-in for a
/// user-supplied Entra application client ID.
#[tauri::command]
async fn start_graph_sign_in(app: tauri::AppHandle, client_id: String) -> GraphSignInStartOutcome {
    let workspace = match source_workspace_from_app(&app) {
        Ok(path) => path,
        Err(_) => return graph_start_failure(),
    };
    let auth = app.state::<sources::GraphAuthState>().inner().clone();
    let adapter = sources::GraphSourceAdapter::with_auth(pipeline_paths(&app), auth);
    let result =
        tauri::async_runtime::spawn_blocking(move || adapter.start_sign_in(&workspace, &client_id))
            .await;
    match result {
        Ok(outcome) => outcome,
        Err(_) => graph_start_failure(),
    }
}

/// Thin Tauri adapter: start device-code sign-in again for a registered
/// Microsoft Graph Source using its stored client ID profile.
#[tauri::command]
async fn start_graph_reauth(app: tauri::AppHandle, source_id: String) -> GraphSignInStartOutcome {
    let workspace = match source_workspace_from_app(&app) {
        Ok(path) => path,
        Err(_) => return graph_start_failure(),
    };
    let auth = app.state::<sources::GraphAuthState>().inner().clone();
    let adapter = sources::GraphSourceAdapter::with_auth(pipeline_paths(&app), auth);
    let result = tauri::async_runtime::spawn_blocking(move || {
        adapter.start_sign_in_for_source(&workspace, &source_id)
    })
    .await;
    match result {
        Ok(outcome) => outcome,
        Err(_) => graph_start_failure(),
    }
}

/// Thin Tauri adapter: poll one pending Microsoft Graph device-code sign-in.
#[tauri::command]
async fn poll_graph_sign_in(app: tauri::AppHandle, sign_in_id: String) -> GraphSignInPollOutcome {
    let workspace = match source_workspace_from_app(&app) {
        Ok(path) => path,
        Err(_) => return graph_poll_failure(SourceErrorCode::SetupMissing),
    };
    let auth = app.state::<sources::GraphAuthState>().inner().clone();
    let adapter = sources::GraphSourceAdapter::with_auth(pipeline_paths(&app), auth);
    let result =
        tauri::async_runtime::spawn_blocking(move || adapter.poll_sign_in(&workspace, &sign_in_id))
            .await;
    match result {
        Ok(outcome) => outcome,
        Err(_) => graph_poll_failure(SourceErrorCode::AdapterFailed),
    }
}

/// Thin Tauri adapter: cancel a pending device-code sign-in and drop its
/// in-memory tokens.
#[tauri::command]
fn cancel_graph_sign_in(app: tauri::AppHandle, sign_in_id: String) -> GraphSignInCancelOutcome {
    app.state::<sources::GraphAuthState>()
        .inner()
        .cancel_sign_in(&sign_in_id)
}

/// Thin Tauri adapter: cancel one Source's unconfirmed preview and drop any
/// in-memory rotated refresh token that preview did not persist.
#[tauri::command]
fn cancel_graph_preview(app: tauri::AppHandle, source_id: String) {
    app.state::<sources::GraphAuthState>()
        .inner()
        .clear_pending_rotation(&source_id);
}

fn verification_host_allowed(host: &str) -> bool {
    let host = host.trim().to_ascii_lowercase();
    host == "microsoft.com"
        || host.ends_with(".microsoft.com")
        || host == "microsoftonline.com"
        || host.ends_with(".microsoftonline.com")
        || host == "live.com"
        || host.ends_with(".live.com")
}

/// Thin Tauri adapter: open the Microsoft verification page in the user's
/// default browser (https Microsoft hosts only; no shell interpolation).
#[tauri::command]
fn open_external_url(url: String) -> Result<(), String> {
    let trimmed = url.trim();
    if !trimmed.starts_with("https://")
        || trimmed.len() > 2048
        || trimmed
            .chars()
            .any(|ch| ch.is_control() || ch.is_whitespace())
    {
        return Err("Only an https Microsoft verification link can be opened.".to_string());
    }
    let without_scheme = &trimmed["https://".len()..];
    let authority = without_scheme
        .split(['/', '?', '#'])
        .next()
        .unwrap_or_default();
    let host = authority
        .split('@')
        .next_back()
        .unwrap_or_default()
        .split(':')
        .next()
        .unwrap_or_default();
    if host.is_empty() || !verification_host_allowed(host) {
        return Err("Only a Microsoft verification link can be opened.".to_string());
    }
    #[cfg(windows)]
    {
        std::process::Command::new("rundll32")
            .args(["url.dll,FileProtocolHandler", trimmed])
            .spawn()
            .map(|_| ())
            .map_err(|_| "The default browser could not be opened.".to_string())
    }
    #[cfg(not(windows))]
    {
        Err("Opening a browser is only available on Windows.".to_string())
    }
}

fn index_workspace_from_app(app: &tauri::AppHandle) -> Result<std::path::PathBuf, String> {
    let env = setup_environment(app)?;
    let snapshot = workspace::load_setup_snapshot(&env);
    if !snapshot.setup_complete {
        return Err(snapshot.problem.unwrap_or_else(|| {
            "Finish setting up your folder before setting up search.".to_string()
        }));
    }
    let Some(path) = snapshot.workspace_path else {
        return Err("Choose your folder before setting up search.".to_string());
    };
    let workspace = std::path::PathBuf::from(&path);
    if !workspace.is_dir() {
        return Err(
            "Your folder couldn't be found. Choose a valid folder and try again.".to_string(),
        );
    }
    Ok(workspace)
}

fn index_cache_dir_from_app(app: &tauri::AppHandle) -> std::path::PathBuf {
    let fallback_base = app
        .path()
        .app_local_data_dir()
        .unwrap_or_else(|_| std::env::temp_dir().join("email-style-agent"));
    index::resolve_model_cache_dir(None, &fallback_base)
}

/// Thin Tauri adapter: Index screen snapshot (model catalog, approval state,
/// model cache readiness, built index state). Never downloads anything.
#[tauri::command]
fn get_index_snapshot(app: tauri::AppHandle) -> Result<index::IndexSnapshot, String> {
    let workspace = index_workspace_from_app(&app)?;
    let cache_dir = index_cache_dir_from_app(&app);
    Ok(index::get_index_snapshot(&workspace, &cache_dir))
}

/// Thin Tauri adapter: explicit embedding model approval + download.
#[tauri::command]
async fn approve_embedding_model(app: tauri::AppHandle) -> index::EmbeddingDecisionOutcome {
    let workspace = match index_workspace_from_app(&app) {
        Ok(path) => path,
        Err(message) => {
            return index::embedding_failure_with_message(
                index::IndexErrorCode::WorkspaceMissing,
                message,
            );
        }
    };
    let cache_dir = index_cache_dir_from_app(&app);
    let paths = pipeline_paths(&app);
    let now = workspace::utc_timestamp_now();
    let progress_app = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        index::approve_embedding_model(&paths, &workspace, &cache_dir, &now, move |progress| {
            let _ = progress_app.emit("index-progress", progress);
        })
    })
    .await;
    match result {
        Ok(outcome) => outcome,
        Err(_) => index::embedding_failure(index::IndexErrorCode::InvocationFailed),
    }
}

/// Thin Tauri adapter: refuse embeddings, record the choice, and leave the
/// app usable with a keyword-only index.
#[tauri::command]
fn refuse_embedding_model(app: tauri::AppHandle) -> index::EmbeddingDecisionOutcome {
    let workspace = match index_workspace_from_app(&app) {
        Ok(path) => path,
        Err(message) => {
            return index::embedding_failure_with_message(
                index::IndexErrorCode::WorkspaceMissing,
                message,
            );
        }
    };
    let cache_dir = index_cache_dir_from_app(&app);
    let now = workspace::utc_timestamp_now();
    index::refuse_embedding_model(&workspace, &cache_dir, &now)
}

/// Thin Tauri adapter: build the hybrid index over Safe Zone text.
#[tauri::command]
async fn build_index(app: tauri::AppHandle) -> index::BuildIndexOutcome {
    let workspace = match index_workspace_from_app(&app) {
        Ok(path) => path,
        Err(message) => {
            return index::build_failure_with_message(
                index::IndexErrorCode::WorkspaceMissing,
                message,
            );
        }
    };
    let cache_dir = index_cache_dir_from_app(&app);
    let paths = pipeline_paths(&app);
    let now = workspace::utc_timestamp_now();
    let progress_app = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        index::build_index(
            &paths,
            &workspace,
            &cache_dir,
            index::EmbedderMode::Real,
            &now,
            move |progress| {
                let _ = progress_app.emit("index-progress", progress);
            },
        )
    })
    .await;
    match result {
        Ok(outcome) => outcome,
        Err(_) => index::build_failure(index::IndexErrorCode::InvocationFailed),
    }
}

/// Thin Tauri adapter: retrieval test box (filters, redacted exemplars, ids,
/// assembled context). Retrieval always excludes holdout rows.
#[tauri::command]
async fn retrieve_index(
    app: tauri::AppHandle,
    request: index::RetrieveRequest,
) -> index::RetrieveOutcome {
    let workspace = match index_workspace_from_app(&app) {
        Ok(path) => path,
        Err(message) => {
            return index::retrieve_failure_with_message(
                index::IndexErrorCode::WorkspaceMissing,
                message,
            );
        }
    };
    let cache_dir = index_cache_dir_from_app(&app);
    let paths = pipeline_paths(&app);
    let result = tauri::async_runtime::spawn_blocking(move || {
        index::retrieve_index(
            &paths,
            &workspace,
            &cache_dir,
            &request,
            index::EmbedderMode::Real,
            None,
        )
    })
    .await;
    match result {
        Ok(outcome) => outcome,
        Err(_) => index::retrieve_failure(index::IndexErrorCode::InvocationFailed),
    }
}

fn analysis_workspace_from_app(app: &tauri::AppHandle) -> Result<std::path::PathBuf, String> {
    let env = setup_environment(app)?;
    let snapshot = workspace::load_setup_snapshot(&env);
    if !snapshot.setup_complete {
        return Err(snapshot.problem.unwrap_or_else(|| {
            "Finish setting up your folder before learning your writing style.".to_string()
        }));
    }
    let Some(path) = snapshot.workspace_path else {
        return Err("Choose your folder before learning your writing style.".to_string());
    };
    let workspace = std::path::PathBuf::from(&path);
    if !workspace.is_dir() {
        return Err(
            "Your folder couldn't be found. Choose a valid folder and try again.".to_string(),
        );
    }
    Ok(workspace)
}

fn reply_workspace_from_app(app: &tauri::AppHandle) -> Result<std::path::PathBuf, String> {
    let env = setup_environment(app)?;
    let snapshot = workspace::load_setup_snapshot(&env);
    if !snapshot.setup_complete {
        return Err(snapshot.problem.unwrap_or_else(|| {
            "Finish setting up your folder before replying to an email.".to_string()
        }));
    }
    let Some(path) = snapshot.workspace_path else {
        return Err("Choose your folder before replying to an email.".to_string());
    };
    let workspace = std::path::PathBuf::from(&path);
    if !workspace.is_dir() {
        return Err(
            "Your folder couldn't be found. Choose a valid folder and try again.".to_string(),
        );
    }
    Ok(workspace)
}

/// Thin Tauri adapter: Analyze screen snapshot (stats, thin-data state, Style
/// Profiles). Never reads the Private Zone.
#[tauri::command]
fn get_analysis_snapshot(app: tauri::AppHandle) -> Result<analysis::AnalysisSnapshot, String> {
    let workspace = analysis_workspace_from_app(&app)?;
    Ok(analysis::get_analysis_snapshot(&workspace))
}

/// Thin Tauri adapter: Run analysis (full or quick): deterministic stats +
/// seeded stratified samples + per-language Style Profiles via the Composer.
#[tauri::command]
async fn run_analysis(app: tauri::AppHandle, mode: String, seed: Option<u64>) -> AnalysisOutcome {
    let workspace = match analysis_workspace_from_app(&app) {
        Ok(path) => path,
        Err(message) => {
            return analysis::failure_with_message(
                analysis::AnalysisErrorCode::WorkspaceMissing,
                message,
            );
        }
    };
    let Some(mode) = analysis::AnalysisMode::parse(&mode) else {
        return analysis::failure(analysis::AnalysisErrorCode::InvalidRequest);
    };
    let paths = pipeline_paths(&app);
    let settings = app_settings_store(&app);
    let now = workspace::utc_timestamp_now();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let free = OpenCodeComposer::default();
        let credentials = WindowsCredentialStore::new();
        let http = UreqHttpTransport::new();
        let composer = RoutedComposer::new(&settings, &credentials, &http, &free);
        analysis::run_analysis(&composer, &paths, &workspace, mode, seed, &now)
    })
    .await;
    match result {
        Ok(outcome) => outcome,
        Err(_) => analysis::failure(analysis::AnalysisErrorCode::InvocationFailed),
    }
}

fn recipients_workspace_from_app(app: &tauri::AppHandle) -> Result<std::path::PathBuf, String> {
    let env = setup_environment(app)?;
    let snapshot = workspace::load_setup_snapshot(&env);
    if !snapshot.setup_complete {
        return Err(snapshot.problem.unwrap_or_else(|| {
            "Finish setting up your folder before adding people you email.".to_string()
        }));
    }
    let Some(path) = snapshot.workspace_path else {
        return Err("Choose your folder before adding people you email.".to_string());
    };
    let workspace = std::path::PathBuf::from(&path);
    if !workspace.is_dir() {
        return Err(
            "Your folder couldn't be found. Choose a valid folder and try again.".to_string(),
        );
    }
    Ok(workspace)
}

/// Thin Tauri adapter: Recipients screen snapshot (categories, aliases,
/// evidence, people notes, Markdown). Reads Safe Zone profile files only.
#[tauri::command]
fn get_recipients_snapshot(
    app: tauri::AppHandle,
) -> Result<recipients::RecipientsSnapshot, String> {
    let workspace = recipients_workspace_from_app(&app)?;
    Ok(recipients::get_recipients_snapshot(&workspace))
}

/// Thin Tauri adapter: infer Recipient Categories + write recipients.md +
/// tag the index + generate per-Recipient-Alias people notes.
#[tauri::command]
async fn run_recipients_inference(app: tauri::AppHandle) -> recipients::RecipientsOutcome {
    let workspace = match recipients_workspace_from_app(&app) {
        Ok(path) => path,
        Err(message) => {
            return recipients::failure_with_message(
                recipients::RecipientsErrorCode::WorkspaceMissing,
                message,
            );
        }
    };
    let paths = pipeline_paths(&app);
    let now = workspace::utc_timestamp_now();
    let result = tauri::async_runtime::spawn_blocking(move || {
        recipients::run_recipients_inference(&paths, &workspace, &now)
    })
    .await;
    match result {
        Ok(outcome) => outcome,
        Err(_) => recipients::failure(recipients::RecipientsErrorCode::InvocationFailed),
    }
}

/// Thin Tauri adapter: confirm an inferred Recipient Category.
#[tauri::command]
async fn confirm_recipient_category(
    app: tauri::AppHandle,
    category: String,
) -> recipients::RecipientsOutcome {
    let workspace = match recipients_workspace_from_app(&app) {
        Ok(path) => path,
        Err(message) => {
            return recipients::failure_with_message(
                recipients::RecipientsErrorCode::WorkspaceMissing,
                message,
            );
        }
    };
    let paths = pipeline_paths(&app);
    let now = workspace::utc_timestamp_now();
    let result = tauri::async_runtime::spawn_blocking(move || {
        recipients::confirm_recipient_category(&paths, &workspace, &category, &now)
    })
    .await;
    match result {
        Ok(outcome) => outcome,
        Err(_) => recipients::failure(recipients::RecipientsErrorCode::InvocationFailed),
    }
}

/// Thin Tauri adapter: rename a Recipient Category (updates state, recipients.md,
/// and index tags persistently).
#[tauri::command]
async fn rename_recipient_category(
    app: tauri::AppHandle,
    from: String,
    to: String,
) -> recipients::RecipientsOutcome {
    let workspace = match recipients_workspace_from_app(&app) {
        Ok(path) => path,
        Err(message) => {
            return recipients::failure_with_message(
                recipients::RecipientsErrorCode::WorkspaceMissing,
                message,
            );
        }
    };
    let paths = pipeline_paths(&app);
    let now = workspace::utc_timestamp_now();
    let result = tauri::async_runtime::spawn_blocking(move || {
        recipients::rename_recipient_category(&paths, &workspace, &from, &to, &now)
    })
    .await;
    match result {
        Ok(outcome) => outcome,
        Err(_) => recipients::failure(recipients::RecipientsErrorCode::InvocationFailed),
    }
}

/// Thin Tauri adapter: assign one Recipient Alias to a category.
#[tauri::command]
async fn assign_recipient_category(
    app: tauri::AppHandle,
    alias: String,
    category: String,
) -> recipients::RecipientsOutcome {
    let workspace = match recipients_workspace_from_app(&app) {
        Ok(path) => path,
        Err(message) => {
            return recipients::failure_with_message(
                recipients::RecipientsErrorCode::WorkspaceMissing,
                message,
            );
        }
    };
    let paths = pipeline_paths(&app);
    let now = workspace::utc_timestamp_now();
    let result = tauri::async_runtime::spawn_blocking(move || {
        recipients::assign_recipient_alias_category(&paths, &workspace, &alias, &category, &now)
    })
    .await;
    match result {
        Ok(outcome) => outcome,
        Err(_) => recipients::failure(recipients::RecipientsErrorCode::InvocationFailed),
    }
}

fn email_types_workspace_from_app(app: &tauri::AppHandle) -> Result<std::path::PathBuf, String> {
    let env = setup_environment(app)?;
    let snapshot = workspace::load_setup_snapshot(&env);
    if !snapshot.setup_complete {
        return Err(snapshot.problem.unwrap_or_else(|| {
            "Finish setting up your folder before sorting your email types.".to_string()
        }));
    }
    let Some(path) = snapshot.workspace_path else {
        return Err("Choose your folder before sorting your email types.".to_string());
    };
    let workspace = std::path::PathBuf::from(&path);
    if !workspace.is_dir() {
        return Err(
            "Your folder couldn't be found. Choose a valid folder and try again.".to_string(),
        );
    }
    Ok(workspace)
}

/// Thin Tauri adapter: Email types snapshot (types × language × counts ×
/// Variations, weights summary, avoid phrases, signature templates). Reads
/// Safe Zone profile files only.
#[tauri::command]
fn get_email_types_snapshot(
    app: tauri::AppHandle,
) -> Result<email_types::EmailTypesSnapshot, String> {
    let workspace = email_types_workspace_from_app(&app)?;
    Ok(email_types::get_email_types_snapshot(&workspace))
}

/// Thin Tauri adapter: cluster email types/variations, write type files,
/// initialize weights, seed avoid phrases minus used, extract signatures, tag
/// the index, and optionally refine labels with the writer-only Composer.
#[tauri::command]
async fn run_email_types(
    app: tauri::AppHandle,
    use_composer: Option<bool>,
) -> email_types::EmailTypesOutcome {
    let workspace = match email_types_workspace_from_app(&app) {
        Ok(path) => path,
        Err(message) => {
            return email_types::failure_with_message(
                email_types::EmailTypesErrorCode::WorkspaceMissing,
                message,
            );
        }
    };
    let paths = pipeline_paths(&app);
    let settings = app_settings_store(&app);
    let now = workspace::utc_timestamp_now();
    let use_composer = use_composer.unwrap_or(false);
    let result = tauri::async_runtime::spawn_blocking(move || {
        let free = OpenCodeComposer::default();
        let credentials = WindowsCredentialStore::new();
        let http = UreqHttpTransport::new();
        let composer = RoutedComposer::new(&settings, &credentials, &http, &free);
        email_types::run_email_types(&composer, &paths, &workspace, use_composer, &now)
    })
    .await;
    match result {
        Ok(outcome) => outcome,
        Err(_) => email_types::unexpected_failure(),
    }
}

fn answer_bank_workspace_from_app(app: &tauri::AppHandle) -> Result<std::path::PathBuf, String> {
    let env = setup_environment(app)?;
    let snapshot = workspace::load_setup_snapshot(&env);
    if !snapshot.setup_complete {
        return Err(snapshot.problem.unwrap_or_else(|| {
            "Finish setting up your folder before reviewing saved answers.".to_string()
        }));
    }
    let Some(path) = snapshot.workspace_path else {
        return Err("Choose your folder before reviewing saved answers.".to_string());
    };
    let workspace = std::path::PathBuf::from(&path);
    if !workspace.is_dir() {
        return Err(
            "Your folder couldn't be found. Choose a valid folder and try again.".to_string(),
        );
    }
    Ok(workspace)
}

/// Thin Tauri adapter: Answer Bank snapshot (entries, values/provenance,
/// Checkpoint 2 summary, policy). Reads Safe Zone profile files only.
#[tauri::command]
fn get_answer_bank_snapshot(
    app: tauri::AppHandle,
) -> Result<answer_bank::AnswerBankSnapshot, String> {
    let workspace = answer_bank_workspace_from_app(&app)?;
    Ok(answer_bank::get_answer_bank_snapshot(&workspace))
}

/// Thin Tauri adapter: extract the Answer Bank from redacted Safe Zone emails.
#[tauri::command]
async fn run_answer_bank_extraction(app: tauri::AppHandle) -> answer_bank::AnswerBankOutcome {
    let workspace = match answer_bank_workspace_from_app(&app) {
        Ok(path) => path,
        Err(message) => {
            return answer_bank::failure_with_message(
                answer_bank::AnswerBankErrorCode::WorkspaceMissing,
                message,
            );
        }
    };
    let paths = pipeline_paths(&app);
    let now = workspace::utc_timestamp_now();
    let result = tauri::async_runtime::spawn_blocking(move || {
        answer_bank::run_answer_bank_extraction(&paths, &workspace, &now)
    })
    .await;
    match result {
        Ok(outcome) => outcome,
        Err(_) => answer_bank::unexpected_failure(),
    }
}

/// Thin Tauri adapter: move an Answer Bank entry between LOW and MASKED with
/// private fact migration/removal handled by the pipeline script.
#[tauri::command]
async fn set_answer_bank_sensitivity(
    app: tauri::AppHandle,
    entry_id: String,
    sensitivity: String,
) -> answer_bank::AnswerBankOutcome {
    let workspace = match answer_bank_workspace_from_app(&app) {
        Ok(path) => path,
        Err(message) => {
            return answer_bank::failure_with_message(
                answer_bank::AnswerBankErrorCode::WorkspaceMissing,
                message,
            );
        }
    };
    let paths = pipeline_paths(&app);
    let now = workspace::utc_timestamp_now();
    let result = tauri::async_runtime::spawn_blocking(move || {
        answer_bank::set_answer_bank_sensitivity(&paths, &workspace, &entry_id, &sensitivity, &now)
    })
    .await;
    match result {
        Ok(outcome) => outcome,
        Err(_) => answer_bank::unexpected_failure(),
    }
}

/// Thin Tauri adapter: preview up to five Safe Zone suggestions for a Draft
/// context (LOW values with counts; MASKED placeholders only; same-recipient
/// rule enforced by suggest.py).
#[tauri::command]
async fn preview_answer_suggestions(
    app: tauri::AppHandle,
    lang: String,
    query: String,
    recipient: String,
    k: Option<u32>,
) -> answer_bank::SuggestionOutcome {
    let workspace = match answer_bank_workspace_from_app(&app) {
        Ok(path) => path,
        Err(message) => {
            let code = answer_bank::AnswerBankErrorCode::WorkspaceMissing;
            let (title, _default_message, hint) = code.presentation();
            return answer_bank::SuggestionOutcome::Failure {
                code,
                title: title.to_string(),
                message,
                hint: hint.to_string(),
            };
        }
    };
    let paths = pipeline_paths(&app);
    let now = workspace::utc_timestamp_now();
    let limit = k.unwrap_or(answer_bank::MAX_SUGGESTIONS);
    let result = tauri::async_runtime::spawn_blocking(move || {
        answer_bank::preview_answer_suggestions(
            &paths, &workspace, &lang, &query, &recipient, limit, &now,
        )
    })
    .await;
    match result {
        Ok(outcome) => outcome,
        Err(_) => answer_bank::unexpected_suggestion_failure(),
    }
}

fn draft_workspace_from_app(app: &tauri::AppHandle) -> Result<std::path::PathBuf, String> {
    let env = setup_environment(app)?;
    let snapshot = workspace::load_setup_snapshot(&env);
    if !snapshot.setup_complete {
        return Err(snapshot.problem.unwrap_or_else(|| {
            "Finish setting up your folder before writing an email.".to_string()
        }));
    }
    let Some(path) = snapshot.workspace_path else {
        return Err("Choose your folder before writing an email.".to_string());
    };
    let workspace = std::path::PathBuf::from(&path);
    if !workspace.is_dir() {
        return Err(
            "Your folder couldn't be found. Choose a valid folder and try again.".to_string(),
        );
    }
    Ok(workspace)
}

/// Thin Tauri adapter: Draft snapshot (saved Drafts, pending Draft id, canonical
/// types/languages, Safe Zone recipient categories/aliases). Reads Safe Zone
/// files only; never reads Private Zone drafts or maps.
#[tauri::command]
fn get_draft_snapshot(app: tauri::AppHandle) -> Result<draft::DraftSnapshot, String> {
    let workspace = draft_workspace_from_app(&app)?;
    Ok(draft::get_draft_snapshot(&workspace))
}

/// Thin Tauri adapter: validate a Draft Request, redact typed context locally
/// (unless send as typed), retrieve exemplars, call the writer-only Composer,
/// run Voice + Fact checks (up to 2 fix/recheck rounds), and persist the Draft.
#[tauri::command]
async fn generate_draft(
    app: tauri::AppHandle,
    input: draft::DraftRequestInput,
) -> draft::DraftOutcome {
    let workspace = match draft_workspace_from_app(&app) {
        Ok(path) => path,
        Err(message) => {
            return draft::failure_with_message(draft::DraftErrorCode::WorkspaceMissing, message);
        }
    };
    let paths = pipeline_paths(&app);
    let settings = app_settings_store(&app);
    let cache_dir = index_cache_dir_from_app(&app);
    let now = workspace::utc_timestamp_now();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let free = OpenCodeComposer::default();
        let credentials = WindowsCredentialStore::new();
        let http = UreqHttpTransport::new();
        let composer = RoutedComposer::new(&settings, &credentials, &http, &free);
        draft::generate_draft(
            &composer,
            &paths,
            &workspace,
            &input,
            index::EmbedderMode::Real,
            Some(&cache_dir),
            &now,
        )
    })
    .await;
    match result {
        Ok(outcome) => outcome,
        Err(_) => draft::unexpected_failure(),
    }
}

fn restore_workspace_from_app(app: &tauri::AppHandle) -> Result<std::path::PathBuf, String> {
    let env = setup_environment(app)?;
    let snapshot = workspace::load_setup_snapshot(&env);
    if !snapshot.setup_complete {
        return Err(snapshot.problem.unwrap_or_else(|| {
            "Finish setting up your folder before showing real details.".to_string()
        }));
    }
    let Some(path) = snapshot.workspace_path else {
        return Err("Choose your folder before showing real details.".to_string());
    };
    let workspace = std::path::PathBuf::from(&path);
    if !workspace.is_dir() {
        return Err(
            "Your folder couldn't be found. Choose a valid folder and try again.".to_string(),
        );
    }
    Ok(workspace)
}

/// Thin Tauri adapter: Restore snapshot for a saved Draft (same-Recipient-Alias
/// candidates from the Private Zone + provenance). Read-only; never reads or
/// calls the Composer and never writes the Safe Zone.
#[tauri::command]
fn get_restore_snapshot(
    app: tauri::AppHandle,
    draft_id: String,
) -> restore::RestoreSnapshotOutcome {
    match restore_workspace_from_app(&app) {
        Ok(workspace) => restore::get_restore_snapshot(&workspace, &draft_id),
        Err(message) => restore::snapshot_failure_with_message(
            restore::RestoreErrorCode::WorkspaceMissing,
            message,
        ),
    }
}

/// Thin Tauri adapter: local, app-only Restore preview from chosen values.
/// Pure read; no Composer call, no prompt, and no file write.
#[tauri::command]
async fn preview_restore(
    app: tauri::AppHandle,
    draft_id: String,
    option_index: u32,
    selections: Vec<restore::RestoreSelection>,
) -> restore::RestorePreviewOutcome {
    let workspace = match restore_workspace_from_app(&app) {
        Ok(workspace) => workspace,
        Err(message) => {
            return restore::preview_failure_with_message(
                restore::RestoreErrorCode::WorkspaceMissing,
                message,
            );
        }
    };
    let result = tauri::async_runtime::spawn_blocking(move || {
        restore::preview_restore(&workspace, &draft_id, option_index, &selections)
    })
    .await;
    match result {
        Ok(outcome) => outcome,
        Err(_) => restore::unexpected_preview_failure(),
    }
}

/// Thin Tauri adapter: copy restored text to the real Windows clipboard behind
/// the Clipboard trait. No Composer call and no file write.
#[tauri::command]
async fn copy_restore(
    app: tauri::AppHandle,
    draft_id: String,
    option_index: u32,
    selections: Vec<restore::RestoreSelection>,
) -> restore::RestoreCopyOutcome {
    let workspace = match restore_workspace_from_app(&app) {
        Ok(workspace) => workspace,
        Err(message) => {
            return restore::copy_failure_with_message(
                restore::RestoreErrorCode::WorkspaceMissing,
                message,
            );
        }
    };
    let result = tauri::async_runtime::spawn_blocking(move || {
        let clipboard = restore::WindowsClipboard;
        restore::copy_restore(&clipboard, &workspace, &draft_id, option_index, &selections)
    })
    .await;
    match result {
        Ok(outcome) => outcome,
        Err(_) => restore::unexpected_copy_failure(),
    }
}

/// Thin Tauri adapter: save restored text under the Private Zone restored area.
/// No Composer call and no Safe Zone write.
#[tauri::command]
async fn save_restore(
    app: tauri::AppHandle,
    draft_id: String,
    option_index: u32,
    selections: Vec<restore::RestoreSelection>,
) -> restore::RestoreSaveOutcome {
    let workspace = match restore_workspace_from_app(&app) {
        Ok(workspace) => workspace,
        Err(message) => {
            return restore::save_failure_with_message(
                restore::RestoreErrorCode::WorkspaceMissing,
                message,
            );
        }
    };
    let now = workspace::utc_timestamp_now();
    let result = tauri::async_runtime::spawn_blocking(move || {
        restore::save_restore(&workspace, &draft_id, option_index, &selections, &now)
    })
    .await;
    match result {
        Ok(outcome) => outcome,
        Err(_) => restore::unexpected_save_failure(),
    }
}

/// Thin Tauri adapter: Stage 6 suggestion picker preview. Redacts the typed
/// context locally, runs suggest.py + history.py over the Safe Zone Answer
/// Bank, and returns at most 5 undetermined-only Suggestions plus the
/// "Previous with this recipient" line.
#[tauri::command]
async fn preview_draft_suggestions(
    app: tauri::AppHandle,
    language: String,
    recipient: String,
    context: String,
) -> draft_suggestions::DraftSuggestionsOutcome {
    let workspace = match draft_workspace_from_app(&app) {
        Ok(path) => path,
        Err(message) => {
            return draft_suggestions::failure_with_message(
                draft_suggestions::DraftSuggestionErrorCode::WorkspaceMissing,
                message,
            );
        }
    };
    let paths = pipeline_paths(&app);
    let now = workspace::utc_timestamp_now();
    let result = tauri::async_runtime::spawn_blocking(move || {
        draft_suggestions::get_draft_suggestions(
            &paths, &workspace, &language, &recipient, &context, &now,
        )
    })
    .await;
    match result {
        Ok(outcome) => outcome,
        Err(_) => draft_suggestions::unexpected_failure(),
    }
}

/// Thin Tauri adapter: apply selected/custom suggestion answers. Custom text
/// is redacted and classified locally (LOW Safe Zone, MASKED real only in
/// Private Zone facts, NEVER STORE dropped); normalized answers are persisted
/// in feedback/pending.json for the Draft Request.
#[tauri::command]
async fn apply_draft_suggestion_answers(
    app: tauri::AppHandle,
    input: draft_suggestions::SuggestionAnswersInput,
) -> draft_suggestions::SuggestionAnswersOutcome {
    let workspace = match draft_workspace_from_app(&app) {
        Ok(path) => path,
        Err(message) => {
            return draft_suggestions::answers_failure_with_message(
                draft_suggestions::DraftSuggestionErrorCode::WorkspaceMissing,
                message,
            );
        }
    };
    let paths = pipeline_paths(&app);
    let now = workspace::utc_timestamp_now();
    let result = tauri::async_runtime::spawn_blocking(move || {
        draft_suggestions::apply_suggestion_answers(&paths, &workspace, &input, &now)
    })
    .await;
    match result {
        Ok(outcome) => outcome,
        Err(_) => draft_suggestions::unexpected_answers_failure(),
    }
}

/// Thin Tauri adapter: load the last saved redacted reply intake state.
#[tauri::command]
fn get_reply_intake(app: tauri::AppHandle) -> reply::ReplyOutcome {
    match reply_workspace_from_app(&app) {
        Ok(workspace) => reply::load_reply_intake(&workspace),
        Err(message) => {
            reply::failure_with_message(reply::ReplyErrorCode::WorkspaceMissing, message)
        }
    }
}

/// Thin Tauri adapter: save incoming text to the Private Zone inbox, redact
/// locally, analyze with the Composer (redacted preview only), classify the
/// reply type, and retrieve same-language exemplars.
#[tauri::command]
async fn submit_reply(app: tauri::AppHandle, text: String) -> reply::ReplyOutcome {
    let workspace = match reply_workspace_from_app(&app) {
        Ok(path) => path,
        Err(message) => {
            return reply::failure_with_message(reply::ReplyErrorCode::WorkspaceMissing, message);
        }
    };
    let paths = pipeline_paths(&app);
    let settings = app_settings_store(&app);
    let cache_dir = index_cache_dir_from_app(&app);
    let now = workspace::utc_timestamp_now();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let free = OpenCodeComposer::default();
        let credentials = WindowsCredentialStore::new();
        let http = UreqHttpTransport::new();
        let composer = RoutedComposer::new(&settings, &credentials, &http, &free);
        reply::submit_reply(
            &paths,
            &workspace,
            &composer,
            &text,
            index::EmbedderMode::Real,
            Some(&cache_dir),
            &now,
        )
    })
    .await;
    match result {
        Ok(outcome) => outcome,
        Err(_) => reply::unexpected_failure(),
    }
}

/// Thin Tauri adapter: preview per-question Suggestions for the saved redacted
/// reply intake state, reusing the ticket 15 suggestion flow.
#[tauri::command]
async fn preview_reply_question_suggestions(
    app: tauri::AppHandle,
    language: Option<String>,
) -> reply_draft::ReplyQuestionSuggestionsOutcome {
    let workspace = match reply_workspace_from_app(&app) {
        Ok(path) => path,
        Err(message) => {
            return reply_draft::suggestions_failure_with_message(
                reply_draft::ReplyDraftErrorCode::WorkspaceMissing,
                message,
            );
        }
    };
    let paths = pipeline_paths(&app);
    let now = workspace::utc_timestamp_now();
    let result = tauri::async_runtime::spawn_blocking(move || {
        reply_draft::preview_reply_question_suggestions(
            &paths,
            &workspace,
            language.as_deref(),
            &now,
        )
    })
    .await;
    match result {
        Ok(outcome) => outcome,
        Err(_) => reply_draft::unexpected_suggestions_failure(),
    }
}

/// Thin Tauri adapter: draft exactly 3 reply Options from the redacted reply
/// intake state using the App-owned Reply prompt, chosen-language Safe Zone
/// profile/type files, incoming-tone exemplars, accepted Suggestions, and
/// Voice/Fact/Coverage checks with up to 2 fix rounds.
#[tauri::command]
async fn generate_reply_draft(
    app: tauri::AppHandle,
    input: reply_draft::ReplyDraftInput,
) -> reply_draft::ReplyDraftOutcome {
    let workspace = match reply_workspace_from_app(&app) {
        Ok(path) => path,
        Err(message) => {
            return reply_draft::failure_with_message(
                reply_draft::ReplyDraftErrorCode::WorkspaceMissing,
                message,
            );
        }
    };
    let paths = pipeline_paths(&app);
    let settings = app_settings_store(&app);
    let cache_dir = index_cache_dir_from_app(&app);
    let now = workspace::utc_timestamp_now();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let free = OpenCodeComposer::default();
        let credentials = WindowsCredentialStore::new();
        let http = UreqHttpTransport::new();
        let composer = RoutedComposer::new(&settings, &credentials, &http, &free);
        reply_draft::generate_reply_draft(
            &composer,
            &paths,
            &workspace,
            &input,
            index::EmbedderMode::Real,
            Some(&cache_dir),
            &now,
        )
    })
    .await;
    match result {
        Ok(outcome) => outcome,
        Err(_) => reply_draft::unexpected_failure(),
    }
}

fn learning_workspace_from_app(app: &tauri::AppHandle) -> Result<std::path::PathBuf, String> {
    let env = setup_environment(app)?;
    let snapshot = workspace::load_setup_snapshot(&env);
    if !snapshot.setup_complete {
        return Err(snapshot.problem.unwrap_or_else(|| {
            "Finish setting up your folder before learning from your choices.".to_string()
        }));
    }
    let Some(path) = snapshot.workspace_path else {
        return Err("Choose your folder before learning from your choices.".to_string());
    };
    let workspace = std::path::PathBuf::from(&path);
    if !workspace.is_dir() {
        return Err(
            "Your folder couldn't be found. Choose a valid folder and try again.".to_string(),
        );
    }
    Ok(workspace)
}

/// Thin Tauri adapter: Pick 1/2/3 learning action on a saved Draft or Reply
/// Draft. No Composer call; raw edits/finals never leave the Private Zone.
#[tauri::command]
async fn pick_draft_option(
    app: tauri::AppHandle,
    input: learning::PickInput,
) -> learning::LearningOutcome {
    let workspace = match learning_workspace_from_app(&app) {
        Ok(path) => path,
        Err(message) => {
            return learning::failure_with_message(
                learning::LearningErrorCode::WorkspaceMissing,
                message,
            );
        }
    };
    let paths = pipeline_paths(&app);
    let now = workspace::utc_timestamp_now();
    let result = tauri::async_runtime::spawn_blocking(move || {
        learning::pick_option(&paths, &workspace, &input, &now)
    })
    .await;
    match result {
        Ok(outcome) => outcome,
        Err(_) => learning::unexpected_failure(),
    }
}

/// Thin Tauri adapter: Edit learning action (diff, Private Zone raw pair,
/// redacted feedback log, avoid phrases, snapshot + CHANGELOG).
#[tauri::command]
async fn apply_draft_edit(
    app: tauri::AppHandle,
    input: learning::EditInput,
) -> learning::LearningOutcome {
    let workspace = match learning_workspace_from_app(&app) {
        Ok(path) => path,
        Err(message) => {
            return learning::failure_with_message(
                learning::LearningErrorCode::WorkspaceMissing,
                message,
            );
        }
    };
    let paths = pipeline_paths(&app);
    let now = workspace::utc_timestamp_now();
    let result = tauri::async_runtime::spawn_blocking(move || {
        learning::apply_edit(&paths, &workspace, &input, &now)
    })
    .await;
    match result {
        Ok(outcome) => outcome,
        Err(_) => learning::unexpected_failure(),
    }
}

/// Thin Tauri adapter: Final approval action (local redaction first,
/// approved_draft index promotion with the retrieval 40% cap, snapshot +
/// CHANGELOG).
#[tauri::command]
async fn finalize_draft(
    app: tauri::AppHandle,
    input: learning::FinalInput,
) -> learning::LearningOutcome {
    let workspace = match learning_workspace_from_app(&app) {
        Ok(path) => path,
        Err(message) => {
            return learning::failure_with_message(
                learning::LearningErrorCode::WorkspaceMissing,
                message,
            );
        }
    };
    let paths = pipeline_paths(&app);
    let now = workspace::utc_timestamp_now();
    let result = tauri::async_runtime::spawn_blocking(move || {
        learning::finalize_draft(&paths, &workspace, &input, &now)
    })
    .await;
    match result {
        Ok(outcome) => outcome,
        Err(_) => learning::unexpected_failure(),
    }
}

/// Thin Tauri adapter: record suggestion feedback (accept/custom/reject/change)
/// against the Answer Bank. Every change snapshots profile state first, appends
/// CHANGELOG, and keeps raw MASKED/NEVER STORE values out of Safe Zone files.
#[tauri::command]
async fn record_suggestion_feedback(
    app: tauri::AppHandle,
    input: suggestion_feedback::SuggestionFeedbackInput,
) -> suggestion_feedback::SuggestionFeedbackOutcome {
    let workspace = match learning_workspace_from_app(&app) {
        Ok(path) => path,
        Err(message) => {
            return suggestion_feedback::SuggestionFeedbackOutcome::Failure {
                code: suggestion_feedback::SuggestionFeedbackErrorCode::WorkspaceMissing,
                title: "Your folder isn't ready yet".to_string(),
                message,
                hint: "Finish setting up your folder, then open the feedback panel again."
                    .to_string(),
            };
        }
    };
    let paths = pipeline_paths(&app);
    let now = workspace::utc_timestamp_now();
    let result = tauri::async_runtime::spawn_blocking(move || {
        suggestion_feedback::record_suggestion_feedback(&paths, &workspace, &input, &now)
    })
    .await;
    match result {
        Ok(outcome) => outcome,
        Err(_) => suggestion_feedback::unexpected_failure(),
    }
}

/// Thin Tauri adapter: Lessons view (active rules with provenance, pending
/// "Should I remember this as a general preference?" questions, log).
#[tauri::command]
async fn get_lessons_snapshot(app: tauri::AppHandle) -> lessons::LessonsSnapshotOutcome {
    let workspace = match learning_workspace_from_app(&app) {
        Ok(path) => path,
        Err(message) => {
            return lessons::snapshot_failure_with_message(
                lessons::LessonsErrorCode::WorkspaceMissing,
                message,
            );
        }
    };
    let paths = pipeline_paths(&app);
    let result = tauri::async_runtime::spawn_blocking(move || {
        lessons::get_lessons_snapshot(&paths, &workspace)
    })
    .await;
    match result {
        Ok(outcome) => outcome,
        Err(_) => lessons::unexpected_snapshot_failure(),
    }
}

/// Thin Tauri adapter: accept/decline a pending Learned preference confirmation question
/// (rule or log-only), with snapshot + CHANGELOG.
#[tauri::command]
async fn confirm_lesson_question(
    app: tauri::AppHandle,
    input: lessons::LessonConfirmInput,
) -> lessons::LessonConfirmOutcome {
    let workspace = match learning_workspace_from_app(&app) {
        Ok(path) => path,
        Err(message) => {
            return lessons::confirm_failure_with_message(
                lessons::LessonsErrorCode::WorkspaceMissing,
                message,
            );
        }
    };
    let paths = pipeline_paths(&app);
    let now = workspace::utc_timestamp_now();
    let result = tauri::async_runtime::spawn_blocking(move || {
        lessons::confirm_lesson_question(&paths, &workspace, &input, &now)
    })
    .await;
    match result {
        Ok(outcome) => outcome,
        Err(_) => lessons::unexpected_confirm_failure(),
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(sources::GraphAuthState::new())
        .invoke_handler(tauri::generate_handler![
            get_free_model_profile,
            test_free_model,
            get_provider_profiles,
            set_active_profile,
            save_nim_api_key,
            clear_nim_api_key,
            test_nim_model,
            get_setup_snapshot,
            submit_workspace_location,
            submit_setup_names,
            submit_setup_addresses,
            complete_workspace_setup,
            get_pipeline_bundle,
            run_pipeline_diagnostics,
            get_prompt_workspace,
            save_prompt_override,
            reset_prompt_override,
            get_sources,
            discover_thunderbird_profiles,
            add_source,
            preview_source,
            import_source,
            reimport_source,
            get_source_credentials_status,
            forget_source_credentials,
            start_graph_sign_in,
            start_graph_reauth,
            poll_graph_sign_in,
            cancel_graph_sign_in,
            cancel_graph_preview,
            open_external_url,
            run_pilot,
            get_redaction_review,
            add_private_name,
            rerun_redaction,
            approve_checkpoint1,
            get_index_snapshot,
            approve_embedding_model,
            refuse_embedding_model,
            build_index,
            retrieve_index,
            get_analysis_snapshot,
            run_analysis,
            get_recipients_snapshot,
            run_recipients_inference,
            confirm_recipient_category,
            rename_recipient_category,
            assign_recipient_category,
            get_email_types_snapshot,
            run_email_types,
            get_answer_bank_snapshot,
            run_answer_bank_extraction,
            set_answer_bank_sensitivity,
            preview_answer_suggestions,
            get_draft_snapshot,
            generate_draft,
            get_restore_snapshot,
            preview_restore,
            copy_restore,
            save_restore,
            preview_draft_suggestions,
            apply_draft_suggestion_answers,
            get_reply_intake,
            submit_reply,
            preview_reply_question_suggestions,
            generate_reply_draft,
            pick_draft_option,
            apply_draft_edit,
            finalize_draft,
            record_suggestion_feedback,
            get_lessons_snapshot,
            confirm_lesson_question
        ])
        .run(tauri::generate_context!())
        .expect("error while running Email Style Agent");
}
