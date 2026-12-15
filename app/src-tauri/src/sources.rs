//! Source Adapter workflow seam (ADR 0004, ticket 06).
//!
//! A Source is one mail account or export added to a Workspace. Source
//! metadata lives in the Workspace's Safe Zone at `data/safe/sources.json`
//! (ids, provider type, user label, timestamps, and import counts only — never
//! mail content). Every Source gets a stable `source_id`; converted messages
//! and import-manifest rows live in the Private Zone under
//! `data/private/eml/<source_id>/` and every manifest row carries `source_id`.
//!
//! The Outlook classic PST Adapter is isolated behind the [`SourceAdapter`]
//! trait: the production [`PstSourceAdapter`] runs the bundled Python script
//! `scripts/pst_adapter.py` (libpff-python) through the embedded interpreter.
//! Adding a future Adapter only needs to implement the trait and produce
//! `.eml` files; downstream stages stay provider-agnostic.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::pipeline::{self, PipelinePaths, RunError};

/// Relative path of the Workspace Source registry (Safe Zone metadata only).
pub const SOURCES_REL_PATH: &str = "data/safe/sources.json";
pub const PROVIDER_OUTLOOK_PST: &str = "outlook_pst";
pub const PROVIDER_GMAIL_TAKEOUT: &str = "gmail_takeout";
pub const PROVIDER_IMAP: &str = "imap";
pub const PROVIDER_THUNDERBIRD: &str = "thunderbird";
pub const PREVIEW_TIMEOUT: Duration = Duration::from_secs(120);
pub const IMPORT_TIMEOUT: Duration = Duration::from_secs(300);
pub const MAX_LABEL_CHARS: usize = 80;

const SOURCES_SCHEMA: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceProviderOption {
    pub id: String,
    pub label: String,
    pub description: String,
    pub available: bool,
    pub availability_note: Option<String>,
}

/// "Add source" provider list: Outlook enabled, the rest listed as coming later.
pub fn provider_catalog() -> Vec<SourceProviderOption> {
    let coming = Some("Coming later".to_string());
    vec![
        SourceProviderOption {
            id: PROVIDER_OUTLOOK_PST.to_string(),
            label: "Outlook (classic desktop)".to_string(),
            description: "Export Sent Items to a .pst file, then convert Sent mail to .eml files in your Private Zone.".to_string(),
            available: true,
            availability_note: None,
        },
        SourceProviderOption {
            id: PROVIDER_GMAIL_TAKEOUT.to_string(),
            label: "Gmail / Google Workspace".to_string(),
            description: "Google Takeout Sent mail (.mbox).".to_string(),
            available: false,
            availability_note: coming.clone(),
        },
        SourceProviderOption {
            id: PROVIDER_IMAP.to_string(),
            label: "IMAP (read-only)".to_string(),
            description: "Read-only IMAP Sent folder with an app password.".to_string(),
            available: false,
            availability_note: coming.clone(),
        },
        SourceProviderOption {
            id: PROVIDER_THUNDERBIRD.to_string(),
            label: "Thunderbird".to_string(),
            description: "Local Thunderbird Sent mbox file.".to_string(),
            available: false,
            availability_note: coming,
        },
    ]
}

fn source_type_label(source_type: &str) -> String {
    provider_catalog()
        .into_iter()
        .find(|provider| provider.id == source_type)
        .map(|provider| provider.label)
        .unwrap_or_else(|| "Unknown source".to_string())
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
pub struct PstFolderInfo {
    pub folder: String,
    pub total_messages: u32,
    pub from_match_messages: u32,
    pub candidate: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PstPreview {
    pub pst_file_name: String,
    pub configured_address_count: u32,
    pub folders: Vec<PstFolderInfo>,
    pub candidate_folder_count: u32,
    pub candidate_message_count: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PstImportResult {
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceErrorCode {
    PstNotFound,
    InvalidPst,
    EmptyPst,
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
    SourcesStoreCorrupt,
}

impl SourceErrorCode {
    fn parse(code: &str) -> Self {
        match code {
            "pst_not_found" => Self::PstNotFound,
            "invalid_pst" => Self::InvalidPst,
            "empty_pst" => Self::EmptyPst,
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
            "sources_store_corrupt" => Self::SourcesStoreCorrupt,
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
                "The Workspace source list (data/safe/sources.json) could not be written.",
                "Check that the Workspace folder is writable, then try again.",
            ),
            Self::SourcesStoreCorrupt => (
                "Source list could not be read",
                "The Workspace source list (data/safe/sources.json) is unreadable or has an unsupported schema.",
                "Restore data/safe/sources.json from backup or choose another Workspace.",
            ),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum PstPreviewOutcome {
    Ready {
        preview: PstPreview,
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
pub enum PstImportOutcome {
    Imported {
        result: PstImportResult,
        view: SourcesView,
    },
    Error {
        code: SourceErrorCode,
        title: String,
        message: String,
        hint: String,
    },
}

/// Adapter error before mapping to user-facing outcome text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AdapterError {
    Domain(SourceErrorCode),
    MissingBundle(String),
    Timeout { seconds: u64 },
    Malformed(String),
    Invocation(String),
}

/// Contract every mail Source Adapter implements: inspect a candidate export
/// and convert confirmed Sent folders into `.eml` files + manifest.
pub trait SourceAdapter {
    fn inspect(&self, workspace: &Path, pst_path: &Path) -> Result<PstPreview, AdapterError>;
    fn import(
        &self,
        workspace: &Path,
        pst_path: &Path,
        source_id: &str,
        folders: &[String],
    ) -> Result<PstImportResult, AdapterError>;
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
    fs::write(&path, text).map_err(|err| err.to_string())
}

fn source_view(record: &SourceRecord) -> SourceView {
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
    }
}

/// Load the provider catalog and registered Sources for the Workspace.
pub fn sources_view(workspace: &Path) -> SourcesView {
    let providers = provider_catalog();
    match load_store(workspace) {
        Ok(file) => SourcesView {
            providers,
            sources: file.sources.iter().map(source_view).collect(),
            problem: None,
        },
        Err(problem) => SourcesView {
            providers,
            sources: Vec::new(),
            problem: Some(problem),
        },
    }
}

fn provider_prefix(source_type: &str) -> &'static str {
    match source_type {
        PROVIDER_OUTLOOK_PST => "outlook",
        PROVIDER_GMAIL_TAKEOUT => "gmail",
        PROVIDER_IMAP => "imap",
        PROVIDER_THUNDERBIRD => "thunderbird",
        _ => "source",
    }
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

/// Add a Source: validates the provider and label and persists a stable
/// `source_id` in `data/safe/sources.json`. Coming-later providers are
/// rejected with a clear message; no schema change is needed for another
/// Source of the same type (ids increment per provider prefix).
pub fn add_source(workspace: &Path, now: &str, source_type: &str, label: &str) -> AddSourceOutcome {
    if !workspace.is_dir() {
        return AddSourceOutcome::Failed {
            message: "The Workspace folder was not found. Finish Workspace setup first."
                .to_string(),
        };
    }
    let providers = provider_catalog();
    let Some(provider) = providers.iter().find(|item| item.id == source_type) else {
        return AddSourceOutcome::Invalid {
            field: "type".to_string(),
            message: "Unknown source type.".to_string(),
        };
    };
    if !provider.available {
        return AddSourceOutcome::UnsupportedProvider {
            provider: provider.id.clone(),
            message: format!(
                "{} is coming later. Only Outlook (classic desktop) can be added in this version.",
                provider.label
            ),
        };
    }
    if !workspace.join("profile").join("setup_state.json").is_file() {
        return AddSourceOutcome::Failed {
            message: "This Workspace is not set up yet. Finish Workspace setup before adding a mail source."
                .to_string(),
        };
    }

    let trimmed = label.trim();
    if trimmed.is_empty() {
        return AddSourceOutcome::Invalid {
            field: "label".to_string(),
            message: "Enter a name for this source.".to_string(),
        };
    }
    if trimmed.chars().count() > MAX_LABEL_CHARS {
        return AddSourceOutcome::Invalid {
            field: "label".to_string(),
            message: format!("Source name must be {MAX_LABEL_CHARS} characters or fewer."),
        };
    }
    if trimmed.chars().any(|ch| ch.is_control()) {
        return AddSourceOutcome::Invalid {
            field: "label".to_string(),
            message: "Source name cannot contain control characters.".to_string(),
        };
    }

    let mut store = match load_store(workspace) {
        Ok(store) => store,
        Err(problem) => {
            return AddSourceOutcome::Failed { message: problem };
        }
    };
    let source_id = next_source_id(&store, provider_prefix(&provider.id));
    let record = SourceRecord {
        source_id,
        source_type: provider.id.clone(),
        label: trimmed.to_string(),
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
        source: source_view(&record),
        view: sources_view(workspace),
    }
}

fn outcome_error(
    code: SourceErrorCode,
    detail: Option<String>,
) -> (SourceErrorCode, String, String, String) {
    let (title, message, hint) = code.presentation();
    let message = match detail {
        Some(detail) if !detail.is_empty() => format!("{message} {detail}"),
        _ => message.to_string(),
    };
    (code, title.to_string(), message, hint.to_string())
}

fn adapter_error_parts(error: AdapterError) -> (SourceErrorCode, String, String, String) {
    match error {
        AdapterError::Domain(code) => outcome_error(code, None),
        AdapterError::MissingBundle(_) => outcome_error(SourceErrorCode::AdapterMissing, None),
        AdapterError::Timeout { seconds } => outcome_error(
            SourceErrorCode::Timeout,
            Some(format!("It did not finish within {seconds} seconds.")),
        ),
        AdapterError::Malformed(detail) => {
            outcome_error(SourceErrorCode::MalformedOutput, Some(detail))
        }
        AdapterError::Invocation(detail) => {
            outcome_error(SourceErrorCode::AdapterFailed, Some(detail))
        }
    }
}

/// Inspect a user-selected `.pst` and return folder candidates + counts.
/// Does not create a Source or write any files.
pub fn preview_pst(
    workspace: &Path,
    adapter: &dyn SourceAdapter,
    pst_path: &str,
) -> PstPreviewOutcome {
    let trimmed = pst_path.trim();
    if trimmed.is_empty() {
        let (code, title, message, hint) = outcome_error(
            SourceErrorCode::PstNotFound,
            Some("Choose a .pst file to inspect.".to_string()),
        );
        return PstPreviewOutcome::Error {
            code,
            title,
            message,
            hint,
        };
    }
    let path = PathBuf::from(trimmed);
    if !path.is_file() {
        let (code, title, message, hint) = outcome_error(SourceErrorCode::PstNotFound, None);
        return PstPreviewOutcome::Error {
            code,
            title,
            message,
            hint,
        };
    }
    match adapter.inspect(workspace, &path) {
        Ok(preview) => PstPreviewOutcome::Ready { preview },
        Err(error) => {
            let (code, title, message, hint) = adapter_error_parts(error);
            PstPreviewOutcome::Error {
                code,
                title,
                message,
                hint,
            }
        }
    }
}

/// Import confirmed Sent folders for a registered Outlook Source.
pub fn import_pst(
    workspace: &Path,
    adapter: &dyn SourceAdapter,
    now: &str,
    source_id: &str,
    pst_path: &str,
    folders: &[String],
) -> PstImportOutcome {
    let fail = |code: SourceErrorCode, detail: Option<String>| -> PstImportOutcome {
        let (code, title, message, hint) = outcome_error(code, detail);
        PstImportOutcome::Error {
            code,
            title,
            message,
            hint,
        }
    };

    let mut store = match load_store(workspace) {
        Ok(store) => store,
        Err(_) => return fail(SourceErrorCode::SourcesStoreCorrupt, None),
    };
    let Some(index) = store
        .sources
        .iter()
        .position(|record| record.source_id == source_id)
    else {
        return fail(SourceErrorCode::UnknownSource, None);
    };
    if store.sources[index].source_type != PROVIDER_OUTLOOK_PST {
        return fail(SourceErrorCode::UnsupportedSourceType, None);
    }
    if folders.iter().all(|folder| folder.trim().is_empty()) {
        return fail(SourceErrorCode::NoFoldersSelected, None);
    }
    let trimmed = pst_path.trim();
    if trimmed.is_empty() {
        return fail(
            SourceErrorCode::PstNotFound,
            Some("Choose a .pst file to import.".to_string()),
        );
    }
    let path = PathBuf::from(trimmed);
    if !path.is_file() {
        return fail(SourceErrorCode::PstNotFound, None);
    }

    let result = match adapter.import(workspace, &path, source_id, folders) {
        Ok(result) => result,
        Err(error) => {
            let (code, title, message, hint) = adapter_error_parts(error);
            return PstImportOutcome::Error {
                code,
                title,
                message,
                hint,
            };
        }
    };
    if result.source_id != source_id {
        return fail(SourceErrorCode::MalformedOutput, None);
    }

    let record = &mut store.sources[index];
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
        return fail(SourceErrorCode::StoreFailed, None);
    }
    PstImportOutcome::Imported {
        result,
        view: sources_view(workspace),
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

fn parse_last_json_line(stdout: &str) -> Result<serde_json::Value, AdapterError> {
    let Some(line) = stdout.lines().rev().find(|line| !line.trim().is_empty()) else {
        return Err(AdapterError::Malformed(
            "The PST Adapter returned no output.".to_string(),
        ));
    };
    serde_json::from_str(line).map_err(|_| {
        AdapterError::Malformed("The PST Adapter returned invalid output.".to_string())
    })
}

fn run_adapter_script(
    paths: &PipelinePaths,
    args: Vec<OsString>,
    workspace: &Path,
    timeout: Duration,
) -> Result<serde_json::Value, AdapterError> {
    if let Err(missing) = pipeline::verify_bundle(paths) {
        return Err(AdapterError::MissingBundle(missing.message));
    }
    let script = paths.pst_adapter_script();
    let output = pipeline::run_pipeline_script(paths, &script, &args, workspace, timeout).map_err(
        |err| match err {
            RunError::Invocation(message) => AdapterError::Invocation(message),
            RunError::Timeout { seconds } => AdapterError::Timeout { seconds },
            RunError::Malformed(message) => AdapterError::Malformed(message),
        },
    )?;
    if output.timed_out {
        return Err(AdapterError::Timeout {
            seconds: timeout.as_secs(),
        });
    }
    let parsed = parse_last_json_line(&output.stdout);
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
                    .unwrap_or_else(|| "The PST Adapter exited with an error.".to_string());
                return Err(AdapterError::Malformed(detail));
            }
            Ok(value)
        }
        Err(error) => {
            if output.exit_code != Some(0) {
                if let Some(line) = output.safe_failure_line() {
                    return Err(AdapterError::Malformed(format!(
                        "The PST Adapter stopped ({line})."
                    )));
                }
                return Err(AdapterError::Malformed(
                    "The PST Adapter stopped without returning a result.".to_string(),
                ));
            }
            Err(error)
        }
    }
}

/// Production Outlook PST Adapter backed by the bundled Python pipeline.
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
    fn inspect(&self, workspace: &Path, pst_path: &Path) -> Result<PstPreview, AdapterError> {
        let args = vec![
            OsString::from("preview"),
            OsString::from("--workspace"),
            workspace.as_os_str().to_os_string(),
            OsString::from("--pst"),
            pst_path.as_os_str().to_os_string(),
        ];
        let value = run_adapter_script(&self.paths, args, workspace, self.preview_timeout)?;
        let raw: RawPreview = serde_json::from_value(value).map_err(|_| {
            AdapterError::Malformed("The PST Adapter preview could not be parsed.".to_string())
        })?;
        if raw.status != "ok" {
            return Err(AdapterError::Domain(SourceErrorCode::MalformedOutput));
        }
        Ok(PstPreview {
            pst_file_name: raw.pst_file_name,
            configured_address_count: raw.configured_address_count,
            folders: raw.folders,
            candidate_folder_count: raw.candidate_folder_count,
            candidate_message_count: raw.candidate_message_count,
        })
    }

    fn import(
        &self,
        workspace: &Path,
        pst_path: &Path,
        source_id: &str,
        folders: &[String],
    ) -> Result<PstImportResult, AdapterError> {
        let mut args = vec![
            OsString::from("import"),
            OsString::from("--workspace"),
            workspace.as_os_str().to_os_string(),
            OsString::from("--pst"),
            pst_path.as_os_str().to_os_string(),
            OsString::from("--source-id"),
            OsString::from(source_id),
        ];
        for folder in folders {
            args.push(OsString::from("--folder"));
            args.push(OsString::from(folder));
        }
        let value = run_adapter_script(&self.paths, args, workspace, self.import_timeout)?;
        let raw: RawImportResult = serde_json::from_value(value).map_err(|_| {
            AdapterError::Malformed(
                "The PST Adapter import result could not be parsed.".to_string(),
            )
        })?;
        if raw.status != "ok" {
            return Err(AdapterError::Domain(SourceErrorCode::MalformedOutput));
        }
        Ok(PstImportResult {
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
}
