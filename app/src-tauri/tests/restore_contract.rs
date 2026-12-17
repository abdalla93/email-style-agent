//! Workflow-seam contract tests for Restore + clipboard (ticket 16).
//!
//! Uses a temporary Workspace, the real embedded CPython 3.13.17 interpreter
//! (context redaction, Voice/Fact checks, Answer Bank fact extraction), a
//! FakeComposer for the Draft calls, and a FakeClipboard adapter. Asserts:
//! - per-placeholder candidates are scoped to the Draft's Recipient Alias with
//!   provenance, and cross-alias sentinel real values never appear;
//! - preview/copy/save never call the Composer, build prompts, or write Safe
//!   Zone / drafts / feedback files;
//! - copy hands the exact restored text to the clipboard fake;
//! - save writes only under data/private/restored/;
//! - empty-candidate placeholders are marked manual-fill and copying with
//!   placeholders intact still succeeds;
//! - real values never appear in the main Draft snapshot, drafts/, feedback/,
//!   data/safe/, profile/, or non-private workspace files.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use email_style_agent_lib::answer_bank::{AnswerBankOutcome, run_answer_bank_extraction};
use email_style_agent_lib::composer::RawComposerOutput;
use email_style_agent_lib::draft::{
    Draft, DraftOutcome, DraftRequestInput, generate_draft, get_draft_snapshot,
};
use email_style_agent_lib::index::EmbedderMode;
use email_style_agent_lib::pipeline::{PipelineMode, PipelinePaths, resolve_pipeline_root};
use email_style_agent_lib::restore::{
    RestoreCopyOutcome, RestoreErrorCode, RestorePreviewOutcome, RestoreSaveOutcome,
    RestoreSelection, RestoreSnapshotOutcome, copy_restore, get_restore_snapshot, preview_restore,
    save_restore,
};
use email_style_agent_lib::testing::{FakeClipboard, FakeComposer, FakeResponse};
use serde_json::{Value, json};

static COUNTER: AtomicU64 = AtomicU64::new(0);

const NOW: &str = "2026-12-15T12:00:00Z";

// Private Zone real-value sentinels (allowed only in Private Zone mappings/
// facts/restored files and in Restore command responses).
const ALPHA_AMOUNT_REAL: &str = "4,501 EGP";
const ALPHA_DATE_REAL: &str = "17 March 2027";
const ALPHA_PERSON_REAL: &str = "Zayd Alpha";
const BETA_AMOUNT_REAL: &str = "9,901 EGP";
const BETA_DATE_REAL: &str = "21 April 2027";
const BETA_PERSON_REAL: &str = "Layla Beta";
const OWN_NAME_REAL: &str = "Mira Hanna";
const RAW_SENTINEL: &str = "PRIVATE-RAW-SENTINEL-1616";
const EXISTING_FACT_SENTINEL: &str = "EXISTING-FACT-SENTINEL-1617";

const ALL_PRIVATE_SENTINELS: [&str; 9] = [
    ALPHA_AMOUNT_REAL,
    ALPHA_DATE_REAL,
    ALPHA_PERSON_REAL,
    BETA_AMOUNT_REAL,
    BETA_DATE_REAL,
    BETA_PERSON_REAL,
    OWN_NAME_REAL,
    RAW_SENTINEL,
    EXISTING_FACT_SENTINEL,
];

const ALPHA_SENTINELS: [&str; 3] = [ALPHA_AMOUNT_REAL, ALPHA_DATE_REAL, ALPHA_PERSON_REAL];
const BETA_SENTINELS: [&str; 3] = [BETA_AMOUNT_REAL, BETA_DATE_REAL, BETA_PERSON_REAL];

const SIGNATURE_EN: &str = "Best,\n<ME>";

struct Harness {
    root: PathBuf,
}

impl Harness {
    fn new(label: &str) -> Self {
        let root = std::env::temp_dir()
            .join("email-style-agent-restore-tests")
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
            "data/private/restored",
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
    alias: &str,
    category: &str,
    greeting: &str,
    body: &str,
    source_id: &str,
) -> Value {
    json!({
        "id": id,
        "thread_id": format!("thr_{id}"),
        "date": date,
        "language": "en",
        "type": "payment",
        "recipient_category": category,
        "recipient_alias": alias,
        "tone": "neutral",
        "subject": "Synthetic invoice subject",
        "greeting": greeting,
        "body": body,
        "signoff": "Best,",
        "is_reply": false,
        "incoming_text": "",
        "length_words": body.split_whitespace().count(),
        "source_id": source_id
    })
}

fn seed_workspace(workspace: &Path) {
    // Setup profile used by local context redaction.
    write_json(
        &workspace.join("profile/setup_state.json"),
        &json!({
            "stage": "complete",
            "status": "completed",
            "timestamp": NOW,
            "workspacePath": workspace.to_string_lossy(),
            "displayNames": {"latin": OWN_NAME_REAL, "arabic": ""},
            "addresses": ["owner@corp-synth.test"],
            "syncOverride": false,
            "syncRoot": null
        }),
    );

    fs::write(
        workspace.join("data/private/raw/secret.eml"),
        format!("From: hidden@example.org\r\nSubject: {RAW_SENTINEL}\r\n\r\n{RAW_SENTINEL}\r\n"),
    )
    .expect("raw sentinel");
    fs::write(workspace.join("data/private/maps/names.txt"), "").expect("names map");

    write_json(
        &workspace.join("data/private/maps/placeholder_map.json"),
        &json!({
            "schema": 1,
            "placeholders": {
                "<AMOUNT_1>": {"kind": "amount", "real": ALPHA_AMOUNT_REAL},
                "<DATE_1>": {"kind": "date", "real": ALPHA_DATE_REAL},
                "<PERSON_1>": {"kind": "person", "real": ALPHA_PERSON_REAL},
                "<AMOUNT_2>": {"kind": "amount", "real": BETA_AMOUNT_REAL},
                "<DATE_2>": {"kind": "date", "real": BETA_DATE_REAL},
                "<PERSON_2>": {"kind": "person", "real": BETA_PERSON_REAL},
                "<ME>": {"kind": "person", "real": [OWN_NAME_REAL]}
            }
        }),
    );
    write_json(
        &workspace.join("data/private/facts.json"),
        &json!({"existingFact": EXISTING_FACT_SENTINEL}),
    );

    // Learning records for two Recipient Aliases: every placeholder is used
    // with exactly one alias, so cross-alias values must stay hidden.
    let records = vec![
        make_record(
            "em_alpha_1",
            "2026-09-10T09:30:00+00:00",
            "rcpt_alpha",
            "client",
            "Hi <PERSON_1>,",
            "The quote for the project is <AMOUNT_1>. The deadline is <DATE_1>. Please coordinate with <PERSON_1> on the onboarding.",
            "src_outlook_0001",
        ),
        make_record(
            "em_alpha_2",
            "2026-11-20T09:30:00+00:00",
            "rcpt_alpha",
            "client",
            "Hi <PERSON_1>,",
            "The quote for the project is <AMOUNT_1>. The deadline is <DATE_1>. Please coordinate with <PERSON_1> on the onboarding.",
            "src_outlook_0001",
        ),
        make_record(
            "em_beta_1",
            "2026-10-01T09:30:00+00:00",
            "rcpt_beta",
            "vendor",
            "Hi <PERSON_2>,",
            "The quote for the project is <AMOUNT_2>. The deadline is <DATE_2>. Please coordinate with <PERSON_2> on the onboarding.",
            "src_outlook_0002",
        ),
        make_record(
            "em_beta_2",
            "2026-11-15T09:30:00+00:00",
            "rcpt_beta",
            "vendor",
            "Hi <PERSON_2>,",
            "The quote for the project is <AMOUNT_2>. The deadline is <DATE_2>. Please coordinate with <PERSON_2> on the onboarding.",
            "src_outlook_0002",
        ),
    ];
    write_jsonl(&workspace.join("data/safe/emails_redacted.jsonl"), &records);
    write_jsonl(&workspace.join("data/safe/holdout_redacted.jsonl"), &[]);

    fs::write(
        workspace.join("profile/style_en.md"),
        "# Style Profile (English)\nDirect and concise.\n",
    )
    .expect("style en");
    fs::write(
        workspace.join("profile/email_types/payment_en.md"),
        "# Email type: payment (en)\nInvoice notes.\n",
    )
    .expect("type en");
    fs::write(
        workspace.join("profile/recipients.md"),
        "# Recipient Categories\n- client: direct.\n- vendor: formal.\n",
    )
    .expect("recipients md");
    write_json(
        &workspace.join("profile/recipients_state.json"),
        &json!({
            "schema": 1,
            "categoryMap": {},
            "aliases": {
                "rcpt_alpha": {"category": "client", "status": "ok", "confidence": "high"},
                "rcpt_beta": {"category": "vendor", "status": "ok", "confidence": "medium"}
            },
            "categories": [
                {"label": "client", "aliases": ["rcpt_alpha"], "aliasCount": 1, "emailCount": 2},
                {"label": "vendor", "aliases": ["rcpt_beta"], "aliasCount": 1, "emailCount": 2}
            ]
        }),
    );
    write_json(
        &workspace.join("profile/people.json"),
        &json!({"schema": 1, "people": {}}),
    );
    fs::write(
        workspace.join("profile/avoid_phrases.txt"),
        "I hope this email finds you well\nPlease do not hesitate to reach out\n",
    )
    .expect("avoid phrases");
    fs::write(
        workspace.join("profile/signature_en.txt"),
        format!("{SIGNATURE_EN}\n"),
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
                            "count": 4,
                            "share": 1.0,
                            "thin": true,
                            "whenUsed": "Payment emails.",
                            "markdownPath": "profile/email_types/payment_en.md",
                            "variations": [
                                {"id": "payment__en__v1", "name": "Short casual note", "description": "Short casual note description.", "share": 0.5, "count": 2, "skeleton": "Hi -> plain -> Best", "lengthP10": 8, "lengthP90": 70, "exampleIds": ["em_alpha_1"]},
                                {"id": "payment__en__v2", "name": "Standard formal note", "description": "Standard formal note description.", "share": 0.3, "count": 1, "skeleton": "Hi -> plain -> Best", "lengthP10": 8, "lengthP90": 70, "exampleIds": ["em_alpha_2"]},
                                {"id": "payment__en__v3", "name": "Detailed note", "description": "Detailed note description.", "share": 0.2, "count": 1, "skeleton": "Hi -> plain -> Best", "lengthP10": 8, "lengthP90": 70, "exampleIds": ["em_beta_1"]}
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
                        "totalEmails": 4,
                        "variations": {
                            "payment__en__v1": {"name": "Short casual note", "weight": 0.5, "observedShare": 0.5, "count": 2, "picks": 0, "recipientCategories": {}},
                            "payment__en__v2": {"name": "Standard formal note", "weight": 0.3, "observedShare": 0.3, "count": 1, "picks": 0, "recipientCategories": {}},
                            "payment__en__v3": {"name": "Detailed note", "weight": 0.2, "observedShare": 0.2, "count": 1, "picks": 0, "recipientCategories": {}}
                        }
                    }
                }
            }
        }),
    );
}

fn run_answer_bank(paths: &PipelinePaths, workspace: &Path) {
    match run_answer_bank_extraction(paths, workspace, NOW) {
        AnswerBankOutcome::Extracted { .. } => {}
        other => panic!("expected Answer Bank extraction, got {other:?}"),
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

fn compose_reply(subjects: &[&str; 3], bodies: &[&str; 3]) -> String {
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

fn alpha_reply() -> String {
    compose_reply(
        &[
            "Quote <AMOUNT_1> for <PERSON_1>",
            "Signed copy request",
            "Timeline confirmation",
        ],
        &[
            "Hi <PERSON_1>,\n\nThe quote for the project is <AMOUNT_1> and the deadline is <DATE_1>. Please coordinate with <PERSON_1> on the onboarding and keep <PERSON_2> informed. Use [DATE_9] as a reminder.\n\nBest,",
            "Hi <PERSON_1>,\n\nCould you send over the signed copy when you have a moment? The finance team needs it for filing this quarter.\n\nBest,",
            "Hi <PERSON_1>,\n\nThank you for the update. The timeline works for us and the agreed scope is clear for the team.\n\nBest,",
        ],
    )
}

fn beta_reply() -> String {
    compose_reply(
        &[
            "Quote <AMOUNT_2> for <PERSON_2>",
            "Signed copy request",
            "Timeline confirmation",
        ],
        &[
            "Hi <PERSON_2>,\n\nThe quote for the project is <AMOUNT_2> and the deadline is <DATE_2>. Please coordinate with <PERSON_2> on the onboarding and keep <PERSON_1> informed. Use [TIME_9] as a reminder.\n\nBest,",
            "Hi <PERSON_2>,\n\nCould you send over the signed copy when you have a moment? The finance team needs it for filing this quarter.\n\nBest,",
            "Hi <PERSON_2>,\n\nThank you for the update. The timeline works for us and the agreed scope is clear for the team.\n\nBest,",
        ],
    )
}

fn generated(outcome: DraftOutcome) -> Draft {
    match outcome {
        DraftOutcome::Generated { draft, .. } => draft,
        other => panic!("expected Generated outcome, got {other:?}"),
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

fn tree_snapshot(workspace: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut files = Vec::new();
    walk_files(workspace, &mut files);
    let mut map = BTreeMap::new();
    for file in files {
        let relative = file
            .strip_prefix(workspace)
            .expect("relative")
            .to_string_lossy()
            .replace('\\', "/");
        map.insert(relative, fs::read(&file).unwrap_or_default());
    }
    map
}

fn non_private_text(workspace: &Path) -> String {
    let private = workspace.join("data/private");
    // profile/setup_state.json is the user's own setup input (display names
    // and addresses collected by the wizard), not a derived/learning artifact.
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

fn private_restored_text(workspace: &Path) -> String {
    let mut files = Vec::new();
    walk_files(&workspace.join("data/private/restored"), &mut files);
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

fn snapshot_of(outcome: RestoreSnapshotOutcome) -> email_style_agent_lib::restore::RestoreSnapshot {
    match outcome {
        RestoreSnapshotOutcome::Snapshot { snapshot } => snapshot,
        other => panic!("expected Restore Snapshot, got {other:?}"),
    }
}

fn preview_of(outcome: RestorePreviewOutcome) -> email_style_agent_lib::restore::RestorePreview {
    match outcome {
        RestorePreviewOutcome::Previewed { preview } => preview,
        other => panic!("expected Restore Previewed, got {other:?}"),
    }
}

fn selection(placeholder: &str, value: &str) -> RestoreSelection {
    RestoreSelection {
        placeholder: placeholder.to_string(),
        value: value.to_string(),
    }
}

struct RestoreFixture {
    harness: Harness,
    workspace: PathBuf,
    composer: FakeComposer,
    draft_alpha: Draft,
    draft_beta: Draft,
}

impl RestoreFixture {
    fn build(label: &str) -> Self {
        let harness = Harness::new(label);
        let workspace = harness.workspace();
        seed_workspace(&workspace);
        let paths = repo_pipeline_paths();
        run_answer_bank(&paths, &workspace);

        let composer = FakeComposer::with_responses([
            composer_text(&alpha_reply()),
            composer_text(&beta_reply()),
        ]);
        let alpha_input = DraftRequestInput {
            draft_type: "payment".to_string(),
            language: "en".to_string(),
            recipient: "rcpt_alpha".to_string(),
            context: format!(
                "tell the client the quote for the project is {ALPHA_AMOUNT_REAL} and the deadline is {ALPHA_DATE_REAL}; coordinate with {ALPHA_PERSON_REAL}."
            ),
            context_send_as_typed: false,
            accepted_suggestions: Vec::new(),
        };
        let draft_alpha = generated(generate_draft(
            &composer,
            &paths,
            &workspace,
            &alpha_input,
            EmbedderMode::Fake,
            None,
            NOW,
        ));
        let beta_input = DraftRequestInput {
            draft_type: "payment".to_string(),
            language: "en".to_string(),
            recipient: "rcpt_beta".to_string(),
            context: format!(
                "tell the vendor the quote for the project is {BETA_AMOUNT_REAL} and the deadline is {BETA_DATE_REAL}; coordinate with {BETA_PERSON_REAL}."
            ),
            context_send_as_typed: false,
            accepted_suggestions: Vec::new(),
        };
        let draft_beta = generated(generate_draft(
            &composer,
            &paths,
            &workspace,
            &beta_input,
            EmbedderMode::Fake,
            None,
            NOW,
        ));
        assert_eq!(
            composer.call_count(),
            2,
            "only the two Draft generations call the Composer"
        );
        Self {
            harness,
            workspace,
            composer,
            draft_alpha,
            draft_beta,
        }
    }
}

#[test]
fn same_alias_candidates_with_provenance_preview_copy_save_and_no_composer_or_safe_zone_writes() {
    let fixture = RestoreFixture::build("restore-flow");
    let workspace = &fixture.workspace;

    // Facts came from the real answer_bank.py through the embedded interpreter.
    let facts_text = fs::read_to_string(workspace.join("data/private/facts.json")).unwrap();
    assert!(facts_text.contains(ALPHA_AMOUNT_REAL));
    assert!(facts_text.contains(ALPHA_DATE_REAL));
    assert!(facts_text.contains(ALPHA_PERSON_REAL));
    assert!(facts_text.contains(BETA_AMOUNT_REAL));
    assert!(facts_text.contains(BETA_DATE_REAL));
    assert!(facts_text.contains(BETA_PERSON_REAL));
    let facts: Value = serde_json::from_str(&facts_text).unwrap();
    assert!(facts["answerBank"].is_object());
    assert_eq!(facts["existingFact"], EXISTING_FACT_SENTINEL);

    let prompts_before = fixture.composer.prompts();
    let call_count_before = fixture.composer.call_count();

    // Snapshot is read-only.
    let before_snapshot = tree_snapshot(workspace);
    let snapshot_alpha = snapshot_of(get_restore_snapshot(workspace, &fixture.draft_alpha.id));
    assert_eq!(
        tree_snapshot(workspace),
        before_snapshot,
        "snapshot wrote files"
    );
    assert_eq!(snapshot_alpha.draft_id, fixture.draft_alpha.id);
    assert_eq!(
        snapshot_alpha.recipient_alias.as_deref(),
        Some("rcpt_alpha")
    );
    assert_eq!(snapshot_alpha.options.len(), 3);

    let option_one = &snapshot_alpha.options[0];
    let placeholder = |token: &str| {
        option_one
            .placeholders
            .iter()
            .find(|item| item.placeholder == token)
            .unwrap_or_else(|| {
                panic!(
                    "missing placeholder {token} in {:?}",
                    option_one.placeholders
                )
            })
    };

    // Same-alias candidates with provenance: Answer Bank facts + placeholder
    // map usage + this Draft's request context all resolve to alias A values.
    let person_alpha = placeholder("<PERSON_1>");
    assert!(!person_alpha.manual_fill);
    let candidate = person_alpha
        .candidates
        .iter()
        .find(|candidate| candidate.value == ALPHA_PERSON_REAL)
        .expect("alpha person candidate");
    assert!(!candidate.provenance.is_empty());
    assert!(
        candidate.provenance.contains("Saved answer"),
        "{}",
        candidate.provenance
    );
    assert!(
        candidate.provenance.contains("Placeholder mapping"),
        "{}",
        candidate.provenance
    );
    assert!(
        candidate.provenance.contains("Draft's request"),
        "{}",
        candidate.provenance
    );
    assert!(candidate.entry_id.is_some());
    assert!(
        candidate.last_used.starts_with("2026-11-20"),
        "{}",
        candidate.last_used
    );
    assert!(candidate.count >= 2);

    let amount_alpha = placeholder("<AMOUNT_1>");
    assert_eq!(
        amount_alpha
            .candidates
            .iter()
            .filter(|candidate| candidate.value == ALPHA_AMOUNT_REAL)
            .count(),
        1,
        "same value from multiple sources is merged into one candidate"
    );
    assert!(
        amount_alpha
            .candidates
            .iter()
            .any(|candidate| candidate.value == ALPHA_AMOUNT_REAL
                && candidate.source == "draft_request"
                && candidate.provenance.contains("Saved answer"))
    );
    let date_alpha = placeholder("<DATE_1>");
    assert!(
        date_alpha
            .candidates
            .iter()
            .any(|candidate| candidate.value == ALPHA_DATE_REAL)
    );

    // Own name is available for <ME> from the Private Zone mapping.
    let own_name = placeholder("<ME>");
    assert!(
        own_name
            .candidates
            .iter()
            .any(|candidate| candidate.value == OWN_NAME_REAL && candidate.source == "own_name")
    );

    // Cross-alias placeholder <PERSON_2> is manual-fill for alias A even though
    // the placeholder map has a real value used with alias B.
    let person_beta_cross = placeholder("<PERSON_2>");
    assert!(person_beta_cross.candidates.is_empty());
    assert!(person_beta_cross.manual_fill);
    assert!(placeholder("[DATE_9]").manual_fill);
    assert!(placeholder("[DATE_9]").candidates.is_empty());

    let snapshot_alpha_json = serde_json::to_string(&snapshot_alpha).unwrap();
    assert!(snapshot_alpha_json.contains(ALPHA_AMOUNT_REAL));
    assert_absent(
        &snapshot_alpha_json,
        &BETA_SENTINELS,
        "alias A Restore snapshot",
    );

    // Alias B snapshot: same-alias beta candidates only; no alpha values even
    // though the beta Draft mentions <PERSON_1>.
    let snapshot_beta = snapshot_of(get_restore_snapshot(workspace, &fixture.draft_beta.id));
    assert_eq!(snapshot_beta.recipient_alias.as_deref(), Some("rcpt_beta"));
    let beta_option_one = &snapshot_beta.options[0];
    let beta_placeholder = |token: &str| {
        beta_option_one
            .placeholders
            .iter()
            .find(|item| item.placeholder == token)
            .unwrap_or_else(|| panic!("missing beta placeholder {token}"))
    };
    assert!(
        beta_placeholder("<AMOUNT_2>")
            .candidates
            .iter()
            .any(|candidate| candidate.value == BETA_AMOUNT_REAL)
    );
    assert!(
        beta_placeholder("<DATE_2>")
            .candidates
            .iter()
            .any(|candidate| candidate.value == BETA_DATE_REAL)
    );
    assert!(
        beta_placeholder("<PERSON_2>")
            .candidates
            .iter()
            .any(|candidate| candidate.value == BETA_PERSON_REAL)
    );
    let beta_cross = beta_placeholder("<PERSON_1>");
    assert!(beta_cross.candidates.is_empty());
    assert!(beta_cross.manual_fill);
    let snapshot_beta_json = serde_json::to_string(&snapshot_beta).unwrap();
    assert_absent(
        &snapshot_beta_json,
        &ALPHA_SENTINELS,
        "alias B Restore snapshot",
    );
    assert_eq!(
        tree_snapshot(workspace),
        before_snapshot,
        "snapshot wrote files"
    );

    // Preview: choosing values updates the local app-only preview; no writes,
    // no Composer calls/prompts.
    let selections = vec![
        selection("<PERSON_1>", ALPHA_PERSON_REAL),
        selection("<AMOUNT_1>", ALPHA_AMOUNT_REAL),
        selection("<DATE_1>", ALPHA_DATE_REAL),
        selection("<ME>", OWN_NAME_REAL),
    ];
    let preview = preview_of(preview_restore(
        workspace,
        &fixture.draft_alpha.id,
        1,
        &selections,
    ));
    assert!(preview.subject.contains(ALPHA_PERSON_REAL));
    assert!(preview.body.contains(ALPHA_AMOUNT_REAL));
    assert!(preview.body.contains(ALPHA_DATE_REAL));
    assert!(preview.body.contains(OWN_NAME_REAL));
    assert!(!preview.body.contains("<PERSON_1>"));
    assert!(!preview.body.contains("<AMOUNT_1>"));
    // Unselected placeholders stay intact and are still reported.
    assert!(
        preview
            .remaining_placeholders
            .contains(&"<PERSON_2>".to_string())
    );
    assert!(
        preview
            .remaining_placeholders
            .contains(&"[DATE_9]".to_string())
    );
    assert!(
        !preview
            .remaining_placeholders
            .contains(&"<PERSON_1>".to_string())
    );
    assert!(preview.manual_fill.contains(&"<PERSON_2>".to_string()));
    assert!(preview.manual_fill.contains(&"[DATE_9]".to_string()));
    assert!(preview.text.starts_with("Subject: "));
    assert!(preview.text.contains(ALPHA_AMOUNT_REAL));
    assert_eq!(fixture.composer.call_count(), call_count_before);
    assert_eq!(fixture.composer.prompts(), prompts_before);
    assert_eq!(
        tree_snapshot(workspace),
        before_snapshot,
        "preview wrote files"
    );

    // Cross-alias/arbitrary selections are rejected without leaking values.
    let bad = copy_restore(
        &FakeClipboard::new(),
        workspace,
        &fixture.draft_alpha.id,
        1,
        &[selection("<PERSON_2>", BETA_PERSON_REAL)],
    );
    match bad {
        RestoreCopyOutcome::Failure {
            code,
            title,
            message,
            hint,
        } => {
            assert_eq!(code, RestoreErrorCode::InvalidSelection);
            let serialized = format!("{title} {message} {hint}");
            assert_absent(&serialized, &[BETA_PERSON_REAL], "invalid selection error");
        }
        other => panic!("expected InvalidSelection failure, got {other:?}"),
    }
    let bad = preview_restore(
        workspace,
        &fixture.draft_alpha.id,
        1,
        &[selection("<PERSON_1>", "Arbitrary Other Value")],
    );
    assert!(matches!(
        bad,
        RestorePreviewOutcome::Failure {
            code: RestoreErrorCode::InvalidSelection,
            ..
        }
    ));

    // Clipboard copy: fake receives the exact combined restored text.
    let clipboard = FakeClipboard::new();
    let copied = copy_restore(
        &clipboard,
        workspace,
        &fixture.draft_alpha.id,
        1,
        &selections,
    );
    match copied {
        RestoreCopyOutcome::Copied {
            preview: copied_preview,
            clipboard: label,
        } => {
            assert_eq!(copied_preview, preview);
            assert_eq!(label, "test clipboard");
        }
        other => panic!("expected Copied, got {other:?}"),
    }
    assert_eq!(clipboard.call_count(), 1);
    assert_eq!(clipboard.text().as_deref(), Some(preview.text.as_str()));
    assert_eq!(fixture.composer.call_count(), call_count_before);
    assert_eq!(fixture.composer.prompts(), prompts_before);
    assert_eq!(
        tree_snapshot(workspace),
        before_snapshot,
        "copy wrote files"
    );

    // Save: only the Private Zone restored file is added; everything else is
    // byte-identical; saved text is exact.
    let saved = save_restore(workspace, &fixture.draft_alpha.id, 1, &selections, NOW);
    let (saved_path, saved_at, saved_preview) = match saved {
        RestoreSaveOutcome::Saved {
            preview,
            path,
            saved_at,
        } => (path, saved_at, preview),
        other => panic!("expected Saved, got {other:?}"),
    };
    assert_eq!(saved_at, NOW);
    assert_eq!(saved_preview, preview);
    assert_eq!(
        saved_path,
        format!(
            "data/private/restored/{}_option_1.txt",
            fixture.draft_alpha.id
        )
    );
    let saved_file = workspace.join(&saved_path);
    assert!(saved_file.is_file());
    assert_eq!(fs::read_to_string(&saved_file).unwrap(), preview.text);
    let after_save = tree_snapshot(workspace);
    for (path, bytes) in &before_snapshot {
        assert_eq!(
            after_save.get(path),
            Some(bytes),
            "existing file changed during save: {path}"
        );
    }
    let added: Vec<&String> = after_save
        .keys()
        .filter(|path| !before_snapshot.contains_key(*path))
        .collect();
    assert_eq!(added, vec![&saved_path]);

    // No Composer call or prompt happened during preview/copy/save.
    assert_eq!(fixture.composer.call_count(), call_count_before);
    assert_eq!(fixture.composer.prompts(), prompts_before);

    // Restored file is in the Private Zone and contains real values for the
    // user; the main Draft view, drafts/, feedback/, data/safe/, profile/ and
    // every other non-private file still contain no real values.
    assert!(private_restored_text(workspace).contains(ALPHA_AMOUNT_REAL));
    let draft_snapshot_json = serde_json::to_string(&get_draft_snapshot(workspace)).unwrap();
    assert_absent(
        &draft_snapshot_json,
        &ALL_PRIVATE_SENTINELS,
        "main Draft snapshot",
    );
    let non_private = non_private_text(workspace);
    assert_absent(
        &non_private,
        &ALL_PRIVATE_SENTINELS,
        "non-private workspace files",
    );
    let pending = fs::read_to_string(workspace.join("feedback/pending.json")).unwrap();
    assert_absent(&pending, &ALL_PRIVATE_SENTINELS, "feedback/pending.json");
}

#[test]
fn manual_fill_placeholders_can_be_copied_and_saved_with_placeholders_intact() {
    let fixture = RestoreFixture::build("restore-manual");
    let workspace = &fixture.workspace;
    let snapshot = snapshot_of(get_restore_snapshot(workspace, &fixture.draft_alpha.id));
    let option = &snapshot.options[0];
    assert!(
        option
            .placeholders
            .iter()
            .any(|item| item.placeholder == "<PERSON_2>" && item.manual_fill)
    );
    assert!(
        option
            .placeholders
            .iter()
            .any(|item| item.placeholder == "[DATE_9]" && item.manual_fill)
    );
    assert!(
        snapshot
            .notes
            .iter()
            .any(|note| note.contains("Manual fill"))
    );

    let before = tree_snapshot(workspace);
    let preview = preview_of(preview_restore(workspace, &fixture.draft_alpha.id, 1, &[]));
    assert!(preview.body.contains("<PERSON_1>"));
    assert!(preview.body.contains("<PERSON_2>"));
    assert!(preview.body.contains("[DATE_9]"));
    assert_eq!(
        preview.remaining_placeholders,
        vec![
            "<AMOUNT_1>".to_string(),
            "<PERSON_1>".to_string(),
            "<DATE_1>".to_string(),
            "<PERSON_2>".to_string(),
            "[DATE_9]".to_string(),
            "<ME>".to_string(),
        ]
    );
    assert!(preview.manual_fill.contains(&"<PERSON_2>".to_string()));
    assert!(preview.manual_fill.contains(&"[DATE_9]".to_string()));
    assert!(!preview.manual_fill.contains(&"<PERSON_1>".to_string()));

    let clipboard = FakeClipboard::new();
    match copy_restore(&clipboard, workspace, &fixture.draft_alpha.id, 1, &[]) {
        RestoreCopyOutcome::Copied {
            preview: copied,
            clipboard: label,
        } => {
            assert_eq!(copied, preview);
            assert_eq!(label, "test clipboard");
        }
        other => panic!("expected Copied with placeholders intact, got {other:?}"),
    }
    assert_eq!(clipboard.text().as_deref(), Some(preview.text.as_str()));
    assert!(preview.text.contains("<PERSON_1>"));
    assert_eq!(tree_snapshot(workspace), before, "copy wrote files");

    match save_restore(workspace, &fixture.draft_alpha.id, 1, &[], NOW) {
        RestoreSaveOutcome::Saved { path, .. } => {
            let saved = fs::read_to_string(workspace.join(path)).unwrap();
            assert_eq!(saved, preview.text);
            assert!(saved.contains("<PERSON_2>"));
        }
        other => panic!("expected Saved with placeholders intact, got {other:?}"),
    }
    assert_eq!(fixture.composer.call_count(), 2);
}

#[test]
fn clipboard_failure_and_error_states_are_clear_and_leak_nothing() {
    let fixture = RestoreFixture::build("restore-errors");
    let workspace = &fixture.workspace;
    let before = tree_snapshot(workspace);

    // Clipboard adapter failure is reported without echoing restored text.
    let clipboard = FakeClipboard::with_failure("simulated clipboard lock");
    let outcome = copy_restore(
        &clipboard,
        workspace,
        &fixture.draft_alpha.id,
        1,
        &[selection("<AMOUNT_1>", ALPHA_AMOUNT_REAL)],
    );
    match outcome {
        RestoreCopyOutcome::Failure {
            code,
            title,
            message,
            hint,
        } => {
            assert_eq!(code, RestoreErrorCode::ClipboardFailed);
            assert!(title.contains("Clipboard"));
            let serialized = format!("{title} {message} {hint}");
            assert_absent(&serialized, &ALL_PRIVATE_SENTINELS, "clipboard failure");
        }
        other => panic!("expected ClipboardFailed, got {other:?}"),
    }
    assert_eq!(clipboard.call_count(), 0);
    assert_eq!(tree_snapshot(workspace), before);

    // Missing workspace.
    let missing_ws = fixture.harness.root.join("MissingWorkspace");
    assert!(matches!(
        get_restore_snapshot(&missing_ws, &fixture.draft_alpha.id),
        RestoreSnapshotOutcome::Failure {
            code: RestoreErrorCode::WorkspaceMissing,
            ..
        }
    ));

    // Invalid draft id (path traversal) and missing draft.
    assert!(matches!(
        get_restore_snapshot(workspace, "../evil"),
        RestoreSnapshotOutcome::Failure {
            code: RestoreErrorCode::InvalidDraftId,
            ..
        }
    ));
    assert!(matches!(
        get_restore_snapshot(workspace, "draft_missing"),
        RestoreSnapshotOutcome::Failure {
            code: RestoreErrorCode::DraftNotFound,
            ..
        }
    ));

    // Option index out of range.
    assert!(matches!(
        preview_restore(workspace, &fixture.draft_alpha.id, 9, &[]),
        RestorePreviewOutcome::Failure {
            code: RestoreErrorCode::InvalidOption,
            ..
        }
    ));

    // Corrupt saved Draft -> DraftInvalid, nothing changed.
    let corrupt_id = "draft_corrupt";
    fs::write(
        workspace.join(format!("drafts/{corrupt_id}.json")),
        "{not json",
    )
    .expect("corrupt draft");
    assert!(matches!(
        get_restore_snapshot(workspace, corrupt_id),
        RestoreSnapshotOutcome::Failure {
            code: RestoreErrorCode::DraftInvalid,
            ..
        }
    ));

    // Corrupt private facts / placeholder map -> PrivateDataInvalid, no leak.
    let valid_facts = fs::read(workspace.join("data/private/facts.json")).unwrap();
    fs::write(workspace.join("data/private/facts.json"), "{broken").expect("break facts");
    match get_restore_snapshot(workspace, &fixture.draft_alpha.id) {
        RestoreSnapshotOutcome::Failure {
            code,
            title,
            message,
            hint,
        } => {
            assert_eq!(code, RestoreErrorCode::PrivateDataInvalid);
            let serialized = format!("{title} {message} {hint}");
            assert_absent(&serialized, &ALL_PRIVATE_SENTINELS, "private data failure");
        }
        other => panic!("expected PrivateDataInvalid, got {other:?}"),
    }
    fs::write(workspace.join("data/private/facts.json"), &valid_facts).expect("restore facts");

    let valid_map = fs::read(workspace.join("data/private/maps/placeholder_map.json")).unwrap();
    fs::write(
        workspace.join("data/private/maps/placeholder_map.json"),
        "{broken",
    )
    .expect("break map");
    assert!(matches!(
        preview_restore(workspace, &fixture.draft_alpha.id, 1, &[]),
        RestorePreviewOutcome::Failure {
            code: RestoreErrorCode::PrivateDataInvalid,
            ..
        }
    ));
    fs::write(
        workspace.join("data/private/maps/placeholder_map.json"),
        &valid_map,
    )
    .expect("restore map");

    // Save failure (restored area cannot be created) is reported clearly.
    let restored_dir = workspace.join("data/private/restored");
    let _ = fs::remove_dir_all(&restored_dir);
    fs::write(&restored_dir, "not a directory").expect("block restored dir");
    match save_restore(workspace, &fixture.draft_alpha.id, 1, &[], NOW) {
        RestoreSaveOutcome::Failure {
            code,
            title,
            message,
            hint,
        } => {
            assert_eq!(code, RestoreErrorCode::SaveFailed);
            assert!(title.contains("could not be saved"));
            let serialized = format!("{title} {message} {hint}");
            assert_absent(&serialized, &ALL_PRIVATE_SENTINELS, "save failure");
        }
        other => panic!("expected SaveFailed, got {other:?}"),
    }

    assert_eq!(fixture.composer.call_count(), 2);
    assert_eq!(fixture.composer.prompts().len(), 2);
}

#[test]
fn draft_without_recipient_alias_never_shows_alias_scoped_candidates() {
    let fixture = RestoreFixture::build("restore-no-alias");
    let workspace = &fixture.workspace;
    // Draft saved with a category rather than a specific Recipient Alias.
    let mut value: Value = serde_json::from_str(
        &fs::read_to_string(workspace.join(format!("drafts/{}.json", fixture.draft_alpha.id)))
            .unwrap(),
    )
    .unwrap();
    value["id"] = json!("draft_category_only");
    value["request"]["recipient"] = json!("client");
    value["request"]["recipientAlias"] = json!(null);
    value["request"]["context"] = json!("tell the client the delivery schedule for next week.");
    value["request"]["contextPlaceholders"] = json!([]);
    value["options"][0]["body"] = json!(
        "Hi <PERSON_1>,\n\nQuick update on the delivery schedule for next week. The quote for the project is <AMOUNT_1>.\n\nBest,\n<ME>"
    );
    write_json(&workspace.join("drafts/draft_category_only.json"), &value);

    let snapshot = snapshot_of(get_restore_snapshot(workspace, "draft_category_only"));
    assert!(snapshot.recipient_alias.is_none());
    assert!(
        snapshot
            .notes
            .iter()
            .any(|note| note.contains("not saved with a specific Recipient Alias"))
    );
    let option = &snapshot.options[0];
    // No placeholder-map value is offered from another alias; <ME> is still
    // available as the user's own name.
    for placeholder in &option.placeholders {
        if placeholder.placeholder == "<ME>" {
            assert!(
                placeholder
                    .candidates
                    .iter()
                    .any(|candidate| candidate.value == OWN_NAME_REAL)
            );
        } else {
            assert!(
                placeholder.candidates.is_empty(),
                "unexpected alias-scoped candidates for {}: {:?}",
                placeholder.placeholder,
                placeholder.candidates
            );
            assert!(placeholder.manual_fill);
        }
    }
    let serialized = serde_json::to_string(&snapshot).unwrap();
    assert_absent(
        &serialized,
        &[
            ALPHA_AMOUNT_REAL,
            ALPHA_DATE_REAL,
            ALPHA_PERSON_REAL,
            BETA_AMOUNT_REAL,
            BETA_DATE_REAL,
            BETA_PERSON_REAL,
        ],
        "alias-less snapshot",
    );
}
