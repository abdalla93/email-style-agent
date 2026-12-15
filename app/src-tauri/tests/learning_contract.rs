//! Workflow-seam contract tests for Stage 8 Pick / Edit / Final (ticket 19).
//!
//! Uses temporary Workspaces, the real embedded CPython 3.13.17 interpreter,
//! FakeComposer to generate a Draft and a Reply Draft, deterministic fake
//! embedder mode, synthetic Safe Zone profile fixtures, and Private Zone
//! sentinel values proving the two-zone split (raw edits/finals only in the
//! Private Zone, redacted copies in feedback/Safe Zone/index, no Composer calls
//! for Pick/Edit/Final).

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use email_style_agent_lib::composer::RawComposerOutput;
use email_style_agent_lib::draft::{
    AcceptedSuggestion, Draft, DraftOutcome, DraftRequestInput, generate_draft,
};
use email_style_agent_lib::index::{BuildIndexOutcome, EmbedderMode, build_index};
use email_style_agent_lib::learning::{
    EditInput, FinalInput, LearningErrorCode, LearningOutcome, PickInput, apply_edit,
    finalize_draft, pick_option,
};
use email_style_agent_lib::pipeline::{self, PipelineMode, PipelinePaths, resolve_pipeline_root};
use email_style_agent_lib::reply::{ReplyOutcome, submit_reply};
use email_style_agent_lib::reply_draft::{
    ReplyDraftInput, ReplyDraftOutcome, generate_reply_draft,
};
use email_style_agent_lib::testing::{FakeComposer, FakeResponse};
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

const ANALYSIS_EN: &str = "Sender category: client\nLanguage: en\nTone: urgent\nQuestions/requests:\n- confirm the invoice payment for <AMOUNT_1> is approved\n- send the signed copy to <EMAIL_1>\nDeadlines:\n- <DATE_1>\nClarifying question: NONE";

/// Raw values typed into edited/final text in tests. They may appear ONLY in
/// Private Zone raw files.
const EDIT_SENTINELS: &[&str] = &[
    "Zylophone",
    "7,500 EGP",
    "18 April 2026",
    "private-final-sentinel@example.org",
    "+20 10 7777 6666",
];

const EDIT_RAW_BODY: &str = "Hi <PERSON_1>,\n\nPlease confirm the invoice payment for 7,500 EGP by 18 April 2026 and send it to private-final-sentinel@example.org. Call +20 10 7777 6666 and loop in Zylophone. finalpromo\n\nThanks,";

struct Harness {
    root: PathBuf,
}

impl Harness {
    fn new(label: &str) -> Self {
        let root = std::env::temp_dir()
            .join("email-style-agent-learning-tests")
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
            "data/private/eml",
            "data/private/maps",
            "data/private/review",
            "data/private/inbox",
            "data/private/restored",
            "data/private/drafts",
            "data/private/edits",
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

fn read_json(path: &Path) -> Value {
    serde_json::from_str(&fs::read_to_string(path).expect("read json")).expect("json")
}

fn read_jsonl(path: &Path) -> Vec<Value> {
    let Ok(text) = fs::read_to_string(path) else {
        return Vec::new();
    };
    text.lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| serde_json::from_str::<Value>(line).expect("jsonl row"))
        .collect()
}

fn make_record(
    id: &str,
    language: &str,
    email_type: &str,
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
    let en_bodies = [
        "Alpha briefing covers quarterly milestones for the client account finalpromo.",
        "Bravo summary lists vendor contacts and delivery windows clearly today finalpromo.",
        "Charlie memo confirms planning steps for the regional office team finalpromo.",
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
        "Generic AI opener\nأتمنى أن تكون بخير\n",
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
    fs::write(
        workspace.join("profile/CHANGELOG.md"),
        "# Learning changelog\n\n- old entry\n",
    )
    .expect("changelog");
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
            ],
            "avoidPhrases": {
                "path": "profile/avoid_phrases.txt",
                "phrases": ["Generic AI opener", "أتمنى أن تكون بخير"],
                "removed": []
            }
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
}

fn seed_private_sentinels(workspace: &Path) {
    fs::write(
        workspace.join("data/private/raw/secret.eml"),
        "From: Private Email <private-raw-sentinel-7781@example.org>\r\nSubject: PRIVATE-RAW-SENTINEL-9001\r\n\r\nPRIVATE-RAW-SENTINEL-9001\r\n",
    )
    .expect("private raw");
    write_json(
        &workspace.join("data/private/facts.json"),
        &json!({"existingFact": "PRIVATE-FACT-SENTINEL-9002"}),
    );
    fs::write(
        workspace.join("data/private/maps/names.txt"),
        "Zylophone\nPRIVATE-RAW-SENTINEL-9001\nMira Hanna\nFriend One\n",
    )
    .expect("names");
    write_json(
        &workspace.join("data/private/maps/identity_sources.json"),
        &json!({
            "schema": 1,
            "my_names": ["Mira Hanna", "Mira"],
            "display_names": ["Friend One", "Zylophone"],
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

fn compose_draft(bodies: &[&str; 3]) -> String {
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

fn generate_test_draft(composer: &FakeComposer, paths: &PipelinePaths, workspace: &Path) -> Draft {
    let input = DraftRequestInput {
        draft_type: "payment".to_string(),
        language: "en".to_string(),
        recipient: "rcpt_client_a".to_string(),
        context: "Please confirm the invoice payment is approved and send the signed copy."
            .to_string(),
        context_send_as_typed: false,
        accepted_suggestions: vec![AcceptedSuggestion {
            entry_id: "ans_en_payment_terms_1".to_string(),
            topic: "payment_terms".to_string(),
            value: "within 3 weeks".to_string(),
            source: Some("other_recipients".to_string()),
            sensitivity: Some("LOW".to_string()),
        }],
    };
    match generate_draft(
        composer,
        paths,
        workspace,
        &input,
        EmbedderMode::Fake,
        None,
        NOW,
    ) {
        DraftOutcome::Generated { draft, .. } => draft,
        other => panic!("expected Generated draft, got: {other:?}"),
    }
}

fn compose_reply() -> String {
    compose_draft(&[
        "Hi <PERSON_1>,\n\nApproved: invoice payment <AMOUNT_1>. Sent the signed copy to <EMAIL_1>. Delivery takes within 3 weeks.\n\nBest,",
        "Hi <PERSON_1>,\n\nConfirmed, the invoice payment for <AMOUNT_1> is approved. I attached the signed copy for <EMAIL_1>; handover takes within 3 weeks.\n\nBest,",
        "Hi <PERSON_1>,\n\nYes, invoice payment <AMOUNT_1> is approved. The signed copy goes to <EMAIL_1>, and the report is ready within 3 weeks.\n\nBest,",
    ])
}

fn analyze_incoming(
    paths: &PipelinePaths,
    workspace: &Path,
) -> email_style_agent_lib::reply::ReplyIntakeResult {
    let composer = FakeComposer::with_responses([composer_text(ANALYSIS_EN)]);
    match submit_reply(
        paths,
        workspace,
        &composer,
        RAW_EMAIL,
        EmbedderMode::Fake,
        None,
        NOW,
    ) {
        ReplyOutcome::Analyzed { result } => result,
        other => panic!("expected Analyzed reply intake, got: {other:?}"),
    }
}

fn generate_test_reply_draft(paths: &PipelinePaths, workspace: &Path) -> Draft {
    let composer = FakeComposer::with_responses([composer_text(&compose_reply())]);
    let accepted = AcceptedSuggestion {
        entry_id: "ans_en_payment_terms_1".to_string(),
        topic: "payment_terms".to_string(),
        value: "within 3 weeks".to_string(),
        source: Some("other_recipients".to_string()),
        sensitivity: Some("LOW".to_string()),
    };
    match generate_reply_draft(
        &composer,
        paths,
        workspace,
        &ReplyDraftInput {
            language: None,
            accepted_suggestions: vec![accepted],
        },
        EmbedderMode::Fake,
        None,
        NOW,
    ) {
        ReplyDraftOutcome::Generated { draft, .. } => draft,
        other => panic!("expected Generated reply draft, got: {other:?}"),
    }
}

fn completed(outcome: LearningOutcome) -> email_style_agent_lib::learning::LearningResult {
    match outcome {
        LearningOutcome::Completed { result } => result,
        other => panic!("expected Completed learning outcome, got: {other:?}"),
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
        if file.starts_with(&private)
            || file.file_name().and_then(|name| name.to_str()) == Some("setup_state.json")
        {
            continue;
        }
        if file.extension().and_then(|ext| ext.to_str()) == Some("sqlite") {
            continue;
        }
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

fn run_retrieve(paths: &PipelinePaths, workspace: &Path, query: &str, k: u32) -> Value {
    let args: Vec<OsString> = vec![
        "--workspace".into(),
        workspace.as_os_str().to_os_string(),
        "--lang".into(),
        "en".into(),
        "--query".into(),
        query.into(),
        "--k".into(),
        k.to_string().into(),
        "--embedder".into(),
        "fake".into(),
        "--now".into(),
        NOW.into(),
    ];
    let output = pipeline::run_pipeline_script(
        paths,
        &paths.retrieve_script(),
        &args,
        workspace,
        Duration::from_secs(120),
    )
    .expect("retrieve invocation");
    assert_eq!(
        output.exit_code,
        Some(0),
        "retrieve failed: {}",
        output.stderr
    );
    let line = output
        .stdout
        .lines()
        .rev()
        .find(|line| !line.trim().is_empty())
        .expect("retrieve output");
    serde_json::from_str::<Value>(line).expect("retrieve json")
}

#[test]
fn draft_pick_edit_final_workflow_logs_weights_diff_redaction_index_snapshot_and_summary() {
    let harness = Harness::new("draft-learning");
    let workspace = standard_workspace(&harness);
    let paths = repo_pipeline_paths();

    let composer = FakeComposer::with_responses([composer_text(&compose_reply())]);
    let draft = generate_test_draft(&composer, &paths, &workspace);
    let composer_calls_after_generate = composer.call_count();
    assert_eq!(composer_calls_after_generate, 1);
    assert_eq!(draft.options.len(), 3);
    assert!(draft.checks.all_passed, "{:?}", draft.checks);
    assert!(draft.options[0].variation_id.is_some());

    let weights_before = read_json(&workspace.join("profile/weights.json"));

    // PICK: one-line summary, choice log, weights math, snapshot pre-change,
    // CHANGELOG entry, no Composer call.
    let pick_outcome = pick_option(
        &paths,
        &workspace,
        &PickInput {
            draft_id: draft.id.clone(),
            option_index: 1,
            critique: None,
        },
        NOW,
    );
    let pick = completed(pick_outcome);
    assert_eq!(pick.action, "pick");
    assert!(!pick.summary.contains('\n'));
    assert!(pick.summary.starts_with("Picked Option 1"));
    assert_eq!(composer.call_count(), composer_calls_after_generate);
    let choices = read_jsonl(&workspace.join("feedback/choices.jsonl"));
    assert_eq!(choices.len(), 1);
    for field in [
        "timestamp",
        "mode",
        "type",
        "language",
        "recipientCategory",
        "contextSummary",
        "optionsShown",
        "chosen",
        "acceptedSuggestions",
        "exemplarIds",
    ] {
        assert!(choices[0].get(field).is_some(), "missing field {field}");
    }
    assert_eq!(choices[0]["mode"], "draft");
    assert_eq!(choices[0]["type"], "payment");
    assert_eq!(choices[0]["language"], "en");
    assert_eq!(choices[0]["recipientCategory"], "client");
    assert_eq!(choices[0]["optionsShown"].as_array().unwrap().len(), 3);
    assert_eq!(choices[0]["chosen"]["optionIndex"], 1);
    let weights_after = read_json(&workspace.join("profile/weights.json"));
    let chosen_variation = draft.options[0].variation_id.clone().unwrap();
    let before_weight =
        weights_before["types"]["payment"]["en"]["variations"][&chosen_variation]["weight"]
            .as_f64()
            .unwrap();
    let after_weight =
        weights_after["types"]["payment"]["en"]["variations"][&chosen_variation]["weight"]
            .as_f64()
            .unwrap();
    assert!(after_weight > before_weight);
    for (vid, entry) in weights_after["types"]["payment"]["en"]["variations"]
        .as_object()
        .unwrap()
    {
        let weight = entry["weight"].as_f64().unwrap();
        assert!(weight >= 0.1 - 1e-9, "{vid} weight {weight} below floor");
        if vid != &chosen_variation {
            let before = weights_before["types"]["payment"]["en"]["variations"][vid]["weight"]
                .as_f64()
                .unwrap();
            assert!(weight < before, "{vid} weight should be lowered");
        }
    }
    let sum: f64 = weights_after["types"]["payment"]["en"]["variations"]
        .as_object()
        .unwrap()
        .values()
        .map(|entry| entry["weight"].as_f64().unwrap())
        .sum();
    assert!((sum - 1.0).abs() < 0.001, "weights sum {sum}");
    assert!(pick.weights.updated);
    let snapshot_dir = workspace.join(&pick.snapshot_path);
    assert!(snapshot_dir.is_dir());
    let snap_weights = read_json(&snapshot_dir.join("weights.json"));
    assert!(
        (snap_weights["types"]["payment"]["en"]["variations"][&chosen_variation]["weight"]
            .as_f64()
            .unwrap()
            - before_weight)
            .abs()
            < 1e-9
    );
    let changelog = fs::read_to_string(workspace.join("profile/CHANGELOG.md")).unwrap();
    assert!(changelog.contains("old entry"));
    assert!(changelog.contains("Pick:"));
    assert!(changelog.contains(&pick.summary));

    // Two more consistent picks make a client category preference.
    let mut third_pick = None;
    for attempt in 0..2 {
        let repeated = completed(pick_option(
            &paths,
            &workspace,
            &PickInput {
                draft_id: draft.id.clone(),
                option_index: 1,
                critique: None,
            },
            NOW,
        ));
        assert!(!repeated.summary.contains('\n'));
        if attempt == 1 {
            third_pick = Some(repeated);
        }
    }
    let third_pick = third_pick.expect("third pick");
    let category_preference = third_pick
        .weights
        .category_preference
        .as_ref()
        .expect("consistent category picks should establish a category preference");
    assert_eq!(category_preference.category, "client");
    assert_eq!(category_preference.variation_id, chosen_variation);
    assert_eq!(category_preference.streak, 3);
    assert!(third_pick.summary.contains("client now prefers"));
    let preference = read_json(&workspace.join("profile/weights.json"));
    let category_weights: Vec<f64> = preference["types"]["payment"]["en"]["variations"]
        .as_object()
        .unwrap()
        .values()
        .map(|entry| entry["recipientCategories"]["client"].as_f64().unwrap())
        .collect();
    assert!(category_weights.iter().all(|weight| *weight >= 0.1 - 1e-9));
    assert!((category_weights.iter().sum::<f64>() - 1.0).abs() < 0.001);
    assert!(
        preference["types"]["payment"]["en"]["variations"][&chosen_variation]["recipientCategories"]
            ["client"]
            .as_f64()
            .unwrap() > 0.7
    );
    assert_eq!(
        read_jsonl(&workspace.join("feedback/choices.jsonl")).len(),
        3
    );

    // EDIT: raw pair only in Private Zone, redacted feedback log, diff computed,
    // criticized/removed phrases feed avoid list, snapshot + CHANGELOG.
    let edit_outcome = apply_edit(
        &paths,
        &workspace,
        &EditInput {
            draft_id: draft.id.clone(),
            option_index: 1,
            subject: "Updated invoice payment 18 April 2026".to_string(),
            body: EDIT_RAW_BODY.to_string(),
            critique: Some(
                "Avoid \"I hope this email finds you well\" and keep it short.".to_string(),
            ),
        },
        "2026-12-15T12:01:00Z",
    );
    let edit = completed(edit_outcome);
    assert_eq!(composer.call_count(), composer_calls_after_generate);
    assert_eq!(edit.action, "edit");
    assert!(!edit.summary.contains('\n'));
    assert!(edit.summary.contains("raw pair saved in Private Zone"));
    let edit_result = edit.edit.as_ref().expect("edit result");
    assert!(edit_result.diff.subject_changed);
    assert!(edit_result.diff.signoff_changed);
    assert!(edit_result.diff.word_delta != 0);
    assert!(!edit_result.diff.removed_phrases.is_empty());
    assert!(!edit_result.diff.added_phrases.is_empty());
    assert!(!edit_result.final_text.body.contains("\n\n\n"));
    assert_absent(
        &format!(
            "{}\n{}",
            edit_result.final_text.subject, edit_result.final_text.body
        ),
        EDIT_SENTINELS,
        "returned redacted edit",
    );
    assert_absent(&edit.summary, EDIT_SENTINELS, "edit summary");
    let private_edit_path = workspace.join(&edit_result.private_path);
    assert!(edit_result.private_path.starts_with("data/private/edits/"));
    let private_edit_text = fs::read_to_string(&private_edit_path).expect("private edit file");
    for sentinel in EDIT_SENTINELS {
        assert!(
            private_edit_text.contains(sentinel),
            "private raw edit missing {sentinel}"
        );
        assert!(
            !non_private_text(&workspace).contains(sentinel),
            "non-private content leaked {sentinel}"
        );
    }
    let edit_rows = read_jsonl(&workspace.join("feedback/edits.jsonl"));
    assert_eq!(edit_rows.len(), 1);
    assert_eq!(edit_rows[0]["editId"], edit_result.edit_id);
    assert!(edit_rows[0]["critiqueProvided"].as_bool().unwrap());
    assert_absent(
        &edit_rows[0].to_string(),
        EDIT_SENTINELS,
        "feedback edits log",
    );
    let avoid_text = fs::read_to_string(workspace.join("profile/avoid_phrases.txt")).unwrap();
    assert!(avoid_text.contains("I hope this email finds you well"));
    assert_absent(&avoid_text, EDIT_SENTINELS, "avoid phrases");
    let state = read_json(&workspace.join("profile/email_types_state.json"));
    assert!(
        state["avoidPhrases"]["phrases"]
            .as_array()
            .unwrap()
            .iter()
            .any(|item| item.as_str() == Some("I hope this email finds you well"))
    );
    assert!(workspace.join(&edit.snapshot_path).is_dir());
    assert!(
        fs::read_to_string(workspace.join("profile/CHANGELOG.md"))
            .unwrap()
            .contains("Edit:")
    );

    // FINAL: local redaction first, approved_draft promotion (redacted only),
    // snapshot + CHANGELOG, one-line summary, no Composer call.
    let final_outcome = finalize_draft(
        &paths,
        &workspace,
        &FinalInput {
            draft_id: draft.id.clone(),
            option_index: 1,
            subject: "Final invoice payment 18 April 2026".to_string(),
            body: EDIT_RAW_BODY.to_string(),
        },
        "2026-12-15T12:02:00Z",
    );
    let final_result = completed(final_outcome);
    let wire = serde_json::to_value(&final_result).expect("learning result wire json");
    assert!(
        wire.get("final")
            .and_then(|value| value.get("finalId"))
            .and_then(|value| value.as_str())
            .is_some(),
        "frontend contract expects the Final result under `final`"
    );
    assert!(wire.get("finalResult").is_none());
    assert_eq!(composer.call_count(), composer_calls_after_generate);
    assert_eq!(final_result.action, "final");
    assert!(!final_result.summary.contains('\n'));
    assert!(final_result.summary.contains("approved_draft"));
    let final_info = final_result.final_result.as_ref().expect("final result");
    assert!(final_info.promoted);
    assert_eq!(final_info.source, "approved_draft");
    assert!((final_info.cap_fraction - 0.4).abs() < 1e-9);
    assert_absent(
        &format!("{}\n{}", final_info.subject, final_info.body),
        EDIT_SENTINELS,
        "returned redacted final",
    );
    let private_final_text =
        fs::read_to_string(workspace.join(&final_info.private_path)).expect("private final");
    for sentinel in EDIT_SENTINELS {
        assert!(private_final_text.contains(sentinel));
        assert!(!non_private_text(&workspace).contains(sentinel));
    }
    let finals_rows = read_jsonl(&workspace.join("feedback/finals.jsonl"));
    assert_eq!(finals_rows.len(), 1);
    assert_eq!(finals_rows[0]["source"], "approved_draft");
    assert_eq!(finals_rows[0]["indexId"], final_info.index_id);
    assert_absent(
        &finals_rows[0].to_string(),
        EDIT_SENTINELS,
        "feedback finals log",
    );
    let approved_rows = read_jsonl(&workspace.join("data/safe/approved_drafts.jsonl"));
    assert_eq!(approved_rows.len(), 1);
    assert_eq!(approved_rows[0]["source"], "approved_draft");
    assert_absent(
        &approved_rows[0].to_string(),
        EDIT_SENTINELS,
        "approved drafts store",
    );
    assert!(workspace.join(&final_result.snapshot_path).is_dir());
    let changelog = fs::read_to_string(workspace.join("profile/CHANGELOG.md")).unwrap();
    assert!(changelog.contains("Final:"));
    assert!(changelog.contains(&final_result.summary));

    // Retrieval returns the promoted redacted approved_draft.
    let retrieved = run_retrieve(&paths, &workspace, "finalpromo", 5);
    assert_eq!(retrieved["status"], "ok");
    let results = retrieved["results"].as_array().unwrap();
    let promoted = results
        .iter()
        .find(|item| item["id"].as_str() == Some(final_info.index_id.as_str()))
        .expect("promoted approved_draft returned by retrieval");
    assert_eq!(promoted["source"], "approved_draft");
    assert!(promoted["body"].as_str().unwrap().contains("<AMOUNT_"));
    assert_absent(&retrieved.to_string(), EDIT_SENTINELS, "retrieval result");

    // Approved-draft 40% cap: promote 3 more approved drafts, retrieve k=5.
    for index in 0..2 {
        let extra = completed(finalize_draft(
            &paths,
            &workspace,
            &FinalInput {
                draft_id: draft.id.clone(),
                option_index: 2,
                subject: format!("Approved invoice draft {index}"),
                body: format!(
                    "Hi <PERSON_1>,\n\nConfirmed invoice payment finalpromo variant {index} for <AMOUNT_1>.\n\nBest,"
                ),
            },
            &format!("2026-12-15T12:0{}:00Z", index + 3),
        ));
        assert!(extra.final_result.as_ref().unwrap().promoted);
    }
    let capped = run_retrieve(&paths, &workspace, "finalpromo", 5);
    let selected = capped["results"].as_array().unwrap();
    let approved_count = selected
        .iter()
        .filter(|item| item["source"].as_str() == Some("approved_draft"))
        .count();
    assert!(
        approved_count >= 1,
        "expected some approved drafts selected"
    );
    assert!(
        approved_count <= (0.4 * selected.len() as f64).floor() as usize,
        "approved drafts {approved_count} exceeded 40% cap of {}",
        selected.len()
    );

    // Error states are safe and do not mutate state.
    let missing = pick_option(
        &paths,
        &workspace,
        &PickInput {
            draft_id: "draft_does_not_exist".to_string(),
            option_index: 1,
            critique: None,
        },
        NOW,
    );
    assert!(matches!(
        missing,
        LearningOutcome::Failure {
            code: LearningErrorCode::DraftNotFound,
            ..
        }
    ));
    let invalid = apply_edit(
        &paths,
        &workspace,
        &EditInput {
            draft_id: draft.id.clone(),
            option_index: 9,
            subject: "x".to_string(),
            body: "y".to_string(),
            critique: None,
        },
        NOW,
    );
    assert!(matches!(invalid, LearningOutcome::Invalid { field, .. } if field == "optionIndex"));
}

#[test]
fn reply_draft_pick_edit_final_workflow_is_two_zone_safe_and_no_composer() {
    let harness = Harness::new("reply-learning");
    let workspace = standard_workspace(&harness);
    let paths = repo_pipeline_paths();

    let intake = analyze_incoming(&paths, &workspace);
    assert!(intake.redacted_preview.contains("phoenix ledger"));
    let draft = generate_test_reply_draft(&paths, &workspace);
    assert_eq!(draft.mode, "reply");
    assert_eq!(draft.options.len(), 3);
    assert!(draft.checks.all_passed, "{:?}", draft.checks);
    assert!(draft.reply.is_some());

    let weights_before = read_json(&workspace.join("profile/weights.json"));
    let pick = completed(pick_option(
        &paths,
        &workspace,
        &PickInput {
            draft_id: draft.id.clone(),
            option_index: 2,
            critique: None,
        },
        NOW,
    ));
    assert_eq!(pick.mode, "reply");
    assert_eq!(pick.action, "pick");
    assert!(!pick.summary.contains('\n'));
    let choices = read_jsonl(&workspace.join("feedback/choices.jsonl"));
    assert_eq!(choices.len(), 1);
    assert_eq!(choices[0]["mode"], "reply");
    assert_eq!(choices[0]["recipientCategory"], "client");
    assert_eq!(choices[0]["type"], "payment");
    let weights_after = read_json(&workspace.join("profile/weights.json"));
    let chosen_variation = draft.options[1].variation_id.clone().unwrap();
    assert!(
        weights_after["types"]["payment"]["en"]["variations"][&chosen_variation]["weight"]
            .as_f64()
            .unwrap()
            > weights_before["types"]["payment"]["en"]["variations"][&chosen_variation]["weight"]
                .as_f64()
                .unwrap()
    );

    let edit = completed(apply_edit(
        &paths,
        &workspace,
        &EditInput {
            draft_id: draft.id.clone(),
            option_index: 2,
            subject: "Reply invoice update 18 April 2026".to_string(),
            body: EDIT_RAW_BODY.to_string(),
            critique: Some(
                "Remove \"handover takes within 3 weeks\" and avoid this opener.".to_string(),
            ),
        },
        "2026-12-15T12:01:00Z",
    ));
    assert_eq!(edit.mode, "reply");
    let edit_result = edit.edit.as_ref().unwrap();
    assert!(!edit.summary.contains('\n'));
    assert_absent(
        &format!(
            "{}\n{}",
            edit_result.final_text.subject, edit_result.final_text.body
        ),
        EDIT_SENTINELS,
        "reply edit response",
    );
    let private_edit = fs::read_to_string(workspace.join(&edit_result.private_path)).unwrap();
    for sentinel in EDIT_SENTINELS {
        assert!(private_edit.contains(sentinel));
        assert!(!non_private_text(&workspace).contains(sentinel));
    }
    let avoid_text = fs::read_to_string(workspace.join("profile/avoid_phrases.txt")).unwrap();
    assert!(avoid_text.contains("handover takes within 3 weeks"));
    assert_absent(&avoid_text, EDIT_SENTINELS, "reply avoid phrases");
    assert!(workspace.join(&edit.snapshot_path).is_dir());
    assert!(
        read_jsonl(&workspace.join("feedback/edits.jsonl"))
            .last()
            .unwrap()["diff"]["removedPhrases"]
            .as_array()
            .is_some()
    );

    let final_result = completed(finalize_draft(
        &paths,
        &workspace,
        &FinalInput {
            draft_id: draft.id.clone(),
            option_index: 2,
            subject: "Final reply invoice 18 April 2026".to_string(),
            body: EDIT_RAW_BODY.to_string(),
        },
        "2026-12-15T12:02:00Z",
    ));
    assert_eq!(final_result.mode, "reply");
    assert!(!final_result.summary.contains('\n'));
    assert!(final_result.summary.contains("approved_draft"));
    let final_info = final_result.final_result.as_ref().unwrap();
    assert!(final_info.promoted);
    let private_final = fs::read_to_string(workspace.join(&final_info.private_path)).unwrap();
    for sentinel in EDIT_SENTINELS {
        assert!(private_final.contains(sentinel));
        assert!(!non_private_text(&workspace).contains(sentinel));
    }
    let finals_rows = read_jsonl(&workspace.join("feedback/finals.jsonl"));
    assert_eq!(finals_rows.len(), 1);
    assert_eq!(finals_rows[0]["mode"], "reply");
    assert_eq!(finals_rows[0]["editId"], edit_result.edit_id);
    assert_absent(
        &finals_rows[0].to_string(),
        EDIT_SENTINELS,
        "reply final log",
    );
    let retrieved = run_retrieve(&paths, &workspace, "finalpromo", 5);
    let promoted = retrieved["results"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["id"].as_str() == Some(final_info.index_id.as_str()))
        .expect("reply final approved_draft in index");
    assert_eq!(promoted["source"], "approved_draft");
    assert_absent(&retrieved.to_string(), EDIT_SENTINELS, "reply retrieval");
    assert!(
        fs::read_to_string(workspace.join("profile/CHANGELOG.md"))
            .unwrap()
            .contains("Edit:")
    );
    assert!(
        fs::read_to_string(workspace.join("profile/CHANGELOG.md"))
            .unwrap()
            .contains("Final:")
    );
    // Private Zone raw incoming mail sentinels never appear in non-private text.
    assert_absent(
        &non_private_text(&workspace),
        RAW_SENTINELS,
        "reply workspace",
    );
}
