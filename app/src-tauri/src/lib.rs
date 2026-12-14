pub mod composer;
pub mod credential_store;
pub mod free_model;
pub mod nim;
pub mod provider_profiles;
pub mod testing;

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
use provider_profiles::{
    FileSettingsStore, ProviderProfilesView, activate_provider_profile, provider_profiles_view,
    settings_path_in,
};
use tauri::Manager;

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

fn app_settings_store(app: &tauri::AppHandle) -> FileSettingsStore {
    let config_dir = app
        .path()
        .app_config_dir()
        .unwrap_or_else(|_| std::env::temp_dir().join("email-style-agent").join("config"));
    FileSettingsStore::new(settings_path_in(&config_dir))
}

/// Thin Tauri adapter: Settings Provider profile list + active profile + key status.
#[tauri::command]
fn get_provider_profiles(app: tauri::AppHandle) -> ProviderProfilesView {
    let settings = app_settings_store(&app);
    let credentials = WindowsCredentialStore::default();
    provider_profiles_view(&settings, &credentials)
}

/// Thin Tauri adapter: explicit Provider profile switch, persisted in app settings.
#[tauri::command]
fn set_active_profile(
    profile_id: String,
    app: tauri::AppHandle,
) -> Result<ProviderProfilesView, String> {
    let settings = app_settings_store(&app);
    let credentials = WindowsCredentialStore::default();
    activate_provider_profile(&profile_id, &settings, &credentials).map_err(|err| err.to_string())
}

/// Thin Tauri adapter: store a pasted nvapi- key in Windows Credential Manager.
/// The response never echoes the key.
#[tauri::command]
fn save_nim_api_key(api_key: String) -> Result<NimKeyStatus, String> {
    let credentials = WindowsCredentialStore::default();
    save_nim_key(&credentials, &api_key).map_err(|err| err.message)
}

/// Thin Tauri adapter: remove the saved NVIDIA NIM key.
#[tauri::command]
fn clear_nim_api_key() -> Result<NimKeyStatus, String> {
    let credentials = WindowsCredentialStore::default();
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
        let credentials = WindowsCredentialStore::default();
        run_nim_test_call(&http, &credentials, FREE_MODEL_TEST_PROMPT)
    })
    .await;

    match result {
        Ok(outcome) => outcome,
        Err(err) => unexpected_nim_failure(format!("NIM test task failed: {err}")),
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            get_free_model_profile,
            test_free_model,
            get_provider_profiles,
            set_active_profile,
            save_nim_api_key,
            clear_nim_api_key,
            test_nim_model
        ])
        .run(tauri::generate_context!())
        .expect("error while running Email Style Agent");
}
