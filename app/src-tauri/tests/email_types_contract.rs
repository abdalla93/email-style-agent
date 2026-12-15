//! Workflow-seam contract tests for Email types × variations + weights +
//! avoid phrases + signatures (ticket 12).
//!
//! Uses temp Workspaces, the real embedded CPython 3.13.17 interpreter,
//! synthetic Safe Zone fixtures, FakeComposer for optional labeling, and
//! Private Zone sentinel files. Asserts per-language separation, required type
//! file fields and thin flags, weights schema/shares, avoid-seed-minus-used,
//! verbatim redacted signatures, index tagging + rebuild survival, and no
//! Private Zone value leakage into artifacts, index bytes, or Composer prompts.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use email_style_agent_lib::composer::ComposerFailure;
use email_style_agent_lib::credential_store::InMemoryCredentialStore;
use email_style_agent_lib::email_types::{
    AVOID_PHRASES_REL, EMAIL_TYPES_STATE_REL, EmailTypesErrorCode, EmailTypesOutcome,
    EmailTypesSnapshot, SIGNATURE_AR_REL, SIGNATURE_EN_REL, WEIGHTS_REL, get_email_types_snapshot,
    run_email_types,
};
use email_style_agent_lib::index::{
    BuildIndexOutcome, EmbedderMode, RetrieveOutcome, RetrieveRequest, build_index, retrieve_index,
};
use email_style_agent_lib::nim::{HttpResponse, NIM_ENDPOINT_URL, NIM_MODEL_ID};
use email_style_agent_lib::pipeline::{PipelineMode, PipelinePaths, resolve_pipeline_root};
use email_style_agent_lib::provider_profiles::{
    FREE_PROFILE_ID, InMemorySettingsStore, NIM_PROFILE_ID, activate_provider_profile,
};
use email_style_agent_lib::provider_routing::RoutedComposer;
use email_style_agent_lib::reply::canonical_email_type_for_reply;
use email_style_agent_lib::testing::{FakeComposer, FakeHttpTransport, FakeResponse};
use serde_json::{Value, json};

static COUNTER: AtomicU64 = AtomicU64::new(0);

const NOW: &str = "2026-12-15T00:00:00Z";
const OWN_ADDRESS: &str = "me@corp-synth.test";
const EN_SENTINEL: &str = "EN-ONLY-SENTINEL-1111";
const AR_SENTINEL: &str = "AR-ONLY-SENTINEL-2222";
const MIXED_SENTINEL: &str = "MIXED-ONLY-SENTINEL-3333";
const PRIVATE_RAW_SENTINEL: &str = "PRIVATE-RAW-SENTINEL-9999";
const PRIVATE_FACT_SENTINEL: &str = "PRIVATE-FACT-SENTINEL-8888";
const PRIVATE_NAME_SENTINEL: &str = "Private-Name-Sentinel-7777";
const PRIVATE_LOCAL_SENTINEL: &str = "localpart-sentinel-6666";
const PRIVATE_EMAIL_SENTINEL: &str = "private-signature-sentinel@example.org";
const PRIVATE_ORG_SENTINEL: &str = "PrivateSignatureOrg7777";

struct Harness {
    root: PathBuf,
}

impl Harness {
    fn new(label: &str) -> Self {
        let root = std::env::temp_dir()
            .join("email-style-agent-email-types-tests")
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
        format!(
            "{PRIVATE_RAW_SENTINEL}\n{PRIVATE_NAME_SENTINEL}\n{PRIVATE_LOCAL_SENTINEL}\n{PRIVATE_ORG_SENTINEL}\n"
        ),
    )
    .expect("write names");
    fs::write(
        workspace.join("data/private/maps/identity_sources.json"),
        json!({
            "schema": 1,
            "my_names": ["Synthetic Owner", PRIVATE_NAME_SENTINEL],
            "display_names": [PRIVATE_NAME_SENTINEL],
            "local_parts": [PRIVATE_LOCAL_SENTINEL],
            "signature_lines": [PRIVATE_RAW_SENTINEL],
            "domains": ["corp-synth.test"],
            "addresses": [OWN_ADDRESS],
            "own_addresses": [OWN_ADDRESS]
        })
        .to_string(),
    )
    .expect("write identity");
}

fn make_record(
    id: &str,
    language: &str,
    subject: &str,
    body: &str,
    greeting: &str,
    signoff: &str,
    recipient_category: Option<&str>,
    signature_lines: Option<Vec<&str>>,
) -> Value {
    let mut record = json!({
        "id": id,
        "thread_id": format!("thr_{id}"),
        "date": "2026-11-15T09:30:00+00:00",
        "language": language,
        "to_count": 1,
        "cc_count": 0,
        "subject": subject,
        "greeting": greeting,
        "body": body,
        "signoff": signoff,
        "is_reply": false,
        "incoming_text": "",
        "length_words": body.split_whitespace().count(),
        "recipient_alias": "rcpt_client_a",
        "source_id": "src_outlook_0001"
    });
    if let Some(category) = recipient_category {
        record["recipient_category"] = json!(category);
    }
    if let Some(lines) = signature_lines {
        record["signature_lines"] = json!(lines);
    }
    record
}

fn en_short_payment(index: usize) -> (String, String) {
    match index {
        0 => (
            "Urgent invoice payment".to_string(),
            format!(
                "{EN_SENTINEL} URGENT: please confirm the invoice payment <AMOUNT_1> immediately and send the receipt today for invoice {index}."
            ),
        ),
        1 => (
            "Complaint about invoice".to_string(),
            format!(
                "{EN_SENTINEL} This is unacceptable and I am very disappointed about invoice {index}. Please review the payment complaint and fix the billing error."
            ),
        ),
        2 => (
            "Thanks for the invoice".to_string(),
            format!(
                "{EN_SENTINEL} Thanks for the invoice {index}! I really appreciate the payment update and the receipt, let me know if you need anything else."
            ),
        ),
        _ => (
            format!("Invoice payment {index}"),
            format!(
                "{EN_SENTINEL} Please confirm the invoice payment <AMOUNT_1> and send the receipt for invoice {index} so billing can close it."
            ),
        ),
    }
}

fn en_detailed_payment(index: usize) -> (String, String) {
    (
        format!("Invoice payment summary {index}"),
        format!(
            "{EN_SENTINEL} Please review the invoice payment summary for vendor account {index} and confirm the billing details.\n- Payment amount: <AMOUNT_1>\n- Invoice reference and receipt attached for the finance team review\n- Bank transfer confirmation requested before the next billing cycle closes\nCould you approve the payment quote and share the receipt with the team after the review is complete?\nThis helps us confirm the invoice total, the billing schedule, and the payment record."
        ),
    )
}

fn en_scheduling(index: usize, phrase: &str) -> (String, String) {
    if index < 4 {
        let prefix = if phrase.is_empty() {
            String::new()
        } else {
            format!("{phrase} ")
        };
        (
            format!("Quick meeting {index}"),
            format!(
                "{EN_SENTINEL} {prefix}Hi, are you available for a meeting call tomorrow? Please confirm the schedule slot for our calendar {index}!"
            ),
        )
    } else {
        (
            format!("Meeting schedule {index}"),
            format!(
                "{EN_SENTINEL} Please review the meeting schedule and confirm availability for the planning call.\n- Monday morning meeting slot\n- Tuesday afternoon calendar review\nWe need to reschedule the team meeting and confirm which time slot works for everyone.\nThe agenda covers the project review, the next meeting, and the schedule for the month."
            ),
        )
    }
}

fn ar_short_payment(index: usize) -> (String, String) {
    (
        format!("الفاتورة {index}"),
        format!(
            "{AR_SENTINEL} يرجى تأكيد دفع الفاتورة <AMOUNT_1> رقم {index} وإرسال الإيصال قبل الموعد، هل يمكنك ذلك؟"
        ),
    )
}

fn ar_detailed_payment(index: usize) -> (String, String) {
    (
        format!("تفاصيل الفاتورة {index}"),
        format!(
            "{AR_SENTINEL} يرجى مراجعة تفاصيل الفاتورة رقم {index} وتأكيد عملية الدفع مع قسم الحسابات قبل نهاية الأسبوع.\n- مبلغ الفاتورة <AMOUNT_1> والتحويل البنكي المطلوب\n- إرسال إيصال الدفع وتأكيد السداد بعد المراجعة الكاملة للفواتير\nنرجو تأكيد الفاتورة وسعر الخدمة وإرسال الإيصال حتى نتمكن من إغلاق ملف التحويل المالي.\nهذا يساعد الفريق على مراجعة الفواتير وتأكيد الدفع في الوقت المحدد دون تأخير."
        ),
    )
}

fn write_dataset(workspace: &Path, include_mixed: bool) {
    let mut rows: Vec<Value> = Vec::new();
    // English payment: 8 (not thin) -> 5 short + 3 detailed.
    for index in 0..5 {
        let (subject, body) = en_short_payment(index);
        rows.push(make_record(
            &format!("em_en_pay_{index:02}"),
            "en",
            &subject,
            &body,
            "Dear <PERSON_1>,",
            "Best regards,",
            Some("client"),
            Some(vec!["<ME>", "<ORG_1>"]),
        ));
    }
    for index in 5..8 {
        let (subject, body) = en_detailed_payment(index);
        rows.push(make_record(
            &format!("em_en_pay_{index:02}"),
            "en",
            &subject,
            &body,
            "Dear <PERSON_1>,",
            "Best regards,",
            Some("client"),
            Some(vec!["<ME>", "<ORG_1>"]),
        ));
    }
    // English scheduling: 7 (thin: <8).
    for index in 0..7 {
        let phrase = if index == 0 {
            "I hope this email finds you well."
        } else {
            ""
        };
        let (subject, body) = en_scheduling(index, phrase);
        let (greeting, signoff) = if index < 4 {
            ("Hi <PERSON_1>,", "Thanks,")
        } else {
            ("Dear <PERSON_1>,", "Best regards,")
        };
        rows.push(make_record(
            &format!("em_en_sched_{index:02}"),
            "en",
            &subject,
            &body,
            greeting,
            signoff,
            Some("manager"),
            Some(vec!["<ME>", "<ORG_1>"]),
        ));
    }
    // Arabic payment: 8 (not thin) -> 5 short + 3 detailed.
    for index in 0..8 {
        let (subject, body) = if index < 5 {
            ar_short_payment(index)
        } else {
            ar_detailed_payment(index)
        };
        rows.push(make_record(
            &format!("em_ar_pay_{index:02}"),
            "ar",
            &subject,
            &body,
            "تحية طيبة <PERSON_1>،",
            "مع التحية،",
            Some("client"),
            Some(vec!["<ME>", "<ORG_1>"]),
        ));
    }
    // Arabic acknowledgement: 2 (thin), one contains a seeded avoid opener.
    for index in 0..2 {
        let phrase = if index == 0 {
            "أتمنى أن تكون بخير "
        } else {
            ""
        };
        let body = format!("{AR_SENTINEL} {phrase}شكرا جزيلا على التوضيح، تم الاستلام بنجاح {index}.");
        rows.push(make_record(
            &format!("em_ar_ack_{index:02}"),
            "ar",
            "شكرا على التوضيح",
            &body,
            "مرحبا <PERSON_1>،",
            "شكرا،",
            Some("colleague"),
            Some(vec!["<ME>", "<ORG_1>"]),
        ));
    }
    if include_mixed {
        rows.push(make_record(
            "em_mixed_00",
            "mixed",
            &format!("invoice payment {MIXED_SENTINEL}"),
            &format!("Please confirm invoice payment {MIXED_SENTINEL} receipt."),
            "Hello <PERSON_1>,",
            "Best,",
            None,
            Some(vec!["<ME>"]),
        ));
    }
    let text = rows
        .iter()
        .map(|row| serde_json::to_string(row).expect("serialize row"))
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    fs::write(workspace.join("data/safe/emails_redacted.jsonl"), text)
        .expect("write redacted dataset");
}

fn build_fake_index(paths: &PipelinePaths, workspace: &Path, cache: &Path) {
    match build_index(
        paths,
        workspace,
        cache,
        EmbedderMode::Fake,
        NOW,
        |_progress| {},
    ) {
        BuildIndexOutcome::Built { .. } => {}
        other => panic!("expected index build, got: {other:?}"),
    }
}

fn retrieve(
    paths: &PipelinePaths,
    workspace: &Path,
    cache: &Path,
    lang: &str,
    email_type: Option<&str>,
    query: &str,
) -> Vec<email_style_agent_lib::index::RetrievedExemplar> {
    let request = RetrieveRequest {
        lang: lang.to_string(),
        query: query.to_string(),
        email_type: email_type.map(str::to_string),
        recipient: None,
        k: Some(50),
    };
    match retrieve_index(
        paths,
        workspace,
        cache,
        &request,
        EmbedderMode::Fake,
        Some(NOW),
    ) {
        RetrieveOutcome::Ok { result } => result.results,
        other => panic!("expected retrieval ok, got: {other:?}"),
    }
}

fn analyzed(
    outcome: EmailTypesOutcome,
) -> (
    email_style_agent_lib::email_types::EmailTypesResult,
    EmailTypesSnapshot,
) {
    match outcome {
        EmailTypesOutcome::Analyzed { result, snapshot } => (result, snapshot),
        other => panic!("expected analyzed outcome, got: {other:?}"),
    }
}

fn failure_code(outcome: EmailTypesOutcome) -> EmailTypesErrorCode {
    match outcome {
        EmailTypesOutcome::Failure { code, .. } => code,
        other => panic!("expected failure outcome, got: {other:?}"),
    }
}

fn all_files_under(root: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let Ok(entries) = fs::read_dir(root) else {
        return files;
    };
    for entry in entries.filter_map(|entry| entry.ok()) {
        let path = entry.path();
        if path.is_dir() {
            files.extend(all_files_under(&path));
        } else {
            files.push(path);
        }
    }
    files
}

fn assert_no_private_leaks(workspace: &Path, snapshot: &EmailTypesSnapshot) {
    let snapshot_json = serde_json::to_string(snapshot).expect("serialize snapshot");
    let mut combined = snapshot_json.clone();
    for file in all_files_under(&workspace.join("profile")) {
        // setup_state.json is the pre-existing setup wizard file (holds the
        // user's own sending addresses), not an artifact this workflow owns.
        if file.file_name().and_then(|name| name.to_str()) == Some("setup_state.json") {
            continue;
        }
        combined.push_str(&fs::read_to_string(&file).unwrap_or_default());
    }
    for file in all_files_under(&workspace.join("data/safe")) {
        if file.extension().and_then(|value| value.to_str()) == Some("sqlite") {
            let bytes = fs::read(&file).unwrap_or_default();
            combined.push_str(&String::from_utf8_lossy(&bytes));
        } else {
            combined.push_str(&fs::read_to_string(&file).unwrap_or_default());
        }
    }
    for sentinel in [
        PRIVATE_RAW_SENTINEL,
        PRIVATE_FACT_SENTINEL,
        PRIVATE_NAME_SENTINEL,
        PRIVATE_LOCAL_SENTINEL,
        PRIVATE_EMAIL_SENTINEL,
        PRIVATE_ORG_SENTINEL,
        OWN_ADDRESS,
        "corp-synth.test",
        "example.org",
    ] {
        assert!(
            !combined.contains(sentinel),
            "Safe Zone artifact leaked private value {sentinel}"
        );
    }
    {
        let text = &snapshot_json;
        assert!(!text.contains('@'), "snapshot contains an address-like @");
    }
}

fn stream_reply(text: &str) -> FakeResponse {
    let text_event = json!({"type": "text", "part": {"type": "text", "text": text}});
    let finish = json!({
        "type": "step_finish",
        "part": {"cost": 0.0, "tokens": {"input": 120, "output": 240, "reasoning": 0, "cache": {"read": 0, "write": 0}}}
    });
    Ok(email_style_agent_lib::composer::RawComposerOutput {
        exit_code: Some(0),
        stdout: format!("{text_event}\n{finish}\n"),
        stderr: String::new(),
    })
}

fn free_limit_reply() -> FakeResponse {
    Ok(email_style_agent_lib::composer::RawComposerOutput {
        exit_code: Some(1),
        stdout: "{\"type\":\"error\",\"error\":{\"type\":\"provider.free-limit\",\"message\":\"Free usage limit reached.\",\"status\":429}}\n".to_string(),
        stderr: String::new(),
    })
}

#[test]
fn end_to_end_types_variations_weights_avoid_signatures_and_index_tags_rebuild() {
    let harness = Harness::new("flow");
    let workspace = harness.workspace();
    write_setup(&workspace);
    write_private_sentinels(&workspace);
    write_dataset(&workspace, true);
    let paths = repo_pipeline_paths();
    let cache = harness.cache();

    // Index first: type/tone are NULL, recipient_category comes from the record.
    build_fake_index(&paths, &workspace, &cache);
    let before = retrieve(&paths, &workspace, &cache, "en", Some("payment"), "invoice");
    assert!(before.is_empty());

    let composer = FakeComposer::new();
    let (result, snapshot) = analyzed(run_email_types(&composer, &paths, &workspace, false, NOW));
    assert_eq!(composer.call_count(), 0);
    assert_eq!(result.composer_calls, 0);
    assert_eq!(result.labels_status, "deterministic");
    assert_eq!(result.types_count, 3); // payment, scheduling, acknowledgement
    assert!(result.index_updated >= 26);

    assert!(snapshot.has_state);
    assert!(snapshot.problem.is_none());
    assert_eq!(snapshot.thin_below_emails, 8);
    assert_eq!(snapshot.total_emails, 26);
    assert_eq!(snapshot.languages.get("en"), Some(&15));
    assert_eq!(snapshot.languages.get("ar"), Some(&10));
    assert_eq!(snapshot.languages.get("mixed"), Some(&1));
    assert_eq!(snapshot.composer_labels.status, "deterministic");
    assert_eq!(snapshot.composer_labels.calls, 0);
    for (reply, canonical) in [
        ("reply_payment", "payment"),
        ("reply_schedule", "scheduling"),
        ("reply_followup", "follow_up"),
        ("reply_request", "request"),
        ("reply_acknowledgement", "acknowledgement"),
        ("reply_general", "general"),
    ] {
        assert_eq!(
            snapshot.reply_type_map.get(reply).map(String::as_str),
            Some(canonical)
        );
        assert_eq!(canonical_email_type_for_reply(reply), canonical);
    }

    let payment = snapshot
        .types
        .iter()
        .find(|entry| entry.id == "payment")
        .expect("payment type");
    let scheduling = snapshot
        .types
        .iter()
        .find(|entry| entry.id == "scheduling")
        .expect("scheduling type");
    let acknowledgement = snapshot
        .types
        .iter()
        .find(|entry| entry.id == "acknowledgement")
        .expect("ack type");
    let pay_en = payment.languages.get("en").expect("payment en");
    let pay_ar = payment.languages.get("ar").expect("payment ar");
    let pay_mixed = payment.languages.get("mixed").expect("payment mixed");
    let sched_en = scheduling.languages.get("en").expect("scheduling en");
    let ack_ar = acknowledgement.languages.get("ar").expect("ack ar");

    assert_eq!(pay_en.count, 8);
    assert!(!pay_en.thin);
    assert!((pay_en.share - 8.0 / 15.0).abs() < 0.001);
    assert_eq!(sched_en.count, 7);
    assert!(sched_en.thin);
    assert_eq!(pay_ar.count, 8);
    assert!(!pay_ar.thin);
    assert_eq!(ack_ar.count, 2);
    assert!(ack_ar.thin);
    assert_eq!(pay_mixed.count, 1);
    assert!(pay_mixed.thin);
    assert!(!pay_en.when_used.trim().is_empty());
    assert!(!sched_en.when_used.trim().is_empty());

    for (language, entry) in [
        ("en", pay_en),
        ("ar", pay_ar),
        ("mixed", pay_mixed),
        ("en", sched_en),
        ("ar", ack_ar),
    ] {
        assert!(!entry.variations.is_empty(), "{language} variations");
        assert!(entry.variations.len() <= 3);
        let share_sum: f64 = entry.variations.iter().map(|item| item.share).sum();
        assert!(
            (share_sum - 1.0).abs() < 0.005,
            "{language} share sum {share_sum}"
        );
        for variation in &entry.variations {
            assert!(!variation.id.is_empty());
            assert!(!variation.name.is_empty());
            assert!(!variation.description.is_empty());
            assert!(variation.skeleton.contains("Greeting"));
            assert!(variation.length_p10 <= variation.length_p90);
            assert!(!variation.example_ids.is_empty());
            assert!(variation.example_ids.len() <= 3);
            assert!(variation.count >= 1);
        }
    }
    // Language separation: en payment examples never include ar/mixed ids.
    for variation in &pay_en.variations {
        for id in &variation.example_ids {
            assert!(id.starts_with("em_en_pay_"), "unexpected en example {id}");
        }
    }
    for variation in &pay_ar.variations {
        for id in &variation.example_ids {
            assert!(id.starts_with("em_ar_pay_"), "unexpected ar example {id}");
        }
    }

    // Type markdown files per type × language with required fields.
    for rel in &snapshot.type_files {
        assert!(workspace.join(rel).is_file(), "missing {rel}");
    }
    let pay_en_md = fs::read_to_string(workspace.join("profile/email_types/payment_en.md"))
        .expect("payment_en.md");
    for needle in [
        "Payment / invoice",
        "English (en)",
        "When you use it:",
        "8 of 15",
        "53.3%",
        "Thin: no",
        "Description:",
        "Share:",
        "Skeleton:",
        "Length range (p10–p90):",
        "Example ids:",
    ] {
        assert!(pay_en_md.contains(needle), "payment_en.md missing {needle}");
    }
    assert!(!pay_en_md.contains("em_ar_"));
    assert!(!pay_en_md.contains("مع التحية"));
    let pay_ar_md = fs::read_to_string(workspace.join("profile/email_types/payment_ar.md"))
        .expect("payment_ar.md");
    assert!(pay_ar_md.contains("Arabic (ar)"));
    assert!(pay_ar_md.contains("8 of 10"));
    assert!(pay_ar_md.contains("Thin: no"));
    assert!(!pay_ar_md.contains("em_en_"));
    assert!(!pay_ar_md.contains("Dear <PERSON"));
    let sched_md = fs::read_to_string(workspace.join("profile/email_types/scheduling_en.md"))
        .expect("scheduling_en.md");
    assert!(sched_md.contains("Thin: yes"));
    assert!(sched_md.contains("7 of 15"));
    let ack_md = fs::read_to_string(workspace.join("profile/email_types/acknowledgement_ar.md"))
        .expect("ack.md");
    assert!(ack_md.contains("Thin: yes"));
    assert!(ack_md.contains("2 of 10"));

    // Weights initialized from observed shares and ready for learning updates.
    assert!(snapshot.weights.has_file);
    assert_eq!(snapshot.weights.schema, 1);
    assert_eq!(snapshot.weights.min_share, 0.1);
    assert_eq!(snapshot.weights.smoothing, "laplace");
    assert_eq!(snapshot.weights.updated_at.as_deref(), Some(NOW));
    assert!(snapshot.weights.problem.is_none());
    let weights_json: Value =
        serde_json::from_str(&fs::read_to_string(workspace.join(WEIGHTS_REL)).unwrap())
            .expect("weights json");
    assert_eq!(weights_json["source"], "observed_shares");
    assert_eq!(weights_json["defaults"]["minShare"], 0.1);
    let mut weight_sums: std::collections::BTreeMap<(String, String), f64> =
        std::collections::BTreeMap::new();
    for entry in &snapshot.weights.entries {
        assert_eq!(entry.picks, 0);
        assert!(entry.observed_share > 0.0);
        *weight_sums
            .entry((entry.type_id.clone(), entry.language.clone()))
            .or_insert(0.0) += entry.weight;
    }
    assert!(weight_sums.contains_key(&("payment".to_string(), "en".to_string())));
    for ((type_id, language), sum) in &weight_sums {
        assert!(
            (sum - 1.0).abs() < 0.005,
            "weights for {type_id}/{language} sum to {sum}"
        );
    }
    assert!(!weight_sums.contains_key(&("scheduling".to_string(), "ar".to_string())));

    // Avoid phrases: seeded openers/closers in both languages minus used ones.
    assert_eq!(snapshot.avoid_phrases.path, AVOID_PHRASES_REL);
    assert!(
        !snapshot
            .avoid_phrases
            .phrases
            .iter()
            .any(|phrase| phrase == "I hope this email finds you well")
    );
    assert!(
        !snapshot
            .avoid_phrases
            .phrases
            .iter()
            .any(|phrase| phrase == "أتمنى أن تكون بخير")
    );
    assert!(
        snapshot
            .avoid_phrases
            .phrases
            .iter()
            .any(|phrase| phrase == "I hope this message finds you well")
    );
    assert!(
        snapshot
            .avoid_phrases
            .phrases
            .iter()
            .any(|phrase| phrase == "لا تتردد في التواصل معي")
    );
    assert!(
        snapshot
            .avoid_phrases
            .removed
            .iter()
            .any(|phrase| phrase == "I hope this email finds you well")
    );
    assert!(
        snapshot
            .avoid_phrases
            .removed
            .iter()
            .any(|phrase| phrase == "أتمنى أن تكون بخير")
    );
    let avoid_file = fs::read_to_string(workspace.join(AVOID_PHRASES_REL)).unwrap();
    assert!(avoid_file.contains("I hope this message finds you well"));
    assert!(avoid_file.contains("أتطلع إلى سماع ردكم"));
    assert!(!avoid_file.contains("I hope this email finds you well\n"));
    assert!(!avoid_file.contains("أتمنى أن تكون بخير\n"));

    // Signature templates extracted verbatim from the synthetic real blocks.
    let sig_en = fs::read_to_string(workspace.join(SIGNATURE_EN_REL)).unwrap();
    let sig_ar = fs::read_to_string(workspace.join(SIGNATURE_AR_REL)).unwrap();
    assert_eq!(sig_en, "Best regards,\n<ME>\n<ORG_1>\n");
    assert_eq!(sig_ar, "مع التحية،\n<ME>\n<ORG_1>\n");
    let sig_en_view = snapshot.signatures.get("en").expect("en signature");
    assert!(sig_en_view.found);
    assert_eq!(sig_en_view.source, "safe_zone");
    assert_eq!(sig_en_view.template, "Best regards,\n<ME>\n<ORG_1>");
    let sig_ar_view = snapshot.signatures.get("ar").expect("ar signature");
    assert_eq!(sig_ar_view.template, "مع التحية،\n<ME>\n<ORG_1>");

    // Index tags updated in place: type, tone, recipient_category preserved.
    let en_payment = retrieve(&paths, &workspace, &cache, "en", Some("payment"), "invoice");
    assert_eq!(en_payment.len(), 8);
    for exemplar in &en_payment {
        assert_eq!(exemplar.email_type.as_deref(), Some("payment"));
        assert_eq!(exemplar.lang, "en");
        assert_eq!(exemplar.recipient_category.as_deref(), Some("client"));
        assert!(exemplar.id.starts_with("em_en_pay_"));
        assert!(matches!(
            exemplar.tone.as_deref(),
            Some("friendly" | "neutral" | "urgent" | "angry")
        ));
    }
    assert!(
        en_payment
            .iter()
            .any(|item| item.tone.as_deref() == Some("urgent"))
    );
    assert!(
        en_payment
            .iter()
            .any(|item| item.tone.as_deref() == Some("angry"))
    );
    assert!(
        en_payment
            .iter()
            .any(|item| item.tone.as_deref() == Some("friendly"))
    );
    assert!(
        en_payment
            .iter()
            .any(|item| item.tone.as_deref() == Some("neutral"))
    );
    let en_sched = retrieve(
        &paths,
        &workspace,
        &cache,
        "en",
        Some("scheduling"),
        "meeting",
    );
    assert_eq!(en_sched.len(), 7);
    let ar_payment = retrieve(
        &paths,
        &workspace,
        &cache,
        "ar",
        Some("payment"),
        "الفاتورة",
    );
    assert_eq!(ar_payment.len(), 8);
    assert!(
        ar_payment
            .iter()
            .all(|item| item.id.starts_with("em_ar_pay_") && item.lang == "ar")
    );
    let ar_ack = retrieve(
        &paths,
        &workspace,
        &cache,
        "ar",
        Some("acknowledgement"),
        "شكرا",
    );
    assert_eq!(ar_ack.len(), 2);
    let mixed = retrieve(
        &paths,
        &workspace,
        &cache,
        "mixed",
        Some("payment"),
        "invoice",
    );
    assert_eq!(mixed.len(), 1);
    assert_eq!(mixed[0].id, "em_mixed_00");

    // Tags survive an index rebuild.
    build_fake_index(&paths, &workspace, &cache);
    let rebuilt = retrieve(&paths, &workspace, &cache, "en", Some("payment"), "invoice");
    assert_eq!(rebuilt.len(), 8);
    assert!(
        rebuilt
            .iter()
            .all(|item| item.email_type.as_deref() == Some("payment")
                && item.recipient_category.as_deref() == Some("client")
                && item.tone.is_some())
    );
    let rebuilt_ar = retrieve(
        &paths,
        &workspace,
        &cache,
        "ar",
        Some("acknowledgement"),
        "شكرا",
    );
    assert_eq!(rebuilt_ar.len(), 2);

    // Snapshot survives reload; no Private Zone values leaked anywhere.
    let reloaded = get_email_types_snapshot(&workspace);
    assert_eq!(reloaded.types, snapshot.types);
    assert_eq!(reloaded.weights.entries, snapshot.weights.entries);
    assert_no_private_leaks(&workspace, &snapshot);
    let state_text = fs::read_to_string(workspace.join(EMAIL_TYPES_STATE_REL)).unwrap();
    assert!(!state_text.contains("@"));
}

#[test]
fn composer_labeling_is_optional_validated_and_falls_back_cleanly() {
    let harness = Harness::new("labels");
    let workspace = harness.workspace();
    write_setup(&workspace);
    write_private_sentinels(&workspace);
    write_dataset(&workspace, false);
    let paths = repo_pipeline_paths();

    // First deterministic run to discover the stable variation ids.
    let setup_composer = FakeComposer::new();
    let (_, baseline) = analyzed(run_email_types(
        &setup_composer,
        &paths,
        &workspace,
        false,
        NOW,
    ));
    let payment_en = baseline
        .types
        .iter()
        .find(|entry| entry.id == "payment")
        .unwrap()
        .languages
        .get("en")
        .unwrap();
    let variation_id = payment_en.variations[0].id.clone();
    let payment_ar = baseline
        .types
        .iter()
        .find(|entry| entry.id == "payment")
        .unwrap()
        .languages
        .get("ar")
        .unwrap();
    let ar_variation_id = payment_ar.variations[0].id.clone();

    let en_reply = json!({
        "whenUsed": {
            "payment": "Used when settling client invoices.",
            "scheduling": "Used when agreeing a meeting time."
        },
        "variations": {
            variation_id.clone(): {
                "name": "Swift invoice confirmation",
                "description": "Short formal payment note with a direct receipt request."
            }
        }
    })
    .to_string();
    let ar_reply = json!({
        "whenUsed": {"payment": "يستخدم لتأكيد دفع الفواتير مع العملاء."},
        "variations": {
            ar_variation_id.clone(): {
                "name": "تأكيد سريع للفاتورة",
                "description": "رسالة قصيرة رسمية لتأكيد الدفع وطلب الإيصال."
            }
        }
    })
    .to_string();
    let composer = FakeComposer::with_responses([stream_reply(&en_reply), stream_reply(&ar_reply)]);
    let (result, snapshot) = analyzed(run_email_types(&composer, &paths, &workspace, true, NOW));
    assert_eq!(composer.call_count(), 2);
    assert_eq!(result.composer_calls, 2);
    assert_eq!(result.labels_status, "applied");
    assert!(result.composer_note.is_none());
    assert_eq!(snapshot.composer_labels.status, "applied");
    assert_eq!(snapshot.composer_labels.calls, 2);

    let prompts = composer.prompts();
    assert_eq!(prompts.len(), 2);
    let en_prompt = prompts
        .iter()
        .find(|prompt| prompt.contains("English (en)"))
        .expect("en prompt");
    assert!(en_prompt.contains("<untrusted_email"));
    assert!(en_prompt.contains(EN_SENTINEL));
    assert!(en_prompt.contains(&variation_id));
    assert!(!en_prompt.contains(AR_SENTINEL));
    assert!(!en_prompt.contains("مع التحية"));
    let ar_prompt = prompts
        .iter()
        .find(|prompt| prompt.contains("Arabic (ar)"))
        .expect("ar prompt");
    assert!(ar_prompt.contains(AR_SENTINEL));
    assert!(ar_prompt.contains(&ar_variation_id));
    assert!(!ar_prompt.contains(EN_SENTINEL));
    assert!(!ar_prompt.contains("Dear <PERSON"));
    for prompt in &prompts {
        for sentinel in [
            PRIVATE_RAW_SENTINEL,
            PRIVATE_FACT_SENTINEL,
            PRIVATE_NAME_SENTINEL,
            PRIVATE_LOCAL_SENTINEL,
            PRIVATE_EMAIL_SENTINEL,
            PRIVATE_ORG_SENTINEL,
            OWN_ADDRESS,
        ] {
            assert!(!prompt.contains(sentinel), "prompt leaked {sentinel}");
        }
        assert!(!prompt.contains('@'));
    }

    let updated_payment = snapshot
        .types
        .iter()
        .find(|entry| entry.id == "payment")
        .unwrap();
    let updated_en = updated_payment.languages.get("en").unwrap();
    assert_eq!(updated_en.when_used, "Used when settling client invoices.");
    let updated_variation = updated_en
        .variations
        .iter()
        .find(|item| item.id == variation_id)
        .unwrap();
    assert_eq!(updated_variation.name, "Swift invoice confirmation");
    assert_eq!(
        updated_variation.description,
        "Short formal payment note with a direct receipt request."
    );
    let updated_ar = updated_payment.languages.get("ar").unwrap();
    assert_eq!(
        updated_ar.when_used,
        "يستخدم لتأكيد دفع الفواتير مع العملاء."
    );
    let updated_ar_variation = updated_ar
        .variations
        .iter()
        .find(|item| item.id == ar_variation_id)
        .unwrap();
    assert_eq!(updated_ar_variation.name, "تأكيد سريع للفاتورة");
    // Scheduling labels updated too; untouched type content kept for other langs.
    let updated_scheduling = snapshot
        .types
        .iter()
        .find(|entry| entry.id == "scheduling")
        .unwrap();
    assert_eq!(
        updated_scheduling.languages.get("en").unwrap().when_used,
        "Used when agreeing a meeting time."
    );
    let pay_en_md =
        fs::read_to_string(workspace.join("profile/email_types/payment_en.md")).unwrap();
    assert!(pay_en_md.contains("When you use it: Used when settling client invoices."));
    assert!(pay_en_md.contains("Swift invoice confirmation"));
    let pay_ar_md =
        fs::read_to_string(workspace.join("profile/email_types/payment_ar.md")).unwrap();
    assert!(pay_ar_md.contains("يستخدم لتأكيد دفع الفواتير مع العملاء."));
    let weights_json: Value =
        serde_json::from_str(&fs::read_to_string(workspace.join(WEIGHTS_REL)).unwrap()).unwrap();
    assert!(
        weights_json["types"]["payment"]["en"]["variations"][variation_id.as_str()]["name"]
            .as_str()
            .unwrap()
            .contains("Swift invoice confirmation")
    );
    assert_no_private_leaks(&workspace, &snapshot);

    // Free-limit / 429 surfaces as a switchable Composer failure instead of
    // being swallowed by the deterministic fallback.
    let failing = FakeComposer::with_responses([free_limit_reply()]);
    match run_email_types(&failing, &paths, &workspace, true, NOW) {
        EmailTypesOutcome::Failure {
            code,
            can_switch_to_fallback,
            ..
        } => {
            assert_eq!(code, EmailTypesErrorCode::ComposerLimit);
            assert!(can_switch_to_fallback);
        }
        other => panic!("expected ComposerLimit failure, got: {other:?}"),
    }
    assert_eq!(failing.call_count(), 1);

    // Other Composer failures still degrade to deterministic labels.
    let unavailable = FakeComposer::with_responses([Err(ComposerFailure::SpawnFailed(
        "OpenCode spawn failed".to_string(),
    ))]);
    let (result, snapshot) = analyzed(run_email_types(&unavailable, &paths, &workspace, true, NOW));
    assert_eq!(unavailable.call_count(), 1);
    assert_eq!(result.labels_status, "fallback");
    assert_eq!(result.composer_calls, 1);
    assert!(result.composer_note.is_some());
    assert_eq!(snapshot.composer_labels.status, "fallback");
    assert_eq!(snapshot.composer_labels.calls, 1);
    assert!(snapshot.composer_labels.note.is_some());
    let payment = snapshot
        .types
        .iter()
        .find(|entry| entry.id == "payment")
        .unwrap();
    let deterministic_en = payment.languages.get("en").unwrap();
    assert_ne!(
        deterministic_en.when_used,
        "Used when settling client invoices."
    );
    let deterministic_variation = deterministic_en
        .variations
        .iter()
        .find(|item| item.id == variation_id)
        .unwrap();
    assert_ne!(deterministic_variation.name, "Swift invoice confirmation");
    assert_no_private_leaks(&workspace, &snapshot);

    // Malformed/unknown-id labels also fall back cleanly.
    let bad_reply = json!({
        "whenUsed": {"payment": "x"},
        "variations": {"payment__en__unknown-id": {"name": "Nope", "description": "Nope"}}
    })
    .to_string();
    let bad_labels = FakeComposer::with_responses([stream_reply(&bad_reply)]);
    let (result, snapshot) = analyzed(run_email_types(&bad_labels, &paths, &workspace, true, NOW));
    assert_eq!(result.labels_status, "fallback");
    assert_eq!(snapshot.composer_labels.status, "fallback");
    assert!(result.composer_note.is_some());
    let deterministic = snapshot
        .types
        .iter()
        .find(|entry| entry.id == "payment")
        .unwrap()
        .languages
        .get("en")
        .unwrap();
    assert_ne!(
        deterministic.when_used,
        "Used when settling client invoices."
    );
}

#[test]
fn signature_fallback_redacts_private_signature_lines_locally() {
    let harness = Harness::new("signature-fallback");
    let workspace = harness.workspace();
    write_setup(&workspace);
    write_private_sentinels(&workspace);
    // Overwrite identity sources with real-looking private signature lines.
    fs::write(
        workspace.join("data/private/maps/identity_sources.json"),
        json!({
            "schema": 1,
            "my_names": ["Synthetic Owner", PRIVATE_NAME_SENTINEL],
            "display_names": [PRIVATE_ORG_SENTINEL],
            "local_parts": [PRIVATE_LOCAL_SENTINEL],
            "signature_lines": [
                PRIVATE_NAME_SENTINEL,
                PRIVATE_ORG_SENTINEL,
                PRIVATE_EMAIL_SENTINEL,
                "مالك تجريبي"
            ],
            "domains": ["corp-synth.test"],
            "addresses": [OWN_ADDRESS],
            "own_addresses": [OWN_ADDRESS]
        })
        .to_string(),
    )
    .expect("identity");
    fs::write(
        workspace.join("data/private/maps/names.txt"),
        format!(
            "{PRIVATE_RAW_SENTINEL}\n{PRIVATE_NAME_SENTINEL}\n{PRIVATE_LOCAL_SENTINEL}\n{PRIVATE_ORG_SENTINEL}\n"
        ),
    )
    .expect("names");
    fs::write(
        workspace.join("data/private/maps/placeholder_map.json"),
        "{\"schema\":1,\"placeholders\":{}}\n",
    )
    .expect("map");
    let rows = [
        make_record(
            "em_learn_1",
            "en",
            "Invoice payment",
            "Please confirm the invoice payment and send the receipt.",
            "Dear <PERSON_1>,",
            "",
            None,
            None,
        ),
        make_record(
            "em_learn_2",
            "en",
            "Invoice payment",
            "Please confirm the invoice payment receipt.",
            "Dear <PERSON_1>,",
            "",
            None,
            None,
        ),
        make_record(
            "em_learn_3",
            "ar",
            "الفاتورة",
            "يرجى تأكيد دفع الفاتورة وإرسال الإيصال.",
            "تحية طيبة <PERSON_1>،",
            "",
            None,
            None,
        ),
    ];
    let text = rows
        .iter()
        .map(|row| serde_json::to_string(row).unwrap())
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    fs::write(workspace.join("data/safe/emails_redacted.jsonl"), text).unwrap();
    let paths = repo_pipeline_paths();
    let composer = FakeComposer::new();
    let (_, snapshot) = analyzed(run_email_types(&composer, &paths, &workspace, false, NOW));

    let sig_en = snapshot.signatures.get("en").expect("en signature");
    assert!(sig_en.found);
    assert_eq!(sig_en.source, "private_redacted");
    assert!(sig_en.template.contains("<ME>"));
    let sig_ar = snapshot.signatures.get("ar").expect("ar signature");
    assert!(sig_ar.found);
    assert_eq!(sig_ar.source, "private_redacted");
    assert!(sig_ar.template.contains("<ME>"));
    let file_en = fs::read_to_string(workspace.join(SIGNATURE_EN_REL)).unwrap();
    let file_ar = fs::read_to_string(workspace.join(SIGNATURE_AR_REL)).unwrap();
    assert!(file_en.contains("<ME>"));
    assert!(file_ar.contains("<ME>"));
    let combined = format!(
        "{}\n{}\n{}\n{}",
        serde_json::to_string(&snapshot).unwrap(),
        file_en,
        file_ar,
        fs::read_to_string(workspace.join(EMAIL_TYPES_STATE_REL)).unwrap()
    );
    for sentinel in [
        PRIVATE_RAW_SENTINEL,
        PRIVATE_NAME_SENTINEL,
        PRIVATE_ORG_SENTINEL,
        PRIVATE_LOCAL_SENTINEL,
        PRIVATE_EMAIL_SENTINEL,
        OWN_ADDRESS,
        "مالك تجريبي",
    ] {
        assert!(!combined.contains(sentinel), "leaked {sentinel}");
    }
    assert_no_private_leaks(&workspace, &snapshot);
}

#[test]
fn email_types_composer_labeling_routes_real_calls_by_active_provider_profile() {
    let harness = Harness::new("types-routing");
    let workspace = harness.workspace();
    write_setup(&workspace);
    write_dataset(&workspace, true);
    let paths = repo_pipeline_paths();
    let settings = InMemorySettingsStore::new();
    let key = "nvapi-types-routing-0123456789";
    let credentials = InMemoryCredentialStore::with_secret(key);
    let nim_body = serde_json::json!({
        "model": NIM_MODEL_ID,
        "choices": [{"message": {"role": "assistant", "content": "{}"}}],
        "usage": {"prompt_tokens": 10, "completion_tokens": 10}
    })
    .to_string();
    let http = FakeHttpTransport::with_responses([Ok(HttpResponse {
        status: 200,
        body: nim_body,
    })]);
    let free = FakeComposer::with_responses([stream_reply("{}"), stream_reply("{}")]);
    let routed = RoutedComposer::new(&settings, &credentials, &http, &free);

    assert!(matches!(
        run_email_types(&routed, &paths, &workspace, true, NOW),
        EmailTypesOutcome::Analyzed { .. }
    ));
    assert_eq!(free.call_count(), 1);
    assert_eq!(http.call_count(), 0);

    activate_provider_profile(NIM_PROFILE_ID, &settings, &credentials).expect("switch to NIM");
    assert!(matches!(
        run_email_types(&routed, &paths, &workspace, true, NOW),
        EmailTypesOutcome::Analyzed { .. }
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
    assert!(prompt.contains("Email type and variation labels"));
    assert!(!request.body.contains(key));

    activate_provider_profile(FREE_PROFILE_ID, &settings, &credentials).expect("switch back");
    assert!(matches!(
        run_email_types(&routed, &paths, &workspace, true, NOW),
        EmailTypesOutcome::Analyzed { .. }
    ));
    assert_eq!(free.call_count(), 2);
    assert_eq!(http.call_count(), 1);
}

#[test]
fn error_states_corrupt_state_and_empty_snapshot_are_clear() {
    let harness = Harness::new("errors");
    let paths = repo_pipeline_paths();
    let composer = FakeComposer::new();

    // Missing workspace.
    let missing = run_email_types(&composer, &paths, &harness.root.join("missing"), false, NOW);
    assert_eq!(failure_code(missing), EmailTypesErrorCode::WorkspaceMissing);

    // Empty workspace -> no_emails.
    let workspace = harness.workspace();
    let empty = run_email_types(&composer, &paths, &workspace, false, NOW);
    assert_eq!(failure_code(empty), EmailTypesErrorCode::NoEmails);

    // Snapshot before analysis is a clean empty state.
    let snapshot = get_email_types_snapshot(&workspace);
    assert!(!snapshot.has_state);
    assert!(snapshot.problem.is_none());
    assert!(snapshot.types.is_empty());
    assert_eq!(snapshot.total_emails, 0);
    assert!(!snapshot.weights.has_file);
    assert!(!snapshot.signatures.get("en").unwrap().found);
    assert_eq!(snapshot.reply_type_map.len(), 6);

    // Corrupt state -> readable problem, nothing fabricated.
    fs::write(workspace.join(EMAIL_TYPES_STATE_REL), "{not valid json").unwrap();
    let corrupt = get_email_types_snapshot(&workspace);
    assert!(!corrupt.has_state);
    assert!(corrupt.problem.is_some());
    assert!(corrupt.types.is_empty());

    // Missing bundle -> clear missing_bundle failure.
    let fake_paths = PipelinePaths::new(harness.root.join("no-pipeline"));
    let outcome = run_email_types(&composer, &fake_paths, &workspace, false, NOW);
    match outcome {
        EmailTypesOutcome::Failure { code, message, .. } => {
            assert_eq!(code, EmailTypesErrorCode::MissingBundle);
            assert!(!message.trim().is_empty());
        }
        other => panic!("expected failure, got {other:?}"),
    }
}
