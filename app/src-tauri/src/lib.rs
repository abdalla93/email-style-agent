pub mod composer;
pub mod free_model;
pub mod testing;

use composer::OpenCodeComposer;
use free_model::{
    FREE_MODEL_TEST_PROMPT, FreeModelProfile, FreeModelTestOutcome, free_model_profile,
    run_free_model_test, unexpected_failure,
};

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

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            get_free_model_profile,
            test_free_model
        ])
        .run(tauri::generate_context!())
        .expect("error while running Email Style Agent");
}
