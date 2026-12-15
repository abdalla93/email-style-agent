//! Stage 3 hybrid index + retrieval + embedding approval workflow seam (ticket 09).
//!
//! The App is the trusted boundary: only Safe Zone redacted text (in
//! `data/safe/`) is indexed and returned. Embedding models are downloaded only
//! after an explicit user approval that shows name, size, license, and
//! checksum; refusal is recorded and leaves the app usable with a keyword-only
//! index. Model files live in a cache outside the repo/Workspace. Workflow
//! functions are headless-testable against temporary Workspaces with the real
//! embedded interpreter in fake-embedder mode; Tauri commands are thin wrappers.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::pipeline::{self, PipelinePaths, RunError, ScriptRunOutput, VENDOR_HINT};

pub const INDEX_REL: &str = "data/safe/index.sqlite";
pub const INDEX_META_REL: &str = "data/safe/stats/index_meta.json";
pub const EMBEDDINGS_CHOICE_REL: &str = "profile/embeddings.json";
pub const MODEL_CACHE_ENV: &str = "EMAIL_STYLE_AGENT_MODEL_CACHE";
pub const EMBED_MODEL_TIMEOUT: Duration = Duration::from_secs(900);
pub const BUILD_INDEX_TIMEOUT: Duration = Duration::from_secs(600);
pub const RETRIEVE_TIMEOUT: Duration = Duration::from_secs(120);
pub const CATALOG_JSON: &str = include_str!("../../../pipeline/embedding_models.json");

// ---------------------------------------------------------------------------
// Catalog + snapshot types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EmbeddingFileInfo {
    pub path: String,
    pub size: u64,
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EmbeddingModelInfo {
    pub key: String,
    pub id: String,
    pub name: String,
    pub display_name: String,
    pub fastembed_name: String,
    pub dimensions: u32,
    pub license: String,
    pub license_note: String,
    pub size_bytes: u64,
    pub download_size_bytes: u64,
    pub checksum_sha256: String,
    pub repo: String,
    pub revision: String,
    pub model_file: String,
    #[serde(default)]
    pub query_prefix: String,
    #[serde(default)]
    pub passage_prefix: String,
    pub source_url: String,
    #[serde(default)]
    pub files: Vec<EmbeddingFileInfo>,
}

#[derive(Debug, Clone, Deserialize)]
struct RawCatalog {
    #[allow(dead_code)]
    schema: u32,
    primary: EmbeddingModelInfo,
    fallback: EmbeddingModelInfo,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IndexModelsView {
    pub primary: EmbeddingModelInfo,
    pub fallback: EmbeddingModelInfo,
}

fn model_catalog() -> RawCatalog {
    serde_json::from_str::<RawCatalog>(CATALOG_JSON).expect("embedded embedding model catalog")
}

fn find_spec<'a>(catalog: &'a RawCatalog, model_id: &str) -> Option<&'a EmbeddingModelInfo> {
    if catalog.primary.id == model_id {
        Some(&catalog.primary)
    } else if catalog.fallback.id == model_id {
        Some(&catalog.fallback)
    } else {
        None
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EmbeddingChoice {
    Undecided,
    Approved,
    Refused,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EmbeddingApprovalView {
    pub choice: EmbeddingChoice,
    pub decided_at: Option<String>,
    pub selected_model_id: Option<String>,
    pub selected_model_name: Option<String>,
    pub selected_model_key: Option<String>,
    pub fallback_used: bool,
    pub status: Option<String>,
    pub error_code: Option<String>,
    pub model_ready: bool,
    pub cache_dir: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct IndexStateView {
    pub exists: bool,
    pub path: String,
    pub built_at: Option<String>,
    pub total_emails: u32,
    pub learning_emails: u32,
    pub holdout_emails: u32,
    pub embedding_rows: u32,
    pub keyword_only: bool,
    pub embedder_model_id: Option<String>,
    pub embedder_model_name: Option<String>,
    pub dimensions: u32,
    pub problem: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IndexSnapshot {
    pub models: IndexModelsView,
    pub approval: EmbeddingApprovalView,
    pub cache_dir: String,
    pub index: IndexStateView,
    pub workspace_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct EmbeddingChoiceFile {
    #[serde(default)]
    schema: u32,
    #[serde(default)]
    choice: String,
    #[serde(default)]
    decided_at: String,
    #[serde(default)]
    selected_model_id: Option<String>,
    #[serde(default)]
    model_name: Option<String>,
    #[serde(default)]
    fallback_used: bool,
    #[serde(default)]
    status: String,
    #[serde(default)]
    cache_dir: Option<String>,
    #[serde(default)]
    error_code: Option<String>,
    #[serde(default)]
    primary_error_code: Option<String>,
}

// ---------------------------------------------------------------------------
// Errors + outcomes
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IndexErrorCode {
    MissingBundle,
    WorkspaceMissing,
    NoEmails,
    InvalidModel,
    ModelNotDownloaded,
    ModelPrepareFailed,
    EmbeddingFailed,
    IndexMissing,
    IndexCorrupt,
    InvalidLanguage,
    InvalidQuery,
    CacheDirInvalid,
    Timeout,
    MalformedOutput,
    InvocationFailed,
    StoreFailed,
}

impl IndexErrorCode {
    fn parse(code: &str) -> Self {
        match code {
            "workspace_missing" => Self::WorkspaceMissing,
            "no_emails" => Self::NoEmails,
            "invalid_model" => Self::InvalidModel,
            "model_not_downloaded" => Self::ModelNotDownloaded,
            "model_prepare_failed" => Self::ModelPrepareFailed,
            "embedding_failed" | "invalid_embedder" => Self::EmbeddingFailed,
            "index_missing" => Self::IndexMissing,
            "index_corrupt" => Self::IndexCorrupt,
            "invalid_language" => Self::InvalidLanguage,
            "invalid_k" | "invalid_budget" | "invalid_half_life" | "invalid_rrf_k" => {
                Self::InvalidQuery
            }
            "write_failed" => Self::StoreFailed,
            "timeout" => Self::Timeout,
            "malformed_output" => Self::MalformedOutput,
            "missing_bundle" => Self::MissingBundle,
            "download_failed" | "checksum_mismatch" | "model_load_failed" => {
                Self::ModelPrepareFailed
            }
            _ => Self::InvocationFailed,
        }
    }

    pub fn presentation(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::MissingBundle => (
                "Bundled Python pipeline is missing",
                "The bundled Python interpreter, required wheels, or pipeline scripts are missing, so the hybrid index cannot run.",
                VENDOR_HINT,
            ),
            Self::WorkspaceMissing => (
                "Workspace not ready",
                "Finish Workspace setup before using the hybrid index.",
                "Complete the Workspace setup steps, then open Index again.",
            ),
            Self::NoEmails => (
                "No redacted Safe Zone emails found",
                "There are no redacted emails in data/safe yet, so there is nothing to index.",
                "Run the pilot and approve Checkpoint 1 to create the Safe Zone redacted datasets first.",
            ),
            Self::InvalidModel => (
                "Unknown embedding model",
                "The selected embedding model is not in the model catalog.",
                "Approve the embedding model download on the Index screen again.",
            ),
            Self::ModelNotDownloaded => (
                "Embedding model is not downloaded",
                "The selected embedding model is missing from the model cache. Building the index never downloads models.",
                "Approve the embedding model download on the Index screen, wait for it to finish, then build the index again. Refusing embeddings still allows a keyword-only index.",
            ),
            Self::ModelPrepareFailed => (
                "Embedding model download failed",
                "The embedding model could not be downloaded or loaded, so embeddings were not enabled.",
                "Check the network connection and model cache folder, then approve the download again. A keyword-only index still works without embeddings.",
            ),
            Self::EmbeddingFailed => (
                "Index embeddings failed",
                "The index builder could not compute embeddings. No raw mail was displayed.",
                "Check the model cache and try building the index again. A keyword-only index still works without embeddings.",
            ),
            Self::IndexMissing => (
                "No index built yet",
                "Build the hybrid index before running a retrieval test.",
                "Choose Build index on the Index screen, then run the retrieval test again.",
            ),
            Self::IndexCorrupt => (
                "Index could not be read",
                "The SQLite index could not be read. No raw mail was displayed.",
                "Build the index again from the Index screen.",
            ),
            Self::InvalidLanguage => (
                "Unsupported language filter",
                "Choose English (en), Arabic (ar), or Mixed (mixed) before retrieving.",
                "Pick a supported language in the retrieval test filters.",
            ),
            Self::InvalidQuery => (
                "Invalid retrieval request",
                "Check the retrieval filters: k must be between 1 and 100 and the token budget must be positive.",
                "Adjust the retrieval test filters and try again.",
            ),
            Self::CacheDirInvalid => (
                "Model cache folder is not allowed",
                "The model cache must be a folder outside the Workspace and the repository.",
                "Set EMAIL_STYLE_AGENT_MODEL_CACHE to a cache folder outside the repo, for example H:\\work\\email-target\\model-cache.",
            ),
            Self::Timeout => (
                "Index step timed out",
                "The pipeline script did not finish in time.",
                "Try again. For very large exports, check that the pipeline is healthy in Diagnostics.",
            ),
            Self::MalformedOutput => (
                "Unexpected pipeline output",
                "The pipeline script returned output that could not be read. No raw mail was displayed.",
                "Run Diagnostics to verify the bundled pipeline, then try again.",
            ),
            Self::InvocationFailed => (
                "Index step could not run",
                "The pipeline stopped before returning a usable result.",
                "Open Diagnostics to verify the bundled Python pipeline, then try again.",
            ),
            Self::StoreFailed => (
                "Embedding choice could not be saved",
                "The embedding approval record could not be written to profile/embeddings.json.",
                "Check that the Workspace folder is writable, then try again.",
            ),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "status",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum EmbeddingDecisionOutcome {
    Approved {
        snapshot: IndexSnapshot,
    },
    Refused {
        snapshot: IndexSnapshot,
    },
    Failure {
        code: IndexErrorCode,
        title: String,
        message: String,
        hint: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IndexEmbedderInfo {
    pub model_id: String,
    pub model_name: String,
    pub dimensions: u32,
    pub keyword_only: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IndexBuildReport {
    pub schema: u32,
    pub index: String,
    pub index_meta: String,
    pub built_at: String,
    pub total_emails: u32,
    pub learning_emails: u32,
    pub holdout_emails: u32,
    pub fts_rows: u32,
    pub embedding_rows: u32,
    #[serde(default)]
    pub skipped: u32,
    #[serde(default)]
    pub language_counts: std::collections::BTreeMap<String, u32>,
    #[serde(default)]
    pub source_counts: std::collections::BTreeMap<String, u32>,
    pub embedder: IndexEmbedderInfo,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "status",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum BuildIndexOutcome {
    Built {
        result: IndexBuildReport,
        snapshot: IndexSnapshot,
    },
    Failure {
        code: IndexErrorCode,
        title: String,
        message: String,
        hint: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RetrieveRequest {
    pub lang: String,
    #[serde(default)]
    pub query: String,
    #[serde(rename = "type", default)]
    pub email_type: Option<String>,
    #[serde(default)]
    pub recipient: Option<String>,
    #[serde(default)]
    pub k: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RetrieveFilters {
    pub lang: String,
    #[serde(rename = "type")]
    pub email_type: Option<String>,
    pub recipient: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RetrieveCounts {
    pub candidates: u32,
    pub bm25: u32,
    pub vector: u32,
    pub selected: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RetrievedExemplar {
    pub id: String,
    pub lang: String,
    #[serde(rename = "type")]
    pub email_type: Option<String>,
    pub recipient_category: Option<String>,
    pub recipient_alias: Option<String>,
    pub tone: Option<String>,
    pub date: Option<String>,
    pub source: String,
    pub weight: f64,
    pub thread_id: Option<String>,
    pub source_id: Option<String>,
    pub is_holdout: bool,
    pub bm25_rank: Option<u32>,
    pub vector_rank: Option<u32>,
    pub rrf_score: f64,
    pub recency_weight: f64,
    pub source_weight: f64,
    pub final_score: f64,
    pub subject: String,
    pub greeting: String,
    pub body: String,
    pub signoff: String,
    pub wrapped: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RetrieveResult {
    pub query: String,
    pub filters: RetrieveFilters,
    pub k: u32,
    pub exclude_holdout: bool,
    pub rrf_k: u32,
    pub token_budget: u32,
    pub half_life_days: f64,
    pub vector_used: bool,
    pub embedder: IndexEmbedderInfo,
    pub counts: RetrieveCounts,
    pub results: Vec<RetrievedExemplar>,
    pub context: String,
    pub estimated_tokens: u32,
    #[serde(default)]
    pub vector_skipped: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "status",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum RetrieveOutcome {
    Ok {
        result: RetrieveResult,
    },
    Failure {
        code: IndexErrorCode,
        title: String,
        message: String,
        hint: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IndexProgress {
    pub stage: String,
    #[serde(default)]
    pub done: Option<u32>,
    #[serde(default)]
    pub total: Option<u32>,
    #[serde(default)]
    pub done_bytes: Option<u64>,
    #[serde(default)]
    pub total_bytes: Option<u64>,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub file: Option<String>,
    #[serde(default)]
    pub file_index: Option<u32>,
    #[serde(default)]
    pub file_count: Option<u32>,
    #[serde(default)]
    pub holdout: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EmbedderMode {
    Real,
    Fake,
}

pub fn embedding_failure_with_message(
    code: IndexErrorCode,
    message: String,
) -> EmbeddingDecisionOutcome {
    let (title, _default_message, hint) = code.presentation();
    EmbeddingDecisionOutcome::Failure {
        code,
        title: title.to_string(),
        message,
        hint: hint.to_string(),
    }
}

pub fn embedding_failure(code: IndexErrorCode) -> EmbeddingDecisionOutcome {
    let (title, message, hint) = code.presentation();
    EmbeddingDecisionOutcome::Failure {
        code,
        title: title.to_string(),
        message: message.to_string(),
        hint: hint.to_string(),
    }
}

pub fn build_failure_with_message(
    code: IndexErrorCode,
    message: String,
) -> BuildIndexOutcome {
    let (title, _default_message, hint) = code.presentation();
    BuildIndexOutcome::Failure {
        code,
        title: title.to_string(),
        message,
        hint: hint.to_string(),
    }
}

pub fn build_failure(code: IndexErrorCode) -> BuildIndexOutcome {
    let (title, message, hint) = code.presentation();
    BuildIndexOutcome::Failure {
        code,
        title: title.to_string(),
        message: message.to_string(),
        hint: hint.to_string(),
    }
}

pub fn retrieve_failure_with_message(
    code: IndexErrorCode,
    message: String,
) -> RetrieveOutcome {
    let (title, _default_message, hint) = code.presentation();
    RetrieveOutcome::Failure {
        code,
        title: title.to_string(),
        message,
        hint: hint.to_string(),
    }
}

pub fn retrieve_failure(code: IndexErrorCode) -> RetrieveOutcome {
    let (title, message, hint) = code.presentation();
    RetrieveOutcome::Failure {
        code,
        title: title.to_string(),
        message: message.to_string(),
        hint: hint.to_string(),
    }
}

// ---------------------------------------------------------------------------
// Cache dir + approval state
// ---------------------------------------------------------------------------

pub fn resolve_model_cache_dir(explicit: Option<&Path>, fallback_base: &Path) -> PathBuf {
    if let Some(path) = explicit {
        return path.to_path_buf();
    }
    if let Ok(value) = std::env::var(MODEL_CACHE_ENV) {
        let trimmed = value.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    fallback_base.join("model-cache")
}

fn normalized_path_text(path: &Path) -> String {
    let mut text = path.to_string_lossy().replace('/', "\\");
    while text.len() > 3 && text.ends_with('\\') {
        text.pop();
    }
    text.to_lowercase()
}

fn path_is_inside(candidate: &Path, parent: &Path) -> bool {
    let child = normalized_path_text(candidate);
    let base = normalized_path_text(parent);
    child == base || child.starts_with(&format!("{base}\\"))
}

pub fn validate_cache_dir(
    cache_dir: &Path,
    workspace: &Path,
    pipeline_root: &Path,
) -> Result<(), IndexErrorCode> {
    if !cache_dir.is_absolute() {
        return Err(IndexErrorCode::CacheDirInvalid);
    }
    if path_is_inside(cache_dir, workspace) || path_is_inside(cache_dir, pipeline_root) {
        return Err(IndexErrorCode::CacheDirInvalid);
    }
    if let Some(parent) = pipeline_root.parent() {
        if path_is_inside(cache_dir, parent) {
            return Err(IndexErrorCode::CacheDirInvalid);
        }
    }
    Ok(())
}

fn read_choice_file(workspace: &Path) -> Option<EmbeddingChoiceFile> {
    let text = fs::read_to_string(workspace.join(EMBEDDINGS_CHOICE_REL)).ok()?;
    serde_json::from_str::<EmbeddingChoiceFile>(&text).ok()
}

fn write_choice_file(workspace: &Path, record: &EmbeddingChoiceFile) -> Result<(), ()> {
    let path = workspace.join(EMBEDDINGS_CHOICE_REL);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|_| ())?;
    }
    let text = serde_json::to_string_pretty(record).map_err(|_| ())?;
    fs::write(&path, format!("{text}\n")).map_err(|_| ())
}

fn cached_model_ready(spec: &EmbeddingModelInfo, cache_dir: &Path) -> bool {
    let root = cache_dir.join("models").join(&spec.id);
    let Ok(text) = fs::read_to_string(root.join(".ready.json")) else {
        return false;
    };
    let Ok(marker) = serde_json::from_str::<serde_json::Value>(&text) else {
        return false;
    };
    if marker.get("id").and_then(|value| value.as_str()) != Some(spec.id.as_str()) {
        return false;
    }
    if marker.get("checksumSha256").and_then(|value| value.as_str())
        != Some(spec.checksum_sha256.as_str())
    {
        return false;
    }
    spec.files.iter().all(|file| {
        fs::metadata(root.join(&file.path))
            .map(|meta| meta.is_file() && meta.len() == file.size)
            .unwrap_or(false)
    })
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct RawIndexMetaFile {
    #[serde(default)]
    built_at: Option<String>,
    #[serde(default)]
    total_emails: u32,
    #[serde(default)]
    learning_emails: u32,
    #[serde(default)]
    holdout_emails: u32,
    #[serde(default)]
    embedding_rows: u32,
    #[serde(default)]
    embedder: Option<IndexEmbedderInfo>,
}

fn read_index_state(workspace: &Path) -> IndexStateView {
    let index_path = workspace.join(INDEX_REL);
    let exists = index_path.is_file();
    let mut state = IndexStateView {
        exists,
        path: INDEX_REL.to_string(),
        ..IndexStateView::default()
    };
    if !exists {
        return state;
    }
    let meta_path = workspace.join(INDEX_META_REL);
    match fs::read_to_string(&meta_path) {
        Ok(text) => match serde_json::from_str::<RawIndexMetaFile>(&text) {
            Ok(meta) => {
                state.built_at = meta.built_at;
                state.total_emails = meta.total_emails;
                state.learning_emails = meta.learning_emails;
                state.holdout_emails = meta.holdout_emails;
                state.embedding_rows = meta.embedding_rows;
                if let Some(embedder) = meta.embedder {
                    state.keyword_only = embedder.keyword_only;
                    state.dimensions = embedder.dimensions;
                    state.embedder_model_id = Some(embedder.model_id);
                    state.embedder_model_name = Some(embedder.model_name);
                }
            }
            Err(_) => {
                state.problem = Some(
                    "The index metadata file could not be read. Build the index again.".to_string(),
                );
            }
        },
        Err(_) => {
            state.problem = Some(
                "The index metadata file is missing. Build the index again.".to_string(),
            );
        }
    }
    state
}

/// Read the Index screen snapshot (model catalog, approval state, cache
/// readiness, and built index state). Never downloads anything.
pub fn get_index_snapshot(workspace: &Path, cache_dir: &Path) -> IndexSnapshot {
    let catalog = model_catalog();
    let record = read_choice_file(workspace);
    let (choice, decided_at, selected_model_id, selected_model_name, fallback_used, status, error_code) =
        match record {
            Some(record) => {
                let choice = match record.choice.as_str() {
                    "approved" => EmbeddingChoice::Approved,
                    "refused" => EmbeddingChoice::Refused,
                    _ => EmbeddingChoice::Undecided,
                };
                (
                    choice,
                    if record.decided_at.is_empty() {
                        None
                    } else {
                        Some(record.decided_at)
                    },
                    record.selected_model_id,
                    record.model_name,
                    record.fallback_used,
                    if record.status.is_empty() {
                        None
                    } else {
                        Some(record.status)
                    },
                    record.error_code,
                )
            }
            None => (
                EmbeddingChoice::Undecided,
                None,
                None,
                None,
                false,
                None,
                None,
            ),
        };
    let spec = selected_model_id
        .as_deref()
        .and_then(|id| find_spec(&catalog, id));
    let selected_key = spec.map(|item| item.key.clone());
    let resolved_name = selected_model_name.or_else(|| spec.map(|item| item.name.clone()));
    let model_ready = choice == EmbeddingChoice::Approved
        && spec
            .map(|item| cached_model_ready(item, cache_dir))
            .unwrap_or(false);
    let approval = EmbeddingApprovalView {
        choice,
        decided_at,
        selected_model_id,
        selected_model_name: resolved_name,
        selected_model_key: selected_key,
        fallback_used,
        status,
        error_code,
        model_ready,
        cache_dir: cache_dir.to_string_lossy().into_owned(),
    };
    IndexSnapshot {
        models: IndexModelsView {
            primary: catalog.primary,
            fallback: catalog.fallback,
        },
        approval,
        cache_dir: cache_dir.to_string_lossy().into_owned(),
        index: read_index_state(workspace),
        workspace_path: workspace.to_string_lossy().into_owned(),
    }
}

// ---------------------------------------------------------------------------
// Script helpers
// ---------------------------------------------------------------------------

fn last_json_value(stdout: &str) -> Result<serde_json::Value, String> {
    let Some(line) = stdout.lines().rev().find(|line| !line.trim().is_empty()) else {
        return Err("The pipeline script returned no output.".to_string());
    };
    serde_json::from_str(line)
        .map_err(|_| "The pipeline script returned invalid output.".to_string())
}

fn run_error_outcome(_code: IndexErrorCode, error: RunError) -> (IndexErrorCode, String) {
    match error {
        RunError::Timeout { seconds } => (
            IndexErrorCode::Timeout,
            format!("The pipeline script did not finish within {seconds} seconds."),
        ),
        RunError::Invocation(_) => (IndexErrorCode::InvocationFailed, String::new()),
        RunError::Malformed(detail) => {
            if detail.is_empty() {
                (
                    IndexErrorCode::MalformedOutput,
                    "The pipeline script returned output that could not be read.".to_string(),
                )
            } else {
                (
                    IndexErrorCode::MalformedOutput,
                    format!("The pipeline script returned unexpected output ({detail})."),
                )
            }
        }
    }
}

fn safe_failure_detail(output: &ScriptRunOutput) -> String {
    match output.safe_failure_line() {
        Some(line) => format!("The pipeline script stopped ({line})."),
        None => String::new(),
    }
}

fn emit_progress_line<F: FnMut(IndexProgress)>(
    progress: &mut F,
    line: &str,
) {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(line) else {
        return;
    };
    if value.get("status").and_then(|item| item.as_str()) != Some("progress") {
        return;
    }
    if let Ok(parsed) = serde_json::from_value::<IndexProgress>(value) {
        progress(parsed);
    }
}

// ---------------------------------------------------------------------------
// Workflow: approval / refusal
// ---------------------------------------------------------------------------

pub fn refuse_embedding_model(
    workspace: &Path,
    cache_dir: &Path,
    now: &str,
) -> EmbeddingDecisionOutcome {
    if !workspace.is_dir() {
        return embedding_failure(IndexErrorCode::WorkspaceMissing);
    }
    let record = EmbeddingChoiceFile {
        schema: 1,
        choice: "refused".to_string(),
        decided_at: now.to_string(),
        selected_model_id: None,
        model_name: None,
        fallback_used: false,
        status: "refused".to_string(),
        cache_dir: Some(cache_dir.to_string_lossy().into_owned()),
        error_code: None,
        primary_error_code: None,
    };
    if write_choice_file(workspace, &record).is_err() {
        return embedding_failure(IndexErrorCode::StoreFailed);
    }
    EmbeddingDecisionOutcome::Refused {
        snapshot: get_index_snapshot(workspace, cache_dir),
    }
}

pub fn approve_embedding_model<F: FnMut(IndexProgress) + Send>(
    paths: &PipelinePaths,
    workspace: &Path,
    cache_dir: &Path,
    now: &str,
    mut progress: F,
) -> EmbeddingDecisionOutcome {
    if let Err(missing) = pipeline::verify_bundle(paths) {
        return embedding_failure_with_message(IndexErrorCode::MissingBundle, missing.message);
    }
    if !workspace.is_dir() {
        return embedding_failure(IndexErrorCode::WorkspaceMissing);
    }
    if let Err(code) = validate_cache_dir(cache_dir, workspace, paths.root()) {
        return embedding_failure(code);
    }

    let mut record = EmbeddingChoiceFile {
        schema: 1,
        choice: "approved".to_string(),
        decided_at: now.to_string(),
        selected_model_id: None,
        model_name: None,
        fallback_used: false,
        status: "preparing".to_string(),
        cache_dir: Some(cache_dir.to_string_lossy().into_owned()),
        error_code: None,
        primary_error_code: None,
    };
    if write_choice_file(workspace, &record).is_err() {
        return embedding_failure(IndexErrorCode::StoreFailed);
    }

    let args: Vec<OsString> = vec![
        OsString::from("prepare"),
        OsString::from("--cache-dir"),
        cache_dir.as_os_str().to_os_string(),
        OsString::from("--progress"),
    ];
    let script = paths.embedding_models_script();
    let mut on_line = |line: &str| emit_progress_line(&mut progress, line);
    let output = match pipeline::run_pipeline_script_streaming(
        paths,
        &script,
        &args,
        workspace,
        EMBED_MODEL_TIMEOUT,
        &mut on_line,
    ) {
        Ok(output) => output,
        Err(error) => {
            let (code, _detail) = run_error_outcome(IndexErrorCode::InvocationFailed, error);
            record.status = "prepare_failed".to_string();
            record.error_code = Some(code_to_text(code).to_string());
            let _ = write_choice_file(workspace, &record);
            return embedding_failure(code);
        }
    };

    if output.timed_out {
        record.status = "prepare_failed".to_string();
        record.error_code = Some("timeout".to_string());
        let _ = write_choice_file(workspace, &record);
        return embedding_failure_with_message(
            IndexErrorCode::Timeout,
            format!(
                "The embedding model step did not finish within {} seconds.",
                EMBED_MODEL_TIMEOUT.as_secs()
            ),
        );
    }

    let parsed = last_json_value(&output.stdout);
    let value = match parsed {
        Ok(value) => value,
        Err(message) => {
            let detail = safe_failure_detail(&output);
            let text = if detail.is_empty() { message } else { detail };
            record.status = "prepare_failed".to_string();
            record.error_code = Some("invocation_failed".to_string());
            let _ = write_choice_file(workspace, &record);
            return embedding_failure_with_message(IndexErrorCode::InvocationFailed, text);
        }
    };
    let status_text = value
        .get("status")
        .and_then(|item| item.as_str())
        .unwrap_or("");
    if output.exit_code != Some(0) || status_text != "ok" {
        let code_text = if status_text == "error" {
            value
                .get("code")
                .and_then(|item| item.as_str())
                .unwrap_or("model_prepare_failed")
        } else {
            "model_prepare_failed"
        };
        let code = IndexErrorCode::parse(code_text);
        record.status = "prepare_failed".to_string();
        record.error_code = Some(code_to_text(code).to_string());
        let _ = write_choice_file(workspace, &record);
        return embedding_failure(code);
    }

    let selected_model_id = value
        .get("selectedModelId")
        .and_then(|item| item.as_str())
        .map(str::to_string);
    let model_name = value
        .get("modelName")
        .and_then(|item| item.as_str())
        .map(str::to_string);
    let fallback_used = value
        .get("fallbackUsed")
        .and_then(|item| item.as_bool())
        .unwrap_or(false);
    let primary_error_code = value
        .get("primaryErrorCode")
        .and_then(|item| item.as_str())
        .map(str::to_string);
    let catalog = model_catalog();
    let Some(selected_id) = selected_model_id else {
        record.status = "prepare_failed".to_string();
        record.error_code = Some("model_prepare_failed".to_string());
        let _ = write_choice_file(workspace, &record);
        return embedding_failure(IndexErrorCode::ModelPrepareFailed);
    };
    if find_spec(&catalog, &selected_id).is_none() {
        record.status = "prepare_failed".to_string();
        record.error_code = Some("invalid_model".to_string());
        let _ = write_choice_file(workspace, &record);
        return embedding_failure(IndexErrorCode::InvalidModel);
    }
    record.status = "ready".to_string();
    record.selected_model_id = Some(selected_id);
    record.model_name = model_name;
    record.fallback_used = fallback_used;
    record.primary_error_code = primary_error_code;
    record.error_code = None;
    if write_choice_file(workspace, &record).is_err() {
        return embedding_failure(IndexErrorCode::StoreFailed);
    }
    EmbeddingDecisionOutcome::Approved {
        snapshot: get_index_snapshot(workspace, cache_dir),
    }
}

fn code_to_text(code: IndexErrorCode) -> &'static str {
    match code {
        IndexErrorCode::MissingBundle => "missing_bundle",
        IndexErrorCode::WorkspaceMissing => "workspace_missing",
        IndexErrorCode::NoEmails => "no_emails",
        IndexErrorCode::InvalidModel => "invalid_model",
        IndexErrorCode::ModelNotDownloaded => "model_not_downloaded",
        IndexErrorCode::ModelPrepareFailed => "model_prepare_failed",
        IndexErrorCode::EmbeddingFailed => "embedding_failed",
        IndexErrorCode::IndexMissing => "index_missing",
        IndexErrorCode::IndexCorrupt => "index_corrupt",
        IndexErrorCode::InvalidLanguage => "invalid_language",
        IndexErrorCode::InvalidQuery => "invalid_query",
        IndexErrorCode::CacheDirInvalid => "cache_dir_invalid",
        IndexErrorCode::Timeout => "timeout",
        IndexErrorCode::MalformedOutput => "malformed_output",
        IndexErrorCode::InvocationFailed => "invocation_failed",
        IndexErrorCode::StoreFailed => "store_failed",
    }
}

// ---------------------------------------------------------------------------
// Workflow: build + retrieve
// ---------------------------------------------------------------------------

pub fn build_index<F: FnMut(IndexProgress) + Send>(
    paths: &PipelinePaths,
    workspace: &Path,
    cache_dir: &Path,
    mode: EmbedderMode,
    now: &str,
    mut progress: F,
) -> BuildIndexOutcome {
    if let Err(missing) = pipeline::verify_bundle(paths) {
        return build_failure_with_message(IndexErrorCode::MissingBundle, missing.message);
    }
    if !workspace.is_dir() {
        return build_failure(IndexErrorCode::WorkspaceMissing);
    }
    if mode == EmbedderMode::Real {
        if let Err(code) = validate_cache_dir(cache_dir, workspace, paths.root()) {
            return build_failure(code);
        }
    }

    let mut args: Vec<OsString> = vec![
        OsString::from("--workspace"),
        workspace.as_os_str().to_os_string(),
        OsString::from("--now"),
        OsString::from(now),
        OsString::from("--progress"),
    ];
    match mode {
        EmbedderMode::Fake => {
            args.push(OsString::from("--embedder"));
            args.push(OsString::from("fake"));
        }
        EmbedderMode::Real => {
            let record = read_choice_file(workspace);
            let approved = record
                .as_ref()
                .map(|item| item.choice == "approved")
                .unwrap_or(false);
            if approved {
                let selected_id = record.and_then(|item| item.selected_model_id);
                let Some(selected_id) = selected_id else {
                    return build_failure_with_message(
                        IndexErrorCode::ModelNotDownloaded,
                        "No embedding model has been prepared for this Workspace. Approve and download it on the Index screen, or refuse embeddings to build a keyword-only index.".to_string(),
                    );
                };
                let catalog = model_catalog();
                let Some(spec) = find_spec(&catalog, &selected_id) else {
                    return build_failure(IndexErrorCode::InvalidModel);
                };
                if !cached_model_ready(spec, cache_dir) {
                    return build_failure(IndexErrorCode::ModelNotDownloaded);
                }
                args.push(OsString::from("--embedder"));
                args.push(OsString::from("real"));
                args.push(OsString::from("--model"));
                args.push(OsString::from(&spec.id));
                args.push(OsString::from("--cache-dir"));
                args.push(cache_dir.as_os_str().to_os_string());
            } else {
                args.push(OsString::from("--embedder"));
                args.push(OsString::from("keyword-only"));
            }
        }
    }

    let script = paths.build_index_script();
    let mut on_line = |line: &str| emit_progress_line(&mut progress, line);
    let output = match pipeline::run_pipeline_script_streaming(
        paths,
        &script,
        &args,
        workspace,
        BUILD_INDEX_TIMEOUT,
        &mut on_line,
    ) {
        Ok(output) => output,
        Err(error) => {
            let (code, detail) = run_error_outcome(IndexErrorCode::InvocationFailed, error);
            return if detail.is_empty() {
                build_failure(code)
            } else {
                build_failure_with_message(code, detail)
            };
        }
    };
    if output.timed_out {
        return build_failure_with_message(
            IndexErrorCode::Timeout,
            format!(
                "The index build did not finish within {} seconds.",
                BUILD_INDEX_TIMEOUT.as_secs()
            ),
        );
    }
    let parsed = match last_json_value(&output.stdout) {
        Ok(value) => value,
        Err(message) => {
            let detail = safe_failure_detail(&output);
            return if detail.is_empty() {
                build_failure_with_message(IndexErrorCode::MalformedOutput, message)
            } else {
                build_failure_with_message(IndexErrorCode::InvocationFailed, detail)
            };
        }
    };
    let status_text = parsed
        .get("status")
        .and_then(|item| item.as_str())
        .unwrap_or("");
    if status_text == "error" {
        let code_text = parsed
            .get("code")
            .and_then(|item| item.as_str())
            .unwrap_or("invocation_failed");
        return build_failure(IndexErrorCode::parse(code_text));
    }
    if output.exit_code != Some(0) {
        let detail = safe_failure_detail(&output);
        return if detail.is_empty() {
            build_failure(IndexErrorCode::InvocationFailed)
        } else {
            build_failure_with_message(IndexErrorCode::InvocationFailed, detail)
        };
    }
    let result: IndexBuildReport = match serde_json::from_value(parsed) {
        Ok(result) => result,
        Err(_) => {
            return build_failure_with_message(
                IndexErrorCode::MalformedOutput,
                "The index script returned an unreadable report.".to_string(),
            )
        }
    };
    BuildIndexOutcome::Built {
        result,
        snapshot: get_index_snapshot(workspace, cache_dir),
    }
}

pub fn retrieve_index(
    paths: &PipelinePaths,
    workspace: &Path,
    cache_dir: &Path,
    request: &RetrieveRequest,
    mode: EmbedderMode,
    now: Option<&str>,
) -> RetrieveOutcome {
    if let Err(missing) = pipeline::verify_bundle(paths) {
        return retrieve_failure_with_message(IndexErrorCode::MissingBundle, missing.message);
    }
    if !workspace.is_dir() {
        return retrieve_failure(IndexErrorCode::WorkspaceMissing);
    }
    let lang = request.lang.trim().to_lowercase();
    if !matches!(lang.as_str(), "en" | "ar" | "mixed") {
        return retrieve_failure(IndexErrorCode::InvalidLanguage);
    }
    let k = request.k.unwrap_or(8);
    if k == 0 || k > 100 {
        return retrieve_failure(IndexErrorCode::InvalidQuery);
    }
    let mut args: Vec<OsString> = vec![
        OsString::from("--workspace"),
        workspace.as_os_str().to_os_string(),
        OsString::from("--lang"),
        OsString::from(&lang),
        OsString::from("--query"),
        OsString::from(&request.query),
        OsString::from("--k"),
        OsString::from(k.to_string()),
    ];
    if let Some(email_type) = request
        .email_type
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        args.push(OsString::from("--type"));
        args.push(OsString::from(email_type));
    }
    if let Some(recipient) = request
        .recipient
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        args.push(OsString::from("--recipient"));
        args.push(OsString::from(recipient));
    }
    match mode {
        EmbedderMode::Fake => {
            args.push(OsString::from("--embedder"));
            args.push(OsString::from("fake"));
        }
        EmbedderMode::Real => {
            args.push(OsString::from("--embedder"));
            args.push(OsString::from("real"));
            args.push(OsString::from("--cache-dir"));
            args.push(cache_dir.as_os_str().to_os_string());
        }
    }
    if let Some(now) = now {
        args.push(OsString::from("--now"));
        args.push(OsString::from(now));
    }
    let script = paths.retrieve_script();
    let output = match pipeline::run_pipeline_script(
        paths,
        &script,
        &args,
        workspace,
        RETRIEVE_TIMEOUT,
    ) {
        Ok(output) => output,
        Err(error) => {
            let (code, detail) = run_error_outcome(IndexErrorCode::InvocationFailed, error);
            return if detail.is_empty() {
                retrieve_failure(code)
            } else {
                retrieve_failure_with_message(code, detail)
            };
        }
    };
    if output.timed_out {
        return retrieve_failure_with_message(
            IndexErrorCode::Timeout,
            format!(
                "The retrieval test did not finish within {} seconds.",
                RETRIEVE_TIMEOUT.as_secs()
            ),
        );
    }
    let parsed = match last_json_value(&output.stdout) {
        Ok(value) => value,
        Err(message) => {
            let detail = safe_failure_detail(&output);
            return if detail.is_empty() {
                retrieve_failure_with_message(IndexErrorCode::MalformedOutput, message)
            } else {
                retrieve_failure_with_message(IndexErrorCode::InvocationFailed, detail)
            };
        }
    };
    let status_text = parsed
        .get("status")
        .and_then(|item| item.as_str())
        .unwrap_or("");
    if status_text == "error" {
        let code_text = parsed
            .get("code")
            .and_then(|item| item.as_str())
            .unwrap_or("invocation_failed");
        return retrieve_failure(IndexErrorCode::parse(code_text));
    }
    if output.exit_code != Some(0) {
        let detail = safe_failure_detail(&output);
        return if detail.is_empty() {
            retrieve_failure(IndexErrorCode::InvocationFailed)
        } else {
            retrieve_failure_with_message(IndexErrorCode::InvocationFailed, detail)
        };
    }
    let result: RetrieveResult = match serde_json::from_value(parsed) {
        Ok(result) => result,
        Err(_) => {
            return retrieve_failure_with_message(
                IndexErrorCode::MalformedOutput,
                "The retrieval script returned an unreadable result.".to_string(),
            )
        }
    };
    RetrieveOutcome::Ok { result }
}
