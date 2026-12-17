//! Stage 7 reply drafting workflow seam (ticket 18).
//!
//! Starts from the redacted reply intake state saved by ticket 17
//! (`data/safe/reply/intake.json`), reuses the Draft pipeline building blocks
//! (category-weighted Variations, chosen-language Safe Zone profile loading,
//! signature template, writer-only Composer, Voice Check + Fact Check with up
//! to two fix/recheck rounds, Option persistence compatible with Restore), and
//! adds:
//!
//! - Reply language defaulting to the incoming language with an explicit
//!   override that never mixes language profiles or exemplars;
//! - the App-owned Reply prompt (App default or Workspace override);
//! - incoming-tone exemplar retrieval with the canonical email-type taxonomy;
//! - per-question Suggestion preview (reusing the ticket 15 suggestion flow);
//! - deterministic every-question coverage verification (`reply_coverage.py`)
//!   with fix/recheck up to two times and one clear unresolved line;
//! - a reply-specific `feedback/pending.json` (`mode: "reply"`) carrying only
//!   the incoming summary (type, tone, sender category), accepted Suggestions,
//!   Options/checks, and exemplar ids — never raw or redacted incoming text.
//!
//! The App is the privacy boundary: prompts only ever receive the redacted,
//! `<untrusted_email>`-wrapped preview from the intake state plus chosen
//! language Safe Zone files, redacted exemplars, and accepted Suggestions.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::answer_bank::AnswerSuggestionView;
use crate::composer::Composer;
use crate::draft::{
    self, AcceptedSuggestion, CheckContext, CheckIssue, Draft, DraftChecksSummary, DraftExemplar,
    DraftOption, DraftPaths, DraftRequestInput, DraftRequestSaved, DraftRetrieval, DraftSnapshot,
    FixLoopOutcome, OptionCheckHook, SafeZoneContextInput, TempRunDir,
};
use crate::draft_suggestions::{self, DraftSuggestionErrorCode, DraftSuggestionsOutcome};
use crate::free_model::{FreeModelErrorCode, FreeModelFailure, run_writer_composer};
use crate::index::EmbedderMode;
use crate::pipeline::{self, PipelinePaths, RunError, VENDOR_HINT};
use crate::prompts;
use crate::reply::{
    self, ReplyErrorCode, ReplyIntakeResult, ReplyOutcome, ReplyTone, ReplyTypeInfo,
};

pub const REPLY_DRAFT_MODE: &str = "reply";
pub const MAX_ACCEPTED_SUGGESTIONS: usize = 20;
pub const MAX_ANSWER_VALUE_CHARS: usize = 2000;
pub const MAX_TOPIC_CHARS: usize = 60;
pub const MAX_SELECTED_ROUNDS: u32 = draft::MAX_FIX_ROUNDS;

// ---------------------------------------------------------------------------
// Reply-specific wire types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct ReplyDraftInput {
    /// Explicit language override (`en`, `ar`, `mixed`). When absent/empty the
    /// reply uses the incoming email language from the analysis.
    #[serde(default)]
    pub language: Option<String>,
    #[serde(default)]
    pub accepted_suggestions: Vec<AcceptedSuggestion>,
}

/// Incoming summary persisted in reply `feedback/pending.json`: only type,
/// tone, and sender category — never incoming email text.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub struct ReplyIncomingSummary {
    #[serde(rename = "type")]
    pub email_type: String,
    pub tone: String,
    pub sender_category: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ReplyOptionCoverage {
    pub index: u32,
    pub passed: bool,
    pub answered: u32,
    pub total: u32,
    /// 1-based question/request indices not answered by this Option.
    pub unanswered: Vec<u32>,
    pub issues: Vec<CheckIssue>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ReplyCoverageSummary {
    pub passed: bool,
    pub total_questions: u32,
    /// Questions answered by every Option.
    pub answered_questions: u32,
    pub options: Vec<ReplyOptionCoverage>,
    pub summary: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ReplyDraftInfo {
    pub incoming_summary: ReplyIncomingSummary,
    pub reply_type: ReplyTypeInfo,
    pub incoming_language: String,
    pub effective_language: String,
    pub language_overridden: bool,
    pub coverage: ReplyCoverageSummary,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ReplyQuestionSuggestionView {
    pub index: u32,
    pub text: String,
    pub needs_fact: bool,
    pub suggestions: Vec<AnswerSuggestionView>,
    pub history_line: Option<String>,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ReplyQuestionSuggestionsView {
    pub language: String,
    pub recipient: String,
    pub questions: Vec<ReplyQuestionSuggestionView>,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReplyDraftErrorCode {
    MissingBundle,
    WorkspaceMissing,
    IntakeMissing,
    IntakeInvalid,
    InvalidRequest,
    PromptInvalid,
    ComposerUnavailable,
    ComposerNotSignedIn,
    ComposerLimit,
    ComposerKeyMissing,
    ComposerAuthFailed,
    ComposerCreditsExhausted,
    ComposerRateLimited,
    ComposerTimeout,
    ComposerNetwork,
    EmptyOutput,
    MalformedOutput,
    InvalidOptions,
    Timeout,
    InvocationFailed,
    ChecksFailed,
    StoreFailed,
}

impl ReplyDraftErrorCode {
    pub fn presentation(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::MissingBundle => (
                "Bundled Python pipeline is missing",
                "The bundled Python interpreter, required wheels, or pipeline scripts are missing, so Reply drafting cannot run.",
                VENDOR_HINT,
            ),
            Self::WorkspaceMissing => (
                "Your folder isn't ready yet",
                "Finish setting up your folder before replying to an email.",
                "Finish setting up your folder, then open Reply to an email again.",
            ),
            Self::IntakeMissing => (
                "No reply intake yet",
                "Paste or drop an incoming email and run Redact and analyze before drafting a reply.",
                "Add the incoming email on the Reply screen, then choose Draft reply.",
            ),
            Self::IntakeInvalid => (
                "Saved reply intake could not be read",
                "The redacted reply intake state in data/safe/reply/intake.json is missing fields or invalid.",
                "Run Redact and analyze on the incoming email again, then choose Draft reply.",
            ),
            Self::InvalidRequest => (
                "Reply Email details are incomplete",
                "Check the language override and accepted Suggestions, then try again.",
                "Choose the incoming language (default), English, Arabic, or Mixed and retry.",
            ),
            Self::PromptInvalid => (
                "Reply prompt could not be built",
                "The reply instruction override could not be read for this reply.",
                "Open the Prompt editor, check the Reply template variables, and reset or fix the override.",
            ),
            Self::ComposerUnavailable => (
                "Composer is unavailable",
                "The writer-only Composer could not start the OpenCode CLI, so no reply Options were written.",
                "Check that OpenCode v2.5.1 or newer is installed and on PATH, then try again.",
            ),
            Self::ComposerNotSignedIn => (
                "Not signed in to OpenCode",
                "OpenCode is installed, but it is not signed in, so the Composer could not write reply Options.",
                "Run `opencode auth login` in a terminal, then try again.",
            ),
            Self::ComposerLimit => (
                "Free usage limit reached",
                "OpenCode's free model usage limit was reached while drafting reply Options.",
                "Switch to the NVIDIA NIM fallback AI service with one click, or wait for the free limit to reset and try again.",
            ),
            Self::ComposerKeyMissing => (
                "NVIDIA NIM key not saved",
                "No NVIDIA NIM API key is stored in Windows Credential Manager yet.",
                "Paste your nvapi- key in the NVIDIA NIM AI service settings, save it, and try again.",
            ),
            Self::ComposerAuthFailed => (
                "NVIDIA NIM rejected the API key (401)",
                "The saved NVIDIA NIM key was not accepted.",
                "Replace the key in the NVIDIA NIM AI service settings, save it, and try again.",
            ),
            Self::ComposerCreditsExhausted => (
                "NVIDIA NIM credits exhausted (402)",
                "NVIDIA NIM reported that the account has no credits left.",
                "Switch to the free built-in AI service, or check your NVIDIA NIM trial credits.",
            ),
            Self::ComposerRateLimited => (
                "NVIDIA NIM rate limit reached (429)",
                "NVIDIA NIM is rate limiting requests right now.",
                "Wait a moment and try again, or switch to the free OpenCode profile.",
            ),
            Self::ComposerTimeout => (
                "NVIDIA NIM request timed out",
                "NVIDIA NIM did not respond before the request timed out.",
                "Check your internet connection and try again.",
            ),
            Self::ComposerNetwork => (
                "Could not reach NVIDIA NIM",
                "The network request to NVIDIA NIM failed before a response was received.",
                "Check your internet connection and try again, or switch back to the free built-in AI service.",
            ),
            Self::EmptyOutput => (
                "Empty Composer reply",
                "The Composer finished without returning any reply Options text.",
                "Try drafting the reply again.",
            ),
            Self::MalformedOutput => (
                "Unexpected Composer or check output",
                "The Composer reply or a pipeline check returned output that could not be read.",
                "Try again. If it keeps happening, check the Provider in Settings and run Diagnostics.",
            ),
            Self::InvalidOptions => (
                "Composer reply did not contain 3 Options",
                "The Composer reply could not be parsed into exactly three reply Options.",
                "Try drafting the reply again.",
            ),
            Self::Timeout => (
                "Reply drafting timed out",
                "A local pipeline step did not finish in time.",
                "Try again. If it keeps timing out, check Diagnostics.",
            ),
            Self::InvocationFailed => (
                "Reply drafting could not run",
                "A pipeline step stopped before returning a usable result.",
                "Open Diagnostics to verify the bundled Python pipeline, then try again.",
            ),
            Self::ChecksFailed => (
                "Voice Check, Fact Check, or Coverage Check could not run",
                "A deterministic check script stopped before returning results, so no unchecked reply Option was shown.",
                "Open Diagnostics to verify the bundled Python pipeline, then try again.",
            ),
            Self::StoreFailed => (
                "Reply Draft could not be saved",
                "The reply Draft could not be written to drafts/ or feedback/pending.json.",
                "Check that your folder is writable, then try again.",
            ),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(
    tag = "status",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum ReplyDraftOutcome {
    Generated {
        draft: Draft,
        snapshot: DraftSnapshot,
    },
    Invalid {
        field: String,
        message: String,
    },
    Failure {
        code: ReplyDraftErrorCode,
        title: String,
        message: String,
        hint: String,
        #[serde(default)]
        can_switch_to_fallback: bool,
        #[serde(default)]
        can_switch_to_free: bool,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(
    tag = "status",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum ReplyQuestionSuggestionsOutcome {
    Suggested {
        view: ReplyQuestionSuggestionsView,
    },
    Invalid {
        field: String,
        message: String,
    },
    Failure {
        code: ReplyDraftErrorCode,
        title: String,
        message: String,
        hint: String,
    },
}

fn switch_flags(code: ReplyDraftErrorCode) -> (bool, bool) {
    match code {
        ReplyDraftErrorCode::ComposerLimit => (true, false),
        ReplyDraftErrorCode::ComposerCreditsExhausted
        | ReplyDraftErrorCode::ComposerRateLimited => (false, true),
        _ => (false, false),
    }
}

pub fn failure(code: ReplyDraftErrorCode) -> ReplyDraftOutcome {
    let (title, message, hint) = code.presentation();
    let (can_switch_to_fallback, can_switch_to_free) = switch_flags(code);
    ReplyDraftOutcome::Failure {
        code,
        title: title.to_string(),
        message: message.to_string(),
        hint: hint.to_string(),
        can_switch_to_fallback,
        can_switch_to_free,
    }
}

pub fn failure_with_message(code: ReplyDraftErrorCode, message: String) -> ReplyDraftOutcome {
    let (title, _default_message, hint) = code.presentation();
    let (can_switch_to_fallback, can_switch_to_free) = switch_flags(code);
    ReplyDraftOutcome::Failure {
        code,
        title: title.to_string(),
        message,
        hint: hint.to_string(),
        can_switch_to_fallback,
        can_switch_to_free,
    }
}

pub fn unexpected_failure() -> ReplyDraftOutcome {
    failure_with_message(
        ReplyDraftErrorCode::InvocationFailed,
        "The reply drafting task did not complete.".to_string(),
    )
}

fn invalid(field: &str, message: impl Into<String>) -> ReplyDraftOutcome {
    ReplyDraftOutcome::Invalid {
        field: field.to_string(),
        message: message.into(),
    }
}

fn suggestions_failure(code: ReplyDraftErrorCode) -> ReplyQuestionSuggestionsOutcome {
    let (title, message, hint) = code.presentation();
    ReplyQuestionSuggestionsOutcome::Failure {
        code,
        title: title.to_string(),
        message: message.to_string(),
        hint: hint.to_string(),
    }
}

pub fn suggestions_failure_with_message(
    code: ReplyDraftErrorCode,
    message: String,
) -> ReplyQuestionSuggestionsOutcome {
    let (title, _default_message, hint) = code.presentation();
    ReplyQuestionSuggestionsOutcome::Failure {
        code,
        title: title.to_string(),
        message,
        hint: hint.to_string(),
    }
}

pub fn unexpected_suggestions_failure() -> ReplyQuestionSuggestionsOutcome {
    suggestions_failure_with_message(
        ReplyDraftErrorCode::InvocationFailed,
        "The reply question suggestion task did not complete.".to_string(),
    )
}

fn map_suggestion_code(code: DraftSuggestionErrorCode) -> ReplyDraftErrorCode {
    match code {
        DraftSuggestionErrorCode::MissingBundle => ReplyDraftErrorCode::MissingBundle,
        DraftSuggestionErrorCode::WorkspaceMissing => ReplyDraftErrorCode::WorkspaceMissing,
        DraftSuggestionErrorCode::InvalidRequest => ReplyDraftErrorCode::InvalidRequest,
        DraftSuggestionErrorCode::Timeout => ReplyDraftErrorCode::Timeout,
        DraftSuggestionErrorCode::MalformedOutput => ReplyDraftErrorCode::MalformedOutput,
        DraftSuggestionErrorCode::InvocationFailed => ReplyDraftErrorCode::InvocationFailed,
        DraftSuggestionErrorCode::StoreFailed => ReplyDraftErrorCode::StoreFailed,
        DraftSuggestionErrorCode::RedactionFailed
        | DraftSuggestionErrorCode::AuditHits
        | DraftSuggestionErrorCode::AnswerBankMissing => ReplyDraftErrorCode::InvocationFailed,
    }
}

fn failure_from_provider(
    code: ReplyDraftErrorCode,
    failure_info: FreeModelFailure,
) -> ReplyDraftOutcome {
    let (title, message, hint) = match failure_info.hint {
        Some(hint) => (failure_info.title, failure_info.message, hint),
        None => {
            let (title, message, hint) = code.presentation();
            (
                title.to_string(),
                if failure_info.message.trim().is_empty() {
                    message.to_string()
                } else {
                    failure_info.message
                },
                hint.to_string(),
            )
        }
    };
    ReplyDraftOutcome::Failure {
        code,
        title,
        message,
        hint,
        can_switch_to_fallback: false,
        can_switch_to_free: failure_info.can_switch_to_free,
    }
}

fn composer_failure_outcome(failure_info: FreeModelFailure) -> ReplyDraftOutcome {
    match failure_info.code {
        FreeModelErrorCode::OpencodeMissing => failure(ReplyDraftErrorCode::ComposerUnavailable),
        FreeModelErrorCode::NotSignedIn => failure(ReplyDraftErrorCode::ComposerNotSignedIn),
        FreeModelErrorCode::FreeLimit => failure(ReplyDraftErrorCode::ComposerLimit),
        FreeModelErrorCode::MissingKey | FreeModelErrorCode::CredentialStoreFailed => {
            failure_from_provider(ReplyDraftErrorCode::ComposerKeyMissing, failure_info)
        }
        FreeModelErrorCode::AuthFailed => {
            failure_from_provider(ReplyDraftErrorCode::ComposerAuthFailed, failure_info)
        }
        FreeModelErrorCode::CreditsExhausted => {
            failure_from_provider(ReplyDraftErrorCode::ComposerCreditsExhausted, failure_info)
        }
        FreeModelErrorCode::RateLimited => {
            failure_from_provider(ReplyDraftErrorCode::ComposerRateLimited, failure_info)
        }
        FreeModelErrorCode::ProviderTimeout => {
            failure_from_provider(ReplyDraftErrorCode::ComposerTimeout, failure_info)
        }
        FreeModelErrorCode::ProviderNetwork => {
            failure_from_provider(ReplyDraftErrorCode::ComposerNetwork, failure_info)
        }
        FreeModelErrorCode::HttpError => {
            failure_from_provider(ReplyDraftErrorCode::InvocationFailed, failure_info)
        }
        FreeModelErrorCode::MalformedOutput => failure(ReplyDraftErrorCode::MalformedOutput),
        FreeModelErrorCode::EmptyOutput => failure(ReplyDraftErrorCode::EmptyOutput),
        FreeModelErrorCode::InvocationFailed => failure(ReplyDraftErrorCode::InvocationFailed),
    }
}

fn call_composer(composer: &dyn Composer, prompt: &str) -> Result<String, ReplyDraftOutcome> {
    run_writer_composer(composer, prompt).map_err(composer_failure_outcome)
}

// ---------------------------------------------------------------------------
// Intake / validation helpers
// ---------------------------------------------------------------------------

fn resolve_reply_recipient(
    workspace: &Path,
    alias: Option<&str>,
    sender_category: &str,
) -> draft::ResolvedRecipient {
    let by_alias = alias.map(|value| draft::resolve_recipient(workspace, value));
    let by_category = draft::resolve_recipient(workspace, sender_category);
    let category = by_alias
        .as_ref()
        .and_then(|resolved| resolved.category.clone())
        .or_else(|| by_category.category.clone());
    let resolved_alias = alias
        .map(str::to_string)
        .or_else(|| {
            by_alias
                .as_ref()
                .and_then(|resolved| resolved.alias.clone())
        })
        .or(by_category.alias.clone());
    draft::ResolvedRecipient {
        category,
        alias: resolved_alias,
    }
}

fn load_intake(workspace: &Path) -> Result<ReplyIntakeResult, ReplyDraftOutcome> {
    match reply::load_reply_intake(workspace) {
        ReplyOutcome::Analyzed { result } => Ok(result),
        ReplyOutcome::Empty { .. } => Err(failure(ReplyDraftErrorCode::IntakeMissing)),
        ReplyOutcome::Failure { code, .. } => {
            if code == ReplyErrorCode::WorkspaceMissing {
                Err(failure(ReplyDraftErrorCode::WorkspaceMissing))
            } else {
                Err(failure(ReplyDraftErrorCode::IntakeInvalid))
            }
        }
    }
}

fn resolve_languages(
    intake: &ReplyIntakeResult,
    language_override: Option<&str>,
) -> Result<(String, String, bool), ReplyDraftOutcome> {
    let incoming = intake.analysis.language.as_str().to_string();
    match language_override
        .map(str::trim)
        .filter(|raw| !raw.is_empty())
    {
        None => Ok((incoming.clone(), incoming, false)),
        Some(raw) => {
            let lower = raw.to_lowercase();
            if !matches!(lower.as_str(), "en" | "ar" | "mixed") {
                return Err(invalid(
                    "language",
                    "Choose a reply language: English (en), Arabic (ar), or Mixed (mixed).",
                ));
            }
            let overridden = lower != incoming;
            Ok((lower, incoming, overridden))
        }
    }
}

fn language_name(language: &str) -> &'static str {
    match language {
        "en" => "English",
        "ar" => "Arabic",
        "mixed" => "Mixed",
        _ => "Unknown",
    }
}

fn placeholder_only(value: &str) -> bool {
    let placeholders = crate::restore::extract_placeholders(value);
    if placeholders.is_empty() {
        return false;
    }
    let mut remaining = value.to_string();
    for token in placeholders {
        remaining = remaining.replace(&token, " ");
    }
    remaining
        .chars()
        .all(|ch| ch.is_whitespace() || matches!(ch, ',' | '.' | ';' | ':' | '-' | '—' | '/' | '،'))
}

fn normalize_accepted(
    suggestions: &[AcceptedSuggestion],
) -> Result<Vec<AcceptedSuggestion>, ReplyDraftOutcome> {
    if suggestions.len() > MAX_ACCEPTED_SUGGESTIONS {
        return Err(invalid(
            "acceptedSuggestions",
            format!("Keep at most {MAX_ACCEPTED_SUGGESTIONS} accepted Suggestions."),
        ));
    }
    let mut normalized: Vec<AcceptedSuggestion> = Vec::new();
    for item in suggestions {
        let value = item.value.trim().to_string();
        if value.is_empty() {
            continue;
        }
        if value.chars().count() > MAX_ANSWER_VALUE_CHARS || value.contains('\0') {
            return Err(invalid(
                "acceptedSuggestions",
                "An accepted Suggestion value is invalid.",
            ));
        }
        let mut sensitivity = item
            .sensitivity
            .clone()
            .unwrap_or_default()
            .trim()
            .to_uppercase();
        if sensitivity.is_empty() {
            sensitivity = "LOW".to_string();
        }
        if !matches!(sensitivity.as_str(), "LOW" | "MASKED") {
            return Err(invalid(
                "acceptedSuggestions",
                "Accepted Suggestions must be LOW or MASKED.",
            ));
        }
        let source = item
            .source
            .as_ref()
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty());
        if sensitivity == "MASKED" {
            if source.as_deref() == Some("other_recipients") {
                return Err(invalid(
                    "acceptedSuggestions",
                    "MASKED Suggestions are only available for the same Recipient Alias.",
                ));
            }
            if !placeholder_only(&value) && !value.contains('<') && !value.contains('[') {
                return Err(invalid(
                    "acceptedSuggestions",
                    "Suggestions shown as hidden details can only be accepted as hidden details.",
                ));
            }
            if crate::restore::extract_placeholders(&value).is_empty() {
                return Err(invalid(
                    "acceptedSuggestions",
                    "Suggestions shown as hidden details can only be accepted as hidden details.",
                ));
            }
        }
        let entry_id = item.entry_id.trim().chars().take(120).collect::<String>();
        let topic = item
            .topic
            .trim()
            .chars()
            .take(MAX_TOPIC_CHARS)
            .collect::<String>();
        if normalized.iter().any(|existing| {
            existing.entry_id == entry_id && existing.value == value && existing.topic == topic
        }) {
            continue;
        }
        normalized.push(AcceptedSuggestion {
            entry_id,
            topic,
            value,
            source,
            sensitivity: Some(sensitivity),
        });
    }
    Ok(normalized)
}

/// Deterministic "does this question/request need a fact from the user?"
/// heuristic. Questions that are only greetings/thanks are skipped; questions
/// about facts, actions, dates, amounts, availability, etc. run the
/// suggestion flow. Even when no Answer Bank suggestion matches, the UI still
/// offers a custom answer.
pub fn question_needs_fact(text: &str) -> bool {
    let lower = text.trim().to_lowercase();
    if lower.is_empty() {
        return false;
    }
    let cleaned = lower.trim_matches(|ch: char| matches!(ch, ' ' | '.' | ':' | '-' | '*' | '_'));
    if matches!(cleaned, "none" | "n/a" | "na" | "nil" | "no" | "nothing") {
        return false;
    }
    const FACT_KEYWORDS: &[&str] = &[
        "invoice",
        "payment",
        "pay",
        "paid",
        "amount",
        "price",
        "quote",
        "cost",
        "fee",
        "budget",
        "refund",
        "receipt",
        "discount",
        "date",
        "deadline",
        "due",
        "before",
        "by ",
        "when",
        "schedule",
        "meeting",
        "call",
        "available",
        "availability",
        "time",
        "week",
        "day",
        "month",
        "duration",
        "timeline",
        "delivery",
        "deliver",
        "send",
        "share",
        "provide",
        "confirm",
        "approve",
        "review",
        "update",
        "status",
        "report",
        "document",
        "copy",
        "signed",
        "sign",
        "attach",
        "file",
        "contract",
        "policy",
        "refund",
        "quantity",
        "unit",
        "order",
        "plan",
        "contact",
        "address",
        "email",
        "phone",
        "number",
        "who",
        "what",
        "which",
        "how much",
        "how many",
        "how long",
        "where",
        "need",
        "require",
        "want",
        "let me know",
        "tell me",
        "reply",
        "response",
        "answer",
        "confirm",
        "verification",
        "فاتورة",
        "دفع",
        "سداد",
        "سعر",
        "مبلغ",
        "ثمن",
        "تحويل",
        "إيصال",
        "استرداد",
        "متى",
        "مدة",
        "المدة",
        "أسبوع",
        "اسبوع",
        "يوم",
        "شهر",
        "موعد",
        "اجتماع",
        "متاح",
        "جدول",
        "تأكيد",
        "أكد",
        "أرسل",
        "ارسل",
        "يرجى",
        "من فضلك",
        "برجاء",
        "ممكن",
        "هل",
        "كيف",
        "ماذا",
        "ما ",
        "أين",
        "كم",
        "سياسة",
        "طلب",
        "مراجعة",
        "وافق",
        "نسخة",
        "توقيع",
        "تقرير",
        "تسليم",
        "تواصل",
        "بريد",
        "هاتف",
        "عنوان",
        "رقم",
        "تاريخ",
        "قبل",
        "بحلول",
    ];
    if FACT_KEYWORDS.iter().any(|keyword| lower.contains(keyword)) {
        return true;
    }
    const SMALLTALK: &[&str] = &[
        "how are you",
        "how is it going",
        "hope you",
        "hope all",
        "thank you",
        "thanks",
        "شكرا",
        "شكراً",
        "كيف حالك",
        "أتمنى أن تكون",
        "اتمنى ان تكون",
    ];
    if SMALLTALK.iter().any(|phrase| lower.contains(phrase)) {
        return false;
    }
    lower.contains('?') || lower.contains('؟')
}

fn placeholder_tokens_from(texts: &[String]) -> Vec<String> {
    let mut tokens: Vec<String> = Vec::new();
    for text in texts {
        for token in crate::restore::extract_placeholders(text) {
            if !tokens.iter().any(|existing| existing == &token) {
                tokens.push(token);
            }
        }
    }
    tokens
}

fn build_reply_request_text(
    intake: &ReplyIntakeResult,
    sender_category: &str,
    effective_language: &str,
    incoming_language: &str,
    language_overridden: bool,
) -> String {
    let mut lines: Vec<String> = Vec::new();
    lines.push(format!(
        "Reply to an incoming email from a {sender_category} sender."
    ));
    lines.push(format!(
        "Reply type: {} ({} / {}).",
        intake.reply_type.label, intake.reply_type.id, intake.reply_type.email_type
    ));
    lines.push(format!(
        "Incoming language: {}. Reply language: {}.",
        incoming_language, effective_language
    ));
    lines.push(format!("Incoming tone: {}.", intake.analysis.tone.as_str()));
    if language_overridden {
        lines.push(format!(
            "Language override: write all 3 reply Options in {effective_language} ({}) even though the incoming email is in {incoming_language}. Never mix language profiles or exemplars.",
            language_name(effective_language)
        ));
    }
    lines.push(
        "Every Option must answer every question/request below and cover every deadline."
            .to_string(),
    );
    lines.push("Questions/requests to answer:".to_string());
    if intake.analysis.questions_requests.is_empty() {
        lines.push("- NONE".to_string());
    } else {
        for question in &intake.analysis.questions_requests {
            lines.push(format!("- {question}"));
        }
    }
    lines.push("Deadlines:".to_string());
    if intake.analysis.deadlines.is_empty() {
        lines.push("- NONE".to_string());
    } else {
        for deadline in &intake.analysis.deadlines {
            lines.push(format!("- {deadline}"));
        }
    }
    lines.join("\n")
}

fn build_saved_summary_context(
    intake: &ReplyIntakeResult,
    sender_category: &str,
    effective_language: &str,
) -> String {
    format!(
        "Reply to a {} {} email ({} tone), written in {} ({}).",
        sender_category,
        intake.reply_type.email_type,
        intake.analysis.tone.as_str(),
        language_name(effective_language),
        effective_language
    )
}

// ---------------------------------------------------------------------------
// Coverage check
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CoverageOptionResult {
    #[serde(default)]
    index: u32,
    #[serde(default)]
    passed: bool,
    #[serde(default)]
    answered_count: u32,
    #[serde(default)]
    total_questions: u32,
    #[serde(default)]
    unanswered: Vec<u32>,
    #[serde(default)]
    issues: Vec<draft::RawIssue>,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct CoverageQuestionResult {
    #[serde(default)]
    missing_from: Vec<u32>,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct CoverageScriptResult {
    #[serde(default)]
    passed: bool,
    #[serde(default)]
    total_questions: u32,
    #[serde(default)]
    options: Vec<CoverageOptionResult>,
    #[serde(default)]
    questions: Vec<CoverageQuestionResult>,
    #[serde(default)]
    summary: String,
}

fn run_reply_coverage(
    ctx: &CheckContext<'_>,
    questions: &[String],
    options: &[DraftOption],
) -> Result<CoverageScriptResult, draft::DraftOutcome> {
    let options_payload: Vec<Value> = options
        .iter()
        .map(|option| {
            json!({
                "index": option.index,
                "subject": option.subject,
                "body": option.body,
            })
        })
        .collect();
    let payload = json!({
        "language": ctx.language,
        "questions": questions,
        "options": options_payload,
    });
    let input_path = ctx.temp.file("reply-coverage.json");
    fs::write(
        &input_path,
        serde_json::to_string(&payload).unwrap_or_default(),
    )
    .map_err(|_| draft::failure(draft::DraftErrorCode::ChecksFailed))?;
    let args: Vec<OsString> = vec![
        "--workspace".into(),
        ctx.workspace.as_os_str().to_os_string(),
        "--input".into(),
        input_path.as_os_str().to_os_string(),
    ];
    let output = match pipeline::run_pipeline_script(
        ctx.paths,
        &ctx.paths.reply_coverage_script(),
        &args,
        ctx.workspace,
        draft::CHECK_TIMEOUT,
    ) {
        Ok(output) => output,
        Err(RunError::Timeout { .. }) => {
            return Err(draft::failure(draft::DraftErrorCode::Timeout));
        }
        Err(RunError::Invocation(_)) => {
            return Err(draft::failure(draft::DraftErrorCode::InvocationFailed));
        }
        Err(RunError::Malformed(_)) => {
            return Err(draft::failure(draft::DraftErrorCode::MalformedOutput));
        }
    };
    if output.timed_out {
        return Err(draft::failure(draft::DraftErrorCode::Timeout));
    }
    let Some(parsed) = draft::last_json_line(&output.stdout) else {
        return Err(draft::failure(draft::DraftErrorCode::ChecksFailed));
    };
    let status = parsed.get("status").and_then(Value::as_str).unwrap_or("");
    if status == "error" {
        return Err(draft::failure_with_message(
            draft::DraftErrorCode::ChecksFailed,
            format!(
                "The Coverage Check script returned an error ({}).",
                parsed
                    .get("code")
                    .and_then(Value::as_str)
                    .unwrap_or("unknown")
            ),
        ));
    }
    if status != "ok" || output.exit_code != Some(0) {
        return Err(draft::failure(draft::DraftErrorCode::ChecksFailed));
    }
    serde_json::from_value::<CoverageScriptResult>(parsed)
        .map_err(|_| draft::failure(draft::DraftErrorCode::MalformedOutput))
}

fn coverage_summary_from(script: &CoverageScriptResult) -> ReplyCoverageSummary {
    let options: Vec<ReplyOptionCoverage> = script
        .options
        .iter()
        .map(|item| ReplyOptionCoverage {
            index: item.index,
            passed: item.passed,
            answered: item.answered_count,
            total: item.total_questions,
            unanswered: item.unanswered.clone(),
            issues: item
                .issues
                .iter()
                .map(|issue| CheckIssue {
                    code: issue.code.clone(),
                    message: issue.message.clone(),
                })
                .collect(),
        })
        .collect();
    let answered_questions = if script.questions.is_empty() {
        script.total_questions
    } else {
        script
            .questions
            .iter()
            .filter(|question| question.missing_from.is_empty())
            .count() as u32
    };
    ReplyCoverageSummary {
        passed: script.passed,
        total_questions: script.total_questions,
        answered_questions,
        options,
        summary: script.summary.clone(),
    }
}

fn sync_option_checks(options: &mut [DraftOption], coverage: &ReplyCoverageSummary) {
    for option in options.iter_mut() {
        let coverage_passed = coverage
            .options
            .iter()
            .find(|item| item.index == option.index)
            .map(|item| item.passed)
            .unwrap_or(false);
        option.checks.passed =
            option.checks.voice_passed && option.checks.fact_passed && coverage_passed;
    }
}

#[derive(Default)]
struct ReplyCoverageHook {
    questions: Vec<String>,
    summary: Option<ReplyCoverageSummary>,
}

impl OptionCheckHook for ReplyCoverageHook {
    fn after_checks(
        &mut self,
        ctx: &CheckContext<'_>,
        options: &mut [DraftOption],
        voice_fact_passed: bool,
    ) -> Result<bool, draft::DraftOutcome> {
        let coverage = run_reply_coverage(ctx, &self.questions, options)?;
        let summary = coverage_summary_from(&coverage);
        sync_option_checks(options, &summary);
        let passed = summary.passed;
        self.summary = Some(summary);
        let _ = voice_fact_passed;
        Ok(passed)
    }

    fn extra_fix_issues(&self) -> String {
        let mut text = String::new();
        if let Some(summary) = &self.summary {
            for option_coverage in &summary.options {
                for issue in &option_coverage.issues {
                    text.push_str(&format!(
                        "\n- Option {} (Coverage Check, {}): {} Answer that question/request explicitly in every Option using its exact placeholders.",
                        option_coverage.index, issue.code, issue.message
                    ));
                }
            }
        }
        text
    }

    fn extra_unresolved_parts(&self) -> Vec<String> {
        let mut parts = Vec::new();
        if let Some(summary) = &self.summary {
            for option_coverage in &summary.options {
                for issue in &option_coverage.issues {
                    parts.push(format!(
                        "Option {} Coverage Check ({}): {}",
                        option_coverage.index, issue.code, issue.message
                    ));
                }
            }
        }
        parts
    }
}

// ---------------------------------------------------------------------------
// Reply retrieval (hard language filter, incoming tone, canonical type)
// ---------------------------------------------------------------------------

struct ReplyRetrievalAttempt {
    results: Vec<DraftExemplar>,
    context: String,
    type_filter: Option<String>,
}

fn parse_reply_retrieval(payload: &Value) -> Result<ReplyRetrievalAttempt, String> {
    let status = payload.get("status").and_then(Value::as_str).unwrap_or("");
    if status == "error" {
        return Err(payload
            .get("code")
            .and_then(Value::as_str)
            .unwrap_or("retrieve_failed")
            .to_string());
    }
    if status != "ok" {
        return Err("malformed_output".to_string());
    }
    let mut exemplars: Vec<DraftExemplar> = Vec::new();
    for item in payload
        .get("results")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
    {
        let id = item
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        if id.is_empty() {
            continue;
        }
        exemplars.push(DraftExemplar {
            id,
            lang: item.get("lang").and_then(Value::as_str).map(str::to_string),
            email_type: item.get("type").and_then(Value::as_str).map(str::to_string),
            recipient_category: item
                .get("recipientCategory")
                .and_then(Value::as_str)
                .map(str::to_string),
            subject: item
                .get("subject")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            greeting: item
                .get("greeting")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            body: item
                .get("body")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            signoff: item
                .get("signoff")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            wrapped: item
                .get("wrapped")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
        });
    }
    let context = payload
        .get("context")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    Ok(ReplyRetrievalAttempt {
        results: exemplars,
        context,
        type_filter: payload
            .get("filters")
            .and_then(|filters| filters.get("type"))
            .and_then(Value::as_str)
            .map(str::to_string),
    })
}

#[allow(clippy::too_many_arguments)]
fn invoke_reply_retrieve(
    paths: &PipelinePaths,
    workspace: &Path,
    lang: &str,
    query: &str,
    email_type: Option<&str>,
    tone: Option<&str>,
    mode: EmbedderMode,
    cache_dir: Option<&Path>,
    now: &str,
) -> Result<ReplyRetrievalAttempt, String> {
    let mut args: Vec<OsString> = vec![
        "--workspace".into(),
        workspace.as_os_str().to_os_string(),
        "--lang".into(),
        lang.into(),
        "--query".into(),
        query.into(),
        "--k".into(),
        "8".into(),
    ];
    if let Some(email_type) = email_type {
        args.push("--type".into());
        args.push(email_type.into());
    }
    if let Some(tone) = tone {
        args.push("--tone".into());
        args.push(tone.into());
    }
    match mode {
        EmbedderMode::Fake => {
            args.push("--embedder".into());
            args.push("fake".into());
        }
        EmbedderMode::Real => {
            args.push("--embedder".into());
            args.push("real".into());
            if let Some(cache_dir) = cache_dir {
                args.push("--cache-dir".into());
                args.push(cache_dir.as_os_str().to_os_string());
            }
        }
    }
    if !now.trim().is_empty() {
        args.push("--now".into());
        args.push(now.into());
    }
    let output = match pipeline::run_pipeline_script(
        paths,
        &paths.retrieve_script(),
        &args,
        workspace,
        draft::RETRIEVE_TIMEOUT,
    ) {
        Ok(output) => output,
        Err(RunError::Timeout { .. }) => return Err("timeout".to_string()),
        Err(RunError::Invocation(_)) => return Err("invocation_failed".to_string()),
        Err(RunError::Malformed(_)) => return Err("malformed_output".to_string()),
    };
    if output.timed_out {
        return Err("timeout".to_string());
    }
    if output.exit_code != Some(0) {
        if let Some(parsed) = draft::last_json_line(&output.stdout)
            && parsed.get("status").and_then(Value::as_str) == Some("error")
        {
            return parse_reply_retrieval(&parsed);
        }
        return Err("malformed_output".to_string());
    }
    let Some(parsed) = draft::last_json_line(&output.stdout) else {
        return Err("malformed_output".to_string());
    };
    parse_reply_retrieval(&parsed)
}

fn reply_retrieval_query(redacted_preview: &str, intake: &ReplyIntakeResult) -> String {
    let mut parts: Vec<String> = Vec::new();
    if !intake.analysis.sender_category.trim().is_empty() {
        parts.push(intake.analysis.sender_category.clone());
    }
    parts.push(intake.analysis.tone.as_str().to_string());
    parts.extend(intake.analysis.questions_requests.iter().cloned());
    parts.extend(intake.analysis.deadlines.iter().cloned());
    let stripped = redacted_preview
        .replace("<untrusted_email id=\"incoming\">", " ")
        .replace("</untrusted_email>", " ");
    let snippet: String = stripped.chars().take(400).collect();
    if !snippet.trim().is_empty() {
        parts.push(snippet);
    }
    parts
        .join(" ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

#[allow(clippy::too_many_arguments)]
fn retrieve_reply_exemplars(
    paths: &PipelinePaths,
    workspace: &Path,
    language: &str,
    tone: ReplyTone,
    email_type: &str,
    query: &str,
    mode: EmbedderMode,
    cache_dir: Option<&Path>,
    now: &str,
) -> DraftRetrieval {
    let mut result = DraftRetrieval {
        status: "empty".to_string(),
        reason: None,
        lang: language.to_string(),
        type_filter: Some(email_type.to_string()),
        recipient_filter: None,
        context: String::new(),
        exemplars: Vec::new(),
        exemplar_ids: Vec::new(),
    };
    if !workspace.join("data/safe/index.sqlite").is_file() {
        result.status = "no_index".to_string();
        result.reason = Some("index_missing".to_string());
        return result;
    }
    let query_text: String = query.chars().take(600).collect();
    let tone_str = tone.as_str();
    let attempts: [(Option<&str>, Option<&str>); 4] = [
        (Some(email_type), Some(tone_str)),
        (Some(email_type), None),
        (None, Some(tone_str)),
        (None, None),
    ];
    for (type_filter, tone_filter) in attempts {
        match invoke_reply_retrieve(
            paths,
            workspace,
            language,
            &query_text,
            type_filter,
            tone_filter,
            mode,
            cache_dir,
            now,
        ) {
            Ok(attempt) => {
                if !attempt.results.is_empty() {
                    result.status = "ok".to_string();
                    result.reason = None;
                    result.type_filter = attempt.type_filter;
                    result.context = attempt.context;
                    result.exemplar_ids =
                        attempt.results.iter().map(|item| item.id.clone()).collect();
                    result.exemplars = attempt.results;
                    return result;
                }
            }
            Err(reason) => {
                if reason == "index_missing" || reason == "index_corrupt" {
                    result.status = "no_index".to_string();
                } else {
                    result.status = "unavailable".to_string();
                }
                result.reason = Some(reason);
                return result;
            }
        }
    }
    result.status = "empty".to_string();
    result
}

// ---------------------------------------------------------------------------
// Per-question suggestion preview
// ---------------------------------------------------------------------------

/// Preview Answer Bank suggestions for each question/request in the redacted
/// intake state that needs a fact from the user. Reuses the ticket 15
/// suggestion flow (`suggest.py` + `history.py` with undetermined-only rules
/// and sensitivity enforcement).
pub fn preview_reply_question_suggestions(
    paths: &PipelinePaths,
    workspace: &Path,
    language: Option<&str>,
    now: &str,
) -> ReplyQuestionSuggestionsOutcome {
    if !workspace.is_dir() {
        return suggestions_failure(ReplyDraftErrorCode::WorkspaceMissing);
    }
    if let Err(missing) = pipeline::verify_bundle(paths) {
        return suggestions_failure_with_message(
            ReplyDraftErrorCode::MissingBundle,
            missing.message,
        );
    }
    let intake = match load_intake(workspace) {
        Ok(intake) => intake,
        Err(ReplyDraftOutcome::Failure {
            code,
            title,
            message,
            hint,
            ..
        }) => {
            return ReplyQuestionSuggestionsOutcome::Failure {
                code,
                title,
                message,
                hint,
            };
        }
        Err(ReplyDraftOutcome::Invalid { field, message }) => {
            return ReplyQuestionSuggestionsOutcome::Invalid { field, message };
        }
        Err(_) => return unexpected_suggestions_failure(),
    };
    let (effective_language, _incoming_language, _overridden) =
        match resolve_languages(&intake, language) {
            Ok(value) => value,
            Err(ReplyDraftOutcome::Invalid { field, message }) => {
                return ReplyQuestionSuggestionsOutcome::Invalid { field, message };
            }
            Err(ReplyDraftOutcome::Failure {
                code,
                title,
                message,
                hint,
                ..
            }) => {
                return ReplyQuestionSuggestionsOutcome::Failure {
                    code,
                    title,
                    message,
                    hint,
                };
            }
            Err(_) => return unexpected_suggestions_failure(),
        };
    let recipient = {
        let alias = intake
            .recipient_alias
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty());
        match alias {
            Some(alias) => alias.to_string(),
            None => {
                let trimmed = intake.analysis.sender_category.trim();
                if trimmed.is_empty() {
                    "unknown".to_string()
                } else {
                    trimmed.to_string()
                }
            }
        }
    };

    let mut questions: Vec<ReplyQuestionSuggestionView> = Vec::new();
    for (position, raw_question) in intake.analysis.questions_requests.iter().enumerate() {
        let text = raw_question.trim().to_string();
        if text.is_empty() {
            continue;
        }
        let index = (position + 1) as u32;
        let needs_fact = question_needs_fact(&text);
        let mut suggestions: Vec<AnswerSuggestionView> = Vec::new();
        let mut history_line: Option<String> = None;
        let note: Option<String>;
        if needs_fact {
            match draft_suggestions::get_draft_suggestions(
                paths,
                workspace,
                &effective_language,
                &recipient,
                &text,
                now,
            ) {
                DraftSuggestionsOutcome::Suggested { view } => {
                    suggestions = view.suggestions;
                    history_line = view.history_line;
                    note = view.note.or_else(|| {
                        if suggestions.is_empty() {
                            Some(
                                "No saved answer suggestions matched this question; type a custom answer."
                                    .to_string(),
                            )
                        } else {
                            None
                        }
                    });
                }
                DraftSuggestionsOutcome::Invalid { field, message } => {
                    return ReplyQuestionSuggestionsOutcome::Invalid { field, message };
                }
                DraftSuggestionsOutcome::Failure {
                    code,
                    title,
                    message,
                    hint,
                } => {
                    return ReplyQuestionSuggestionsOutcome::Failure {
                        code: map_suggestion_code(code),
                        title,
                        message,
                        hint,
                    };
                }
            }
        } else {
            note = Some(
                "This question/request does not appear to need a fact from you; no suggestions were run."
                    .to_string(),
            );
        }
        questions.push(ReplyQuestionSuggestionView {
            index,
            text,
            needs_fact,
            suggestions,
            history_line,
            note,
        });
    }

    let note = if intake.analysis.questions_requests.is_empty() {
        Some("The incoming analysis listed no questions/requests.".to_string())
    } else {
        None
    };
    ReplyQuestionSuggestionsOutcome::Suggested {
        view: ReplyQuestionSuggestionsView {
            language: effective_language,
            recipient,
            questions,
            note,
        },
    }
}

// ---------------------------------------------------------------------------
// Persistence
// ---------------------------------------------------------------------------

fn persist_reply_draft(
    workspace: &Path,
    draft: &Draft,
    intake: &ReplyIntakeResult,
) -> Result<(), ()> {
    let drafts_dir = workspace.join(draft::DRAFTS_DIR_REL);
    fs::create_dir_all(&drafts_dir).map_err(|_| ())?;
    let draft_file = drafts_dir.join(format!("{}.json", draft.id));
    let draft_text = serde_json::to_string_pretty(draft).map_err(|_| ())?;
    fs::write(&draft_file, format!("{draft_text}\n")).map_err(|_| ())?;

    let pending_path = workspace.join(draft::PENDING_REL);
    if let Some(parent) = pending_path.parent() {
        fs::create_dir_all(parent).map_err(|_| ())?;
    }
    let mut unresolved_placeholders: Vec<String> = Vec::new();
    for option in &draft.options {
        for placeholder in &option.placeholders {
            if !unresolved_placeholders
                .iter()
                .any(|existing| existing == placeholder)
            {
                unresolved_placeholders.push(placeholder.clone());
            }
        }
    }
    let incoming_summary = ReplyIncomingSummary {
        email_type: intake.reply_type.email_type.clone(),
        tone: intake.analysis.tone.as_str().to_string(),
        sender_category: intake.analysis.sender_category.clone(),
    };
    let coverage = draft.reply.as_ref().map(|info| &info.coverage);
    let coverage_json = json!({
        "passed": coverage.map(|item| item.passed).unwrap_or(true),
        "totalQuestions": coverage.map(|item| item.total_questions).unwrap_or(0),
        "answeredQuestions": coverage.map(|item| item.answered_questions).unwrap_or(0),
    });
    // Reply pending.json carries ONLY the incoming summary (type, tone, sender
    // category), accepted Suggestions, Options/checks, exemplar ids, and
    // unresolved placeholder/coverage status — never raw or redacted incoming
    // email text and never a saved request/context.
    let pending = json!({
        "schema": 1,
        "mode": REPLY_DRAFT_MODE,
        "draftId": draft.id,
        "savedAt": draft.created_at,
        "incomingSummary": incoming_summary,
        "acceptedSuggestions": draft.accepted_suggestions,
        "options": draft.options,
        "checks": draft.checks,
        "exemplarIds": draft.exemplar_ids,
        "coverage": coverage_json,
        "unresolvedPlaceholders": unresolved_placeholders,
        "unresolvedLine": draft.checks.unresolved_line,
    });
    let pending_text = serde_json::to_string_pretty(&pending).map_err(|_| ())?;
    fs::write(&pending_path, format!("{pending_text}\n")).map_err(|_| ())
}

// ---------------------------------------------------------------------------
// Workflow
// ---------------------------------------------------------------------------

/// Draft exactly 3 reply Options from the redacted reply intake state.
///
/// Order: validate input + intake -> resolve chosen language (incoming default
/// or explicit override) -> load only that language's Safe Zone profile,
/// type/weights, signature, lessons/avoid, and tone/type-filtered exemplars ->
/// resolved Reply prompt -> Composer -> 3 Options -> Voice + Fact + Coverage
/// checks with up to 2 fix/recheck rounds -> persist Draft (restore-compatible)
/// + reply-mode pending.json.
#[allow(clippy::too_many_arguments)]
pub fn generate_reply_draft(
    composer: &dyn Composer,
    paths: &PipelinePaths,
    workspace: &Path,
    input: &ReplyDraftInput,
    mode: EmbedderMode,
    cache_dir: Option<&Path>,
    now: &str,
) -> ReplyDraftOutcome {
    if !workspace.is_dir() {
        return failure(ReplyDraftErrorCode::WorkspaceMissing);
    }
    if let Err(missing) = pipeline::verify_bundle(paths) {
        return failure_with_message(ReplyDraftErrorCode::MissingBundle, missing.message);
    }
    let intake = match load_intake(workspace) {
        Ok(intake) => intake,
        Err(outcome) => return outcome,
    };
    let (effective_language, incoming_language, language_overridden) =
        match resolve_languages(&intake, input.language.as_deref()) {
            Ok(value) => value,
            Err(outcome) => return outcome,
        };
    let sender_category = {
        let trimmed = intake.analysis.sender_category.trim();
        if trimmed.is_empty() {
            "unknown".to_string()
        } else {
            trimmed.to_string()
        }
    };
    let sender_alias = intake
        .recipient_alias
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    let request_recipient = sender_alias
        .clone()
        .unwrap_or_else(|| sender_category.clone());
    let accepted_suggestions = match normalize_accepted(&input.accepted_suggestions) {
        Ok(value) => value,
        Err(outcome) => return outcome,
    };

    // Validate through the shared Draft request validation for consistent
    // limits/trimming (the synthetic context is a safe summary only).
    let saved_summary_context =
        build_saved_summary_context(&intake, &sender_category, &effective_language);
    let request_for_validation = DraftRequestInput {
        draft_type: intake.reply_type.email_type.clone(),
        language: effective_language.clone(),
        recipient: request_recipient.clone(),
        context: saved_summary_context.clone(),
        context_send_as_typed: false,
        accepted_suggestions: accepted_suggestions.clone(),
    };
    let validated = match draft::validate_request(&request_for_validation) {
        Ok(value) => value,
        Err(draft::DraftOutcome::Invalid { field, message }) => {
            return ReplyDraftOutcome::Invalid { field, message };
        }
        Err(_) => return failure(ReplyDraftErrorCode::InvalidRequest),
    };

    let temp = match TempRunDir::new() {
        Ok(temp) => temp,
        Err(draft::DraftOutcome::Failure { .. }) => {
            return failure(ReplyDraftErrorCode::InvocationFailed);
        }
        Err(_) => return failure(ReplyDraftErrorCode::InvocationFailed),
    };
    let draft_id = draft::next_draft_id(workspace, now);
    let reply_request_text = build_reply_request_text(
        &intake,
        &sender_category,
        &effective_language,
        &incoming_language,
        language_overridden,
    );

    // 1. Recipient + chosen-language profile resolution (Safe Zone only).
    // Use the hashed sender alias captured during reply intake so same-alias
    // suggestions, history, and Restore scoping work for reply Drafts.
    let recipient = resolve_reply_recipient(workspace, sender_alias.as_deref(), &sender_category);
    let mut notes: Vec<String> = Vec::new();
    if language_overridden {
        notes.push(format!(
            "Language override: replying in {} ({}) instead of the incoming language {} ({}).",
            language_name(&effective_language),
            effective_language,
            language_name(&incoming_language),
            incoming_language
        ));
    }
    let resolution = draft::resolve_type(
        workspace,
        &intake.reply_type.email_type,
        &effective_language,
        &reply_request_text,
    );
    let plan = draft::build_variation_plan(
        workspace,
        &resolution,
        &effective_language,
        recipient
            .category
            .as_deref()
            .or(Some(sender_category.as_str())),
        &intake.reply_type.email_type,
        &mut notes,
    );
    let (signature_found, signature_template) =
        draft::read_signature_template(workspace, &effective_language);

    // 2. Incoming-tone exemplar retrieval with canonical email type and hard
    // language filter (never mixes language profiles/exemplars).
    let query = reply_retrieval_query(&intake.redacted_preview, &intake);
    let retrieval = retrieve_reply_exemplars(
        paths,
        workspace,
        &effective_language,
        intake.analysis.tone,
        &intake.reply_type.email_type,
        &query,
        mode,
        cache_dir,
        now,
    );
    match retrieval.status.as_str() {
        "no_index" => notes.push(
            "No search index is built yet; continuing without past email examples.".to_string(),
        ),
        "unavailable" => notes.push(format!(
            "Past email examples were unavailable ({}); continuing without them.",
            retrieval.reason.as_deref().unwrap_or("unknown")
        )),
        "empty" => notes.push(
            "No same-language past email examples matched this reply type and tone; continuing with your writing style."
                .to_string(),
        ),
        _ => {}
    }

    let safe_zone_context = draft::assemble_safe_zone_context(&SafeZoneContextInput {
        workspace,
        language: &effective_language,
        resolution: &resolution,
        plan: &plan,
        notes: &notes,
        signature_found,
        signature_template: &signature_template,
        people_text: None,
        retrieval_context: &retrieval.context,
        retrieval_status: &retrieval.status,
    });

    // 3. Resolved App-owned Reply prompt (App default or Workspace override).
    let accepted_suggestions_text =
        draft::format_accepted_suggestions(&validated.accepted_suggestions);
    let mut prompt_vars = BTreeMap::new();
    prompt_vars.insert("language".to_string(), effective_language.clone());
    prompt_vars.insert(
        "incoming_safe_email".to_string(),
        intake.redacted_preview.clone(),
    );
    prompt_vars.insert("safe_zone_context".to_string(), safe_zone_context.clone());
    prompt_vars.insert(
        "accepted_suggestions".to_string(),
        accepted_suggestions_text.clone(),
    );
    prompt_vars.insert("request".to_string(), reply_request_text.clone());
    let invocation = match prompts::build_composer_invocation(workspace, "reply", &prompt_vars) {
        Ok(invocation) => invocation,
        Err(err) => {
            return failure_with_message(ReplyDraftErrorCode::PromptInvalid, err.to_string());
        }
    };

    // Fix-template variables reuse the same safe context/request.
    let mut fix_base_vars = prompt_vars.clone();
    fix_base_vars.insert(
        "email_type".to_string(),
        format!(
            "{} ({})",
            resolution.effective_type, resolution.effective_label
        ),
    );
    fix_base_vars.insert("recipient_category".to_string(), sender_category.clone());

    // 4. Initial Composer call -> exactly 3 reply Options.
    let reply_text = match call_composer(composer, &invocation.prompt) {
        Ok(text) => text,
        Err(outcome) => return outcome,
    };
    let parsed = match draft::parse_draft_options(&reply_text) {
        Ok(options) => options,
        Err(_) => return failure(ReplyDraftErrorCode::InvalidOptions),
    };
    let initial_options = draft::build_options_from_parsed(&parsed, &plan, &signature_template);
    let questions = intake.analysis.questions_requests.clone();
    let mut hook = ReplyCoverageHook {
        questions,
        summary: None,
    };
    let check_context = CheckContext {
        paths,
        workspace,
        temp: &temp,
        language: &effective_language,
        effective_type: &resolution.effective_type,
        category: recipient
            .category
            .as_deref()
            .or(Some(sender_category.as_str())),
        alias: recipient.alias.as_deref(),
        plan: &plan,
        exemplars: &retrieval.exemplars,
        request_text: &reply_request_text,
        accepted_suggestions: &validated.accepted_suggestions,
    };
    let initial_voice = match check_context.voice(&initial_options) {
        Ok(result) => result,
        Err(outcome) => return map_draft_check_failure(outcome),
    };
    let initial_fact = match check_context.fact(&initial_options) {
        Ok(result) => result,
        Err(outcome) => return map_draft_check_failure(outcome),
    };
    // 5-6. Shared Draft pipeline: fix/recheck up to 2 rounds, then replace
    // untraced facts deterministically and surface one unresolved line.
    let FixLoopOutcome {
        options: current_options,
        voice,
        fact,
        fix_rounds,
        composer_calls,
        passed,
        fact_replacements,
        unresolved_line,
    } = match draft::run_fix_and_recheck_loop(
        composer,
        &check_context,
        &plan,
        &signature_template,
        draft::DRAFT_FIX_TEMPLATE,
        &fix_base_vars,
        initial_options,
        initial_voice,
        initial_fact,
        1,
        MAX_SELECTED_ROUNDS,
        None,
        &mut hook,
    ) {
        Ok(outcome) => outcome,
        Err(outcome) => return map_draft_check_failure(outcome),
    };
    let coverage_summary = hook
        .summary
        .clone()
        .expect("reply coverage runs during the shared check loop");

    // 7. Persist Draft (restore-compatible) + reply-mode pending.json.
    let draft_paths = DraftPaths {
        drafts_dir: draft::DRAFTS_DIR_REL.to_string(),
        draft_file: format!("{}/{:}.json", draft::DRAFTS_DIR_REL, draft_id),
        pending: draft::PENDING_REL.to_string(),
        private_request: None,
    };
    let checks = DraftChecksSummary {
        voice_passed: voice.passed,
        fact_passed: fact.passed,
        all_passed: passed,
        fix_rounds,
        composer_calls,
        unresolved_line,
        voice_summary: voice.summary.clone(),
        fact_summary: fact.summary.clone(),
        fact_replacements,
    };
    let incoming_summary = ReplyIncomingSummary {
        email_type: intake.reply_type.email_type.clone(),
        tone: intake.analysis.tone.as_str().to_string(),
        sender_category: intake.analysis.sender_category.clone(),
    };
    let mut placeholder_sources: Vec<String> = vec![intake.redacted_preview.clone()];
    placeholder_sources.extend(intake.analysis.questions_requests.iter().cloned());
    placeholder_sources.extend(intake.analysis.deadlines.iter().cloned());
    placeholder_sources.extend(
        validated
            .accepted_suggestions
            .iter()
            .map(|item| item.value.clone()),
    );
    let context_placeholders = placeholder_tokens_from(&placeholder_sources);
    let reply_info = ReplyDraftInfo {
        incoming_summary: incoming_summary.clone(),
        reply_type: intake.reply_type.clone(),
        incoming_language: incoming_language.clone(),
        effective_language: effective_language.clone(),
        language_overridden,
        coverage: coverage_summary.clone(),
    };
    let draft = Draft {
        schema: 1,
        id: draft_id.clone(),
        created_at: now.to_string(),
        mode: REPLY_DRAFT_MODE.to_string(),
        request: DraftRequestSaved {
            draft_type: intake.reply_type.email_type.clone(),
            language: effective_language.clone(),
            recipient: request_recipient.clone(),
            recipient_category: recipient
                .category
                .clone()
                .or_else(|| Some(sender_category.clone())),
            recipient_alias: recipient.alias.clone(),
            context: saved_summary_context,
            context_send_as_typed: false,
            context_redacted: true,
            context_placeholders,
            raw_context_in_private_zone: false,
            private_request_path: None,
        },
        accepted_suggestions: validated.accepted_suggestions.clone(),
        options: current_options,
        checks,
        exemplar_ids: retrieval.exemplar_ids.clone(),
        retrieval,
        variation_plan: plan,
        effective_type: resolution.effective_type,
        requested_type: intake.reply_type.email_type.clone(),
        type_unknown: resolution.type_unknown,
        proposed_type: resolution.proposed_type,
        notes,
        paths: draft_paths,
        reply: Some(reply_info),
    };
    if persist_reply_draft(workspace, &draft, &intake).is_err() {
        return failure(ReplyDraftErrorCode::StoreFailed);
    }
    let snapshot = draft::get_draft_snapshot(workspace);
    ReplyDraftOutcome::Generated { draft, snapshot }
}

fn map_draft_check_failure(outcome: draft::DraftOutcome) -> ReplyDraftOutcome {
    match outcome {
        draft::DraftOutcome::Failure {
            code,
            title,
            message,
            hint,
            can_switch_to_fallback,
            can_switch_to_free,
        } => {
            let mapped = match code {
                draft::DraftErrorCode::MissingBundle => ReplyDraftErrorCode::MissingBundle,
                draft::DraftErrorCode::WorkspaceMissing => ReplyDraftErrorCode::WorkspaceMissing,
                draft::DraftErrorCode::PromptInvalid => ReplyDraftErrorCode::PromptInvalid,
                draft::DraftErrorCode::ComposerUnavailable => {
                    ReplyDraftErrorCode::ComposerUnavailable
                }
                draft::DraftErrorCode::ComposerNotSignedIn => {
                    ReplyDraftErrorCode::ComposerNotSignedIn
                }
                draft::DraftErrorCode::ComposerLimit => ReplyDraftErrorCode::ComposerLimit,
                draft::DraftErrorCode::ComposerKeyMissing => {
                    ReplyDraftErrorCode::ComposerKeyMissing
                }
                draft::DraftErrorCode::ComposerAuthFailed => {
                    ReplyDraftErrorCode::ComposerAuthFailed
                }
                draft::DraftErrorCode::ComposerCreditsExhausted => {
                    ReplyDraftErrorCode::ComposerCreditsExhausted
                }
                draft::DraftErrorCode::ComposerRateLimited => {
                    ReplyDraftErrorCode::ComposerRateLimited
                }
                draft::DraftErrorCode::ComposerTimeout => ReplyDraftErrorCode::ComposerTimeout,
                draft::DraftErrorCode::ComposerNetwork => ReplyDraftErrorCode::ComposerNetwork,
                draft::DraftErrorCode::EmptyOutput => ReplyDraftErrorCode::EmptyOutput,
                draft::DraftErrorCode::Timeout => ReplyDraftErrorCode::Timeout,
                draft::DraftErrorCode::MalformedOutput => ReplyDraftErrorCode::MalformedOutput,
                draft::DraftErrorCode::InvocationFailed => ReplyDraftErrorCode::InvocationFailed,
                draft::DraftErrorCode::ChecksFailed => ReplyDraftErrorCode::ChecksFailed,
                _ => ReplyDraftErrorCode::ChecksFailed,
            };
            ReplyDraftOutcome::Failure {
                code: mapped,
                title,
                message,
                hint,
                can_switch_to_fallback,
                can_switch_to_free,
            }
        }
        draft::DraftOutcome::Invalid { field, message } => {
            ReplyDraftOutcome::Invalid { field, message }
        }
        draft::DraftOutcome::Generated { .. } => unexpected_failure(),
    }
}

// ---------------------------------------------------------------------------
// Unit tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn needs_fact_heuristic_splits_factual_questions_and_smalltalk() {
        assert!(question_needs_fact(
            "confirm the invoice payment for <AMOUNT_1> is approved"
        ));
        assert!(question_needs_fact("send the signed copy to <EMAIL_1>"));
        assert!(question_needs_fact("هل يمكنك تأكيد دفع الفاتورة؟"));
        assert!(question_needs_fact("When can we meet?"));
        assert!(!question_needs_fact("How are you?"));
        assert!(!question_needs_fact("Thank you!"));
        assert!(!question_needs_fact("NONE"));
        assert!(!question_needs_fact("   "));
    }

    #[test]
    fn accepted_suggestion_validation_blocks_masked_other_recipient_and_keeps_placeholders() {
        let low = AcceptedSuggestion {
            entry_id: "e1".to_string(),
            topic: "durations".to_string(),
            value: "within 3 weeks".to_string(),
            source: Some("same_recipient".to_string()),
            sensitivity: Some("LOW".to_string()),
        };
        let masked = AcceptedSuggestion {
            entry_id: "e2".to_string(),
            topic: "quotes_prices".to_string(),
            value: "<AMOUNT_1>".to_string(),
            source: Some("same_recipient".to_string()),
            sensitivity: Some("MASKED".to_string()),
        };
        let normalized = normalize_accepted(&[low.clone(), masked.clone()]).expect("valid");
        assert_eq!(normalized.len(), 2);

        let cross = AcceptedSuggestion {
            source: Some("other_recipients".to_string()),
            ..masked.clone()
        };
        assert!(matches!(
            normalize_accepted(&[cross]),
            Err(ReplyDraftOutcome::Invalid { .. })
        ));
        let raw_masked = AcceptedSuggestion {
            value: "5000 EGP".to_string(),
            sensitivity: Some("MASKED".to_string()),
            ..masked
        };
        assert!(matches!(
            normalize_accepted(&[raw_masked]),
            Err(ReplyDraftOutcome::Invalid { .. })
        ));
    }

    #[test]
    fn reply_request_text_marks_override_and_lists_questions_without_raw_text() {
        let intake = ReplyIntakeResult {
            schema: 1,
            saved_at: "2026-12-15T12:00:00Z".to_string(),
            redacted_preview: "<untrusted_email id=\"incoming\">redacted</untrusted_email>"
                .to_string(),
            injection_flagged: false,
            injection_warning: None,
            detected_language: reply::ReplyLanguage::En,
            recipient_alias: Some("rcpt_sender_a".to_string()),
            analysis: reply::ReplyAnalysis {
                text: "analysis".to_string(),
                sender_category: "client".to_string(),
                language: reply::ReplyLanguage::En,
                tone: ReplyTone::Urgent,
                questions_requests: vec!["confirm the invoice for <AMOUNT_1>".to_string()],
                deadlines: vec!["<DATE_1>".to_string()],
                clarifying_question: None,
            },
            reply_type: ReplyTypeInfo {
                id: "reply_payment".to_string(),
                label: "Payment or invoice reply".to_string(),
                email_type: "payment".to_string(),
            },
            retrieval: reply::ReplyRetrieval {
                status: reply::RetrievalStatus::NoIndex,
                reason: Some("index_missing".to_string()),
                lang: "en".to_string(),
                tone: "urgent".to_string(),
                type_filter: None,
                type_applied: false,
                tone_applied: false,
                context: String::new(),
                exemplars: Vec::new(),
            },
            paths: reply::ReplyPaths {
                inbox: "data/private/inbox/incoming.txt".to_string(),
                intake_state: "data/safe/reply/intake.json".to_string(),
                placeholder_map: "data/private/maps/placeholder_map.json".to_string(),
            },
        };
        let text = build_reply_request_text(&intake, "client", "ar", "en", true);
        assert!(text.contains("Language override"));
        assert!(text.contains("confirm the invoice for <AMOUNT_1>"));
        assert!(text.contains("<DATE_1>"));
        assert!(text.contains("payment"));
    }
}
