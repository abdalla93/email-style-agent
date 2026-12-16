//! Private Zone connection profiles for Network Sources.
//!
//! Non-secret connection details (IMAP host, port, TLS mode, username) live
//! under `data/private/sources/<source_id>.json`, never in the Safe Zone
//! Source registry (`data/safe/sources.json`). Secrets (app passwords) never
//! appear in these files; they are stored only in Windows Credential Manager.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Relative directory inside the Workspace holding Private Zone profiles.
pub const SOURCE_PROFILE_DIR_REL: &str = "data/private/sources";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImapSecurity {
    Tls,
    Starttls,
}

impl ImapSecurity {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Tls => "tls",
            Self::Starttls => "starttls",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "tls" => Some(Self::Tls),
            "starttls" => Some(Self::Starttls),
            _ => None,
        }
    }
}

/// Non-secret IMAP connection profile stored in the Private Zone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImapConnectionProfile {
    pub host: String,
    pub port: u16,
    pub security: ImapSecurity,
    pub username: String,
}

/// Non-secret Microsoft Graph connection profile stored in the Private Zone:
/// the user-supplied Entra application client ID and the signed-in account
/// identifier (for example the UPN or mail address returned by `/me`). The
/// refresh token never goes into this file; it lives only in Windows
/// Credential Manager.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraphConnectionProfile {
    pub client_id: String,
    pub account: String,
}

impl GraphConnectionProfile {
    /// Validate and normalize profile fields (never accepts secrets).
    pub fn validated(self) -> Result<Self, ProfileStoreError> {
        let client_id = self.client_id.trim().to_string();
        if !is_valid_entra_client_id(&client_id) {
            return Err(ProfileStoreError::Invalid);
        }
        let account = self.account.trim().to_string();
        if account.is_empty()
            || account.chars().count() > 320
            || account.chars().any(|ch| ch.is_control())
        {
            return Err(ProfileStoreError::Invalid);
        }
        Ok(Self { client_id, account })
    }
}

/// Entra application (client) IDs are GUIDs shown as 8-4-4-4-12 hex digits.
pub fn is_valid_entra_client_id(value: &str) -> bool {
    let trimmed = value.trim();
    let bytes = trimmed.as_bytes();
    if bytes.len() != 36 {
        return false;
    }
    for (index, byte) in bytes.iter().enumerate() {
        match index {
            8 | 13 | 18 | 23 => {
                if *byte != b'-' {
                    return false;
                }
            }
            _ => {
                if !byte.is_ascii_hexdigit() {
                    return false;
                }
            }
        }
    }
    true
}

impl ImapConnectionProfile {
    /// Validate and normalize profile fields (never accepts secrets).
    pub fn validated(self) -> Result<Self, ProfileStoreError> {
        let host = self.host.trim().to_string();
        if host.is_empty()
            || host.len() > 255
            || host.chars().any(|ch| ch.is_control() || ch.is_whitespace())
        {
            return Err(ProfileStoreError::Invalid);
        }
        if self.port == 0 {
            return Err(ProfileStoreError::Invalid);
        }
        let username = self.username.trim().to_string();
        if username.is_empty() || username.len() > 320 || username.chars().any(|ch| ch.is_control())
        {
            return Err(ProfileStoreError::Invalid);
        }
        Ok(Self {
            host,
            port: self.port,
            security: self.security,
            username,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProfileStoreError {
    InvalidSourceId,
    Invalid,
    WriteFailed,
}

impl std::fmt::Display for ProfileStoreError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::InvalidSourceId => "invalid source id",
            Self::Invalid => "invalid connection profile",
            Self::WriteFailed => "could not write connection profile",
        })
    }
}

impl std::error::Error for ProfileStoreError {}

/// Source ids are registry ids such as `src_imap_0001`.
pub fn is_valid_source_id(source_id: &str) -> bool {
    let mut chars = source_id.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_lowercase() || first.is_ascii_digit()) {
        return false;
    }
    source_id.len() >= 2
        && source_id.len() <= 64
        && chars.all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '_' || ch == '-')
}

fn profile_path(workspace: &Path, source_id: &str) -> Result<PathBuf, ProfileStoreError> {
    if !is_valid_source_id(source_id) {
        return Err(ProfileStoreError::InvalidSourceId);
    }
    Ok(workspace
        .join("data")
        .join("private")
        .join("sources")
        .join(format!("{source_id}.json")))
}

/// Load one Source's connection profile; `Ok(None)` when no file exists.
pub fn load_imap_profile(
    workspace: &Path,
    source_id: &str,
) -> Result<Option<ImapConnectionProfile>, ProfileStoreError> {
    let path = profile_path(workspace, source_id)?;
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(ProfileStoreError::Invalid),
    };
    let profile: ImapConnectionProfile =
        serde_json::from_str(&text).map_err(|_| ProfileStoreError::Invalid)?;
    Ok(Some(profile.validated()?))
}

/// Atomically write one Source's connection profile to the Private Zone.
pub fn save_imap_profile(
    workspace: &Path,
    source_id: &str,
    profile: &ImapConnectionProfile,
) -> Result<(), ProfileStoreError> {
    let profile = profile.clone().validated()?;
    let path = profile_path(workspace, source_id)?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|_| ProfileStoreError::WriteFailed)?;
    }
    let mut text =
        serde_json::to_string_pretty(&profile).map_err(|_| ProfileStoreError::WriteFailed)?;
    text.push('\n');
    let temp_path = path.with_file_name(format!(
        ".{source_id}.json.tmp-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0)
    ));
    if fs::write(&temp_path, text).is_err() {
        let _ = fs::remove_file(&temp_path);
        return Err(ProfileStoreError::WriteFailed);
    }
    match fs::rename(&temp_path, &path) {
        Ok(()) => Ok(()),
        Err(_) => {
            let _ = fs::remove_file(&temp_path);
            Err(ProfileStoreError::WriteFailed)
        }
    }
}

/// Load one Source's Graph client ID/account profile; `Ok(None)` when absent.
pub fn load_graph_profile(
    workspace: &Path,
    source_id: &str,
) -> Result<Option<GraphConnectionProfile>, ProfileStoreError> {
    let path = profile_path(workspace, source_id)?;
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(ProfileStoreError::Invalid),
    };
    let profile: GraphConnectionProfile =
        serde_json::from_str(&text).map_err(|_| ProfileStoreError::Invalid)?;
    Ok(Some(profile.validated()?))
}

/// Atomically write one Source's Graph client ID/account profile to the
/// Private Zone (non-secret fields only).
pub fn save_graph_profile(
    workspace: &Path,
    source_id: &str,
    profile: &GraphConnectionProfile,
) -> Result<(), ProfileStoreError> {
    let profile = profile.clone().validated()?;
    let path = profile_path(workspace, source_id)?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|_| ProfileStoreError::WriteFailed)?;
    }
    let mut text =
        serde_json::to_string_pretty(&profile).map_err(|_| ProfileStoreError::WriteFailed)?;
    text.push('\n');
    let temp_path = path.with_file_name(format!(
        ".{source_id}.json.tmp-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0)
    ));
    if fs::write(&temp_path, text).is_err() {
        let _ = fs::remove_file(&temp_path);
        return Err(ProfileStoreError::WriteFailed);
    }
    match fs::rename(&temp_path, &path) {
        Ok(()) => Ok(()),
        Err(_) => {
            let _ = fs::remove_file(&temp_path);
            Err(ProfileStoreError::WriteFailed)
        }
    }
}

/// Remove a Graph profile file (used to roll back a new profile if saving the
/// refresh token failed before any conversion).
pub fn remove_graph_profile(workspace: &Path, source_id: &str) -> Result<(), ProfileStoreError> {
    let path = profile_path(workspace, source_id)?;
    match fs::remove_file(&path) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err(ProfileStoreError::WriteFailed),
    }
}

/// Remove a profile file (used to roll back a new profile if saving the
/// credential failed before any conversion).
pub fn remove_imap_profile(workspace: &Path, source_id: &str) -> Result<(), ProfileStoreError> {
    let path = profile_path(workspace, source_id)?;
    match fs::remove_file(&path) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err(ProfileStoreError::WriteFailed),
    }
}
