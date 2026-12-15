//! Workflow-seam contract tests for the Answer Bank, history/suggestion rules,
//! and the sensitivity-class editor (ticket 13).
//!
//! Uses temporary Workspaces, the real embedded CPython 3.13.17 interpreter,
//! synthetic Safe Zone fixtures, and Private Zone mapping/facts sentinels.
//! Asserts extraction/classification/counting, private fact placement keyed by
//! (entry id, recipient_alias), class migration/removal, the suggestion rules,
//! and no leakage of MASKED or NEVER STORE real values into the Safe Zone or
//! returned snapshots/results.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use email_style_agent_lib::answer_bank::{
    ANSWER_BANK_REL, ANSWER_BANK_STATE_REL, AnswerBankEntryView, AnswerBankErrorCode,
    AnswerBankOutcome, SuggestionOutcome, get_answer_bank_snapshot, preview_answer_suggestions,
    run_answer_bank_extraction, set_answer_bank_sensitivity,
};
use email_style_agent_lib::pipeline::{PipelineMode, PipelinePaths, resolve_pipeline_root};
use serde_json::{Value, json};

static COUNTER: AtomicU64 = AtomicU64::new(0);

const NOW: &str = "2026-12-15T00:00:00Z";
const NOW2: &str = "2026-12-16T00:00:00Z";
const OWN_ADDRESS: &str = "me@corp-synth.test";
const MASKED_AMOUNT_REAL: &str = "EGP 48,500.75-AMOUNT-SENTINEL";
const MASKED_AMOUNT_AR_REAL: &str = "20000-EGP-AR-SENTINEL";
const MASKED_DATE_REAL: &str = "17 March 2027-DATE-SENTINEL";
const MASKED_PERSON_REAL: &str = "Person-Sentinel-4242";
const NEVER_IBAN_REAL: &str = "IBAN-REAL-SENTINEL-1111";
const NEVER_CARD_REAL: &str = "CARD-REAL-SENTINEL-2222";
const NEVER_ID_REAL: &str = "ID-REAL-SENTINEL-3333";
const NEVER_PASSWORD_REAL: &str = "Password-Real-Sentinel-4444";
const EXISTING_FACT_SENTINEL: &str = "EXISTING-FACT-SENTINEL-5555";
const PRIVATE_RAW_SENTINEL: &str = "PRIVATE-RAW-SENTINEL-6666";

const ALL_SENTINELS: [&str; 10] = [
    MASKED_AMOUNT_REAL,
    MASKED_AMOUNT_AR_REAL,
    MASKED_DATE_REAL,
    MASKED_PERSON_REAL,
    NEVER_IBAN_REAL,
    NEVER_CARD_REAL,
    NEVER_ID_REAL,
    NEVER_PASSWORD_REAL,
    EXISTING_FACT_SENTINEL,
    PRIVATE_RAW_SENTINEL,
];

struct Harness {
    root: PathBuf,
}

impl Harness {
    fn new(label: &str) -> Self {
        let root = std::env::temp_dir()
            .join("email-style-agent-answer-bank-tests")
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

fn write_setup(workspace: &Path) {
    let state = json!({
        "stage": "complete",
        "status": "completed",
        "timestamp": "2026-12-15T09:00:00Z",
        "workspacePath": workspace.to_string_lossy(),
        "displayNames": {"latin": "Synthetic Owner", "arabic": "مالك تجريبي"},
        "addresses": [OWN_ADDRESS],
        "syncOverride": false,
        "syncRoot": null
    });
    fs::write(
        workspace.join("profile/setup_state.json"),
        state.to_string(),
    )
    .expect("write setup");
}

fn make_record(
    id: &str,
    language: &str,
    date: &str,
    alias: &str,
    category: &str,
    source_id: &str,
    body: &str,
) -> Value {
    json!({
        "id": id,
        "thread_id": format!("thr_{id}"),
        "date": date,
        "language": language,
        "to_count": 1,
        "cc_count": 0,
        "subject": "Synthetic subject",
        "greeting": "Dear <PERSON_1>,",
        "body": body,
        "signoff": "Best regards,",
        "is_reply": false,
        "incoming_text": "",
        "length_words": body.split_whitespace().count(),
        "recipient_alias": alias,
        "recipient_category": category,
        "source_id": source_id
    })
}

fn write_fixtures(workspace: &Path) {
    write_setup(workspace);
    fs::write(
        workspace.join("data/private/raw/secret.eml"),
        format!("From: private@example.org\r\nSubject: {PRIVATE_RAW_SENTINEL}\r\n\r\n{PRIVATE_RAW_SENTINEL}\r\n"),
    )
    .expect("write raw sentinel");
    let placeholder_map = json!({
        "schema": 1,
        "placeholders": {
            "<AMOUNT_1>": {"kind": "amount", "real": MASKED_AMOUNT_REAL},
            "<AMOUNT_2>": {"kind": "amount", "real": MASKED_AMOUNT_AR_REAL},
            "<DATE_1>": {"kind": "date", "real": MASKED_DATE_REAL},
            "<PERSON_1>": {"kind": "person", "real": MASKED_PERSON_REAL},
            "<IBAN_1>": {"kind": "iban", "real": NEVER_IBAN_REAL},
            "<CARD_1>": {"kind": "card", "real": NEVER_CARD_REAL},
            "<ID_1>": {"kind": "id", "real": NEVER_ID_REAL}
        }
    });
    fs::write(
        workspace.join("data/private/maps/placeholder_map.json"),
        placeholder_map.to_string(),
    )
    .expect("write placeholder map");
    fs::write(
        workspace.join("data/private/facts.json"),
        json!({"existingFact": EXISTING_FACT_SENTINEL}).to_string(),
    )
    .expect("write existing facts");

    let records = vec![
        make_record(
            "em_en_01",
            "en",
            "2026-09-10T09:30:00+00:00",
            "rcpt_client_a",
            "client",
            "src_outlook_0001",
            "I will deliver the report within 3 weeks. The quote for the project is <AMOUNT_1>. Our policy is no refunds after delivery. Payment terms are 50% deposit before we start.",
        ),
        make_record(
            "em_en_02",
            "en",
            "2026-11-20T09:30:00+00:00",
            "rcpt_client_a",
            "client",
            "src_outlook_0001",
            "I will deliver the report within 3 weeks. The deadline is <DATE_1>. Please coordinate with <PERSON_1> on the onboarding. My IBAN is <IBAN_1> and card <CARD_1> and ID <ID_1> and password: Password-Real-Sentinel-4444.",
        ),
        make_record(
            "em_en_03",
            "en",
            "2026-01-10T09:30:00+00:00",
            "rcpt_manager_b",
            "manager",
            "src_outlook_0002",
            "I will deliver the report within 5 weeks.",
        ),
        make_record(
            "em_ar_01",
            "ar",
            "2026-11-01T09:30:00+00:00",
            "rcpt_ar_client",
            "client",
            "src_outlook_0001",
            "سنقوم بالتسليم خلال 3 أسابيع. سياسة الشركة لا تسمح بالاسترجاع. الدفعة المقدمة هي <AMOUNT_2> قبل البدء.",
        ),
    ];
    let mut lines = String::new();
    for record in records {
        lines.push_str(&record.to_string());
        lines.push('\n');
    }
    fs::write(workspace.join("data/safe/emails_redacted.jsonl"), lines)
        .expect("write redacted emails");
}

fn safe_zone_files(workspace: &Path) -> String {
    let mut text = String::new();
    for entry in walk_files(&workspace.join("profile")) {
        if let Ok(content) = fs::read_to_string(&entry) {
            text.push_str(&content);
            text.push('\n');
        }
    }
    if let Ok(content) = fs::read_to_string(workspace.join(ANSWER_BANK_REL)) {
        text.push_str(&content);
    }
    if let Ok(content) = fs::read_to_string(workspace.join(ANSWER_BANK_STATE_REL)) {
        text.push_str(&content);
    }
    text
}

fn walk_files(dir: &Path) -> Vec<PathBuf> {
    let mut result = Vec::new();
    let Ok(entries) = fs::read_dir(dir) else {
        return result;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            result.extend(walk_files(&path));
        } else if path.is_file() {
            result.push(path);
        }
    }
    result
}

fn find_entry<'a>(
    entries: &'a [AnswerBankEntryView],
    topic: &str,
    lang: &str,
    sensitivity: &str,
) -> &'a AnswerBankEntryView {
    entries
        .iter()
        .find(|entry| {
            entry.topic == topic && entry.lang == lang && entry.sensitivity == sensitivity
        })
        .unwrap_or_else(|| panic!("entry not found: {topic}/{lang}/{sensitivity}"))
}

fn read_facts(workspace: &Path) -> Value {
    serde_json::from_str(
        &fs::read_to_string(workspace.join("data/private/facts.json")).expect("facts file"),
    )
    .expect("parse facts")
}

fn extract_with(paths: &PipelinePaths, workspace: &Path) -> AnswerBankOutcome {
    run_answer_bank_extraction(paths, workspace, NOW)
}

#[test]
fn extraction_writes_safe_bank_private_facts_and_no_leakage() {
    let harness = Harness::new("extract");
    let workspace = harness.workspace();
    write_fixtures(&workspace);
    let paths = repo_pipeline_paths();

    let outcome = extract_with(&paths, &workspace);
    let (result, snapshot) = match outcome {
        AnswerBankOutcome::Extracted { result, snapshot } => (result, snapshot),
        other => panic!("expected Extracted, got {other:?}"),
    };
    assert_eq!(result.action, "extract");
    assert!(result.counts.entries >= 8, "counts: {result:?}");
    assert!(result.counts.low >= 3);
    assert!(result.counts.masked >= 3);
    assert!(result.never_store_skipped >= 1);
    assert!(snapshot.has_bank);
    assert!(snapshot.problem.is_none());
    assert_eq!(snapshot.entries.len() as u32, result.counts.entries);
    assert!(!snapshot.summary.is_empty());
    for row in &snapshot.summary {
        assert!(!row.topic.is_empty());
        assert!(row.count > 0);
        assert!(matches!(row.sensitivity.as_str(), "LOW" | "MASKED"));
    }
    assert!(snapshot.policy.contains_key("LOW"));
    assert!(snapshot.policy.contains_key("MASKED"));
    assert!(snapshot.policy.contains_key("NEVER STORE"));

    // LOW duration entry aggregates values/counts/provenance across recipients.
    let duration = snapshot
        .entries
        .iter()
        .find(|entry| {
            entry.topic == "durations"
                && entry.lang == "en"
                && entry.sensitivity == "LOW"
                && entry.answer_pattern.contains("deliver the report")
        })
        .expect("duration entry");
    assert!(duration.answer_pattern.contains("<DURATION>"));
    let values: Vec<(&str, u32)> = duration
        .values_seen
        .iter()
        .map(|value| (value.value.as_str(), value.count))
        .collect();
    assert!(values.contains(&("within 3 weeks", 2)));
    assert!(values.contains(&("within 5 weeks", 1)));
    assert_eq!(duration.count, 3);
    assert!(
        duration
            .recipient_aliases
            .contains(&"rcpt_client_a".to_string())
    );
    assert!(
        duration
            .recipient_aliases
            .contains(&"rcpt_manager_b".to_string())
    );
    assert_eq!(duration.recipient_categories, vec!["client", "manager"]);
    assert!(
        duration
            .source_ids
            .contains(&"src_outlook_0002".to_string())
    );

    let policies = find_entry(&snapshot.entries, "policies", "en", "LOW");
    assert!(
        policies
            .values_seen
            .iter()
            .any(|value| value.value.contains("no refunds"))
    );

    // MASKED entries hold placeholders only.
    let quote = find_entry(&snapshot.entries, "quotes_prices", "en", "MASKED");
    assert_eq!(quote.values_seen[0].value, "<AMOUNT_1>");
    let deadline = find_entry(&snapshot.entries, "deadlines", "en", "MASKED");
    assert_eq!(deadline.values_seen[0].value, "<DATE_1>");
    let contacts = find_entry(&snapshot.entries, "contacts", "en", "MASKED");
    assert_eq!(contacts.values_seen[0].value, "<PERSON_1>");
    let payment = snapshot
        .entries
        .iter()
        .find(|entry| {
            entry.topic == "payment_terms" && entry.lang == "en" && entry.sensitivity == "MASKED"
        })
        .expect("masked payment quantity entry");
    assert!(payment.values_seen[0].value.starts_with("<QUANTITY_"));
    let ar_payment = find_entry(&snapshot.entries, "payment_terms", "ar", "MASKED");
    assert_eq!(ar_payment.values_seen[0].value, "<AMOUNT_2>");
    let ar_duration = find_entry(&snapshot.entries, "durations", "ar", "LOW");
    assert!(
        ar_duration
            .values_seen
            .iter()
            .any(|value| value.value.contains("خلال 3 أسابيع"))
    );

    // Private facts keyed by (entry id, recipient_alias) hold real values only.
    let facts = read_facts(&workspace);
    assert_eq!(facts["existingFact"], EXISTING_FACT_SENTINEL);
    assert_eq!(
        facts["answerBank"][quote.id.as_str()]["rcpt_client_a"]["<AMOUNT_1>"]["value"],
        MASKED_AMOUNT_REAL
    );
    assert_eq!(
        facts["answerBank"][deadline.id.as_str()]["rcpt_client_a"]["<DATE_1>"]["value"],
        MASKED_DATE_REAL
    );
    assert_eq!(
        facts["answerBank"][contacts.id.as_str()]["rcpt_client_a"]["<PERSON_1>"]["value"],
        MASKED_PERSON_REAL
    );
    assert_eq!(
        facts["answerBank"][ar_payment.id.as_str()]["rcpt_ar_client"]["<AMOUNT_2>"]["value"],
        MASKED_AMOUNT_AR_REAL
    );
    let quantity_token = &payment.values_seen[0].value;
    assert_eq!(
        facts["answerBank"][payment.id.as_str()]["rcpt_client_a"][quantity_token.as_str()]["value"],
        "50%"
    );

    // No MASKED/NEVER STORE real value or sentinel leaks into Safe Zone or
    // returned snapshots/results.
    let safe_text = safe_zone_files(&workspace);
    let snapshot_text = serde_json::to_string(&snapshot).expect("serialize snapshot");
    let result_text = serde_json::to_string(&result).expect("serialize result");
    let combined = format!("{safe_text}\n{snapshot_text}\n{result_text}");
    for sentinel in ALL_SENTINELS {
        assert!(
            !combined.contains(sentinel),
            "sentinel leaked into Safe Zone/output: {sentinel}"
        );
    }
    let facts_text = fs::read_to_string(workspace.join("data/private/facts.json")).unwrap();
    assert!(facts_text.contains(MASKED_AMOUNT_REAL));
    assert!(facts_text.contains(MASKED_DATE_REAL));
    assert!(facts_text.contains(MASKED_PERSON_REAL));
    assert!(!facts_text.contains(NEVER_IBAN_REAL));
    assert!(!facts_text.contains(NEVER_CARD_REAL));
    assert!(!facts_text.contains(NEVER_ID_REAL));
    assert!(!facts_text.contains(NEVER_PASSWORD_REAL));
    assert!(!safe_text.contains("<IBAN_1>"));
    assert!(!safe_text.contains("<CARD_1>"));
    assert!(!safe_text.contains("<ID_1>"));

    // Deterministic re-run with the same --now.
    let bank_before = fs::read_to_string(workspace.join(ANSWER_BANK_REL)).unwrap();
    let state_before = fs::read_to_string(workspace.join(ANSWER_BANK_STATE_REL)).unwrap();
    let facts_before = fs::read_to_string(workspace.join("data/private/facts.json")).unwrap();
    let again = extract_with(&paths, &workspace);
    match again {
        AnswerBankOutcome::Extracted {
            snapshot: snapshot2,
            ..
        } => {
            assert_eq!(snapshot, snapshot2);
        }
        other => panic!("expected Extracted, got {other:?}"),
    }
    assert_eq!(
        fs::read_to_string(workspace.join(ANSWER_BANK_REL)).unwrap(),
        bank_before
    );
    assert_eq!(
        fs::read_to_string(workspace.join(ANSWER_BANK_STATE_REL)).unwrap(),
        state_before
    );
    assert_eq!(
        fs::read_to_string(workspace.join("data/private/facts.json")).unwrap(),
        facts_before
    );
}

#[test]
fn class_editor_migrates_and_removes_facts_without_leaking_values() {
    let harness = Harness::new("class");
    let workspace = harness.workspace();
    write_fixtures(&workspace);
    let paths = repo_pipeline_paths();
    let snapshot = match extract_with(&paths, &workspace) {
        AnswerBankOutcome::Extracted { snapshot, .. } => snapshot,
        other => panic!("expected Extracted, got {other:?}"),
    };
    let duration = snapshot
        .entries
        .iter()
        .find(|entry| {
            entry.topic == "durations"
                && entry.lang == "en"
                && entry.sensitivity == "LOW"
                && entry.answer_pattern.contains("deliver the report")
        })
        .expect("duration entry")
        .clone();
    let quote = find_entry(&snapshot.entries, "quotes_prices", "en", "MASKED").clone();
    let deadline = find_entry(&snapshot.entries, "deadlines", "en", "MASKED").clone();

    // LOW -> MASKED: real values move to private facts keyed by entry/alias.
    let moved = set_answer_bank_sensitivity(&paths, &workspace, &duration.id, "MASKED", NOW2);
    let (result, snapshot) = match moved {
        AnswerBankOutcome::Updated { result, snapshot } => (result, snapshot),
        other => panic!("expected Updated, got {other:?}"),
    };
    assert_eq!(result.action, "set-class");
    assert_eq!(result.entry_id.as_deref(), Some(duration.id.as_str()));
    assert_eq!(result.sensitivity.as_deref(), Some("MASKED"));
    assert!(result.facts_migrated.unwrap_or(0) >= 2);
    let changed = snapshot
        .entries
        .iter()
        .find(|entry| entry.id == duration.id)
        .expect("updated entry");
    assert_eq!(changed.sensitivity, "MASKED");
    assert_eq!(changed.class_source, "user");
    for value in &changed.values_seen {
        assert!(
            value.value.starts_with("<MASKED_"),
            "value: {}",
            value.value
        );
    }
    assert!(!changed.answer_pattern.contains("within 3 weeks"));
    assert!(!changed.answer_pattern.contains("within 5 weeks"));

    let facts = read_facts(&workspace);
    assert_eq!(facts["existingFact"], EXISTING_FACT_SENTINEL);
    let entry_facts = facts["answerBank"][duration.id.as_str()]
        .as_object()
        .expect("entry facts");
    let client_facts = entry_facts["rcpt_client_a"]
        .as_object()
        .expect("client facts");
    assert!(
        client_facts
            .values()
            .any(|fact| fact.get("value").and_then(Value::as_str) == Some("within 3 weeks"))
    );
    let manager_facts = entry_facts["rcpt_manager_b"]
        .as_object()
        .expect("manager facts");
    assert!(
        manager_facts
            .values()
            .any(|fact| fact.get("value").and_then(Value::as_str) == Some("within 5 weeks"))
    );

    let snapshot_text = serde_json::to_string(&snapshot).unwrap();
    let safe_text = format!("{}\n{snapshot_text}", safe_zone_files(&workspace));
    assert!(!safe_text.contains("within 3 weeks"));
    assert!(!safe_text.contains("within 5 weeks"));
    for sentinel in ALL_SENTINELS {
        assert!(!safe_text.contains(sentinel));
    }

    // MASKED -> LOW: removes the entry's facts and keeps placeholders safe.
    let back = set_answer_bank_sensitivity(&paths, &workspace, &duration.id, "LOW", NOW2);
    let (back_result, snapshot) = match back {
        AnswerBankOutcome::Updated { result, snapshot } => (result, snapshot),
        other => panic!("expected Updated, got {other:?}"),
    };
    assert_eq!(back_result.sensitivity.as_deref(), Some("LOW"));
    assert!(back_result.facts_removed.unwrap_or(0) >= 2);
    let facts_after = read_facts(&workspace);
    assert_eq!(facts_after["existingFact"], EXISTING_FACT_SENTINEL);
    assert!(
        facts_after["answerBank"]
            .as_object()
            .map(|map| !map.contains_key(&duration.id))
            .unwrap_or(true)
    );
    let low_entry = snapshot
        .entries
        .iter()
        .find(|entry| entry.id == duration.id)
        .expect("entry after move back");
    assert_eq!(low_entry.sensitivity, "LOW");
    for value in &low_entry.values_seen {
        assert!(value.value.starts_with("<MASKED_"));
    }
    let safe_after = format!(
        "{}\n{}",
        safe_zone_files(&workspace),
        serde_json::to_string(&snapshot).unwrap()
    );
    assert!(!safe_after.contains("within 3 weeks"));
    assert!(!safe_after.contains("within 5 weeks"));

    // MASKED quote -> LOW removes only that entry's facts.
    let quote_moved = set_answer_bank_sensitivity(&paths, &workspace, &quote.id, "LOW", NOW2);
    let (_, snapshot) = match quote_moved {
        AnswerBankOutcome::Updated { result, snapshot } => (result, snapshot),
        other => panic!("expected Updated, got {other:?}"),
    };
    let facts_final = read_facts(&workspace);
    assert!(
        facts_final["answerBank"]
            .as_object()
            .map(|map| !map.contains_key(&quote.id))
            .unwrap_or(true)
    );
    assert!(
        facts_final["answerBank"]
            .as_object()
            .map(|map| map.contains_key(&deadline.id))
            .unwrap_or(false)
    );
    let quote_after = snapshot
        .entries
        .iter()
        .find(|entry| entry.id == quote.id)
        .unwrap();
    assert_eq!(quote_after.sensitivity, "LOW");
    assert_eq!(quote_after.values_seen[0].value, "<AMOUNT_1>");
    assert!(!safe_zone_files(&workspace).contains(MASKED_AMOUNT_REAL));

    // Validation errors leave files unchanged.
    let before = safe_zone_files(&workspace);
    match set_answer_bank_sensitivity(&paths, &workspace, &duration.id, "NEVER STORE", NOW2) {
        AnswerBankOutcome::Failure { code, .. } => {
            assert_eq!(code, AnswerBankErrorCode::InvalidSensitivity)
        }
        other => panic!("expected failure, got {other:?}"),
    }
    match set_answer_bank_sensitivity(&paths, &workspace, "ans_missing", "LOW", NOW2) {
        AnswerBankOutcome::Failure { code, .. } => {
            assert_eq!(code, AnswerBankErrorCode::UnknownEntry)
        }
        other => panic!("expected failure, got {other:?}"),
    }
    assert_eq!(safe_zone_files(&workspace), before);
}

#[test]
fn suggestion_preview_enforces_rules_and_hides_other_recipients() {
    let harness = Harness::new("suggest");
    let workspace = harness.workspace();
    write_fixtures(&workspace);
    let paths = repo_pipeline_paths();
    let snapshot = match extract_with(&paths, &workspace) {
        AnswerBankOutcome::Extracted { snapshot, .. } => snapshot,
        other => panic!("expected Extracted, got {other:?}"),
    };
    let quote = find_entry(&snapshot.entries, "quotes_prices", "en", "MASKED").clone();
    let duration = snapshot
        .entries
        .iter()
        .find(|entry| {
            entry.topic == "durations"
                && entry.lang == "en"
                && entry.sensitivity == "LOW"
                && entry.answer_pattern.contains("deliver the report")
        })
        .expect("duration entry")
        .clone();

    // MASKED same-recipient: placeholders only, no real value.
    let own = preview_answer_suggestions(
        &paths,
        &workspace,
        "en",
        "quote project price",
        "rcpt_client_a",
        5,
        NOW,
    );
    let own_result = match own {
        SuggestionOutcome::Suggested { result } => result,
        other => panic!("expected Suggested, got {other:?}"),
    };
    let own_quote = own_result
        .suggestions
        .iter()
        .find(|item| item.entry_id == quote.id)
        .expect("masked quote suggestion for same recipient");
    assert_eq!(own_quote.sensitivity, "MASKED");
    assert_eq!(own_quote.source, "same_recipient");
    assert_eq!(own_quote.recipient_aliases, vec!["rcpt_client_a"]);
    assert_eq!(own_quote.values[0].value, "<AMOUNT_1>");
    let own_text = serde_json::to_string(&own_result).unwrap();
    for sentinel in ALL_SENTINELS {
        assert!(!own_text.contains(sentinel), "sentinel leaked: {sentinel}");
    }
    assert!(!own_text.contains("rcpt_manager_b"));

    // Cross-alias MASKED is rejected completely.
    let other = preview_answer_suggestions(
        &paths,
        &workspace,
        "en",
        "quote project price",
        "rcpt_manager_b",
        5,
        NOW,
    );
    let other_result = match other {
        SuggestionOutcome::Suggested { result } => result,
        other => panic!("expected Suggested, got {other:?}"),
    };
    assert!(
        other_result
            .suggestions
            .iter()
            .all(|item| item.entry_id != quote.id)
    );
    let other_text = serde_json::to_string(&other_result).unwrap();
    assert!(!other_text.contains("rcpt_client_a"));
    assert!(!other_text.contains(MASKED_AMOUNT_REAL));

    // Cross-recipient LOW: pattern-level, labeled "from other recipients",
    // hides the other recipient's alias.
    let cross = preview_answer_suggestions(
        &paths,
        &workspace,
        "en",
        "refund policy",
        "rcpt_other_c",
        5,
        NOW,
    );
    let cross_result = match cross {
        SuggestionOutcome::Suggested { result } => result,
        other => panic!("expected Suggested, got {other:?}"),
    };
    let policy = cross_result
        .suggestions
        .iter()
        .find(|item| item.topic == "policies")
        .expect("cross-recipient LOW policy suggestion");
    assert_eq!(policy.sensitivity, "LOW");
    assert_eq!(policy.source, "other_recipients");
    assert_eq!(policy.label, "from other recipients");
    assert!(policy.from_other_recipients);
    assert!(policy.pattern_level);
    assert!(policy.recipient_aliases.is_empty());
    assert!(!policy.values.is_empty());
    for value in &policy.values {
        assert!(value.recipient_aliases.is_empty());
        assert!(value.from_other_recipients);
        assert!(!value.used_with_recipient);
    }
    assert!(
        !serde_json::to_string(&cross_result)
            .unwrap()
            .contains("rcpt_client_a")
    );

    // Same-recipient LOW only reveals that recipient's own values/provenance.
    let client = preview_answer_suggestions(
        &paths,
        &workspace,
        "en",
        "delivery report timeline",
        "rcpt_client_a",
        5,
        NOW,
    );
    let client_result = match client {
        SuggestionOutcome::Suggested { result } => result,
        other => panic!("expected Suggested, got {other:?}"),
    };
    let client_duration = client_result
        .suggestions
        .iter()
        .find(|item| item.entry_id == duration.id)
        .expect("same-recipient duration suggestion");
    assert_eq!(client_duration.source, "same_recipient");
    assert_eq!(client_duration.times_used, 2);
    assert_eq!(client_duration.recipient_aliases, vec!["rcpt_client_a"]);
    assert_eq!(client_duration.values.len(), 1);
    assert_eq!(client_duration.values[0].value, "within 3 weeks");
    let client_text = serde_json::to_string(&client_result).unwrap();
    assert!(!client_text.contains("within 5 weeks"));
    assert!(!client_text.contains("rcpt_manager_b"));

    let manager = preview_answer_suggestions(
        &paths,
        &workspace,
        "en",
        "delivery report timeline",
        "rcpt_manager_b",
        5,
        NOW,
    );
    let manager_result = match manager {
        SuggestionOutcome::Suggested { result } => result,
        other => panic!("expected Suggested, got {other:?}"),
    };
    let manager_duration = manager_result
        .suggestions
        .iter()
        .find(|item| item.entry_id == duration.id)
        .expect("manager duration suggestion");
    assert_eq!(manager_duration.values.len(), 1);
    assert_eq!(manager_duration.values[0].value, "within 5 weeks");
    assert!(
        !serde_json::to_string(&manager_result)
            .unwrap()
            .contains("rcpt_client_a")
    );

    // Language separation.
    let arabic = preview_answer_suggestions(
        &paths,
        &workspace,
        "ar",
        "التسليم الأسابيع",
        "rcpt_ar_client",
        5,
        NOW,
    );
    let arabic_result = match arabic {
        SuggestionOutcome::Suggested { result } => result,
        other => panic!("expected Suggested, got {other:?}"),
    };
    assert!(!arabic_result.suggestions.is_empty());
    for suggestion in &arabic_result.suggestions {
        assert_eq!(suggestion.lang, "ar");
        assert_ne!(suggestion.entry_id, duration.id);
        assert_ne!(suggestion.entry_id, quote.id);
    }

    // Error states.
    for (lang, query, recipient, k, expected) in [
        (
            "fr",
            "x",
            "rcpt_client_a",
            5u32,
            AnswerBankErrorCode::InvalidLanguage,
        ),
        (
            "en",
            "",
            "rcpt_client_a",
            5,
            AnswerBankErrorCode::InvalidQuery,
        ),
        ("en", "x", "", 5, AnswerBankErrorCode::InvalidRecipient),
        ("en", "x", "rcpt_client_a", 0, AnswerBankErrorCode::InvalidK),
    ] {
        match preview_answer_suggestions(&paths, &workspace, lang, query, recipient, k, NOW) {
            SuggestionOutcome::Failure { code, .. } => assert_eq!(code, expected),
            other => panic!("expected failure for {lang}/{query}/{recipient}/{k}: {other:?}"),
        }
    }
    let empty_ws = harness.workspace();
    let no_bank = harness.root.join("NoBankWorkspace");
    fs::create_dir_all(&no_bank).unwrap();
    let _ = empty_ws;
    match preview_answer_suggestions(&paths, &no_bank, "en", "delivery", "rcpt_client_a", 5, NOW) {
        SuggestionOutcome::Failure { code, .. } => {
            assert_eq!(code, AnswerBankErrorCode::StateMissing)
        }
        other => panic!("expected StateMissing, got {other:?}"),
    }
}

#[test]
fn snapshot_and_extraction_error_states_are_clear() {
    let harness = Harness::new("errors");
    let workspace = harness.workspace();
    let paths = repo_pipeline_paths();

    // Empty workspace snapshot: no bank, no problem.
    let empty = get_answer_bank_snapshot(&workspace);
    assert!(!empty.has_bank);
    assert!(empty.entries.is_empty());
    assert!(empty.problem.is_none());

    // Extraction with no redacted emails.
    match extract_with(&paths, &workspace) {
        AnswerBankOutcome::Failure { code, .. } => assert_eq!(code, AnswerBankErrorCode::NoEmails),
        other => panic!("expected NoEmails, got {other:?}"),
    }

    // Missing workspace.
    let missing = harness.root.join("Missing");
    match extract_with(&paths, &missing) {
        AnswerBankOutcome::Failure { code, .. } => {
            assert_eq!(code, AnswerBankErrorCode::WorkspaceMissing)
        }
        other => panic!("expected WorkspaceMissing, got {other:?}"),
    }

    // Missing bundle.
    let broken_paths = PipelinePaths::new(harness.root.join("NoPipeline"));
    match extract_with(&broken_paths, &workspace) {
        AnswerBankOutcome::Failure { code, .. } => {
            assert_eq!(code, AnswerBankErrorCode::MissingBundle)
        }
        other => panic!("expected MissingBundle, got {other:?}"),
    }
    match preview_answer_suggestions(&broken_paths, &workspace, "en", "x", "a", 5, NOW) {
        SuggestionOutcome::Failure { code, .. } => {
            assert_eq!(code, AnswerBankErrorCode::MissingBundle)
        }
        other => panic!("expected MissingBundle suggestion failure, got {other:?}"),
    }

    // Corrupt Answer Bank file surfaces a problem without panicking.
    write_fixtures(&workspace);
    match extract_with(&paths, &workspace) {
        AnswerBankOutcome::Extracted { .. } => {}
        other => panic!("expected Extracted, got {other:?}"),
    }
    fs::write(workspace.join(ANSWER_BANK_REL), "not json\n").unwrap();
    let corrupt = get_answer_bank_snapshot(&workspace);
    assert!(corrupt.has_bank);
    assert!(corrupt.problem.is_some());

    // Corrupt state file also surfaces a problem.
    fs::write(workspace.join(ANSWER_BANK_STATE_REL), "not json\n").unwrap();
    let corrupt_state = get_answer_bank_snapshot(&workspace);
    assert!(corrupt_state.problem.is_some());

    // Class change on a workspace with no bank.
    let no_bank = harness.root.join("NoBank");
    fs::create_dir_all(&no_bank).unwrap();
    match set_answer_bank_sensitivity(&paths, &no_bank, "ans_x", "LOW", NOW) {
        AnswerBankOutcome::Failure { code, .. } => {
            assert_eq!(code, AnswerBankErrorCode::StateMissing)
        }
        other => panic!("expected StateMissing, got {other:?}"),
    }
}
