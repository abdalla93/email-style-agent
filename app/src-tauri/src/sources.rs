//! Source Adapter workflow seam (ADR 0004, ticket 02).
//!
//! A Source is one mail account or export added to a Workspace. Source
//! metadata lives in the Workspace's Safe Zone at `data/safe/sources.json`
//! (ids, source type, user label, timestamps, and import counts only — never
//! mail content). Every Source gets a stable `source_id`; converted messages
//! and import-manifest rows live in the Private Zone under
//! `data/private/eml/<source_id>/` and every manifest row carries `source_id`.
//!
//! The workflow is Source-Type-driven: [`SOURCE_TYPE_CATALOG`] describes every
//! Source Type (label, description, availability, id prefix), catalog options
//! and add-source validation are derived from it, and [`SourceAdapterRegistry`]
//! dispatches preview/import to the Adapter that handles the Source Type. The
//! Outlook classic and Outlook (new for Windows) Source Types share the
//! [`PstSourceAdapter`], which runs `scripts/pst_adapter.py` (libpff-python)
//! through the embedded interpreter. The EML files Source Type uses
//! [`EmlSourceAdapter`], which runs the stdlib-only `scripts/eml_adapter.py`.
//! Gmail / Google Workspace runs the stdlib-only [`GmailTakeoutSourceAdapter`]
//! (`scripts/gmail_takeout_adapter.py`) for Takeout `.mbox`/`.zip`/`.tgz`
//! exports. Thunderbird runs the stdlib-only [`ThunderbirdSourceAdapter`]
//! (`scripts/thunderbird_adapter.py`) for local Sent mbox files in profiles or
//! folders, with injectable profile discovery in [`ThunderbirdProfileDiscovery`].
//! MBOX file runs the stdlib-only [`MboxFileSourceAdapter`]
//! (`scripts/mbox_file_adapter.py`) for generic `.mbox` files/folders. IMAP
//! runs the stdlib-only [`ImapSourceAdapter`] (`scripts/imap_adapter.py`).
//! Adding a future Adapter only needs to implement [`SourceAdapter`], register
//! it, and produce the same `.eml` + manifest layout; downstream stages stay
//! Adapter-agnostic.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::fmt;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::credential_store::{CredentialStore, source_credential_target};
use crate::pipeline::{self, PipelinePaths, RunError};
use crate::source_profiles::{
    GraphConnectionProfile, ImapConnectionProfile, ImapSecurity, ProfileStoreError,
    is_valid_entra_client_id, load_graph_profile, load_imap_profile, remove_graph_profile,
    remove_imap_profile, save_graph_profile, save_imap_profile,
};

/// Relative path of the Workspace Source registry (Safe Zone metadata only).
pub const SOURCES_REL_PATH: &str = "data/safe/sources.json";
pub const PROVIDER_OUTLOOK_PST: &str = "outlook_pst";
pub const PROVIDER_OUTLOOK_NEW_PST: &str = "outlook_new_pst";
pub const PROVIDER_GMAIL_TAKEOUT: &str = "gmail_takeout";
pub const PROVIDER_MBOX_FILE: &str = "mbox_file";
pub const PROVIDER_EML_FILES: &str = "eml_files";
pub const PROVIDER_THUNDERBIRD: &str = "thunderbird";
pub const PROVIDER_IMAP: &str = "imap";
pub const PROVIDER_MICROSOFT_GRAPH: &str = "microsoft_graph";
pub const PREVIEW_TIMEOUT: Duration = Duration::from_secs(120);
pub const IMPORT_TIMEOUT: Duration = Duration::from_secs(300);
pub const MAX_LABEL_CHARS: usize = 80;

const SOURCES_SCHEMA: u32 = 1;
const PST_PATH_OPTION: &str = "pstPath";
const EML_PATH_OPTION: &str = "emlPath";
const GMAIL_PATHS_OPTION: &str = "gmailPaths";
const GMAIL_PATH_OPTION: &str = "gmailPath";
const THUNDERBIRD_PATH_OPTION: &str = "thunderbirdPath";
const MBOX_PATHS_OPTION: &str = "mboxPaths";
const MBOX_PATH_OPTION: &str = "mboxPath";
const IMPORT_MANIFEST_FILE: &str = "import_manifest.jsonl";

fn is_zero_u32(value: &u32) -> bool {
    *value == 0
}
static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

fn unique_suffix() -> String {
    format!(
        "{}-{}",
        std::process::id(),
        TEMP_COUNTER.fetch_add(1, Ordering::Relaxed)
    )
}

/// Static descriptor for one Source Type in the Add source catalog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SourceTypeDescriptor {
    pub id: &'static str,
    pub label: &'static str,
    pub prefix: &'static str,
    pub description: &'static str,
    pub available: bool,
    pub availability_note: Option<&'static str>,
    /// True for Network Sources whose credentials live in Windows Credential
    /// Manager and whose connection profiles live in the Private Zone.
    pub network: bool,
}

/// The eight Source Types in the agreed display order. Classic Outlook, new
/// Outlook, Gmail / Google Workspace, MBOX file, EML files, Thunderbird,
/// read-only IMAP, and read-only Microsoft Graph are available.
pub const SOURCE_TYPE_CATALOG: [SourceTypeDescriptor; 8] = [
    SourceTypeDescriptor {
        id: PROVIDER_OUTLOOK_PST,
        label: "Outlook (classic desktop)",
        prefix: "outlook",
        description: "Export Sent Items to a .pst file, then convert Sent mail to .eml files in your Private Zone.",
        available: true,
        availability_note: None,
        network: false,
    },
    SourceTypeDescriptor {
        id: PROVIDER_OUTLOOK_NEW_PST,
        label: "Outlook (new for Windows)",
        prefix: "outlook_new",
        description: "Export Sent mail from new Outlook to a mail-only .pst file (Settings → Files → Export → Get started); calendar and contacts are not included.",
        available: true,
        availability_note: None,
        network: false,
    },
    SourceTypeDescriptor {
        id: PROVIDER_GMAIL_TAKEOUT,
        label: "Gmail / Google Workspace",
        prefix: "gmail",
        description: "Export Gmail or Google Workspace mail with Google Takeout: Takeout → Mail, Sent label or all mail, download/unzip, then choose the .mbox, .zip, or .tgz archive.",
        available: true,
        availability_note: None,
        network: false,
    },
    SourceTypeDescriptor {
        id: PROVIDER_MBOX_FILE,
        label: "MBOX file",
        prefix: "mbox",
        description: "Generic .mbox export from Apple Mail, Thunderbird export, or another mail tool; choose one or more .mbox files or a folder of .mbox files.",
        available: true,
        availability_note: None,
        network: false,
    },
    SourceTypeDescriptor {
        id: PROVIDER_EML_FILES,
        label: "EML files",
        prefix: "eml",
        description: "Folder (scanned recursively for .eml files) or .zip archive of .eml files, such as a Windows Mail/People export or any .eml collection.",
        available: true,
        availability_note: None,
        network: false,
    },
    SourceTypeDescriptor {
        id: PROVIDER_THUNDERBIRD,
        label: "Thunderbird",
        prefix: "thunderbird",
        description: "Import local Sent mail from a Thunderbird profile folder or plain mbox file. Close Thunderbird before importing; the profile is never modified and password stores are not read.",
        available: true,
        availability_note: None,
        network: false,
    },
    SourceTypeDescriptor {
        id: PROVIDER_IMAP,
        label: "IMAP (read-only)",
        prefix: "imap",
        description: "Read-only IMAP Sent folder with an app password.",
        available: true,
        availability_note: None,
        network: true,
    },
    SourceTypeDescriptor {
        id: PROVIDER_MICROSOFT_GRAPH,
        label: "Microsoft 365 / Outlook.com (read-only)",
        prefix: "graph",
        description: "Read-only Microsoft 365 or Outlook.com Sent Items through Microsoft Graph.",
        available: true,
        availability_note: None,
        network: true,
    },
];

/// Source Type catalog descriptors in catalog order.
pub fn source_type_catalog() -> &'static [SourceTypeDescriptor] {
    &SOURCE_TYPE_CATALOG
}

/// Look up one Source Type descriptor by its stable id.
pub fn source_type_descriptor(source_type: &str) -> Option<&'static SourceTypeDescriptor> {
    SOURCE_TYPE_CATALOG
        .iter()
        .find(|descriptor| descriptor.id == source_type)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceProviderOption {
    pub id: String,
    pub label: String,
    pub description: String,
    pub available: bool,
    pub availability_note: Option<String>,
    pub network: bool,
}

/// "Add source" options derived from the Source Type catalog.
pub fn provider_catalog() -> Vec<SourceProviderOption> {
    SOURCE_TYPE_CATALOG
        .iter()
        .map(|descriptor| SourceProviderOption {
            id: descriptor.id.to_string(),
            label: descriptor.label.to_string(),
            description: descriptor.description.to_string(),
            available: descriptor.available,
            availability_note: descriptor.availability_note.map(str::to_string),
            network: descriptor.network,
        })
        .collect()
}

fn source_type_label(source_type: &str) -> String {
    source_type_descriptor(source_type)
        .map(|descriptor| descriptor.label.to_string())
        .unwrap_or_else(|| "Unknown source".to_string())
}

fn available_source_type_labels() -> String {
    let labels: Vec<&str> = SOURCE_TYPE_CATALOG
        .iter()
        .filter(|descriptor| descriptor.available)
        .map(|descriptor| descriptor.label)
        .collect();
    match labels.as_slice() {
        [] => "no Source Types".to_string(),
        [only] => only.to_string(),
        _ => format!(
            "{} and {}",
            labels[..labels.len() - 1].join(", "),
            labels[labels.len() - 1]
        ),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceStatus {
    Registered,
    Imported,
}

fn default_status() -> SourceStatus {
    SourceStatus::Registered
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceImportCounts {
    pub imported: u32,
    pub skipped: u32,
    pub dropped: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceView {
    pub source_id: String,
    #[serde(rename = "type")]
    pub source_type: String,
    pub type_label: String,
    pub label: String,
    pub created_at: String,
    pub status: SourceStatus,
    pub import_counts: Option<SourceImportCounts>,
    pub last_imported_at: Option<String>,
    pub eml_directory: Option<String>,
    pub manifest_path: Option<String>,
    /// Network Sources only: whether Source Credentials are stored in Windows
    /// Credential Manager. `None` for local-file Source Types.
    #[serde(default)]
    pub credentials_saved: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourcesView {
    pub providers: Vec<SourceProviderOption>,
    pub sources: Vec<SourceView>,
    pub problem: Option<String>,
}

/// On-disk `data/safe/sources.json` shape (snake_case metadata only).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct SourcesFile {
    schema: u32,
    #[serde(default)]
    sources: Vec<SourceRecord>,
}

impl Default for SourcesFile {
    fn default() -> Self {
        Self {
            schema: SOURCES_SCHEMA,
            sources: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct SourceRecord {
    source_id: String,
    #[serde(rename = "type")]
    source_type: String,
    label: String,
    created_at: String,
    #[serde(default = "default_status")]
    status: SourceStatus,
    #[serde(default)]
    import: Option<ImportSummary>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct ImportSummary {
    imported: u32,
    skipped: u32,
    dropped: u32,
    folders: Vec<String>,
    eml_directory: String,
    manifest_path: String,
    imported_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum AddSourceOutcome {
    Added {
        source: SourceView,
        view: SourcesView,
    },
    Invalid {
        field: String,
        message: String,
    },
    UnsupportedProvider {
        provider: String,
        message: String,
    },
    Failed {
        message: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceFolderInfo {
    pub folder: String,
    pub total_messages: u32,
    pub from_match_messages: u32,
    pub candidate: bool,
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub sent_label_messages: u32,
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub candidate_messages: u32,
}

pub use SourceFolderInfo as PstFolderInfo;

/// One file-based Source candidate (for example an EML folder or archive).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceFileInfo {
    pub file: String,
    pub total_messages: u32,
    pub from_match_messages: u32,
    pub candidate: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourcePreview {
    pub pst_file_name: String,
    pub configured_address_count: u32,
    pub folders: Vec<SourceFolderInfo>,
    pub candidate_folder_count: u32,
    pub candidate_message_count: u32,
    /// File-based candidates (EML files and later local file Sources); empty
    /// for PST folder previews.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<SourceFileInfo>,
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub total_message_count: u32,
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub sent_label_message_count: u32,
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub from_match_message_count: u32,
}

pub use SourcePreview as PstPreview;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceImportResult {
    pub source_id: String,
    pub imported: u32,
    pub skipped: u32,
    pub dropped: u32,
    pub skip_reasons: BTreeMap<String, u32>,
    pub drop_reasons: BTreeMap<String, u32>,
    pub folders: Vec<String>,
    pub eml_directory: String,
    pub manifest_path: String,
}

pub use SourceImportResult as PstImportResult;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceErrorCode {
    PstNotFound,
    InvalidPst,
    EmptyPst,
    EmlNotFound,
    EmptyEml,
    InvalidEmlArchive,
    SetupMissing,
    SetupInvalid,
    NoConfiguredAddresses,
    NoFoldersSelected,
    UnknownFolder,
    NotSentFolder,
    InvalidSourceId,
    UnknownSource,
    UnsupportedSourceType,
    AdapterUnavailable,
    AdapterMissing,
    AdapterFailed,
    Timeout,
    MalformedOutput,
    StoreFailed,
    ReplaceFailed,
    InvalidLabel,
    SourcesStoreCorrupt,
    ExportNotFound,
    EmptyExport,
    InvalidArchive,
    InvalidExport,
    NoSentCandidates,
    UnknownEntry,
    AuthFailed,
    ImapAccessDisabled,
    MissingCredentials,
    InvalidSettings,
    NetworkFailed,
    NetworkTimeout,
    TlsFailed,
    CredentialStoreFailed,
    ProfileMissing,
    ProfileInvalid,
    ProfileWriteFailed,
    NotNetworkSource,
    AdminConsentRequired,
    SignInExpired,
    SignInDeclined,
    SignInCancelled,
    InvalidClient,
    CredentialExpired,
    RateLimited,
}

impl SourceErrorCode {
    fn parse(code: &str) -> Self {
        match code {
            "pst_not_found" => Self::PstNotFound,
            "invalid_pst" => Self::InvalidPst,
            "empty_pst" => Self::EmptyPst,
            "eml_not_found" => Self::EmlNotFound,
            "empty_eml" => Self::EmptyEml,
            "invalid_eml_archive" => Self::InvalidEmlArchive,
            "export_not_found" => Self::ExportNotFound,
            "empty_export" => Self::EmptyExport,
            "invalid_archive" => Self::InvalidArchive,
            "invalid_export" => Self::InvalidExport,
            "no_sent_candidates" => Self::NoSentCandidates,
            "unknown_entry" => Self::UnknownEntry,
            "setup_missing" => Self::SetupMissing,
            "setup_invalid" => Self::SetupInvalid,
            "no_configured_addresses" => Self::NoConfiguredAddresses,
            "no_folders_selected" => Self::NoFoldersSelected,
            "unknown_folder" => Self::UnknownFolder,
            "not_sent_folder" => Self::NotSentFolder,
            "invalid_source_id" => Self::InvalidSourceId,
            "unknown_source" => Self::UnknownSource,
            "unsupported_source_type" => Self::UnsupportedSourceType,
            "adapter_unavailable" => Self::AdapterUnavailable,
            "adapter_missing" => Self::AdapterMissing,
            "adapter_failed" => Self::AdapterFailed,
            "timeout" => Self::Timeout,
            "malformed_output" => Self::MalformedOutput,
            "store_failed" => Self::StoreFailed,
            "replace_failed" => Self::ReplaceFailed,
            "invalid_label" => Self::InvalidLabel,
            "sources_store_corrupt" => Self::SourcesStoreCorrupt,
            "auth_failed" => Self::AuthFailed,
            "imap_access_disabled" => Self::ImapAccessDisabled,
            "missing_credentials" => Self::MissingCredentials,
            "invalid_settings" => Self::InvalidSettings,
            "network_failed" => Self::NetworkFailed,
            "network_timeout" => Self::NetworkTimeout,
            "tls_failed" => Self::TlsFailed,
            "credential_store_failed" => Self::CredentialStoreFailed,
            "profile_missing" => Self::ProfileMissing,
            "profile_invalid" => Self::ProfileInvalid,
            "profile_write_failed" => Self::ProfileWriteFailed,
            "not_network_source" => Self::NotNetworkSource,
            "admin_consent_required" => Self::AdminConsentRequired,
            "sign_in_expired" => Self::SignInExpired,
            "sign_in_declined" => Self::SignInDeclined,
            "sign_in_cancelled" => Self::SignInCancelled,
            "invalid_client" => Self::InvalidClient,
            "credential_expired" => Self::CredentialExpired,
            "rate_limited" => Self::RateLimited,
            _ => Self::AdapterFailed,
        }
    }

    /// (title, message, hint) shown for a Source Adapter failure.
    pub fn presentation(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::PstNotFound => (
                "PST file not found",
                "The selected .pst file was not found. It may have been moved or renamed.",
                "Export Sent Items from Outlook classic to a .pst file, then choose that file.",
            ),
            Self::InvalidPst => (
                "PST file could not be read",
                "The selected file is not a valid Outlook PST file or it is malformed.",
                "Re-export Sent Items from Outlook classic (File > Open & Export > Import/Export) and try again.",
            ),
            Self::EmptyPst => (
                "PST file has no mail",
                "The PST file opened but contains no mail folders with messages.",
                "Make sure the export includes Sent Items, then try again.",
            ),
            Self::EmlNotFound => (
                "EML input not found",
                "The selected EML folder or .zip file was not found. It may have been moved or renamed.",
                "Choose the folder or .zip export of .eml files, then try again.",
            ),
            Self::EmptyEml => (
                "No .eml files found",
                "The selected folder or .zip archive does not contain any .eml files.",
                "Choose a folder or .zip export that contains .eml messages, then try again.",
            ),
            Self::InvalidEmlArchive => (
                "EML archive could not be read",
                "The selected .zip file is not a valid archive or it is corrupt.",
                "Choose a valid .zip archive of .eml files, or choose a folder instead.",
            ),
            Self::ExportNotFound => (
                "Export not found",
                "The selected Takeout export, archive, or folder was not found. It may have been moved or renamed.",
                "Download or extract the Google Takeout export again, then choose the .mbox, .zip, .tgz, or folder.",
            ),
            Self::EmptyExport => (
                "Export has no mail",
                "No messages were found in the selected Takeout export or archive.",
                "Choose a Takeout mail export that includes the Sent label or all mail (.mbox, .zip, or .tgz).",
            ),
            Self::InvalidArchive => (
                "Takeout archive could not be opened",
                "The selected .zip or .tgz archive is damaged or contains unsafe paths.",
                "Download the Takeout archive again, or extract it and choose the .mbox files or folder.",
            ),
            Self::InvalidExport => (
                "Export could not be read",
                "The selected file is not a supported Takeout mail export or it is malformed.",
                "Choose an extracted .mbox file, a .zip or .tgz Takeout archive, or a folder of .mbox files.",
            ),
            Self::NoSentCandidates => (
                "No Sent mail candidates found",
                "No messages matched your configured sending addresses and the Gmail Sent label.",
                "Export the Sent label (or all mail) from Google Takeout, or check your configured sending addresses and try again.",
            ),
            Self::UnknownEntry => (
                "Export entry not found",
                "One of the selected export entries is not present in this Takeout export.",
                "Inspect the export again and choose from the listed entries.",
            ),
            Self::SetupMissing | Self::SetupInvalid => (
                "Workspace setup is incomplete",
                "The Workspace has no readable sending-address setup, so Sent mail cannot be verified.",
                "Finish Workspace setup with your sending addresses, then try again.",
            ),
            Self::NoConfiguredAddresses => (
                "No sending addresses configured",
                "Workspace setup has no sending addresses, so Sent mail cannot be verified.",
                "Add your sending addresses in Workspace setup, then try again.",
            ),
            Self::NoFoldersSelected => (
                "No folders selected",
                "Select at least one Sent folder to import.",
                "Go back, select the Sent Items folder, and confirm the import.",
            ),
            Self::UnknownFolder => (
                "Folder not found in PST",
                "One of the selected folders is not present in the selected PST file.",
                "Inspect the PST again and choose from the listed folders.",
            ),
            Self::NotSentFolder => (
                "Not a Sent folder",
                "Only folders that look like Sent folders can be converted into sent mail.",
                "Select the Sent Items folder, then confirm the import.",
            ),
            Self::InvalidSourceId => (
                "Invalid source",
                "The source identifier is not valid.",
                "Start the Add source flow again.",
            ),
            Self::UnknownSource => (
                "Source not found",
                "This source is not recorded in the Workspace.",
                "Add the Outlook source again from Mail sources.",
            ),
            Self::UnsupportedSourceType => (
                "Source type not supported",
                "This source type cannot be imported yet.",
                "Add an Outlook (classic desktop) source.",
            ),
            Self::AdapterUnavailable | Self::AdapterMissing => (
                "PST Adapter is missing",
                "The bundled Python pipeline or its libpff-python wheel is not available.",
                pipeline::VENDOR_HINT,
            ),
            Self::AdapterFailed => (
                "PST conversion failed",
                "The PST Adapter could not complete. The original PST file was not modified.",
                "Check the PST file and try again, or run Diagnostics.",
            ),
            Self::Timeout => (
                "PST Adapter timed out",
                "The PST Adapter did not finish in time.",
                "Try again; for a very large PST, export Sent Items to a smaller PST first.",
            ),
            Self::MalformedOutput => (
                "Unexpected PST Adapter output",
                "The PST Adapter returned output that could not be read. No mail was modified.",
                "Run Diagnostics to verify the bundled pipeline, then try again.",
            ),
            Self::StoreFailed => (
                "Source list could not be saved",
                "The Workspace source list (data/safe/sources.json) could not be written. Your previous converted mail was kept.",
                "Check that the Workspace folder is writable, then try again.",
            ),
            Self::ReplaceFailed => (
                "Converted mail could not be replaced",
                "The new export could not be swapped into the Private Zone. Your previous converted mail was kept.",
                "Check that the Workspace folder is writable, then try again.",
            ),
            Self::InvalidLabel => (
                "Source name is invalid",
                "Source names must be 1 to 80 characters and cannot contain control characters.",
                "Change the source name, then try again.",
            ),
            Self::SourcesStoreCorrupt => (
                "Source list could not be read",
                "The Workspace source list (data/safe/sources.json) is unreadable or has an unsupported schema.",
                "Restore data/safe/sources.json from backup or choose another Workspace.",
            ),
            Self::AuthFailed => (
                "IMAP sign-in was rejected",
                "The mail server rejected the username or app password.",
                "Check that IMAP is enabled and use an app password; for Gmail, create one with 2-Step Verification on, or update the password in Import again.",
            ),
            Self::ImapAccessDisabled => (
                "IMAP access is not available",
                "The mail server did not allow IMAP access for this account.",
                "Enable IMAP in your mail service's settings, or use a local export Source Type instead.",
            ),
            Self::MissingCredentials => (
                "Credentials are missing",
                "This Network Source has no saved app password to use.",
                "Enter the app password for this Source to reconnect, then try again.",
            ),
            Self::InvalidSettings => (
                "IMAP settings are invalid",
                "Check the mail server host, port, TLS mode, and username.",
                "Use a listed preset or provide a custom host, a port from 1 to 65535, implicit TLS or STARTTLS, and a username.",
            ),
            Self::NetworkFailed => (
                "Could not reach the mail server",
                "The connection to the IMAP server failed.",
                "Check your internet connection and the server address, then try again.",
            ),
            Self::NetworkTimeout => (
                "Mail server timed out",
                "The IMAP server did not respond in time.",
                "Check your internet connection and try again.",
            ),
            Self::TlsFailed => (
                "Secure connection failed",
                "The TLS certificate could not be verified for this mail server.",
                "Use a preset server and port for this Source Type; certificate verification is always on.",
            ),
            Self::CredentialStoreFailed => (
                "Credentials could not be saved",
                "The app password could not be stored in Windows Credential Manager. No converted mail was replaced.",
                "Check Windows Credential Manager access, then try again.",
            ),
            Self::ProfileMissing => (
                "Connection profile is missing",
                "This Network Source has no saved connection profile in the Private Zone.",
                "Add the Source again with its mail server details; existing converted mail stays in the Private Zone.",
            ),
            Self::ProfileInvalid => (
                "Connection profile is unreadable",
                "The saved connection profile for this Network Source is invalid.",
                "Add the Source again without changing your existing converted mail.",
            ),
            Self::ProfileWriteFailed => (
                "Connection profile could not be saved",
                "The connection profile could not be written to the Private Zone. No converted mail was replaced.",
                "Check that the Workspace folder is writable, then try again.",
            ),
            Self::NotNetworkSource => (
                "Not a Network Source",
                "Only Network Sources store Source Credentials.",
                "Use Import again for local-file Sources.",
            ),
            Self::AdminConsentRequired => (
                "Administrator approval is required",
                "Microsoft reported that administrator consent is required before this app can read the mailbox.",
                "Ask your organization's Microsoft 365 administrator to grant consent, or use a local export Source Type.",
            ),
            Self::SignInExpired => (
                "Sign-in code expired",
                "The Microsoft sign-in code expired before it was approved.",
                "Start sign-in again to get a new code.",
            ),
            Self::SignInDeclined => (
                "Sign-in was declined",
                "Microsoft consent was declined or access was not granted.",
                "Start sign-in again and grant the read-only Mail.Read permission.",
            ),
            Self::SignInCancelled => (
                "Sign-in cancelled",
                "Microsoft sign-in was cancelled before it finished.",
                "Start sign-in again when you are ready.",
            ),
            Self::InvalidClient => (
                "Application client ID was rejected",
                "Microsoft did not recognize this app registration client ID.",
                "Check the Entra application client ID and its public client settings, then try again.",
            ),
            Self::CredentialExpired => (
                "Saved Microsoft sign-in expired",
                "The saved Microsoft sign-in was expired or revoked.",
                "Sign in with Microsoft again to reconnect; existing converted mail was left untouched.",
            ),
            Self::RateLimited => (
                "Microsoft Graph is throttling requests",
                "Microsoft asked the app to slow down and the retry limit was reached.",
                "Wait a few minutes, then try again.",
            ),
        }
    }

    /// Source-Type-aware presentation: Network Sources and EML/Gmail keep
    /// tailored wording; other Source Types keep the classic PST text.
    pub fn presentation_for(self, source_type: &str) -> (&'static str, &'static str, &'static str) {
        if source_type == PROVIDER_MICROSOFT_GRAPH {
            match self {
                Self::AdapterUnavailable | Self::AdapterMissing => (
                    "Microsoft Graph Adapter is missing",
                    "The bundled Python pipeline is not available.",
                    pipeline::VENDOR_HINT,
                ),
                Self::AdapterFailed => (
                    "Microsoft Graph import failed",
                    "The Microsoft Graph Adapter could not complete. Existing converted mail was not replaced.",
                    "Try again, or run Diagnostics to verify the bundled pipeline.",
                ),
                Self::Timeout => (
                    "Microsoft Graph Adapter timed out",
                    "The Microsoft Graph Adapter did not finish in time. Existing converted mail was not replaced.",
                    "Try again; for a very large Sent Items folder, try again later.",
                ),
                Self::MalformedOutput => (
                    "Unexpected Microsoft Graph response",
                    "The Microsoft Graph Adapter returned output that could not be read. Existing converted mail was not touched.",
                    "Try again, or run Diagnostics to verify the bundled pipeline.",
                ),
                Self::MissingCredentials => (
                    "Microsoft sign-in is required",
                    "This Microsoft 365 / Outlook.com source has no saved refresh token to use.",
                    "Sign in with Microsoft again for this source, then try again.",
                ),
                Self::CredentialExpired => (
                    "Saved Microsoft sign-in expired",
                    "The saved Microsoft sign-in for this source is expired or was revoked. Existing converted mail was left untouched.",
                    "Sign in with Microsoft again to reconnect; no new Source is needed.",
                ),
                Self::AdminConsentRequired => (
                    "Administrator approval is required",
                    "Microsoft reported that an organization administrator must approve this app before it can read the mailbox. Personal accounts do not need this step.",
                    "Ask your work or school Microsoft 365 administrator to grant admin consent for your app registration, then sign in again. Alternatively use a local export Source Type.",
                ),
                Self::SignInExpired => (
                    "Sign-in code expired",
                    "The Microsoft verification code expired before sign-in was approved.",
                    "Sign in with Microsoft again to get a fresh code.",
                ),
                Self::SignInDeclined => (
                    "Sign-in was declined",
                    "Microsoft consent was declined or the Mail.Read permission was not granted.",
                    "Sign in with Microsoft again and approve the read-only Mail.Read permission; your organization may still need admin approval.",
                ),
                Self::SignInCancelled => (
                    "Sign-in cancelled",
                    "Microsoft sign-in was cancelled before it finished.",
                    "Sign in with Microsoft again when you are ready.",
                ),
                Self::InvalidClient => (
                    "App client ID was rejected",
                    "Microsoft did not recognize this Entra application client ID. Check the app registration is in the supported accounts mode and has public client flows enabled.",
                    "Copy the Application (client) ID from your own free Entra app registration again, then sign in.",
                ),
                Self::InvalidSettings => (
                    "Microsoft Graph settings are invalid",
                    "Enter a valid Entra application client ID (GUID) from your own app registration.",
                    "Use the Application (client) ID shown in your Entra app registration; no project-owned client ID is assumed.",
                ),
                Self::AuthFailed => (
                    "Microsoft sign-in could not be completed",
                    "Microsoft did not allow this sign-in or token request.",
                    "Start sign-in again; if it keeps failing, check the app registration settings or use a local export Source Type.",
                ),
                Self::NetworkFailed => (
                    "Could not reach Microsoft Graph",
                    "The request to Microsoft Graph or Microsoft sign-in failed.",
                    "Check your internet connection, then try again.",
                ),
                Self::NetworkTimeout => (
                    "Microsoft sign-in timed out",
                    "Microsoft Graph or Microsoft sign-in did not respond in time.",
                    "Check your internet connection and try again.",
                ),
                Self::TlsFailed => (
                    "Secure connection to Microsoft failed",
                    "The TLS certificate for Microsoft could not be verified.",
                    "Check the Windows date/time and network, then try again. Certificate verification is always on.",
                ),
                Self::CredentialStoreFailed => (
                    "Microsoft sign-in could not be saved",
                    "The Microsoft Graph refresh token could not be stored in Windows Credential Manager. No converted mail was replaced.",
                    "Check Windows Credential Manager access, then sign in again.",
                ),
                Self::ProfileMissing => (
                    "Sign-in profile is missing",
                    "This Microsoft 365 / Outlook.com source has no saved client ID and account profile in the Private Zone.",
                    "Add the Source again; existing converted mail stays in the Private Zone.",
                ),
                Self::ProfileInvalid => (
                    "Sign-in profile is unreadable",
                    "The saved client ID and account profile for this Microsoft 365 / Outlook.com source is invalid.",
                    "Add the Source again without changing your existing converted mail.",
                ),
                Self::ProfileWriteFailed => (
                    "Sign-in profile could not be saved",
                    "The client ID and account profile could not be written to the Private Zone. No converted mail was replaced.",
                    "Check that the Workspace folder is writable, then sign in again.",
                ),
                Self::NoSentCandidates => (
                    "Sent Items folder not found",
                    "Microsoft Graph did not return the well-known sentitems folder for this mailbox.",
                    "Check that this account has Sent Items mail, then try again or use a local export Source Type.",
                ),
                Self::UnknownFolder | Self::NotSentFolder => (
                    "Sent Items folder is not selected",
                    "Only the well-known Sent Items folder can be previewed and imported through Microsoft Graph.",
                    "Go back and select the Sent Items folder, then confirm the import.",
                ),
                Self::NoFoldersSelected => (
                    "No folder selected",
                    "Select the Sent Items folder to import.",
                    "Go back, select Sent Items, and confirm the import.",
                ),
                _ => self.presentation(),
            }
        } else if source_type == PROVIDER_IMAP {
            match self {
                Self::NoSentCandidates => (
                    "No Sent folder found",
                    "The IMAP server did not report a Sent folder with the \\Sent special-use flag.",
                    "Check that your mailbox has a Sent folder and try again, or use a local export Source Type.",
                ),
                _ => self.presentation(),
            }
        } else if source_type == PROVIDER_EML_FILES {
            match self {
                Self::AdapterUnavailable | Self::AdapterMissing => (
                    "EML Adapter is missing",
                    "The bundled Python pipeline is not available.",
                    pipeline::VENDOR_HINT,
                ),
                Self::AdapterFailed => (
                    "EML import failed",
                    "The EML Adapter could not complete. The original files were not modified.",
                    "Check the folder or .zip file and try again, or run Diagnostics.",
                ),
                Self::Timeout => (
                    "EML Adapter timed out",
                    "The EML Adapter did not finish in time.",
                    "Try again; for a very large folder or archive, choose a smaller export first.",
                ),
                Self::MalformedOutput => (
                    "Unexpected EML Adapter output",
                    "The EML Adapter returned output that could not be read. No mail was modified.",
                    "Run Diagnostics to verify the bundled pipeline, then try again.",
                ),
                _ => self.presentation(),
            }
        } else if source_type == PROVIDER_GMAIL_TAKEOUT {
            match self {
                Self::AdapterUnavailable | Self::AdapterMissing => (
                    "Gmail Adapter is missing",
                    "The bundled Python pipeline is not available.",
                    pipeline::VENDOR_HINT,
                ),
                Self::AdapterFailed => (
                    "Gmail import failed",
                    "The Gmail Adapter could not complete. The original export was not modified.",
                    "Check the Takeout export and try again, or run Diagnostics.",
                ),
                Self::Timeout => (
                    "Gmail Adapter timed out",
                    "The Gmail Adapter did not finish in time.",
                    "Try again; for a very large Takeout export, choose a smaller archive or fewer split parts first.",
                ),
                Self::MalformedOutput => (
                    "Unexpected Gmail Adapter output",
                    "The Gmail Adapter returned output that could not be read. No mail was modified.",
                    "Run Diagnostics to verify the bundled pipeline, then try again.",
                ),
                _ => self.presentation(),
            }
        } else if source_type == PROVIDER_THUNDERBIRD {
            match self {
                Self::AdapterUnavailable | Self::AdapterMissing => (
                    "Thunderbird Adapter is missing",
                    "The bundled Python pipeline is not available.",
                    pipeline::VENDOR_HINT,
                ),
                Self::AdapterFailed => (
                    "Thunderbird import failed",
                    "The Thunderbird Adapter could not complete. The original Thunderbird profile was not modified.",
                    "Close Thunderbird, check the profile folder or mbox file and try again, or run Diagnostics.",
                ),
                Self::Timeout => (
                    "Thunderbird Adapter timed out",
                    "The Thunderbird Adapter did not finish in time.",
                    "Close Thunderbird and try again; for a very large profile, choose a smaller mail folder or Sent mbox file first.",
                ),
                Self::MalformedOutput => (
                    "Unexpected Thunderbird Adapter output",
                    "The Thunderbird Adapter returned output that could not be read. No mail was modified.",
                    "Run Diagnostics to verify the bundled pipeline, then try again.",
                ),
                Self::ExportNotFound => (
                    "Thunderbird profile or mbox not found",
                    "The selected Thunderbird profile folder, mail folder, or mbox file was not found. It may have been moved or renamed.",
                    "Close Thunderbird, then choose a Thunderbird profile folder, mail folder, or Sent mbox file, or type its path.",
                ),
                Self::EmptyExport => (
                    "Thunderbird profile has no Sent mail",
                    "No Sent-named mbox files such as Sent or Sent Items were found in the selected Thunderbird profile or folder.",
                    "Close Thunderbird and choose a Thunderbird profile folder that contains Sent or Sent Items mbox files, or choose a Sent mbox file directly.",
                ),
                Self::InvalidExport => (
                    "Thunderbird mail could not be read",
                    "A selected Thunderbird profile or Sent mbox file could not be read. The original profile was not modified.",
                    "Close Thunderbird, check that the profile folder is readable, or choose a plain local Sent mbox file, then try again.",
                ),
                Self::NoSentCandidates => (
                    "No Thunderbird Sent mail candidates found",
                    "No messages in the Sent-named Thunderbird mbox files matched your configured sending addresses.",
                    "Close Thunderbird, check that the Sent mbox files contain mail from your configured addresses, then try again.",
                ),
                Self::UnknownEntry => (
                    "Mbox file not found in Thunderbird profile",
                    "One of the selected Sent mbox files is not present in the selected Thunderbird profile or folder.",
                    "Close Thunderbird, inspect the profile folder again, and choose from the listed Sent mbox files.",
                ),
                Self::NoFoldersSelected => (
                    "No Sent mbox files selected",
                    "Select at least one Sent mbox file to import.",
                    "Go back, select a Sent mbox file, and confirm the import.",
                ),
                _ => self.presentation(),
            }
        } else if source_type == PROVIDER_MBOX_FILE {
            match self {
                Self::ExportNotFound => (
                    "MBOX file not found",
                    "The selected .mbox file or folder was not found. It may have been moved or renamed.",
                    "Choose a .mbox file or a folder of .mbox files, then try again.",
                ),
                Self::EmptyExport => (
                    "MBOX export has no mail",
                    "No messages were found in the selected .mbox file or folder.",
                    "Choose a non-empty .mbox export or a folder that contains .mbox files, then try again.",
                ),
                Self::InvalidExport => (
                    "MBOX export could not be read",
                    "The selected file is not a valid .mbox export or it is malformed.",
                    "Choose a standard .mbox file exported from Apple Mail, Thunderbird, or another mail tool, or a folder of .mbox files.",
                ),
                Self::NoSentCandidates => (
                    "No Sent mail candidates found",
                    "No Sent-named .mbox files contained messages from your configured sending addresses.",
                    "Choose Sent-named .mbox files exported from your mail app, or check your configured sending addresses and try again.",
                ),
                Self::UnknownEntry => (
                    "MBOX file not found in export",
                    "One of the selected .mbox files is not present in this selection.",
                    "Inspect the export again and choose from the listed files.",
                ),
                Self::AdapterUnavailable | Self::AdapterMissing => (
                    "MBOX Adapter is missing",
                    "The bundled Python pipeline is not available.",
                    pipeline::VENDOR_HINT,
                ),
                Self::AdapterFailed => (
                    "MBOX import failed",
                    "The MBOX Adapter could not complete. The original export was not modified.",
                    "Check the .mbox files or folder and try again, or run Diagnostics.",
                ),
                Self::Timeout => (
                    "MBOX Adapter timed out",
                    "The MBOX Adapter did not finish in time.",
                    "Try again; for a very large export, choose fewer .mbox files first.",
                ),
                Self::MalformedOutput => (
                    "Unexpected MBOX Adapter output",
                    "The MBOX Adapter returned output that could not be read. No mail was modified.",
                    "Run Diagnostics to verify the bundled pipeline, then try again.",
                ),
                _ => self.presentation(),
            }
        } else {
            self.presentation()
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum SourcePreviewOutcome {
    Ready {
        preview: SourcePreview,
    },
    Error {
        code: SourceErrorCode,
        title: String,
        message: String,
        hint: String,
    },
}

pub use SourcePreviewOutcome as PstPreviewOutcome;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum SourceImportOutcome {
    Imported {
        result: SourceImportResult,
        view: SourcesView,
    },
    Error {
        code: SourceErrorCode,
        title: String,
        message: String,
        hint: String,
    },
}

pub use SourceImportOutcome as PstImportOutcome;

/// Adapter-specific input options serialized over the Tauri boundary as a
/// JSON object (for example `{ "pstPath": "..." }` or IMAP connection
/// fields). Keeping options opaque lets Adapter tickets add their own fields
/// without changing the shared workflow signatures.
///
/// `Debug` redacts secret-looking fields (such as `password`) so a stray
/// debug print never leaks a credential into logs.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SourceOptions(pub serde_json::Map<String, serde_json::Value>);

impl fmt::Debug for SourceOptions {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut redacted = serde_json::Map::new();
        for (key, value) in &self.0 {
            let lower = key.to_ascii_lowercase();
            let is_secret = lower.contains("password")
                || lower.contains("secret")
                || lower.contains("token")
                || lower.contains("clientid")
                || lower.contains("client_id")
                || lower == "key";
            if is_secret {
                redacted.insert(key.clone(), serde_json::Value::String("***".to_string()));
            } else {
                redacted.insert(key.clone(), value.clone());
            }
        }
        formatter
            .debug_tuple("SourceOptions")
            .field(&serde_json::Value::Object(redacted))
            .finish()
    }
}

impl SourceOptions {
    pub fn new() -> Self {
        Self(serde_json::Map::new())
    }

    pub fn with(mut self, key: &str, value: impl Into<serde_json::Value>) -> Self {
        self.0.insert(key.to_string(), value.into());
        self
    }

    pub fn pst_path(path: impl Into<String>) -> Self {
        Self::new().with(PST_PATH_OPTION, path.into())
    }

    pub fn eml_path(path: impl Into<String>) -> Self {
        Self::new().with(EML_PATH_OPTION, path.into())
    }

    pub fn gmail_paths<I, S>(paths: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let values = paths
            .into_iter()
            .map(|path| serde_json::Value::String(path.into()))
            .collect();
        Self::new().with(GMAIL_PATHS_OPTION, serde_json::Value::Array(values))
    }

    pub fn thunderbird_path(path: impl Into<String>) -> Self {
        Self::new().with(THUNDERBIRD_PATH_OPTION, path.into())
    }

    pub fn mbox_paths<I, S>(paths: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let values = paths
            .into_iter()
            .map(|path| serde_json::Value::String(path.into()))
            .collect();
        Self::new().with(MBOX_PATHS_OPTION, serde_json::Value::Array(values))
    }

    pub fn mbox_path(path: impl Into<String>) -> Self {
        Self::new().with(MBOX_PATH_OPTION, path.into())
    }

    pub fn get_str(&self, key: &str) -> Option<&str> {
        self.0.get(key).and_then(|value| value.as_str())
    }

    pub fn contains(&self, key: &str) -> bool {
        self.0.contains_key(key)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceCredentialsStatus {
    pub source_id: String,
    pub saved: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum SourceCredentialsStatusOutcome {
    Status {
        status: SourceCredentialsStatus,
    },
    Error {
        code: SourceErrorCode,
        title: String,
        message: String,
        hint: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum ForgetCredentialsOutcome {
    Forgotten {
        source_id: String,
        view: SourcesView,
    },
    Error {
        code: SourceErrorCode,
        title: String,
        message: String,
        hint: String,
    },
}

/// Placeholder store used by local-only compatibility wrappers; Network Source
/// operations always receive a real injected CredentialStore.
struct NoCredentialStore;

impl CredentialStore for NoCredentialStore {
    fn save(
        &self,
        _target: &str,
        _secret: &str,
    ) -> Result<(), crate::credential_store::CredentialError> {
        Err(crate::credential_store::CredentialError(
            "Credential storage is not available in this workflow call.".to_string(),
        ))
    }

    fn load(
        &self,
        _target: &str,
    ) -> Result<Option<String>, crate::credential_store::CredentialError> {
        Err(crate::credential_store::CredentialError(
            "Credential storage is not available in this workflow call.".to_string(),
        ))
    }

    fn delete(&self, _target: &str) -> Result<(), crate::credential_store::CredentialError> {
        Err(crate::credential_store::CredentialError(
            "Credential storage is not available in this workflow call.".to_string(),
        ))
    }
}

/// One detected local Thunderbird profile option shown in the Add source flow.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThunderbirdProfileView {
    pub name: String,
    pub profile_path: String,
    pub is_default: bool,
}

/// Result of discovering default local Thunderbird profiles. `problem` is a
/// safe message (never mail content or password-store data) when a default
/// location, `profiles.ini`, or a listed profile folder was unreadable/missing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThunderbirdDiscoveryView {
    pub profiles: Vec<ThunderbirdProfileView>,
    pub problem: Option<String>,
}

/// Injectable Thunderbird profile discovery over explicit default profile roots
/// (production uses `%APPDATA%\Thunderbird` roots; tests inject synthetic temp
/// roots and never read real user profiles).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThunderbirdProfileDiscovery {
    roots: Vec<PathBuf>,
}

impl ThunderbirdProfileDiscovery {
    pub fn for_current_user() -> Self {
        let mut roots = Vec::new();
        if let Some(appdata) = std::env::var_os("APPDATA") {
            let base = PathBuf::from(appdata);
            roots.push(base.join("Thunderbird"));
            roots.push(base.join("Mozilla").join("Thunderbird"));
        }
        Self { roots }
    }

    pub fn with_roots<I, P>(roots: I) -> Self
    where
        I: IntoIterator<Item = P>,
        P: Into<PathBuf>,
    {
        Self {
            roots: roots.into_iter().map(Into::into).collect(),
        }
    }

    pub fn discover(&self) -> ThunderbirdDiscoveryView {
        let mut profiles: Vec<ThunderbirdProfileView> = Vec::new();
        let mut problem: Option<String> = None;
        let mut seen: BTreeSet<String> = BTreeSet::new();
        for root in &self.roots {
            if !root.exists() {
                continue;
            }
            if !root.is_dir() {
                problem.get_or_insert_with(|| {
                    "A default Thunderbird profile location could not be read. Browse to a profile folder or mbox below."
                        .to_string()
                });
                continue;
            }
            if let Some(ini_path) = find_profiles_ini(root, &mut problem) {
                if !ini_path.is_file() {
                    problem.get_or_insert_with(|| {
                        "Thunderbird profile list (profiles.ini) could not be read. Browse to a profile folder or mbox below."
                            .to_string()
                    });
                } else {
                    match fs::read_to_string(&ini_path) {
                        Ok(text) => {
                            for raw in parse_thunderbird_profiles_ini(&text) {
                                let normalized = normalize_thunderbird_path(&raw.path);
                                let resolved = if raw.is_relative {
                                    root.join(normalized)
                                } else {
                                    PathBuf::from(normalized)
                                };
                                add_thunderbird_profile_candidate(
                                    &resolved,
                                    raw.name,
                                    raw.is_default,
                                    &mut profiles,
                                    &mut seen,
                                    &mut problem,
                                );
                            }
                        }
                        Err(_) => {
                            problem.get_or_insert_with(|| {
                                "Thunderbird profile list (profiles.ini) could not be read. Browse to a profile folder or mbox below."
                                    .to_string()
                            });
                        }
                    }
                }
            }
            for folder_name in ["Profiles", "profiles"] {
                let profiles_dir = root.join(folder_name);
                if !profiles_dir.is_dir() {
                    continue;
                }
                match fs::read_dir(&profiles_dir) {
                    Ok(entries) => {
                        let mut candidates: Vec<PathBuf> = entries
                            .filter_map(|entry| entry.ok())
                            .map(|entry| entry.path())
                            .collect();
                        candidates.sort();
                        for path in candidates {
                            if !path.is_dir() {
                                continue;
                            }
                            let name = path
                                .file_name()
                                .map(|value| value.to_string_lossy().into_owned())
                                .unwrap_or_else(|| "Thunderbird profile".to_string());
                            add_thunderbird_profile_candidate(
                                &path,
                                name,
                                false,
                                &mut profiles,
                                &mut seen,
                                &mut problem,
                            );
                        }
                    }
                    Err(_) => {
                        problem.get_or_insert_with(|| {
                            "Default Thunderbird profile folders could not be read. Browse to a profile folder or mbox below."
                                .to_string()
                        });
                    }
                }
            }
        }
        ThunderbirdDiscoveryView { profiles, problem }
    }
}

fn find_profiles_ini(root: &Path, problem: &mut Option<String>) -> Option<PathBuf> {
    for candidate in ["profiles.ini", "Profiles.ini"] {
        let path = root.join(candidate);
        if path.exists() {
            return Some(path);
        }
    }
    match fs::read_dir(root) {
        Ok(entries) => entries.filter_map(|entry| entry.ok()).find_map(|entry| {
            if entry
                .file_name()
                .to_string_lossy()
                .eq_ignore_ascii_case("profiles.ini")
            {
                Some(entry.path())
            } else {
                None
            }
        }),
        Err(_) => {
            problem.get_or_insert_with(|| {
                "Default Thunderbird profile locations could not be read. Browse to a profile folder or mbox below."
                    .to_string()
            });
            None
        }
    }
}

fn normalize_thunderbird_path(raw: &str) -> String {
    raw.chars()
        .map(|ch| {
            if ch == '/' || ch == '\\' {
                std::path::MAIN_SEPARATOR
            } else {
                ch
            }
        })
        .collect()
}

struct RawThunderbirdIniProfile {
    name: String,
    path: String,
    is_relative: bool,
    is_default: bool,
}

fn parse_thunderbird_profiles_ini(text: &str) -> Vec<RawThunderbirdIniProfile> {
    let mut sections: Vec<(String, BTreeMap<String, String>)> = Vec::new();
    let mut current_section: Option<String> = None;
    let mut current_values: BTreeMap<String, String> = BTreeMap::new();
    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            if let Some(name) = current_section.take() {
                sections.push((name, std::mem::take(&mut current_values)));
            }
            current_section = Some(line[1..line.len() - 1].trim().to_string());
            current_values.clear();
            continue;
        }
        if current_section.is_some()
            && let Some((key, value)) = line.split_once('=')
        {
            current_values.insert(key.trim().to_ascii_lowercase(), value.trim().to_string());
        }
    }
    if let Some(name) = current_section {
        sections.push((name, current_values));
    }
    sections
        .into_iter()
        .filter(|(section, _)| section.to_ascii_lowercase().starts_with("profile"))
        .filter_map(|(_, values)| {
            let path = values.get("path").cloned().unwrap_or_default();
            let trimmed_path = path.trim().trim_matches('"').to_string();
            if trimmed_path.is_empty() {
                return None;
            }
            let name = values
                .get("name")
                .map(|value| value.trim().trim_matches('"').to_string())
                .unwrap_or_default();
            let is_relative = values
                .get("isrelative")
                .map(|value| value.trim() != "0")
                .unwrap_or(true);
            let is_default = values
                .get("default")
                .map(|value| value.trim() == "1")
                .unwrap_or(false);
            Some(RawThunderbirdIniProfile {
                name,
                path: trimmed_path,
                is_relative,
                is_default,
            })
        })
        .collect()
}

fn add_thunderbird_profile_candidate(
    path: &Path,
    name: String,
    is_default: bool,
    profiles: &mut Vec<ThunderbirdProfileView>,
    seen: &mut BTreeSet<String>,
    problem: &mut Option<String>,
) {
    if !path.is_dir() {
        problem.get_or_insert_with(|| {
            "Some Thunderbird profile folders listed in profiles.ini were not found. Browse to a profile folder or mbox below."
                .to_string()
        });
        return;
    }
    if fs::read_dir(path).is_err() {
        problem.get_or_insert_with(|| {
            "A Thunderbird profile folder could not be read. Browse to a profile folder or mbox below."
                .to_string()
        });
        return;
    }
    let display = path.to_string_lossy().into_owned();
    if !seen.insert(display.to_lowercase()) {
        return;
    }
    let trimmed_name = name.trim();
    let final_name = if trimmed_name.is_empty() {
        path.file_name()
            .map(|value| value.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Thunderbird profile".to_string())
    } else {
        trimmed_name.to_string()
    };
    profiles.push(ThunderbirdProfileView {
        name: final_name,
        profile_path: display,
        is_default,
    });
}

/// Discover default local Thunderbird profiles through an injectable discovery
/// seam. Production uses [`ThunderbirdProfileDiscovery::for_current_user`];
/// tests inject synthetic roots and never touch real profiles.
pub fn discover_thunderbird_profiles(
    discovery: &ThunderbirdProfileDiscovery,
) -> ThunderbirdDiscoveryView {
    discovery.discover()
}

/// Adapter error before mapping to user-facing outcome text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AdapterError {
    Domain(SourceErrorCode),
    DomainDetail(SourceErrorCode, String),
    MissingBundle(String),
    Timeout { seconds: u64 },
    Malformed(String),
    Invocation(String),
}

/// Contract every mail Source Adapter implements: inspect a candidate export
/// and convert confirmed Sent candidates into `.eml` files + manifest.
pub trait SourceAdapter: Send + Sync {
    /// Source Type ids this Adapter serves (usually one, or a family such as
    /// the PST Adapter serving both Outlook Source Types).
    fn source_types(&self) -> &'static [&'static str];

    fn supports(&self, source_type: &str) -> bool {
        self.source_types().contains(&source_type)
    }

    /// Resolve Source-Type inputs that need stored Private Zone profiles or
    /// Source Credentials before preview. The default passes options through
    /// unchanged; Network Sources override this to reuse stored profiles and
    /// credentials without persisting anything during preview.
    fn prepare_preview(
        &self,
        _workspace: &Path,
        _source_type: &str,
        options: &SourceOptions,
        _credentials: &dyn CredentialStore,
    ) -> Result<SourceOptions, SourceErrorCode> {
        Ok(options.clone())
    }

    /// Resolve Profile/credential inputs immediately before a confirmed
    /// import. Graph overrides this to save the client ID/account profile and
    /// refresh token before conversion (rolling back on credential failure).
    fn prepare_import(
        &self,
        _workspace: &Path,
        _source_type: &str,
        _source_id: &str,
        options: &SourceOptions,
        _credentials: &dyn CredentialStore,
    ) -> Result<SourceOptions, SourceErrorCode> {
        Ok(options.clone())
    }

    /// Called after a confirmed import succeeds and its converted mail and
    /// registry update are in place. Network Adapters use this to drop
    /// in-memory sign-in sessions or pending rotations that are no longer
    /// needed once the credential is persisted.
    fn on_import_success(
        &self,
        _workspace: &Path,
        _source_type: &str,
        _source_id: &str,
        _options: &SourceOptions,
    ) {
    }

    fn preview(
        &self,
        workspace: &Path,
        source_type: &str,
        options: &SourceOptions,
    ) -> Result<SourcePreview, AdapterError>;

    /// Convert the confirmed candidates into `.eml` files and
    /// `import_manifest.jsonl` inside `output_dir`, which is a workflow-owned
    /// staging directory in the Private Zone. Adapters must never write to or
    /// replace the final `data/private/eml/<source_id>/` directory themselves:
    /// the shared workflow swaps staging into place atomically only after the
    /// adapter succeeds and the Source registry is updated. This one contract
    /// gives first import, Import again, and every later Source Type the same
    /// failure-safe replacement behavior.
    fn import(
        &self,
        workspace: &Path,
        source_type: &str,
        source_id: &str,
        options: &SourceOptions,
        selection: &[String],
        output_dir: &Path,
    ) -> Result<SourceImportResult, AdapterError>;
}

/// Dispatches Source Types to the registered Adapter that handles them.
#[derive(Default)]
pub struct SourceAdapterRegistry {
    adapters: Vec<Box<dyn SourceAdapter>>,
}

impl SourceAdapterRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(mut self, adapter: Box<dyn SourceAdapter>) -> Self {
        self.adapters.push(adapter);
        self
    }

    pub fn with_pst(paths: PipelinePaths) -> Self {
        Self::new().register(Box::new(PstSourceAdapter::new(paths)))
    }

    /// All builtin Source Adapters for production workflows: PST (classic and
    /// new Outlook), EML files, Gmail / Google Workspace Takeout, Thunderbird,
    /// generic MBOX files, read-only IMAP, and read-only Microsoft Graph. Graph
    /// sign-in state is fresh for this registry; the Tauri commands share their
    /// managed [`GraphAuthState`] through
    /// [`Self::with_builtin_adapters_with_graph_auth`].
    pub fn with_builtin_adapters(paths: PipelinePaths) -> Self {
        Self::with_builtin_adapters_with_graph_auth(paths, GraphAuthState::new())
    }

    /// All builtin Source Adapters with a shared Graph device-code sign-in
    /// session store so start/poll/preview/import commands see the same
    /// in-memory tokens.
    pub fn with_builtin_adapters_with_graph_auth(
        paths: PipelinePaths,
        graph_auth: GraphAuthState,
    ) -> Self {
        Self::new()
            .register(Box::new(PstSourceAdapter::new(paths.clone())))
            .register(Box::new(EmlSourceAdapter::new(paths.clone())))
            .register(Box::new(GmailTakeoutSourceAdapter::new(paths.clone())))
            .register(Box::new(ThunderbirdSourceAdapter::new(paths.clone())))
            .register(Box::new(MboxFileSourceAdapter::new(paths.clone())))
            .register(Box::new(ImapSourceAdapter::new(paths.clone())))
            .register(Box::new(GraphSourceAdapter::with_auth(paths, graph_auth)))
    }

    /// PST and IMAP Adapter registry used by the IMAP workflow contract tests.
    pub fn with_pst_and_imap(paths: PipelinePaths) -> Self {
        Self::new()
            .register(Box::new(PstSourceAdapter::new(paths.clone())))
            .register(Box::new(ImapSourceAdapter::new(paths)))
    }

    pub fn adapter_for(&self, source_type: &str) -> Option<&dyn SourceAdapter> {
        self.adapters
            .iter()
            .find(|adapter| adapter.supports(source_type))
            .map(|adapter| adapter.as_ref())
    }
}

fn sources_path(workspace: &Path) -> PathBuf {
    workspace.join("data").join("safe").join("sources.json")
}

fn load_store(workspace: &Path) -> Result<SourcesFile, String> {
    let path = sources_path(workspace);
    match fs::read_to_string(&path) {
        Ok(text) => {
            let file: SourcesFile = serde_json::from_str(&text).map_err(|_| {
                "data/safe/sources.json could not be read (invalid JSON or wrong fields)."
                    .to_string()
            })?;
            if file.schema != SOURCES_SCHEMA {
                return Err(
                    "data/safe/sources.json uses an unsupported schema version.".to_string()
                );
            }
            let mut seen = BTreeSet::new();
            for record in &file.sources {
                if record.source_id.trim().is_empty() || !seen.insert(record.source_id.clone()) {
                    return Err(
                        "data/safe/sources.json contains an invalid or duplicate source_id."
                            .to_string(),
                    );
                }
            }
            Ok(file)
        }
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(SourcesFile::default()),
        Err(_) => Err("data/safe/sources.json could not be read.".to_string()),
    }
}

fn write_store(workspace: &Path, file: &SourcesFile) -> Result<(), String> {
    let path = sources_path(workspace);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|err| err.to_string())?;
    }
    let mut text = serde_json::to_string_pretty(file).map_err(|err| err.to_string())?;
    text.push('\n');
    // Write a sibling temp file and replace the registry so a failed write
    // cannot leave a truncated sources.json behind.
    let temp_path = path.with_file_name(format!(".sources.json.tmp-{}", unique_suffix()));
    if let Err(err) = fs::write(&temp_path, text) {
        let _ = fs::remove_file(&temp_path);
        return Err(err.to_string());
    }
    match fs::rename(&temp_path, &path) {
        Ok(()) => Ok(()),
        Err(err) => {
            let _ = fs::remove_file(&temp_path);
            Err(err.to_string())
        }
    }
}

/// True for Source Types whose credentials live in Windows Credential Manager
/// and whose connection profiles live in the Private Zone.
pub fn is_network_source_type(source_type: &str) -> bool {
    source_type_descriptor(source_type).is_some_and(|descriptor| descriptor.network)
}

fn credentials_saved_for(credentials: &dyn CredentialStore, source_id: &str) -> bool {
    credentials
        .load(&source_credential_target(source_id))
        .ok()
        .flatten()
        .is_some_and(|secret| !secret.trim().is_empty())
}

fn source_view(record: &SourceRecord, credentials: &dyn CredentialStore) -> SourceView {
    let import = record.import.as_ref();
    SourceView {
        source_id: record.source_id.clone(),
        source_type: record.source_type.clone(),
        type_label: source_type_label(&record.source_type),
        label: record.label.clone(),
        created_at: record.created_at.clone(),
        status: record.status,
        import_counts: import.map(|summary| SourceImportCounts {
            imported: summary.imported,
            skipped: summary.skipped,
            dropped: summary.dropped,
        }),
        last_imported_at: import.map(|summary| summary.imported_at.clone()),
        eml_directory: import.map(|summary| summary.eml_directory.clone()),
        manifest_path: import.map(|summary| summary.manifest_path.clone()),
        credentials_saved: is_network_source_type(&record.source_type)
            .then(|| credentials_saved_for(credentials, &record.source_id)),
    }
}

/// Load the Source Type catalog and registered Sources for the Workspace,
/// including a safe boolean saved-credentials status for Network Sources.
pub fn sources_view_with_credentials(
    workspace: &Path,
    credentials: &dyn CredentialStore,
) -> SourcesView {
    let providers = provider_catalog();
    match load_store(workspace) {
        Ok(file) => SourcesView {
            providers,
            sources: file
                .sources
                .iter()
                .map(|record| source_view(record, credentials))
                .collect(),
            problem: None,
        },
        Err(problem) => SourcesView {
            providers,
            sources: Vec::new(),
            problem: Some(problem),
        },
    }
}

/// Load the catalog and registered Sources without credential-store access.
/// Compatibility wrapper; Network Sources report credentials not saved.
pub fn sources_view(workspace: &Path) -> SourcesView {
    sources_view_with_credentials(workspace, &NoCredentialStore)
}

fn provider_prefix(source_type: &str) -> &'static str {
    source_type_descriptor(source_type)
        .map(|descriptor| descriptor.prefix)
        .unwrap_or("source")
}

fn next_source_id(store: &SourcesFile, prefix: &str) -> String {
    let existing: BTreeSet<&str> = store
        .sources
        .iter()
        .map(|record| record.source_id.as_str())
        .collect();
    let marker = format!("src_{prefix}_");
    let mut highest = 0u32;
    for id in &existing {
        if let Some(suffix) = id.strip_prefix(&marker)
            && let Ok(number) = suffix.parse::<u32>()
        {
            highest = highest.max(number);
        }
    }
    let mut next = highest + 1;
    loop {
        let candidate = format!("src_{prefix}_{next:04}");
        if !existing.contains(candidate.as_str()) {
            return candidate;
        }
        next += 1;
    }
}

fn validate_source_label(label: &str) -> Result<String, String> {
    let trimmed = label.trim();
    if trimmed.is_empty() {
        return Err("Enter a name for this source.".to_string());
    }
    if trimmed.chars().count() > MAX_LABEL_CHARS {
        return Err(format!(
            "Source name must be {MAX_LABEL_CHARS} characters or fewer."
        ));
    }
    if trimmed.chars().any(|ch| ch.is_control()) {
        return Err("Source name cannot contain control characters.".to_string());
    }
    Ok(trimmed.to_string())
}

/// Add a Source: validates the Source Type and label and persists a stable
/// `source_id` in `data/safe/sources.json`. Coming-later Source Types are
/// rejected with a clear message; ids increment per Source Type prefix and the
/// registry schema stays version 1.
pub fn add_source(workspace: &Path, now: &str, source_type: &str, label: &str) -> AddSourceOutcome {
    if !workspace.is_dir() {
        return AddSourceOutcome::Failed {
            message: "The Workspace folder was not found. Finish Workspace setup first."
                .to_string(),
        };
    }
    let Some(descriptor) = source_type_descriptor(source_type) else {
        return AddSourceOutcome::Invalid {
            field: "type".to_string(),
            message: "Unknown source type.".to_string(),
        };
    };
    if !descriptor.available {
        return AddSourceOutcome::UnsupportedProvider {
            provider: descriptor.id.to_string(),
            message: format!(
                "{} is coming later. Only {} can be added in this version.",
                descriptor.label,
                available_source_type_labels()
            ),
        };
    }
    if !workspace.join("profile").join("setup_state.json").is_file() {
        return AddSourceOutcome::Failed {
            message: "This Workspace is not set up yet. Finish Workspace setup before adding a mail source."
                .to_string(),
        };
    }

    let trimmed = match validate_source_label(label) {
        Ok(value) => value,
        Err(message) => {
            return AddSourceOutcome::Invalid {
                field: "label".to_string(),
                message,
            };
        }
    };

    let mut store = match load_store(workspace) {
        Ok(store) => store,
        Err(problem) => {
            return AddSourceOutcome::Failed { message: problem };
        }
    };
    let source_id = next_source_id(&store, provider_prefix(descriptor.id));
    let record = SourceRecord {
        source_id,
        source_type: descriptor.id.to_string(),
        label: trimmed,
        created_at: now.to_string(),
        status: SourceStatus::Registered,
        import: None,
    };
    store.sources.push(record.clone());
    if let Err(err) = write_store(workspace, &store) {
        return AddSourceOutcome::Failed {
            message: format!("Could not save data/safe/sources.json: {err}"),
        };
    }
    AddSourceOutcome::Added {
        source: source_view(&record, &NoCredentialStore),
        view: sources_view_with_credentials(workspace, &NoCredentialStore),
    }
}

fn outcome_error(
    code: SourceErrorCode,
    detail: Option<String>,
) -> (SourceErrorCode, String, String, String) {
    outcome_error_for("", code, detail)
}

fn outcome_error_for(
    source_type: &str,
    code: SourceErrorCode,
    detail: Option<String>,
) -> (SourceErrorCode, String, String, String) {
    let (title, message, hint) = code.presentation_for(source_type);
    let message = match detail {
        Some(detail) if !detail.is_empty() => format!("{message} {detail}"),
        _ => message.to_string(),
    };
    (code, title.to_string(), message, hint.to_string())
}

fn adapter_error_parts(
    source_type: &str,
    error: AdapterError,
) -> (SourceErrorCode, String, String, String) {
    match error {
        AdapterError::Domain(code) => outcome_error_for(source_type, code, None),
        AdapterError::DomainDetail(code, detail) => {
            outcome_error_for(source_type, code, Some(detail))
        }
        AdapterError::MissingBundle(_) => {
            outcome_error_for(source_type, SourceErrorCode::AdapterMissing, None)
        }
        AdapterError::Timeout { seconds } => outcome_error_for(
            source_type,
            SourceErrorCode::Timeout,
            Some(format!("It did not finish within {seconds} seconds.")),
        ),
        AdapterError::Malformed(detail) => {
            outcome_error_for(source_type, SourceErrorCode::MalformedOutput, Some(detail))
        }
        AdapterError::Invocation(detail) => {
            outcome_error_for(source_type, SourceErrorCode::AdapterFailed, Some(detail))
        }
    }
}

fn preview_error(code: SourceErrorCode, detail: Option<String>) -> SourcePreviewOutcome {
    let (code, title, message, hint) = outcome_error(code, detail);
    SourcePreviewOutcome::Error {
        code,
        title,
        message,
        hint,
    }
}

fn preview_error_for(
    source_type: &str,
    code: SourceErrorCode,
    detail: Option<String>,
) -> SourcePreviewOutcome {
    let (code, title, message, hint) = outcome_error_for(source_type, code, detail);
    SourcePreviewOutcome::Error {
        code,
        title,
        message,
        hint,
    }
}

fn import_error(code: SourceErrorCode, detail: Option<String>) -> SourceImportOutcome {
    let (code, title, message, hint) = outcome_error(code, detail);
    SourceImportOutcome::Error {
        code,
        title,
        message,
        hint,
    }
}

fn import_error_for(
    source_type: &str,
    code: SourceErrorCode,
    detail: Option<String>,
) -> SourceImportOutcome {
    let (code, title, message, hint) = outcome_error_for(source_type, code, detail);
    SourceImportOutcome::Error {
        code,
        title,
        message,
        hint,
    }
}

fn preview_with_adapter(
    workspace: &Path,
    adapter: &dyn SourceAdapter,
    source_type: &str,
    options: &SourceOptions,
) -> SourcePreviewOutcome {
    let available =
        source_type_descriptor(source_type).is_some_and(|descriptor| descriptor.available);
    if !available || !adapter.supports(source_type) {
        return preview_error(SourceErrorCode::UnsupportedSourceType, None);
    }
    match adapter.preview(workspace, source_type, options) {
        Ok(preview) => SourcePreviewOutcome::Ready { preview },
        Err(error) => {
            let (code, title, message, hint) = adapter_error_parts(source_type, error);
            SourcePreviewOutcome::Error {
                code,
                title,
                message,
                hint,
            }
        }
    }
}

fn option_port(options: &SourceOptions) -> Option<u16> {
    match options.0.get("port") {
        Some(serde_json::Value::Number(number)) => number
            .as_u64()
            .and_then(|value| u16::try_from(value).ok())
            .filter(|value| *value != 0),
        Some(serde_json::Value::String(text)) => {
            text.trim().parse::<u16>().ok().filter(|v| *v != 0)
        }
        _ => None,
    }
}

fn imap_profile_from_options(
    options: &SourceOptions,
) -> Result<ImapConnectionProfile, SourceErrorCode> {
    let host = options.get_str("host").unwrap_or("");
    let username = options.get_str("username").unwrap_or("");
    let security_raw = options
        .get_str("security")
        .ok_or(SourceErrorCode::InvalidSettings)?;
    let security = ImapSecurity::parse(security_raw).ok_or(SourceErrorCode::InvalidSettings)?;
    let port = option_port(options).ok_or(SourceErrorCode::InvalidSettings)?;
    let profile = ImapConnectionProfile {
        host: host.to_string(),
        port,
        security,
        username: username.to_string(),
    };
    profile
        .validated()
        .map_err(|_| SourceErrorCode::InvalidSettings)
}

fn option_password(options: &SourceOptions) -> Option<String> {
    options
        .get_str("password")
        .map(str::trim)
        .filter(|password| !password.is_empty())
        .map(str::to_string)
}

fn imap_connection_options(profile: &ImapConnectionProfile, password: &str) -> SourceOptions {
    SourceOptions::new()
        .with("host", profile.host.clone())
        .with("port", profile.port)
        .with("security", profile.security.as_str())
        .with("username", profile.username.clone())
        .with("password", password.to_string())
}

/// Load the stored Source Credential (IMAP app password or Graph refresh
/// token) for one Source from the injected credential store.
fn stored_source_credential(
    credentials: &dyn CredentialStore,
    source_id: &str,
) -> Result<String, SourceErrorCode> {
    match credentials.load(&source_credential_target(source_id)) {
        Ok(Some(secret)) if !secret.trim().is_empty() => Ok(secret),
        Ok(_) => Err(SourceErrorCode::MissingCredentials),
        Err(_) => Err(SourceErrorCode::CredentialStoreFailed),
    }
}

fn registered_source_check(
    workspace: &Path,
    source_id: &str,
    expected_source_type: &str,
) -> Result<(), SourceErrorCode> {
    if !crate::source_profiles::is_valid_source_id(source_id) {
        return Err(SourceErrorCode::InvalidSourceId);
    }
    let store = load_store(workspace).map_err(|_| SourceErrorCode::SourcesStoreCorrupt)?;
    let Some(record) = store
        .sources
        .iter()
        .find(|record| record.source_id == source_id)
    else {
        return Err(SourceErrorCode::UnknownSource);
    };
    if record.source_type != expected_source_type {
        return Err(SourceErrorCode::UnsupportedSourceType);
    }
    Ok(())
}

fn resolve_imap_preview_options(
    workspace: &Path,
    credentials: &dyn CredentialStore,
    options: &SourceOptions,
) -> Result<SourceOptions, SourceErrorCode> {
    if let Some(source_id) = options
        .get_str("sourceId")
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        // Import again preview: reuse the stored Private Zone profile and
        // saved credential, optionally using a transient updated password.
        registered_source_check(workspace, source_id, PROVIDER_IMAP)?;
        let profile = match load_imap_profile(workspace, source_id) {
            Ok(Some(profile)) => profile,
            Ok(None) => return Err(SourceErrorCode::ProfileMissing),
            Err(ProfileStoreError::InvalidSourceId) => {
                return Err(SourceErrorCode::InvalidSourceId);
            }
            Err(_) => return Err(SourceErrorCode::ProfileInvalid),
        };
        let password = match option_password(options) {
            Some(password) => password,
            None => stored_source_credential(credentials, source_id)?,
        };
        return Ok(imap_connection_options(&profile, &password));
    }
    // Add source preview: validate connection fields; the password is used
    // transiently for this preview and never persisted here.
    let profile = imap_profile_from_options(options)?;
    let password = option_password(options).ok_or(SourceErrorCode::MissingCredentials)?;
    Ok(imap_connection_options(&profile, &password))
}

/// Inspect a Source Type input and return candidate counts without creating a
/// Source, writing any files, or persisting credentials. Dispatches through
/// the Adapter registered for the Source Type. Network Source re-import
/// previews reuse stored profiles/credentials through the injected store.
pub fn preview_source_with_credentials(
    workspace: &Path,
    adapters: &SourceAdapterRegistry,
    credentials: &dyn CredentialStore,
    source_type: &str,
    options: &SourceOptions,
) -> SourcePreviewOutcome {
    let Some(descriptor) = source_type_descriptor(source_type) else {
        return preview_error(SourceErrorCode::UnsupportedSourceType, None);
    };
    if !descriptor.available {
        return preview_error(SourceErrorCode::UnsupportedSourceType, None);
    }
    let Some(adapter) = adapters.adapter_for(source_type) else {
        return preview_error(SourceErrorCode::UnsupportedSourceType, None);
    };
    let effective = match adapter.prepare_preview(workspace, source_type, options, credentials) {
        Ok(effective) => effective,
        Err(code) => return preview_error_for(source_type, code, None),
    };
    preview_with_adapter(workspace, adapter, source_type, &effective)
}

/// Compatibility wrapper without credential-store access.
pub fn preview_source(
    workspace: &Path,
    adapters: &SourceAdapterRegistry,
    source_type: &str,
    options: &SourceOptions,
) -> SourcePreviewOutcome {
    preview_source_with_credentials(
        workspace,
        adapters,
        &NoCredentialStore,
        source_type,
        options,
    )
}

/// Inspect a user-selected `.pst` and return folder candidates + counts.
/// Classic Outlook compatibility wrapper over the generalized workflow.
pub fn preview_pst(
    workspace: &Path,
    adapter: &dyn SourceAdapter,
    pst_path: &str,
) -> PstPreviewOutcome {
    preview_with_adapter(
        workspace,
        adapter,
        PROVIDER_OUTLOOK_PST,
        &SourceOptions::pst_path(pst_path),
    )
}

fn remove_dir_if_exists(path: &Path) {
    let _ = fs::remove_dir_all(path);
}

fn prepare_imap_import_options(
    workspace: &Path,
    credentials: &dyn CredentialStore,
    source_id: &str,
    options: &SourceOptions,
) -> Result<SourceOptions, SourceErrorCode> {
    if let Some(option_source_id) = options
        .get_str("sourceId")
        .map(str::trim)
        .filter(|value| !value.is_empty())
        && option_source_id != source_id
    {
        return Err(SourceErrorCode::InvalidSettings);
    }
    let existing_profile = match load_imap_profile(workspace, source_id) {
        Ok(profile) => profile,
        Err(ProfileStoreError::InvalidSourceId) => return Err(SourceErrorCode::InvalidSourceId),
        Err(_) => return Err(SourceErrorCode::ProfileInvalid),
    };
    let has_connection_fields = options.contains("host")
        || options.contains("port")
        || options.contains("security")
        || options.contains("username");
    let profile = if has_connection_fields {
        imap_profile_from_options(options)?
    } else {
        existing_profile
            .clone()
            .ok_or(SourceErrorCode::ProfileMissing)?
    };
    let (password, password_to_save) = match option_password(options) {
        Some(password) => (password.clone(), Some(password)),
        None => (stored_source_credential(credentials, source_id)?, None),
    };
    let profile_changed = existing_profile.as_ref() != Some(&profile);
    if profile_changed {
        save_imap_profile(workspace, source_id, &profile)
            .map_err(|_| SourceErrorCode::ProfileWriteFailed)?;
    }
    if let Some(password_to_save) = password_to_save
        && credentials
            .save(&source_credential_target(source_id), &password_to_save)
            .is_err()
    {
        if profile_changed {
            match &existing_profile {
                Some(previous) => {
                    let _ = save_imap_profile(workspace, source_id, previous);
                }
                None => {
                    let _ = remove_imap_profile(workspace, source_id);
                }
            }
        }
        return Err(SourceErrorCode::CredentialStoreFailed);
    }
    Ok(imap_connection_options(&profile, &password))
}

fn import_into_store(
    workspace: &Path,
    mut store: SourcesFile,
    index: usize,
    adapter: &dyn SourceAdapter,
    credentials: &dyn CredentialStore,
    source_type: &str,
    now: &str,
    source_id: &str,
    label_update: Option<&str>,
    options: &SourceOptions,
    selection: &[String],
) -> SourceImportOutcome {
    let available =
        source_type_descriptor(source_type).is_some_and(|descriptor| descriptor.available);
    if !available || !adapter.supports(source_type) {
        return import_error(SourceErrorCode::UnsupportedSourceType, None);
    }
    if selection.iter().all(|item| item.trim().is_empty()) {
        return import_error(SourceErrorCode::NoFoldersSelected, None);
    }
    let validated_label = match label_update {
        Some(label) => match validate_source_label(label) {
            Ok(label) => Some(label),
            Err(_) => return import_error(SourceErrorCode::InvalidLabel, None),
        },
        None => None,
    };

    let effective_options =
        match adapter.prepare_import(workspace, source_type, source_id, options, credentials) {
            Ok(prepared) => prepared,
            Err(code) => return import_error_for(source_type, code, None),
        };
    let adapter_options = &effective_options;

    let eml_root = workspace.join("data").join("private").join("eml");
    if fs::create_dir_all(&eml_root).is_err() {
        return import_error(SourceErrorCode::ReplaceFailed, None);
    }
    let staging_dir = eml_root.join(format!(".staging-{source_id}-{}", unique_suffix()));
    if fs::create_dir_all(&staging_dir).is_err() {
        return import_error(SourceErrorCode::ReplaceFailed, None);
    }

    let result = match adapter.import(
        workspace,
        source_type,
        source_id,
        adapter_options,
        selection,
        &staging_dir,
    ) {
        Ok(result) => result,
        Err(error) => {
            remove_dir_if_exists(&staging_dir);
            let (code, title, message, hint) = adapter_error_parts(source_type, error);
            return SourceImportOutcome::Error {
                code,
                title,
                message,
                hint,
            };
        }
    };
    if result.source_id != source_id || !staging_dir.join(IMPORT_MANIFEST_FILE).is_file() {
        remove_dir_if_exists(&staging_dir);
        return import_error(SourceErrorCode::MalformedOutput, None);
    }

    let final_dir = eml_root.join(source_id);
    let backup_dir = eml_root.join(format!(".backup-{source_id}-{}", unique_suffix()));
    let mut moved_previous = false;
    if final_dir.exists() {
        if fs::rename(&final_dir, &backup_dir).is_err() {
            remove_dir_if_exists(&staging_dir);
            return import_error(SourceErrorCode::ReplaceFailed, None);
        }
        moved_previous = true;
    }
    if fs::rename(&staging_dir, &final_dir).is_err() {
        if moved_previous {
            let _ = fs::rename(&backup_dir, &final_dir);
        }
        remove_dir_if_exists(&staging_dir);
        return import_error(SourceErrorCode::ReplaceFailed, None);
    }

    let record = &mut store.sources[index];
    if let Some(label) = validated_label {
        record.label = label;
    }
    record.status = SourceStatus::Imported;
    record.import = Some(ImportSummary {
        imported: result.imported,
        skipped: result.skipped,
        dropped: result.dropped,
        folders: result.folders.clone(),
        eml_directory: result.eml_directory.clone(),
        manifest_path: result.manifest_path.clone(),
        imported_at: now.to_string(),
    });
    if write_store(workspace, &store).is_err() {
        // Keep the previous converted-mail set and manifest intact if the
        // Source registry cannot be updated.
        remove_dir_if_exists(&final_dir);
        if moved_previous {
            let _ = fs::rename(&backup_dir, &final_dir);
        }
        remove_dir_if_exists(&staging_dir);
        return import_error(SourceErrorCode::StoreFailed, None);
    }
    if moved_previous {
        remove_dir_if_exists(&backup_dir);
    }
    adapter.on_import_success(workspace, source_type, source_id, options);
    SourceImportOutcome::Imported {
        result,
        view: sources_view_with_credentials(workspace, credentials),
    }
}

fn import_registered_source(
    workspace: &Path,
    adapters: &SourceAdapterRegistry,
    credentials: &dyn CredentialStore,
    now: &str,
    source_id: &str,
    label_update: Option<&str>,
    options: &SourceOptions,
    selection: &[String],
) -> SourceImportOutcome {
    let store = match load_store(workspace) {
        Ok(store) => store,
        Err(_) => return import_error(SourceErrorCode::SourcesStoreCorrupt, None),
    };
    let Some(index) = store
        .sources
        .iter()
        .position(|record| record.source_id == source_id)
    else {
        return import_error(SourceErrorCode::UnknownSource, None);
    };
    let source_type = store.sources[index].source_type.clone();
    let Some(adapter) = adapters.adapter_for(&source_type) else {
        return import_error(SourceErrorCode::UnsupportedSourceType, None);
    };
    import_into_store(
        workspace,
        store,
        index,
        adapter,
        credentials,
        &source_type,
        now,
        source_id,
        label_update,
        options,
        selection,
    )
}

/// Import confirmed Sent candidates for a registered Source, dispatching by
/// the Source Type stored in the Source registry. Staging output is swapped
/// into `data/private/eml/<source_id>/` only after conversion succeeds and the
/// registry update succeeds. Network Source credentials are saved before
/// conversion through the injected store.
pub fn import_source_with_credentials(
    workspace: &Path,
    adapters: &SourceAdapterRegistry,
    credentials: &dyn CredentialStore,
    now: &str,
    source_id: &str,
    options: &SourceOptions,
    selection: &[String],
) -> SourceImportOutcome {
    import_registered_source(
        workspace,
        adapters,
        credentials,
        now,
        source_id,
        None,
        options,
        selection,
    )
}

/// Compatibility wrapper without credential-store access (local-file Adapters).
pub fn import_source(
    workspace: &Path,
    adapters: &SourceAdapterRegistry,
    now: &str,
    source_id: &str,
    options: &SourceOptions,
    selection: &[String],
) -> SourceImportOutcome {
    import_source_with_credentials(
        workspace,
        adapters,
        &NoCredentialStore,
        now,
        source_id,
        options,
        selection,
    )
}

/// Import again for an existing Source: same `source_id` and Source record,
/// fresh Adapter input/selection (for Network Sources the stored Private Zone
/// profile/credentials may be reused), updated label/counts/folders/paths/time,
/// and atomic replacement of the converted mail set. Any failure keeps the
/// previous `.eml` set, manifest, counts, and timestamp intact and cleans up
/// staging.
pub fn reimport_source_with_credentials(
    workspace: &Path,
    adapters: &SourceAdapterRegistry,
    credentials: &dyn CredentialStore,
    now: &str,
    source_id: &str,
    label: &str,
    options: &SourceOptions,
    selection: &[String],
) -> SourceImportOutcome {
    import_registered_source(
        workspace,
        adapters,
        credentials,
        now,
        source_id,
        Some(label),
        options,
        selection,
    )
}

/// Compatibility wrapper without credential-store access (local-file Adapters).
pub fn reimport_source(
    workspace: &Path,
    adapters: &SourceAdapterRegistry,
    now: &str,
    source_id: &str,
    label: &str,
    options: &SourceOptions,
    selection: &[String],
) -> SourceImportOutcome {
    reimport_source_with_credentials(
        workspace,
        adapters,
        &NoCredentialStore,
        now,
        source_id,
        label,
        options,
        selection,
    )
}

/// Import confirmed Sent folders for a registered Outlook Source.
/// Compatibility wrapper over the generalized workflow.
pub fn import_pst(
    workspace: &Path,
    adapter: &dyn SourceAdapter,
    now: &str,
    source_id: &str,
    pst_path: &str,
    folders: &[String],
) -> PstImportOutcome {
    let store = match load_store(workspace) {
        Ok(store) => store,
        Err(_) => return import_error(SourceErrorCode::SourcesStoreCorrupt, None),
    };
    let Some(index) = store
        .sources
        .iter()
        .position(|record| record.source_id == source_id)
    else {
        return import_error(SourceErrorCode::UnknownSource, None);
    };
    let source_type = store.sources[index].source_type.clone();
    import_into_store(
        workspace,
        store,
        index,
        adapter,
        &NoCredentialStore,
        &source_type,
        now,
        source_id,
        None,
        &SourceOptions::pst_path(pst_path),
        folders,
    )
}

fn credentials_error_parts(code: SourceErrorCode) -> (SourceErrorCode, String, String, String) {
    outcome_error(code, None)
}

/// Return whether the registered Network Source currently has saved Source
/// Credentials (never returns the secret).
pub fn source_credentials_status(
    workspace: &Path,
    credentials: &dyn CredentialStore,
    source_id: &str,
) -> SourceCredentialsStatusOutcome {
    if !crate::source_profiles::is_valid_source_id(source_id) {
        let (code, title, message, hint) =
            credentials_error_parts(SourceErrorCode::InvalidSourceId);
        return SourceCredentialsStatusOutcome::Error {
            code,
            title,
            message,
            hint,
        };
    }
    let store = match load_store(workspace) {
        Ok(store) => store,
        Err(_) => {
            let (code, title, message, hint) =
                credentials_error_parts(SourceErrorCode::SourcesStoreCorrupt);
            return SourceCredentialsStatusOutcome::Error {
                code,
                title,
                message,
                hint,
            };
        }
    };
    let Some(record) = store
        .sources
        .iter()
        .find(|record| record.source_id == source_id)
    else {
        let (code, title, message, hint) = credentials_error_parts(SourceErrorCode::UnknownSource);
        return SourceCredentialsStatusOutcome::Error {
            code,
            title,
            message,
            hint,
        };
    };
    if !is_network_source_type(&record.source_type) {
        let (code, title, message, hint) =
            credentials_error_parts(SourceErrorCode::NotNetworkSource);
        return SourceCredentialsStatusOutcome::Error {
            code,
            title,
            message,
            hint,
        };
    }
    match credentials.load(&source_credential_target(source_id)) {
        Ok(secret) => SourceCredentialsStatusOutcome::Status {
            status: SourceCredentialsStatus {
                source_id: source_id.to_string(),
                saved: secret.is_some_and(|value| !value.trim().is_empty()),
            },
        },
        Err(_) => {
            let (code, title, message, hint) =
                credentials_error_parts(SourceErrorCode::CredentialStoreFailed);
            SourceCredentialsStatusOutcome::Error {
                code,
                title,
                message,
                hint,
            }
        }
    }
}

/// Delete one Network Source's stored secret idempotently, keeping the Source
/// record, Private Zone connection profile, and imported `.eml` files.
pub fn forget_source_credentials(
    workspace: &Path,
    credentials: &dyn CredentialStore,
    source_id: &str,
) -> ForgetCredentialsOutcome {
    if !crate::source_profiles::is_valid_source_id(source_id) {
        let (code, title, message, hint) =
            credentials_error_parts(SourceErrorCode::InvalidSourceId);
        return ForgetCredentialsOutcome::Error {
            code,
            title,
            message,
            hint,
        };
    }
    let store = match load_store(workspace) {
        Ok(store) => store,
        Err(_) => {
            let (code, title, message, hint) =
                credentials_error_parts(SourceErrorCode::SourcesStoreCorrupt);
            return ForgetCredentialsOutcome::Error {
                code,
                title,
                message,
                hint,
            };
        }
    };
    let Some(record) = store
        .sources
        .iter()
        .find(|record| record.source_id == source_id)
    else {
        let (code, title, message, hint) = credentials_error_parts(SourceErrorCode::UnknownSource);
        return ForgetCredentialsOutcome::Error {
            code,
            title,
            message,
            hint,
        };
    };
    if !is_network_source_type(&record.source_type) {
        let (code, title, message, hint) =
            credentials_error_parts(SourceErrorCode::NotNetworkSource);
        return ForgetCredentialsOutcome::Error {
            code,
            title,
            message,
            hint,
        };
    }
    if credentials
        .delete(&source_credential_target(source_id))
        .is_err()
    {
        let (code, title, message, hint) =
            credentials_error_parts(SourceErrorCode::CredentialStoreFailed);
        return ForgetCredentialsOutcome::Error {
            code,
            title,
            message,
            hint,
        };
    }
    ForgetCredentialsOutcome::Forgotten {
        source_id: source_id.to_string(),
        view: sources_view_with_credentials(workspace, credentials),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawPreview {
    status: String,
    #[serde(default)]
    pst_file_name: String,
    #[serde(default)]
    configured_address_count: u32,
    #[serde(default)]
    folders: Vec<PstFolderInfo>,
    #[serde(default)]
    candidate_folder_count: u32,
    #[serde(default)]
    candidate_message_count: u32,
    #[serde(default)]
    total_message_count: u32,
    #[serde(default)]
    sent_label_message_count: u32,
    #[serde(default)]
    from_match_message_count: u32,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawImportResult {
    status: String,
    source_id: String,
    imported: u32,
    skipped: u32,
    dropped: u32,
    #[serde(default)]
    skip_reasons: BTreeMap<String, u32>,
    #[serde(default)]
    drop_reasons: BTreeMap<String, u32>,
    folders: Vec<String>,
    eml_directory: String,
    manifest_path: String,
}

fn parse_last_json_line(
    stdout: &str,
    adapter_label: &str,
) -> Result<serde_json::Value, AdapterError> {
    let Some(line) = stdout.lines().rev().find(|line| !line.trim().is_empty()) else {
        return Err(AdapterError::Malformed(format!(
            "The {adapter_label} Adapter returned no output."
        )));
    };
    serde_json::from_str(line).map_err(|_| {
        AdapterError::Malformed(format!(
            "The {adapter_label} Adapter returned invalid output."
        ))
    })
}

fn timeout_error(timeout_code: Option<SourceErrorCode>, timeout: Duration) -> AdapterError {
    match timeout_code {
        Some(code) => AdapterError::DomainDetail(
            code,
            format!("It did not finish within {} seconds.", timeout.as_secs()),
        ),
        None => AdapterError::Timeout {
            seconds: timeout.as_secs(),
        },
    }
}

fn run_adapter_script_with_stdin(
    paths: &PipelinePaths,
    script: &Path,
    adapter_label: &str,
    args: Vec<OsString>,
    stdin_data: Option<&str>,
    workspace: &Path,
    timeout: Duration,
    timeout_code: Option<SourceErrorCode>,
) -> Result<serde_json::Value, AdapterError> {
    if let Err(missing) = pipeline::verify_bundle(paths) {
        return Err(AdapterError::MissingBundle(missing.message));
    }
    let run_result = match stdin_data {
        Some(data) => {
            pipeline::run_pipeline_script_with_stdin(paths, script, &args, data, workspace, timeout)
        }
        None => pipeline::run_pipeline_script(paths, script, &args, workspace, timeout),
    };
    let output = run_result.map_err(|err| match err {
        RunError::Invocation(message) => AdapterError::Invocation(message),
        RunError::Timeout { seconds } => match timeout_code {
            Some(code) => AdapterError::DomainDetail(
                code,
                format!("It did not finish within {seconds} seconds."),
            ),
            None => AdapterError::Timeout { seconds },
        },
        RunError::Malformed(message) => AdapterError::Malformed(message),
    })?;
    if output.timed_out {
        return Err(timeout_error(timeout_code, timeout));
    }
    let parsed = parse_last_json_line(&output.stdout, adapter_label);
    match parsed {
        Ok(value) => {
            let status = value
                .get("status")
                .and_then(|value| value.as_str())
                .unwrap_or("");
            if status == "error" {
                let code = value
                    .get("code")
                    .and_then(|value| value.as_str())
                    .unwrap_or("adapter_failed");
                return Err(AdapterError::Domain(SourceErrorCode::parse(code)));
            }
            if output.exit_code != Some(0) || status != "ok" {
                let detail = output
                    .safe_failure_line()
                    .map(|line| format!("({line})."))
                    .unwrap_or_else(|| {
                        format!("The {adapter_label} Adapter exited with an error.")
                    });
                return Err(AdapterError::Malformed(detail));
            }
            Ok(value)
        }
        Err(error) => {
            if output.exit_code != Some(0) {
                if let Some(line) = output.safe_failure_line() {
                    return Err(AdapterError::Malformed(format!(
                        "The {adapter_label} Adapter stopped ({line})."
                    )));
                }
                return Err(AdapterError::Malformed(format!(
                    "The {adapter_label} Adapter stopped without returning a result."
                )));
            }
            Err(error)
        }
    }
}

fn run_adapter_script(
    paths: &PipelinePaths,
    script: PathBuf,
    adapter_label: &str,
    args: Vec<OsString>,
    workspace: &Path,
    timeout: Duration,
) -> Result<serde_json::Value, AdapterError> {
    run_adapter_script_with_stdin(
        paths,
        &script,
        adapter_label,
        args,
        None,
        workspace,
        timeout,
        None,
    )
}

fn parse_adapter_preview_value<T: DeserializeOwned>(
    value: serde_json::Value,
    adapter_label: &str,
) -> Result<T, AdapterError> {
    serde_json::from_value(value).map_err(|_| {
        AdapterError::Malformed(format!(
            "The {adapter_label} Adapter preview could not be parsed."
        ))
    })
}

fn parse_adapter_import_value<T: DeserializeOwned>(
    value: serde_json::Value,
    adapter_label: &str,
) -> Result<T, AdapterError> {
    serde_json::from_value(value).map_err(|_| {
        AdapterError::Malformed(format!(
            "The {adapter_label} Adapter import result could not be parsed."
        ))
    })
}

fn preview_from_raw(raw: RawPreview) -> Result<SourcePreview, AdapterError> {
    if raw.status != "ok" {
        return Err(AdapterError::Domain(SourceErrorCode::MalformedOutput));
    }
    Ok(SourcePreview {
        pst_file_name: raw.pst_file_name,
        configured_address_count: raw.configured_address_count,
        folders: raw.folders,
        candidate_folder_count: raw.candidate_folder_count,
        candidate_message_count: raw.candidate_message_count,
        files: Vec::new(),
        total_message_count: raw.total_message_count,
        sent_label_message_count: raw.sent_label_message_count,
        from_match_message_count: raw.from_match_message_count,
    })
}

fn import_result_from_raw(raw: RawImportResult) -> Result<SourceImportResult, AdapterError> {
    if raw.status != "ok" {
        return Err(AdapterError::Domain(SourceErrorCode::MalformedOutput));
    }
    Ok(SourceImportResult {
        source_id: raw.source_id,
        imported: raw.imported,
        skipped: raw.skipped,
        dropped: raw.dropped,
        skip_reasons: raw.skip_reasons,
        drop_reasons: raw.drop_reasons,
        folders: raw.folders,
        eml_directory: raw.eml_directory,
        manifest_path: raw.manifest_path,
    })
}

fn preview_from_adapter_value(
    value: serde_json::Value,
    adapter_label: &str,
) -> Result<SourcePreview, AdapterError> {
    let raw: RawPreview = parse_adapter_preview_value(value, adapter_label)?;
    preview_from_raw(raw)
}

fn import_result_from_adapter_value(
    value: serde_json::Value,
    adapter_label: &str,
) -> Result<SourceImportResult, AdapterError> {
    let raw: RawImportResult = parse_adapter_import_value(value, adapter_label)?;
    import_result_from_raw(raw)
}

fn adapter_preview_from_script(
    paths: &PipelinePaths,
    script: PathBuf,
    adapter_label: &str,
    args: Vec<OsString>,
    workspace: &Path,
    timeout: Duration,
) -> Result<SourcePreview, AdapterError> {
    let value = run_adapter_script(paths, script, adapter_label, args, workspace, timeout)?;
    preview_from_adapter_value(value, adapter_label)
}

fn adapter_import_from_script(
    paths: &PipelinePaths,
    script: PathBuf,
    adapter_label: &str,
    args: Vec<OsString>,
    workspace: &Path,
    timeout: Duration,
) -> Result<SourceImportResult, AdapterError> {
    let value = run_adapter_script(paths, script, adapter_label, args, workspace, timeout)?;
    import_result_from_adapter_value(value, adapter_label)
}

fn pst_path_from_options(
    options: &SourceOptions,
    missing_detail: &str,
) -> Result<PathBuf, AdapterError> {
    let trimmed = options
        .get_str(PST_PATH_OPTION)
        .map(str::trim)
        .unwrap_or("");
    if trimmed.is_empty() {
        return Err(AdapterError::DomainDetail(
            SourceErrorCode::PstNotFound,
            missing_detail.to_string(),
        ));
    }
    let path = PathBuf::from(trimmed);
    if !path.is_file() {
        return Err(AdapterError::Domain(SourceErrorCode::PstNotFound));
    }
    Ok(path)
}

fn eml_path_from_options(
    options: &SourceOptions,
    missing_detail: &str,
) -> Result<PathBuf, AdapterError> {
    let trimmed = options
        .get_str(EML_PATH_OPTION)
        .map(str::trim)
        .unwrap_or("");
    if trimmed.is_empty() {
        return Err(AdapterError::DomainDetail(
            SourceErrorCode::EmlNotFound,
            missing_detail.to_string(),
        ));
    }
    let path = PathBuf::from(trimmed);
    if !path.exists() {
        return Err(AdapterError::Domain(SourceErrorCode::EmlNotFound));
    }
    Ok(path)
}

/// Production PST Adapter backed by the bundled Python pipeline. Serves both
/// Outlook classic desktop and Outlook (new for Windows) Source Types.
pub struct PstSourceAdapter {
    paths: PipelinePaths,
    preview_timeout: Duration,
    import_timeout: Duration,
}

impl PstSourceAdapter {
    pub fn new(paths: PipelinePaths) -> Self {
        Self {
            paths,
            preview_timeout: PREVIEW_TIMEOUT,
            import_timeout: IMPORT_TIMEOUT,
        }
    }

    pub fn with_timeouts(
        paths: PipelinePaths,
        preview_timeout: Duration,
        import_timeout: Duration,
    ) -> Self {
        Self {
            paths,
            preview_timeout,
            import_timeout,
        }
    }
}

impl SourceAdapter for PstSourceAdapter {
    fn source_types(&self) -> &'static [&'static str] {
        &[PROVIDER_OUTLOOK_PST, PROVIDER_OUTLOOK_NEW_PST]
    }

    fn preview(
        &self,
        workspace: &Path,
        _source_type: &str,
        options: &SourceOptions,
    ) -> Result<SourcePreview, AdapterError> {
        let pst_path = pst_path_from_options(options, "Choose a .pst file to inspect.")?;
        let args = vec![
            OsString::from("preview"),
            OsString::from("--workspace"),
            workspace.as_os_str().to_os_string(),
            OsString::from("--pst"),
            pst_path.as_os_str().to_os_string(),
        ];
        adapter_preview_from_script(
            &self.paths,
            self.paths.pst_adapter_script(),
            "PST",
            args,
            workspace,
            self.preview_timeout,
        )
    }

    fn import(
        &self,
        workspace: &Path,
        _source_type: &str,
        source_id: &str,
        options: &SourceOptions,
        folders: &[String],
        output_dir: &Path,
    ) -> Result<SourceImportResult, AdapterError> {
        let pst_path = pst_path_from_options(options, "Choose a .pst file to import.")?;
        let mut args = vec![
            OsString::from("import"),
            OsString::from("--workspace"),
            workspace.as_os_str().to_os_string(),
            OsString::from("--pst"),
            pst_path.as_os_str().to_os_string(),
            OsString::from("--source-id"),
            OsString::from(source_id),
            OsString::from("--output-dir"),
            output_dir.as_os_str().to_os_string(),
        ];
        for folder in folders {
            args.push(OsString::from("--folder"));
            args.push(OsString::from(folder));
        }
        adapter_import_from_script(
            &self.paths,
            self.paths.pst_adapter_script(),
            "PST",
            args,
            workspace,
            self.import_timeout,
        )
    }
}

fn imap_request_from_options(
    options: &SourceOptions,
    folders: Option<&[String]>,
) -> Result<serde_json::Value, AdapterError> {
    let profile = imap_profile_from_options(options).map_err(AdapterError::Domain)?;
    let password = option_password(options)
        .ok_or(AdapterError::Domain(SourceErrorCode::MissingCredentials))?;
    let mut request = serde_json::Map::new();
    request.insert("host".to_string(), profile.host.into());
    request.insert("port".to_string(), profile.port.into());
    request.insert(
        "security".to_string(),
        profile.security.as_str().to_string().into(),
    );
    request.insert("username".to_string(), profile.username.into());
    request.insert("password".to_string(), password.into());
    if let Some(folders) = folders {
        request.insert(
            "folders".to_string(),
            serde_json::to_value(folders).map_err(|_| {
                AdapterError::Malformed(
                    "The IMAP Adapter request could not be prepared.".to_string(),
                )
            })?,
        );
    }
    Ok(serde_json::Value::Object(request))
}

/// Production IMAP (read-only) Network Source Adapter backed by the bundled
/// Python pipeline (`scripts/imap_adapter.py`). The app password travels to
/// Python over stdin JSON only, never argv, env, output, or files.
pub struct ImapSourceAdapter {
    paths: PipelinePaths,
    preview_timeout: Duration,
    import_timeout: Duration,
    /// Test-only deterministic fake transport hook: a scenario JSON path
    /// passed as `--fake-transport` to the Python adapter. Production never
    /// sets this.
    test_transport: Option<PathBuf>,
}

impl ImapSourceAdapter {
    pub fn new(paths: PipelinePaths) -> Self {
        Self {
            paths,
            preview_timeout: PREVIEW_TIMEOUT,
            import_timeout: IMPORT_TIMEOUT,
            test_transport: None,
        }
    }

    pub fn with_timeouts(
        paths: PipelinePaths,
        preview_timeout: Duration,
        import_timeout: Duration,
    ) -> Self {
        Self {
            paths,
            preview_timeout,
            import_timeout,
            test_transport: None,
        }
    }

    /// Test-only injection hook for Rust workflow-seam contract tests: runs
    /// the real embedded Python adapter with the deterministic scripted fake
    /// transport and no real network access.
    pub fn with_test_transport(paths: PipelinePaths, scenario_path: impl Into<PathBuf>) -> Self {
        Self {
            paths,
            preview_timeout: PREVIEW_TIMEOUT,
            import_timeout: IMPORT_TIMEOUT,
            test_transport: Some(scenario_path.into()),
        }
    }

    fn with_transport_args(&self, mut args: Vec<OsString>) -> Vec<OsString> {
        if let Some(path) = &self.test_transport {
            args.push(OsString::from("--fake-transport"));
            args.push(path.as_os_str().to_os_string());
        }
        args
    }

    fn run(
        &self,
        args: Vec<OsString>,
        request: &serde_json::Value,
        workspace: &Path,
        timeout: Duration,
    ) -> Result<serde_json::Value, AdapterError> {
        let request_text = serde_json::to_string(request).map_err(|_| {
            AdapterError::Malformed("The IMAP Adapter request could not be prepared.".to_string())
        })?;
        let script = self.paths.imap_adapter_script();
        run_adapter_script_with_stdin(
            &self.paths,
            &script,
            "IMAP",
            self.with_transport_args(args),
            Some(&request_text),
            workspace,
            timeout,
            Some(SourceErrorCode::NetworkTimeout),
        )
    }
}

impl SourceAdapter for ImapSourceAdapter {
    fn source_types(&self) -> &'static [&'static str] {
        &[PROVIDER_IMAP]
    }

    fn prepare_preview(
        &self,
        workspace: &Path,
        _source_type: &str,
        options: &SourceOptions,
        credentials: &dyn CredentialStore,
    ) -> Result<SourceOptions, SourceErrorCode> {
        resolve_imap_preview_options(workspace, credentials, options)
    }

    fn prepare_import(
        &self,
        workspace: &Path,
        _source_type: &str,
        source_id: &str,
        options: &SourceOptions,
        credentials: &dyn CredentialStore,
    ) -> Result<SourceOptions, SourceErrorCode> {
        prepare_imap_import_options(workspace, credentials, source_id, options)
    }

    fn preview(
        &self,
        workspace: &Path,
        _source_type: &str,
        options: &SourceOptions,
    ) -> Result<SourcePreview, AdapterError> {
        let request = imap_request_from_options(options, None)?;
        let args = vec![
            OsString::from("preview"),
            OsString::from("--workspace"),
            workspace.as_os_str().to_os_string(),
        ];
        let value = self.run(args, &request, workspace, self.preview_timeout)?;
        preview_from_adapter_value(value, "IMAP")
    }

    fn import(
        &self,
        workspace: &Path,
        _source_type: &str,
        source_id: &str,
        options: &SourceOptions,
        folders: &[String],
        output_dir: &Path,
    ) -> Result<SourceImportResult, AdapterError> {
        let request = imap_request_from_options(options, Some(folders))?;
        let args = vec![
            OsString::from("import"),
            OsString::from("--workspace"),
            workspace.as_os_str().to_os_string(),
            OsString::from("--source-id"),
            OsString::from(source_id),
            OsString::from("--output-dir"),
            output_dir.as_os_str().to_os_string(),
        ];
        let value = self.run(args, &request, workspace, self.import_timeout)?;
        import_result_from_adapter_value(value, "IMAP")
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawEmlPreview {
    status: String,
    input_name: String,
    configured_address_count: u32,
    total_eml_files: u32,
    from_match_files: u32,
}

/// Production EML files Adapter backed by the bundled stdlib Python script.
pub struct EmlSourceAdapter {
    paths: PipelinePaths,
    preview_timeout: Duration,
    import_timeout: Duration,
}

impl EmlSourceAdapter {
    pub fn new(paths: PipelinePaths) -> Self {
        Self {
            paths,
            preview_timeout: PREVIEW_TIMEOUT,
            import_timeout: IMPORT_TIMEOUT,
        }
    }

    pub fn with_timeouts(
        paths: PipelinePaths,
        preview_timeout: Duration,
        import_timeout: Duration,
    ) -> Self {
        Self {
            paths,
            preview_timeout,
            import_timeout,
        }
    }
}

impl SourceAdapter for EmlSourceAdapter {
    fn source_types(&self) -> &'static [&'static str] {
        &[PROVIDER_EML_FILES]
    }

    fn preview(
        &self,
        workspace: &Path,
        _source_type: &str,
        options: &SourceOptions,
    ) -> Result<SourcePreview, AdapterError> {
        let input_path =
            eml_path_from_options(options, "Choose an EML folder or .zip file to inspect.")?;
        let args = vec![
            OsString::from("preview"),
            OsString::from("--workspace"),
            workspace.as_os_str().to_os_string(),
            OsString::from("--eml-path"),
            input_path.as_os_str().to_os_string(),
        ];
        let value = run_adapter_script(
            &self.paths,
            self.paths.eml_adapter_script(),
            "EML",
            args,
            workspace,
            self.preview_timeout,
        )?;
        let raw: RawEmlPreview = parse_adapter_preview_value(value, "EML")?;
        if raw.status != "ok" {
            return Err(AdapterError::Domain(SourceErrorCode::MalformedOutput));
        }
        Ok(SourcePreview {
            pst_file_name: String::new(),
            configured_address_count: raw.configured_address_count,
            folders: Vec::new(),
            candidate_folder_count: 0,
            candidate_message_count: raw.from_match_files,
            files: vec![SourceFileInfo {
                file: raw.input_name,
                total_messages: raw.total_eml_files,
                from_match_messages: raw.from_match_files,
                candidate: true,
            }],
            total_message_count: 0,
            sent_label_message_count: 0,
            from_match_message_count: 0,
        })
    }

    fn import(
        &self,
        workspace: &Path,
        _source_type: &str,
        source_id: &str,
        options: &SourceOptions,
        _selection: &[String],
        output_dir: &Path,
    ) -> Result<SourceImportResult, AdapterError> {
        let input_path =
            eml_path_from_options(options, "Choose an EML folder or .zip file to import.")?;
        let args = vec![
            OsString::from("import"),
            OsString::from("--workspace"),
            workspace.as_os_str().to_os_string(),
            OsString::from("--eml-path"),
            input_path.as_os_str().to_os_string(),
            OsString::from("--source-id"),
            OsString::from(source_id),
            OsString::from("--output-dir"),
            output_dir.as_os_str().to_os_string(),
        ];
        adapter_import_from_script(
            &self.paths,
            self.paths.eml_adapter_script(),
            "EML",
            args,
            workspace,
            self.import_timeout,
        )
    }
}

fn gmail_paths_from_options(
    options: &SourceOptions,
    missing_detail: &str,
) -> Result<Vec<PathBuf>, AdapterError> {
    let mut raw_paths: Vec<String> = Vec::new();
    if let Some(value) = options.0.get(GMAIL_PATHS_OPTION) {
        match value {
            serde_json::Value::Array(items) => {
                for item in items {
                    if let Some(text) = item.as_str() {
                        let trimmed = text.trim();
                        if !trimmed.is_empty() && !raw_paths.iter().any(|item| item == trimmed) {
                            raw_paths.push(trimmed.to_string());
                        }
                    }
                }
            }
            serde_json::Value::String(text) => {
                let trimmed = text.trim();
                if !trimmed.is_empty() {
                    raw_paths.push(trimmed.to_string());
                }
            }
            _ => {}
        }
    }
    if raw_paths.is_empty()
        && let Some(text) = options.get_str(GMAIL_PATH_OPTION)
    {
        let trimmed = text.trim();
        if !trimmed.is_empty() {
            raw_paths.push(trimmed.to_string());
        }
    }
    if raw_paths.is_empty() {
        return Err(AdapterError::DomainDetail(
            SourceErrorCode::ExportNotFound,
            missing_detail.to_string(),
        ));
    }
    let mut paths = Vec::with_capacity(raw_paths.len());
    for raw in raw_paths {
        let path = PathBuf::from(raw);
        if !path.exists() {
            return Err(AdapterError::Domain(SourceErrorCode::ExportNotFound));
        }
        paths.push(path);
    }
    Ok(paths)
}

/// Production Gmail / Google Workspace Takeout Adapter backed by the bundled
/// stdlib-only Python pipeline (`scripts/gmail_takeout_adapter.py`).
pub struct GmailTakeoutSourceAdapter {
    paths: PipelinePaths,
    preview_timeout: Duration,
    import_timeout: Duration,
}

impl GmailTakeoutSourceAdapter {
    pub fn new(paths: PipelinePaths) -> Self {
        Self {
            paths,
            preview_timeout: PREVIEW_TIMEOUT,
            import_timeout: IMPORT_TIMEOUT,
        }
    }

    pub fn with_timeouts(
        paths: PipelinePaths,
        preview_timeout: Duration,
        import_timeout: Duration,
    ) -> Self {
        Self {
            paths,
            preview_timeout,
            import_timeout,
        }
    }
}

impl SourceAdapter for GmailTakeoutSourceAdapter {
    fn source_types(&self) -> &'static [&'static str] {
        &[PROVIDER_GMAIL_TAKEOUT]
    }

    fn preview(
        &self,
        workspace: &Path,
        _source_type: &str,
        options: &SourceOptions,
    ) -> Result<SourcePreview, AdapterError> {
        let export_paths = gmail_paths_from_options(
            options,
            "Choose a Takeout export, archive, or folder to inspect.",
        )?;
        let mut args = vec![
            OsString::from("preview"),
            OsString::from("--workspace"),
            workspace.as_os_str().to_os_string(),
        ];
        for path in &export_paths {
            args.push(OsString::from("--path"));
            args.push(path.as_os_str().to_os_string());
        }
        adapter_preview_from_script(
            &self.paths,
            self.paths.gmail_takeout_adapter_script(),
            "Gmail",
            args,
            workspace,
            self.preview_timeout,
        )
    }

    fn import(
        &self,
        workspace: &Path,
        _source_type: &str,
        source_id: &str,
        options: &SourceOptions,
        entries: &[String],
        output_dir: &Path,
    ) -> Result<SourceImportResult, AdapterError> {
        let export_paths = gmail_paths_from_options(
            options,
            "Choose a Takeout export, archive, or folder to import.",
        )?;
        let mut args = vec![
            OsString::from("import"),
            OsString::from("--workspace"),
            workspace.as_os_str().to_os_string(),
            OsString::from("--source-id"),
            OsString::from(source_id),
            OsString::from("--output-dir"),
            output_dir.as_os_str().to_os_string(),
        ];
        for path in &export_paths {
            args.push(OsString::from("--path"));
            args.push(path.as_os_str().to_os_string());
        }
        for entry in entries {
            if entry.trim().is_empty() {
                continue;
            }
            args.push(OsString::from("--entry"));
            args.push(OsString::from(entry));
        }
        adapter_import_from_script(
            &self.paths,
            self.paths.gmail_takeout_adapter_script(),
            "Gmail",
            args,
            workspace,
            self.import_timeout,
        )
    }
}

// ---------------------------------------------------------------------------
// Microsoft Graph (read-only) Network Source Adapter + device-code sign-in
// ---------------------------------------------------------------------------

const GRAPH_AUTH_TIMEOUT: Duration = Duration::from_secs(60);
const GRAPH_DEFAULT_INTERVAL_SECONDS: u64 = 5;
const GRAPH_SLOW_DOWN_INCREMENT_SECONDS: u64 = 5;
const GRAPH_DEFAULT_TOKEN_LIFETIME_SECONDS: u64 = 3600;

/// Opaque, safe device-code sign-in state returned to the UI. It never carries
/// the device code, access token, refresh token, or account address.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphDeviceCodeInfo {
    pub sign_in_id: String,
    pub verification_url: String,
    pub user_code: String,
    pub expires_in_seconds: u64,
    pub interval_seconds: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum GraphSignInStartOutcome {
    Started {
        sign_in: GraphDeviceCodeInfo,
    },
    Error {
        code: SourceErrorCode,
        title: String,
        message: String,
        hint: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum GraphSignInPollOutcome {
    Pending {
        sign_in_id: String,
        interval_seconds: u64,
    },
    Approved {
        sign_in_id: String,
    },
    Error {
        code: SourceErrorCode,
        title: String,
        message: String,
        hint: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum GraphSignInCancelOutcome {
    Cancelled { sign_in_id: String },
}

#[derive(Clone)]
enum GraphSessionStatus {
    Pending,
    Approved {
        account: String,
        access_token: String,
        refresh_token: Option<String>,
    },
}

struct GraphSignInSession {
    client_id: String,
    device_code: String,
    interval_seconds: u64,
    expires_at: Instant,
    status: GraphSessionStatus,
}

#[derive(Clone)]
struct PendingRefreshRotation {
    refresh_token: String,
    expires_at: Instant,
}

/// In-memory device-code sign-in sessions and preview refresh-token rotations
/// shared across Tauri commands and workflow calls. Access tokens stay in
/// memory only; a pending refresh token moves into Windows Credential Manager
/// when a confirmed import saves it and is then cleared. Dropped on
/// cancel/expiry/error.
#[derive(Clone, Default)]
pub struct GraphAuthState {
    sessions: Arc<Mutex<BTreeMap<String, GraphSignInSession>>>,
    pending_rotations: Arc<Mutex<BTreeMap<String, PendingRefreshRotation>>>,
}

impl GraphAuthState {
    pub fn new() -> Self {
        Self::default()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, BTreeMap<String, GraphSignInSession>> {
        self.sessions
            .lock()
            .unwrap_or_else(|error| error.into_inner())
    }

    fn rotations(&self) -> std::sync::MutexGuard<'_, BTreeMap<String, PendingRefreshRotation>> {
        self.pending_rotations
            .lock()
            .unwrap_or_else(|error| error.into_inner())
    }

    /// Remove expired sign-in sessions and pending preview refresh rotations.
    pub fn prune_expired(&self) -> usize {
        let now = Instant::now();
        let mut removed = 0;
        {
            let mut sessions = self.lock();
            let before = sessions.len();
            sessions.retain(|_, session| now < session.expires_at);
            removed += before - sessions.len();
        }
        {
            let mut rotations = self.rotations();
            let before = rotations.len();
            rotations.retain(|_, rotation| now < rotation.expires_at);
            removed += before - rotations.len();
        }
        removed
    }

    /// Cancel a sign-in session (idempotent), dropping all in-memory tokens.
    pub fn cancel_sign_in(&self, sign_in_id: &str) -> GraphSignInCancelOutcome {
        self.prune_expired();
        let sign_in_id = sign_in_id.trim();
        self.lock().remove(sign_in_id);
        GraphSignInCancelOutcome::Cancelled {
            sign_in_id: sign_in_id.to_string(),
        }
    }

    fn remove_session(&self, sign_in_id: &str) {
        self.lock().remove(sign_in_id.trim());
    }

    fn record_pending_rotation(&self, source_id: &str, refresh_token: String, expires_in: u64) {
        self.prune_expired();
        self.rotations().insert(
            source_id.trim().to_string(),
            PendingRefreshRotation {
                refresh_token,
                expires_at: Instant::now() + Duration::from_secs(expires_in.max(1)),
            },
        );
    }

    fn pending_rotation(&self, source_id: &str) -> Option<String> {
        let key = source_id.trim();
        let now = Instant::now();
        let mut rotations = self.rotations();
        if let Some(rotation) = rotations.get(key) {
            if now < rotation.expires_at {
                return Some(rotation.refresh_token.clone());
            }
            rotations.remove(key);
        }
        None
    }

    /// Clear one Source's pending preview refresh rotation (used on confirmed
    /// import success, explicit cancel, and replacement by a re-sign-in).
    pub fn clear_pending_rotation(&self, source_id: &str) {
        self.rotations().remove(source_id.trim());
    }

    /// Number of in-memory sign-in sessions (diagnostics/tests).
    #[doc(hidden)]
    pub fn session_count(&self) -> usize {
        self.lock().len()
    }

    #[doc(hidden)]
    pub fn pending_rotation_count(&self) -> usize {
        self.rotations().len()
    }
}

struct GraphTokens {
    access_token: String,
    refresh_token: String,
    expires_in: u64,
}

struct GraphSessionTokens {
    client_id: String,
    account: String,
    access_token: String,
    refresh_token: Option<String>,
}

fn graph_error_parts(code: SourceErrorCode) -> (SourceErrorCode, String, String, String) {
    let (code, title, message, hint) = outcome_error_for(PROVIDER_MICROSOFT_GRAPH, code, None);
    (code, title, message, hint)
}

fn graph_sign_in_error(code: SourceErrorCode) -> GraphSignInStartOutcome {
    let (code, title, message, hint) = graph_error_parts(code);
    GraphSignInStartOutcome::Error {
        code,
        title,
        message,
        hint,
    }
}

fn graph_poll_error(code: SourceErrorCode) -> GraphSignInPollOutcome {
    let (code, title, message, hint) = graph_error_parts(code);
    GraphSignInPollOutcome::Error {
        code,
        title,
        message,
        hint,
    }
}

fn adapter_error_to_source_code(error: AdapterError) -> SourceErrorCode {
    match error {
        AdapterError::Domain(code) | AdapterError::DomainDetail(code, _) => code,
        AdapterError::MissingBundle(_) => SourceErrorCode::AdapterMissing,
        AdapterError::Timeout { .. } => SourceErrorCode::NetworkTimeout,
        AdapterError::Malformed(_) => SourceErrorCode::MalformedOutput,
        AdapterError::Invocation(_) => SourceErrorCode::AdapterFailed,
    }
}

fn graph_profile_error(error: ProfileStoreError) -> SourceErrorCode {
    match error {
        ProfileStoreError::InvalidSourceId => SourceErrorCode::InvalidSourceId,
        ProfileStoreError::Invalid => SourceErrorCode::ProfileInvalid,
        ProfileStoreError::WriteFailed => SourceErrorCode::ProfileWriteFailed,
    }
}

fn validate_graph_account(account: &str) -> Result<String, SourceErrorCode> {
    let trimmed = account.trim();
    if trimmed.is_empty()
        || trimmed.chars().count() > 320
        || trimmed.chars().any(|ch| ch.is_control())
    {
        return Err(SourceErrorCode::MalformedOutput);
    }
    Ok(trimmed.to_string())
}

fn nonempty_option<'a>(options: &'a SourceOptions, key: &str) -> Option<&'a str> {
    options
        .get_str(key)
        .map(str::trim)
        .filter(|value| !value.is_empty())
}

fn registered_graph_source_check(workspace: &Path, source_id: &str) -> Result<(), SourceErrorCode> {
    registered_source_check(workspace, source_id, PROVIDER_MICROSOFT_GRAPH)
}

const GRAPH_SECRET_CHANNEL_DIR: &str = "email-style-agent-graph-secrets";

/// Private Rust-created temporary file channel for secret-bearing Graph
/// adapter responses. The Rust side creates a unique directory and file with
/// owner-only permissions where supported, passes only the path via argv, reads
/// the secrets immediately, and removes the file/directory on drop for success
/// and every error path.
struct SecretChannel {
    dir: PathBuf,
    path: PathBuf,
}

impl SecretChannel {
    fn create(label: &str) -> Result<Self, SourceErrorCode> {
        let dir = std::env::temp_dir()
            .join(GRAPH_SECRET_CHANNEL_DIR)
            .join(format!("{label}-{}", unique_suffix()));
        fs::create_dir_all(&dir).map_err(|_| SourceErrorCode::AdapterFailed)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&dir, fs::Permissions::from_mode(0o700));
        }
        let path = dir.join("secrets.json");
        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        if options.open(&path).is_err() {
            let _ = fs::remove_dir_all(&dir);
            return Err(SourceErrorCode::AdapterFailed);
        }
        Ok(Self { dir, path })
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn read(&self) -> Result<RawGraphSecretPayload, SourceErrorCode> {
        let text = fs::read_to_string(&self.path).map_err(|_| SourceErrorCode::MalformedOutput)?;
        serde_json::from_str(&text).map_err(|_| SourceErrorCode::MalformedOutput)
    }
}

impl Drop for SecretChannel {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
        let _ = fs::remove_dir_all(&self.dir);
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawGraphSecretPayload {
    #[serde(default)]
    device_code: Option<String>,
    #[serde(default)]
    access_token: Option<String>,
    #[serde(default)]
    refresh_token: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawGraphDeviceStart {
    status: String,
    #[serde(skip)]
    device_code: String,
    user_code: String,
    verification_uri: String,
    #[serde(default = "default_graph_expires_in")]
    expires_in: u64,
    #[serde(default = "default_graph_interval")]
    interval: u64,
}

fn default_graph_expires_in() -> u64 {
    900
}

fn default_graph_interval() -> u64 {
    GRAPH_DEFAULT_INTERVAL_SECONDS
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawGraphDevicePoll {
    status: String,
    state: String,
    #[serde(skip)]
    access_token: Option<String>,
    #[serde(skip)]
    refresh_token: Option<String>,
    #[serde(default)]
    account: Option<String>,
    #[serde(default)]
    expires_in: Option<u64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawGraphRefresh {
    status: String,
    #[serde(default = "default_graph_expires_in")]
    expires_in: u64,
    #[serde(skip)]
    access_token: String,
    #[serde(skip)]
    refresh_token: String,
}

/// Production Microsoft 365 / Outlook.com (read-only) Network Source Adapter
/// backed by the bundled stdlib Python script `scripts/graph_adapter.py`.
///
/// Device-code OAuth runs against the `common` authority with scopes
/// `offline_access Mail.Read User.Read`; Graph requests are GET-only. Access
/// tokens stay in this process's memory; refresh tokens are saved only to
/// Windows Credential Manager per Source; client ID/account profile lives in
/// the Private Zone.
pub struct GraphSourceAdapter {
    paths: PipelinePaths,
    preview_timeout: Duration,
    import_timeout: Duration,
    /// Test-only deterministic fake transport scenario passed as
    /// `--fake-transport` to the Python adapter. Production never sets this.
    test_transport: Option<PathBuf>,
    auth: GraphAuthState,
}

impl GraphSourceAdapter {
    pub fn new(paths: PipelinePaths) -> Self {
        Self::with_auth(paths, GraphAuthState::new())
    }

    pub fn with_auth(paths: PipelinePaths, auth: GraphAuthState) -> Self {
        Self {
            paths,
            preview_timeout: PREVIEW_TIMEOUT,
            import_timeout: IMPORT_TIMEOUT,
            test_transport: None,
            auth,
        }
    }

    pub fn with_timeouts(
        paths: PipelinePaths,
        preview_timeout: Duration,
        import_timeout: Duration,
    ) -> Self {
        Self {
            paths,
            preview_timeout,
            import_timeout,
            test_transport: None,
            auth: GraphAuthState::new(),
        }
    }

    pub fn with_test_transport(paths: PipelinePaths, scenario_path: impl Into<PathBuf>) -> Self {
        Self::with_test_transport_and_auth(paths, scenario_path, GraphAuthState::new())
    }

    /// Test-only seam: real embedded Python Graph Adapter + deterministic
    /// scripted HTTP transport + shared in-memory sign-in state.
    pub fn with_test_transport_and_auth(
        paths: PipelinePaths,
        scenario_path: impl Into<PathBuf>,
        auth: GraphAuthState,
    ) -> Self {
        Self {
            paths,
            preview_timeout: PREVIEW_TIMEOUT,
            import_timeout: IMPORT_TIMEOUT,
            test_transport: Some(scenario_path.into()),
            auth,
        }
    }

    pub fn auth_state(&self) -> GraphAuthState {
        self.auth.clone()
    }

    fn with_transport_args(&self, mut args: Vec<OsString>) -> Vec<OsString> {
        if let Some(path) = &self.test_transport {
            args.push(OsString::from("--fake-transport"));
            args.push(path.as_os_str().to_os_string());
        }
        args
    }

    fn run(
        &self,
        args: Vec<OsString>,
        request: &serde_json::Value,
        workspace: &Path,
        timeout: Duration,
        timeout_code: Option<SourceErrorCode>,
    ) -> Result<serde_json::Value, AdapterError> {
        let request_text = serde_json::to_string(request).map_err(|_| {
            AdapterError::Malformed(
                "The Microsoft Graph Adapter request could not be prepared.".to_string(),
            )
        })?;
        let script = self.paths.graph_adapter_script();
        run_adapter_script_with_stdin(
            &self.paths,
            &script,
            "Microsoft Graph",
            self.with_transport_args(args),
            Some(&request_text),
            workspace,
            timeout,
            timeout_code,
        )
    }

    fn invoke_device_start(
        &self,
        workspace: &Path,
        client_id: &str,
    ) -> Result<RawGraphDeviceStart, SourceErrorCode> {
        let channel = SecretChannel::create("device-start")?;
        let args = vec![
            OsString::from("device-start"),
            OsString::from("--workspace"),
            workspace.as_os_str().to_os_string(),
            OsString::from("--secret-out"),
            channel.path().as_os_str().to_os_string(),
        ];
        let request = serde_json::json!({ "clientId": client_id });
        let value = self
            .run(
                args,
                &request,
                workspace,
                GRAPH_AUTH_TIMEOUT,
                Some(SourceErrorCode::NetworkTimeout),
            )
            .map_err(adapter_error_to_source_code)?;
        let mut raw: RawGraphDeviceStart =
            serde_json::from_value(value).map_err(|_| SourceErrorCode::MalformedOutput)?;
        if raw.status != "ok" {
            return Err(SourceErrorCode::MalformedOutput);
        }
        let secrets = channel.read()?;
        let device_code = secrets.device_code.unwrap_or_default();
        if device_code.trim().is_empty()
            || raw.user_code.trim().is_empty()
            || raw.verification_uri.trim().is_empty()
        {
            return Err(SourceErrorCode::MalformedOutput);
        }
        raw.device_code = device_code;
        Ok(raw)
    }

    fn invoke_device_poll(
        &self,
        workspace: &Path,
        client_id: &str,
        device_code: &str,
    ) -> Result<RawGraphDevicePoll, SourceErrorCode> {
        let channel = SecretChannel::create("device-poll")?;
        let args = vec![
            OsString::from("device-poll"),
            OsString::from("--workspace"),
            workspace.as_os_str().to_os_string(),
            OsString::from("--secret-out"),
            channel.path().as_os_str().to_os_string(),
        ];
        let request = serde_json::json!({ "clientId": client_id, "deviceCode": device_code });
        let value = self
            .run(
                args,
                &request,
                workspace,
                GRAPH_AUTH_TIMEOUT,
                Some(SourceErrorCode::NetworkTimeout),
            )
            .map_err(adapter_error_to_source_code)?;
        let mut raw: RawGraphDevicePoll =
            serde_json::from_value(value).map_err(|_| SourceErrorCode::MalformedOutput)?;
        if raw.status != "ok" {
            return Err(SourceErrorCode::MalformedOutput);
        }
        if raw.state == "approved" {
            let secrets = channel.read()?;
            raw.access_token = secrets.access_token;
            raw.refresh_token = secrets.refresh_token;
        }
        Ok(raw)
    }

    fn invoke_refresh(
        &self,
        workspace: &Path,
        client_id: &str,
        refresh_token: &str,
    ) -> Result<GraphTokens, SourceErrorCode> {
        let channel = SecretChannel::create("refresh")?;
        let args = vec![
            OsString::from("refresh"),
            OsString::from("--workspace"),
            workspace.as_os_str().to_os_string(),
            OsString::from("--secret-out"),
            channel.path().as_os_str().to_os_string(),
        ];
        let request = serde_json::json!({
            "clientId": client_id,
            "refreshToken": refresh_token,
        });
        let value = self
            .run(
                args,
                &request,
                workspace,
                GRAPH_AUTH_TIMEOUT,
                Some(SourceErrorCode::NetworkTimeout),
            )
            .map_err(adapter_error_to_source_code)?;
        let mut raw: RawGraphRefresh =
            serde_json::from_value(value).map_err(|_| SourceErrorCode::MalformedOutput)?;
        if raw.status != "ok" {
            return Err(SourceErrorCode::MalformedOutput);
        }
        let secrets = channel.read()?;
        let access_token = secrets.access_token.unwrap_or_default();
        let refresh_token = secrets.refresh_token.unwrap_or_default();
        if access_token.trim().is_empty() || refresh_token.trim().is_empty() {
            return Err(SourceErrorCode::MalformedOutput);
        }
        raw.access_token = access_token;
        raw.refresh_token = refresh_token;
        Ok(GraphTokens {
            access_token: raw.access_token,
            refresh_token: raw.refresh_token,
            expires_in: raw.expires_in.max(1),
        })
    }

    /// Start device-code sign-in for a user-supplied Entra client ID. The
    /// returned verification URL/user code/sign-in id are safe for the UI;
    /// the device code stays in memory.
    pub fn start_sign_in(&self, workspace: &Path, client_id: &str) -> GraphSignInStartOutcome {
        self.auth.prune_expired();
        if !is_valid_entra_client_id(client_id) {
            return graph_sign_in_error(SourceErrorCode::InvalidSettings);
        }
        let client_id = client_id.trim().to_string();
        let raw = match self.invoke_device_start(workspace, &client_id) {
            Ok(raw) => raw,
            Err(code) => return graph_sign_in_error(code),
        };
        let expires_in = raw.expires_in.max(1);
        let interval = raw.interval.max(1);
        let sign_in_id = format!("graph-{}", unique_suffix());
        let session = GraphSignInSession {
            client_id,
            device_code: raw.device_code.trim().to_string(),
            interval_seconds: interval,
            expires_at: Instant::now() + Duration::from_secs(expires_in),
            status: GraphSessionStatus::Pending,
        };
        self.auth.lock().insert(sign_in_id.clone(), session);
        GraphSignInStartOutcome::Started {
            sign_in: GraphDeviceCodeInfo {
                sign_in_id,
                verification_url: raw.verification_uri.trim().to_string(),
                user_code: raw.user_code.trim().to_string(),
                expires_in_seconds: expires_in,
                interval_seconds: interval,
            },
        }
    }

    /// Start device-code sign-in again for a registered Microsoft Graph
    /// Source, reusing its Private Zone client ID without exposing it to the UI.
    pub fn start_sign_in_for_source(
        &self,
        workspace: &Path,
        source_id: &str,
    ) -> GraphSignInStartOutcome {
        let source_id = source_id.trim();
        if !crate::source_profiles::is_valid_source_id(source_id) {
            return graph_sign_in_error(SourceErrorCode::InvalidSourceId);
        }
        let store = match load_store(workspace) {
            Ok(store) => store,
            Err(_) => return graph_sign_in_error(SourceErrorCode::SourcesStoreCorrupt),
        };
        let Some(record) = store
            .sources
            .iter()
            .find(|record| record.source_id == source_id)
        else {
            return graph_sign_in_error(SourceErrorCode::UnknownSource);
        };
        if record.source_type != PROVIDER_MICROSOFT_GRAPH {
            return graph_sign_in_error(SourceErrorCode::UnsupportedSourceType);
        }
        self.auth.clear_pending_rotation(source_id);
        let profile = match load_graph_profile(workspace, source_id) {
            Ok(Some(profile)) => profile,
            Ok(None) => return graph_sign_in_error(SourceErrorCode::ProfileMissing),
            Err(error) => return graph_sign_in_error(graph_profile_error(error)),
        };
        self.start_sign_in(workspace, &profile.client_id)
    }

    /// Poll one pending device-code session. Pending/slow_down/approved are
    /// safe statuses; auth/consent/expiry errors map to safe presentations.
    pub fn poll_sign_in(&self, workspace: &Path, sign_in_id: &str) -> GraphSignInPollOutcome {
        self.auth.prune_expired();
        let sign_in_id = sign_in_id.trim();
        let pending_inputs = {
            let mut sessions = self.auth.lock();
            let Some(session) = sessions.get_mut(sign_in_id) else {
                return graph_poll_error(SourceErrorCode::SignInExpired);
            };
            if Instant::now() >= session.expires_at {
                sessions.remove(sign_in_id);
                return graph_poll_error(SourceErrorCode::SignInExpired);
            }
            match &session.status {
                GraphSessionStatus::Approved { .. } => {
                    return GraphSignInPollOutcome::Approved {
                        sign_in_id: sign_in_id.to_string(),
                    };
                }
                GraphSessionStatus::Pending => {
                    (session.client_id.clone(), session.device_code.clone())
                }
            }
        };
        let raw = match self.invoke_device_poll(workspace, &pending_inputs.0, &pending_inputs.1) {
            Ok(raw) => raw,
            Err(code) => {
                self.auth.lock().remove(sign_in_id);
                return graph_poll_error(code);
            }
        };
        match raw.state.as_str() {
            "pending" => {
                let mut sessions = self.auth.lock();
                let Some(session) = sessions.get(sign_in_id) else {
                    return graph_poll_error(SourceErrorCode::SignInExpired);
                };
                if Instant::now() >= session.expires_at {
                    sessions.remove(sign_in_id);
                    return graph_poll_error(SourceErrorCode::SignInExpired);
                }
                GraphSignInPollOutcome::Pending {
                    sign_in_id: sign_in_id.to_string(),
                    interval_seconds: session.interval_seconds,
                }
            }
            "slow_down" => {
                let mut sessions = self.auth.lock();
                let Some(session) = sessions.get_mut(sign_in_id) else {
                    return graph_poll_error(SourceErrorCode::SignInExpired);
                };
                if Instant::now() >= session.expires_at {
                    sessions.remove(sign_in_id);
                    return graph_poll_error(SourceErrorCode::SignInExpired);
                }
                session.interval_seconds = session
                    .interval_seconds
                    .saturating_add(GRAPH_SLOW_DOWN_INCREMENT_SECONDS);
                GraphSignInPollOutcome::Pending {
                    sign_in_id: sign_in_id.to_string(),
                    interval_seconds: session.interval_seconds,
                }
            }
            "approved" => {
                let Some(access_token) = raw.access_token.filter(|value| !value.trim().is_empty())
                else {
                    self.auth.lock().remove(sign_in_id);
                    return graph_poll_error(SourceErrorCode::MalformedOutput);
                };
                let Some(refresh_token) =
                    raw.refresh_token.filter(|value| !value.trim().is_empty())
                else {
                    self.auth.lock().remove(sign_in_id);
                    return graph_poll_error(SourceErrorCode::MalformedOutput);
                };
                let Some(account) = raw
                    .account
                    .as_deref()
                    .and_then(|value| validate_graph_account(value).ok())
                else {
                    self.auth.lock().remove(sign_in_id);
                    return graph_poll_error(SourceErrorCode::MalformedOutput);
                };
                let expires_in = raw
                    .expires_in
                    .unwrap_or(GRAPH_DEFAULT_TOKEN_LIFETIME_SECONDS)
                    .max(1);
                let mut sessions = self.auth.lock();
                let Some(session) = sessions.get_mut(sign_in_id) else {
                    return graph_poll_error(SourceErrorCode::SignInExpired);
                };
                session.expires_at = Instant::now() + Duration::from_secs(expires_in);
                session.status = GraphSessionStatus::Approved {
                    account,
                    access_token,
                    refresh_token: Some(refresh_token),
                };
                GraphSignInPollOutcome::Approved {
                    sign_in_id: sign_in_id.to_string(),
                }
            }
            _ => {
                self.auth.lock().remove(sign_in_id);
                graph_poll_error(SourceErrorCode::MalformedOutput)
            }
        }
    }

    /// Cancel a sign-in session (idempotent), dropping all in-memory tokens.
    pub fn cancel_sign_in(&self, sign_in_id: &str) -> GraphSignInCancelOutcome {
        self.auth.cancel_sign_in(sign_in_id)
    }

    fn session_tokens(&self, sign_in_id: &str) -> Result<GraphSessionTokens, SourceErrorCode> {
        self.auth.prune_expired();
        let mut sessions = self.auth.lock();
        let Some(session) = sessions.get(sign_in_id) else {
            return Err(SourceErrorCode::SignInExpired);
        };
        if Instant::now() >= session.expires_at {
            sessions.remove(sign_in_id);
            return Err(SourceErrorCode::SignInExpired);
        }
        match &session.status {
            GraphSessionStatus::Pending => Err(SourceErrorCode::MissingCredentials),
            GraphSessionStatus::Approved {
                account,
                access_token,
                refresh_token,
            } => Ok(GraphSessionTokens {
                client_id: session.client_id.clone(),
                account: account.clone(),
                access_token: access_token.clone(),
                refresh_token: refresh_token.clone(),
            }),
        }
    }

    fn clear_session_refresh_token(&self, sign_in_id: &str) {
        self.auth.prune_expired();
        let mut sessions = self.auth.lock();
        if let Some(session) = sessions.get_mut(sign_in_id)
            && let GraphSessionStatus::Approved { refresh_token, .. } = &mut session.status
        {
            *refresh_token = None;
        }
    }

    fn graph_client_and_token(options: &SourceOptions) -> Result<(String, String), AdapterError> {
        let client_id = nonempty_option(options, "clientId")
            .ok_or(AdapterError::Domain(SourceErrorCode::InvalidSettings))?;
        if !is_valid_entra_client_id(client_id) {
            return Err(AdapterError::Domain(SourceErrorCode::InvalidSettings));
        }
        let access_token = options
            .get_str("accessToken")
            .filter(|value| !value.trim().is_empty())
            .ok_or(AdapterError::Domain(SourceErrorCode::MissingCredentials))?;
        Ok((client_id.to_string(), access_token.to_string()))
    }

    fn prepared_preview_options(
        &self,
        workspace: &Path,
        options: &SourceOptions,
        credentials: &dyn CredentialStore,
    ) -> Result<SourceOptions, SourceErrorCode> {
        if let Some(sign_in_id) = nonempty_option(options, "signInId") {
            if let Some(source_id) = nonempty_option(options, "sourceId") {
                registered_graph_source_check(workspace, source_id)?;
                self.auth.clear_pending_rotation(source_id);
            }
            let tokens = self.session_tokens(sign_in_id)?;
            return Ok(SourceOptions::new()
                .with("clientId", tokens.client_id)
                .with("accessToken", tokens.access_token));
        }
        let Some(source_id) = nonempty_option(options, "sourceId") else {
            if let Some(client_id) = nonempty_option(options, "clientId")
                && !is_valid_entra_client_id(client_id)
            {
                return Err(SourceErrorCode::InvalidSettings);
            }
            return Err(SourceErrorCode::MissingCredentials);
        };
        registered_graph_source_check(workspace, source_id)?;
        let profile = match load_graph_profile(workspace, source_id) {
            Ok(Some(profile)) => profile,
            Ok(None) => return Err(SourceErrorCode::ProfileMissing),
            Err(error) => return Err(graph_profile_error(error)),
        };
        let stored = stored_source_credential(credentials, source_id)?;
        let refresh = self
            .auth
            .pending_rotation(source_id)
            .unwrap_or_else(|| stored.clone());
        let refreshed = self.invoke_refresh(workspace, &profile.client_id, &refresh)?;
        if refreshed.refresh_token != stored {
            self.auth.record_pending_rotation(
                source_id,
                refreshed.refresh_token.clone(),
                refreshed.expires_in,
            );
        } else {
            self.auth.clear_pending_rotation(source_id);
        }
        Ok(SourceOptions::new()
            .with("clientId", profile.client_id)
            .with("accessToken", refreshed.access_token))
    }

    fn prepared_import_options(
        &self,
        workspace: &Path,
        source_id: &str,
        options: &SourceOptions,
        credentials: &dyn CredentialStore,
    ) -> Result<SourceOptions, SourceErrorCode> {
        self.auth.prune_expired();
        if let Some(option_source_id) = nonempty_option(options, "sourceId")
            && option_source_id != source_id
        {
            return Err(SourceErrorCode::InvalidSettings);
        }
        if let Some(sign_in_id) = nonempty_option(options, "signInId") {
            let tokens = self.session_tokens(sign_in_id)?;
            let profile = GraphConnectionProfile {
                client_id: tokens.client_id.clone(),
                account: tokens.account.clone(),
            }
            .validated()
            .map_err(|_| SourceErrorCode::ProfileInvalid)?;
            let existing_profile =
                load_graph_profile(workspace, source_id).map_err(graph_profile_error)?;
            let profile_changed = existing_profile.as_ref() != Some(&profile);
            if profile_changed {
                save_graph_profile(workspace, source_id, &profile)
                    .map_err(|_| SourceErrorCode::ProfileWriteFailed)?;
            }
            if let Some(refresh_token) = tokens.refresh_token.as_deref()
                && credentials
                    .save(&source_credential_target(source_id), refresh_token)
                    .is_err()
            {
                if profile_changed {
                    match &existing_profile {
                        Some(previous) => {
                            let _ = save_graph_profile(workspace, source_id, previous);
                        }
                        None => {
                            let _ = remove_graph_profile(workspace, source_id);
                        }
                    }
                }
                return Err(SourceErrorCode::CredentialStoreFailed);
            }
            if tokens.refresh_token.is_some() {
                self.clear_session_refresh_token(sign_in_id);
            }
            self.auth.clear_pending_rotation(source_id);
            return Ok(SourceOptions::new()
                .with("clientId", tokens.client_id)
                .with("accessToken", tokens.access_token));
        }
        let profile = match load_graph_profile(workspace, source_id) {
            Ok(Some(profile)) => profile,
            Ok(None) => return Err(SourceErrorCode::ProfileMissing),
            Err(error) => return Err(graph_profile_error(error)),
        };
        let stored = stored_source_credential(credentials, source_id)?;
        let pending = self.auth.pending_rotation(source_id);
        let refresh = pending.clone().unwrap_or_else(|| stored.clone());
        let refreshed = self.invoke_refresh(workspace, &profile.client_id, &refresh)?;
        if refreshed.refresh_token != stored
            && credentials
                .save(
                    &source_credential_target(source_id),
                    &refreshed.refresh_token,
                )
                .is_err()
        {
            return Err(SourceErrorCode::CredentialStoreFailed);
        }
        self.auth.clear_pending_rotation(source_id);
        Ok(SourceOptions::new()
            .with("clientId", profile.client_id)
            .with("accessToken", refreshed.access_token))
    }
}

impl SourceAdapter for GraphSourceAdapter {
    fn source_types(&self) -> &'static [&'static str] {
        &[PROVIDER_MICROSOFT_GRAPH]
    }

    fn prepare_preview(
        &self,
        workspace: &Path,
        _source_type: &str,
        options: &SourceOptions,
        credentials: &dyn CredentialStore,
    ) -> Result<SourceOptions, SourceErrorCode> {
        self.prepared_preview_options(workspace, options, credentials)
    }

    fn prepare_import(
        &self,
        workspace: &Path,
        _source_type: &str,
        source_id: &str,
        options: &SourceOptions,
        credentials: &dyn CredentialStore,
    ) -> Result<SourceOptions, SourceErrorCode> {
        self.prepared_import_options(workspace, source_id, options, credentials)
    }

    fn on_import_success(
        &self,
        _workspace: &Path,
        _source_type: &str,
        source_id: &str,
        options: &SourceOptions,
    ) {
        self.auth.clear_pending_rotation(source_id);
        if let Some(sign_in_id) = nonempty_option(options, "signInId") {
            self.auth.remove_session(sign_in_id);
        }
    }

    fn preview(
        &self,
        workspace: &Path,
        _source_type: &str,
        options: &SourceOptions,
    ) -> Result<SourcePreview, AdapterError> {
        let (client_id, access_token) = Self::graph_client_and_token(options)?;
        let request = serde_json::json!({
            "clientId": client_id,
            "accessToken": access_token,
        });
        let args = vec![
            OsString::from("preview"),
            OsString::from("--workspace"),
            workspace.as_os_str().to_os_string(),
        ];
        let value = self.run(args, &request, workspace, self.preview_timeout, None)?;
        preview_from_adapter_value(value, "Microsoft Graph")
    }

    fn import(
        &self,
        workspace: &Path,
        _source_type: &str,
        source_id: &str,
        options: &SourceOptions,
        folders: &[String],
        output_dir: &Path,
    ) -> Result<SourceImportResult, AdapterError> {
        let (client_id, access_token) = Self::graph_client_and_token(options)?;
        let request = serde_json::json!({
            "clientId": client_id,
            "accessToken": access_token,
            "folders": folders,
        });
        let args = vec![
            OsString::from("import"),
            OsString::from("--workspace"),
            workspace.as_os_str().to_os_string(),
            OsString::from("--source-id"),
            OsString::from(source_id),
            OsString::from("--output-dir"),
            output_dir.as_os_str().to_os_string(),
        ];
        let value = self.run(args, &request, workspace, self.import_timeout, None)?;
        import_result_from_adapter_value(value, "Microsoft Graph")
    }
}

fn mbox_paths_from_options(
    options: &SourceOptions,
    missing_detail: &str,
) -> Result<Vec<PathBuf>, AdapterError> {
    let mut raw_paths: Vec<String> = Vec::new();
    if let Some(value) = options.0.get(MBOX_PATHS_OPTION) {
        match value {
            serde_json::Value::Array(items) => {
                for item in items {
                    if let Some(text) = item.as_str() {
                        let trimmed = text.trim();
                        if !trimmed.is_empty() && !raw_paths.iter().any(|item| item == trimmed) {
                            raw_paths.push(trimmed.to_string());
                        }
                    }
                }
            }
            serde_json::Value::String(text) => {
                let trimmed = text.trim();
                if !trimmed.is_empty() {
                    raw_paths.push(trimmed.to_string());
                }
            }
            _ => {}
        }
    }
    if raw_paths.is_empty()
        && let Some(text) = options.get_str(MBOX_PATH_OPTION)
    {
        let trimmed = text.trim();
        if !trimmed.is_empty() {
            raw_paths.push(trimmed.to_string());
        }
    }
    if raw_paths.is_empty() {
        return Err(AdapterError::DomainDetail(
            SourceErrorCode::ExportNotFound,
            missing_detail.to_string(),
        ));
    }
    let mut paths = Vec::with_capacity(raw_paths.len());
    for raw in raw_paths {
        let path = PathBuf::from(raw);
        if !path.exists() {
            return Err(AdapterError::Domain(SourceErrorCode::ExportNotFound));
        }
        paths.push(path);
    }
    Ok(paths)
}

/// Production generic MBOX file Adapter backed by the bundled stdlib-only
/// Python pipeline (`scripts/mbox_file_adapter.py`).
pub struct MboxFileSourceAdapter {
    paths: PipelinePaths,
    preview_timeout: Duration,
    import_timeout: Duration,
}

impl MboxFileSourceAdapter {
    pub fn new(paths: PipelinePaths) -> Self {
        Self {
            paths,
            preview_timeout: PREVIEW_TIMEOUT,
            import_timeout: IMPORT_TIMEOUT,
        }
    }

    pub fn with_timeouts(
        paths: PipelinePaths,
        preview_timeout: Duration,
        import_timeout: Duration,
    ) -> Self {
        Self {
            paths,
            preview_timeout,
            import_timeout,
        }
    }
}

impl SourceAdapter for MboxFileSourceAdapter {
    fn source_types(&self) -> &'static [&'static str] {
        &[PROVIDER_MBOX_FILE]
    }

    fn preview(
        &self,
        workspace: &Path,
        _source_type: &str,
        options: &SourceOptions,
    ) -> Result<SourcePreview, AdapterError> {
        let export_paths = mbox_paths_from_options(
            options,
            "Choose one or more .mbox files or a folder to inspect.",
        )?;
        let mut args = vec![
            OsString::from("preview"),
            OsString::from("--workspace"),
            workspace.as_os_str().to_os_string(),
        ];
        for path in &export_paths {
            args.push(OsString::from("--path"));
            args.push(path.as_os_str().to_os_string());
        }
        adapter_preview_from_script(
            &self.paths,
            self.paths.mbox_file_adapter_script(),
            "MBOX",
            args,
            workspace,
            self.preview_timeout,
        )
    }

    fn import(
        &self,
        workspace: &Path,
        _source_type: &str,
        source_id: &str,
        options: &SourceOptions,
        entries: &[String],
        output_dir: &Path,
    ) -> Result<SourceImportResult, AdapterError> {
        let export_paths = mbox_paths_from_options(
            options,
            "Choose one or more .mbox files or a folder to import.",
        )?;
        let mut args = vec![
            OsString::from("import"),
            OsString::from("--workspace"),
            workspace.as_os_str().to_os_string(),
            OsString::from("--source-id"),
            OsString::from(source_id),
            OsString::from("--output-dir"),
            output_dir.as_os_str().to_os_string(),
        ];
        for path in &export_paths {
            args.push(OsString::from("--path"));
            args.push(path.as_os_str().to_os_string());
        }
        for entry in entries {
            if entry.trim().is_empty() {
                continue;
            }
            args.push(OsString::from("--entry"));
            args.push(OsString::from(entry));
        }
        adapter_import_from_script(
            &self.paths,
            self.paths.mbox_file_adapter_script(),
            "MBOX",
            args,
            workspace,
            self.import_timeout,
        )
    }
}

fn thunderbird_path_from_options(
    options: &SourceOptions,
    missing_detail: &str,
) -> Result<PathBuf, AdapterError> {
    let trimmed = options
        .get_str(THUNDERBIRD_PATH_OPTION)
        .map(str::trim)
        .unwrap_or("");
    if trimmed.is_empty() {
        return Err(AdapterError::DomainDetail(
            SourceErrorCode::ExportNotFound,
            missing_detail.to_string(),
        ));
    }
    let path = PathBuf::from(trimmed);
    if !path.exists() {
        return Err(AdapterError::Domain(SourceErrorCode::ExportNotFound));
    }
    Ok(path)
}

/// Production Thunderbird Adapter backed by the bundled stdlib-only Python
/// pipeline (`scripts/thunderbird_adapter.py`). It reads plain local Sent mbox
/// files from a profile/folder or mbox path and never modifies the profile.
pub struct ThunderbirdSourceAdapter {
    paths: PipelinePaths,
    preview_timeout: Duration,
    import_timeout: Duration,
}

impl ThunderbirdSourceAdapter {
    pub fn new(paths: PipelinePaths) -> Self {
        Self {
            paths,
            preview_timeout: PREVIEW_TIMEOUT,
            import_timeout: IMPORT_TIMEOUT,
        }
    }

    pub fn with_timeouts(
        paths: PipelinePaths,
        preview_timeout: Duration,
        import_timeout: Duration,
    ) -> Self {
        Self {
            paths,
            preview_timeout,
            import_timeout,
        }
    }
}

impl SourceAdapter for ThunderbirdSourceAdapter {
    fn source_types(&self) -> &'static [&'static str] {
        &[PROVIDER_THUNDERBIRD]
    }

    fn preview(
        &self,
        workspace: &Path,
        _source_type: &str,
        options: &SourceOptions,
    ) -> Result<SourcePreview, AdapterError> {
        let profile_path = thunderbird_path_from_options(
            options,
            "Choose a Thunderbird profile folder, mail folder, or mbox file to inspect.",
        )?;
        let args = vec![
            OsString::from("preview"),
            OsString::from("--workspace"),
            workspace.as_os_str().to_os_string(),
            OsString::from("--path"),
            profile_path.as_os_str().to_os_string(),
        ];
        adapter_preview_from_script(
            &self.paths,
            self.paths.thunderbird_adapter_script(),
            "Thunderbird",
            args,
            workspace,
            self.preview_timeout,
        )
    }

    fn import(
        &self,
        workspace: &Path,
        _source_type: &str,
        source_id: &str,
        options: &SourceOptions,
        entries: &[String],
        output_dir: &Path,
    ) -> Result<SourceImportResult, AdapterError> {
        let profile_path = thunderbird_path_from_options(
            options,
            "Choose a Thunderbird profile folder, mail folder, or mbox file to import.",
        )?;
        let mut args = vec![
            OsString::from("import"),
            OsString::from("--workspace"),
            workspace.as_os_str().to_os_string(),
            OsString::from("--path"),
            profile_path.as_os_str().to_os_string(),
            OsString::from("--source-id"),
            OsString::from(source_id),
            OsString::from("--output-dir"),
            output_dir.as_os_str().to_os_string(),
        ];
        for entry in entries {
            if entry.trim().is_empty() {
                continue;
            }
            args.push(OsString::from("--entry"));
            args.push(OsString::from(entry));
        }
        adapter_import_from_script(
            &self.paths,
            self.paths.thunderbird_adapter_script(),
            "Thunderbird",
            args,
            workspace,
            self.import_timeout,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secret_channel_cleans_up_file_and_directory_on_drop_and_read_error() {
        let channel = SecretChannel::create("unit").expect("channel");
        let dir = channel.dir.clone();
        let path = channel.path().to_path_buf();
        assert!(path.is_file());
        assert!(dir.is_dir());
        let error = channel
            .read()
            .expect_err("empty secret file must fail parsing");
        assert_eq!(error, SourceErrorCode::MalformedOutput);
        drop(channel);
        assert!(!path.exists());
        assert!(!dir.exists());
    }
}
