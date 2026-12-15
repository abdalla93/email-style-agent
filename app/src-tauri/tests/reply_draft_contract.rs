//! Workflow-seam contract tests for Stage 7 reply drafting and coverage
//! (ticket 18).
//!
//! Uses temporary Workspaces, the real embedded CPython 3.13.17 interpreter,
//! FakeComposer for every Composer call, deterministic fake embedder mode, and
//! synthetic reply intake/profile/Answer Bank/index fixtures plus Private Zone
//! sentinel values proving no Private Zone values enter prompts or Safe Zone
//! artifacts and no raw/redacted incoming text enters reply pending.json.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use email_style_agent_lib::composer::RawComposerOutput;
use email_style_agent_lib::credential_store::InMemoryCredentialStore;
use email_style_agent_lib::draft::{AcceptedSuggestion, Draft, get_draft_snapshot};
use email_style_agent_lib::draft_suggestions::{
    CustomSuggestionAnswer, SuggestionAnswersInput, SuggestionAnswersOutcome,
    apply_suggestion_answers,
};
use email_style_agent_lib::index::{BuildIndexOutcome, EmbedderMode, build_index};
use email_style_agent_lib::nim::{HttpResponse, NIM_ENDPOINT_URL, NIM_MODEL_ID};
use email_style_agent_lib::pipeline::{PipelineMode, PipelinePaths, resolve_pipeline_root};
use email_style_agent_lib::provider_profiles::{
    FREE_PROFILE_ID, InMemorySettingsStore, NIM_PROFILE_ID, activate_provider_profile,
};
use email_style_agent_lib::provider_routing::RoutedComposer;
use email_style_agent_lib::reply::{ReplyOutcome, submit_reply};
use email_style_agent_lib::reply_draft;
use email_style_agent_lib::reply_draft::{
    ReplyDraftInput, ReplyDraftOutcome, ReplyQuestionSuggestionsOutcome, generate_reply_draft,
    preview_reply_question_suggestions,
};
use email_style_agent_lib::restore::{
    RestoreCopyOutcome, RestorePreviewOutcome, RestoreSaveOutcome, RestoreSelection,
    RestoreSnapshotOutcome, copy_restore, get_restore_snapshot, preview_restore, save_restore,
};
use email_style_agent_lib::testing::{
    FakeClipboard, FakeComposer, FakeHttpTransport, FakeResponse,
};
use serde_json::{Value, json};

static COUNTER: AtomicU64 = AtomicU64::new(0);

const NOW: &str = "2026-12-15T12:00:00Z";
const CURATED_SIGNATURE_EN: &str = "Best,\n<ME>\n<ORG_1>";
const CURATED_SIGNATURE_AR: &str = "مع التحية،\n<ME>\n<ORG_1>";

const EN_STYLE_SENTINEL: &str = "EN-STYLE-SENTINEL-2101";
const AR_STYLE_SENTINEL: &str = "AR-STYLE-SENTINEL-2102";
const EN_TYPE_SENTINEL: &str = "EN-TYPE-SENTINEL-2201";
const AR_TYPE_SENTINEL: &str = "AR-TYPE-SENTINEL-2202";
const RECIPIENTS_SENTINEL: &str = "RECIPIENTS-SHARED-SENTINEL-2301";
const EN_PEOPLE_SENTINEL: &str = "EN-PEOPLE-SENTINEL-2401";
const EN_LESSONS_SENTINEL: &str = "EN-LESSONS-SENTINEL-2501";
const EN_EXEMPLAR_SENTINEL: &str = "EN-EXEMPLAR-SENTINEL-2601";
const AR_EXEMPLAR_SENTINEL: &str = "AR-EXEMPLAR-SENTINEL-2602";

const PRIVATE_RAW_SENTINEL: &str = "PRIVATE-RAW-SENTINEL-9001";
const PRIVATE_FACT_SENTINEL: &str = "PRIVATE-FACT-SENTINEL-9002";
const PRIVATE_NAME_SENTINEL: &str = "Zylophone Private";
const PRIVATE_EMAIL_SENTINEL: &str = "raw-secret-sentinel@example.org";
const PRIVATE_AMOUNT_SENTINEL: &str = "5,000 EGP";
const PRIVATE_DATE_SENTINEL: &str = "12 March 2026";
const PRIVATE_PHONE_SENTINEL: &str = "+20 10 9999 8888";
const INCOMING_REDACTED_BODY_SENTINEL: &str = "phoenix ledger";

const RAW_EMAIL: &str = "From: Friend One <private-raw-sentinel-7781@example.org>\nTo: Mira Hanna <mira@example.com>\nSubject: Urgent invoice question\n\nDear Mira,\n\nplease confirm the invoice payment for 5,000 EGP is approved by 12 March 2026.\nCan you send the signed copy to private-raw-sentinel-7781@example.org and call +20 10 9999 8888?\nThe phoenix ledger is inside the redacted preview only.\nMy password is Hunter2Secret and must not leak.\nDr. Zylophone will review it.\n\nThanks,\nFriend One\n";

const RAW_SENTINELS: &[&str] = &[
    "private-raw-sentinel-7781@example.org",
    "private-raw-sentinel-7781",
    "mira@example.com",
    "Mira Hanna",
    "5,000 EGP",
    "12 March 2026",
    "+20 10 9999 8888",
    "Hunter2Secret",
    "Zylophone",
    "Friend One",
];

const PRIVATE_SENTINELS: &[&str] = &[
    PRIVATE_RAW_SENTINEL,
    PRIVATE_FACT_SENTINEL,
    PRIVATE_NAME_SENTINEL,
    "Zylophone",
    PRIVATE_EMAIL_SENTINEL,
    "raw-secret-sentinel",
    PRIVATE_AMOUNT_SENTINEL,
    "5,000 EGP",
    PRIVATE_DATE_SENTINEL,
    "12 March 2026",
    PRIVATE_PHONE_SENTINEL,
    "+20 10 9999 8888",
    "Hunter2Secret",
];

const ANALYSIS_EN: &str = "Sender category: client\nLanguage: en\nTone: urgent\nQuestions/requests:\n- confirm the invoice payment for <AMOUNT_1> is approved\n- send the signed copy to <EMAIL_1>\nDeadlines:\n- <DATE_1>\nClarifying question: NONE";

struct Harness {
    root: PathBuf,
}

impl Harness {
    fn new(label: &str) -> Self {
        let root = std::env::temp_dir()
            .join("email-style-agent-reply-draft-tests")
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
            "data/private/inbox",
            "data/private/restored",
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
    tone: &str,
    subject: &str,
    body: &str,
    greeting: &str,
    signoff: &str,
) -> Value {
    json!({
        "id": id,
        "thread_id": format!("thr_{id}"),
        "date": "2026-11-20T09:00:00+00:00",
        "language": language,
        "type": email_type,
        "recipient_category": "client",
        "recipient_alias": "rcpt_client_a",
        "tone": tone,
        "subject": subject,
        "greeting": greeting,
        "body": body,
        "signoff": signoff,
        "is_reply": true,
        "incoming_text": "",
        "length_words": body.split_whitespace().count(),
        "source_id": "src_outlook_0001"
    })
}

fn seed_safe_zone(workspace: &Path) {
    let en_bodies = [
        "Alpha briefing covers quarterly milestones for the client account.",
        "Bravo summary lists vendor contacts and delivery windows clearly today.",
        "Charlie memo confirms planning steps for the regional office team.",
        "Delta note explains billing schedule and review cadence for stakeholders.",
        "Echo draft tracks onboarding progress across several working groups.",
        "Foxtrot message outlines archive retention rules for finance records.",
        "Golf update highlights outstanding approvals needed from department heads.",
        "Hotel recap captures meeting decisions and upcoming action owners.",
    ];
    let mut rows: Vec<Value> = Vec::new();
    for (index, body) in en_bodies.iter().enumerate() {
        rows.push(make_record(
            &format!("em_en_pay_{index}"),
            "en",
            "payment",
            "urgent",
            &format!("{EN_EXEMPLAR_SENTINEL} invoice payment subject {index}"),
            body,
            "Hi <PERSON_1>,",
            "Best,",
        ));
    }
    let ar_bodies = [
        "ملخص أولي يراجع بنود الاتفاق مع فريق العميل.",
        "تحديث ثان يوضح مواعيد المراجعة الداخلية للمشروع.",
        "ملاحظة ثالثة تسجل خطوات التسليم القادمة للعميل.",
    ];
    for (index, body) in ar_bodies.iter().enumerate() {
        rows.push(make_record(
            &format!("em_ar_pay_{index}"),
            "ar",
            "payment",
            "urgent",
            &format!("{AR_EXEMPLAR_SENTINEL} تأكيد دفع الفاتورة {index}"),
            body,
            "مرحبا <PERSON_1>،",
            "مع التحية،",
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
        format!("{CURATED_SIGNATURE_AR}\n"),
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
                            "share": 1.0,
                            "thin": false,
                            "whenUsed": "Payment emails.",
                            "markdownPath": "profile/email_types/payment_en.md",
                            "variations": [
                                {"id": "payment__en__v1", "name": "Short casual note", "description": "Short casual note description.", "share": 0.5, "count": 4, "skeleton": "Greeting: Hi <PERSON> -> Body: plain statement -> Sign-off: Best", "lengthP10": 8, "lengthP90": 60, "exampleIds": ["em_en_pay_0"]},
                                {"id": "payment__en__v2", "name": "Standard formal note", "description": "Standard formal note description.", "share": 0.3, "count": 3, "skeleton": "Greeting: Hi <PERSON> -> Body: plain statement -> Sign-off: Best", "lengthP10": 8, "lengthP90": 60, "exampleIds": ["em_en_pay_1"]},
                                {"id": "payment__en__v3", "name": "Detailed note", "description": "Detailed note description.", "share": 0.2, "count": 1, "skeleton": "Greeting: Hi <PERSON> -> Body: plain statement -> Sign-off: Best", "lengthP10": 8, "lengthP90": 60, "exampleIds": ["em_en_pay_2"]}
                            ]
                        },
                        "ar": {
                            "language": "ar",
                            "count": 3,
                            "share": 1.0,
                            "thin": true,
                            "whenUsed": "Payment emails.",
                            "markdownPath": "profile/email_types/payment_ar.md",
                            "variations": [
                                {"id": "payment__ar__v1", "name": "قصير", "description": "وصف قصير", "share": 0.5, "count": 2, "skeleton": "Greeting -> Body -> Sign-off", "lengthP10": 5, "lengthP90": 50, "exampleIds": ["em_ar_pay_0"]},
                                {"id": "payment__ar__v2", "name": "قياسي", "description": "وصف قياسي", "share": 0.3, "count": 1, "skeleton": "Greeting -> Body -> Sign-off", "lengthP10": 5, "lengthP90": 50, "exampleIds": ["em_ar_pay_1"]},
                                {"id": "payment__ar__v3", "name": "مفصل", "description": "وصف مفصل", "share": 0.2, "count": 1, "skeleton": "Greeting -> Body -> Sign-off", "lengthP10": 5, "lengthP90": 50, "exampleIds": ["em_ar_pay_2"]}
                            ]
                        }
                    }
                }
            ],
            "typeFiles": [
                "profile/email_types/payment_en.md",
                "profile/email_types/payment_ar.md"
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
                        "totalEmails": 3,
                        "variations": {
                            "payment__ar__v1": {"name": "قصير", "weight": 0.5, "observedShare": 0.5, "count": 2, "picks": 0, "recipientCategories": {}},
                            "payment__ar__v2": {"name": "قياسي", "weight": 0.3, "observedShare": 0.3, "count": 1, "picks": 0, "recipientCategories": {}},
                            "payment__ar__v3": {"name": "مفصل", "weight": 0.2, "observedShare": 0.2, "count": 1, "picks": 0, "recipientCategories": {}}
                        }
                    }
                }
            }
        }),
    );
    write_json(
        &workspace.join("profile/setup_state.json"),
        &json!({
            "stage": "complete",
            "status": "completed",
            "timestamp": "2026-12-15T09:00:00Z",
            "workspacePath": workspace.to_string_lossy(),
            "displayNames": {"latin": "Mira Hanna", "arabic": "ميرا حنا"},
            "addresses": ["mira@example.com"],
            "syncOverride": false,
            "syncRoot": null
        }),
    );
    write_answer_bank(workspace);
}

fn write_answer_bank(workspace: &Path) {
    let entries = vec![
        json!({
            "id": "ans_en_payment_terms_1",
            "topic": "payment_terms",
            "lang": "en",
            "answer_pattern": "Invoice payment is approved and will be sent within 3 weeks.",
            "values_seen": [
                {
                    "value": "within 3 weeks",
                    "count": 2,
                    "first_used": "2026-08-01T09:00:00Z",
                    "last_used": "2026-11-20T09:00:00Z",
                    "recipient_aliases": ["rcpt_client_a"],
                    "recipient_categories": ["client"],
                    "source_ids": ["src_outlook_0001"]
                }
            ],
            "last_used": "2026-11-20T09:00:00Z",
            "first_used": "2026-08-01T09:00:00Z",
            "recipient_categories": ["client"],
            "recipient_aliases": ["rcpt_client_a"],
            "source_ids": ["src_outlook_0001"],
            "sensitivity": "LOW",
            "count": 2,
            "occurrences": [
                {"email_id": "em_ans_1", "date": "2026-11-20T09:00:00Z", "recipient_alias": "rcpt_client_a", "recipient_category": "client", "source_id": "src_outlook_0001", "value": "within 3 weeks"},
                {"email_id": "em_ans_2", "date": "2026-08-01T09:00:00Z", "recipient_alias": "rcpt_client_a", "recipient_category": "client", "source_id": "src_outlook_0001", "value": "within 3 weeks"}
            ],
            "classSource": "script",
            "sensitivityHistory": []
        }),
        json!({
            "id": "ans_en_quotes_masked_1",
            "topic": "quotes_prices",
            "lang": "en",
            "answer_pattern": "The invoice quote is <AMOUNT_1>.",
            "values_seen": [
                {
                    "value": "<AMOUNT_1>",
                    "count": 1,
                    "first_used": "2026-11-20T09:00:00Z",
                    "last_used": "2026-11-20T09:00:00Z",
                    "recipient_aliases": ["rcpt_client_a"],
                    "recipient_categories": ["client"],
                    "source_ids": ["src_outlook_0001"]
                }
            ],
            "last_used": "2026-11-20T09:00:00Z",
            "first_used": "2026-11-20T09:00:00Z",
            "recipient_categories": ["client"],
            "recipient_aliases": ["rcpt_client_a"],
            "source_ids": ["src_outlook_0001"],
            "sensitivity": "MASKED",
            "count": 1,
            "occurrences": [
                {"email_id": "em_ans_3", "date": "2026-11-20T09:00:00Z", "recipient_alias": "rcpt_client_a", "recipient_category": "client", "source_id": "src_outlook_0001", "value": "<AMOUNT_1>"}
            ],
            "classSource": "script",
            "sensitivityHistory": []
        }),
    ];
    write_jsonl(&workspace.join("profile/answer_bank.jsonl"), &entries);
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
        &json!({"existingFact": PRIVATE_FACT_SENTINEL}),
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
            "my_names": ["Mira Hanna", "Mira"],
            "display_names": ["Friend One", PRIVATE_NAME_SENTINEL],
            "local_parts": [],
            "signature_lines": ["Mira Hanna"],
            "domains": ["corp-synth.test"],
            "addresses": ["mira@example.com"],
            "own_addresses": ["mira@example.com"]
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

fn analyze_incoming(
    paths: &PipelinePaths,
    workspace: &Path,
    analysis: &str,
) -> email_style_agent_lib::reply::ReplyIntakeResult {
    analyze_custom_incoming(paths, workspace, RAW_EMAIL, analysis)
}

fn analyze_custom_incoming(
    paths: &PipelinePaths,
    workspace: &Path,
    raw: &str,
    analysis: &str,
) -> email_style_agent_lib::reply::ReplyIntakeResult {
    let composer = FakeComposer::with_responses([composer_text(analysis)]);
    match submit_reply(
        paths,
        workspace,
        &composer,
        raw,
        EmbedderMode::Fake,
        None,
        NOW,
    ) {
        ReplyOutcome::Analyzed { result } => result,
        other => panic!("expected Analyzed reply intake, got: {other:?}"),
    }
}

fn compose_reply(bodies: &[&str; 3]) -> String {
    compose_reply_with_subjects(
        bodies,
        [
            "Invoice confirmation",
            "Signed copy request",
            "Payment approval",
        ],
    )
}

fn compose_reply_with_subjects(bodies: &[&str; 3], subjects: [&str; 3]) -> String {
    let labels = ["Short casual note", "Standard formal note", "Detailed note"];
    let mut text = String::new();
    for index in 0..3 {
        text.push_str(&format!(
            "### Option {} — {}\n- Why this variation: {} fits this reply.\n- Subject: {}\n- Body:\n{}\n\n",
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

fn english_bodies() -> [&'static str; 3] {
    [
        "Hi <PERSON_1>,\n\nApproved: invoice payment <AMOUNT_1>. Sent the signed copy to <EMAIL_1>. Delivery takes within 3 weeks.\n\nBest,",
        "Hi <PERSON_1>,\n\nConfirmed, the invoice payment for <AMOUNT_1> is approved. I attached the signed copy for <EMAIL_1>; handover takes within 3 weeks.\n\nBest,",
        "Hi <PERSON_1>,\n\nYes, invoice payment <AMOUNT_1> is approved. The signed copy goes to <EMAIL_1>, and the report is ready within 3 weeks.\n\nBest,",
    ]
}

fn english_with_custom_bodies() -> [&'static str; 3] {
    [
        "Hi <PERSON_1>,\n\nApproved: invoice payment <AMOUNT_1>. We finish within 3 weeks. Attached is the signed copy as requested. It went to <EMAIL_1>.\n\nBest,",
        "Hi <PERSON_1>,\n\nConfirmed, the invoice payment for <AMOUNT_1> is approved. Attached is the signed copy as requested. Sent to <EMAIL_1>; timing is within 3 weeks.\n\nBest,",
        "Hi <PERSON_1>,\n\nYes, invoice payment <AMOUNT_1> is approved. The report is ready within 3 weeks. Attached is the signed copy as requested. Delivered to <EMAIL_1>.\n\nBest,",
    ]
}

fn arabic_bodies() -> [&'static str; 3] {
    [
        "مرحبا <PERSON_1>،\n\nتم تأكيد دفع الفاتورة بمبلغ <AMOUNT_1>. أرسلت النسخة الموقعة إلى <EMAIL_1>.\n\nمع التحية،",
        "مرحبا <PERSON_1>،\n\nالفاتورة <AMOUNT_1> مدفوعة ومعتمدة. النسخة الموقعة أرسلت إلى <EMAIL_1>.\n\nمع التحية،",
        "مرحبا <PERSON_1>،\n\nتم تأكيد دفع الفاتورة <AMOUNT_1>، والنسخة الموقعة أرسلت إلى <EMAIL_1>.\n\nمع التحية،",
    ]
}

fn generated(outcome: ReplyDraftOutcome) -> Draft {
    match outcome {
        ReplyDraftOutcome::Generated { draft, .. } => draft,
        other => panic!("expected Generated reply draft, got: {other:?}"),
    }
}

fn suggested(
    outcome: ReplyQuestionSuggestionsOutcome,
) -> email_style_agent_lib::reply_draft::ReplyQuestionSuggestionsView {
    match outcome {
        ReplyQuestionSuggestionsOutcome::Suggested { view } => view,
        other => panic!("expected Suggested outcome, got: {other:?}"),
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
    let setup_state = workspace.join("profile/setup_state.json");
    let mut files = Vec::new();
    walk_files(workspace, &mut files);
    let mut text = String::new();
    for file in files {
        if file.starts_with(&private) || file == setup_state {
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
        text.push_str(&fs::read_to_string(&file).unwrap_or_default());
        text.push('\n');
    }
    text
}

fn assert_absent(text: &str, needles: &[&str], context: &str) {
    for needle in needles {
        assert!(!text.contains(needle), "{context} leaked value: {needle}");
    }
}

fn selection(placeholder: &str, value: &str) -> RestoreSelection {
    RestoreSelection {
        placeholder: placeholder.to_string(),
        value: value.to_string(),
    }
}

#[test]
fn defaults_to_incoming_language_three_options_checks_pending_summary_only_and_no_private_leak() {
    let harness = Harness::new("reply-default");
    let workspace = standard_workspace(&harness);
    let paths = repo_pipeline_paths();
    let intake = analyze_incoming(&paths, &workspace, ANALYSIS_EN);
    assert!(
        intake
            .redacted_preview
            .contains(INCOMING_REDACTED_BODY_SENTINEL)
    );
    assert!(intake.analysis.questions_requests.len() == 2);

    let accepted = AcceptedSuggestion {
        entry_id: "ans_en_payment_terms_1".to_string(),
        topic: "payment_terms".to_string(),
        value: "within 3 weeks".to_string(),
        source: Some("other_recipients".to_string()),
        sensitivity: Some("LOW".to_string()),
    };
    let composer = FakeComposer::with_responses([composer_text(&compose_reply(&english_bodies()))]);
    let outcome = generate_reply_draft(
        &composer,
        &paths,
        &workspace,
        &ReplyDraftInput {
            language: None,
            accepted_suggestions: vec![accepted.clone()],
        },
        EmbedderMode::Fake,
        Some(&harness.cache()),
        NOW,
    );
    let draft = generated(outcome);

    // Composer: one writer-only Reply call, resolved Reply prompt, chosen
    // language Safe Zone material only, redacted preview + accepted facts.
    assert_eq!(composer.call_count(), 1);
    let invocations = composer.invocations();
    assert!(invocations[0].agent.is_deny_all());
    let prompt = &invocations[0].prompt;
    assert!(prompt.contains("You write candidate Replies"));
    assert!(prompt.contains("<untrusted_email id=\"incoming\">"));
    assert!(prompt.contains(INCOMING_REDACTED_BODY_SENTINEL));
    assert!(prompt.contains(EN_STYLE_SENTINEL));
    assert!(prompt.contains(EN_TYPE_SENTINEL));
    assert!(prompt.contains(EN_LESSONS_SENTINEL));
    assert!(prompt.contains(RECIPIENTS_SENTINEL));
    assert!(prompt.contains(EN_EXEMPLAR_SENTINEL));
    assert!(prompt.contains("within 3 weeks"));
    assert!(prompt.contains("<AMOUNT_"));
    assert!(prompt.contains("<EMAIL_"));
    assert!(prompt.contains("<DATE_"));
    assert_absent(
        prompt,
        &[
            AR_STYLE_SENTINEL,
            AR_TYPE_SENTINEL,
            AR_EXEMPLAR_SENTINEL,
            "مرحبا <PERSON",
            "مع التحية",
        ],
        "English reply prompt (other language)",
    );
    assert_absent(prompt, RAW_SENTINELS, "reply prompt raw incoming");
    assert_absent(prompt, PRIVATE_SENTINELS, "reply prompt private zone");

    // Exactly 3 reply Options in incoming language, category-weighted plan.
    assert_eq!(draft.mode, "reply");
    assert_eq!(draft.options.len(), 3);
    assert_eq!(draft.request.language, "en");
    assert_eq!(draft.requested_type, "payment");
    assert_eq!(draft.effective_type, "payment");
    assert!(!draft.type_unknown);
    assert_eq!(
        draft
            .options
            .iter()
            .map(|option| option.variation_id.as_deref().unwrap_or(""))
            .collect::<Vec<_>>(),
        vec!["payment__en__v3", "payment__en__v2", "payment__en__v1"]
    );
    assert!(draft.checks.all_passed, "{:?}", draft.checks);
    assert!(draft.checks.voice_passed);
    assert!(draft.checks.fact_passed);
    assert_eq!(draft.checks.fix_rounds, 0);
    assert_eq!(draft.checks.composer_calls, 1);
    assert!(draft.checks.unresolved_line.is_none());
    for option in &draft.options {
        assert!(option.checks.voice_passed, "{:?}", option.checks);
        assert!(option.checks.fact_passed, "{:?}", option.checks);
        assert!(option.checks.passed, "{:?}", option.checks);
        assert!(option.body.ends_with(CURATED_SIGNATURE_EN));
        assert_eq!(option.signature, CURATED_SIGNATURE_EN);
        assert!(option.body.contains("within 3 weeks"));
        assert!(option.placeholders.contains(&"<PERSON_1>".to_string()));
        assert!(option.placeholders.contains(&"<AMOUNT_1>".to_string()));
        assert!(option.placeholders.contains(&"<EMAIL_1>".to_string()));
    }

    let reply_info = draft.reply.as_ref().expect("reply info");
    assert_eq!(reply_info.incoming_summary.email_type, "payment");
    assert_eq!(reply_info.incoming_summary.tone, "urgent");
    assert_eq!(reply_info.incoming_summary.sender_category, "client");
    assert_eq!(reply_info.effective_language, "en");
    assert_eq!(reply_info.incoming_language, "en");
    assert!(!reply_info.language_overridden);
    assert!(reply_info.coverage.passed);
    assert_eq!(reply_info.coverage.total_questions, 2);
    assert_eq!(reply_info.coverage.answered_questions, 2);
    assert!(reply_info.coverage.options.iter().all(|item| item.passed));

    // Reply retrieval: same language + incoming tone + canonical type first.
    assert_eq!(draft.retrieval.status, "ok");
    assert_eq!(draft.retrieval.lang, "en");
    assert_eq!(draft.retrieval.type_filter.as_deref(), Some("payment"));
    assert!(
        draft
            .retrieval
            .exemplars
            .iter()
            .all(|item| item.lang.as_deref() == Some("en"))
    );
    assert!(!draft.exemplar_ids.is_empty());
    assert!(draft.exemplar_ids.iter().all(|id| id.starts_with("em_en_")));

    // Draft file exists, restore-compatible, and never stores incoming text.
    let draft_path = workspace.join(&draft.paths.draft_file);
    assert!(draft_path.is_file());
    let draft_text = fs::read_to_string(&draft_path).expect("read draft");
    assert_absent(&draft_text, RAW_SENTINELS, "draft file");
    assert!(
        !draft_text.contains(INCOMING_REDACTED_BODY_SENTINEL),
        "reply draft file must not store redacted incoming text"
    );
    assert!(draft_text.contains("within 3 weeks"));

    // feedback/pending.json: mode=reply with ONLY incoming summary, accepted
    // Suggestions, Options/checks, exemplar ids — no request/context/incoming.
    let pending_path = workspace.join("feedback/pending.json");
    let pending_text = fs::read_to_string(&pending_path).expect("read pending");
    let pending: Value = serde_json::from_str(&pending_text).expect("parse pending");
    assert_eq!(pending["mode"], "reply");
    assert_eq!(pending["draftId"], draft.id);
    assert!(pending.get("request").is_none());
    assert!(pending.get("context").is_none());
    assert!(pending.get("incoming_summary").is_none());
    assert_eq!(
        pending["incomingSummary"],
        json!({"type": "payment", "tone": "urgent", "senderCategory": "client"})
    );
    assert_eq!(pending["acceptedSuggestions"].as_array().unwrap().len(), 1);
    assert_eq!(pending["acceptedSuggestions"][0]["value"], "within 3 weeks");
    assert_eq!(pending["options"].as_array().unwrap().len(), 3);
    assert!(pending["checks"]["allPassed"].as_bool().unwrap());
    assert_eq!(pending["exemplarIds"], json!(draft.exemplar_ids));
    assert_eq!(pending["coverage"]["passed"], true);
    assert_eq!(pending["coverage"]["totalQuestions"], 2);
    assert_absent(&pending_text, RAW_SENTINELS, "reply pending.json");
    assert!(
        !pending_text.contains(INCOMING_REDACTED_BODY_SENTINEL),
        "reply pending.json must not store redacted incoming text"
    );
    let allowed_top_level = [
        "schema",
        "mode",
        "draftId",
        "savedAt",
        "incomingSummary",
        "acceptedSuggestions",
        "options",
        "checks",
        "exemplarIds",
        "coverage",
        "unresolvedPlaceholders",
        "unresolvedLine",
    ];
    for key in pending.as_object().unwrap().keys() {
        assert!(
            allowed_top_level.contains(&key.as_str()),
            "unexpected reply pending key: {key}"
        );
    }

    // Re-open via snapshot sees the persisted reply Draft.
    let snapshot = get_draft_snapshot(&workspace);
    assert_eq!(
        snapshot.pending_draft_id.as_deref(),
        Some(draft.id.as_str())
    );
    assert_eq!(snapshot.drafts.len(), 1);
    assert_eq!(snapshot.drafts[0].mode, "reply");
    assert_eq!(snapshot.drafts[0].options, draft.options);
    assert!(snapshot.problem.is_none());

    // No private/raw values in the non-private Workspace or result wire JSON.
    let serialized = serde_json::to_string(&draft).expect("serialize draft");
    assert_absent(&serialized, RAW_SENTINELS, "reply draft wire JSON");
    assert_absent(&serialized, PRIVATE_SENTINELS, "reply draft wire JSON");
    let safe_text = safe_zone_text(&workspace);
    assert_absent(&safe_text, RAW_SENTINELS, "data/safe");
    assert_absent(&safe_text, PRIVATE_SENTINELS, "data/safe");
    let outside_private = non_private_text(&workspace);
    assert_absent(&outside_private, RAW_SENTINELS, "non-private workspace");
    assert_absent(&outside_private, PRIVATE_SENTINELS, "non-private workspace");
}

#[test]
fn language_override_honored_and_profiles_and_exemplars_never_mix() {
    let harness = Harness::new("reply-language-override");
    let workspace = standard_workspace(&harness);
    let paths = repo_pipeline_paths();
    let intake = analyze_incoming(&paths, &workspace, ANALYSIS_EN);
    assert_eq!(intake.analysis.language.as_str(), "en");

    let composer = FakeComposer::with_responses([composer_text(&compose_reply_with_subjects(
        &arabic_bodies(),
        ["تأكيد الفاتورة", "طلب النسخة الموقعة", "اعتماد الدفع"],
    ))]);
    let outcome = generate_reply_draft(
        &composer,
        &paths,
        &workspace,
        &ReplyDraftInput {
            language: Some("ar".to_string()),
            accepted_suggestions: Vec::new(),
        },
        EmbedderMode::Fake,
        Some(&harness.cache()),
        NOW,
    );
    let draft = generated(outcome);

    let prompt = &composer.prompts()[0];
    assert!(prompt.contains("Language override"));
    assert!(prompt.contains(AR_STYLE_SENTINEL));
    assert!(prompt.contains(AR_TYPE_SENTINEL));
    assert!(prompt.contains(AR_EXEMPLAR_SENTINEL));
    assert_absent(
        prompt,
        &[
            EN_STYLE_SENTINEL,
            EN_TYPE_SENTINEL,
            EN_EXEMPLAR_SENTINEL,
            "Hi <PERSON",
            "Best,",
        ],
        "Arabic reply prompt (other language)",
    );
    assert_absent(prompt, RAW_SENTINELS, "override prompt raw");
    assert_absent(prompt, PRIVATE_SENTINELS, "override prompt private");

    assert_eq!(draft.request.language, "ar");
    assert_eq!(draft.options.len(), 3);
    let info = draft.reply.as_ref().expect("reply info");
    assert_eq!(info.incoming_language, "en");
    assert_eq!(info.effective_language, "ar");
    assert!(info.language_overridden);
    assert!(draft.checks.all_passed, "{:?}", draft.checks);
    assert!(info.coverage.passed, "{:?}", info.coverage);
    for option in &draft.options {
        assert!(
            option
                .variation_id
                .as_deref()
                .unwrap_or("")
                .starts_with("payment__ar__")
        );
        assert!(option.body.ends_with(CURATED_SIGNATURE_AR));
        assert!(!option.body.contains("Best,"));
    }
    assert_eq!(draft.retrieval.lang, "ar");
    assert!(
        draft
            .retrieval
            .exemplars
            .iter()
            .all(|item| item.lang.as_deref() == Some("ar"))
    );
    assert!(draft.exemplar_ids.iter().all(|id| id.starts_with("em_ar_")));

    let pending: Value = serde_json::from_str(
        &fs::read_to_string(workspace.join("feedback/pending.json")).expect("pending"),
    )
    .expect("pending json");
    assert_eq!(pending["mode"], "reply");
    assert_eq!(pending["incomingSummary"]["type"], "payment");
    assert_eq!(pending["incomingSummary"]["tone"], "urgent");
    assert_eq!(pending["incomingSummary"]["senderCategory"], "client");
}

#[test]
fn missed_question_is_detected_and_fixed_then_unresolved_after_two_fix_rounds() {
    let harness = Harness::new("reply-coverage-fix");
    let workspace = standard_workspace(&harness);
    let paths = repo_pipeline_paths();
    analyze_incoming(&paths, &workspace, ANALYSIS_EN);

    // 1. Option 2 misses question 2 (send signed copy to <EMAIL_1>); fix round
    // returns a complete revision and checks pass.
    let bad_initial = [
        english_bodies()[0],
        "Hi <PERSON_1>,\n\nConfirmed, the invoice payment for <AMOUNT_1> is approved. The finance team keeps the record on file.\n\nBest,",
        english_bodies()[2],
    ];
    let composer = FakeComposer::with_responses([
        composer_text(&compose_reply(&bad_initial)),
        composer_text(&compose_reply(&english_bodies())),
    ]);
    let outcome = generate_reply_draft(
        &composer,
        &paths,
        &workspace,
        &ReplyDraftInput {
            language: None,
            accepted_suggestions: vec![AcceptedSuggestion {
                entry_id: "ans_en_payment_terms_1".to_string(),
                topic: "payment_terms".to_string(),
                value: "within 3 weeks".to_string(),
                source: Some("other_recipients".to_string()),
                sensitivity: Some("LOW".to_string()),
            }],
        },
        EmbedderMode::Fake,
        Some(&harness.cache()),
        NOW,
    );
    let draft = generated(outcome);
    assert_eq!(composer.call_count(), 2);
    let fix_prompt = &composer.prompts()[1];
    assert!(fix_prompt.contains("Coverage Check"));
    assert!(fix_prompt.contains("does not answer question 2"));
    assert_eq!(draft.checks.fix_rounds, 1);
    assert_eq!(draft.checks.composer_calls, 2);
    assert!(draft.checks.all_passed, "{:?}", draft.checks);
    assert!(draft.checks.unresolved_line.is_none());
    assert!(draft.reply.as_ref().unwrap().coverage.passed);

    // 2. Two fix rounds still miss the question -> one unresolved line, no
    // infinite loop, coverage stored as failed.
    let harness = Harness::new("reply-coverage-unresolved");
    let workspace = standard_workspace(&harness);
    analyze_incoming(&paths, &workspace, ANALYSIS_EN);
    let composer = FakeComposer::with_responses([
        composer_text(&compose_reply(&bad_initial)),
        composer_text(&compose_reply(&bad_initial)),
        composer_text(&compose_reply(&bad_initial)),
    ]);
    let outcome = generate_reply_draft(
        &composer,
        &paths,
        &workspace,
        &ReplyDraftInput {
            language: None,
            accepted_suggestions: vec![AcceptedSuggestion {
                entry_id: "ans_en_payment_terms_1".to_string(),
                topic: "payment_terms".to_string(),
                value: "within 3 weeks".to_string(),
                source: Some("other_recipients".to_string()),
                sensitivity: Some("LOW".to_string()),
            }],
        },
        EmbedderMode::Fake,
        Some(&harness.cache()),
        NOW,
    );
    let draft = generated(outcome);
    assert_eq!(composer.call_count(), 3, "initial + 2 fix rounds only");
    assert_eq!(draft.checks.fix_rounds, 2);
    assert_eq!(draft.checks.composer_calls, 3);
    assert!(!draft.checks.all_passed);
    let unresolved = draft
        .checks
        .unresolved_line
        .as_deref()
        .expect("unresolved line");
    assert!(unresolved.contains("Unresolved after 2 fix round(s)"));
    assert!(unresolved.contains("Coverage Check"));
    assert!(unresolved.contains("question 2"));
    let info = draft.reply.as_ref().expect("reply info");
    assert!(!info.coverage.passed);
    let option_two = info
        .coverage
        .options
        .iter()
        .find(|item| item.index == 2)
        .unwrap();
    assert_eq!(option_two.unanswered, vec![2]);
    assert!(!option_two.passed);
    assert!(!draft.options[1].checks.passed);
    let pending: Value = serde_json::from_str(
        &fs::read_to_string(workspace.join("feedback/pending.json")).expect("pending"),
    )
    .expect("pending json");
    assert_eq!(pending["coverage"]["passed"], false);
    assert_eq!(pending["mode"], "reply");
    assert!(pending["checks"]["allPassed"].as_bool() == Some(false));
}

#[test]
fn per_question_suggestions_preview_apply_sensitivity_and_feeding_all_options() {
    let harness = Harness::new("reply-suggestions");
    let workspace = standard_workspace(&harness);
    let paths = repo_pipeline_paths();
    let intake = analyze_incoming(&paths, &workspace, ANALYSIS_EN);

    let view = suggested(preview_reply_question_suggestions(
        &paths, &workspace, None, NOW,
    ));
    assert_eq!(view.language, "en");
    assert_eq!(intake.recipient_alias.as_deref(), Some("rcpt_t7nzl5zfrd"));
    assert_eq!(view.recipient, "rcpt_t7nzl5zfrd");
    assert_eq!(view.questions.len(), 2);
    assert_eq!(view.questions[0].index, 1);
    assert!(view.questions[0].needs_fact);
    assert_eq!(view.questions[1].index, 2);
    assert!(view.questions[1].needs_fact);
    let first = &view.questions[0];
    let suggestion = first
        .suggestions
        .iter()
        .find(|item| item.topic == "payment_terms")
        .expect("payment_terms suggestion for question 1");
    assert_eq!(suggestion.sensitivity, "LOW");
    assert!(
        suggestion
            .values
            .iter()
            .any(|value| value.value == "within 3 weeks")
    );
    // MASKED cross-recipient entries are never offered; no private values leak.
    assert!(
        view.questions
            .iter()
            .flat_map(|question| question.suggestions.iter())
            .all(|item| item.sensitivity == "LOW")
    );
    let view_text = serde_json::to_string(&view).expect("serialize view");
    assert_absent(&view_text, PRIVATE_SENTINELS, "question suggestions view");
    assert_absent(&view_text, RAW_SENTINELS, "question suggestions view");
    assert!(!view_text.contains(PRIVATE_NAME_SENTINEL));

    // Apply the selected Suggestion plus a LOW custom answer and a NEVER STORE
    // custom answer through the reused suggestion-answer workflow.
    let accepted_from_preview = AcceptedSuggestion {
        entry_id: suggestion.entry_id.clone(),
        topic: suggestion.topic.clone(),
        value: "within 3 weeks".to_string(),
        source: Some(suggestion.source.clone()),
        sensitivity: Some(suggestion.sensitivity.clone()),
    };
    let custom_good = "Attached is the signed copy as requested.";
    match apply_suggestion_answers(
        &paths,
        &workspace,
        &SuggestionAnswersInput {
            language: "en".to_string(),
            recipient: "client".to_string(),
            selected: vec![accepted_from_preview.clone()],
            custom: vec![
                CustomSuggestionAnswer {
                    topic: "question_2".to_string(),
                    text: custom_good.to_string(),
                },
                CustomSuggestionAnswer {
                    topic: "question_3".to_string(),
                    text: "My password is Hunter2Secret".to_string(),
                },
            ],
        },
        NOW,
    ) {
        SuggestionAnswersOutcome::Applied {
            accepted_suggestions,
            rejected,
            ..
        } => {
            assert_eq!(accepted_suggestions.len(), 2);
            assert!(
                rejected
                    .iter()
                    .any(|item| item.topic == "question_3" && item.reason == "never_store")
            );
            assert!(accepted_suggestions.iter().any(
                |item| item.value == custom_good && item.sensitivity.as_deref() == Some("LOW")
            ));
            // Pending after apply is the suggestion-flow pending; draft
            // generation later replaces it with mode=reply.
            let pending_text =
                fs::read_to_string(workspace.join("feedback/pending.json")).expect("pending");
            assert!(!pending_text.contains("Hunter2Secret"));
            assert_absent(&pending_text, PRIVATE_SENTINELS, "suggestions pending");
            // Feed the accepted values into reply drafting.
            let composer = FakeComposer::with_responses([composer_text(&compose_reply(
                &english_with_custom_bodies(),
            ))]);
            let outcome = generate_reply_draft(
                &composer,
                &paths,
                &workspace,
                &ReplyDraftInput {
                    language: None,
                    accepted_suggestions,
                },
                EmbedderMode::Fake,
                Some(&harness.cache()),
                NOW,
            );
            let draft = generated(outcome);
            let prompt = &composer.prompts()[0];
            assert!(prompt.contains("within 3 weeks"));
            assert!(prompt.contains(custom_good));
            assert_absent(
                prompt,
                PRIVATE_SENTINELS,
                "reply prompt with accepted suggestions",
            );
            for option in &draft.options {
                assert!(option.body.contains("within 3 weeks"), "{}", option.body);
                assert!(option.body.contains(custom_good), "{}", option.body);
            }
            assert_eq!(draft.accepted_suggestions.len(), 2);
            assert!(draft.checks.all_passed, "{:?}", draft.checks);
            assert!(draft.checks.fact_passed, "{:?}", draft.checks);
            let pending: Value = serde_json::from_str(
                &fs::read_to_string(workspace.join("feedback/pending.json")).expect("pending"),
            )
            .expect("pending json");
            assert_eq!(pending["mode"], "reply");
            assert_eq!(pending["acceptedSuggestions"].as_array().unwrap().len(), 2);
            let pending_text = serde_json::to_string(&pending).expect("pending json");
            assert_absent(&pending_text, RAW_SENTINELS, "reply pending");
            assert_absent(&pending_text, PRIVATE_SENTINELS, "reply pending");
            assert!(!pending_text.contains("Hunter2Secret"));
        }
        other => panic!("expected Applied suggestion answers, got: {other:?}"),
    }
}

#[test]
fn restore_works_on_reply_drafts_without_composer_or_safe_zone_writes() {
    let harness = Harness::new("reply-restore");
    let workspace = standard_workspace(&harness);
    let paths = repo_pipeline_paths();
    analyze_incoming(&paths, &workspace, ANALYSIS_EN);
    let composer = FakeComposer::with_responses([composer_text(&compose_reply(&english_bodies()))]);
    let draft = generated(generate_reply_draft(
        &composer,
        &paths,
        &workspace,
        &ReplyDraftInput {
            language: None,
            accepted_suggestions: vec![AcceptedSuggestion {
                entry_id: "ans_en_payment_terms_1".to_string(),
                topic: "payment_terms".to_string(),
                value: "within 3 weeks".to_string(),
                source: Some("other_recipients".to_string()),
                sensitivity: Some("LOW".to_string()),
            }],
        },
        EmbedderMode::Fake,
        Some(&harness.cache()),
        NOW,
    ));
    assert_eq!(composer.call_count(), 1);

    // Restore snapshot works on the reply Draft and offers same-context
    // placeholder-mapping candidates plus own name.
    let snapshot = match get_restore_snapshot(&workspace, &draft.id) {
        RestoreSnapshotOutcome::Snapshot { snapshot } => snapshot,
        other => panic!("expected Restore snapshot, got: {other:?}"),
    };
    assert_eq!(snapshot.draft_id, draft.id);
    assert_eq!(snapshot.draft_mode, "reply");
    assert_eq!(snapshot.options.len(), 3);
    let option_one = &snapshot.options[0];
    let amount = option_one
        .placeholders
        .iter()
        .find(|item| item.placeholder == "<AMOUNT_1>")
        .expect("<AMOUNT_1> placeholder");
    assert!(
        amount
            .candidates
            .iter()
            .any(|candidate| candidate.value == "5,000 EGP"),
        "expected incoming redaction mapping candidate for <AMOUNT_1>: {amount:?}"
    );
    let email = option_one
        .placeholders
        .iter()
        .find(|item| item.placeholder == "<EMAIL_1>")
        .expect("<EMAIL_1> placeholder");
    assert!(
        email
            .candidates
            .iter()
            .any(|candidate| candidate.value == "private-raw-sentinel-7781@example.org")
    );
    let own_name = option_one
        .placeholders
        .iter()
        .find(|item| item.placeholder == "<ME>")
        .expect("<ME> placeholder");
    assert!(
        own_name
            .candidates
            .iter()
            .any(|candidate| candidate.value.contains("Mira Hanna"))
    );

    // Preview / copy / save are local-only: zero new Composer calls, Safe Zone
    // and drafts/feedback files unchanged, save writes only the Private Zone
    // restored file.
    let before: Vec<(PathBuf, Vec<u8>)> = {
        let mut files = Vec::new();
        walk_files(&workspace, &mut files);
        files
            .into_iter()
            .filter(|file| !file.starts_with(workspace.join("data/private/restored")))
            .map(|file| {
                let bytes = fs::read(&file).unwrap_or_default();
                (file, bytes)
            })
            .collect()
    };
    let selections = vec![
        selection("<AMOUNT_1>", "5,000 EGP"),
        selection("<ME>", "Mira Hanna"),
    ];
    let preview = match preview_restore(&workspace, &draft.id, 1, &selections) {
        RestorePreviewOutcome::Previewed { preview } => preview,
        other => panic!("expected Restore preview, got: {other:?}"),
    };
    assert!(preview.body.contains("5,000 EGP"));
    assert!(preview.body.contains("Mira Hanna"));
    assert!(!preview.body.contains("<AMOUNT_1>"));
    assert!(
        preview
            .remaining_placeholders
            .contains(&"<EMAIL_1>".to_string())
    );

    let clipboard = FakeClipboard::new();
    match copy_restore(&clipboard, &workspace, &draft.id, 1, &selections) {
        RestoreCopyOutcome::Copied {
            preview,
            clipboard: label,
        } => {
            assert_eq!(label, "test clipboard");
            assert_eq!(clipboard.text(), Some(preview.text));
        }
        other => panic!("expected Restore copied, got: {other:?}"),
    }
    match save_restore(&workspace, &draft.id, 1, &selections, NOW) {
        RestoreSaveOutcome::Saved { path, .. } => {
            assert!(path.starts_with("data/private/restored/"));
            let saved = fs::read_to_string(workspace.join(&path)).expect("saved restore");
            assert!(saved.contains("5,000 EGP"));
        }
        other => panic!("expected Restore saved, got: {other:?}"),
    }
    assert_eq!(
        composer.call_count(),
        1,
        "Restore must not call the Composer"
    );
    for (file, bytes) in before {
        if file.starts_with(workspace.join("data/private/restored")) {
            continue;
        }
        assert_eq!(
            fs::read(&file).unwrap_or_default(),
            bytes,
            "Restore modified non-restored file {}",
            file.display()
        );
    }
    assert!(!safe_zone_text(&workspace).contains("5,000 EGP"));
}

#[test]
fn reply_uses_sender_alias_for_suggestions_history_draft_and_restore_scoping() {
    let harness = Harness::new("reply-sender-alias");
    let workspace = standard_workspace(&harness);
    let paths = repo_pipeline_paths();
    let raw_alpha = "From: Alpha Sender <alpha-sender-sentinel@example.org>\nTo: Mira Hanna <mira@example.com>\nSubject: Alpha invoice\n\nplease confirm the invoice payment for 5,000 EGP is approved by 12 March 2026.\n\nThanks,\nAlpha Sender\n";
    let raw_beta = "From: Beta Sender <beta-sender-sentinel@example.net>\nTo: Mira Hanna <mira@example.com>\nSubject: Beta invoice\n\nplease confirm the invoice payment for 9,000 EGP is approved by 21 April 2027.\n\nThanks,\nBeta Sender\n";
    let alpha_analysis = "Sender category: client\nLanguage: en\nTone: urgent\nQuestions/requests:\n- confirm the invoice payment is approved\nDeadlines:\n- <DATE_1>\nClarifying question: NONE";
    let beta_analysis = "Sender category: client\nLanguage: en\nTone: urgent\nQuestions/requests:\n- confirm the invoice payment is approved\nDeadlines:\n- <DATE_2>\nClarifying question: NONE";

    let alpha_intake = analyze_custom_incoming(&paths, &workspace, raw_alpha, alpha_analysis);
    let beta_intake = analyze_custom_incoming(&paths, &workspace, raw_beta, beta_analysis);
    let alias_alpha = alpha_intake.recipient_alias.clone().expect("alpha alias");
    let alias_beta = beta_intake.recipient_alias.clone().expect("beta alias");
    assert_ne!(alias_alpha, alias_beta);
    assert_ne!(alias_alpha, "client");
    // Re-submit Alpha so the intake state used by Reply is Alpha's.
    let alpha_intake = analyze_custom_incoming(&paths, &workspace, raw_alpha, alpha_analysis);
    assert_eq!(
        alpha_intake.recipient_alias.as_deref(),
        Some(alias_alpha.as_str())
    );

    // Two-alias Answer Bank + Private Zone facts with sentinels.
    let entries = vec![
        json!({
            "id": "ans_alpha_quote",
            "topic": "payment_terms",
            "lang": "en",
            "answer_pattern": "Invoice payment ALPHA-HISTORY-TOKEN is approved.",
            "values_seen": [{
                "value": "<AMOUNT_1>",
                "count": 1,
                "first_used": "2026-11-20T09:00:00Z",
                "last_used": "2026-11-20T09:00:00Z",
                "recipient_aliases": [alias_alpha],
                "recipient_categories": ["client"],
                "source_ids": ["src_outlook_0001"]
            }],
            "last_used": "2026-11-20T09:00:00Z",
            "first_used": "2026-11-20T09:00:00Z",
            "recipient_categories": ["client"],
            "recipient_aliases": [alias_alpha],
            "source_ids": ["src_outlook_0001"],
            "sensitivity": "MASKED",
            "count": 1,
            "occurrences": [{
                "email_id": "em_alpha_history",
                "date": "2026-11-20T09:00:00Z",
                "recipient_alias": alias_alpha,
                "recipient_category": "client",
                "source_id": "src_outlook_0001",
                "value": "<AMOUNT_1>"
            }],
            "classSource": "script",
            "sensitivityHistory": []
        }),
        json!({
            "id": "ans_beta_quote",
            "topic": "payment_terms",
            "lang": "en",
            "answer_pattern": "Invoice payment BETA-HISTORY-TOKEN is approved.",
            "values_seen": [{
                "value": "<AMOUNT_2>",
                "count": 1,
                "first_used": "2026-11-21T09:00:00Z",
                "last_used": "2026-11-21T09:00:00Z",
                "recipient_aliases": [alias_beta],
                "recipient_categories": ["client"],
                "source_ids": ["src_outlook_0001"]
            }],
            "last_used": "2026-11-21T09:00:00Z",
            "first_used": "2026-11-21T09:00:00Z",
            "recipient_categories": ["client"],
            "recipient_aliases": [alias_beta],
            "source_ids": ["src_outlook_0001"],
            "sensitivity": "MASKED",
            "count": 1,
            "occurrences": [{
                "email_id": "em_beta_history",
                "date": "2026-11-21T09:00:00Z",
                "recipient_alias": alias_beta,
                "recipient_category": "client",
                "source_id": "src_outlook_0001",
                "value": "<AMOUNT_2>"
            }],
            "classSource": "script",
            "sensitivityHistory": []
        }),
    ];
    write_jsonl(&workspace.join("profile/answer_bank.jsonl"), &entries);
    write_json(
        &workspace.join("data/private/facts.json"),
        &json!({
            "schema": 1,
            "answerBank": {
                "ans_alpha_quote": {
                    (alias_alpha.clone()): {
                        "<AMOUNT_1>": {
                            "value": "ALPHA-FACT-SENTINEL",
                            "kind": "amount",
                            "count": 1,
                            "firstUsed": "2026-11-20T09:00:00Z",
                            "lastUsed": "2026-11-20T09:00:00Z"
                        }
                    }
                },
                "ans_beta_quote": {
                    (alias_beta.clone()): {
                        "<AMOUNT_1>": {
                            "value": "BETA-FACT-SENTINEL",
                            "kind": "amount",
                            "count": 1,
                            "firstUsed": "2026-11-21T09:00:00Z",
                            "lastUsed": "2026-11-21T09:00:00Z"
                        }
                    }
                }
            }
        }),
    );

    // Per-question suggestions use the sender alias: same-alias MASKED value
    // and history line only, never the other alias.
    let view = suggested(preview_reply_question_suggestions(
        &paths, &workspace, None, NOW,
    ));
    assert_eq!(view.recipient, alias_alpha);
    let first = &view.questions[0];
    assert!(
        first
            .suggestions
            .iter()
            .any(|item| item.entry_id == "ans_alpha_quote"
                && item.values.iter().any(|value| value.value == "<AMOUNT_1>"))
    );
    assert!(
        !first
            .suggestions
            .iter()
            .any(|item| item.entry_id == "ans_beta_quote")
    );
    let view_text = serde_json::to_string(&view).expect("view json");
    assert!(!view_text.contains("BETA-HISTORY-TOKEN"));
    assert!(!view_text.contains("<AMOUNT_2>"));
    let history = first.history_line.as_deref().unwrap_or_default();
    assert!(
        history.starts_with("Previous with this recipient:"),
        "{history}"
    );
    assert!(history.contains("ALPHA-HISTORY-TOKEN"), "{history}");
    assert!(!history.contains("BETA-HISTORY-TOKEN"), "{history}");

    // Reply Draft uses the sender alias and remains Restore-compatible.
    let bodies = [
        "Hi <PERSON_1>,\n\nApproved: invoice payment <AMOUNT_1> is confirmed. The unrelated beta code <AMOUNT_2> stays unresolved. Sent the signed copy to <EMAIL_1>. Delivery takes within 3 weeks.\n\nBest,",
        "Hi <PERSON_1>,\n\nConfirmed, the invoice payment for <AMOUNT_1> is approved. I attached the signed copy for <EMAIL_1>; handover takes within 3 weeks. Reference <AMOUNT_2> is unrelated.\n\nBest,",
        "Hi <PERSON_1>,\n\nYes, invoice payment <AMOUNT_1> is approved. The signed copy goes to <EMAIL_1>, and the report is ready within 3 weeks. Ignore <AMOUNT_2>.\n\nBest,",
    ];
    let reply_text = compose_reply(&bodies);
    let composer = FakeComposer::with_responses([
        composer_text(&reply_text),
        composer_text(&reply_text),
        composer_text(&reply_text),
    ]);
    let draft = generated(generate_reply_draft(
        &composer,
        &paths,
        &workspace,
        &ReplyDraftInput {
            language: None,
            accepted_suggestions: vec![AcceptedSuggestion {
                entry_id: "ans_alpha_quote".to_string(),
                topic: "payment_terms".to_string(),
                value: "<AMOUNT_1>".to_string(),
                source: Some("same_recipient".to_string()),
                sensitivity: Some("MASKED".to_string()),
            }],
        },
        EmbedderMode::Fake,
        Some(&harness.cache()),
        NOW,
    ));
    assert!(draft.checks.all_passed, "{:?}", draft.checks);
    assert_eq!(
        draft.request.recipient_alias.as_deref(),
        Some(alias_alpha.as_str())
    );
    assert_eq!(draft.request.recipient, alias_alpha);
    let snapshot = match get_restore_snapshot(&workspace, &draft.id) {
        RestoreSnapshotOutcome::Snapshot { snapshot } => snapshot,
        other => panic!("expected Restore snapshot, got: {other:?}"),
    };
    assert_eq!(
        snapshot.recipient_alias.as_deref(),
        Some(alias_alpha.as_str())
    );
    let all_candidates: Vec<String> = snapshot
        .options
        .iter()
        .flat_map(|option| option.placeholders.iter())
        .flat_map(|placeholder| placeholder.candidates.iter())
        .map(|candidate| candidate.value.clone())
        .collect();
    assert!(
        all_candidates
            .iter()
            .any(|value| value == "ALPHA-FACT-SENTINEL"),
        "{all_candidates:?}"
    );
    assert!(
        !all_candidates
            .iter()
            .any(|value| value == "BETA-FACT-SENTINEL"),
        "{all_candidates:?}"
    );
    assert!(
        !all_candidates.iter().any(|value| value == "9,000 EGP"),
        "{all_candidates:?}"
    );
    let snapshot_text = serde_json::to_string(&snapshot).expect("snapshot json");
    assert!(!snapshot_text.contains("BETA-FACT-SENTINEL"));
    assert!(!snapshot_text.contains("beta-sender-sentinel"));
}

#[test]
fn workspace_reply_prompt_override_is_used_with_safe_zone_variables_only() {
    let harness = Harness::new("reply-prompt-override");
    let workspace = standard_workspace(&harness);
    let paths = repo_pipeline_paths();
    analyze_incoming(&paths, &workspace, ANALYSIS_EN);
    write_json(
        &workspace.join("prompts/overrides.json"),
        &json!({
            "reply": "CUSTOM REPLY PROMPT OVERRIDE SENTINEL\nLanguage: {{language}}\nIncoming: {{incoming_safe_email}}\nContext: {{safe_zone_context}}\nAccepted: {{accepted_suggestions}}\nRequest: {{request}}\n"
        }),
    );
    let composer = FakeComposer::with_responses([composer_text(&compose_reply(&english_bodies()))]);
    let draft = generated(generate_reply_draft(
        &composer,
        &paths,
        &workspace,
        &ReplyDraftInput {
            language: None,
            accepted_suggestions: vec![AcceptedSuggestion {
                entry_id: "ans_en_payment_terms_1".to_string(),
                topic: "payment_terms".to_string(),
                value: "within 3 weeks".to_string(),
                source: Some("other_recipients".to_string()),
                sensitivity: Some("LOW".to_string()),
            }],
        },
        EmbedderMode::Fake,
        Some(&harness.cache()),
        NOW,
    ));
    let prompt = &composer.prompts()[0];
    assert!(prompt.starts_with("CUSTOM REPLY PROMPT OVERRIDE SENTINEL"));
    assert!(prompt.contains(INCOMING_REDACTED_BODY_SENTINEL));
    assert!(prompt.contains(EN_STYLE_SENTINEL));
    assert!(prompt.contains("within 3 weeks"));
    assert_absent(prompt, RAW_SENTINELS, "override prompt raw");
    assert_absent(prompt, PRIVATE_SENTINELS, "override prompt private");
    assert!(draft.checks.all_passed, "{:?}", draft.checks);
}

#[test]
fn reply_drafting_routes_real_composer_calls_by_active_provider_profile() {
    let harness = Harness::new("reply-draft-routing");
    let workspace = standard_workspace(&harness);
    let paths = repo_pipeline_paths();
    analyze_incoming(&paths, &workspace, ANALYSIS_EN);
    let settings = InMemorySettingsStore::new();
    let key = "nvapi-reply-draft-routing-0123456789";
    let credentials = InMemoryCredentialStore::with_secret(key);
    let reply_text = compose_reply(&english_bodies());
    let nim_body = json!({
        "model": NIM_MODEL_ID,
        "choices": [{"message": {"role": "assistant", "content": reply_text}}],
        "usage": {"prompt_tokens": 10, "completion_tokens": 10}
    })
    .to_string();
    let http = FakeHttpTransport::with_responses([Ok(HttpResponse {
        status: 200,
        body: nim_body,
    })]);
    let free =
        FakeComposer::with_responses([composer_text(&reply_text), composer_text(&reply_text)]);
    let routed = RoutedComposer::new(&settings, &credentials, &http, &free);
    let input = ReplyDraftInput {
        language: None,
        accepted_suggestions: vec![AcceptedSuggestion {
            entry_id: "ans_en_payment_terms_1".to_string(),
            topic: "payment_terms".to_string(),
            value: "within 3 weeks".to_string(),
            source: Some("other_recipients".to_string()),
            sensitivity: Some("LOW".to_string()),
        }],
    };

    assert!(matches!(
        generate_reply_draft(
            &routed,
            &paths,
            &workspace,
            &input,
            EmbedderMode::Fake,
            Some(&harness.cache()),
            NOW
        ),
        ReplyDraftOutcome::Generated { .. }
    ));
    assert_eq!(free.call_count(), 1);
    assert_eq!(http.call_count(), 0);

    activate_provider_profile(NIM_PROFILE_ID, &settings, &credentials).expect("switch to NIM");
    assert!(matches!(
        generate_reply_draft(
            &routed,
            &paths,
            &workspace,
            &input,
            EmbedderMode::Fake,
            Some(&harness.cache()),
            NOW
        ),
        ReplyDraftOutcome::Generated { .. }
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
    assert!(prompt.contains("You write candidate Replies"));
    assert_absent(prompt, RAW_SENTINELS, "NIM reply draft prompt");
    assert!(!request.body.contains(key));

    activate_provider_profile(FREE_PROFILE_ID, &settings, &credentials).expect("switch back");
    assert!(matches!(
        generate_reply_draft(
            &routed,
            &paths,
            &workspace,
            &input,
            EmbedderMode::Fake,
            Some(&harness.cache()),
            NOW
        ),
        ReplyDraftOutcome::Generated { .. }
    ));
    assert_eq!(free.call_count(), 2);
    assert_eq!(http.call_count(), 1);
}

#[test]
fn errors_are_clear_and_missing_intake_never_calls_composer() {
    let harness = Harness::new("reply-errors");
    let workspace = standard_workspace(&harness);
    let paths = repo_pipeline_paths();
    let composer = FakeComposer::new();
    let outcome = generate_reply_draft(
        &composer,
        &paths,
        &workspace,
        &ReplyDraftInput::default(),
        EmbedderMode::Fake,
        Some(&harness.cache()),
        NOW,
    );
    match outcome {
        ReplyDraftOutcome::Failure { code, .. } => {
            assert_eq!(code, reply_draft::ReplyDraftErrorCode::IntakeMissing);
        }
        other => panic!("expected intake missing failure, got: {other:?}"),
    }
    assert_eq!(composer.call_count(), 0);

    analyze_incoming(&paths, &workspace, ANALYSIS_EN);
    // Invalid language override and invalid accepted MASKED suggestion fail
    // before any Composer call.
    match generate_reply_draft(
        &composer,
        &paths,
        &workspace,
        &ReplyDraftInput {
            language: Some("fr".to_string()),
            accepted_suggestions: Vec::new(),
        },
        EmbedderMode::Fake,
        Some(&harness.cache()),
        NOW,
    ) {
        ReplyDraftOutcome::Invalid { field, .. } => assert_eq!(field, "language"),
        other => panic!("expected invalid language, got: {other:?}"),
    }
    match generate_reply_draft(
        &composer,
        &paths,
        &workspace,
        &ReplyDraftInput {
            language: None,
            accepted_suggestions: vec![AcceptedSuggestion {
                entry_id: "e".to_string(),
                topic: "quotes_prices".to_string(),
                value: "5,000 EGP".to_string(),
                source: Some("same_recipient".to_string()),
                sensitivity: Some("MASKED".to_string()),
            }],
        },
        EmbedderMode::Fake,
        Some(&harness.cache()),
        NOW,
    ) {
        ReplyDraftOutcome::Invalid { field, .. } => assert_eq!(field, "acceptedSuggestions"),
        other => panic!("expected invalid accepted suggestion, got: {other:?}"),
    }
    assert_eq!(composer.call_count(), 0);
    // No reply draft or pending was persisted by failed attempts.
    assert!(!workspace.join("feedback/pending.json").exists());

    // Missing workspace and missing bundle are distinct failures.
    match preview_reply_question_suggestions(&paths, &harness.root.join("missing"), None, NOW) {
        ReplyQuestionSuggestionsOutcome::Failure { code, .. } => {
            assert_eq!(code, reply_draft::ReplyDraftErrorCode::WorkspaceMissing)
        }
        other => panic!("expected workspace missing, got: {other:?}"),
    }

    // Composer failure maps to a clear failure.
    let failing = FakeComposer::with_responses([Err(
        email_style_agent_lib::composer::ComposerFailure::SpawnFailed("boom".to_string()),
    )]);
    match generate_reply_draft(
        &failing,
        &paths,
        &workspace,
        &ReplyDraftInput {
            language: None,
            accepted_suggestions: Vec::new(),
        },
        EmbedderMode::Fake,
        Some(&harness.cache()),
        NOW,
    ) {
        ReplyDraftOutcome::Failure { code, .. } => {
            assert_eq!(code, reply_draft::ReplyDraftErrorCode::InvocationFailed)
        }
        other => panic!("expected composer failure, got: {other:?}"),
    }
}
