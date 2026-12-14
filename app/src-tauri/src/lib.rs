pub mod composer;
pub mod free_model;
pub mod testing;
pub mod workspace;

use composer::OpenCodeComposer;
use free_model::{
    FREE_MODEL_TEST_PROMPT, FreeModelProfile, FreeModelTestOutcome, free_model_profile,
    run_free_model_test, unexpected_failure,
};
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
    Ok(SetupEnvironment::for_app(config_dir.join("settings.json")))
}

/// Thin Tauri adapter: startup Workspace/setup snapshot.
#[tauri::command]
fn get_setup_snapshot(app: tauri::AppHandle) -> Result<SetupSnapshot, String> {
    let env = setup_environment(&app)?;
    Ok(workspace::load_setup_snapshot(&env))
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
fn submit_setup_names(
    app: tauri::AppHandle,
    names: DisplayNames,
) -> Result<SetupOutcome, String> {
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
    Ok(workspace::complete_setup(&env, &now))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            get_free_model_profile,
            test_free_model,
            get_setup_snapshot,
            submit_workspace_location,
            submit_setup_names,
            submit_setup_addresses,
            complete_workspace_setup
        ])
        .run(tauri::generate_context!())
        .expect("error while running Email Style Agent");
}
