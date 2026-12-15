//! Workflow-seam contract tests for the Draft screen (ticket 14).
//!
//! Uses temporary Workspaces, the real embedded CPython 3.13.17 interpreter,
//! FakeComposer for every Composer call, deterministic fake embedder mode for
//! retrieval, synthetic Safe Zone profile fixtures, and Private Zone sentinel
//! files proving no Private Zone values enter prompts or persisted Safe Zone
//! files.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use email_style_agent_lib::composer::RawComposerOutput;
use email_style_agent_lib::credential_store::InMemoryCredentialStore;
use email_style_agent_lib::draft::{
    AcceptedSuggestion, DraftErrorCode, DraftOutcome, DraftRequestInput, DraftSnapshot,
    DraftTypeOption, generate_draft, get_draft_snapshot,
};
use email_style_agent_lib::index::{BuildIndexOutcome, EmbedderMode, build_index};
use email_style_agent_lib::nim::{HttpResponse, NIM_ENDPOINT_URL, NIM_MODEL_ID, TransportError};
use email_style_agent_lib::pipeline::{PipelineMode, PipelinePaths, resolve_pipeline_root};
use email_style_agent_lib::provider_profiles::{
    FREE_PROFILE_ID, InMemorySettingsStore, NIM_PROFILE_ID, activate_provider_profile,
};
use email_style_agent_lib::provider_routing::RoutedComposer;
use email_style_agent_lib::restore::{RestoreSnapshotOutcome, get_restore_snapshot};
use email_style_agent_lib::testing::{FakeComposer, FakeHttpTransport, FakeResponse};
use serde_json::{Value, json};

static COUNTER: AtomicU64 = AtomicU64::new(0);

const NOW: &str = "2026-12-15T12:00:00Z";
const PRIVATE_RAW_SENTINEL: &str = "PRIVATE-RAW-SENTINEL-9001";
const PRIVATE_FACT_SENTINEL: &str = "PRIVATE-FACT-SENTINEL-9002";
const PRIVATE_NAME_SENTINEL: &str = "Zylophone Private";
const PRIVATE_EMAIL_SENTINEL: &str = "raw-secret-sentinel@example.org";
const PRIVATE_PHONE_SENTINEL: &str = "+20 10 9999 8888";
const PRIVATE_AMOUNT_SENTINEL: &str = "5,000 EGP";
const PRIVATE_DATE_SENTINEL: &str = "12 March 2026";

const EN_STYLE_SENTINEL: &str = "EN-STYLE-SENTINEL-1101";
const AR_STYLE_SENTINEL: &str = "AR-STYLE-SENTINEL-1102";
const EN_TYPE_SENTINEL: &str = "EN-TYPE-SENTINEL-1201";
const AR_TYPE_SENTINEL: &str = "AR-TYPE-SENTINEL-1202";
const EN_PEOPLE_SENTINEL: &str = "EN-PEOPLE-SENTINEL-1301";
const OTHER_PEOPLE_SENTINEL: &str = "OTHER-PEOPLE-SENTINEL-1302";
const EN_LESSONS_SENTINEL: &str = "EN-LESSONS-SENTINEL-1401";
const RECIPIENTS_SENTINEL: &str = "RECIPIENTS-SHARED-SENTINEL-1501";
const EN_EXEMPLAR_SENTINEL: &str = "EN-EXEMPLAR-SENTINEL-1601";
const AR_EXEMPLAR_SENTINEL: &str = "AR-EXEMPLAR-SENTINEL-1602";
const SCHED_EXEMPLAR_SENTINEL: &str = "SCHED-EXEMPLAR-SENTINEL-1603";

const CURATED_SIGNATURE_EN: &str = "Best,\n<ME>\n<ORG_1>";

struct Harness {
    root: PathBuf,
}

impl Harness {
    fn new(label: &str) -> Self {
        let root = std::env::temp_dir()
            .join("email-style-agent-draft-tests")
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
            "data/private/review",
            "data/private/drafts",
            "data/safe/stats",
            "profile/email_types",
            "prompts",
            "feedback",
            "drafts",
            "tests",
        ] {
            fs::create_dir_all(ws.join(relative)).expect("create workspace dir");
        }
        ws
    }

    fn cache(&self) -> PathBuf {
        self.root.join("cache")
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

fn composer_text(text: &str) -> FakeResponse {
    let line = json!({
        "type": "text",
        "part": {"type": "text", "text": text}
    });
    Ok(RawComposerOutput {
        exit_code: Some(0),
        stdout: format!("{}\n", line),
        stderr: String::new(),
    })
}

const ROUTING_TEST_KEY: &str = "nvapi-routing-secret-0123456789abcdef";

fn nim_success_body(text: &str) -> String {
    json!({
        "id": "chatcmpl-routing",
        "model": NIM_MODEL_ID,
        "choices": [{"index": 0, "message": {"role": "assistant", "content": text}}],
        "usage": {"prompt_tokens": 20, "completion_tokens": 30}
    })
    .to_string()
}

fn write_json(path: &Path, value: &Value) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create parent");
    }
    fs::write(
        path,
        format!("{}\n", serde_json::to_string_pretty(value).expect("json")),
    )
    .expect("write json");
}

fn write_jsonl(path: &Path, rows: &[Value]) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create parent");
    }
    let mut text = String::new();
    for row in rows {
        text.push_str(&serde_json::to_string(row).expect("row"));
        text.push('\n');
    }
    fs::write(path, text).expect("write jsonl");
}

fn make_record(
    id: &str,
    language: &str,
    email_type: &str,
    subject: &str,
    body: &str,
    greeting: &str,
    signoff: &str,
    recipient_alias: &str,
    recipient_category: &str,
) -> Value {
    json!({
        "id": id,
        "thread_id": format!("thr_{id}"),
        "date": "2026-11-20T09:00:00+00:00",
        "language": language,
        "type": email_type,
        "recipient_category": recipient_category,
        "recipient_alias": recipient_alias,
        "tone": "neutral",
        "subject": subject,
        "greeting": greeting,
        "body": body,
        "signoff": signoff,
        "is_reply": false,
        "incoming_text": "",
        "length_words": body.split_whitespace().count(),
        "source_id": "src_outlook_0001"
    })
}

fn seed_safe_zone(workspace: &Path) {
    // Learning rows: English payment/client (8) + Arabic payment (2) +
    // English scheduling (2) so <3 variations can be exercised.
    let mut rows: Vec<Value> = Vec::new();
    for index in 0..8 {
        rows.push(make_record(
            &format!("em_en_pay_{index}"),
            "en",
            "payment",
            &format!("{EN_EXEMPLAR_SENTINEL} invoice summary {index}"),
            &format!("Synthetic invoice summary for vendor account {index} requires careful review by the billing unit before closing the monthly file."),
            "Hi <PERSON_1>,",
            "Best,",
            "rcpt_client_a",
            "client",
        ));
    }
    for index in 0..2 {
        rows.push(make_record(
            &format!("em_ar_pay_{index}"),
            "ar",
            "payment",
            &format!("{AR_EXEMPLAR_SENTINEL} فاتورة {index}"),
            "يرجى مراجعة الفاتورة وإرسال الإيصال قبل الموعد المحدد للعميل.",
            "مرحبا <PERSON_1>،",
            "مع التحية،",
            "rcpt_client_a",
            "client",
        ));
    }
    for index in 0..2 {
        rows.push(make_record(
            &format!("em_en_sched_{index}"),
            "en",
            "scheduling",
            &format!("{SCHED_EXEMPLAR_SENTINEL} meeting schedule {index}"),
            "Please review the meeting schedule and confirm availability for the planning call next week.",
            "Hi <PERSON_1>,",
            "Best,",
            "rcpt_client_a",
            "client",
        ));
    }
    write_jsonl(&workspace.join("data/safe/emails_redacted.jsonl"), &rows);
    write_jsonl(&workspace.join("data/safe/holdout_redacted.jsonl"), &[]);

    fs::write(
        workspace.join("profile/style_en.md"),
        format!("# Style Profile (English)\n{EN_STYLE_SENTINEL}\nTone: direct.\n"),
    )
    .expect("style en");
    fs::write(
        workspace.join("profile/style_ar.md"),
        format!("# Style Profile (Arabic)\n{AR_STYLE_SENTINEL}\n"),
    )
    .expect("style ar");
    fs::write(
        workspace.join("profile/email_types/payment_en.md"),
        format!("# Email type: payment (en)\n{EN_TYPE_SENTINEL}\n"),
    )
    .expect("type en");
    fs::write(
        workspace.join("profile/email_types/payment_ar.md"),
        format!("# Email type: payment (ar)\n{AR_TYPE_SENTINEL}\n"),
    )
    .expect("type ar");
    fs::write(
        workspace.join("profile/email_types/scheduling_en.md"),
        "# Email type: scheduling (en)\nScheduling notes.\n",
    )
    .expect("type sched en");
    fs::write(
        workspace.join("profile/recipients.md"),
        format!("# Recipient Categories\n{RECIPIENTS_SENTINEL}\n- client: direct and friendly.\n"),
    )
    .expect("recipients md");
    write_json(
        &workspace.join("profile/recipients_state.json"),
        &json!({
            "schema": 1,
            "categoryMap": {},
            "aliases": {
                "rcpt_client_a": {"category": "client", "status": "ok", "confidence": "high"},
                "rcpt_other_b": {"category": "vendor", "status": "ok", "confidence": "medium"}
            },
            "categories": [
                {"label": "client", "aliases": ["rcpt_client_a"], "aliasCount": 1, "emailCount": 12},
                {"label": "vendor", "aliases": ["rcpt_other_b"], "aliasCount": 1, "emailCount": 3}
            ]
        }),
    );
    write_json(
        &workspace.join("profile/people.json"),
        &json!({
            "schema": 1,
            "people": {
                "rcpt_client_a": {
                    "alias": "rcpt_client_a",
                    "language": "en",
                    "languages": {"en": 12},
                    "register": "semi-formal",
                    "greetingPattern": "Hi <PERSON>",
                    "signoffPattern": "Best",
                    "status": "ok",
                    "notes": [EN_PEOPLE_SENTINEL]
                },
                "rcpt_other_b": {
                    "alias": "rcpt_other_b",
                    "language": "en",
                    "languages": {"en": 3},
                    "register": "formal",
                    "notes": [OTHER_PEOPLE_SENTINEL]
                }
            }
        }),
    );
    fs::write(
        workspace.join("profile/lessons.md"),
        format!("# Lessons\n- {EN_LESSONS_SENTINEL}: keep it short and specific.\n"),
    )
    .expect("lessons");
    fs::write(
        workspace.join("profile/avoid_phrases.txt"),
        "I hope this email finds you well\nPlease do not hesitate to reach out\nأتمنى أن تكون بخير\n",
    )
    .expect("avoid phrases");
    fs::write(
        workspace.join("profile/signature_en.txt"),
        format!("{CURATED_SIGNATURE_EN}\n"),
    )
    .expect("signature en");
    fs::write(
        workspace.join("profile/signature_ar.txt"),
        "مع التحية،\n<ME>\n<ORG_1>\n",
    )
    .expect("signature ar");

    write_json(
        &workspace.join("profile/email_types_state.json"),
        &json!({
            "schema": 1,
            "types": [
                {
                    "id": "payment",
                    "label": "Payment / invoice",
                    "languages": {
                        "en": {
                            "language": "en",
                            "count": 8,
                            "share": 0.8,
                            "thin": false,
                            "whenUsed": "Payment emails.",
                            "markdownPath": "profile/email_types/payment_en.md",
                            "variations": [
                                {"id": "payment__en__v1", "name": "Short casual note", "description": "Short casual note description.", "share": 0.5, "count": 4, "skeleton": "Greeting: Hi <PERSON> -> Body: plain statement -> Sign-off: Best", "lengthP10": 8, "lengthP90": 45, "exampleIds": ["em_en_pay_0"]},
                                {"id": "payment__en__v2", "name": "Standard formal note", "description": "Standard formal note description.", "share": 0.3, "count": 3, "skeleton": "Greeting: Hi <PERSON> -> Body: plain statement -> Sign-off: Best", "lengthP10": 8, "lengthP90": 45, "exampleIds": ["em_en_pay_1"]},
                                {"id": "payment__en__v3", "name": "Detailed note", "description": "Detailed note description.", "share": 0.2, "count": 1, "skeleton": "Greeting: Hi <PERSON> -> Body: plain statement -> Sign-off: Best", "lengthP10": 8, "lengthP90": 45, "exampleIds": ["em_en_pay_2"]}
                            ]
                        },
                        "ar": {
                            "language": "ar",
                            "count": 2,
                            "share": 1.0,
                            "thin": true,
                            "whenUsed": "Payment emails.",
                            "markdownPath": "profile/email_types/payment_ar.md",
                            "variations": [
                                {"id": "payment__ar__v1", "name": "قصير", "description": "وصف", "share": 1.0, "count": 2, "skeleton": "Greeting -> Body -> Sign-off", "lengthP10": 5, "lengthP90": 25, "exampleIds": ["em_ar_pay_0"]}
                            ]
                        }
                    }
                },
                {
                    "id": "scheduling",
                    "label": "Scheduling / meeting",
                    "languages": {
                        "en": {
                            "language": "en",
                            "count": 2,
                            "share": 0.2,
                            "thin": true,
                            "whenUsed": "Scheduling emails.",
                            "markdownPath": "profile/email_types/scheduling_en.md",
                            "variations": [
                                {"id": "scheduling__en__s1", "name": "Short scheduling note", "description": "Short scheduling note description.", "share": 0.5, "count": 1, "skeleton": "Greeting -> Body -> Sign-off", "lengthP10": 8, "lengthP90": 45, "exampleIds": ["em_en_sched_0"]},
                                {"id": "scheduling__en__s2", "name": "Standard scheduling note", "description": "Standard scheduling note description.", "share": 0.5, "count": 1, "skeleton": "Greeting -> Body -> Sign-off", "lengthP10": 8, "lengthP90": 45, "exampleIds": ["em_en_sched_1"]}
                            ]
                        }
                    }
                }
            ],
            "typeFiles": [
                "profile/email_types/payment_en.md",
                "profile/email_types/payment_ar.md",
                "profile/email_types/scheduling_en.md"
            ]
        }),
    );
    write_json(
        &workspace.join("profile/weights.json"),
        &json!({
            "schema": 1,
            "updatedAt": NOW,
            "source": "observed_shares",
            "defaults": {"minShare": 0.1, "smoothing": "laplace"},
            "types": {
                "payment": {
                    "en": {
                        "totalEmails": 8,
                        "variations": {
                            "payment__en__v1": {"name": "Short casual note", "weight": 0.5, "observedShare": 0.5, "count": 4, "picks": 0, "recipientCategories": {"client": 0.2}},
                            "payment__en__v2": {"name": "Standard formal note", "weight": 0.3, "observedShare": 0.3, "count": 3, "picks": 0, "recipientCategories": {}},
                            "payment__en__v3": {"name": "Detailed note", "weight": 0.2, "observedShare": 0.2, "count": 1, "picks": 0, "recipientCategories": {"client": 0.8}}
                        }
                    },
                    "ar": {
                        "totalEmails": 2,
                        "variations": {
                            "payment__ar__v1": {"name": "قصير", "weight": 1.0, "observedShare": 1.0, "count": 2, "picks": 0, "recipientCategories": {}}
                        }
                    }
                },
                "scheduling": {
                    "en": {
                        "totalEmails": 2,
                        "variations": {
                            "scheduling__en__s1": {"name": "Short scheduling note", "weight": 0.6, "observedShare": 0.5, "count": 1, "picks": 0, "recipientCategories": {}},
                            "scheduling__en__s2": {"name": "Standard scheduling note", "weight": 0.4, "observedShare": 0.5, "count": 1, "picks": 0, "recipientCategories": {}}
                        }
                    }
                }
            }
        }),
    );
}

fn seed_private_sentinels(workspace: &Path) {
    fs::write(
        workspace.join("data/private/raw/secret.eml"),
        format!(
            "From: {PRIVATE_EMAIL_SENTINEL}\r\nSubject: {PRIVATE_RAW_SENTINEL}\r\n\r\n{PRIVATE_RAW_SENTINEL}\r\n"
        ),
    )
    .expect("private raw");
    write_json(
        &workspace.join("data/private/facts.json"),
        &json!({"realName": PRIVATE_FACT_SENTINEL, "amount": PRIVATE_AMOUNT_SENTINEL}),
    );
    fs::write(
        workspace.join("data/private/maps/names.txt"),
        format!("{PRIVATE_NAME_SENTINEL}\n{PRIVATE_RAW_SENTINEL}\n"),
    )
    .expect("names");
    write_json(
        &workspace.join("data/private/maps/identity_sources.json"),
        &json!({
            "schema": 1,
            "my_names": ["Synthetic Owner"],
            "display_names": [PRIVATE_NAME_SENTINEL],
            "local_parts": [],
            "signature_lines": [PRIVATE_NAME_SENTINEL],
            "domains": ["corp-synth.test"],
            "addresses": ["owner@corp-synth.test"],
            "own_addresses": ["owner@corp-synth.test"]
        }),
    );
}

fn seed_index(harness: &Harness, workspace: &Path, paths: &PipelinePaths) {
    let outcome = build_index(
        paths,
        workspace,
        &harness.cache(),
        EmbedderMode::Fake,
        NOW,
        |_| {},
    );
    match outcome {
        BuildIndexOutcome::Built { .. } => {}
        other => panic!("expected index built, got: {other:?}"),
    }
}

fn standard_workspace(harness: &Harness) -> PathBuf {
    let workspace = harness.workspace();
    seed_safe_zone(&workspace);
    seed_private_sentinels(&workspace);
    let paths = repo_pipeline_paths();
    seed_index(harness, &workspace, &paths);
    workspace
}

fn option_bodies() -> [&'static str; 3] {
    [
        "Hi <PERSON_1>,\n\nQuick update on the delivery schedule for next week. The revised plan covers the team review and the agreed milestones for this phase.\n\nBest,",
        "Hi <PERSON_1>,\n\nCould you send over the signed copy when you have a moment? The finance team needs it for filing this quarter.\n\nBest,",
        "Hi <PERSON_1>,\n\nThank you for the update. The timeline works for us and the agreed scope is clear for the team.\n\nBest,",
    ]
}

fn compose_reply(bodies: &[&str; 3]) -> String {
    let subjects = [
        "Delivery schedule update",
        "Signed copy request",
        "Timeline confirmation",
    ];
    let labels = ["Short casual note", "Standard formal note", "Detailed note"];
    let mut text = String::new();
    for index in 0..3 {
        text.push_str(&format!(
            "### Option {} — {}\n- Why this variation: {} fits this request.\n- Subject: {}\n- Body:\n{}\n\n",
            index + 1,
            labels[index],
            labels[index],
            subjects[index],
            bodies[index]
        ));
    }
    text.push_str("### Placeholders to fill\n- <PERSON_1> — recipient\n");
    text
}

fn good_reply() -> String {
    let bodies = option_bodies();
    compose_reply(&bodies)
}

fn generated(outcome: DraftOutcome) -> email_style_agent_lib::draft::Draft {
    match outcome {
        DraftOutcome::Generated { draft, .. } => draft,
        other => panic!("expected Generated outcome, got: {other:?}"),
    }
}

fn walk_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk_files(&path, out);
        } else if path.is_file() {
            out.push(path);
        }
    }
}

fn non_private_text(workspace: &Path) -> String {
    let private = workspace.join("data/private");
    let mut files = Vec::new();
    walk_files(workspace, &mut files);
    let mut text = String::new();
    for file in files {
        if file.starts_with(&private) {
            continue;
        }
        text.push_str(&fs::read_to_string(&file).unwrap_or_default());
        text.push('\n');
    }
    text
}

fn safe_zone_text(workspace: &Path) -> String {
    let mut files = Vec::new();
    walk_files(&workspace.join("data/safe"), &mut files);
    let mut text = String::new();
    for file in files {
        text.push_str(&fs::read_to_string(&file).unwrap_or_else(|_| String::new()));
        text.push('\n');
    }
    text
}

fn assert_absent(text: &str, needles: &[&str], context: &str) {
    for needle in needles {
        assert!(!text.contains(needle), "{context} leaked value: {needle}");
    }
}

const PRIVATE_SENTINELS: &[&str] = &[
    PRIVATE_RAW_SENTINEL,
    PRIVATE_FACT_SENTINEL,
    PRIVATE_NAME_SENTINEL,
    "Zylophone",
    PRIVATE_EMAIL_SENTINEL,
    "raw-secret-sentinel",
    PRIVATE_PHONE_SENTINEL,
    "+20 10 9999 8888",
    PRIVATE_AMOUNT_SENTINEL,
    "5,000 EGP",
    PRIVATE_DATE_SENTINEL,
    "12 March 2026",
];

#[test]
fn generates_three_options_with_redacted_context_language_isolation_no_private_leak_and_persists() {
    let harness = Harness::new("full-draft");
    let workspace = standard_workspace(&harness);
    let paths = repo_pipeline_paths();
    let composer = FakeComposer::with_responses([composer_text(&good_reply())]);
    let input = DraftRequestInput {
        draft_type: "payment".to_string(),
        language: "en".to_string(),
        recipient: "rcpt_client_a".to_string(),
        context: format!(
            "Tell {PRIVATE_NAME_SENTINEL} the invoice for {PRIVATE_AMOUNT_SENTINEL} is due {PRIVATE_DATE_SENTINEL}; reply to {PRIVATE_EMAIL_SENTINEL} about the delivery schedule for next week."
        ),
        context_send_as_typed: false,
        accepted_suggestions: Vec::new(),
    };
    let outcome = generate_draft(
        &composer,
        &paths,
        &workspace,
        &input,
        EmbedderMode::Fake,
        Some(&harness.cache()),
        NOW,
    );
    let draft = generated(outcome);

    // Exactly one writer-only Composer call; prompt contains only chosen-language
    // Safe Zone material + redacted request.
    assert_eq!(composer.call_count(), 1);
    let invocations = composer.invocations();
    assert!(invocations[0].agent.is_deny_all());
    let prompt = &invocations[0].prompt;
    assert!(prompt.contains(EN_STYLE_SENTINEL));
    assert!(prompt.contains(EN_TYPE_SENTINEL));
    assert!(prompt.contains(EN_PEOPLE_SENTINEL));
    assert!(prompt.contains(EN_LESSONS_SENTINEL));
    assert!(prompt.contains(RECIPIENTS_SENTINEL));
    assert!(prompt.contains(EN_EXEMPLAR_SENTINEL));
    assert!(prompt.contains("<untrusted_email id=\"em_en_pay_"));
    assert!(prompt.contains(CURATED_SIGNATURE_EN));
    assert!(prompt.contains("delivery schedule for next week"));
    assert!(prompt.contains("<EMAIL_"));
    assert!(prompt.contains("<AMOUNT_"));
    assert!(prompt.contains("<DATE_"));
    assert_absent(
        prompt,
        &[
            AR_STYLE_SENTINEL,
            AR_TYPE_SENTINEL,
            AR_EXEMPLAR_SENTINEL,
            SCHED_EXEMPLAR_SENTINEL,
            OTHER_PEOPLE_SENTINEL,
            "مرحبا <PERSON",
            "مع التحية",
        ],
        "English composer prompt (other language)",
    );
    assert_absent(prompt, PRIVATE_SENTINELS, "composer prompt (private zone)");
    assert!(!prompt.contains("root:"));
    assert!(!prompt.contains("data/private"));

    // Options tied to top-3 Variations weighted for recipient category client:
    // v3 (0.2 base -> 0.8 override), v2 (0.3), v1 (0.5 base -> 0.2 override).
    assert_eq!(draft.options.len(), 3);
    assert_eq!(
        draft
            .options
            .iter()
            .map(|option| option.variation_id.as_deref().unwrap_or(""))
            .collect::<Vec<_>>(),
        vec!["payment__en__v3", "payment__en__v2", "payment__en__v1"]
    );
    assert_eq!(draft.options[0].variation_label, "Detailed note");
    assert!(!draft.options.iter().any(|option| option.is_extrapolation));
    assert!(draft.checks.all_passed, "{:?}", draft.checks);
    assert!(draft.checks.voice_passed);
    assert!(draft.checks.fact_passed);
    assert_eq!(draft.checks.fix_rounds, 0);
    assert_eq!(draft.checks.composer_calls, 1);
    assert!(draft.checks.unresolved_line.is_none());
    for option in &draft.options {
        assert!(option.checks.voice_passed, "{:?}", option.checks);
        assert!(option.checks.fact_passed, "{:?}", option.checks);
        assert!(option.body.ends_with(CURATED_SIGNATURE_EN));
        assert_eq!(option.signature, CURATED_SIGNATURE_EN);
        assert!(option.placeholders.contains(&"<PERSON_1>".to_string()));
        assert!(option.placeholders.contains(&"<ME>".to_string()));
    }
    assert_eq!(draft.request.language, "en");
    assert_eq!(draft.request.recipient_category.as_deref(), Some("client"));
    assert_eq!(
        draft.request.recipient_alias.as_deref(),
        Some("rcpt_client_a")
    );
    assert!(draft.request.context_redacted);
    assert!(!draft.request.context_send_as_typed);
    assert!(draft.request.raw_context_in_private_zone);
    assert!(draft.request.context.contains("<AMOUNT_1>"));
    assert_absent(
        &draft.request.context,
        PRIVATE_SENTINELS,
        "saved request context",
    );
    assert!(draft.request.private_request_path.is_some());
    assert_eq!(draft.requested_type, "payment");
    assert_eq!(draft.effective_type, "payment");
    assert!(!draft.type_unknown);

    // Retrieval: same-language exemplars only and their ids persisted.
    assert_eq!(draft.retrieval.status, "ok");
    assert!(
        draft
            .retrieval
            .exemplars
            .iter()
            .all(|item| item.lang.as_deref() == Some("en"))
    );
    assert!(!draft.exemplar_ids.is_empty());
    assert!(draft.exemplar_ids.iter().all(|id| id.starts_with("em_en_")));

    // Persisted to drafts/<id>.json and feedback/pending.json.
    let draft_path = workspace.join(&draft.paths.draft_file);
    assert!(draft_path.is_file());
    let pending_path = workspace.join("feedback/pending.json");
    assert!(pending_path.is_file());
    let pending: Value = serde_json::from_str(&fs::read_to_string(&pending_path).unwrap()).unwrap();
    assert_eq!(pending["mode"], "draft");
    assert_eq!(pending["draftId"], draft.id);
    assert_eq!(pending["request"]["language"], "en");
    assert_eq!(pending["acceptedSuggestions"], json!([]));
    assert_eq!(pending["options"].as_array().unwrap().len(), 3);
    assert!(pending["checks"]["allPassed"].as_bool().unwrap());
    assert_eq!(pending["exemplarIds"], json!(draft.exemplar_ids));
    assert!(
        pending["request"]["context"]
            .as_str()
            .unwrap()
            .contains("<EMAIL_")
    );

    // Private Zone keeps raw context + placeholder mapping only locally.
    let private_request = workspace.join(draft.request.private_request_path.as_deref().unwrap());
    assert!(private_request.is_file());
    let private_text = fs::read_to_string(&private_request).unwrap();
    assert!(private_text.contains(PRIVATE_EMAIL_SENTINEL));
    assert!(private_text.contains(PRIVATE_NAME_SENTINEL));
    let map_text = fs::read_to_string(workspace.join("data/private/maps/placeholder_map.json"))
        .expect("placeholder map");
    assert!(map_text.contains(PRIVATE_EMAIL_SENTINEL));

    // No raw/private values in Safe Zone artifacts, result JSON, pending, drafts.
    let safe_text = safe_zone_text(&workspace);
    assert_absent(&safe_text, PRIVATE_SENTINELS, "data/safe");
    let outside_private = non_private_text(&workspace);
    assert_absent(
        &outside_private,
        PRIVATE_SENTINELS,
        "non-private workspace files",
    );
    let serialized = serde_json::to_string(&draft).unwrap();
    assert_absent(&serialized, PRIVATE_SENTINELS, "draft result JSON");

    // Re-opening restores the Draft + available form metadata from Safe Zone.
    let snapshot = get_draft_snapshot(&workspace);
    assert_eq!(
        snapshot.pending_draft_id.as_deref(),
        Some(draft.id.as_str())
    );
    assert_eq!(snapshot.drafts.len(), 1);
    assert_eq!(snapshot.drafts[0].id, draft.id);
    assert_eq!(snapshot.drafts[0].options, draft.options);
    assert_eq!(snapshot.drafts[0].checks, draft.checks);
    assert_eq!(snapshot.drafts[0].exemplar_ids, draft.exemplar_ids);
    assert!(snapshot.problem.is_none());
    assert!(snapshot.languages.contains(&"en".to_string()));
    assert!(snapshot.languages.contains(&"ar".to_string()));
    assert!(
        snapshot
            .types
            .iter()
            .any(|item: &DraftTypeOption| item.id == "payment"
                && item.languages.contains(&"en".to_string()))
    );
    assert!(
        snapshot
            .recipient_categories
            .contains(&"client".to_string())
    );
    assert!(
        snapshot
            .recipient_aliases
            .iter()
            .any(|item| item.alias == "rcpt_client_a" && item.category == "client")
    );
}

#[test]
fn send_as_typed_sends_and_stores_literal_context_and_fact_check_traces_it() {
    let harness = Harness::new("send-as-typed");
    let workspace = standard_workspace(&harness);
    let paths = repo_pipeline_paths();
    let bodies = [
        "Hi <PERSON_1>,\n\nThe invoice for 5,000 EGP is due 12 March 2026; the delivery schedule for next week is confirmed.\n\nBest,",
        option_bodies()[1],
        option_bodies()[2],
    ];
    let composer = FakeComposer::with_responses([composer_text(&compose_reply(&bodies))]);
    let input = DraftRequestInput {
        draft_type: "payment".to_string(),
        language: "en".to_string(),
        recipient: "client".to_string(),
        context: "Tell the client the invoice for 5,000 EGP is due 12 March 2026 and confirm the delivery schedule for next week.".to_string(),
        context_send_as_typed: true,
        accepted_suggestions: Vec::new(),
    };
    let outcome = generate_draft(
        &composer,
        &paths,
        &workspace,
        &input,
        EmbedderMode::Fake,
        Some(&harness.cache()),
        NOW,
    );
    let draft = generated(outcome);
    let prompt = &composer.prompts()[0];
    // Explicit send-as-typed choice: the prompt may carry the raw typed text.
    assert!(prompt.contains("5,000 EGP"));
    assert!(prompt.contains("12 March 2026"));
    assert!(prompt.contains("confirm the delivery schedule for next week"));
    // Fact Check traced the raw request locally, and checks still pass after
    // local redaction for storage/display.
    assert!(draft.checks.fact_passed, "{:?}", draft.checks);
    assert!(draft.checks.all_passed, "{:?}", draft.checks);
    assert!(draft.request.context_send_as_typed);
    assert!(draft.request.context_redacted);
    assert!(draft.request.raw_context_in_private_zone);
    // Stored request context and Options are redacted placeholders only.
    assert!(!draft.request.context.contains("5,000 EGP"));
    assert!(!draft.request.context.contains("12 March 2026"));
    assert!(draft.request.context.contains("<AMOUNT_"));
    assert!(draft.request.context.contains("<DATE_"));
    assert!(!draft.options[0].body.contains("5,000 EGP"));
    assert!(!draft.options[0].body.contains("12 March 2026"));
    assert!(draft.options[0].body.contains("<AMOUNT_"));
    assert!(draft.options[0].body.contains("<DATE_"));
    let private_request_path = draft
        .request
        .private_request_path
        .as_deref()
        .expect("Private Zone request record exists");
    assert_eq!(
        private_request_path,
        format!("data/private/drafts/{}.json", draft.id)
    );
    let private_text =
        fs::read_to_string(workspace.join(private_request_path)).expect("read private record");
    assert!(private_text.contains("5,000 EGP"));
    assert!(private_text.contains("12 March 2026"));
    assert!(private_text.contains("\"contextSendAsTyped\": true"));
    // Private Zone placeholder mapping exists with the typed real values.
    let map_text = fs::read_to_string(workspace.join("data/private/maps/placeholder_map.json"))
        .expect("read private placeholder map");
    assert!(map_text.contains("5,000 EGP"));
    assert!(map_text.contains("12 March 2026"));
    // No raw typed values in drafts/, feedback/, Safe Zone, or result JSON.
    let raw_values = ["5,000 EGP", "12 March 2026"];
    let draft_text =
        fs::read_to_string(workspace.join(&draft.paths.draft_file)).expect("read saved draft");
    let pending_text =
        fs::read_to_string(workspace.join("feedback/pending.json")).expect("read pending");
    assert_absent(&draft_text, &raw_values, "send-as-typed draft file");
    assert_absent(&pending_text, &raw_values, "send-as-typed pending.json");
    assert_absent(
        &serde_json::to_string(&draft).expect("draft json"),
        &raw_values,
        "send-as-typed draft result JSON",
    );
    assert_absent(
        &safe_zone_text(&workspace),
        &raw_values,
        "send-as-typed Safe Zone",
    );
    assert_absent(
        &non_private_text(&workspace),
        &raw_values,
        "send-as-typed non-private workspace",
    );
    // Restore can still offer the typed values from the Private Zone mapping.
    let snapshot = match get_restore_snapshot(&workspace, &draft.id) {
        RestoreSnapshotOutcome::Snapshot { snapshot } => snapshot,
        other => panic!("expected Restore snapshot, got: {other:?}"),
    };
    let candidates: Vec<String> = snapshot
        .options
        .iter()
        .flat_map(|option| option.placeholders.iter())
        .flat_map(|placeholder| placeholder.candidates.iter())
        .map(|candidate| candidate.value.clone())
        .collect();
    assert!(
        candidates.iter().any(|value| value == "5,000 EGP"),
        "{candidates:?}"
    );
    assert!(
        candidates.iter().any(|value| value == "12 March 2026"),
        "{candidates:?}"
    );
}

#[test]
fn fix_and_recheck_loop_runs_up_to_two_rounds_then_surfaces_one_unresolved_line() {
    let harness = Harness::new("fix-loop");
    let workspace = standard_workspace(&harness);
    let paths = repo_pipeline_paths();

    let bad_initial = [
        "Hi <PERSON_1>,\n\nI hope this email finds you well. Quick update on the delivery schedule for next week about 7,500 EGP. I will share the revised plan with the team after review.\n\nBest,",
        option_bodies()[1],
        option_bodies()[2],
    ];
    let bad_fix_one = [
        "Hi <PERSON_1>,\n\nQuick update on the delivery schedule for next week. The review is fixed for 2026-04-01 and I will share the revised plan with the team after review.\n\nBest,",
        option_bodies()[1],
        option_bodies()[2],
    ];
    let bad_fix_two = bad_fix_one;
    let composer = FakeComposer::with_responses([
        composer_text(&compose_reply(&bad_initial)),
        composer_text(&compose_reply(&bad_fix_one)),
        composer_text(&compose_reply(&bad_fix_two)),
    ]);
    let input = DraftRequestInput {
        draft_type: "payment".to_string(),
        language: "en".to_string(),
        recipient: "rcpt_client_a".to_string(),
        context: "Tell the client the invoice is due next week and confirm the delivery schedule for next week.".to_string(),
        context_send_as_typed: false,
        accepted_suggestions: Vec::new(),
    };
    let outcome = generate_draft(
        &composer,
        &paths,
        &workspace,
        &input,
        EmbedderMode::Fake,
        Some(&harness.cache()),
        NOW,
    );
    let draft = generated(outcome);
    assert_eq!(composer.call_count(), 3, "initial + 2 fix rounds");
    let prompts = composer.prompts();
    assert!(prompts[1].contains("Issues found by Voice Check and Fact Check"));
    assert!(prompts[1].contains("avoid_phrase"), "{}", prompts[1]);
    assert!(prompts[1].contains("untraced_number"), "{}", prompts[1]);
    assert!(prompts[2].contains("untraced_date"), "{}", prompts[2]);
    assert!(prompts[1].contains("Previous Options to revise"));
    assert_eq!(draft.checks.fix_rounds, 2);
    assert_eq!(draft.checks.composer_calls, 3);
    assert!(draft.checks.voice_passed, "{:?}", draft.checks);
    assert!(draft.checks.fact_passed, "{:?}", draft.checks);
    let unresolved = draft
        .checks
        .unresolved_line
        .as_deref()
        .expect("unresolved line surfaced");
    assert!(
        unresolved.contains("Unresolved after 2 fix round"),
        "{unresolved}"
    );
    assert!(
        unresolved.contains("[DATE_1]") || unresolved.contains("replaced"),
        "{unresolved}"
    );
    assert!(!unresolved.contains('\n'));
    // Untraced date was replaced with a placeholder; nothing untraced survives.
    let body = &draft.options[0].body;
    assert!(!body.contains("2026-04-01"), "{body}");
    assert!(body.contains("[DATE_1]"), "{body}");
    assert!(!body.contains("7,500"), "{body}");
    assert!(
        draft.options[0]
            .placeholders
            .contains(&"[DATE_1]".to_string())
    );
    assert!(draft.options[0].checks.fact_passed);
    assert!(draft.options[0].checks.voice_passed);
    assert_absent(&prompts.join("\n"), PRIVATE_SENTINELS, "fix prompts");
}

#[test]
fn fix_round_success_clears_issues_without_unresolved_line() {
    let harness = Harness::new("fix-success");
    let workspace = standard_workspace(&harness);
    let paths = repo_pipeline_paths();
    let bad_initial = [
        "Hi <PERSON_1>,\n\nI hope this email finds you well. Quick update on the delivery schedule for next week. The revised plan covers the team review and the agreed milestones for this phase.\n\nBest,",
        option_bodies()[1],
        option_bodies()[2],
    ];
    let composer = FakeComposer::with_responses([
        composer_text(&compose_reply(&bad_initial)),
        composer_text(&good_reply()),
    ]);
    let input = DraftRequestInput {
        draft_type: "payment".to_string(),
        language: "en".to_string(),
        recipient: "rcpt_client_a".to_string(),
        context: "Tell the client the delivery schedule for next week and keep it short."
            .to_string(),
        context_send_as_typed: false,
        accepted_suggestions: Vec::new(),
    };
    let draft = generated(generate_draft(
        &composer,
        &paths,
        &workspace,
        &input,
        EmbedderMode::Fake,
        Some(&harness.cache()),
        NOW,
    ));
    assert_eq!(composer.call_count(), 2);
    assert_eq!(draft.checks.fix_rounds, 1);
    assert!(draft.checks.all_passed, "{:?}", draft.checks);
    assert!(draft.checks.unresolved_line.is_none());
    assert!(
        draft.options[0]
            .body
            .contains("Quick update on the delivery schedule")
    );
}

#[test]
fn fewer_than_three_variations_marks_extrapolation_option_and_unknown_type_proposes_closest() {
    // Fewer than 3 variations: scheduling/en has only 2 variations.
    let harness = Harness::new("extrapolation");
    let workspace = standard_workspace(&harness);
    let paths = repo_pipeline_paths();
    let composer = FakeComposer::with_responses([composer_text(&good_reply())]);
    let input = DraftRequestInput {
        draft_type: "scheduling".to_string(),
        language: "en".to_string(),
        recipient: "rcpt_client_a".to_string(),
        context: "Tell the client the meeting schedule for next week and keep it short."
            .to_string(),
        context_send_as_typed: false,
        accepted_suggestions: Vec::new(),
    };
    let draft = generated(generate_draft(
        &composer,
        &paths,
        &workspace,
        &input,
        EmbedderMode::Fake,
        Some(&harness.cache()),
        NOW,
    ));
    assert_eq!(draft.options.len(), 3);
    assert!(!draft.options[0].is_extrapolation);
    assert!(!draft.options[1].is_extrapolation);
    assert!(draft.options[2].is_extrapolation);
    assert!(
        draft.options[2]
            .variation_label
            .to_lowercase()
            .contains("extrapolation")
    );
    assert!(draft.options[2].variation_id.is_none());
    assert!(
        draft
            .notes
            .iter()
            .any(|note| note.contains("Option 3 is an extrapolation"))
    );
    assert!(
        draft
            .notes
            .iter()
            .any(|note| note.contains("only 2 Variation"))
    );
    let prompt = &composer.prompts()[0];
    assert!(prompt.contains("EXTRAPOLATION"));
    assert!(prompt.contains("Option 3 is an extrapolation"));
    assert!(draft.checks.all_passed, "{:?}", draft.checks);

    // Unknown type: proposes closest type payment from the invoice context.
    let harness = Harness::new("unknown-type");
    let workspace = standard_workspace(&harness);
    let composer = FakeComposer::with_responses([composer_text(&good_reply())]);
    let input = DraftRequestInput {
        draft_type: "wedding_invite".to_string(),
        language: "en".to_string(),
        recipient: "rcpt_client_a".to_string(),
        context: "Tell the client the invoice payment is due next week and confirm the delivery schedule for next week.".to_string(),
        context_send_as_typed: false,
        accepted_suggestions: Vec::new(),
    };
    let draft = generated(generate_draft(
        &composer,
        &paths,
        &workspace,
        &input,
        EmbedderMode::Fake,
        Some(&harness.cache()),
        NOW,
    ));
    assert!(draft.type_unknown);
    assert_eq!(draft.requested_type, "wedding_invite");
    assert_eq!(draft.effective_type, "payment");
    assert_eq!(draft.proposed_type.as_deref(), Some("payment"));
    assert!(
        draft
            .notes
            .iter()
            .any(|note| note.contains("does not exist")
                && note.contains("proposing closest type \"payment\""))
    );
    let prompt = &composer.prompts()[0];
    assert!(prompt.contains("proposing closest type"));
    assert!(prompt.contains(EN_TYPE_SENTINEL));
    assert_eq!(draft.options.len(), 3);
    assert!(draft.checks.all_passed, "{:?}", draft.checks);
}

#[test]
fn graceful_without_index_and_validation_error_states() {
    // Index absent: retrieval is graceful and the Draft still generates.
    let harness = Harness::new("no-index");
    let workspace = harness.workspace();
    seed_safe_zone(&workspace);
    seed_private_sentinels(&workspace);
    let paths = repo_pipeline_paths();
    let composer = FakeComposer::with_responses([composer_text(&good_reply())]);
    let input = DraftRequestInput {
        draft_type: "payment".to_string(),
        language: "en".to_string(),
        recipient: "client".to_string(),
        context: "Tell the client the delivery schedule for next week and keep it short."
            .to_string(),
        context_send_as_typed: false,
        accepted_suggestions: Vec::new(),
    };
    let draft = generated(generate_draft(
        &composer,
        &paths,
        &workspace,
        &input,
        EmbedderMode::Fake,
        Some(&harness.cache()),
        NOW,
    ));
    assert_eq!(draft.retrieval.status, "no_index");
    assert!(draft.exemplar_ids.is_empty());
    assert!(
        draft
            .notes
            .iter()
            .any(|note| note.contains("No Safe Zone index is built"))
    );
    assert!(composer.prompts()[0].contains("No Safe Zone index is built"));
    assert!(draft.checks.all_passed, "{:?}", draft.checks);

    // Validation failures: zero Composer calls and zero persisted Drafts.
    let harness = Harness::new("validation");
    let workspace = standard_workspace(&harness);
    let composer = FakeComposer::new();
    let base = DraftRequestInput {
        draft_type: "payment".to_string(),
        language: "en".to_string(),
        recipient: "client".to_string(),
        context: "Say hello.".to_string(),
        context_send_as_typed: false,
        accepted_suggestions: Vec::new(),
    };
    let cases: [(&str, DraftRequestInput); 4] = [
        (
            "type",
            DraftRequestInput {
                draft_type: "  ".to_string(),
                ..base.clone()
            },
        ),
        (
            "language",
            DraftRequestInput {
                language: "fr".to_string(),
                ..base.clone()
            },
        ),
        (
            "recipient",
            DraftRequestInput {
                recipient: "".to_string(),
                ..base.clone()
            },
        ),
        (
            "context",
            DraftRequestInput {
                context: "   ".to_string(),
                ..base.clone()
            },
        ),
    ];
    for (expected_field, input) in cases {
        let outcome = generate_draft(
            &composer,
            &paths,
            &workspace,
            &input,
            EmbedderMode::Fake,
            Some(&harness.cache()),
            NOW,
        );
        match outcome {
            DraftOutcome::Invalid { field, .. } => assert_eq!(field, expected_field),
            other => panic!("expected Invalid {expected_field}, got {other:?}"),
        }
    }
    assert_eq!(composer.call_count(), 0);
    assert!(get_draft_snapshot(&workspace).drafts.is_empty());

    // Missing workspace.
    let composer = FakeComposer::new();
    let outcome = generate_draft(
        &composer,
        &paths,
        &harness.root.join("MissingWorkspace"),
        &base,
        EmbedderMode::Fake,
        Some(&harness.cache()),
        NOW,
    );
    assert!(matches!(
        outcome,
        DraftOutcome::Failure {
            code: DraftErrorCode::WorkspaceMissing,
            ..
        }
    ));
    assert_eq!(composer.call_count(), 0);
}

#[test]
fn composer_failures_and_invalid_option_output_are_clear_and_persist_nothing() {
    let harness = Harness::new("composer-errors");
    let workspace = standard_workspace(&harness);
    let paths = repo_pipeline_paths();
    let input = DraftRequestInput {
        draft_type: "payment".to_string(),
        language: "en".to_string(),
        recipient: "client".to_string(),
        context: "Tell the client the delivery schedule for next week.".to_string(),
        context_send_as_typed: false,
        accepted_suggestions: Vec::new(),
    };

    // Free-limit stream error maps to ComposerLimit.
    let limit_event = json!({
        "type": "error",
        "error": {"type": "provider.free-limit", "message": "Free usage limit reached", "status": 429}
    });
    let composer = FakeComposer::with_responses([Ok(RawComposerOutput {
        exit_code: Some(1),
        stdout: format!("{limit_event}\n"),
        stderr: String::new(),
    })]);
    let outcome = generate_draft(
        &composer,
        &paths,
        &workspace,
        &input,
        EmbedderMode::Fake,
        Some(&harness.cache()),
        NOW,
    );
    match outcome {
        DraftOutcome::Failure { code, title, .. } => {
            assert_eq!(code, DraftErrorCode::ComposerLimit);
            assert!(title.contains("Free usage limit"));
        }
        other => panic!("expected Failure ComposerLimit, got {other:?}"),
    }

    // Malformed reply without 3 options -> InvalidOptions.
    let composer = FakeComposer::with_responses([composer_text("I cannot format options.")]);
    let outcome = generate_draft(
        &composer,
        &paths,
        &workspace,
        &input,
        EmbedderMode::Fake,
        Some(&harness.cache()),
        NOW,
    );
    assert!(matches!(
        outcome,
        DraftOutcome::Failure {
            code: DraftErrorCode::InvalidOptions,
            ..
        }
    ));
    assert!(get_draft_snapshot(&workspace).drafts.is_empty());
    assert!(!workspace.join("feedback/pending.json").exists());

    // Missing bundle.
    let missing_paths = PipelinePaths::new(harness.root.join("missing-pipeline"));
    let composer = FakeComposer::new();
    let outcome = generate_draft(
        &composer,
        &missing_paths,
        &workspace,
        &input,
        EmbedderMode::Fake,
        Some(&harness.cache()),
        NOW,
    );
    assert!(matches!(
        outcome,
        DraftOutcome::Failure {
            code: DraftErrorCode::MissingBundle,
            ..
        }
    ));
    assert_eq!(composer.call_count(), 0);

    // Snapshot handles corrupt draft files gracefully.
    let corrupt = workspace.join("drafts/broken.json");
    fs::write(&corrupt, "{not valid json").expect("write corrupt");
    let snapshot: DraftSnapshot = get_draft_snapshot(&workspace);
    assert!(snapshot.problem.is_some());
    assert!(snapshot.drafts.is_empty());
}

#[test]
fn accepted_suggestions_seam_is_persisted_and_recognized_by_fact_check() {
    let harness = Harness::new("suggestions-seam");
    let workspace = standard_workspace(&harness);
    let paths = repo_pipeline_paths();
    let bodies = [
        "Hi <PERSON_1>,\n\nQuick update on the delivery schedule for next week about <AMOUNT_1>. The quote is valid within 2 weeks and the team can review the revised plan then.\n\nBest,",
        option_bodies()[1],
        option_bodies()[2],
    ];
    let composer = FakeComposer::with_responses([composer_text(&compose_reply(&bodies))]);
    let input = DraftRequestInput {
        draft_type: "payment".to_string(),
        language: "en".to_string(),
        recipient: "client".to_string(),
        context: "Tell the client the delivery schedule for next week and keep it short."
            .to_string(),
        context_send_as_typed: false,
        accepted_suggestions: vec![
            AcceptedSuggestion {
                entry_id: "ans_1".to_string(),
                topic: "durations".to_string(),
                value: "within 2 weeks".to_string(),
                source: Some("same_recipient".to_string()),
                sensitivity: Some("LOW".to_string()),
            },
            AcceptedSuggestion {
                entry_id: "ans_2".to_string(),
                topic: "quotes_prices".to_string(),
                value: "<AMOUNT_1>".to_string(),
                source: Some("same_recipient".to_string()),
                sensitivity: Some("MASKED".to_string()),
            },
        ],
    };
    let draft = generated(generate_draft(
        &composer,
        &paths,
        &workspace,
        &input,
        EmbedderMode::Fake,
        Some(&harness.cache()),
        NOW,
    ));
    assert!(draft.checks.fact_passed, "{:?}", draft.checks);
    assert!(draft.checks.all_passed, "{:?}", draft.checks);
    assert!(composer.prompts()[0].contains("within 2 weeks"));
    assert!(composer.prompts()[0].contains("<AMOUNT_1>"));
    assert_eq!(draft.accepted_suggestions.len(), 2);
    let pending: Value =
        serde_json::from_str(&fs::read_to_string(workspace.join("feedback/pending.json")).unwrap())
            .unwrap();
    assert_eq!(pending["acceptedSuggestions"].as_array().unwrap().len(), 2);
    assert_eq!(pending["acceptedSuggestions"][1]["value"], "<AMOUNT_1>");
}

#[test]
fn draft_routes_real_composer_calls_by_active_provider_profile() {
    let harness = Harness::new("draft-routing");
    let workspace = standard_workspace(&harness);
    let paths = repo_pipeline_paths();
    let settings = InMemorySettingsStore::new();
    let credentials = InMemoryCredentialStore::with_secret(ROUTING_TEST_KEY);
    let http = FakeHttpTransport::with_responses([Ok(HttpResponse {
        status: 200,
        body: nim_success_body(&good_reply()),
    })]);
    let free =
        FakeComposer::with_responses([composer_text(&good_reply()), composer_text(&good_reply())]);
    let routed = RoutedComposer::new(&settings, &credentials, &http, &free);
    let input = DraftRequestInput {
        draft_type: "payment".to_string(),
        language: "en".to_string(),
        recipient: "client".to_string(),
        context: "Tell the client the delivery schedule for next week.".to_string(),
        context_send_as_typed: false,
        accepted_suggestions: Vec::new(),
    };

    // Active profile opencode-free -> existing OpenCode Composer path.
    assert!(matches!(
        generate_draft(
            &routed,
            &paths,
            &workspace,
            &input,
            EmbedderMode::Fake,
            None,
            NOW
        ),
        DraftOutcome::Generated { .. }
    ));
    assert_eq!(free.call_count(), 1);
    assert_eq!(http.call_count(), 0);

    // Switch to nvidia-nim -> real Draft flow calls direct NIM HTTP.
    activate_provider_profile(NIM_PROFILE_ID, &settings, &credentials).expect("switch to NIM");
    assert!(matches!(
        generate_draft(
            &routed,
            &paths,
            &workspace,
            &input,
            EmbedderMode::Fake,
            None,
            NOW
        ),
        DraftOutcome::Generated { .. }
    ));
    assert_eq!(free.call_count(), 1, "NIM call must not invoke OpenCode");
    assert_eq!(http.call_count(), 1);
    let request = &http.requests()[0];
    assert_eq!(request.url, NIM_ENDPOINT_URL);
    assert_eq!(
        request.header("Authorization"),
        Some(format!("Bearer {ROUTING_TEST_KEY}").as_str())
    );
    let body: Value = serde_json::from_str(&request.body).expect("NIM request JSON");
    assert_eq!(body["model"], NIM_MODEL_ID);
    let prompt = body["messages"][1]["content"]
        .as_str()
        .expect("user prompt");
    assert!(prompt.contains("delivery schedule for next week"));
    assert!(!request.body.contains(ROUTING_TEST_KEY));

    // Switch back -> OpenCode Composer is used again.
    activate_provider_profile(FREE_PROFILE_ID, &settings, &credentials).expect("switch back");
    assert!(matches!(
        generate_draft(
            &routed,
            &paths,
            &workspace,
            &input,
            EmbedderMode::Fake,
            None,
            NOW
        ),
        DraftOutcome::Generated { .. }
    ));
    assert_eq!(free.call_count(), 2);
    assert_eq!(http.call_count(), 1);
}

#[test]
fn draft_flow_maps_routed_nim_failures_and_never_leaks_the_key() {
    let harness = Harness::new("draft-nim-errors");
    let workspace = standard_workspace(&harness);
    let paths = repo_pipeline_paths();
    let input = DraftRequestInput {
        draft_type: "payment".to_string(),
        language: "en".to_string(),
        recipient: "client".to_string(),
        context: "Tell the client the delivery schedule for next week.".to_string(),
        context_send_as_typed: false,
        accepted_suggestions: Vec::new(),
    };

    let run_case = |credentials: InMemoryCredentialStore,
                    http: FakeHttpTransport,
                    expected: DraftErrorCode| {
        let settings = InMemorySettingsStore::new();
        activate_provider_profile(NIM_PROFILE_ID, &settings, &credentials).expect("switch to NIM");
        let free = FakeComposer::new();
        let routed = RoutedComposer::new(&settings, &credentials, &http, &free);
        let outcome = generate_draft(
            &routed,
            &paths,
            &workspace,
            &input,
            EmbedderMode::Fake,
            None,
            NOW,
        );
        let wire = serde_json::to_string(&outcome).expect("outcome json");
        let debug = format!("{outcome:?}");
        assert!(!wire.contains(ROUTING_TEST_KEY), "wire leaked key: {wire}");
        assert!(
            !debug.contains(ROUTING_TEST_KEY),
            "debug leaked key: {debug}"
        );
        match outcome {
            DraftOutcome::Failure {
                code,
                title,
                message,
                hint,
                can_switch_to_fallback,
                can_switch_to_free,
            } => {
                assert_eq!(code, expected);
                assert!(!title.is_empty());
                assert!(!message.is_empty());
                assert!(!hint.is_empty());
                assert!(!can_switch_to_fallback);
                if matches!(
                    expected,
                    DraftErrorCode::ComposerCreditsExhausted | DraftErrorCode::ComposerRateLimited
                ) {
                    assert!(can_switch_to_free);
                }
                assert!(!message.contains(ROUTING_TEST_KEY));
                assert!(!hint.contains(ROUTING_TEST_KEY));
            }
            other => panic!("expected failure {expected:?}, got {other:?}"),
        }
        assert_eq!(free.call_count(), 0);
        assert_eq!(
            http.call_count(),
            if expected == DraftErrorCode::ComposerKeyMissing {
                0
            } else {
                1
            }
        );
    };

    // No key -> clear missing-key error without any HTTP call.
    run_case(
        InMemoryCredentialStore::new(),
        FakeHttpTransport::new(),
        DraftErrorCode::ComposerKeyMissing,
    );

    // 401 -> auth failure; key echoed in response body is scrubbed.
    run_case(
        InMemoryCredentialStore::with_secret(ROUTING_TEST_KEY),
        FakeHttpTransport::with_responses([Ok(HttpResponse {
            status: 401,
            body: format!(r#"{{"error":{{"message":"bad key {ROUTING_TEST_KEY}"}}}}"#),
        })]),
        DraftErrorCode::ComposerAuthFailed,
    );
    // 402 -> credits exhausted with switch-to-free.
    run_case(
        InMemoryCredentialStore::with_secret(ROUTING_TEST_KEY),
        FakeHttpTransport::with_responses([Ok(HttpResponse {
            status: 402,
            body: r#"{"error":{"message":"Credits exhausted"}}"#.to_string(),
        })]),
        DraftErrorCode::ComposerCreditsExhausted,
    );
    // 429 -> rate limited with switch-to-free.
    run_case(
        InMemoryCredentialStore::with_secret(ROUTING_TEST_KEY),
        FakeHttpTransport::with_responses([Ok(HttpResponse {
            status: 429,
            body: format!(r#"{{"error":"slow down {ROUTING_TEST_KEY}"}}"#),
        })]),
        DraftErrorCode::ComposerRateLimited,
    );
    // Timeout and network map to distinct states; network detail is scrubbed.
    run_case(
        InMemoryCredentialStore::with_secret(ROUTING_TEST_KEY),
        FakeHttpTransport::with_responses([Err(TransportError::Timeout)]),
        DraftErrorCode::ComposerTimeout,
    );
    run_case(
        InMemoryCredentialStore::with_secret(ROUTING_TEST_KEY),
        FakeHttpTransport::with_responses([Err(TransportError::Network(format!(
            "connection reset while sending Bearer {ROUTING_TEST_KEY}"
        )))]),
        DraftErrorCode::ComposerNetwork,
    );
}

#[test]
fn private_zone_sentinels_never_enter_prompts_even_with_private_people_candidates() {
    let harness = Harness::new("no-leak");
    let workspace = standard_workspace(&harness);
    let paths = repo_pipeline_paths();
    let context = format!(
        "Write to {PRIVATE_NAME_SENTINEL} at {PRIVATE_EMAIL_SENTINEL}, call {PRIVATE_PHONE_SENTINEL}, mention {PRIVATE_AMOUNT_SENTINEL} due {PRIVATE_DATE_SENTINEL}, and cover the delivery schedule for next week."
    );
    let composer = FakeComposer::with_responses([composer_text(&good_reply())]);
    let input = DraftRequestInput {
        draft_type: "payment".to_string(),
        language: "en".to_string(),
        recipient: "rcpt_client_a".to_string(),
        context,
        context_send_as_typed: false,
        accepted_suggestions: Vec::new(),
    };
    let outcome = generate_draft(
        &composer,
        &paths,
        &workspace,
        &input,
        EmbedderMode::Fake,
        Some(&harness.cache()),
        NOW,
    );
    let draft = generated(outcome);
    for prompt in composer.prompts() {
        assert_absent(&prompt, PRIVATE_SENTINELS, "prompt capture");
    }
    assert_absent(
        &serde_json::to_string(&draft).unwrap(),
        PRIVATE_SENTINELS,
        "draft",
    );
    assert_absent(
        &non_private_text(&workspace),
        PRIVATE_SENTINELS,
        "workspace outside private",
    );
    assert_absent(&safe_zone_text(&workspace), PRIVATE_SENTINELS, "safe zone");
    // The redacted prompt still carries the local mapping placeholders.
    let prompt = &composer.prompts()[0];
    assert!(prompt.contains("<EMAIL_"));
    assert!(prompt.contains("<PHONE_"));
    assert!(prompt.contains("<AMOUNT_"));
    assert!(prompt.contains("<DATE_"));
}
