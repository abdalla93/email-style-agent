//! Workflow-seam contract tests for the Stage 3 hybrid index + retrieval +
//! embedding approval (ticket 09).
//!
//! These tests use temporary Workspaces, the real embedded CPython 3.13.17
//! interpreter plus vendored wheels (numpy/fastembed/onnxruntime), and the
//! deterministic fake embedder mode: no model downloads or network access.
//! Synthetic redacted Safe Zone records and Private Zone sentinel values are
//! used to assert the assembled context contains no Private Zone values.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use email_style_agent_lib::index::{
    EmbedderMode, EmbeddingChoice, EmbeddingDecisionOutcome, IndexErrorCode, IndexProgress,
    RetrieveOutcome, RetrieveRequest, approve_embedding_model, build_index, get_index_snapshot,
    refuse_embedding_model, retrieve_index,
};
use email_style_agent_lib::pipeline::{PipelineMode, PipelinePaths, resolve_pipeline_root};
use serde_json::json;

static COUNTER: AtomicU64 = AtomicU64::new(0);

const NOW: &str = "2026-12-15T00:00:00Z";
const PRIVATE_SENTINELS: &[&str] = &[
    "PRIVATE-RAW-SENTINEL-5571",
    "owner-secret@example.org",
    "Dr. Zylophone",
    "010 9999 8888",
];

struct Harness {
    root: PathBuf,
}

impl Harness {
    fn new(label: &str) -> Self {
        let root = std::env::temp_dir()
            .join("email-style-agent-index-tests")
            .join(format!(
                "{label}-{}-{}",
                std::process::id(),
                COUNTER.fetch_add(1, Ordering::Relaxed)
            ));
        fs::create_dir_all(&root).expect("create test root");
        Self { root }
    }

    fn workspace(&self) -> PathBuf {
        self.root.join("Workspace")
    }

    fn cache_dir(&self) -> PathBuf {
        self.root.join("model-cache")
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

fn write_jsonl(path: &Path, rows: &[serde_json::Value]) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create jsonl parent");
    }
    let mut text = String::new();
    for row in rows {
        text.push_str(&serde_json::to_string(row).expect("serialize row"));
        text.push('\n');
    }
    fs::write(path, text).expect("write jsonl");
}

fn record(id: &str, body: &str, language: &str, date: &str) -> serde_json::Value {
    json!({
        "id": id,
        "thread_id": format!("thr_{id}"),
        "date": date,
        "language": language,
        "subject": format!("Synthetic subject {id}"),
        "greeting": "",
        "body": body,
        "signoff": "",
        "is_reply": false,
        "incoming_text": "",
        "length_words": body.split_whitespace().count(),
        "recipient_alias": "rcpt_default",
        "source_id": "src_outlook_0001"
    })
}

fn make_workspace_with_data(harness: &Harness) -> PathBuf {
    let workspace = harness.workspace();
    for relative in [
        "data/private/maps",
        "data/private/review",
        "data/private/eml/src_outlook_0001",
        "data/safe/stats",
        "profile",
    ] {
        fs::create_dir_all(workspace.join(relative)).expect("create workspace dir");
    }
    let mut reply = record(
        "em_en_reply",
        "Synthetic quarterly invoice summary for the client account review.",
        "en",
        "2026-11-20T09:00:00+00:00",
    );
    reply["subject"] = json!("Quarterly invoice summary");
    reply["type"] = json!("reply");
    reply["recipient_category"] = json!("client");
    reply["recipient_alias"] = json!("rcpt_client_a");
    reply["tone"] = json!("formal");

    let mut note = record(
        "em_en_note",
        "Synthetic team lunch plans and holiday schedule notes.",
        "en",
        "2026-11-10T09:00:00+00:00",
    );
    note["type"] = json!("note");
    note["recipient_category"] = json!("manager");
    note["recipient_alias"] = json!("rcpt_manager_b");

    let arabic = record(
        "em_ar_invoice",
        "ملخص فاتورة ربع سنوية اصطناعي لمراجعة حساب العميل.",
        "ar",
        "2026-11-20T09:00:00+00:00",
    );
    let mixed = record(
        "em_mixed_invoice",
        "Synthetic mixed note about invoice summary and الفاتورة.",
        "mixed",
        "2026-11-20T09:00:00+00:00",
    );
    let mut approved = record(
        "em_approved_draft",
        "Synthetic quarterly invoice summary approved wording for the client.",
        "en",
        "2026-11-25T09:00:00+00:00",
    );
    approved["source"] = json!("approved_draft");
    approved["type"] = json!("reply");
    approved["recipient_alias"] = json!("rcpt_client_a");

    let holdout = record(
        "em_en_holdout",
        "Synthetic quarterly invoice summary holdout that must never be retrieved.",
        "en",
        "2026-11-20T09:00:00+00:00",
    );
    write_jsonl(
        &workspace.join("data/safe/emails_redacted.jsonl"),
        &[reply, note, arabic, mixed, approved],
    );
    write_jsonl(
        &workspace.join("data/safe/holdout_redacted.jsonl"),
        &[holdout],
    );

    // Private Zone sentinel content must never enter the index, results, or
    // assembled context.
    write_jsonl(
        &workspace.join("data/private/parsed_raw.jsonl"),
        &[json!({
            "id": "em_private_raw",
            "body": format!(
                "{} raw-address@example.com call 010 9999 8888 ask Dr. Zylophone",
                PRIVATE_SENTINELS[0]
            )
        })],
    );
    fs::write(
        workspace.join("data/private/maps/placeholder_map.json"),
        format!(
            "{{\"placeholders\": {{\"<PERSON_1>\": {{\"real\": \"{}\"}}}}}}",
            PRIVATE_SENTINELS[2]
        ),
    )
    .expect("write private map");
    fs::write(
        workspace.join("data/private/eml/src_outlook_0001/msg-0001.eml"),
        format!(
            "From: {}\nSubject: {}\n\nRaw body.\n",
            PRIVATE_SENTINELS[1], PRIVATE_SENTINELS[0]
        ),
    )
    .expect("write raw eml");
    workspace
}

fn read_safe_zone_text(workspace: &Path) -> String {
    fn visit(dir: &Path, out: &mut String) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                visit(&path, out);
            } else if path.is_file() {
                out.push_str(&fs::read_to_string(&path).unwrap_or_default());
                out.push('\n');
            }
        }
    }
    let mut text = String::new();
    visit(&workspace.join("data").join("safe"), &mut text);
    text
}

fn assert_no_private_sentinels(text: &str) {
    for sentinel in PRIVATE_SENTINELS {
        assert!(
            !text.contains(sentinel),
            "leaked Private Zone sentinel: {sentinel}"
        );
    }
}

fn failure_code(outcome: &EmbeddingDecisionOutcome) -> IndexErrorCode {
    match outcome {
        EmbeddingDecisionOutcome::Failure { code, .. } => *code,
        other => panic!("expected failure, got: {other:?}"),
    }
}

#[test]
fn snapshot_exposes_model_facts_and_starts_undecided() {
    let harness = Harness::new("snapshot");
    let workspace = harness.workspace();
    fs::create_dir_all(workspace.join("data/safe")).expect("create safe dir");
    let cache_dir = harness.cache_dir();
    let snapshot = get_index_snapshot(&workspace, &cache_dir);

    assert_eq!(snapshot.approval.choice, EmbeddingChoice::Undecided);
    assert!(!snapshot.approval.model_ready);
    assert!(snapshot.approval.decided_at.is_none());
    assert_eq!(snapshot.approval.cache_dir, cache_dir.to_string_lossy());
    assert!(!snapshot.index.exists);

    // Model approval dialog facts: name, size, license, checksum.
    let primary = &snapshot.models.primary;
    assert_eq!(primary.id, "multilingual-e5-small-int8");
    assert!(primary.name.contains("multilingual-e5-small"));
    assert_eq!(primary.license, "MIT");
    assert_eq!(primary.size_bytes, 118_308_185);
    assert_eq!(primary.checksum_sha256.len(), 64);
    assert_eq!(primary.dimensions, 384);
    assert_eq!(primary.query_prefix, "query: ");
    assert_eq!(primary.passage_prefix, "passage: ");

    let fallback = &snapshot.models.fallback;
    assert_eq!(fallback.id, "paraphrase-multilingual-MiniLM-L12-v2");
    assert!(fallback.name.contains("MiniLM"));
    assert_eq!(fallback.license, "Apache-2.0");
    assert!(fallback.size_bytes > 200_000_000);
    assert_eq!(fallback.checksum_sha256.len(), 64);
    assert!(fallback.query_prefix.is_empty());
}

#[test]
fn fake_embedder_build_and_retrieval_enforce_filters_holdout_and_no_private_leak() {
    let harness = Harness::new("fake-build-retrieve");
    let workspace = make_workspace_with_data(&harness);
    let cache_dir = harness.cache_dir();
    let paths = repo_pipeline_paths();

    let mut events: Vec<IndexProgress> = Vec::new();
    let outcome = build_index(
        &paths,
        &workspace,
        &cache_dir,
        EmbedderMode::Fake,
        NOW,
        |progress| events.push(progress),
    );
    let (result, snapshot) = match outcome {
        email_style_agent_lib::index::BuildIndexOutcome::Built { result, snapshot } => {
            (result, snapshot)
        }
        other => panic!("expected Built outcome, got: {other:?}"),
    };
    assert_eq!(result.total_emails, 6);
    assert_eq!(result.learning_emails, 5);
    assert_eq!(result.holdout_emails, 1);
    assert_eq!(result.embedding_rows, 6);
    assert_eq!(result.embedder.model_id, "fake-hash-v1");
    assert_eq!(result.embedder.dimensions, 48);
    assert!(!result.embedder.keyword_only);
    assert!(result.language_counts.contains_key("en"));
    assert!(result.language_counts.contains_key("ar"));
    assert!(result.language_counts.contains_key("mixed"));
    assert!(snapshot.index.exists);
    assert_eq!(snapshot.index.total_emails, 6);
    assert_eq!(snapshot.index.holdout_emails, 1);
    assert!(!snapshot.index.keyword_only);
    assert_eq!(
        snapshot.index.embedder_model_id.as_deref(),
        Some("fake-hash-v1")
    );
    assert!(workspace.join("data/safe/index.sqlite").is_file());
    assert!(workspace.join("data/safe/stats/index_meta.json").is_file());
    assert!(events.iter().any(|event| event.stage == "embedding"
        && event.done == Some(6)
        && event.total == Some(6)));

    // Retrieval with fake embedder: hard language filter, holdout excluded.
    let request = RetrieveRequest {
        lang: "en".to_string(),
        query: "quarterly invoice summary".to_string(),
        email_type: None,
        recipient: None,
        k: Some(10),
    };
    let outcome = retrieve_index(
        &paths,
        &workspace,
        &cache_dir,
        &request,
        EmbedderMode::Fake,
        Some(NOW),
    );
    let result = match outcome {
        RetrieveOutcome::Ok { result } => result,
        other => panic!("expected retrieval Ok, got: {other:?}"),
    };
    assert!(result.vector_used);
    assert!(result.exclude_holdout);
    let ids: Vec<&str> = result.results.iter().map(|row| row.id.as_str()).collect();
    assert!(ids.contains(&"em_en_reply"));
    let approved_count = result
        .results
        .iter()
        .filter(|row| row.source == "approved_draft")
        .count();
    assert!(approved_count * 5 <= result.results.len() * 2);
    assert!(!ids.contains(&"em_en_holdout"));
    assert!(!ids.contains(&"em_ar_invoice"));
    assert!(!ids.contains(&"em_mixed_invoice"));
    assert!(result.results.iter().all(|row| row.lang == "en"));
    assert!(result.results.iter().all(|row| !row.is_holdout));
    assert!(result.results.iter().all(|row| row.id != "em_en_holdout"));
    assert!(
        result
            .context
            .contains("<untrusted_email id=\"em_en_reply\">")
    );
    assert!(
        !result
            .context
            .contains("<untrusted_email id=\"em_en_holdout\">")
    );
    for row in &result.results {
        assert!(
            row.wrapped
                .starts_with(&format!("<untrusted_email id=\"{}\">", row.id))
        );
        assert!(row.wrapped.ends_with("</untrusted_email>"));
        assert!(result.context.contains(&row.wrapped));
    }
    assert!(result.estimated_tokens <= result.token_budget);
    assert_eq!(result.token_budget, 2000);
    assert_eq!(result.rrf_k, 60);

    // Serialized outcome, assembled context, and Safe Zone stay free of
    // Private Zone values.
    let serialized = serde_json::to_string(&result).expect("serialize retrieval result");
    assert_no_private_sentinels(&serialized);
    assert_no_private_sentinels(&result.context);
    let safe_text = read_safe_zone_text(&workspace);
    assert_no_private_sentinels(&safe_text);
    let index_bytes = fs::read(workspace.join("data/safe/index.sqlite")).expect("read index");
    let index_text = String::from_utf8_lossy(&index_bytes);
    assert_no_private_sentinels(&index_text);

    // Type and recipient filters.
    let by_type = retrieve_index(
        &paths,
        &workspace,
        &cache_dir,
        &RetrieveRequest {
            lang: "en".to_string(),
            query: "synthetic summary".to_string(),
            email_type: Some("note".to_string()),
            recipient: None,
            k: Some(10),
        },
        EmbedderMode::Fake,
        Some(NOW),
    );
    match by_type {
        RetrieveOutcome::Ok { result } => {
            assert_eq!(
                result
                    .results
                    .iter()
                    .map(|row| row.id.as_str())
                    .collect::<Vec<_>>(),
                vec!["em_en_note"]
            );
        }
        other => panic!("expected Ok, got {other:?}"),
    }
    let by_recipient = retrieve_index(
        &paths,
        &workspace,
        &cache_dir,
        &RetrieveRequest {
            lang: "en".to_string(),
            query: "invoice summary".to_string(),
            email_type: Some("reply".to_string()),
            recipient: Some("rcpt_client_a".to_string()),
            k: Some(10),
        },
        EmbedderMode::Fake,
        Some(NOW),
    );
    match by_recipient {
        RetrieveOutcome::Ok { result } => {
            assert!(!result.results.is_empty());
            assert!(
                result
                    .results
                    .iter()
                    .all(|row| row.recipient_alias.as_deref() == Some("rcpt_client_a"))
            );
            assert!(result.results.iter().all(|row| row.id != "em_en_holdout"));
        }
        other => panic!("expected Ok, got {other:?}"),
    }

    // Arabic hard filter with fake embedder.
    let arabic = retrieve_index(
        &paths,
        &workspace,
        &cache_dir,
        &RetrieveRequest {
            lang: "ar".to_string(),
            query: "فاتورة ربع سنوية".to_string(),
            email_type: None,
            recipient: None,
            k: Some(10),
        },
        EmbedderMode::Fake,
        Some(NOW),
    );
    match arabic {
        RetrieveOutcome::Ok { result } => {
            assert!(result.results.iter().any(|row| row.id == "em_ar_invoice"));
            assert!(result.results.iter().all(|row| row.lang == "ar"));
            assert_no_private_sentinels(&result.context);
        }
        other => panic!("expected Ok, got {other:?}"),
    }
}

#[test]
fn refusal_records_choice_and_leaves_keyword_only_index_usable() {
    let harness = Harness::new("refusal");
    let workspace = make_workspace_with_data(&harness);
    let cache_dir = harness.cache_dir();
    let paths = repo_pipeline_paths();

    let outcome = refuse_embedding_model(&workspace, &cache_dir, NOW);
    let snapshot = match outcome {
        EmbeddingDecisionOutcome::Refused { snapshot } => snapshot,
        other => panic!("expected Refused, got: {other:?}"),
    };
    assert_eq!(snapshot.approval.choice, EmbeddingChoice::Refused);
    assert_eq!(snapshot.approval.status.as_deref(), Some("refused"));
    assert_eq!(snapshot.approval.decided_at.as_deref(), Some(NOW));
    assert!(!snapshot.approval.model_ready);
    assert!(!snapshot.approval.fallback_used);
    assert!(
        !cache_dir.exists(),
        "refusal must not create/download cache"
    );

    let record_text =
        fs::read_to_string(workspace.join("profile/embeddings.json")).expect("read choice file");
    let record: serde_json::Value = serde_json::from_str(&record_text).expect("parse choice");
    assert_eq!(record["choice"], "refused");
    assert_eq!(record["decidedAt"], NOW);
    assert_eq!(record["status"], "refused");

    // Building in real mode after refusal produces a keyword-only index and
    // never needs or creates the model cache.
    let build_outcome = build_index(
        &paths,
        &workspace,
        &cache_dir,
        EmbedderMode::Real,
        NOW,
        |_| {},
    );
    let (result, snapshot) = match build_outcome {
        email_style_agent_lib::index::BuildIndexOutcome::Built { result, snapshot } => {
            (result, snapshot)
        }
        other => panic!("expected Built, got: {other:?}"),
    };
    assert!(result.embedder.keyword_only);
    assert_eq!(result.embedder.model_id, "keyword-only");
    assert_eq!(result.embedding_rows, 0);
    assert!(snapshot.index.keyword_only);
    assert_eq!(snapshot.approval.choice, EmbeddingChoice::Refused);
    assert!(!cache_dir.exists());

    let outcome = retrieve_index(
        &paths,
        &workspace,
        &cache_dir,
        &RetrieveRequest {
            lang: "en".to_string(),
            query: "quarterly invoice summary".to_string(),
            email_type: None,
            recipient: None,
            k: Some(5),
        },
        EmbedderMode::Real,
        Some(NOW),
    );
    match outcome {
        RetrieveOutcome::Ok { result } => {
            assert!(!result.vector_used);
            assert!(!result.results.is_empty());
            assert!(result.results.iter().all(|row| row.id != "em_en_holdout"));
            assert_no_private_sentinels(&result.context);
        }
        other => panic!("expected Ok, got {other:?}"),
    }
    assert_no_private_sentinels(&read_safe_zone_text(&workspace));
}

#[test]
fn approval_validates_cache_location_and_build_never_downloads() {
    let harness = Harness::new("approval-guard");
    let workspace = make_workspace_with_data(&harness);
    let paths = repo_pipeline_paths();

    // A cache inside the Workspace is refused before any network/script work.
    let inside_cache = workspace.join("model-cache");
    let outcome = approve_embedding_model(&paths, &workspace, &inside_cache, NOW, |_| {});
    assert_eq!(failure_code(&outcome), IndexErrorCode::CacheDirInvalid);
    assert!(!inside_cache.exists());
    let snapshot = get_index_snapshot(&workspace, &harness.cache_dir());
    assert_eq!(snapshot.approval.choice, EmbeddingChoice::Undecided);
    assert!(!workspace.join("profile/embeddings.json").exists());

    // A cache inside the repo pipeline is refused too.
    let repo_cache = paths.root().join("vendor").join("model-cache");
    let outcome = approve_embedding_model(&paths, &workspace, &repo_cache, NOW, |_| {});
    assert_eq!(failure_code(&outcome), IndexErrorCode::CacheDirInvalid);
    assert!(!repo_cache.exists());

    // Simulate an earlier approval whose model files are missing: index build
    // reports model_not_downloaded and does not download anything.
    fs::write(
        workspace.join("profile/embeddings.json"),
        json!({
            "schema": 1,
            "choice": "approved",
            "decidedAt": NOW,
            "selectedModelId": "multilingual-e5-small-int8",
            "modelName": "intfloat/multilingual-e5-small",
            "fallbackUsed": false,
            "status": "ready",
            "cacheDir": harness.cache_dir().to_string_lossy()
        })
        .to_string(),
    )
    .expect("write approved record");
    let cache_dir = harness.cache_dir();
    let snapshot = get_index_snapshot(&workspace, &cache_dir);
    assert_eq!(snapshot.approval.choice, EmbeddingChoice::Approved);
    assert_eq!(
        snapshot.approval.selected_model_key.as_deref(),
        Some("primary")
    );
    assert!(!snapshot.approval.model_ready);

    let outcome = build_index(
        &paths,
        &workspace,
        &cache_dir,
        EmbedderMode::Real,
        NOW,
        |_| {},
    );
    match outcome {
        email_style_agent_lib::index::BuildIndexOutcome::Failure { code, .. } => {
            assert_eq!(code, IndexErrorCode::ModelNotDownloaded);
        }
        other => panic!("expected ModelNotDownloaded failure, got: {other:?}"),
    }
    assert!(
        !cache_dir.exists(),
        "build must never create/download the cache"
    );
    assert!(!workspace.join("data/safe/index.sqlite").exists());
}

#[test]
fn build_and_retrieve_error_states_are_clear() {
    let harness = Harness::new("errors");
    let workspace = harness.workspace();
    fs::create_dir_all(workspace.join("data/safe")).expect("create safe dir");
    let cache_dir = harness.cache_dir();
    let paths = repo_pipeline_paths();

    let missing_workspace = harness.root.join("does-not-exist");
    match build_index(
        &paths,
        &missing_workspace,
        &cache_dir,
        EmbedderMode::Fake,
        NOW,
        |_| {},
    ) {
        email_style_agent_lib::index::BuildIndexOutcome::Failure { code, .. } => {
            assert_eq!(code, IndexErrorCode::WorkspaceMissing)
        }
        other => panic!("expected WorkspaceMissing, got {other:?}"),
    }

    match build_index(
        &paths,
        &workspace,
        &cache_dir,
        EmbedderMode::Fake,
        NOW,
        |_| {},
    ) {
        email_style_agent_lib::index::BuildIndexOutcome::Failure { code, .. } => {
            assert_eq!(code, IndexErrorCode::NoEmails)
        }
        other => panic!("expected NoEmails, got {other:?}"),
    }

    let request = RetrieveRequest {
        lang: "en".to_string(),
        query: "invoice".to_string(),
        email_type: None,
        recipient: None,
        k: Some(8),
    };
    match retrieve_index(
        &paths,
        &workspace,
        &cache_dir,
        &request,
        EmbedderMode::Fake,
        Some(NOW),
    ) {
        RetrieveOutcome::Failure { code, .. } => assert_eq!(code, IndexErrorCode::IndexMissing),
        other => panic!("expected IndexMissing, got {other:?}"),
    }

    match retrieve_index(
        &paths,
        &workspace,
        &cache_dir,
        &RetrieveRequest {
            lang: "fr".to_string(),
            query: "invoice".to_string(),
            email_type: None,
            recipient: None,
            k: Some(8),
        },
        EmbedderMode::Fake,
        Some(NOW),
    ) {
        RetrieveOutcome::Failure { code, .. } => {
            assert_eq!(code, IndexErrorCode::InvalidLanguage)
        }
        other => panic!("expected InvalidLanguage, got {other:?}"),
    }

    match retrieve_index(
        &paths,
        &workspace,
        &cache_dir,
        &RetrieveRequest {
            lang: "en".to_string(),
            query: "invoice".to_string(),
            email_type: None,
            recipient: None,
            k: Some(0),
        },
        EmbedderMode::Fake,
        Some(NOW),
    ) {
        RetrieveOutcome::Failure { code, .. } => assert_eq!(code, IndexErrorCode::InvalidQuery),
        other => panic!("expected InvalidQuery, got {other:?}"),
    }

    // Workspace missing fails clearly for approval/refusal too.
    assert_eq!(
        failure_code(&refuse_embedding_model(&missing_workspace, &cache_dir, NOW)),
        IndexErrorCode::WorkspaceMissing
    );
    assert_eq!(
        failure_code(&approve_embedding_model(
            &paths,
            &missing_workspace,
            &cache_dir,
            NOW,
            |_| {}
        )),
        IndexErrorCode::WorkspaceMissing
    );

    // Missing bundle fails clearly before any script starts.
    let empty_bundle = harness.root.join("empty-pipeline");
    fs::create_dir_all(&empty_bundle).expect("create empty pipeline");
    let empty_paths = PipelinePaths::new(empty_bundle);
    match build_index(
        &empty_paths,
        &workspace,
        &cache_dir,
        EmbedderMode::Fake,
        NOW,
        |_| {},
    ) {
        email_style_agent_lib::index::BuildIndexOutcome::Failure {
            code, title, hint, ..
        } => {
            assert_eq!(code, IndexErrorCode::MissingBundle);
            assert!(title.to_lowercase().contains("missing"));
            assert!(hint.contains("vendor_python.py"));
        }
        other => panic!("expected MissingBundle, got {other:?}"),
    }
    match approve_embedding_model(&empty_paths, &workspace, &cache_dir, NOW, |_| {}) {
        EmbeddingDecisionOutcome::Failure { code, hint, .. } => {
            assert_eq!(code, IndexErrorCode::MissingBundle);
            assert!(hint.contains("vendor_wheels.py"));
        }
        other => panic!("expected MissingBundle, got {other:?}"),
    }
}
