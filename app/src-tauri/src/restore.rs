//! Stage 6/7 Restore workflow seam (ticket 16).
//!
//! Restore replaces unresolved Placeholders with Facts locally for the user's
//! eyes or clipboard. This module is deliberately independent of the Composer:
//! it never builds a prompt and never calls the model. Reading is restricted to
//! the trusted App boundary: the saved Draft (Safe Zone), redacted mail records
//! used only to prove which Recipient Alias actually used a mapped placeholder,
//! and the Private Zone `facts.json` / `maps/placeholder_map.json`.
//!
//! Privacy rules enforced here:
//! - Only the Private Zone restored file is ever written, and only by
//!   `save_restore`; snapshot/preview/copy perform zero filesystem writes.
//! - Candidate values are scoped to the Draft's own Recipient Alias (or, for
//!   placeholders that came from this Draft's own typed request, to that
//!   request). Values used only with another Recipient Alias are never listed.
//! - Placeholders with no candidate are marked manual-fill; copying/saving with
//!   placeholders intact is always allowed.
//! - Real values are returned only by Restore commands and are never written to
//!   Safe Zone files, drafts, `feedback/`, or logs.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::draft::Draft;

pub const RESTORED_DIR_REL: &str = "data/private/restored";
pub const FACTS_REL: &str = "data/private/facts.json";
pub const PLACEHOLDER_MAP_REL: &str = "data/private/maps/placeholder_map.json";
pub const REDACTED_EMAILS_REL: &str = "data/safe/emails_redacted.jsonl";
pub const HOLDOUT_REDACTED_REL: &str = "data/safe/holdout_redacted.jsonl";
pub const ANSWER_BANK_REL: &str = "profile/answer_bank.jsonl";
pub const DRAFTS_DIR_REL: &str = "drafts";

const MAX_DRAFT_ID_CHARS: usize = 128;

// ---------------------------------------------------------------------------
// Clipboard seam
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipboardError(pub String);

impl std::fmt::Display for ClipboardError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for ClipboardError {}

/// Testable clipboard adapter. Implementations must never include the copied
/// text (which may contain real Private Zone values) in error messages.
pub trait Clipboard {
    fn set_text(&self, text: &str) -> Result<(), ClipboardError>;

    fn label(&self) -> &'static str {
        "clipboard"
    }
}

/// Real Windows clipboard implementation backed by the Win32 clipboard API.
#[cfg(windows)]
#[derive(Default)]
pub struct WindowsClipboard;

#[cfg(windows)]
impl Clipboard for WindowsClipboard {
    fn set_text(&self, text: &str) -> Result<(), ClipboardError> {
        winclip::set_text(text)
    }

    fn label(&self) -> &'static str {
        "Windows clipboard"
    }
}

#[cfg(windows)]
mod winclip {
    use std::ffi::c_void;
    use std::ptr;
    use std::time::Duration;

    use super::ClipboardError;

    type Bool = i32;
    type Uint = u32;
    type Handle = *mut c_void;
    type Hglobal = *mut c_void;
    type Lpvoid = *mut c_void;

    const CF_UNICODETEXT: Uint = 13;
    const GMEM_MOVEABLE: Uint = 0x0002;

    #[link(name = "user32")]
    unsafe extern "system" {
        fn OpenClipboard(hwnd: Handle) -> Bool;
        fn EmptyClipboard() -> Bool;
        fn SetClipboardData(format: Uint, mem: Handle) -> Handle;
        fn CloseClipboard() -> Bool;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GlobalAlloc(flags: Uint, bytes: usize) -> Hglobal;
        fn GlobalLock(mem: Hglobal) -> Lpvoid;
        fn GlobalUnlock(mem: Hglobal) -> Bool;
        fn GlobalFree(mem: Hglobal) -> Hglobal;
    }

    pub(super) fn set_text(text: &str) -> Result<(), ClipboardError> {
        let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
        let bytes = wide.len() * std::mem::size_of::<u16>();
        let mut opened = false;
        for _ in 0..10 {
            if unsafe { OpenClipboard(ptr::null_mut()) } != 0 {
                opened = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        if !opened {
            return Err(ClipboardError(
                "Windows clipboard could not be opened. Try again.".to_string(),
            ));
        }
        let result = (|| -> Result<(), ClipboardError> {
            if unsafe { EmptyClipboard() } == 0 {
                return Err(ClipboardError(
                    "Windows clipboard could not be cleared.".to_string(),
                ));
            }
            let handle = unsafe { GlobalAlloc(GMEM_MOVEABLE, bytes) };
            if handle.is_null() {
                return Err(ClipboardError(
                    "Windows clipboard memory could not be allocated.".to_string(),
                ));
            }
            let locked = unsafe { GlobalLock(handle) };
            if locked.is_null() {
                unsafe {
                    GlobalFree(handle);
                }
                return Err(ClipboardError(
                    "Windows clipboard memory could not be locked.".to_string(),
                ));
            }
            unsafe {
                ptr::copy_nonoverlapping(wide.as_ptr(), locked as *mut u16, wide.len());
                GlobalUnlock(handle);
            }
            let stored = unsafe { SetClipboardData(CF_UNICODETEXT, handle) };
            if stored.is_null() {
                unsafe {
                    GlobalFree(handle);
                }
                return Err(ClipboardError(
                    "Windows did not accept the restored text on the clipboard.".to_string(),
                ));
            }
            Ok(())
        })();
        unsafe {
            CloseClipboard();
        }
        result
    }
}

/// Non-Windows stub so tooling on other hosts still compiles.
#[cfg(not(windows))]
#[derive(Default)]
pub struct WindowsClipboard;

#[cfg(not(windows))]
impl Clipboard for WindowsClipboard {
    fn set_text(&self, _text: &str) -> Result<(), ClipboardError> {
        Err(ClipboardError(
            "The Windows clipboard is only available on Windows.".to_string(),
        ))
    }
}

// ---------------------------------------------------------------------------
// Errors / outcomes
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RestoreErrorCode {
    WorkspaceMissing,
    InvalidDraftId,
    DraftNotFound,
    DraftInvalid,
    InvalidOption,
    InvalidSelection,
    PrivateDataInvalid,
    ClipboardFailed,
    SaveFailed,
}

impl RestoreErrorCode {
    pub fn presentation(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::WorkspaceMissing => (
                "Workspace not ready",
                "Finish Workspace setup before using Restore.",
                "Complete the Workspace setup steps, then open the Draft and try Restore again.",
            ),
            Self::InvalidDraftId => (
                "Invalid Draft id",
                "Restore could not find a valid Draft id for this request.",
                "Reopen the Draft from the saved list and try Restore again.",
            ),
            Self::DraftNotFound => (
                "Draft not found",
                "That Draft is not saved in drafts/ anymore.",
                "Reload the Draft screen and open a saved Draft before restoring.",
            ),
            Self::DraftInvalid => (
                "Draft could not be read",
                "The saved Draft file could not be parsed. Nothing was changed.",
                "Regenerate the Draft or fix drafts/<draft_id>.json, then try again.",
            ),
            Self::InvalidOption => (
                "Option not found",
                "The selected Option does not exist in this Draft.",
                "Close Restore, reopen the Draft, and choose Option 1, 2, or 3.",
            ),
            Self::InvalidSelection => (
                "That Restore choice is not available",
                "Restore only accepts values listed for this placeholder and this Recipient Alias, or leaving the placeholder intact.",
                "Pick a listed candidate for this recipient, or leave the placeholder to fill manually.",
            ),
            Self::PrivateDataInvalid => (
                "Private Restore data could not be read",
                "data/private/facts.json or data/private/maps/placeholder_map.json is not valid JSON. Nothing was changed.",
                "Fix or restore those Private Zone files, then try Restore again. The Draft itself is untouched.",
            ),
            Self::ClipboardFailed => (
                "Clipboard copy failed",
                "Windows did not accept the restored text on the clipboard.",
                "Try Copy again, or Save the restored text to the Private Zone and copy it from there.",
            ),
            Self::SaveFailed => (
                "Restored text could not be saved",
                "The restored text could not be written to data/private/restored/.",
                "Check that the Workspace folder is writable, then try Save again.",
            ),
        }
    }
}

fn failure_tuple(
    code: RestoreErrorCode,
    message: Option<String>,
) -> (RestoreErrorCode, String, String, String) {
    let (title, default_message, hint) = code.presentation();
    (
        code,
        title.to_string(),
        message.unwrap_or_else(|| default_message.to_string()),
        hint.to_string(),
    )
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "status",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum RestoreSnapshotOutcome {
    Snapshot {
        snapshot: RestoreSnapshot,
    },
    Failure {
        code: RestoreErrorCode,
        title: String,
        message: String,
        hint: String,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "status",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum RestorePreviewOutcome {
    Previewed {
        preview: RestorePreview,
    },
    Failure {
        code: RestoreErrorCode,
        title: String,
        message: String,
        hint: String,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "status",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum RestoreCopyOutcome {
    Copied {
        preview: RestorePreview,
        clipboard: String,
    },
    Failure {
        code: RestoreErrorCode,
        title: String,
        message: String,
        hint: String,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "status",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum RestoreSaveOutcome {
    Saved {
        preview: RestorePreview,
        path: String,
        saved_at: String,
    },
    Failure {
        code: RestoreErrorCode,
        title: String,
        message: String,
        hint: String,
    },
}

fn snapshot_failure_parts(
    code: RestoreErrorCode,
    message: Option<String>,
) -> RestoreSnapshotOutcome {
    let (code, title, message, hint) = failure_tuple(code, message);
    RestoreSnapshotOutcome::Failure {
        code,
        title,
        message,
        hint,
    }
}

fn preview_failure_parts(code: RestoreErrorCode, message: Option<String>) -> RestorePreviewOutcome {
    let (code, title, message, hint) = failure_tuple(code, message);
    RestorePreviewOutcome::Failure {
        code,
        title,
        message,
        hint,
    }
}

fn copy_failure_parts(code: RestoreErrorCode, message: Option<String>) -> RestoreCopyOutcome {
    let (code, title, message, hint) = failure_tuple(code, message);
    RestoreCopyOutcome::Failure {
        code,
        title,
        message,
        hint,
    }
}

fn save_failure_parts(code: RestoreErrorCode, message: Option<String>) -> RestoreSaveOutcome {
    let (code, title, message, hint) = failure_tuple(code, message);
    RestoreSaveOutcome::Failure {
        code,
        title,
        message,
        hint,
    }
}

pub fn snapshot_failure_with_message(
    code: RestoreErrorCode,
    message: String,
) -> RestoreSnapshotOutcome {
    snapshot_failure_parts(code, Some(message))
}

pub fn preview_failure_with_message(
    code: RestoreErrorCode,
    message: String,
) -> RestorePreviewOutcome {
    preview_failure_parts(code, Some(message))
}

pub fn copy_failure_with_message(code: RestoreErrorCode, message: String) -> RestoreCopyOutcome {
    copy_failure_parts(code, Some(message))
}

pub fn save_failure_with_message(code: RestoreErrorCode, message: String) -> RestoreSaveOutcome {
    save_failure_parts(code, Some(message))
}

pub fn unexpected_preview_failure() -> RestorePreviewOutcome {
    preview_failure_parts(RestoreErrorCode::WorkspaceMissing, None)
}

pub fn unexpected_copy_failure() -> RestoreCopyOutcome {
    copy_failure_parts(RestoreErrorCode::ClipboardFailed, None)
}

pub fn unexpected_save_failure() -> RestoreSaveOutcome {
    save_failure_parts(RestoreErrorCode::SaveFailed, None)
}

// ---------------------------------------------------------------------------
// Public view types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct RestoreSelection {
    pub placeholder: String,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct RestoreCandidate {
    pub value: String,
    pub kind: String,
    pub count: u32,
    pub first_used: String,
    pub last_used: String,
    /// Primary source: "draft_request", "facts", "placeholder_map", or "own_name".
    pub source: String,
    pub entry_id: Option<String>,
    pub topic: Option<String>,
    pub provenance: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct RestorePlaceholderView {
    pub placeholder: String,
    pub kind: String,
    pub candidates: Vec<RestoreCandidate>,
    pub manual_fill: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct RestoreOptionView {
    pub index: u32,
    pub variation_label: String,
    pub subject: String,
    pub body: String,
    pub placeholders: Vec<RestorePlaceholderView>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreSnapshotPaths {
    pub restored_dir: String,
    pub facts: String,
    pub placeholder_map: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreSnapshot {
    pub draft_id: String,
    pub draft_mode: String,
    pub recipient_alias: Option<String>,
    pub recipient_category: Option<String>,
    pub recipient_label: String,
    pub options: Vec<RestoreOptionView>,
    pub paths: RestoreSnapshotPaths,
    pub notes: Vec<String>,
    pub problem: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct RestorePreview {
    pub draft_id: String,
    pub option_index: u32,
    pub subject: String,
    pub body: String,
    /// Exact clipboard/save text: `Subject: ...` + blank line + restored body.
    pub text: String,
    pub applied: Vec<RestoreSelection>,
    pub remaining_placeholders: Vec<String>,
    pub manual_fill: Vec<String>,
}

// ---------------------------------------------------------------------------
// Placeholder scanning / replacement
// ---------------------------------------------------------------------------

fn is_placeholder_inner(inner: &str) -> bool {
    let mut chars = inner.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !first.is_ascii_uppercase() {
        return false;
    }
    chars.all(|ch| ch.is_ascii_uppercase() || ch.is_ascii_digit() || ch == '_')
}

/// Return placeholder token spans (`<...>` or `[...]`) in appearance order.
fn placeholder_spans(text: &str) -> Vec<(usize, usize, String)> {
    let bytes = text.as_bytes();
    let mut spans = Vec::new();
    let mut index = 0usize;
    while index < bytes.len() {
        let close = match bytes[index] {
            b'<' => b'>',
            b'[' => b']',
            _ => {
                index += 1;
                continue;
            }
        };
        let mut cursor = index + 1;
        let mut found = None;
        while cursor < bytes.len() {
            let byte = bytes[cursor];
            if byte == close {
                found = Some(cursor);
                break;
            }
            if byte == b'<'
                || byte == b'['
                || byte == b'>'
                || byte == b']'
                || byte.is_ascii_whitespace()
            {
                break;
            }
            cursor += 1;
        }
        if let Some(end) = found {
            let inner = &text[index + 1..end];
            if is_placeholder_inner(inner) {
                spans.push((index, end + 1, text[index..=end].to_string()));
                index = end + 1;
                continue;
            }
        }
        index += 1;
    }
    spans
}

pub fn extract_placeholders(text: &str) -> Vec<String> {
    let mut result: Vec<String> = Vec::new();
    for (_start, _end, token) in placeholder_spans(text) {
        if !result.iter().any(|existing| existing == &token) {
            result.push(token);
        }
    }
    result
}

fn replace_selected(text: &str, replacements: &BTreeMap<String, String>) -> String {
    if replacements.is_empty() {
        return text.to_string();
    }
    let spans = placeholder_spans(text);
    if spans.is_empty() {
        return text.to_string();
    }
    let mut output = String::with_capacity(text.len());
    let mut last = 0usize;
    for (start, end, token) in spans {
        output.push_str(&text[last..start]);
        if let Some(value) = replacements.get(&token) {
            output.push_str(value);
        } else {
            output.push_str(&token);
        }
        last = end;
    }
    output.push_str(&text[last..]);
    output
}

fn placeholder_kind_from_token(placeholder: &str) -> String {
    let inner = placeholder
        .trim_start_matches(['<', '['])
        .trim_end_matches(['>', ']']);
    if inner == "ME" {
        return "person".to_string();
    }
    inner
        .split('_')
        .next()
        .unwrap_or(inner)
        .to_ascii_lowercase()
}

fn combined_text(subject: &str, body: &str) -> String {
    let subject_trimmed = subject.trim();
    let body_trimmed = body.trim();
    if subject_trimmed.is_empty() {
        body_trimmed.to_string()
    } else if body_trimmed.is_empty() {
        format!("Subject: {subject_trimmed}")
    } else {
        format!("Subject: {subject_trimmed}\n\n{body_trimmed}")
    }
}

// ---------------------------------------------------------------------------
// Internal loading
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct RestoreFailure {
    code: RestoreErrorCode,
    message: Option<String>,
}

impl RestoreFailure {
    fn new(code: RestoreErrorCode) -> Self {
        Self {
            code,
            message: None,
        }
    }
}

type RestoreResult<T> = Result<T, RestoreFailure>;

#[derive(Debug, Clone, Default)]
struct PlaceMapValue {
    kind: String,
    reals: Vec<String>,
}

#[derive(Debug, Clone, Default)]
struct AliasUsage {
    count: u32,
    first_used: String,
    last_used: String,
    source_ids: Vec<String>,
}

struct RestoreData {
    facts: Value,
    placeholder_map: BTreeMap<String, PlaceMapValue>,
    topics: BTreeMap<String, String>,
    alias_usage: BTreeMap<String, AliasUsage>,
}

fn validate_draft_id(draft_id: &str) -> RestoreResult<String> {
    let trimmed = draft_id.trim();
    if trimmed.is_empty()
        || trimmed.chars().count() > MAX_DRAFT_ID_CHARS
        || !trimmed
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '-')
    {
        return Err(RestoreFailure::new(RestoreErrorCode::InvalidDraftId));
    }
    Ok(trimmed.to_string())
}

fn load_draft(workspace: &Path, draft_id: &str) -> RestoreResult<Draft> {
    let draft_id = validate_draft_id(draft_id)?;
    let path = workspace
        .join(DRAFTS_DIR_REL)
        .join(format!("{draft_id}.json"));
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(err) if err.kind() == ErrorKind::NotFound => {
            return Err(RestoreFailure::new(RestoreErrorCode::DraftNotFound));
        }
        Err(_) => return Err(RestoreFailure::new(RestoreErrorCode::DraftInvalid)),
    };
    let draft = serde_json::from_str::<Draft>(&text)
        .map_err(|_| RestoreFailure::new(RestoreErrorCode::DraftInvalid))?;
    if draft.id != draft_id {
        // Save filenames and preview ids are derived from the Draft id, so a
        // mismatched or path-like id inside the JSON is rejected.
        return Err(RestoreFailure::new(RestoreErrorCode::DraftInvalid));
    }
    Ok(draft)
}

fn read_json_file(path: &Path) -> RestoreResult<Option<Value>> {
    match fs::read_to_string(path) {
        Ok(text) => serde_json::from_str::<Value>(&text)
            .map(Some)
            .map_err(|_| RestoreFailure::new(RestoreErrorCode::PrivateDataInvalid)),
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(None),
        Err(_) => Err(RestoreFailure::new(RestoreErrorCode::PrivateDataInvalid)),
    }
}

fn load_facts(workspace: &Path) -> RestoreResult<Value> {
    let Some(value) = read_json_file(&workspace.join(FACTS_REL))? else {
        return Ok(Value::Null);
    };
    if !value.is_object() {
        return Err(RestoreFailure::new(RestoreErrorCode::PrivateDataInvalid));
    }
    if let Some(answer_bank) = value.get("answerBank") {
        if !answer_bank.is_object() && !answer_bank.is_null() {
            return Err(RestoreFailure::new(RestoreErrorCode::PrivateDataInvalid));
        }
    }
    Ok(value)
}

fn load_placeholder_map(workspace: &Path) -> RestoreResult<BTreeMap<String, PlaceMapValue>> {
    let Some(value) = read_json_file(&workspace.join(PLACEHOLDER_MAP_REL))? else {
        return Ok(BTreeMap::new());
    };
    let Some(root) = value.as_object() else {
        return Err(RestoreFailure::new(RestoreErrorCode::PrivateDataInvalid));
    };
    let mut result: BTreeMap<String, PlaceMapValue> = BTreeMap::new();
    let Some(placeholders) = root.get("placeholders") else {
        return Ok(result);
    };
    let Some(placeholders) = placeholders.as_object() else {
        return Err(RestoreFailure::new(RestoreErrorCode::PrivateDataInvalid));
    };
    for (token, entry) in placeholders {
        let Some(entry) = entry.as_object() else {
            continue;
        };
        let kind = entry
            .get("kind")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        let mut reals: Vec<String> = Vec::new();
        match entry.get("real") {
            Some(Value::String(text)) => {
                if !text.trim().is_empty() {
                    reals.push(text.clone());
                }
            }
            Some(Value::Array(items)) => {
                for item in items {
                    if let Some(text) = item.as_str() {
                        if !text.trim().is_empty() && !reals.iter().any(|existing| existing == text)
                        {
                            reals.push(text.to_string());
                        }
                    }
                }
            }
            _ => {}
        }
        if reals.is_empty() {
            continue;
        }
        result.insert(token.clone(), PlaceMapValue { kind, reals });
    }
    Ok(result)
}

fn load_topics(workspace: &Path) -> BTreeMap<String, String> {
    let mut topics = BTreeMap::new();
    let Ok(text) = fs::read_to_string(workspace.join(ANSWER_BANK_REL)) else {
        return topics;
    };
    for line in text.lines() {
        if line.trim().is_empty() {
            continue;
        }
        let Ok(value) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let id = value.get("id").and_then(Value::as_str).unwrap_or("").trim();
        let topic = value
            .get("topic")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        if !id.is_empty() && !topic.is_empty() {
            topics.insert(id.to_string(), topic.to_string());
        }
    }
    topics
}

fn parse_record_text(record: &Value) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for field in ["subject", "greeting", "body", "signoff", "incoming_text"] {
        if let Some(text) = record.get(field).and_then(Value::as_str) {
            if !text.is_empty() {
                parts.push(text);
            }
        }
    }
    parts.join("\n")
}

fn merge_date_min(current: &str, next: &str) -> String {
    if current.is_empty() {
        return next.to_string();
    }
    if next.is_empty() {
        return current.to_string();
    }
    if next < current {
        next.to_string()
    } else {
        current.to_string()
    }
}

fn merge_date_max(current: &str, next: &str) -> String {
    if current.is_empty() {
        return next.to_string();
    }
    if next.is_empty() {
        return current.to_string();
    }
    if next > current {
        next.to_string()
    } else {
        current.to_string()
    }
}

fn collect_alias_usage(workspace: &Path, alias: &str) -> BTreeMap<String, AliasUsage> {
    let mut usage: BTreeMap<String, AliasUsage> = BTreeMap::new();
    for relative in [REDACTED_EMAILS_REL, HOLDOUT_REDACTED_REL] {
        let Ok(text) = fs::read_to_string(workspace.join(relative)) else {
            continue;
        };
        for line in text.lines() {
            if line.trim().is_empty() {
                continue;
            }
            let Ok(record) = serde_json::from_str::<Value>(line) else {
                continue;
            };
            let record_alias = record
                .get("recipient_alias")
                .and_then(Value::as_str)
                .unwrap_or("");
            if record_alias != alias {
                continue;
            }
            let date = record
                .get("date")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            let source_id = record
                .get("source_id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            for placeholder in extract_placeholders(&parse_record_text(&record)) {
                let entry = usage.entry(placeholder).or_default();
                entry.count = entry.count.saturating_add(1);
                entry.first_used = merge_date_min(&entry.first_used, &date);
                entry.last_used = merge_date_max(&entry.last_used, &date);
                if !source_id.is_empty()
                    && !entry
                        .source_ids
                        .iter()
                        .any(|existing| existing == &source_id)
                {
                    entry.source_ids.push(source_id.clone());
                }
            }
        }
    }
    for entry in usage.values_mut() {
        entry.source_ids.sort();
    }
    usage
}

fn load_restore_data(workspace: &Path, alias: Option<&str>) -> RestoreResult<RestoreData> {
    let facts = load_facts(workspace)?;
    let placeholder_map = load_placeholder_map(workspace)?;
    let topics = load_topics(workspace);
    let alias_usage = alias
        .map(|alias| collect_alias_usage(workspace, alias))
        .unwrap_or_default();
    Ok(RestoreData {
        facts,
        placeholder_map,
        topics,
        alias_usage,
    })
}

// ---------------------------------------------------------------------------
// Candidate building
// ---------------------------------------------------------------------------

fn fact_candidates(
    facts: &Value,
    alias: Option<&str>,
    placeholder: &str,
    topics: &BTreeMap<String, String>,
) -> Vec<RestoreCandidate> {
    let Some(alias) = alias else {
        return Vec::new();
    };
    let Some(answer_bank) = facts.get("answerBank").and_then(Value::as_object) else {
        return Vec::new();
    };
    let mut entry_ids: Vec<&String> = answer_bank.keys().collect();
    entry_ids.sort();
    let mut candidates: Vec<RestoreCandidate> = Vec::new();
    for entry_id in entry_ids {
        let Some(alias_map) = answer_bank.get(entry_id).and_then(Value::as_object) else {
            continue;
        };
        let Some(entry) = alias_map.get(alias).and_then(Value::as_object) else {
            continue;
        };
        let Some(fact) = entry.get(placeholder).and_then(Value::as_object) else {
            continue;
        };
        let Some(value) = fact.get("value").and_then(Value::as_str) else {
            continue;
        };
        if value.trim().is_empty() {
            continue;
        }
        let kind = fact
            .get("kind")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        let count = fact
            .get("count")
            .and_then(Value::as_u64)
            .unwrap_or(0)
            .min(u32::MAX as u64) as u32;
        let first_used = fact
            .get("firstUsed")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let last_used = fact
            .get("lastUsed")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let topic = topics.get(entry_id).cloned();
        let entry_label = match &topic {
            Some(topic) => format!("Answer Bank {topic} ({entry_id})"),
            None => format!("Answer Bank entry {entry_id}"),
        };
        let mut provenance = if count > 0 {
            format!("{entry_label} — used {count}× with this recipient")
        } else {
            format!("{entry_label} — used with this recipient")
        };
        if !last_used.is_empty() {
            provenance.push_str(&format!(", last used {}", short_date(&last_used)));
        }
        candidates.push(RestoreCandidate {
            value: value.to_string(),
            kind,
            count,
            first_used,
            last_used,
            source: "facts".to_string(),
            entry_id: Some(entry_id.clone()),
            topic,
            provenance,
        });
    }
    candidates
}

fn short_date(value: &str) -> String {
    value.trim().chars().take(10).collect()
}

fn placeholder_map_candidates(
    token: &str,
    entry: Option<&PlaceMapValue>,
    alias: Option<&str>,
    draft_context_placeholders: &BTreeSet<String>,
    data: &RestoreData,
) -> Vec<RestoreCandidate> {
    let Some(entry) = entry else {
        return Vec::new();
    };
    let mut result: Vec<RestoreCandidate> = Vec::new();
    let kind_from_map = entry.kind.clone();

    // 1. A placeholder present in this Draft's own redacted request context
    // came from the user's typed request for this Draft and is safe to list.
    if draft_context_placeholders.contains(token) {
        for real in &entry.reals {
            result.push(RestoreCandidate {
                value: real.clone(),
                kind: kind_from_map.clone(),
                count: 1,
                first_used: String::new(),
                last_used: String::new(),
                source: "draft_request".to_string(),
                entry_id: None,
                topic: None,
                provenance: "This Draft's request context (local redaction mapping)".to_string(),
            });
        }
    }

    // 2. The user's own name placeholder is not recipient-specific.
    if token == "<ME>" {
        for real in &entry.reals {
            result.push(RestoreCandidate {
                value: real.clone(),
                kind: if kind_from_map.is_empty() {
                    "person".to_string()
                } else {
                    kind_from_map.clone()
                },
                count: 1,
                first_used: String::new(),
                last_used: String::new(),
                source: "own_name".to_string(),
                entry_id: None,
                topic: None,
                provenance: "Your own name from the Private Zone placeholder mapping".to_string(),
            });
        }
        return result;
    }

    // 3. Historical mapping usage is only eligible when this placeholder was
    // actually used in redacted mail for the same Recipient Alias.
    if let Some(alias) = alias {
        if let Some(usage) = data.alias_usage.get(token) {
            for real in &entry.reals {
                let mut provenance = format!(
                    "Placeholder mapping — used {}× with this recipient ({alias}) in redacted mail",
                    usage.count
                );
                if !usage.last_used.is_empty() {
                    provenance.push_str(&format!(", last used {}", short_date(&usage.last_used)));
                }
                if !usage.source_ids.is_empty() {
                    provenance.push_str(&format!(", source {}", usage.source_ids.join(", ")));
                }
                result.push(RestoreCandidate {
                    value: real.clone(),
                    kind: kind_from_map.clone(),
                    count: usage.count,
                    first_used: usage.first_used.clone(),
                    last_used: usage.last_used.clone(),
                    source: "placeholder_map".to_string(),
                    entry_id: None,
                    topic: None,
                    provenance,
                });
            }
        }
    }
    result
}

fn merge_candidate(existing: &mut RestoreCandidate, incoming: RestoreCandidate) {
    if incoming.count > existing.count {
        existing.count = incoming.count;
    }
    existing.first_used = merge_date_min(&existing.first_used, &incoming.first_used);
    existing.last_used = merge_date_max(&existing.last_used, &incoming.last_used);
    if existing.kind.is_empty() && !incoming.kind.is_empty() {
        existing.kind = incoming.kind.clone();
    }
    if existing.entry_id.is_none() && incoming.entry_id.is_some() {
        existing.entry_id = incoming.entry_id.clone();
        existing.topic = incoming.topic.clone();
    }
    if !existing
        .provenance
        .split(" · ")
        .any(|part| part == incoming.provenance)
    {
        existing.provenance.push_str(" · ");
        existing.provenance.push_str(&incoming.provenance);
    }
}

fn candidates_for_placeholder(
    placeholder: &str,
    draft_context_placeholders: &BTreeSet<String>,
    data: &RestoreData,
    alias: Option<&str>,
) -> Vec<RestoreCandidate> {
    let mut merged: BTreeMap<String, RestoreCandidate> = BTreeMap::new();
    let mut ordered: Vec<String> = Vec::new();

    let mut add = |candidate: RestoreCandidate| {
        if candidate.value.trim().is_empty() {
            return;
        }
        if let Some(existing) = merged.get_mut(&candidate.value) {
            merge_candidate(existing, candidate);
        } else {
            ordered.push(candidate.value.clone());
            merged.insert(candidate.value.clone(), candidate);
        }
    };

    let map_entry = data.placeholder_map.get(placeholder);
    let map_candidates = placeholder_map_candidates(
        placeholder,
        map_entry,
        alias,
        draft_context_placeholders,
        data,
    );
    // Merge order sets the primary source: this Draft's request first, then
    // same-alias Answer Bank facts, then historical mapping usage, then own name.
    for candidate in map_candidates
        .iter()
        .filter(|candidate| candidate.source == "draft_request")
    {
        add(candidate.clone());
    }
    for candidate in fact_candidates(&data.facts, alias, placeholder, &data.topics) {
        add(candidate);
    }
    for candidate in map_candidates
        .iter()
        .filter(|candidate| candidate.source != "draft_request")
    {
        add(candidate.clone());
    }

    let mut result: Vec<RestoreCandidate> = ordered
        .into_iter()
        .filter_map(|value| merged.remove(&value))
        .collect();
    result.sort_by(|left, right| {
        let rank = |candidate: &RestoreCandidate| match candidate.source.as_str() {
            "draft_request" => 0u8,
            "own_name" => 2u8,
            _ => 1u8,
        };
        rank(left)
            .cmp(&rank(right))
            .then_with(|| right.last_used.cmp(&left.last_used))
            .then_with(|| right.count.cmp(&left.count))
            .then_with(|| left.value.cmp(&right.value))
    });
    result
}

fn placeholder_kind(placeholder: &str, data: &RestoreData) -> String {
    if let Some(entry) = data.placeholder_map.get(placeholder) {
        if !entry.kind.trim().is_empty() {
            return entry.kind.clone();
        }
    }
    placeholder_kind_from_token(placeholder)
}

fn draft_context_placeholder_set(draft: &Draft) -> BTreeSet<String> {
    let mut set: BTreeSet<String> = draft
        .request
        .context_placeholders
        .iter()
        .map(|token| token.trim().to_string())
        .filter(|token| !token.is_empty())
        .collect();
    for token in extract_placeholders(&draft.request.context) {
        set.insert(token);
    }
    set
}

fn option_placeholders(option: &crate::draft::DraftOption) -> Vec<String> {
    let mut placeholders: Vec<String> = Vec::new();
    for token in extract_placeholders(&option.subject)
        .into_iter()
        .chain(extract_placeholders(&option.body))
        .chain(
            option
                .placeholders
                .iter()
                .map(|token| token.trim().to_string()),
        )
    {
        if token.is_empty() {
            continue;
        }
        if !placeholders.iter().any(|existing| existing == &token) {
            placeholders.push(token);
        }
    }
    placeholders
}

fn build_option_view(
    option: &crate::draft::DraftOption,
    context_placeholders: &BTreeSet<String>,
    data: &RestoreData,
    alias: Option<&str>,
) -> RestoreOptionView {
    let placeholders = option_placeholders(option)
        .into_iter()
        .map(|placeholder| {
            let candidates =
                candidates_for_placeholder(&placeholder, context_placeholders, data, alias);
            let manual_fill = candidates.is_empty();
            RestorePlaceholderView {
                kind: placeholder_kind(&placeholder, data),
                placeholder,
                candidates,
                manual_fill,
            }
        })
        .collect();
    RestoreOptionView {
        index: option.index,
        variation_label: option.variation_label.clone(),
        subject: option.subject.clone(),
        body: option.body.clone(),
        placeholders,
    }
}

fn alias_of(draft: &Draft) -> Option<String> {
    draft
        .request
        .recipient_alias
        .as_deref()
        .map(str::trim)
        .filter(|alias| !alias.is_empty())
        .map(str::to_string)
}

fn recipient_label(draft: &Draft) -> String {
    if let Some(alias) = alias_of(draft) {
        return alias;
    }
    if let Some(category) = draft
        .request
        .recipient_category
        .as_deref()
        .map(str::trim)
        .filter(|category| !category.is_empty())
    {
        return category.to_string();
    }
    draft.request.recipient.trim().to_string()
}

// ---------------------------------------------------------------------------
// Workflow
// ---------------------------------------------------------------------------

/// Build the Restore snapshot for a saved Draft. Read-only: never writes any
/// file and never calls the Composer.
pub fn get_restore_snapshot(workspace: &Path, draft_id: &str) -> RestoreSnapshotOutcome {
    if !workspace.is_dir() {
        return snapshot_failure_parts(RestoreErrorCode::WorkspaceMissing, None);
    }
    let draft = match load_draft(workspace, draft_id) {
        Ok(draft) => draft,
        Err(failure) => return snapshot_failure_parts(failure.code, failure.message),
    };
    let alias = alias_of(&draft);
    let data = match load_restore_data(workspace, alias.as_deref()) {
        Ok(data) => data,
        Err(failure) => return snapshot_failure_parts(failure.code, failure.message),
    };
    let context_placeholders = draft_context_placeholder_set(&draft);
    let options: Vec<RestoreOptionView> = draft
        .options
        .iter()
        .map(|option| build_option_view(option, &context_placeholders, &data, alias.as_deref()))
        .collect();

    let mut notes: Vec<String> = Vec::new();
    if alias.is_none() {
        notes.push(
            "This Draft was not saved with a specific Recipient Alias. Restore only offers values from this Draft's own request and your own name — never another recipient's values."
                .to_string(),
        );
    }
    if options.iter().all(|option| option.placeholders.is_empty()) {
        notes.push("This Draft has no unresolved Placeholders.".to_string());
    }
    let has_manual_fill = options
        .iter()
        .any(|option| option.placeholders.iter().any(|item| item.manual_fill));
    if has_manual_fill {
        notes.push(
            "Placeholders marked Manual fill have no value previously used with this recipient. Copy or save with the placeholder intact and fill it in manually."
                .to_string(),
        );
    }

    let snapshot = RestoreSnapshot {
        draft_id: draft.id.clone(),
        draft_mode: draft.mode.clone(),
        recipient_alias: alias,
        recipient_category: draft.request.recipient_category.clone(),
        recipient_label: recipient_label(&draft),
        options,
        paths: RestoreSnapshotPaths {
            restored_dir: RESTORED_DIR_REL.to_string(),
            facts: FACTS_REL.to_string(),
            placeholder_map: PLACEHOLDER_MAP_REL.to_string(),
        },
        notes,
        problem: None,
    };
    RestoreSnapshotOutcome::Snapshot { snapshot }
}

struct PreparedRestore {
    preview: RestorePreview,
}

fn resolve_preview(
    workspace: &Path,
    draft_id: &str,
    option_index: u32,
    selections: &[RestoreSelection],
) -> RestoreResult<PreparedRestore> {
    if !workspace.is_dir() {
        return Err(RestoreFailure::new(RestoreErrorCode::WorkspaceMissing));
    }
    let draft = load_draft(workspace, draft_id)?;
    let alias = alias_of(&draft);
    let data = load_restore_data(workspace, alias.as_deref())?;
    let context_placeholders = draft_context_placeholder_set(&draft);
    let Some(option) = draft
        .options
        .iter()
        .find(|option| option.index == option_index)
    else {
        return Err(RestoreFailure::new(RestoreErrorCode::InvalidOption));
    };
    let option_view = build_option_view(option, &context_placeholders, &data, alias.as_deref());
    let mut candidate_values: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut manual_fill_tokens: BTreeSet<String> = BTreeSet::new();
    for placeholder in &option_view.placeholders {
        let values: BTreeSet<String> = placeholder
            .candidates
            .iter()
            .map(|candidate| candidate.value.clone())
            .collect();
        if placeholder.manual_fill {
            manual_fill_tokens.insert(placeholder.placeholder.clone());
        }
        candidate_values.insert(placeholder.placeholder.clone(), values);
    }

    let mut replacements: BTreeMap<String, String> = BTreeMap::new();
    let mut applied: Vec<RestoreSelection> = Vec::new();
    for selection in selections {
        let placeholder = selection.placeholder.trim().to_string();
        let value = selection.value.clone();
        if value.trim().is_empty() {
            // Empty value means "leave this placeholder intact".
            continue;
        }
        let Some(allowed) = candidate_values.get(&placeholder) else {
            return Err(RestoreFailure::new(RestoreErrorCode::InvalidSelection));
        };
        if !allowed.contains(&value) {
            return Err(RestoreFailure::new(RestoreErrorCode::InvalidSelection));
        }
        if replacements.contains_key(&placeholder) {
            return Err(RestoreFailure::new(RestoreErrorCode::InvalidSelection));
        }
        replacements.insert(placeholder.clone(), value.clone());
        applied.push(RestoreSelection { placeholder, value });
    }

    let restored_subject = replace_selected(&option.subject, &replacements);
    let restored_body = replace_selected(&option.body, &replacements);
    let mut remaining_placeholders: Vec<String> = Vec::new();
    for token in extract_placeholders(&restored_subject)
        .into_iter()
        .chain(extract_placeholders(&restored_body))
    {
        if !remaining_placeholders
            .iter()
            .any(|existing| existing == &token)
        {
            remaining_placeholders.push(token);
        }
    }
    let manual_fill: Vec<String> = remaining_placeholders
        .iter()
        .filter(|token| manual_fill_tokens.contains(*token))
        .cloned()
        .collect();
    let text = combined_text(&restored_subject, &restored_body);
    let preview = RestorePreview {
        draft_id: draft.id.clone(),
        option_index: option.index,
        subject: restored_subject,
        body: restored_body,
        text,
        applied,
        remaining_placeholders,
        manual_fill,
    };
    Ok(PreparedRestore { preview })
}

/// Recompute the app-only Restore preview from the Draft's placeholders, the
/// listed same-alias candidates, and the user's choices. Pure read-only.
pub fn preview_restore(
    workspace: &Path,
    draft_id: &str,
    option_index: u32,
    selections: &[RestoreSelection],
) -> RestorePreviewOutcome {
    match resolve_preview(workspace, draft_id, option_index, selections) {
        Ok(prepared) => RestorePreviewOutcome::Previewed {
            preview: prepared.preview,
        },
        Err(failure) => preview_failure_parts(failure.code, failure.message),
    }
}

/// Copy the restored text to the clipboard adapter. Never writes files.
pub fn copy_restore(
    clipboard: &dyn Clipboard,
    workspace: &Path,
    draft_id: &str,
    option_index: u32,
    selections: &[RestoreSelection],
) -> RestoreCopyOutcome {
    let prepared = match resolve_preview(workspace, draft_id, option_index, selections) {
        Ok(prepared) => prepared,
        Err(failure) => return copy_failure_parts(failure.code, failure.message),
    };
    match clipboard.set_text(&prepared.preview.text) {
        Ok(()) => RestoreCopyOutcome::Copied {
            preview: prepared.preview,
            clipboard: clipboard.label().to_string(),
        },
        Err(_) => copy_failure_parts(RestoreErrorCode::ClipboardFailed, None),
    }
}

/// Save the restored text into the Private Zone `data/private/restored/` area.
/// This is the only Restore entry point that writes a file, and it never writes
/// to the Safe Zone, drafts/, or feedback/.
pub fn save_restore(
    workspace: &Path,
    draft_id: &str,
    option_index: u32,
    selections: &[RestoreSelection],
    now: &str,
) -> RestoreSaveOutcome {
    let prepared = match resolve_preview(workspace, draft_id, option_index, selections) {
        Ok(prepared) => prepared,
        Err(failure) => return save_failure_parts(failure.code, failure.message),
    };
    let restored_dir = workspace.join(RESTORED_DIR_REL);
    if fs::create_dir_all(&restored_dir).is_err() {
        return save_failure_parts(RestoreErrorCode::SaveFailed, None);
    }
    let file_name = format!(
        "{}_option_{}.txt",
        prepared.preview.draft_id, prepared.preview.option_index
    );
    let path = restored_dir.join(&file_name);
    let relative = format!("{RESTORED_DIR_REL}/{file_name}");
    if fs::write(&path, prepared.preview.text.as_bytes()).is_err() {
        return save_failure_parts(RestoreErrorCode::SaveFailed, None);
    }
    RestoreSaveOutcome::Saved {
        preview: prepared.preview,
        path: relative,
        saved_at: now.to_string(),
    }
}

// ---------------------------------------------------------------------------
// Unit tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placeholder_scanner_finds_angle_and_bracket_tokens_in_order() {
        let text = "Hi <PERSON_1>, quote <AMOUNT_1> due [DATE_1] via <ME> and <PERSON_1>.";
        assert_eq!(
            extract_placeholders(text),
            vec!["<PERSON_1>", "<AMOUNT_1>", "[DATE_1]", "<ME>"]
        );
        assert!(extract_placeholders("Plain text with a < b and [not a token]").is_empty());
        assert_eq!(extract_placeholders("<me>"), Vec::<String>::new());
    }

    #[test]
    fn replacement_is_single_pass_and_ignores_unselected_tokens() {
        let mut replacements = BTreeMap::new();
        replacements.insert("<PERSON_1>".to_string(), "Mona <DATE_1>".to_string());
        let text = "Hi <PERSON_1>, due <DATE_1>.";
        assert_eq!(
            replace_selected(text, &replacements),
            "Hi Mona <DATE_1>, due <DATE_1>."
        );
    }

    #[test]
    fn combined_text_includes_subject_and_body() {
        assert_eq!(
            combined_text("Hello", "Body line"),
            "Subject: Hello\n\nBody line"
        );
        assert_eq!(combined_text("", "Body line"), "Body line");
        assert_eq!(combined_text("Hello", "  "), "Subject: Hello");
    }
}
