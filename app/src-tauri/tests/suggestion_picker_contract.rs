//! Workflow-seam contract tests for the Stage 6 suggestion picker (ticket 15).
//!
//! Uses temporary Workspaces, the real embedded CPython 3.13.17 interpreter,
//! FakeComposer for every Composer call, synthetic Safe Zone fixtures, and
//! Private Zone sentinel values proving no real MASKED/NEVER STORE values leak
//! into prompts, pending.json, Options, or Safe Zone files.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use email_style_agent_lib::answer_bank::{AnswerBankOutcome, run_answer_bank_extraction};
use email_style_agent_lib::composer::RawComposerOutput;
use email_style_agent_lib::draft::{
    AcceptedSuggestion, DraftOutcome, DraftRequestInput, generate_draft,
};
use email_style_agent_lib::draft_suggestions::{
    CustomSuggestionAnswer, DraftSuggestionErrorCode, DraftSuggestionsOutcome,
    SuggestionAnswersInput, SuggestionAnswersOutcome, apply_suggestion_answers,
    get_draft_suggestions,
};
use email_style_agent_lib::index::EmbedderMode;
use email_style_agent_lib::pipeline::{PipelineMode, PipelinePaths, resolve_pipeline_root};
use email_style_agent_lib::testing::{FakeComposer, FakeResponse};
use serde_json::{Value, json};

static COUNTER: AtomicU64 = AtomicU64::new(0);

const NOW: &str = "2026-12-15T12:00:00Z";
const APPLY_NOW: &str = "2026-12-15T12:05:00Z";

const PRIVATE_AMOUNT_SENTINEL: &str = "PRIVATE-AMOUNT-SENTINEL-8811";
const PRIVATE_DATE_SENTINEL: &str = "PRIVATE-DATE-SENTINEL-8812";
const PRIVATE_NAME_SENTINEL: &str = "Zylophone Private";
const PRIVATE_RAW_SENTINEL: &str = "PRIVATE-RAW-SENTINEL-9001";
const PRIVATE_FACT_SENTINEL: &str = "PRIVATE-FACT-SENTINEL-9002";
const PRIVATE_EMAIL_SENTINEL: &str = "raw-secret-sentinel@example.org";
const CUSTOM_AMOUNT_SENTINEL: &str = "48,500 EGP";
const NEVER_CARD: &str = "4111111111111111";
const NEVER_IBAN: &str = "EG380019000500000000263180002";
const NEVER_PASSWORD: &str = "hunter2-PASSWORD-SENTINEL";
const NEVER_ID: &str = "1234567890123";

const EN_STYLE_SENTINEL: &str = "EN-STYLE-SENTINEL-1101";
const EN_TYPE_SENTINEL: &str = "EN-TYPE-SENTINEL-1201";
const EN_PEOPLE_SENTINEL: &str = "EN-PEOPLE-SENTINEL-1301";
const EN_LESSONS_SENTINEL: &str = "EN-LESSONS-SENTINEL-1401";
const RECIPIENTS_SENTINEL: &str = "RECIPIENTS-SHARED-SENTINEL-1501";
const CURATED_SIGNATURE_EN: &str = "Best,\n<ME>\n<ORG_1>";

struct Harness {
    root: PathBuf,
}

impl Harness {
    fn new(label: &str) -> Self {
        let root = std::env::temp_dir()
            .join("email-style-agent-suggestion-tests")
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
    date: &str,
    email_type: &str,
    body: &str,
    recipient_alias: &str,
    recipient_category: &str,
    source_id: &str,
) -> Value {
    json!({
        "id": id,
        "thread_id": format!("thr_{id}"),
        "date": date,
        "language": "en",
        "type": email_type,
        "recipient_category": recipient_category,
        "recipient_alias": recipient_alias,
        "tone": "neutral",
        "subject": format!("Synthetic {email_type} subject"),
        "greeting": "Hi <PERSON_1>,",
        "body": body,
        "signoff": "Best,",
        "is_reply": false,
        "incoming_text": "",
        "length_words": body.split_whitespace().count(),
        "source_id": source_id
    })
}

fn seed_safe_zone(workspace: &Path) {
    let mut rows: Vec<Value> = vec![
        make_record(
            "em_ans_1",
            "2026-09-10T09:30:00+00:00",
            "payment",
            "I will deliver the report within 3 weeks. Our policy is no refunds after delivery. The quote for the project is <AMOUNT_1>. The deadline is <DATE_1>. I will send the signed contract right away.",
            "rcpt_client_a",
            "client",
            "src_outlook_0001",
        ),
        make_record(
            "em_ans_2",
            "2026-01-10T09:30:00+00:00",
            "payment",
            "I will deliver the report within 5 weeks.",
            "rcpt_client_a",
            "client",
            "src_outlook_0001",
        ),
        make_record(
            "em_ans_3",
            "2026-10-05T09:30:00+00:00",
            "payment",
            "I will deliver the report within 4 weeks. Payment is due on delivery.",
            "rcpt_manager_b",
            "manager",
            "src_outlook_0002",
        ),
        make_record(
            "em_ans_old",
            "2025-05-01T09:30:00+00:00",
            "general",
            "Turnaround time is within 5 days.",
            "rcpt_old_c",
            "vendor",
            "src_outlook_0001",
        ),
    ];
    for index in 0..8 {
        rows.push(make_record(
            &format!("em_en_pay_{index}"),
            "2026-11-20T09:00:00+00:00",
            "payment",
            "Please review the attached invoice summary and confirm the delivery schedule for the client before closing the monthly file.",
            "rcpt_client_a",
            "client",
            "src_outlook_0001",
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
        workspace.join("profile/email_types/payment_en.md"),
        format!("# Email type: payment (en)\n{EN_TYPE_SENTINEL}\n"),
    )
    .expect("type en");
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
                "rcpt_manager_b": {"category": "manager", "status": "ok", "confidence": "medium"},
                "rcpt_old_c": {"category": "vendor", "status": "ok", "confidence": "low"}
            },
            "categories": [
                {"label": "client", "aliases": ["rcpt_client_a"], "aliasCount": 1, "emailCount": 12},
                {"label": "manager", "aliases": ["rcpt_manager_b"], "aliasCount": 1, "emailCount": 4},
                {"label": "vendor", "aliases": ["rcpt_old_c"], "aliasCount": 1, "emailCount": 1}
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
        "I hope this email finds you well\nPlease do not hesitate to reach out\n",
    )
    .expect("avoid phrases");
    fs::write(
        workspace.join("profile/signature_en.txt"),
        format!("{CURATED_SIGNATURE_EN}\n"),
    )
    .expect("signature en");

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
                        }
                    }
                }
            ],
            "typeFiles": ["profile/email_types/payment_en.md"]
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
                            "payment__en__v1": {"name": "Short casual note", "weight": 0.5, "observedShare": 0.5, "count": 4, "picks": 0, "recipientCategories": {}},
                            "payment__en__v2": {"name": "Standard formal note", "weight": 0.3, "observedShare": 0.3, "count": 3, "picks": 0, "recipientCategories": {}},
                            "payment__en__v3": {"name": "Detailed note", "weight": 0.2, "observedShare": 0.2, "count": 1, "picks": 0, "recipientCategories": {}}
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
            "addresses": ["owner@corp-synth.test"],
            "syncOverride": false,
            "syncRoot": null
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
        &json!({"existingFact": PRIVATE_FACT_SENTINEL}),
    );
    fs::write(
        workspace.join("data/private/maps/names.txt"),
        format!("{PRIVATE_NAME_SENTINEL}\n{PRIVATE_RAW_SENTINEL}\n"),
    )
    .expect("names");
    write_json(
        &workspace.join("data/private/maps/placeholder_map.json"),
        &json!({
            "schema": 1,
            "placeholders": {
                "<AMOUNT_1>": {"kind": "amount", "real": PRIVATE_AMOUNT_SENTINEL},
                "<DATE_1>": {"kind": "date", "real": PRIVATE_DATE_SENTINEL},
                "<PERSON_1>": {"kind": "person", "real": PRIVATE_NAME_SENTINEL}
            }
        }),
    );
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

const PRIVATE_SENTINELS: &[&str] = &[
    PRIVATE_AMOUNT_SENTINEL,
    "PRIVATE-AMOUNT-SENTINEL",
    PRIVATE_DATE_SENTINEL,
    "PRIVATE-DATE-SENTINEL",
    PRIVATE_NAME_SENTINEL,
    "Zylophone",
    PRIVATE_RAW_SENTINEL,
    PRIVATE_FACT_SENTINEL,
    PRIVATE_EMAIL_SENTINEL,
    "raw-secret-sentinel",
    CUSTOM_AMOUNT_SENTINEL,
    "48,500",
    NEVER_CARD,
    NEVER_IBAN,
    NEVER_PASSWORD,
    "hunter2",
    NEVER_ID,
];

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

fn assert_absent(text: &str, needles: &[&str], context: &str) {
    for needle in needles {
        assert!(!text.contains(needle), "{context} leaked value: {needle}");
    }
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

fn compose_reply(bodies: &[String; 3]) -> String {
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

fn suggested(
    outcome: DraftSuggestionsOutcome,
) -> email_style_agent_lib::draft_suggestions::DraftSuggestionsView {
    match outcome {
        DraftSuggestionsOutcome::Suggested { view } => view,
        other => panic!("expected Suggested, got: {other:?}"),
    }
}

fn applied(
    outcome: SuggestionAnswersOutcome,
) -> (
    Vec<AcceptedSuggestion>,
    Vec<AcceptedSuggestion>,
    Vec<email_style_agent_lib::draft_suggestions::RejectedSuggestionAnswer>,
    Vec<email_style_agent_lib::draft_suggestions::SuggestionLearningEvent>,
) {
    match outcome {
        SuggestionAnswersOutcome::Applied {
            accepted_suggestions,
            custom_answers,
            rejected,
            events,
            ..
        } => (accepted_suggestions, custom_answers, rejected, events),
        other => panic!("expected Applied, got: {other:?}"),
    }
}

#[test]
fn suggestions_preview_rules_history_and_no_private_leak() {
    let harness = Harness::new("preview");
    let workspace = harness.workspace();
    seed_safe_zone(&workspace);
    seed_private_sentinels(&workspace);
    let paths = repo_pipeline_paths();
    match run_answer_bank_extraction(&paths, &workspace, NOW) {
        AnswerBankOutcome::Extracted { .. } => {}
        other => panic!("expected Answer Bank extracted, got: {other:?}"),
    }

    // 1. Undetermined facts are offered with LOW counts, MASKED placeholders
    // only, newest-first changed values, and the history line.
    let view = suggested(get_draft_suggestions(
        &paths,
        &workspace,
        "en",
        "rcpt_client_a",
        "Reply about the delivery report timeline, project quote price, and refund policy for the client.",
        NOW,
    ));
    assert_eq!(view.language, "en");
    assert_eq!(view.recipient, "rcpt_client_a");
    assert!(view.suggestions.len() <= 5);
    let duration = view
        .suggestions
        .iter()
        .find(|item| {
            item.topic == "durations" && item.answer_pattern.contains("deliver the report")
        })
        .expect("duration suggestion");
    assert_eq!(duration.sensitivity, "LOW");
    assert_eq!(duration.source, "same_recipient");
    assert_eq!(duration.values.len(), 2);
    assert_eq!(duration.values[0].value, "within 3 weeks");
    assert_eq!(duration.values[0].count, 1);
    assert!(duration.values[0].most_recent);
    assert_eq!(duration.values[1].value, "within 5 weeks");
    assert_eq!(duration.values[1].count, 1);
    assert!(duration.changed);
    assert!(
        duration
            .change_note
            .as_deref()
            .unwrap_or("")
            .contains("within 3 weeks")
    );
    let quote = view
        .suggestions
        .iter()
        .find(|item| item.topic == "quotes_prices")
        .expect("masked quote suggestion");
    assert_eq!(quote.sensitivity, "MASKED");
    assert!(!quote.values.is_empty());
    for value in &quote.values {
        assert!(!value.value.is_empty());
        assert!(
            value.value.starts_with('<') && value.value.ends_with('>'),
            "{}",
            value.value
        );
    }
    let history_line = view.history_line.as_deref().expect("history line");
    assert!(history_line.starts_with("Previous with this recipient:"));
    assert!(!view.history.is_empty());
    let serialized = serde_json::to_string(&view).unwrap();
    assert_absent(&serialized, PRIVATE_SENTINELS, "suggestion view JSON");
    assert_absent(
        &non_private_text(&workspace),
        PRIVATE_SENTINELS,
        "workspace outside private",
    );

    // 2. Facts already in the request suppress suggestions for those facts.
    let given = suggested(get_draft_suggestions(
        &paths,
        &workspace,
        "en",
        "rcpt_client_a",
        &format!(
            "Tell {} the quote is {CUSTOM_AMOUNT_SENTINEL} for the project, deliver the report within 3 weeks, and say no refunds after delivery.",
            PRIVATE_NAME_SENTINEL
        ),
        NOW,
    ));
    let topics: Vec<&str> = given
        .suggestions
        .iter()
        .map(|item| item.topic.as_str())
        .collect();
    assert!(!topics.contains(&"quotes_prices"), "{topics:?}");
    assert!(!topics.contains(&"durations"), "{topics:?}");
    assert!(!topics.contains(&"policies"), "{topics:?}");
    let given_json = serde_json::to_string(&given).unwrap();
    assert_absent(
        &given_json,
        PRIVATE_SENTINELS,
        "given-facts suggestion JSON",
    );
    assert_absent(
        &non_private_text(&workspace),
        PRIVATE_SENTINELS,
        "workspace outside private",
    );

    // 3. MASKED never crosses Recipient Aliases; cross-recipient LOW is
    // pattern-level, labeled, and hides the other alias.
    let manager = suggested(get_draft_suggestions(
        &paths,
        &workspace,
        "en",
        "rcpt_manager_b",
        "Reply about the project quote price and refund policy.",
        NOW,
    ));
    assert!(
        !manager
            .suggestions
            .iter()
            .any(|item| item.topic == "quotes_prices")
    );
    let manager_json = serde_json::to_string(&manager).unwrap();
    assert!(!manager_json.contains("rcpt_client_a"));
    assert_absent(&manager_json, PRIVATE_SENTINELS, "manager suggestion JSON");

    let cross = suggested(get_draft_suggestions(
        &paths,
        &workspace,
        "en",
        "rcpt_old_c",
        "Reply about the refund policy for the vendor.",
        NOW,
    ));
    let policy = cross
        .suggestions
        .iter()
        .find(|item| item.topic == "policies")
        .expect("cross-recipient policy suggestion");
    assert_eq!(policy.sensitivity, "LOW");
    assert_eq!(policy.source, "other_recipients");
    assert_eq!(policy.label, "from other recipients");
    assert!(policy.from_other_recipients);
    assert!(policy.pattern_level);
    assert!(policy.recipient_aliases.is_empty());
    for value in &policy.values {
        assert!(value.recipient_aliases.is_empty());
        assert!(value.from_other_recipients);
        assert!(!value.used_with_recipient);
    }
    assert!(
        !serde_json::to_string(&cross)
            .unwrap()
            .contains("rcpt_client_a")
    );
    assert!(
        !cross
            .suggestions
            .iter()
            .any(|item| item.topic == "quotes_prices")
    );

    // 4. Older than 12 months is flagged "may be outdated".
    let outdated = suggested(get_draft_suggestions(
        &paths,
        &workspace,
        "en",
        "rcpt_old_c",
        "Reply about the turnaround delivery time.",
        NOW,
    ));
    let old = outdated
        .suggestions
        .iter()
        .find(|item| item.answer_pattern.contains("Turnaround"))
        .expect("outdated suggestion");
    assert!(old.outdated);
    assert_eq!(old.outdated_note.as_deref(), Some("may be outdated"));
    assert!(old.values[0].outdated);

    // Unknown alias: no history line, still safe.
    let unknown = suggested(get_draft_suggestions(
        &paths,
        &workspace,
        "en",
        "rcpt_nobody",
        "Reply about the refund policy.",
        NOW,
    ));
    assert!(unknown.history_line.is_none());
    assert!(unknown.history.is_empty());

    // 5. Graceful when the Answer Bank has not been extracted yet.
    let empty_harness = Harness::new("no-bank");
    let empty_workspace = empty_harness.workspace();
    seed_private_sentinels(&empty_workspace);
    let empty = suggested(get_draft_suggestions(
        &paths,
        &empty_workspace,
        "en",
        "rcpt_client_a",
        "Reply about the refund policy.",
        NOW,
    ));
    assert!(empty.suggestions.is_empty());
    assert!(empty.history.is_empty());
    assert!(empty.history_line.is_none());
    assert!(
        empty
            .note
            .as_deref()
            .unwrap_or("")
            .contains("No saved answers")
    );

    // 6. Validation and failure states do not echo private context.
    let sentinel_context =
        format!("Reply about {PRIVATE_RAW_SENTINEL} and {PRIVATE_NAME_SENTINEL}.");
    match get_draft_suggestions(&paths, &workspace, "en", "rcpt_client_a", "   ", NOW) {
        DraftSuggestionsOutcome::Invalid { field, .. } => assert_eq!(field, "context"),
        other => panic!("expected Invalid context, got: {other:?}"),
    }
    match get_draft_suggestions(
        &paths,
        &workspace,
        "fr",
        "rcpt_client_a",
        &sentinel_context,
        NOW,
    ) {
        DraftSuggestionsOutcome::Invalid { field, message } => {
            assert_eq!(field, "language");
            assert!(!message.contains(PRIVATE_RAW_SENTINEL));
        }
        other => panic!("expected Invalid language, got: {other:?}"),
    }
    match get_draft_suggestions(&paths, &workspace, "en", "  ", &sentinel_context, NOW) {
        DraftSuggestionsOutcome::Invalid { field, .. } => assert_eq!(field, "recipient"),
        other => panic!("expected Invalid recipient, got: {other:?}"),
    }
    match get_draft_suggestions(
        &paths,
        &harness.root.join("MissingWorkspace"),
        "en",
        "rcpt_client_a",
        &sentinel_context,
        NOW,
    ) {
        DraftSuggestionsOutcome::Failure { code, .. } => {
            assert_eq!(code, DraftSuggestionErrorCode::WorkspaceMissing);
        }
        other => panic!("expected WorkspaceMissing, got: {other:?}"),
    }
    let missing_paths = PipelinePaths::new(harness.root.join("missing-pipeline"));
    match get_draft_suggestions(
        &missing_paths,
        &workspace,
        "en",
        "rcpt_client_a",
        &sentinel_context,
        NOW,
    ) {
        DraftSuggestionsOutcome::Failure { code, title, .. } => {
            assert_eq!(code, DraftSuggestionErrorCode::MissingBundle);
            assert!(!title.contains(PRIVATE_RAW_SENTINEL));
        }
        other => panic!("expected MissingBundle, got: {other:?}"),
    }
}

#[test]
fn applied_custom_and_selected_values_persist_and_appear_in_all_options() {
    let harness = Harness::new("apply-draft");
    let workspace = harness.workspace();
    seed_safe_zone(&workspace);
    seed_private_sentinels(&workspace);
    let paths = repo_pipeline_paths();

    let input = SuggestionAnswersInput {
        language: "en".to_string(),
        recipient: "rcpt_client_a".to_string(),
        selected: vec![
            AcceptedSuggestion {
                entry_id: "ans_dur".to_string(),
                topic: "durations".to_string(),
                value: "within 2 weeks".to_string(),
                source: Some("same_recipient".to_string()),
                sensitivity: Some("LOW".to_string()),
            },
            AcceptedSuggestion {
                entry_id: "ans_quote".to_string(),
                topic: "quotes_prices".to_string(),
                value: "<AMOUNT_1>".to_string(),
                source: Some("same_recipient".to_string()),
                sensitivity: Some("MASKED".to_string()),
            },
        ],
        custom: vec![
            CustomSuggestionAnswer {
                topic: "durations".to_string(),
                text: "within 4 weeks".to_string(),
            },
            CustomSuggestionAnswer {
                topic: "quotes_prices".to_string(),
                text: format!("The quote is {CUSTOM_AMOUNT_SENTINEL} for the project."),
            },
            CustomSuggestionAnswer {
                topic: "contacts".to_string(),
                text: format!(
                    "Please coordinate with {PRIVATE_NAME_SENTINEL} at {PRIVATE_EMAIL_SENTINEL}."
                ),
            },
            CustomSuggestionAnswer {
                topic: "contacts".to_string(),
                text: format!("Card {NEVER_CARD} is on file."),
            },
            CustomSuggestionAnswer {
                topic: "quotes_prices".to_string(),
                text: format!("password: {NEVER_PASSWORD}"),
            },
            CustomSuggestionAnswer {
                topic: "payment_terms".to_string(),
                text: format!("IBAN {NEVER_IBAN}"),
            },
            CustomSuggestionAnswer {
                topic: "payment_terms".to_string(),
                text: format!("ID {NEVER_ID}"),
            },
        ],
    };
    let (accepted, custom, rejected, events) = applied(apply_suggestion_answers(
        &paths, &workspace, &input, APPLY_NOW,
    ));

    assert_eq!(accepted.len(), 5, "2 selected + 3 accepted custom");
    assert_eq!(custom.len(), 3);
    assert_eq!(rejected.len(), 4);
    assert!(rejected.iter().all(|item| item.reason == "never_store"));
    for rejected_item in &rejected {
        assert!(!rejected_item.topic.is_empty());
    }
    assert_eq!(events.len(), 5);
    for event in &events {
        assert!(event.value.is_some());
        assert_absent(
            event.value.as_deref().unwrap_or(""),
            PRIVATE_SENTINELS,
            "learning event value",
        );
    }
    let accepted_json = serde_json::to_string(&accepted).unwrap();
    assert!(accepted_json.contains("within 2 weeks"));
    assert!(accepted_json.contains("within 4 weeks"));
    assert!(accepted_json.contains("<AMOUNT_1>"));
    assert!(accepted_json.contains("<AMOUNT_"));
    assert_absent(
        &accepted_json,
        PRIVATE_SENTINELS,
        "accepted suggestions JSON",
    );
    assert!(!accepted_json.contains("4111111111111111"));

    let pending_path = workspace.join("feedback/pending.json");
    let pending_text = fs::read_to_string(&pending_path).expect("pending.json");
    let pending: Value = serde_json::from_str(&pending_text).unwrap();
    assert_eq!(pending["mode"], "suggestions");
    assert_eq!(pending["language"], "en");
    assert_eq!(pending["recipient"], "rcpt_client_a");
    assert_eq!(pending["acceptedSuggestions"].as_array().unwrap().len(), 5);
    assert_eq!(pending["customAnswers"].as_array().unwrap().len(), 3);
    assert_eq!(pending["rejected"].as_array().unwrap().len(), 4);
    assert_eq!(pending["updatedAt"], APPLY_NOW);
    assert_absent(&pending_text, PRIVATE_SENTINELS, "pending.json after apply");

    let facts_path = workspace.join("data/private/facts.json");
    let facts_text = fs::read_to_string(&facts_path).expect("facts");
    let facts: Value = serde_json::from_str(&facts_text).unwrap();
    assert_eq!(facts["existingFact"], PRIVATE_FACT_SENTINEL);
    let custom_facts = facts["customSuggestions"]
        .as_object()
        .expect("customSuggestions facts");
    assert!(!custom_facts.is_empty());
    let custom_facts_text = serde_json::to_string(custom_facts).unwrap();
    assert!(custom_facts_text.contains(CUSTOM_AMOUNT_SENTINEL));
    assert!(custom_facts_text.contains(PRIVATE_NAME_SENTINEL));
    assert!(custom_facts_text.contains(PRIVATE_EMAIL_SENTINEL));
    assert!(!custom_facts_text.contains(NEVER_CARD));
    assert!(!custom_facts_text.contains(NEVER_PASSWORD));
    assert!(!custom_facts_text.contains(NEVER_IBAN));
    assert!(!custom_facts_text.contains(NEVER_ID));
    let map_text = fs::read_to_string(workspace.join("data/private/maps/placeholder_map.json"))
        .expect("placeholder map");
    assert!(map_text.contains(CUSTOM_AMOUNT_SENTINEL));
    assert!(map_text.contains(PRIVATE_NAME_SENTINEL));
    for never in [NEVER_CARD, NEVER_PASSWORD, NEVER_IBAN, NEVER_ID] {
        assert!(!map_text.contains(never), "placeholder map leaked {never}");
        assert!(!facts_text.contains(never), "facts leaked {never}");
    }
    assert_absent(
        &non_private_text(&workspace),
        PRIVATE_SENTINELS,
        "workspace outside private after apply",
    );

    // Generate a Draft using all accepted/custom values; the canned Composer
    // response follows the prompt and puts every accepted value in all 3 Options.
    let masked_quote = accepted
        .iter()
        .find(|item| item.source.as_deref() == Some("custom") && item.topic == "quotes_prices")
        .expect("masked custom quote")
        .value
        .clone();
    assert!(masked_quote.contains("<AMOUNT_"));
    assert_absent(
        &masked_quote,
        PRIVATE_SENTINELS,
        "masked custom quote value",
    );
    let bodies = [
        format!(
            "Hi <PERSON_1>,\n\nQuick update on the delivery schedule for next week: delivery arrives within 2 weeks, support lasts within 4 weeks, and {masked_quote} Our accounts desk reviewed the attached schedule earlier and confirmed readiness for handover.\n\nBest,"
        ),
        format!(
            "Hi <PERSON_1>,\n\nCould you confirm the scheduling note for next week? The report arrives within 2 weeks and support lasts within 4 weeks. {masked_quote} Please forward the signed copy to the finance colleague who handles quarterly filing.\n\nBest,"
        ),
        format!(
            "Hi <PERSON_1>,\n\nThanks for the update on next week. Delivery arrives within 2 weeks, support lasts within 4 weeks, and the planning group examines the milestone chart before review. {masked_quote}\n\nBest,"
        ),
    ];
    let composer = FakeComposer::with_responses([composer_text(&compose_reply(&bodies))]);
    let draft_input = DraftRequestInput {
        draft_type: "payment".to_string(),
        language: "en".to_string(),
        recipient: "rcpt_client_a".to_string(),
        context: "Tell the client the delivery schedule for next week and keep it short."
            .to_string(),
        context_send_as_typed: false,
        accepted_suggestions: accepted.clone(),
    };
    let draft = match generate_draft(
        &composer,
        &paths,
        &workspace,
        &draft_input,
        EmbedderMode::Fake,
        None,
        NOW,
    ) {
        DraftOutcome::Generated { draft, .. } => draft,
        other => panic!("expected Generated, got: {other:?}"),
    };
    assert_eq!(composer.call_count(), 1);
    let prompt = &composer.prompts()[0];
    assert!(prompt.contains("within 2 weeks"));
    assert!(prompt.contains("within 4 weeks"));
    assert!(prompt.contains(&masked_quote));
    assert!(prompt.contains("<AMOUNT_1>"));
    assert!(prompt.contains("Use every accepted value below in all 3 Options"));
    assert_absent(prompt, PRIVATE_SENTINELS, "draft composer prompt");
    assert!(draft.checks.all_passed, "{:?}", draft.checks);
    assert_eq!(draft.options.len(), 3);
    for option in &draft.options {
        assert!(option.body.contains("within 2 weeks"), "{}", option.body);
        assert!(option.body.contains("within 4 weeks"), "{}", option.body);
        assert!(option.body.contains(&masked_quote), "{}", option.body);
        assert!(option.checks.fact_passed, "{:?}", option.checks);
        assert!(option.checks.voice_passed, "{:?}", option.checks);
        assert_absent(&option.body, PRIVATE_SENTINELS, "option body");
    }
    let pending_after = fs::read_to_string(&pending_path).unwrap();
    let pending_after_json: Value = serde_json::from_str(&pending_after).unwrap();
    assert_eq!(pending_after_json["mode"], "draft");
    assert_eq!(
        pending_after_json["acceptedSuggestions"]
            .as_array()
            .unwrap()
            .len(),
        5
    );
    assert!(pending_after.contains("within 2 weeks"));
    assert!(pending_after.contains("within 4 weeks"));
    assert!(pending_after.contains(&masked_quote));
    assert_absent(
        &pending_after,
        PRIVATE_SENTINELS,
        "pending.json after draft",
    );
    let draft_json = serde_json::to_string(&draft).unwrap();
    assert_absent(&draft_json, PRIVATE_SENTINELS, "draft result JSON");
    assert_absent(
        &non_private_text(&workspace),
        PRIVATE_SENTINELS,
        "workspace outside private after draft",
    );
    // Private facts still hold the real custom MASKED values.
    let facts_after = fs::read_to_string(&facts_path).unwrap();
    assert!(facts_after.contains(CUSTOM_AMOUNT_SENTINEL));
    assert!(facts_after.contains(PRIVATE_NAME_SENTINEL));
}

#[test]
fn apply_validation_and_error_states_reject_masked_raw_values_and_never_echo() {
    let harness = Harness::new("apply-errors");
    let workspace = harness.workspace();
    seed_safe_zone(&workspace);
    seed_private_sentinels(&workspace);
    let paths = repo_pipeline_paths();

    let base = SuggestionAnswersInput {
        language: "en".to_string(),
        recipient: "rcpt_client_a".to_string(),
        selected: Vec::new(),
        custom: Vec::new(),
    };

    // MASKED accepted suggestion with a raw real value is rejected.
    let raw_masked = SuggestionAnswersInput {
        selected: vec![AcceptedSuggestion {
            entry_id: "ans_quote".to_string(),
            topic: "quotes_prices".to_string(),
            value: PRIVATE_AMOUNT_SENTINEL.to_string(),
            source: Some("same_recipient".to_string()),
            sensitivity: Some("MASKED".to_string()),
        }],
        ..base.clone()
    };
    match apply_suggestion_answers(&paths, &workspace, &raw_masked, APPLY_NOW) {
        SuggestionAnswersOutcome::Invalid { field, message } => {
            assert_eq!(field, "selected");
            assert!(!message.contains(PRIVATE_AMOUNT_SENTINEL));
        }
        other => panic!("expected Invalid selected, got: {other:?}"),
    }
    assert!(!workspace.join("feedback/pending.json").exists());

    // Cross-recipient MASKED accepted suggestion is rejected.
    let cross_masked = SuggestionAnswersInput {
        selected: vec![AcceptedSuggestion {
            entry_id: "ans_quote".to_string(),
            topic: "quotes_prices".to_string(),
            value: "<AMOUNT_1>".to_string(),
            source: Some("other_recipients".to_string()),
            sensitivity: Some("MASKED".to_string()),
        }],
        ..base.clone()
    };
    match apply_suggestion_answers(&paths, &workspace, &cross_masked, APPLY_NOW) {
        SuggestionAnswersOutcome::Invalid { field, .. } => assert_eq!(field, "selected"),
        other => panic!("expected Invalid selected, got: {other:?}"),
    }

    // Blank/overlong custom answers are invalid without echoing raw text.
    let blank_custom = SuggestionAnswersInput {
        custom: vec![CustomSuggestionAnswer {
            topic: "durations".to_string(),
            text: "   ".to_string(),
        }],
        ..base.clone()
    };
    match apply_suggestion_answers(&paths, &workspace, &blank_custom, APPLY_NOW) {
        SuggestionAnswersOutcome::Invalid { field, .. } => assert_eq!(field, "custom"),
        other => panic!("expected Invalid custom, got: {other:?}"),
    }
    let long_text = format!(
        "within 2 weeks {PRIVATE_NAME_SENTINEL} {}",
        "x".repeat(1200)
    );
    let long_custom = SuggestionAnswersInput {
        custom: vec![CustomSuggestionAnswer {
            topic: "durations".to_string(),
            text: long_text,
        }],
        ..base.clone()
    };
    match apply_suggestion_answers(&paths, &workspace, &long_custom, APPLY_NOW) {
        SuggestionAnswersOutcome::Invalid { field, message } => {
            assert_eq!(field, "custom");
            assert!(!message.contains(PRIVATE_NAME_SENTINEL));
        }
        other => panic!("expected Invalid custom, got: {other:?}"),
    }
    match apply_suggestion_answers(&paths, &workspace, &base, "now") {
        SuggestionAnswersOutcome::Applied {
            accepted_suggestions,
            ..
        } => {
            assert!(accepted_suggestions.is_empty());
        }
        other => panic!("expected Applied empty, got: {other:?}"),
    }

    // Missing workspace and missing bundle.
    match apply_suggestion_answers(
        &paths,
        &harness.root.join("MissingWorkspace"),
        &base,
        APPLY_NOW,
    ) {
        SuggestionAnswersOutcome::Failure { code, .. } => {
            assert_eq!(code, DraftSuggestionErrorCode::WorkspaceMissing);
        }
        other => panic!("expected WorkspaceMissing, got: {other:?}"),
    }
    let missing_paths = PipelinePaths::new(harness.root.join("missing-pipeline"));
    match apply_suggestion_answers(&missing_paths, &workspace, &base, APPLY_NOW) {
        SuggestionAnswersOutcome::Failure { code, .. } => {
            assert_eq!(code, DraftSuggestionErrorCode::MissingBundle);
        }
        other => panic!("expected MissingBundle, got: {other:?}"),
    }
    // No private value leaked into the Safe Zone during any failed apply.
    assert_absent(
        &non_private_text(&workspace),
        PRIVATE_SENTINELS,
        "workspace outside private after failed applies",
    );
}
