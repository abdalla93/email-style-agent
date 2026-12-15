//! Provider profiles and explicit, persisted profile selection.
//!
//! Settings lists two Providers: the default free OpenCode profile and the
//! NVIDIA NIM fallback profile. The active profile id is stored in an app
//! settings file; the NIM key is never written there (it lives only in Windows
//! Credential Manager). This module only composes the profile list with the
//! active selection and key-saved status.

use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::composer::{FREE_MODEL_ID, WRITER_AGENT_ID};
use crate::credential_store::CredentialStore;
use crate::nim::{NIM_ENDPOINT_URL, NIM_MODEL_ID, nim_key_saved};

/// App settings file name inside the app config directory.
pub const FILE_SETTINGS_NAME: &str = "settings.json";

/// Default free OpenCode profile id.
pub const FREE_PROFILE_ID: &str = "opencode-free";

/// NVIDIA NIM fallback profile id.
pub const NIM_PROFILE_ID: &str = "nvidia-nim";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProviderProfile {
    pub id: String,
    pub display_name: String,
    pub provider: String,
    pub model: String,
    pub runtime: String,
    pub price_note: String,
    pub context_note: String,
    pub summary: String,
    pub is_default: bool,
    pub is_fallback: bool,
    pub requires_api_key: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProviderProfilesView {
    pub profiles: Vec<ProviderProfile>,
    pub active_profile_id: String,
    pub nim_key_saved: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    #[serde(default = "default_profile_id")]
    pub active_profile_id: String,
}

fn default_profile_id() -> String {
    FREE_PROFILE_ID.to_string()
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            active_profile_id: default_profile_id(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingsError(pub String);

impl fmt::Display for SettingsError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for SettingsError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileError(pub String);

impl fmt::Display for ProfileError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for ProfileError {}

/// Persistence seam for app settings (profile selection only).
pub trait SettingsStore {
    fn load(&self) -> Result<AppSettings, SettingsError>;
    fn save(&self, settings: &AppSettings) -> Result<(), SettingsError>;
}

/// File-backed app settings store. Only the active profile id is written; no
/// sensitive value ever passes through this file.
#[derive(Debug, Clone)]
pub struct FileSettingsStore {
    path: PathBuf,
}

impl FileSettingsStore {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl SettingsStore for FileSettingsStore {
    fn load(&self) -> Result<AppSettings, SettingsError> {
        if !self.path.exists() {
            return Ok(AppSettings::default());
        }
        let text = fs::read_to_string(&self.path).map_err(|err| {
            SettingsError(format!(
                "Could not read app settings at {}: {err}",
                self.path.display()
            ))
        })?;
        if text.trim().is_empty() {
            return Ok(AppSettings::default());
        }
        serde_json::from_str(&text).map_err(|err| {
            SettingsError(format!(
                "App settings at {} are not valid JSON: {err}",
                self.path.display()
            ))
        })
    }

    fn save(&self, settings: &AppSettings) -> Result<(), SettingsError> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent).map_err(|err| {
                SettingsError(format!(
                    "Could not create the app settings folder at {}: {err}",
                    parent.display()
                ))
            })?;
        }
        // App settings are shared with Workspace setup (`workspacePath`). Merge
        // into the existing JSON object so switching Provider never drops
        // unrelated settings.
        let mut merged = match fs::read_to_string(&self.path) {
            Ok(text) if !text.trim().is_empty() => {
                match serde_json::from_str::<serde_json::Value>(&text) {
                    Ok(serde_json::Value::Object(map)) => map,
                    _ => serde_json::Map::new(),
                }
            }
            _ => serde_json::Map::new(),
        };
        let serialized = serde_json::to_value(settings)
            .map_err(|err| SettingsError(format!("Could not serialize app settings: {err}")))?;
        if let serde_json::Value::Object(values) = serialized {
            for (key, value) in values {
                merged.insert(key, value);
            }
        }
        let json = serde_json::to_string_pretty(&serde_json::Value::Object(merged))
            .map_err(|err| SettingsError(format!("Could not serialize app settings: {err}")))?;
        fs::write(&self.path, json).map_err(|err| {
            SettingsError(format!(
                "Could not write app settings at {}: {err}",
                self.path.display()
            ))
        })
    }
}

/// In-memory settings store for headless workflow tests.
#[derive(Default)]
pub struct InMemorySettingsStore {
    settings: std::sync::Mutex<AppSettings>,
}

impl InMemorySettingsStore {
    pub fn new() -> Self {
        Self::default()
    }
}

impl SettingsStore for InMemorySettingsStore {
    fn load(&self) -> Result<AppSettings, SettingsError> {
        Ok(self
            .settings
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .clone())
    }

    fn save(&self, settings: &AppSettings) -> Result<(), SettingsError> {
        *self
            .settings
            .lock()
            .unwrap_or_else(|err| err.into_inner()) = settings.clone();
        Ok(())
    }
}

pub fn settings_path_in(config_dir: &Path) -> PathBuf {
    config_dir.join(FILE_SETTINGS_NAME)
}

/// The two Provider profiles listed in Settings.
pub fn provider_profiles() -> Vec<ProviderProfile> {
    vec![free_provider_profile(), nim_provider_profile()]
}

pub fn free_provider_profile() -> ProviderProfile {
    ProviderProfile {
        id: FREE_PROFILE_ID.to_string(),
        display_name: "OpenCode Free".to_string(),
        provider: "OpenCode".to_string(),
        model: FREE_MODEL_ID.to_string(),
        runtime: "OpenCode CLI".to_string(),
        price_note: "$0 while free".to_string(),
        context_note: "200K context · zero-retention provider".to_string(),
        summary: format!(
            "Free DeepSeek V4.1 Flash through the OpenCode CLI using your stored OpenCode sign-in. Writer-only ({WRITER_AGENT_ID}) with all tools denied; no API key needed."
        ),
        is_default: true,
        is_fallback: false,
        requires_api_key: false,
    }
}

pub fn nim_provider_profile() -> ProviderProfile {
    ProviderProfile {
        id: NIM_PROFILE_ID.to_string(),
        display_name: "NVIDIA NIM fallback".to_string(),
        provider: "NVIDIA NIM".to_string(),
        model: NIM_MODEL_ID.to_string(),
        runtime: "Direct HTTPS".to_string(),
        price_note: "Free trial credits (~1,000 credits · 40 RPM)".to_string(),
        context_note: "DeepSeek V4.1 Flash · OpenAI-compatible API".to_string(),
        summary: format!(
            "Fallback DeepSeek V4.1 Flash called directly at {NIM_ENDPOINT_URL} with a nvapi- key stored in Windows Credential Manager."
        ),
        is_default: false,
        is_fallback: true,
        requires_api_key: true,
    }
}

fn normalized_profile_id(profile_id: &str) -> &'static str {
    match profile_id {
        NIM_PROFILE_ID => NIM_PROFILE_ID,
        _ => FREE_PROFILE_ID,
    }
}

/// Resolve the persisted active Provider profile id. Missing or unreadable
/// settings fall back to the default free OpenCode profile.
pub fn active_provider_profile_id(settings: &dyn SettingsStore) -> &'static str {
    let loaded = settings.load().unwrap_or_default();
    normalized_profile_id(&loaded.active_profile_id)
}

/// Build the Provider profile view shown in Settings. A missing or unreadable
/// settings file falls back to the default free profile.
pub fn provider_profiles_view(
    settings: &dyn SettingsStore,
    credentials: &dyn CredentialStore,
) -> ProviderProfilesView {
    ProviderProfilesView {
        profiles: provider_profiles(),
        active_profile_id: active_provider_profile_id(settings).to_string(),
        nim_key_saved: nim_key_saved(credentials),
    }
}

/// Explicitly switch the active Provider profile and persist the choice.
pub fn activate_provider_profile(
    profile_id: &str,
    settings: &dyn SettingsStore,
    credentials: &dyn CredentialStore,
) -> Result<ProviderProfilesView, ProfileError> {
    if profile_id != FREE_PROFILE_ID && profile_id != NIM_PROFILE_ID {
        return Err(ProfileError(format!(
            "Unknown provider profile: {profile_id}"
        )));
    }
    settings
        .save(&AppSettings {
            active_profile_id: profile_id.to_string(),
        })
        .map_err(|err| ProfileError(err.to_string()))?;
    Ok(provider_profiles_view(settings, credentials))
}
