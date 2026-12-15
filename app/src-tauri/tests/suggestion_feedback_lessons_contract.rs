//! Workflow-seam contract tests for ticket 20: suggestion feedback + Lessons.
//!
//! Uses temporary Workspaces, the real embedded CPython 3.13.17 interpreter,
//! synthetic Safe Zone fixtures, and Private Zone sentinel values proving the
//! two-zone split (MASKED/NEVER STORE raw values never enter Safe Zone or
//! feedback/profile files, raw edits stay in the Private Zone, snapshots
//! precede changes, and every learning step returns one-line summaries).

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use email_style_agent_lib::answer_bank::{
    AnswerBankOutcome, AnswerBankSnapshot, SuggestionOutcome, get_answer_bank_snapshot,
    preview_answer_suggestions, run_answer_bank_extraction,
};
use email_style_agent_lib::draft::AcceptedSuggestion;
use email_style_agent_lib::draft_suggestions::{CustomSuggestionAnswer, SuggestionLearningEvent};
use email_style_agent_lib::learning::{EditInput, LearningErrorCode, LearningOutcome, apply_edit};
use email_style_agent_lib::lessons::{
    LessonConfirmInput, LessonConfirmOutcome, LessonsErrorCode, LessonsSnapshotOutcome,
    confirm_lesson_question, get_lessons_snapshot,
};
use email_style_agent_lib::pipeline::{PipelineMode, PipelinePaths, resolve_pipeline_root};
use email_style_agent_lib::suggestion_feedback::{
    SuggestionChangeInput, SuggestionFeedbackErrorCode, SuggestionFeedbackInput,
    SuggestionFeedbackOutcome, SuggestionRejectionInput, record_suggestion_feedback,
};
use serde_json::{Value, json};

static COUNTER: AtomicU64 = AtomicU64::new(0);

const NOW: &str = "2026-12-15T12:00:00Z";
const APPLY_NOW: &str = "2026-12-20T10:00:00Z";
const APPLY_NOW_2: &str = "2026-12-21T10:00:00Z";
const CHANGE_NOW: &str = "2026-12-22T10:00:00Z";
const EDIT_NOW: &str = "2026-12-15T12:10:00Z";
const EDIT_NOW_2: &str = "2026-12-16T12:10:00Z";
const CONFIRM_NOW: &str = "2026-12-17T12:10:00Z";

const PRIVATE_AMOUNT: &str = "PRIVATE-AMOUNT-SENTINEL-7711";
const PRIVATE_DATE: &str = "PRIVATE-DATE-SENTINEL-7712";
const PRIVATE_PERSON: &str = "Zylophone Private 7713";
const PRIVATE_RAW: &str = "PRIVATE-RAW-SENTINEL-7714";
const PRIVATE_FACT: &str = "PRIVATE-FACT-SENTINEL-7715";
const CUSTOM_AMOUNT: &str = "48,500 EGP";
const REVISED_AMOUNT: &str = "52,000 EGP";
const CUSTOM_PERSON: &str = "Karim Zylophone";
const CUSTOM_EMAIL: &str = "karim.private-sentinel@example.org";
const NEVER_CARD: &str = "4111111111111111";
const NEVER_IBAN: &str = "EG380019000500000000263180002";
const NEVER_PASSWORD: &str = "hunter2-PASSWORD-SENTINEL-7731";
const NEVER_ID: &str = "1234567890123";

const EDIT_SENTINELS: &[&str] = &[
    "Zylophone-Private-7801",
    "7,500 EGP-EDIT-7802",
    "18 April 2026-EDIT-7803",
    "private-edit-sentinel-7804@example.org",
    "+20 10 7777 6666",
    "PRIVATE-EDIT-BODY-SENTINEL-7805",
];

const ALL_SENTINELS: &[&str] = &[
    PRIVATE_AMOUNT,
    "PRIVATE-AMOUNT-SENTINEL",
    PRIVATE_DATE,
    "PRIVATE-DATE-SENTINEL",
    PRIVATE_PERSON,
    "Zylophone Private",
    PRIVATE_RAW,
    "PRIVATE-RAW-SENTINEL",
    PRIVATE_FACT,
    "PRIVATE-FACT-SENTINEL",
    CUSTOM_AMOUNT,
    "48,500",
    REVISED_AMOUNT,
    "52,000",
    CUSTOM_PERSON,
    "Karim Zylophone",
    "Zylophone",
    CUSTOM_EMAIL,
    "private-sentinel",
    NEVER_CARD,
    NEVER_IBAN,
    NEVER_PASSWORD,
    "hunter2",
    NEVER_ID,
    "Zylophone-Private-7801",
    "7,500 EGP-EDIT-7802",
    "18 April 2026-EDIT-7803",
    "private-edit-sentinel-7804",
    "+20 10 7777 6666",
    "PRIVATE-EDIT-BODY-SENTINEL-7805",
];

const EDIT_RAW_BODY: &str = "Hi <PERSON_1>,\n\nPlease confirm the invoice for 7,500 EGP-EDIT-7802 by 18 April 2026-EDIT-7803 and send it to private-edit-sentinel-7804@example.org. Call +20 10 7777 6666 and loop in Zylophone-Private-7801. PRIVATE-EDIT-BODY-SENTINEL-7805\n\nThanks,";

const EDIT_RAW_SUBJECT: &str = "Updated invoice 18 April 2026-EDIT-7803";

struct Harness {
    root: PathBuf,
}

impl Harness {
    fn new(label: &str) -> Self {
        let root = std::env::temp_dir()
            .join("email-style-agent-ticket20-tests")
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
            "data/private/edits",
            "data/private/finals",
            "data/private/learning",
            "data/private/drafts",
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
    date: &str,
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
        "type": "payment",
        "recipient_category": recipient_category,
        "recipient_alias": recipient_alias,
        "tone": "neutral",
        "subject": "Synthetic subject",
        "greeting": "Hi <PERSON_1>,",
        "body": body,
        "signoff": "Best,",
        "is_reply": false,
        "incoming_text": "",
        "length_words": body.split_whitespace().count(),
        "source_id": source_id
    })
}

fn seed_common(workspace: &Path) {
    fs::write(
        workspace.join("data/private/raw/secret.eml"),
        format!("Subject: {PRIVATE_RAW}\n\n{PRIVATE_RAW}\n"),
    )
    .expect("private raw");
    write_json(
        &workspace.join("data/private/facts.json"),
        &json!({"existingFact": PRIVATE_FACT}),
    );
    fs::write(
        workspace.join("data/private/maps/names.txt"),
        format!(
            "{PRIVATE_PERSON}\n{PRIVATE_RAW}\nZylophone-Private-7801\nPRIVATE-EDIT-BODY-SENTINEL-7805\n"
        ),
    )
    .expect("names");
    write_json(
        &workspace.join("data/private/maps/placeholder_map.json"),
        &json!({
            "schema": 1,
            "placeholders": {
                "<AMOUNT_1>": {"kind": "amount", "real": PRIVATE_AMOUNT},
                "<DATE_1>": {"kind": "date", "real": PRIVATE_DATE},
                "<PERSON_1>": {"kind": "person", "real": PRIVATE_PERSON}
            }
        }),
    );
    write_json(
        &workspace.join("data/private/maps/identity_sources.json"),
        &json!({
            "schema": 1,
            "my_names": ["Synthetic Owner"],
            "display_names": [PRIVATE_PERSON],
            "local_parts": [],
            "signature_lines": [PRIVATE_PERSON],
            "domains": ["corp-synth.test"],
            "addresses": ["owner@corp-synth.test"],
            "own_addresses": ["owner@corp-synth.test"]
        }),
    );
    write_json(
        &workspace.join("profile/setup_state.json"),
        &json!({
            "stage": "complete",
            "status": "completed",
            "timestamp": "2026-12-15T09:00:00Z",
            "workspacePath": workspace.to_string_lossy(),
            "displayNames": {"latin": "Synthetic Owner", "arabic": "مالك تجريبي"},
            "addresses": ["owner@corp-synth.test"],
            "syncOverride": false,
            "syncRoot": null
        }),
    );
    fs::write(
        workspace.join("profile/CHANGELOG.md"),
        "# Learning changelog\n\n- old entry\n",
    )
    .expect("changelog");
    fs::write(
        workspace.join("profile/lessons.md"),
        "# Lessons\n\n- Manual note stays.\n",
    )
    .expect("lessons");
}

fn seed_answer_bank_corpus(workspace: &Path) {
    seed_common(workspace);
    let rows = vec![
        make_record(
            "em_ans_1",
            "2026-09-10T09:30:00+00:00",
            "I will deliver the report within 3 weeks. Our policy is no refunds after delivery. The quote for the project is <AMOUNT_1>. The deadline is <DATE_1>.",
            "rcpt_client_a",
            "client",
            "src_outlook_0001",
        ),
        make_record(
            "em_ans_2",
            "2026-01-10T09:30:00+00:00",
            "I will deliver the report within 5 weeks.",
            "rcpt_client_a",
            "client",
            "src_outlook_0001",
        ),
        make_record(
            "em_ans_3",
            "2026-10-05T09:30:00+00:00",
            "I will deliver the report within 4 weeks. Payment is due on delivery.",
            "rcpt_manager_b",
            "manager",
            "src_outlook_0002",
        ),
    ];
    write_jsonl(&workspace.join("data/safe/emails_redacted.jsonl"), &rows);
    write_jsonl(&workspace.join("data/safe/holdout_redacted.jsonl"), &[]);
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
        if file.extension().and_then(|ext| ext.to_str()) == Some("sqlite") {
            continue;
        }
        if file.extension().and_then(|ext| ext.to_str()) == Some("pyc") {
            continue;
        }
        if file.file_name().and_then(|name| name.to_str()) == Some("setup_state.json") {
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

fn entry_by_topic(snapshot: &AnswerBankSnapshot, topic: &str) -> String {
    snapshot
        .entries
        .iter()
        .find(|entry| entry.topic == topic && entry.lang == "en")
        .unwrap_or_else(|| panic!("missing entry for topic {topic}"))
        .id
        .clone()
}

fn applied(outcome: SuggestionFeedbackOutcome) -> (Value, AnswerBankSnapshot) {
    match outcome {
        SuggestionFeedbackOutcome::Applied { result, snapshot } => {
            (serde_json::to_value(result).expect("result json"), snapshot)
        }
        other => panic!("expected Applied, got: {other:?}"),
    }
}

fn preview_suggestion(paths: &PipelinePaths, workspace: &Path, query: &str, now: &str) -> Value {
    match preview_answer_suggestions(paths, workspace, "en", query, "rcpt_client_a", 5, now) {
        SuggestionOutcome::Suggested { result } => {
            serde_json::to_value(result).expect("suggestion json")
        }
        other => panic!("expected Suggested, got: {other:?}"),
    }
}

fn find_suggestion<'a>(preview: &'a Value, topic: &str) -> &'a Value {
    preview["suggestions"]
        .as_array()
        .expect("suggestions array")
        .iter()
        .find(|item| item["topic"].as_str() == Some(topic))
        .unwrap_or_else(|| panic!("missing suggestion for topic {topic}: {preview}"))
}

#[test]
fn suggestion_feedback_accept_custom_reject_change_snapshots_and_no_leak() {
    let harness = Harness::new("feedback");
    let workspace = harness.workspace();
    seed_answer_bank_corpus(&workspace);
    let paths = repo_pipeline_paths();
    match run_answer_bank_extraction(&paths, &workspace, NOW) {
        AnswerBankOutcome::Extracted { .. } => {}
        other => panic!("expected AnswerBank extracted, got: {other:?}"),
    }
    let snapshot = get_answer_bank_snapshot(&workspace);
    let duration_id = entry_by_topic(&snapshot, "durations");
    let quote_id = entry_by_topic(&snapshot, "quotes_prices");
    let bank_before = fs::read_to_string(workspace.join("profile/answer_bank.jsonl")).unwrap();
    let preview_before =
        preview_suggestion(&paths, &workspace, "delivery report timeline", APPLY_NOW);
    let duration_before = find_suggestion(&preview_before, "durations");
    let score_before = duration_before["score"].as_f64().expect("score");

    // 1. ACCEPT via selected suggestions: raises count + recency, records
    // change date, snapshots profile first, appends CHANGELOG + feedback log.
    let accept_input = SuggestionFeedbackInput {
        language: "en".to_string(),
        recipient: "rcpt_client_a".to_string(),
        recipient_category: Some("client".to_string()),
        selected: vec![AcceptedSuggestion {
            entry_id: duration_id.clone(),
            topic: "durations".to_string(),
            value: "within 5 weeks".to_string(),
            source: Some("same_recipient".to_string()),
            sensitivity: Some("LOW".to_string()),
        }],
        ..Default::default()
    };
    let (result, snapshot_after_accept) = applied(record_suggestion_feedback(
        &paths,
        &workspace,
        &accept_input,
        APPLY_NOW,
    ));
    assert_eq!(result["action"], "suggestion_feedback");
    assert_eq!(result["counts"]["accepted"], 1);
    let summary = result["summary"].as_str().unwrap();
    assert!(!summary.contains('\n'));
    assert!(summary.starts_with("Suggestion feedback:"));
    let snapshot_path = result["snapshotPath"].as_str().unwrap();
    let snapshot_dir = workspace.join(snapshot_path);
    assert!(snapshot_dir.is_dir(), "snapshot dir missing");
    assert_eq!(
        fs::read_to_string(snapshot_dir.join("answer_bank.jsonl")).unwrap(),
        bank_before,
        "snapshot must predate the feedback change"
    );
    let changelog = fs::read_to_string(workspace.join("profile/CHANGELOG.md")).unwrap();
    assert!(changelog.contains("old entry"));
    assert!(changelog.contains(summary));
    let feedback_rows = read_jsonl(&workspace.join("feedback/suggestion_feedback.jsonl"));
    assert_eq!(feedback_rows.len(), 1);
    assert_eq!(feedback_rows[0]["summary"], summary);
    let duration_entry = snapshot_after_accept
        .entries
        .iter()
        .find(|entry| entry.id == duration_id)
        .expect("duration entry");
    let value = duration_entry
        .values_seen
        .iter()
        .find(|value| value.value == "within 5 weeks")
        .expect("value");
    assert_eq!(value.count, 2);
    assert_eq!(value.last_used, APPLY_NOW);
    assert_eq!(duration_entry.last_used, APPLY_NOW);
    assert_eq!(duration_entry.values_seen[0].value, "within 5 weeks");
    let change = duration_entry
        .values_seen
        .first()
        .map(|_| result["acceptedValues"][0]["change"].clone())
        .unwrap();
    assert_eq!(change["from"], "within 3 weeks");
    assert_eq!(change["to"], "within 5 weeks");
    assert_eq!(change["date"], APPLY_NOW);
    assert_absent(
        &serde_json::to_string(&result).unwrap(),
        ALL_SENTINELS,
        "accept result JSON",
    );

    // 2. Ticket 15 SuggestionLearningEvent seam: accepting via events.
    let seam_event = SuggestionFeedbackInput {
        language: "en".to_string(),
        recipient: "rcpt_client_a".to_string(),
        events: vec![SuggestionLearningEvent {
            kind: "suggestion_accepted".to_string(),
            entry_id: duration_id.clone(),
            topic: "durations".to_string(),
            sensitivity: "LOW".to_string(),
            value: Some("within 3 weeks".to_string()),
            source: "same_recipient".to_string(),
            recipient: "rcpt_client_a".to_string(),
        }],
        ..Default::default()
    };
    let (event_result, snapshot_after_event) = applied(record_suggestion_feedback(
        &paths,
        &workspace,
        &seam_event,
        APPLY_NOW_2,
    ));
    assert_eq!(event_result["counts"]["accepted"], 1);
    let event_entry = snapshot_after_event
        .entries
        .iter()
        .find(|entry| entry.id == duration_id)
        .unwrap();
    let within_three = event_entry
        .values_seen
        .iter()
        .find(|value| value.value == "within 3 weeks")
        .unwrap();
    assert_eq!(within_three.count, 2);
    assert_eq!(within_three.last_used, APPLY_NOW_2);

    // 3. CUSTOM raw answers: LOW Safe Zone, MASKED private facts only,
    // NEVER STORE dropped and never persisted.
    let custom_input = SuggestionFeedbackInput {
        language: "en".to_string(),
        recipient: "rcpt_client_a".to_string(),
        custom: vec![
            CustomSuggestionAnswer {
                topic: "durations".to_string(),
                text: "within 6 weeks".to_string(),
            },
            CustomSuggestionAnswer {
                topic: "quotes_prices".to_string(),
                text: format!("The quote is {CUSTOM_AMOUNT} for the project."),
            },
            CustomSuggestionAnswer {
                topic: "contacts".to_string(),
                text: format!("Please coordinate with {CUSTOM_PERSON} at {CUSTOM_EMAIL}."),
            },
            CustomSuggestionAnswer {
                topic: "payment_terms".to_string(),
                text: format!("IBAN {NEVER_IBAN}"),
            },
            CustomSuggestionAnswer {
                topic: "contacts".to_string(),
                text: format!("Card {NEVER_CARD} on file."),
            },
            CustomSuggestionAnswer {
                topic: "quotes_prices".to_string(),
                text: format!("password: {NEVER_PASSWORD}"),
            },
            CustomSuggestionAnswer {
                topic: "quotes_prices".to_string(),
                text: format!("ID {NEVER_ID}"),
            },
        ],
        ..Default::default()
    };
    let (custom_result, custom_snapshot) = applied(record_suggestion_feedback(
        &paths,
        &workspace,
        &custom_input,
        APPLY_NOW_2,
    ));
    assert_eq!(custom_result["counts"]["custom"], 3);
    assert_eq!(custom_result["counts"]["neverStoreRejected"], 4);
    let custom_json = serde_json::to_string(&custom_result).unwrap();
    assert_absent(&custom_json, ALL_SENTINELS, "custom result JSON");
    assert!(custom_snapshot.entries.iter().any(|entry| {
        entry.class_source == "custom"
            && entry.sensitivity == "LOW"
            && entry
                .values_seen
                .iter()
                .any(|value| value.value == "within 6 weeks")
    }));
    for entry in custom_snapshot
        .entries
        .iter()
        .filter(|entry| entry.class_source == "custom" && entry.sensitivity == "MASKED")
    {
        assert!(!entry.values_seen.is_empty());
        for value in &entry.values_seen {
            assert!(value.value.contains('<') && value.value.contains('>'));
        }
    }
    let facts_text = fs::read_to_string(workspace.join("data/private/facts.json")).unwrap();
    assert!(facts_text.contains(CUSTOM_AMOUNT));
    assert!(facts_text.contains(CUSTOM_PERSON));
    assert!(facts_text.contains(CUSTOM_EMAIL));
    for never in [NEVER_CARD, NEVER_IBAN, NEVER_PASSWORD, NEVER_ID] {
        assert!(!facts_text.contains(never), "facts leaked {never}");
    }
    let map_text =
        fs::read_to_string(workspace.join("data/private/maps/placeholder_map.json")).unwrap();
    for never in [NEVER_CARD, NEVER_IBAN, NEVER_PASSWORD, NEVER_ID] {
        assert!(!map_text.contains(never), "placeholder map leaked {never}");
    }
    assert_absent(
        &non_private_text(&workspace),
        ALL_SENTINELS,
        "workspace outside private after custom",
    );
    // Private input files prepared by the workflow are cleaned up.
    let leftover: Vec<_> = fs::read_dir(workspace.join("data/private/learning"))
        .unwrap()
        .flatten()
        .filter(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with("suggestion-feedback-")
        })
        .collect();
    assert!(
        leftover.is_empty(),
        "temporary private feedback input not removed"
    );

    // 4. REJECT a topic 3 times: rank lowers (score -0.25) and preview reflects it.
    let reject_input = SuggestionFeedbackInput {
        language: "en".to_string(),
        recipient: "rcpt_client_a".to_string(),
        rejected: vec![
            SuggestionRejectionInput {
                entry_id: duration_id.clone(),
                topic: "durations".to_string(),
                lang: Some("en".to_string()),
            },
            SuggestionRejectionInput {
                entry_id: duration_id.clone(),
                topic: "durations".to_string(),
                lang: Some("en".to_string()),
            },
            SuggestionRejectionInput {
                entry_id: duration_id.clone(),
                topic: "durations".to_string(),
                lang: Some("en".to_string()),
            },
        ],
        ..Default::default()
    };
    let (reject_result, _) = applied(record_suggestion_feedback(
        &paths,
        &workspace,
        &reject_input,
        APPLY_NOW_2,
    ));
    let rejections = reject_result["rejections"].as_array().expect("rejections");
    assert_eq!(rejections.len(), 3);
    let last = rejections.last().unwrap();
    assert_eq!(last["count"], 3);
    assert_eq!(last["rankLowered"], true);
    assert_eq!(last["rankPenalty"], 0.25);
    assert!(
        reject_result["summary"]
            .as_str()
            .unwrap()
            .contains("rank lowered")
    );
    let preview_after =
        preview_suggestion(&paths, &workspace, "delivery report timeline", APPLY_NOW_2);
    let duration_after = find_suggestion(&preview_after, "durations");
    assert_eq!(duration_after["rankLowered"], true);
    assert_eq!(duration_after["rankPenalty"], 0.25);
    assert_eq!(duration_after["rejectionCount"], 3);
    let score_after = duration_after["score"].as_f64().unwrap();
    assert!(
        score_after < score_before - 0.24,
        "expected rank drop: before {score_before}, after {score_after}"
    );

    // 5. CHANGE newer value replacing an older one records the date and is
    // newest-first; MASKED change raw value stays private.
    let change_input = SuggestionFeedbackInput {
        language: "en".to_string(),
        recipient: "rcpt_client_a".to_string(),
        changes: vec![
            SuggestionChangeInput {
                entry_id: duration_id.clone(),
                topic: "durations".to_string(),
                from: "within 3 weeks".to_string(),
                to_text: "within 10 days".to_string(),
            },
            SuggestionChangeInput {
                entry_id: quote_id.clone(),
                topic: "quotes_prices".to_string(),
                from: "<AMOUNT_1>".to_string(),
                to_text: format!("The revised quote is {REVISED_AMOUNT}."),
            },
        ],
        ..Default::default()
    };
    let (change_result, change_snapshot) = applied(record_suggestion_feedback(
        &paths,
        &workspace,
        &change_input,
        CHANGE_NOW,
    ));
    assert_eq!(change_result["counts"]["changes"], 2);
    let changes = change_result["changes"].as_array().unwrap();
    assert_eq!(changes.len(), 2);
    let duration_change = changes
        .iter()
        .find(|item| item["entryId"].as_str() == Some(duration_id.as_str()))
        .expect("duration change");
    assert_eq!(duration_change["from"], "within 3 weeks");
    assert_eq!(duration_change["to"], "within 10 days");
    assert_eq!(duration_change["date"], CHANGE_NOW);
    let change_json = serde_json::to_string(&change_result).unwrap();
    assert_absent(&change_json, ALL_SENTINELS, "change result JSON");
    let duration_entry = change_snapshot
        .entries
        .iter()
        .find(|entry| entry.id == duration_id)
        .unwrap();
    assert_eq!(duration_entry.values_seen[0].value, "within 10 days");
    assert_eq!(duration_entry.values_seen[0].last_used, CHANGE_NOW);
    assert!(duration_entry.values_seen[0].count >= 1);
    let quote_entry = change_snapshot
        .entries
        .iter()
        .find(|entry| entry.id == quote_id)
        .unwrap();
    assert_eq!(quote_entry.sensitivity, "MASKED");
    let new_quote_value = &quote_entry.values_seen[0].value;
    assert!(new_quote_value.contains('<') && new_quote_value.contains('>'));
    assert!(!new_quote_value.contains("52,000"));
    let facts = read_json(&workspace.join("data/private/facts.json"));
    assert!(facts.to_string().contains(REVISED_AMOUNT));
    assert_absent(
        &non_private_text(&workspace),
        ALL_SENTINELS,
        "workspace outside private after change",
    );
    let preview_changed =
        preview_suggestion(&paths, &workspace, "delivery report timeline", CHANGE_NOW);
    let duration_changed = find_suggestion(&preview_changed, "durations");
    assert_eq!(duration_changed["values"][0]["value"], "within 10 days");
    assert_eq!(duration_changed["changed"], true);
    assert_eq!(duration_changed["change"]["from"], "within 3 weeks");
    assert_eq!(duration_changed["change"]["to"], "within 10 days");
    assert_eq!(duration_changed["change"]["date"], CHANGE_NOW);
    let preview_json = serde_json::to_string(&preview_changed).unwrap();
    assert_absent(&preview_json, ALL_SENTINELS, "suggestion preview JSON");
    let changelog = fs::read_to_string(workspace.join("profile/CHANGELOG.md")).unwrap();
    assert!(changelog.contains("recorded 2 value change(s)") || changelog.contains("value change"));
    // Snapshot directories exist for every feedback step (accept, event,
    // custom, reject, change).
    let history_dirs = fs::read_dir(workspace.join("profile/history"))
        .unwrap()
        .flatten()
        .count();
    assert!(
        history_dirs >= 5,
        "expected a snapshot per feedback step, got {history_dirs}"
    );

    // 6. Safe validation / error states.
    match record_suggestion_feedback(
        &paths,
        &workspace,
        &SuggestionFeedbackInput {
            language: "fr".to_string(),
            recipient: "rcpt_client_a".to_string(),
            rejected: vec![SuggestionRejectionInput {
                entry_id: duration_id.clone(),
                topic: "durations".to_string(),
                lang: None,
            }],
            ..Default::default()
        },
        APPLY_NOW_2,
    ) {
        SuggestionFeedbackOutcome::Invalid { field, .. } => assert_eq!(field, "language"),
        other => panic!("expected Invalid language, got: {other:?}"),
    }
    match record_suggestion_feedback(
        &paths,
        &workspace,
        &SuggestionFeedbackInput {
            language: "en".to_string(),
            recipient: "rcpt_client_a".to_string(),
            ..Default::default()
        },
        APPLY_NOW_2,
    ) {
        SuggestionFeedbackOutcome::Invalid { field, .. } => assert_eq!(field, "feedback"),
        other => panic!("expected Invalid feedback, got: {other:?}"),
    }
    match record_suggestion_feedback(
        &paths,
        &harness.root.join("MissingWorkspace"),
        &accept_input,
        APPLY_NOW_2,
    ) {
        SuggestionFeedbackOutcome::Failure { code, .. } => {
            assert_eq!(code, SuggestionFeedbackErrorCode::WorkspaceMissing);
        }
        other => panic!("expected WorkspaceMissing, got: {other:?}"),
    }
    let missing_paths = PipelinePaths::new(harness.root.join("missing-pipeline"));
    match record_suggestion_feedback(&missing_paths, &workspace, &accept_input, APPLY_NOW_2) {
        SuggestionFeedbackOutcome::Failure { code, message, .. } => {
            assert_eq!(code, SuggestionFeedbackErrorCode::MissingBundle);
            assert_absent(&message, ALL_SENTINELS, "missing bundle message");
        }
        other => panic!("expected MissingBundle, got: {other:?}"),
    }
    let unknown_input = SuggestionFeedbackInput {
        language: "en".to_string(),
        recipient: "rcpt_client_a".to_string(),
        selected: vec![AcceptedSuggestion {
            entry_id: "ans_missing_entry".to_string(),
            topic: "durations".to_string(),
            value: "within 9 weeks".to_string(),
            source: Some("same_recipient".to_string()),
            sensitivity: Some("LOW".to_string()),
        }],
        ..Default::default()
    };
    match record_suggestion_feedback(&paths, &workspace, &unknown_input, APPLY_NOW_2) {
        SuggestionFeedbackOutcome::Failure { code, .. } => {
            assert_eq!(code, SuggestionFeedbackErrorCode::UnknownEntry);
        }
        other => panic!("expected UnknownEntry, got: {other:?}"),
    }
}

fn minimal_draft_json(id: &str, mode: &str, body: &str) -> Value {
    json!({
        "schema": 1,
        "id": id,
        "createdAt": EDIT_NOW,
        "mode": mode,
        "request": {
            "type": "payment",
            "language": "en",
            "recipient": "client",
            "recipientCategory": "client",
            "recipientAlias": "rcpt_client_a",
            "context": "Confirm the invoice payment.",
            "contextSendAsTyped": false,
            "contextRedacted": true,
            "contextPlaceholders": [],
            "rawContextInPrivateZone": false,
            "privateRequestPath": null
        },
        "acceptedSuggestions": [],
        "options": [{
            "index": 1,
            "variationId": "payment__en__v1",
            "variationLabel": "Short casual note",
            "description": "Short casual note.",
            "subject": "Invoice update",
            "body": body,
            "signature": "Best,\n<ME>",
            "isExtrapolation": false,
            "placeholders": ["<PERSON_1>", "<AMOUNT_1>", "<DATE_1>"],
            "checks": {
                "voicePassed": true,
                "voiceIssues": [],
                "factPassed": true,
                "factIssues": [],
                "placeholders": ["<PERSON_1>", "<AMOUNT_1>", "<DATE_1>"],
                "passed": true
            }
        }],
        "checks": {
            "voicePassed": true,
            "factPassed": true,
            "allPassed": true,
            "fixRounds": 0,
            "composerCalls": 1,
            "unresolvedLine": null,
            "voiceSummary": "Voice Check passed.",
            "factSummary": "Fact Check passed.",
            "factReplacements": []
        },
        "exemplarIds": [],
        "retrieval": {
            "status": "ok",
            "reason": null,
            "lang": "en",
            "type": "payment",
            "recipientFilter": "rcpt_client_a",
            "context": "",
            "exemplars": [],
            "exemplarIds": []
        },
        "variationPlan": [],
        "type": "payment",
        "requestedType": "payment",
        "typeUnknown": false,
        "proposedType": null,
        "notes": [],
        "paths": {
            "draftsDir": "drafts",
            "draftFile": format!("drafts/{id}.json"),
            "pending": "feedback/pending.json",
            "privateRequest": null
        }
    })
}

fn learning_workspace(harness: &Harness, body: &str) -> PathBuf {
    let workspace = harness.workspace();
    seed_common(&workspace);
    write_json(
        &workspace.join("drafts/draft_1.json"),
        &minimal_draft_json("draft_1", "draft", body),
    );
    workspace
}

fn completed_edit(outcome: LearningOutcome) -> Value {
    match outcome {
        LearningOutcome::Completed { result } => {
            serde_json::to_value(result).expect("learning result json")
        }
        other => panic!("expected Completed edit outcome, got: {other:?}"),
    }
}

fn snapshot_outcome(
    outcome: LessonsSnapshotOutcome,
) -> email_style_agent_lib::lessons::LessonsSnapshot {
    match outcome {
        LessonsSnapshotOutcome::Snapshot { snapshot } => snapshot,
        other => panic!("expected Lessons snapshot, got: {other:?}"),
    }
}

fn confirm_completed(
    outcome: LessonConfirmOutcome,
) -> (Value, email_style_agent_lib::lessons::LessonsSnapshot) {
    match outcome {
        LessonConfirmOutcome::Completed { result, snapshot } => (
            serde_json::to_value(result).expect("confirm result json"),
            snapshot,
        ),
        other => panic!("expected Completed confirm outcome, got: {other:?}"),
    }
}

#[test]
fn lessons_explicit_repeat_pending_confirm_conflict_snapshots_and_no_leak() {
    let paths = repo_pipeline_paths();
    let original_body =
        "Hi <PERSON_1>,\n\nPlease confirm the invoice payment for <AMOUNT_1> by <DATE_1>.\n\nBest,";

    // 1. Explicit always/never/from now on creates a rule immediately with
    // provenance, snapshot, CHANGELOG, and raw edit only in Private Zone.
    let harness = Harness::new("lessons-explicit");
    let workspace = learning_workspace(&harness, original_body);
    let lessons_before = fs::read_to_string(workspace.join("profile/lessons.md")).unwrap();
    let outcome = apply_edit(
        &paths,
        &workspace,
        &EditInput {
            draft_id: "draft_1".to_string(),
            option_index: 1,
            subject: EDIT_RAW_SUBJECT.to_string(),
            body: EDIT_RAW_BODY.to_string(),
            critique: Some(
                "From now on, always use 'Thanks,' as the sign-off and loop in Zylophone-Private-7801."
                    .to_string(),
            ),
        },
        EDIT_NOW,
    );
    let result = completed_edit(outcome);
    let lesson = &result["lesson"];
    assert_eq!(lesson["outcome"], "rule_added");
    let rule_text = lesson["rule"]["text"].as_str().unwrap();
    assert!(rule_text.to_lowercase().contains("always"));
    assert!(!rule_text.contains('\n'));
    assert_absent(rule_text, EDIT_SENTINELS, "rule text");
    let lesson_summary = lesson["summary"].as_str().unwrap();
    assert!(!lesson_summary.contains('\n'));
    assert!(lesson_summary.starts_with("Lesson added:"));
    let snapshot_path = result["snapshotPath"].as_str().unwrap();
    let snapshot_dir = workspace.join(snapshot_path);
    assert!(snapshot_dir.is_dir());
    assert_eq!(
        fs::read_to_string(snapshot_dir.join("lessons.md")).unwrap(),
        lessons_before,
        "snapshot lessons.md must predate the rule"
    );
    assert!(!snapshot_dir.join("lessons_state.json").exists());
    let lessons_md = fs::read_to_string(workspace.join("profile/lessons.md")).unwrap();
    assert!(lessons_md.contains(rule_text));
    assert!(lessons_md.contains("explicit_always_never_from_now_on"));
    assert!(lessons_md.contains("Manual note stays."));
    let changelog = fs::read_to_string(workspace.join("profile/CHANGELOG.md")).unwrap();
    assert!(changelog.contains(lesson_summary));
    let private_edit_path = result["edit"]["privatePath"].as_str().unwrap();
    let private_edit = fs::read_to_string(workspace.join(private_edit_path)).unwrap();
    for sentinel in EDIT_SENTINELS {
        assert!(
            private_edit.contains(sentinel),
            "private edit missing {sentinel}"
        );
        assert!(!non_private_text(&workspace).contains(sentinel));
    }
    let result_json = serde_json::to_string(&result).unwrap();
    assert_absent(&result_json, EDIT_SENTINELS, "edit result JSON");
    let view = snapshot_outcome(get_lessons_snapshot(&paths, &workspace));
    assert_eq!(view.rules.len(), 1);
    assert_eq!(view.rules[0].id, lesson["rule"]["id"].as_str().unwrap());
    assert_eq!(view.rules[0].provenance.mode, "draft");
    assert_eq!(
        view.rules[0].provenance.edit_id,
        result["edit"]["editId"].as_str().unwrap()
    );
    assert_eq!(
        view.rules[0].provenance.reason,
        "explicit_always_never_from_now_on"
    );
    assert!(view.pending.is_empty());

    // 2. Newer conflicting rule wins and the conflict is noted in CHANGELOG.
    let edit_two = apply_edit(
        &paths,
        &workspace,
        &EditInput {
            draft_id: "draft_1".to_string(),
            option_index: 1,
            subject: EDIT_RAW_SUBJECT.to_string(),
            body: "Hi <PERSON_1>,\n\nPlease confirm the invoice payment for 7,500 EGP-EDIT-7802 by 18 April 2026-EDIT-7803. PRIVATE-EDIT-BODY-SENTINEL-7805\n\nThanks,".to_string(),
            critique: Some("From now on, never use 'Thanks,' and always use 'Best,' as the sign-off.".to_string()),
        },
        EDIT_NOW_2,
    );
    let result_two = completed_edit(edit_two);
    let lesson_two = &result_two["lesson"];
    assert_eq!(lesson_two["outcome"], "rule_added");
    let new_rule = &lesson_two["rule"];
    assert_eq!(new_rule["active"], true);
    assert_eq!(lesson_two["conflict"]["newerWins"], true);
    let superseded = lesson_two["conflict"]["superseded"].as_array().unwrap();
    assert_eq!(superseded.len(), 1);
    assert_eq!(superseded[0]["id"], lesson["rule"]["id"]);
    let view_two = snapshot_outcome(get_lessons_snapshot(&paths, &workspace));
    assert_eq!(view_two.rules.len(), 1);
    assert_eq!(view_two.rules[0].id, new_rule["id"].as_str().unwrap());
    assert_eq!(view_two.inactive_rules.len(), 1);
    assert_eq!(
        view_two.inactive_rules[0].superseded_by.as_deref(),
        new_rule["id"].as_str()
    );
    let conflict_changelog = fs::read_to_string(workspace.join("profile/CHANGELOG.md")).unwrap();
    assert!(conflict_changelog.contains("Lesson conflict:"));
    assert!(conflict_changelog.contains("newer rule wins"));
    assert!(conflict_changelog.contains(rule_text));
    assert!(conflict_changelog.contains(new_rule["text"].as_str().unwrap()));
    let lessons_md_two = fs::read_to_string(workspace.join("profile/lessons.md")).unwrap();
    assert!(!lessons_md_two.contains(&format!("[{}]", lesson["rule"]["id"].as_str().unwrap())));
    assert!(lessons_md_two.contains(new_rule["text"].as_str().unwrap()));
    // Snapshot before conflict edit still contains the old active rule.
    let snapshot_two = workspace.join(result_two["snapshotPath"].as_str().unwrap());
    let snap_state: Value = read_json(&snapshot_two.join("lessons_state.json"));
    assert_eq!(snap_state["rules"][0]["id"], lesson["rule"]["id"]);
    assert_eq!(snap_state["rules"][0]["active"], true);
    assert_absent(
        &non_private_text(&workspace),
        EDIT_SENTINELS,
        "lessons workspace outside private",
    );

    // 3. First occurrence without explicit marker -> pending question + log
    // only (lessons.md unchanged); decline -> log only; accept -> rule.
    let harness_b = Harness::new("lessons-pending");
    let workspace_b = learning_workspace(&harness_b, original_body);
    let lessons_before_b = fs::read_to_string(workspace_b.join("profile/lessons.md")).unwrap();
    let edit_b = apply_edit(
        &paths,
        &workspace_b,
        &EditInput {
            draft_id: "draft_1".to_string(),
            option_index: 1,
            subject: "Invoice update".to_string(),
            body: EDIT_RAW_BODY.to_string(),
            critique: None,
        },
        EDIT_NOW,
    );
    let result_b = completed_edit(edit_b);
    let lesson_b = &result_b["lesson"];
    assert_eq!(lesson_b["outcome"], "pending_confirmation");
    assert_eq!(lesson_b["loggedOnly"], true);
    assert!(lesson_b["rule"].is_null());
    let question = &lesson_b["pendingQuestion"];
    assert_eq!(
        question["question"],
        "Should I remember this as a general preference?"
    );
    assert!(
        question["proposedRule"]
            .as_str()
            .unwrap()
            .contains("Thanks")
    );
    assert_eq!(
        fs::read_to_string(workspace_b.join("profile/lessons.md")).unwrap(),
        lessons_before_b,
        "log-only pending edit must not alter lessons.md"
    );
    let view_b = snapshot_outcome(get_lessons_snapshot(&paths, &workspace_b));
    assert_eq!(view_b.pending.len(), 1);
    assert_eq!(view_b.rules.len(), 0);
    let question_id = question["id"].as_str().unwrap().to_string();

    // Decline -> log only, lessons.md unchanged, snapshot + CHANGELOG.
    let (declined, view_declined) = confirm_completed(confirm_lesson_question(
        &paths,
        &workspace_b,
        &LessonConfirmInput {
            question_id: question_id.clone(),
            decision: "decline".to_string(),
        },
        CONFIRM_NOW,
    ));
    assert_eq!(declined["outcome"], "logged_only");
    assert!(declined["rule"].is_null());
    assert_eq!(
        fs::read_to_string(workspace_b.join("profile/lessons.md")).unwrap(),
        lessons_before_b,
        "declined prompt must leave lessons.md unchanged"
    );
    assert!(
        workspace_b
            .join(declined["snapshotPath"].as_str().unwrap())
            .is_dir()
    );
    assert!(view_declined.pending.is_empty());
    assert!(view_declined.rules.is_empty());
    let changelog_b = fs::read_to_string(workspace_b.join("profile/CHANGELOG.md")).unwrap();
    assert!(changelog_b.contains(declined["summary"].as_str().unwrap()));

    // Different pattern -> pending -> accept -> active rule with provenance.
    let edit_b2 = apply_edit(
        &paths,
        &workspace_b,
        &EditInput {
            draft_id: "draft_1".to_string(),
            option_index: 1,
            subject: "Invoice update".to_string(),
            body: "Hi <PERSON_1>,\n\nPlease confirm the invoice payment for <AMOUNT_1> by <DATE_1>.\n\nThanks,".to_string(),
            critique: None,
        },
        EDIT_NOW_2,
    );
    // Same sign-off pattern as the declined one appears a second time -> generalizes
    // by 2+ pattern rule (the declined prompt is not an active rule).
    let result_b2 = completed_edit(edit_b2);
    assert_eq!(result_b2["lesson"]["outcome"], "rule_added");
    assert_eq!(
        result_b2["lesson"]["rule"]["provenance"]["reason"],
        "repeated_pattern"
    );
    assert_eq!(result_b2["lesson"]["rule"]["provenance"]["occurrences"], 2);
    let lessons_md_b2 = fs::read_to_string(workspace_b.join("profile/lessons.md")).unwrap();
    assert!(lessons_md_b2.contains(result_b2["lesson"]["rule"]["text"].as_str().unwrap()));
    let view_b2 = snapshot_outcome(get_lessons_snapshot(&paths, &workspace_b));
    assert_eq!(view_b2.rules.len(), 1);
    assert!(view_b2.pending.is_empty());

    // Greeting change without explicit marker -> pending -> accept.
    let harness_c = Harness::new("lessons-accept");
    let workspace_c = learning_workspace(&harness_c, original_body);
    let edit_c = apply_edit(
        &paths,
        &workspace_c,
        &EditInput {
            draft_id: "draft_1".to_string(),
            option_index: 1,
            subject: "Invoice update".to_string(),
            body: "Hello <PERSON_1>,\n\nPlease confirm the invoice payment for <AMOUNT_1> by <DATE_1>.\n\nBest,".to_string(),
            critique: None,
        },
        EDIT_NOW,
    );
    let result_c = completed_edit(edit_c);
    assert_eq!(result_c["lesson"]["outcome"], "pending_confirmation");
    let question_c = result_c["lesson"]["pendingQuestion"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let lessons_before_c = fs::read_to_string(workspace_c.join("profile/lessons.md")).unwrap();
    let (accepted_c, view_c) = confirm_completed(confirm_lesson_question(
        &paths,
        &workspace_c,
        &LessonConfirmInput {
            question_id: question_c,
            decision: "accept".to_string(),
        },
        CONFIRM_NOW,
    ));
    assert_eq!(accepted_c["outcome"], "rule_added");
    assert_eq!(accepted_c["rule"]["provenance"]["reason"], "user_confirmed");
    assert_eq!(view_c.rules.len(), 1);
    assert!(view_c.pending.is_empty());
    let lessons_after_c = fs::read_to_string(workspace_c.join("profile/lessons.md")).unwrap();
    assert_ne!(lessons_after_c, lessons_before_c);
    assert!(lessons_after_c.contains(accepted_c["rule"]["text"].as_str().unwrap()));
    assert!(
        workspace_c
            .join(accepted_c["snapshotPath"].as_str().unwrap())
            .is_dir()
    );

    // 4. Error states are safe.
    match get_lessons_snapshot(&paths, &harness_c.root.join("MissingWorkspace")) {
        LessonsSnapshotOutcome::Failure { code, .. } => {
            assert_eq!(code, LessonsErrorCode::WorkspaceMissing);
        }
        other => panic!("expected WorkspaceMissing snapshot failure, got: {other:?}"),
    }
    match confirm_lesson_question(
        &paths,
        &workspace_c,
        &LessonConfirmInput {
            question_id: "lesson_q_missing".to_string(),
            decision: "accept".to_string(),
        },
        CONFIRM_NOW,
    ) {
        LessonConfirmOutcome::Failure { code, .. } => {
            assert_eq!(code, LessonsErrorCode::UnknownQuestion);
        }
        other => panic!("expected UnknownQuestion, got: {other:?}"),
    }
    match confirm_lesson_question(
        &paths,
        &workspace_c,
        &LessonConfirmInput {
            question_id: "lesson_q_missing".to_string(),
            decision: "maybe".to_string(),
        },
        CONFIRM_NOW,
    ) {
        LessonConfirmOutcome::Invalid { field, .. } => assert_eq!(field, "decision"),
        other => panic!("expected Invalid decision, got: {other:?}"),
    }
    let missing_paths = PipelinePaths::new(harness_c.root.join("missing-pipeline"));
    match get_lessons_snapshot(&missing_paths, &workspace_c) {
        LessonsSnapshotOutcome::Failure { code, .. } => {
            assert_eq!(code, LessonsErrorCode::MissingBundle);
        }
        other => panic!("expected MissingBundle, got: {other:?}"),
    }
    let _ = LearningErrorCode::DraftNotFound;
}
