//! Workflow-seam contract tests for Stage 4 stats + Style Profiles (ticket 10).
//!
//! These tests use temporary Workspaces, the real embedded CPython 3.13.17
//! interpreter, synthetic Safe Zone redacted fixtures, and `FakeComposer` for
//! every Composer call (no network or live model call). They assert that the
//! per-language prompts contain only the chosen language's Safe Zone sample,
//! never the other language's content or any Private Zone sentinel value.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use email_style_agent_lib::analysis::{
    AnalysisErrorCode, AnalysisMode, AnalysisOutcome, PROFILE_AR_REL, PROFILE_EN_REL, STATS_REL,
    failure, get_analysis_snapshot, run_analysis,
};
use email_style_agent_lib::composer::{ComposerFailure, RawComposerOutput};
use email_style_agent_lib::credential_store::InMemoryCredentialStore;
use email_style_agent_lib::nim::{HttpResponse, NIM_ENDPOINT_URL, NIM_MODEL_ID};
use email_style_agent_lib::pipeline::{PipelineMode, PipelinePaths, resolve_pipeline_root};
use email_style_agent_lib::provider_profiles::{
    FREE_PROFILE_ID, InMemorySettingsStore, NIM_PROFILE_ID, activate_provider_profile,
};
use email_style_agent_lib::provider_routing::RoutedComposer;
use email_style_agent_lib::testing::{FakeComposer, FakeHttpTransport, FakeResponse};
use serde_json::{Value, json};

static COUNTER: AtomicU64 = AtomicU64::new(0);

const NOW: &str = "2026-12-15T00:00:00Z";
const EN_SENTINEL: &str = "EN-BODY-SENTINEL-31415";
const AR_SENTINEL: &str = "AR-BODY-SENTINEL-27182";
const PRIVATE_RAW_SENTINEL: &str = "PRIVATE-RAW-SENTINEL-9999";
const PRIVATE_FACT_SENTINEL: &str = "PRIVATE-FACT-SENTINEL-8888";
const PRIVATE_EMAIL_SENTINEL: &str = "private-person-sentinel@example.org";

struct Harness {
    root: PathBuf,
}

impl Harness {
    fn new(label: &str) -> Self {
        let root = std::env::temp_dir()
            .join("email-style-agent-analysis-tests")
            .join(format!(
                "{label}-{}-{}",
                std::process::id(),
                COUNTER.fetch_add(1, Ordering::Relaxed)
            ));
        fs::create_dir_all(&root).expect("create test root");
        Self { root }
    }

    fn workspace(&self) -> PathBuf {
        let ws = self.root.join("Workspace");
        for relative in [
            "data/private/raw",
            "data/private/maps",
            "data/private/eml/src_outlook_0001",
            "data/private/review",
            "data/safe/stats",
            "profile",
            "prompts",
            "feedback",
            "drafts",
            "tests",
        ] {
            fs::create_dir_all(ws.join(relative)).expect("create workspace dir");
        }
        ws
    }
}

impl Drop for Harness {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn repo_pipeline_paths() -> PipelinePaths {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let root = resolve_pipeline_root(PipelineMode::Dev, None, manifest_dir);
    PipelinePaths::new(root)
}

fn write_private_sentinels(workspace: &Path) {
    fs::write(
        workspace.join("data/private/raw/secret.eml"),
        format!(
            "From: {PRIVATE_EMAIL_SENTINEL}\r\nSubject: {PRIVATE_RAW_SENTINEL}\r\n\r\n{PRIVATE_RAW_SENTINEL}\r\n"
        ),
    )
    .expect("write private raw");
    fs::write(
        workspace.join("data/private/facts.json"),
        format!("{{\"realName\":\"{PRIVATE_FACT_SENTINEL}\"}}\n"),
    )
    .expect("write private facts");
    fs::write(
        workspace.join("data/private/maps/names.txt"),
        format!("{PRIVATE_RAW_SENTINEL}\n{PRIVATE_FACT_SENTINEL}\n"),
    )
    .expect("write private names");
    fs::write(
        workspace.join("data/private/eml/src_outlook_0001/msg-0001.eml"),
        format!("From: {PRIVATE_EMAIL_SENTINEL}\r\n\r\n{PRIVATE_RAW_SENTINEL}\r\n"),
    )
    .expect("write private eml");
}

fn make_record(id: &str, language: &str, index: usize) -> Value {
    let (body, greeting, signoff, recipient_alias) = if language == "en" {
        (
            format!(
                "{EN_SENTINEL} Synthetic English sample {index} for the style analysis fixture."
            ),
            "Dear <PERSON_1>,",
            "Best regards,\n<ME>",
            "rcpt_en_0001",
        )
    } else {
        (
            format!("{AR_SENTINEL} نص عربي تجريبي رقم {index} لتحليل الأسلوب."),
            "تحية طيبة <PERSON_1>،",
            "مع التحية،\n<ME>",
            "rcpt_ar_0001",
        )
    };
    let length_words = body.split_whitespace().count();
    let year = 2022 + (index % 4);
    let category = if index.is_multiple_of(2) {
        "client"
    } else {
        "manager"
    };
    json!({
        "id": id,
        "thread_id": format!("thr_{id}"),
        "date": format!("{year}-06-01T09:00:00+00:00"),
        "language": language,
        "to_count": 1,
        "cc_count": 0,
        "subject": format!("Synthetic subject {id}"),
        "greeting": greeting,
        "body": body,
        "signoff": signoff,
        "is_reply": false,
        "incoming_text": "",
        "length_words": length_words,
        "recipient_alias": recipient_alias,
        "recipient_category": category,
        "source_id": "src_outlook_0001"
    })
}

fn write_redacted(workspace: &Path, en_count: usize, ar_count: usize) {
    let mut text = String::new();
    for index in 0..en_count {
        let row = make_record(&format!("em_en_{index:04}"), "en", index);
        text.push_str(&serde_json::to_string(&row).expect("serialize en row"));
        text.push('\n');
    }
    for index in 0..ar_count {
        let row = make_record(&format!("em_ar_{index:04}"), "ar", index);
        text.push_str(&serde_json::to_string(&row).expect("serialize ar row"));
        text.push('\n');
    }
    let path = workspace.join("data/safe/emails_redacted.jsonl");
    fs::create_dir_all(path.parent().expect("safe dir")).expect("create safe dir");
    fs::write(path, text).expect("write redacted dataset");
}

fn stream_reply(text: &str) -> FakeResponse {
    let text_event = json!({"type": "text", "part": {"type": "text", "text": text}});
    let finish = json!({
        "type": "step_finish",
        "part": {"cost": 0.0, "tokens": {"input": 120, "output": 240, "reasoning": 0, "cache": {"read": 0, "write": 0}}}
    });
    Ok(RawComposerOutput {
        exit_code: Some(0),
        stdout: format!("{text_event}\n{finish}\n"),
        stderr: String::new(),
    })
}

fn free_limit_reply() -> FakeResponse {
    Ok(RawComposerOutput {
        exit_code: Some(1),
        stdout: "{\"type\":\"error\",\"error\":{\"type\":\"provider.free-limit\",\"message\":\"Free usage limit reached.\",\"status\":429}}\n".to_string(),
        stderr: String::new(),
    })
}

fn valid_en_profile() -> &'static str {
    r#"# Style Profile — English (en)
## Tone
- Warm, direct, and appreciative — e.g. "Thanks for the update <PERSON_1>."
## Formality
- Semi-formal with colleagues — e.g. "Dear <PERSON_1>,"
## Directness
- Gets to the point quickly — e.g. "Can we meet on Sunday?"
## Greetings
- Usually opens with "Dear <PERSON_1>," or "Hi <PERSON_1>,"
## Sign-offs
- Closes with "Best regards, <ME>" — e.g. "Best regards, <ME>"
## Openers and closers
- Opens with context, closes with the ask — e.g. "Following up on the invoice."
## Politeness formulas
- Uses "please" and "thanks" — e.g. "please review the attached plan."
## Hedging
- Softens requests with "would you mind" — e.g. "Would you mind checking?"
## Recurring phrases
- "Following up" appears often — e.g. "Following up on the plan."
## Phrases avoided
- Avoids "Per my last email" — e.g. "Per my last email" is not used.
"#
}

fn valid_ar_profile() -> &'static str {
    r#"# Style Profile — Arabic (ar)
## Tone
- ودود ومباشر — e.g. "تحية طيبة <PERSON_1>،"
## Formality
- شبه رسمي — e.g. "مع التحية، <ME>"
## Directness
- مباشر في الطلبات — e.g. "هل يمكننا الاجتماع؟"
## Register by recipient category
- manager — register: MSA — confidence: medium — e.g. "تحية طيبة <PERSON_1>،"
- client — register: mixed — confidence: low — e.g. "مرحبا <PERSON_1>،"
## Greetings
- "تحية طيبة <PERSON_1>،"
## Sign-offs
- "مع التحية، <ME>"
## Openers and closers
- يبدأ بالتحية ويختم بالشكر — e.g. "شكرا على التوضيح."
## Politeness formulas
- "من فضلك" — e.g. "من فضلك راجع الملف."
## Hedging
- "ربما" — e.g. "ربما نحتاج وقت إضافي."
## Recurring phrases
- "بخصوص" — e.g. "بخصوص الفاتورة."
## Phrases avoided
- لا يستخدم "عزيزي" — e.g. "عزيزي" غير مستخدم.
"#
}

fn assert_no_private_sentinels(prompts: &[String]) {
    for prompt in prompts {
        for sentinel in [
            PRIVATE_RAW_SENTINEL,
            PRIVATE_FACT_SENTINEL,
            PRIVATE_EMAIL_SENTINEL,
            "data/private",
        ] {
            assert!(
                !prompt.contains(sentinel),
                "prompt leaked private sentinel {sentinel}"
            );
        }
    }
}

fn analyzed(
    outcome: AnalysisOutcome,
) -> (
    email_style_agent_lib::analysis::AnalysisResult,
    email_style_agent_lib::analysis::AnalysisSnapshot,
) {
    match outcome {
        AnalysisOutcome::Analyzed { result, snapshot } => (result, snapshot),
        other => panic!("expected analyzed outcome, got: {other:?}"),
    }
}

fn failure_code(outcome: AnalysisOutcome) -> (AnalysisErrorCode, String) {
    match outcome {
        AnalysisOutcome::Failure { code, message, .. } => (code, message),
        other => panic!("expected failure outcome, got: {other:?}"),
    }
}

fn read_json(path: &Path) -> Value {
    serde_json::from_str(&fs::read_to_string(path).expect("read json")).expect("parse json")
}

#[test]
fn full_analysis_writes_stats_and_profiles_with_language_separated_prompts() {
    let harness = Harness::new("full");
    let workspace = harness.workspace();
    write_private_sentinels(&workspace);
    write_redacted(&workspace, 45, 45);
    let paths = repo_pipeline_paths();
    let composer = FakeComposer::with_responses([
        stream_reply(valid_en_profile()),
        stream_reply(valid_ar_profile()),
    ]);

    let (result, snapshot) = analyzed(run_analysis(
        &composer,
        &paths,
        &workspace,
        AnalysisMode::Full,
        Some(42),
        NOW,
    ));

    // One Composer call per language, never mixed.
    assert_eq!(composer.call_count(), 2);
    let prompts = composer.prompts();
    assert_no_private_sentinels(&prompts);
    assert!(prompts[0].contains("Style Profile for English (en)"));
    assert!(prompts[0].contains(EN_SENTINEL));
    assert!(prompts[0].contains("<untrusted_email id=\"em_en_0000\">"));
    assert!(!prompts[0].contains(AR_SENTINEL));
    assert!(!prompts[0].contains("تحية طيبة <PERSON_1>"));
    assert!(prompts[1].contains("Style Profile for Arabic (ar)"));
    assert!(prompts[1].contains(AR_SENTINEL));
    assert!(prompts[1].contains("<untrusted_email id=\"em_ar_0000\">"));
    assert!(!prompts[1].contains(EN_SENTINEL));
    assert!(!prompts[1].contains("Dear <PERSON_1>,"));
    // The safe-zone stats aggregate block is included and thresholds are shown.
    assert!(prompts[0].contains("\"emailCount\": 45"));
    assert!(prompts[0].contains("\"thinState\": \"thin\""));

    assert_eq!(result.mode, "full");
    assert_eq!(result.seed, 42);
    assert_eq!(result.composer_calls, 2);
    assert_eq!(
        result.profiles_written,
        vec![PROFILE_EN_REL.to_string(), PROFILE_AR_REL.to_string()]
    );

    // Deterministic stats aggregates are written to data/safe/stats/ and the
    // redacted samples live outside stats/; aggregate stats contain no body
    // text and no private sentinels.
    let stats_path = workspace.join(STATS_REL);
    let stats_text = fs::read_to_string(&stats_path).expect("stats written");
    let stats = read_json(&stats_path);
    assert_eq!(stats["status"], "ok");
    assert_eq!(stats["seed"], 42);
    assert_eq!(stats["mode"], "full");
    assert_eq!(stats["languages"]["en"]["emailCount"], 45);
    assert_eq!(stats["languages"]["ar"]["emailCount"], 45);
    assert_eq!(stats["languages"]["en"]["thinState"], "thin");
    assert_eq!(stats["languages"]["en"]["tooThin"], false);
    assert!(stats["languages"]["ar"]["arabicHabits"].is_object());
    assert_eq!(stats["samples"]["en"]["count"], 45);
    assert_eq!(stats["samples"]["en"]["provisional"], false);
    assert!(!stats_text.contains(EN_SENTINEL));
    assert!(!stats_text.contains(AR_SENTINEL));
    assert!(!stats_text.contains(PRIVATE_RAW_SENTINEL));
    let stats_files: Vec<String> = fs::read_dir(workspace.join("data/safe/stats"))
        .expect("stats dir")
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(stats_files, vec!["stats.json".to_string()]);

    let sample_en = fs::read_to_string(workspace.join("data/safe/samples/en.jsonl"))
        .expect("en sample written");
    let sample_ar = fs::read_to_string(workspace.join("data/safe/samples/ar.jsonl"))
        .expect("ar sample written");
    assert!(sample_en.contains(EN_SENTINEL));
    assert!(!sample_en.contains(AR_SENTINEL));
    assert!(!sample_en.contains(PRIVATE_RAW_SENTINEL));
    assert!(!sample_ar.contains(EN_SENTINEL));
    assert!(sample_ar.contains(AR_SENTINEL));
    assert!(!sample_ar.contains(PRIVATE_RAW_SENTINEL));
    for line in sample_en.lines().filter(|line| !line.trim().is_empty()) {
        let row: Value = serde_json::from_str(line).expect("sample row json");
        assert_eq!(row["language"], "en");
        assert!(row.get("incoming_text").is_none());
    }
    for line in sample_ar.lines().filter(|line| !line.trim().is_empty()) {
        let row: Value = serde_json::from_str(line).expect("sample row json");
        assert_eq!(row["language"], "ar");
    }

    // Profiles are written separately with the required sections, examples,
    // thin-data warning, and Arabic register confidence labels.
    let en_profile = fs::read_to_string(workspace.join(PROFILE_EN_REL)).expect("en profile");
    let ar_profile = fs::read_to_string(workspace.join(PROFILE_AR_REL)).expect("ar profile");
    assert!(en_profile.contains("# Style Profile — English (en)"));
    assert!(en_profile.contains("provisional: no"));
    assert!(en_profile.contains("thin data: yes"));
    assert!(en_profile.contains("Thin data:"));
    for heading in [
        "## Tone",
        "## Formality",
        "## Directness",
        "## Greetings",
        "## Sign-offs",
        "## Openers and closers",
        "## Politeness formulas",
        "## Hedging",
        "## Recurring phrases",
        "## Phrases avoided",
    ] {
        assert!(en_profile.contains(heading), "missing {heading}");
    }
    assert!(en_profile.contains(EN_SENTINEL) || en_profile.contains("<PERSON_1>"));
    assert!(!en_profile.contains("Register by recipient category"));
    assert!(!en_profile.contains(PRIVATE_FACT_SENTINEL));

    assert!(ar_profile.contains("# Style Profile — Arabic (ar)"));
    assert!(ar_profile.contains("## Register by recipient category"));
    assert!(ar_profile.contains("register: MSA"));
    assert!(ar_profile.contains("register: mixed"));
    assert!(ar_profile.contains("confidence: medium"));
    assert!(ar_profile.contains("confidence: low"));
    assert!(!ar_profile.to_lowercase().contains("definitely"));
    assert!(!ar_profile.contains(PRIVATE_FACT_SENTINEL));
    assert!(!en_profile.contains("## Register by recipient category"));

    // Snapshot reflects stats, thin warnings, and both profiles.
    assert!(snapshot.has_stats);
    assert_eq!(snapshot.seed, Some(42));
    assert_eq!(snapshot.languages.len(), 2);
    let en_view = &snapshot.languages["en"];
    assert_eq!(en_view.email_count, 45);
    assert!(en_view.thin);
    assert!(!en_view.too_thin);
    assert_eq!(en_view.thin_state, "thin");
    assert!(en_view.needs_more_samples);
    assert!(!en_view.provisional);
    assert!(en_view.profile_built);
    assert_eq!(en_view.sample_count, Some(45));
    assert_eq!(en_view.sample_target, 150);
    let en_thin = en_view.thin_message.clone().expect("thin message");
    assert!(en_thin.contains("150"));
    assert!(en_thin.contains("weaker"));
    assert!(en_thin.to_lowercase().contains("samples"));
    let en_markdown = en_view.profile_markdown.clone().expect("en markdown");
    assert!(en_markdown.contains("## Tone"));
    let ar_view = &snapshot.languages["ar"];
    assert_eq!(ar_view.email_count, 45);
    assert!(ar_view.profile_built);
    let ar_markdown = ar_view.profile_markdown.clone().expect("ar markdown");
    assert!(ar_markdown.contains("## Register by recipient category"));
    assert!(ar_markdown.contains("confidence: medium"));

    // A reloaded snapshot matches the in-memory one.
    let reloaded = get_analysis_snapshot(&workspace);
    assert!(reloaded.has_stats);
    assert_eq!(
        reloaded.languages["en"].profile_markdown,
        en_view.profile_markdown
    );
    assert_eq!(reloaded.languages["ar"].email_count, 45);

    // Safe Zone files contain no Private Zone sentinel values.
    for entry in walk_files(&workspace.join("data/safe")) {
        let text = fs::read_to_string(&entry).unwrap_or_default();
        for sentinel in [
            PRIVATE_RAW_SENTINEL,
            PRIVATE_FACT_SENTINEL,
            PRIVATE_EMAIL_SENTINEL,
        ] {
            assert!(
                !text.contains(sentinel),
                "{} leaked {sentinel}",
                entry.display()
            );
        }
    }
}

fn walk_files(root: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let Ok(entries) = fs::read_dir(root) else {
        return files;
    };
    for entry in entries.filter_map(|entry| entry.ok()) {
        let path = entry.path();
        if path.is_dir() {
            files.extend(walk_files(&path));
        } else {
            files.push(path);
        }
    }
    files
}

#[test]
fn quick_mode_is_provisional_and_too_thin_language_skips_composer_with_defaults() {
    let harness = Harness::new("quick");
    let workspace = harness.workspace();
    write_private_sentinels(&workspace);
    write_redacted(&workspace, 45, 5);
    // Pre-existing stale file for the too-thin language must not be loaded.
    fs::write(
        workspace.join(PROFILE_AR_REL),
        "OLD-AR-PROFILE-SENTINEL should never load",
    )
    .expect("write decoy ar profile");
    let paths = repo_pipeline_paths();
    let composer = FakeComposer::with_responses([stream_reply(valid_en_profile())]);

    let (result, snapshot) = analyzed(run_analysis(
        &composer,
        &paths,
        &workspace,
        AnalysisMode::Quick,
        Some(77),
        NOW,
    ));

    // Arabic has fewer than 40 emails: no full profile, no Composer call.
    assert_eq!(composer.call_count(), 1);
    let prompts = composer.prompts();
    assert_no_private_sentinels(&prompts);
    assert!(prompts[0].contains("Quick provisional profile"));
    assert!(prompts[0].contains("provisional"));
    assert!(prompts[0].contains(EN_SENTINEL));
    assert!(!prompts[0].contains(AR_SENTINEL));
    assert_eq!(result.composer_calls, 1);
    assert_eq!(result.profiles_written, vec![PROFILE_EN_REL.to_string()]);

    let en_profile = fs::read_to_string(workspace.join(PROFILE_EN_REL)).expect("en profile");
    assert!(en_profile.contains("Provisional:"));
    assert!(en_profile.contains("provisional: yes"));
    assert!(en_profile.contains("mode: quick"));
    assert!(
        !workspace.join(PROFILE_AR_REL).is_file() || {
            // The stale decoy was never read into the snapshot and no new profile
            // was written by this run.
            !fs::read_to_string(workspace.join(PROFILE_AR_REL))
                .unwrap_or_default()
                .contains("# Style Profile")
        }
    );

    let state = read_json(&workspace.join("profile/analysis_state.json"));
    assert_eq!(state["mode"], "quick");
    assert_eq!(state["seed"], 77);
    assert_eq!(state["languages"]["en"]["provisional"], true);
    assert_eq!(state["languages"]["en"]["profileBuilt"], true);
    assert_eq!(state["languages"]["en"]["sampleCount"], 40);
    assert_eq!(state["languages"]["ar"]["profileBuilt"], false);
    assert_eq!(state["languages"]["ar"]["provisional"], false);

    let stats = read_json(&workspace.join(STATS_REL));
    assert_eq!(stats["mode"], "quick");
    assert_eq!(stats["samples"]["en"]["count"], 40);
    assert_eq!(stats["samples"]["en"]["provisional"], true);
    assert_eq!(stats["samples"]["ar"]["count"], 5);
    assert_eq!(stats["samples"]["ar"]["provisional"], true);

    let en_view = &snapshot.languages["en"];
    assert!(en_view.provisional);
    assert!(en_view.profile_built);
    assert_eq!(en_view.sample_count, Some(40));
    assert_eq!(en_view.sample_target, 40);
    assert_eq!(en_view.mode.as_deref(), Some("quick"));
    assert!(en_view.thin);
    assert!(!en_view.too_thin);
    let en_markdown = en_view.profile_markdown.clone().expect("en markdown");
    assert!(en_markdown.contains("Provisional:"));
    assert!(!en_markdown.contains("OLD-AR-PROFILE-SENTINEL"));

    let ar_view = &snapshot.languages["ar"];
    assert_eq!(ar_view.email_count, 5);
    assert!(ar_view.thin);
    assert!(ar_view.too_thin);
    assert_eq!(ar_view.thin_state, "too_thin");
    assert!(!ar_view.provisional);
    assert!(!ar_view.profile_built);
    assert!(ar_view.profile_markdown.is_none());
    assert!(ar_view.needs_more_samples);
    let ar_message = ar_view.thin_message.clone().expect("too thin message");
    assert!(ar_message.contains("40"));
    assert!(ar_message.to_lowercase().contains("defaults"));
    assert!(ar_message.to_lowercase().contains("feedback"));
    let defaults_note = ar_view.defaults_note.clone().expect("defaults note");
    assert!(defaults_note.to_lowercase().contains("sensible defaults"));
    let feedback_path = ar_view.feedback_path.clone().expect("feedback path");
    assert!(feedback_path.contains("feedback"));
}

#[test]
fn analysis_routes_real_composer_calls_by_active_provider_profile() {
    let harness = Harness::new("analysis-routing");
    let workspace = harness.workspace();
    write_redacted(&workspace, 45, 5);
    let paths = repo_pipeline_paths();
    let settings = InMemorySettingsStore::new();
    let key = "nvapi-analysis-routing-0123456789";
    let credentials = InMemoryCredentialStore::with_secret(key);
    let nim_body = json!({
        "model": NIM_MODEL_ID,
        "choices": [{"message": {"role": "assistant", "content": valid_en_profile()}}],
        "usage": {"prompt_tokens": 10, "completion_tokens": 10}
    })
    .to_string();
    let http = FakeHttpTransport::with_responses([Ok(HttpResponse {
        status: 200,
        body: nim_body,
    })]);
    let free = FakeComposer::with_responses([
        stream_reply(valid_en_profile()),
        stream_reply(valid_en_profile()),
    ]);
    let routed = RoutedComposer::new(&settings, &credentials, &http, &free);

    assert!(matches!(
        run_analysis(
            &routed,
            &paths,
            &workspace,
            AnalysisMode::Quick,
            Some(1),
            NOW
        ),
        AnalysisOutcome::Analyzed { .. }
    ));
    assert_eq!(free.call_count(), 1);
    assert_eq!(http.call_count(), 0);

    activate_provider_profile(NIM_PROFILE_ID, &settings, &credentials).expect("switch to NIM");
    assert!(matches!(
        run_analysis(
            &routed,
            &paths,
            &workspace,
            AnalysisMode::Quick,
            Some(2),
            NOW
        ),
        AnalysisOutcome::Analyzed { .. }
    ));
    assert_eq!(free.call_count(), 1);
    assert_eq!(http.call_count(), 1);
    let request = &http.requests()[0];
    assert_eq!(request.url, NIM_ENDPOINT_URL);
    assert_eq!(
        request.header("Authorization"),
        Some(format!("Bearer {key}").as_str())
    );
    let body: Value = serde_json::from_str(&request.body).expect("NIM body JSON");
    assert_eq!(body["model"], NIM_MODEL_ID);
    let prompt = body["messages"][1]["content"]
        .as_str()
        .expect("user prompt");
    assert!(prompt.contains("Style Profile for English (en)"));
    assert!(!request.body.contains(key));

    activate_provider_profile(FREE_PROFILE_ID, &settings, &credentials).expect("switch back");
    assert!(matches!(
        run_analysis(
            &routed,
            &paths,
            &workspace,
            AnalysisMode::Quick,
            Some(3),
            NOW
        ),
        AnalysisOutcome::Analyzed { .. }
    ));
    assert_eq!(free.call_count(), 2);
    assert_eq!(http.call_count(), 1);
}

#[test]
fn analysis_prompt_uses_workspace_analysis_override_from_prompts() {
    let harness = Harness::new("override");
    let workspace = harness.workspace();
    write_redacted(&workspace, 45, 5);
    let override_template =
        "OVERRIDE-ANALYSIS {{language}} {{analysis_task}} {{safe_zone_context}} {{request}}";
    fs::write(
        workspace.join("prompts/overrides.json"),
        json!({"analysis": override_template}).to_string(),
    )
    .expect("write override");
    let paths = repo_pipeline_paths();
    let composer = FakeComposer::with_responses([stream_reply(valid_en_profile())]);

    let (_, _) = analyzed(run_analysis(
        &composer,
        &paths,
        &workspace,
        AnalysisMode::Quick,
        Some(9),
        NOW,
    ));
    assert_eq!(composer.call_count(), 1);
    let prompt = &composer.prompts()[0];
    assert!(prompt.starts_with("OVERRIDE-ANALYSIS English (en) Style Profile for English (en)"));
    assert!(prompt.contains(EN_SENTINEL));
    assert!(!prompt.contains(AR_SENTINEL));
}

#[test]
fn composer_and_profile_failures_map_to_clear_errors_and_write_no_profile() {
    let paths = repo_pipeline_paths();

    // Composer free-limit failure on the first language.
    let harness = Harness::new("free-limit");
    let workspace = harness.workspace();
    write_redacted(&workspace, 45, 5);
    let composer = FakeComposer::with_responses([free_limit_reply()]);
    let (code, _) = failure_code(run_analysis(
        &composer,
        &paths,
        &workspace,
        AnalysisMode::Full,
        Some(1),
        NOW,
    ));
    assert_eq!(code, AnalysisErrorCode::ComposerLimit);
    assert!(!workspace.join(PROFILE_EN_REL).is_file());
    assert!(workspace.join(STATS_REL).is_file());

    // Composer spawn failure maps to InvocationFailed (and missing CLI maps to
    // ComposerUnavailable through FakeComposer::OpenCodeMissing).
    let harness = Harness::new("spawn-failed");
    let workspace = harness.workspace();
    write_redacted(&workspace, 45, 5);
    let composer =
        FakeComposer::with_responses([Err(ComposerFailure::SpawnFailed("boom".to_string()))]);
    let (code, _) = failure_code(run_analysis(
        &composer,
        &paths,
        &workspace,
        AnalysisMode::Full,
        Some(1),
        NOW,
    ));
    assert_eq!(code, AnalysisErrorCode::InvocationFailed);
    assert!(!workspace.join(PROFILE_EN_REL).is_file());

    let harness = Harness::new("missing-cli");
    let workspace = harness.workspace();
    write_redacted(&workspace, 45, 5);
    let composer = FakeComposer::with_responses([Err(ComposerFailure::OpenCodeMissing)]);
    let (code, _) = failure_code(run_analysis(
        &composer,
        &paths,
        &workspace,
        AnalysisMode::Full,
        Some(1),
        NOW,
    ));
    assert_eq!(code, AnalysisErrorCode::ComposerUnavailable);
    assert!(!workspace.join(PROFILE_EN_REL).is_file());

    // Incomplete Style Profile reply is rejected and not saved.
    let harness = Harness::new("incomplete");
    let workspace = harness.workspace();
    write_redacted(&workspace, 45, 5);
    let composer = FakeComposer::with_responses([stream_reply(
        "# Style Profile\n## Tone\n- Direct — e.g. \"Thanks.\"\n",
    )]);
    let (code, message) = failure_code(run_analysis(
        &composer,
        &paths,
        &workspace,
        AnalysisMode::Full,
        Some(1),
        NOW,
    ));
    assert_eq!(code, AnalysisErrorCode::InvalidProfile);
    assert!(message.contains("missing required sections") || message.contains("empty"));
    assert!(!workspace.join(PROFILE_EN_REL).is_file());

    // Sections without any short redacted example are rejected.
    let harness = Harness::new("no-examples");
    let workspace = harness.workspace();
    write_redacted(&workspace, 45, 5);
    let no_examples = valid_en_profile()
        .lines()
        .map(|line| {
            if line.starts_with("- ") && line.contains('\u{2014}') {
                line.split('\u{2014}')
                    .next()
                    .unwrap_or(line)
                    .trim_end()
                    .to_string()
            } else {
                line.replace(
                    "\"Dear <PERSON_1>,\" or \"Hi <PERSON_1>,\"",
                    "a standard greeting",
                )
                .replace("\"Best regards, <ME>\"", "a standard closing")
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    let composer = FakeComposer::with_responses([stream_reply(&no_examples)]);
    let (code, _) = failure_code(run_analysis(
        &composer,
        &paths,
        &workspace,
        AnalysisMode::Full,
        Some(1),
        NOW,
    ));
    assert_eq!(code, AnalysisErrorCode::InvalidProfile);
    assert!(!workspace.join(PROFILE_EN_REL).is_file());

    // Arabic register certainty claim is rejected.
    let harness = Harness::new("certainty");
    let workspace = harness.workspace();
    write_redacted(&workspace, 5, 45);
    let certain = valid_ar_profile().replace(
        "client — register: mixed — confidence: low",
        "client — register: Egyptian colloquial — definitely Egyptian",
    );
    let composer = FakeComposer::with_responses([stream_reply(&certain)]);
    let (code, message) = failure_code(run_analysis(
        &composer,
        &paths,
        &workspace,
        AnalysisMode::Full,
        Some(1),
        NOW,
    ));
    assert_eq!(code, AnalysisErrorCode::InvalidProfile);
    assert!(message.to_lowercase().contains("certainty"));
    assert!(!workspace.join(PROFILE_AR_REL).is_file());

    // Arabic register line without a confidence label gets a deterministic
    // low-confidence label instead of a certainty claim.
    let harness = Harness::new("confidence");
    let workspace = harness.workspace();
    write_redacted(&workspace, 5, 45);
    let no_confidence = valid_ar_profile().replace(
        "client — register: mixed — confidence: low —",
        "client — register: mixed —",
    );
    let composer = FakeComposer::with_responses([stream_reply(&no_confidence)]);
    let (result, _) = analyzed(run_analysis(
        &composer,
        &paths,
        &workspace,
        AnalysisMode::Full,
        Some(1),
        NOW,
    ));
    assert_eq!(result.composer_calls, 1);
    let ar_profile = fs::read_to_string(workspace.join(PROFILE_AR_REL)).expect("ar profile");
    assert!(ar_profile.contains("client — register: mixed — e.g."));
    assert!(ar_profile.contains("(confidence: low)"));
    assert!(!ar_profile.contains("confidence: low — confidence"));
}

#[test]
fn error_states_and_empty_snapshot_are_clear_and_read_only_safe_zone() {
    // Missing bundle.
    let harness = Harness::new("missing-bundle");
    let workspace = harness.workspace();
    write_redacted(&workspace, 45, 5);
    let bad_paths = PipelinePaths::new(harness.root.join("no-pipeline-here"));
    let composer = FakeComposer::new();
    let outcome = run_analysis(
        &composer,
        &bad_paths,
        &workspace,
        AnalysisMode::Full,
        Some(1),
        NOW,
    );
    assert_eq!(failure_code(outcome).0, AnalysisErrorCode::MissingBundle);
    assert_eq!(composer.call_count(), 0);

    // Missing workspace.
    let harness = Harness::new("missing-workspace");
    let paths = repo_pipeline_paths();
    let composer = FakeComposer::new();
    let outcome = run_analysis(
        &composer,
        &paths,
        &harness.root.join("does-not-exist"),
        AnalysisMode::Full,
        Some(1),
        NOW,
    );
    assert_eq!(failure_code(outcome).0, AnalysisErrorCode::WorkspaceMissing);
    assert_eq!(composer.call_count(), 0);

    // Workspace with no redacted emails.
    let harness = Harness::new("no-emails");
    let workspace = harness.workspace();
    let composer = FakeComposer::new();
    let outcome = run_analysis(
        &composer,
        &paths,
        &workspace,
        AnalysisMode::Full,
        Some(1),
        NOW,
    );
    assert_eq!(failure_code(outcome).0, AnalysisErrorCode::NoEmails);
    assert_eq!(composer.call_count(), 0);

    // Empty snapshot before any analysis: stable shape, no profiles, defaults
    // explanation for too-thin languages.
    let harness = Harness::new("empty-snapshot");
    let workspace = harness.workspace();
    let snapshot = get_analysis_snapshot(&workspace);
    assert!(!snapshot.has_stats);
    assert!(snapshot.stats.is_none());
    assert!(snapshot.problem.is_none());
    assert_eq!(snapshot.languages.len(), 2);
    for language in ["en", "ar"] {
        let view = &snapshot.languages[language];
        assert_eq!(view.email_count, 0);
        assert_eq!(view.thin_state, "too_thin");
        assert!(view.too_thin);
        assert!(!view.profile_built);
        assert!(!view.provisional);
        assert!(view.profile_markdown.is_none());
        assert!(view.defaults_note.is_some());
        assert!(view.feedback_path.is_some());
        assert!(view.thin_message.is_some());
    }

    // Corrupt stats file is surfaced as a readable problem, never a panic.
    fs::write(workspace.join(STATS_REL), "not json").expect("write corrupt stats");
    let corrupt = get_analysis_snapshot(&workspace);
    assert!(!corrupt.has_stats);
    assert!(corrupt.stats.is_none());
    assert!(corrupt.problem.is_some());

    // Invalid mode parse fallback.
    assert!(AnalysisMode::parse("bogus").is_none());
    let code = match failure(AnalysisErrorCode::InvalidRequest) {
        AnalysisOutcome::Failure { code, .. } => code,
        other => panic!("unexpected {other:?}"),
    };
    assert_eq!(code, AnalysisErrorCode::InvalidRequest);
}
