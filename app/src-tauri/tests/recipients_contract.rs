//! Workflow-seam contract tests for Recipient Categories + people notes (ticket 11).
//!
//! Uses temporary Workspaces, the real embedded CPython 3.13.17 interpreter,
//! synthetic Safe Zone redacted fixtures + a synthetic index (fake embedder
//! mode), and Private Zone sentinel files. Asserts that category inference,
//! renames, confirmations, alias assignment, Markdown regeneration, index
//! tagging across rebuilds, and people notes contain aliases/categories/notes
//! only — never names, addresses, or Private Zone sentinel values.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use email_style_agent_lib::index::{
    BuildIndexOutcome, EmbedderMode, RetrieveOutcome, RetrieveRequest, build_index, retrieve_index,
};
use email_style_agent_lib::pipeline::{PipelineMode, PipelinePaths, resolve_pipeline_root};
use email_style_agent_lib::recipients::{
    PEOPLE_REL, RECIPIENTS_MARKDOWN_REL, RECIPIENTS_STATE_REL, RecipientsErrorCode,
    RecipientsOutcome, assign_recipient_alias_category, confirm_recipient_category,
    get_recipients_snapshot, rename_recipient_category, run_recipients_inference,
};
use serde_json::{Value, json};

static COUNTER: AtomicU64 = AtomicU64::new(0);

const NOW: &str = "2026-12-15T00:00:00Z";
const OWN_ADDRESS: &str = "me@corp-synth.test";
const MANAGER_ADDRESS: &str = "boss@corp-synth.test";
const MANAGER_ALIAS: &str = "rcpt_b2gcsrquiz";
const CLIENT_ADDRESS: &str = "contact@external-client.test";
const CLIENT_ALIAS: &str = "rcpt_rntw3fwnst";
const FRIEND_ADDRESS: &str = "buddy@gmail.com";
const FRIEND_ALIAS: &str = "rcpt_kvrxvmteqt";
const THIN_ADDRESS: &str = "new@corp-synth.test";
const THIN_ALIAS: &str = "rcpt_qcoqs36kir";

const PRIVATE_RAW_SENTINEL: &str = "PRIVATE-RAW-SENTINEL-9999";
const PRIVATE_FACT_SENTINEL: &str = "PRIVATE-FACT-SENTINEL-8888";
const PRIVATE_NAME_SENTINEL: &str = "Private-Name-Sentinel-7777";
const PRIVATE_LOCAL_SENTINEL: &str = "localpart-sentinel-6666";

struct Harness {
    root: PathBuf,
}

impl Harness {
    fn new(label: &str) -> Self {
        let root = std::env::temp_dir()
            .join("email-style-agent-recipients-tests")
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

fn write_private_sentinels(workspace: &Path) {
    fs::write(
        workspace.join("data/private/raw/secret.eml"),
        format!(
            "From: contact@example.invalid\r\nSubject: {PRIVATE_RAW_SENTINEL}\r\n\r\n{PRIVATE_RAW_SENTINEL}\r\n"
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
        format!("{PRIVATE_RAW_SENTINEL}\n{PRIVATE_NAME_SENTINEL}\n{PRIVATE_LOCAL_SENTINEL}\n"),
    )
    .expect("write private names");
    fs::write(
        workspace.join("data/private/maps/identity_sources.json"),
        json!({
            "schema": 1,
            "my_names": ["Synthetic Owner"],
            "display_names": [PRIVATE_NAME_SENTINEL, "Synthetic Contact"],
            "local_parts": [PRIVATE_LOCAL_SENTINEL, "boss", "contact", "buddy", "new"],
            "signature_lines": [],
            "domains": ["corp-synth.test", "external-client.test", "gmail.com"],
            "addresses": [MANAGER_ADDRESS, CLIENT_ADDRESS, FRIEND_ADDRESS, THIN_ADDRESS],
            "own_addresses": [OWN_ADDRESS]
        })
        .to_string(),
    )
    .expect("write identity sources");
}

fn formal_body(topic: &str) -> String {
    format!(
        "Please review the attached {topic} and share your feedback before the next meeting \
         so we can confirm the timeline and approve the next steps for the team without \
         delaying the agreed milestones or the schedule."
    )
}

fn make_record(id: &str, alias: &str, greeting: &str, body: &str, signoff: &str) -> Value {
    json!({
        "id": id,
        "thread_id": format!("thr_{id}"),
        "date": "2026-11-15T09:30:00+00:00",
        "language": "en",
        "to_count": 1,
        "cc_count": 0,
        "subject": "Synthetic subject",
        "greeting": greeting,
        "body": body,
        "signoff": signoff,
        "is_reply": false,
        "incoming_text": "",
        "length_words": body.split_whitespace().count(),
        "recipient_alias": alias,
        "source_id": "src_outlook_0001"
    })
}

fn write_dataset(workspace: &Path) {
    let mut rows = Vec::new();
    for index in 0..6 {
        rows.push(make_record(
            &format!("em_manager_{index}"),
            MANAGER_ALIAS,
            "Dear <PERSON_1>,",
            &formal_body("project plan"),
            "Best regards,\n<ME>",
        ));
    }
    for index in 0..4 {
        rows.push(make_record(
            &format!("em_client_{index}"),
            CLIENT_ALIAS,
            "Dear <PERSON_1>,",
            &formal_body("client project proposal"),
            "Best regards,\n<ME>",
        ));
    }
    for index in 0..5 {
        rows.push(make_record(
            &format!("em_friend_{index}"),
            FRIEND_ALIAS,
            "Hey <PERSON_1>,",
            "Hey quick question about lunch today? Thanks!",
            "Cheers,\n<ME>",
        ));
    }
    rows.push(make_record(
        "em_thin_0",
        THIN_ALIAS,
        "Dear <PERSON_1>,",
        &formal_body("project plan"),
        "Best regards,\n<ME>",
    ));
    let text = rows
        .iter()
        .map(|row| serde_json::to_string(row).expect("serialize row"))
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    fs::write(workspace.join("data/safe/emails_redacted.jsonl"), text)
        .expect("write redacted dataset");
}

fn write_setup(workspace: &Path, addresses: &[&str]) {
    let state = json!({
        "stage": "complete",
        "status": "completed",
        "timestamp": "2026-12-15T09:00:00Z",
        "workspacePath": workspace.to_string_lossy(),
        "displayNames": {"latin": "Synthetic Owner", "arabic": "مالك تجريبي"},
        "addresses": addresses,
        "syncOverride": false,
        "syncRoot": null
    });
    fs::write(
        workspace.join("profile/setup_state.json"),
        state.to_string(),
    )
    .expect("write setup state");
}

fn updated(outcome: RecipientsOutcome) -> email_style_agent_lib::recipients::RecipientsSnapshot {
    match outcome {
        RecipientsOutcome::Updated { snapshot } => snapshot,
        other => panic!("expected updated outcome, got: {other:?}"),
    }
}

fn failure_code(outcome: RecipientsOutcome) -> (RecipientsErrorCode, String) {
    match outcome {
        RecipientsOutcome::Failure {
            code,
            message,
            title,
            hint,
        } => (code, format!("{title} {message} {hint}")),
        other => panic!("expected failure outcome, got: {other:?}"),
    }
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

fn retrieve_category(
    paths: &PipelinePaths,
    workspace: &Path,
    cache: &Path,
    recipient: &str,
) -> Vec<(String, Option<String>)> {
    let request = RetrieveRequest {
        lang: "en".to_string(),
        query: "synthetic".to_string(),
        email_type: None,
        recipient: Some(recipient.to_string()),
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
        RetrieveOutcome::Ok { result } => result
            .results
            .into_iter()
            .map(|item| {
                (
                    item.recipient_alias.unwrap_or_default(),
                    item.recipient_category,
                )
            })
            .collect(),
        other => panic!("expected retrieval ok, got: {other:?}"),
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

fn assert_no_private_leaks(
    workspace: &Path,
    snapshot: &email_style_agent_lib::recipients::RecipientsSnapshot,
) {
    let snapshot_json = serde_json::to_string(snapshot).expect("serialize snapshot");
    let markdown = fs::read_to_string(workspace.join(RECIPIENTS_MARKDOWN_REL)).unwrap_or_default();
    let state = fs::read_to_string(workspace.join(RECIPIENTS_STATE_REL)).unwrap_or_default();
    let people = fs::read_to_string(workspace.join(PEOPLE_REL)).unwrap_or_default();
    let mut combined = format!("{snapshot_json}\n{markdown}\n{state}\n{people}");
    // Scan only the artifacts this workflow owns; setup_state.json is the
    // pre-existing setup wizard file (holds the user's own sending addresses).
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
        MANAGER_ADDRESS,
        CLIENT_ADDRESS,
        FRIEND_ADDRESS,
        THIN_ADDRESS,
        OWN_ADDRESS,
        "corp-synth.test",
        "external-client.test",
        "gmail.com",
    ] {
        assert!(
            !combined.contains(sentinel),
            "Safe Zone artifact leaked private value {sentinel}"
        );
    }
    for text in [&snapshot_json, &markdown, &state, &people] {
        assert!(
            !text.contains('@'),
            "Safe Zone artifact contains an address-like @"
        );
    }
}

#[test]
fn inference_rename_confirm_assign_people_and_index_tags_flow_end_to_end() {
    let harness = Harness::new("flow");
    let workspace = harness.workspace();
    write_setup(&workspace, &[OWN_ADDRESS]);
    write_private_sentinels(&workspace);
    write_dataset(&workspace);
    let paths = repo_pipeline_paths();
    let cache = harness.cache();

    // Build a synthetic Safe Zone index before inference: no category tags yet.
    build_fake_index(&paths, &workspace, &cache);
    assert!(retrieve_category(&paths, &workspace, &cache, "manager").is_empty());

    // Inference: categories + evidence + Markdown + index tags + people notes.
    let snapshot = updated(run_recipients_inference(&paths, &workspace, NOW));
    assert!(snapshot.has_state);
    assert!(snapshot.has_people);
    assert!(snapshot.problem.is_none());
    assert_eq!(snapshot.total_aliases, 4);
    assert_eq!(snapshot.total_emails, 16);
    assert_eq!(snapshot.generated_at.as_deref(), Some(NOW));
    assert_eq!(snapshot.updated_at.as_deref(), Some(NOW));
    assert!(
        snapshot
            .markdown
            .as_deref()
            .unwrap_or("")
            .contains("## manager")
    );
    assert!(
        snapshot
            .standard_categories
            .iter()
            .any(|item| item == "manager")
    );
    let categories: Vec<&str> = snapshot
        .categories
        .iter()
        .map(|category| category.label.as_str())
        .collect();
    for expected in ["manager", "client", "friend", "unknown"] {
        assert!(
            categories.contains(&expected),
            "missing category {expected}"
        );
    }
    let manager = snapshot
        .aliases
        .iter()
        .find(|item| item.alias == MANAGER_ALIAS)
        .expect("manager alias");
    assert_eq!(manager.category, "manager");
    assert_eq!(manager.inferred_category, "manager");
    assert_eq!(manager.confidence, "high");
    assert_eq!(manager.status, "ok");
    assert_eq!(manager.domain_type, "internal");
    assert!(!manager.confirmed);
    assert!(
        manager
            .evidence
            .iter()
            .any(|line| line.contains("Domain type: internal"))
    );
    let friend = snapshot
        .aliases
        .iter()
        .find(|item| item.alias == FRIEND_ALIAS)
        .expect("friend alias");
    assert_eq!(friend.category, "friend");
    assert!(
        friend
            .evidence
            .iter()
            .any(|line| line.contains("free-mail"))
    );
    let thin = snapshot
        .aliases
        .iter()
        .find(|item| item.alias == THIN_ALIAS)
        .expect("thin alias");
    assert_eq!(thin.category, "unknown");
    assert_eq!(thin.status, "thin");
    assert_eq!(thin.confidence, "low");

    // People notes are per-alias only (language, register, greeting/sign-off).
    let manager_notes = manager.notes.as_ref().expect("manager notes");
    assert_eq!(manager_notes.language, "en");
    assert_eq!(manager_notes.register, "formal");
    assert!(manager_notes.greeting_pattern.contains("Dear <PERSON>"));
    assert!(manager_notes.signoff_pattern.contains("Best regards"));
    assert!(manager_notes.identity_resolved);
    let friend_notes = friend.notes.as_ref().expect("friend notes");
    assert_eq!(friend_notes.register, "casual");
    assert!(friend_notes.greeting_pattern.contains("Hey <PERSON>"));
    let thin_notes = thin.notes.as_ref().expect("thin notes");
    assert_eq!(thin_notes.status, "thin");

    let markdown =
        fs::read_to_string(workspace.join(RECIPIENTS_MARKDOWN_REL)).expect("markdown written");
    assert!(markdown.contains("# Recipient Categories"));
    assert!(markdown.contains("### How your style shifts"));
    assert!(markdown.contains(MANAGER_ALIAS));
    assert!(markdown.contains("Overall formality"));
    let people_text = fs::read_to_string(workspace.join(PEOPLE_REL)).expect("people written");
    assert!(people_text.contains(MANAGER_ALIAS));
    assert!(people_text.contains("greetingPattern"));
    assert_no_private_leaks(&workspace, &snapshot);

    // Index tags were updated in place by the inference/update path.
    let manager_hits = retrieve_category(&paths, &workspace, &cache, "manager");
    assert!(
        manager_hits
            .iter()
            .any(|(alias, category)| alias == MANAGER_ALIAS
                && category.as_deref() == Some("manager"))
    );
    let friend_hits = retrieve_category(&paths, &workspace, &cache, "friend");
    assert!(friend_hits
        .iter()
        .any(|(alias, category)| alias == FRIEND_ALIAS && category.as_deref() == Some("friend")));

    // Rename manager -> boss: state, Markdown, and index tags update; rebuild
    // of the index re-applies the canonical category map.
    let renamed = updated(rename_recipient_category(
        &paths, &workspace, "manager", "boss", NOW,
    ));
    let renamed_manager = renamed
        .aliases
        .iter()
        .find(|item| item.alias == MANAGER_ALIAS)
        .expect("renamed alias");
    assert_eq!(renamed_manager.category, "boss");
    let markdown = fs::read_to_string(workspace.join(RECIPIENTS_MARKDOWN_REL)).unwrap();
    assert!(markdown.contains("## boss"));
    assert!(!markdown.contains("## manager"));
    let state: Value =
        serde_json::from_str(&fs::read_to_string(workspace.join(RECIPIENTS_STATE_REL)).unwrap())
            .expect("state json");
    assert_eq!(state["categoryMap"]["manager"], "boss");
    assert_eq!(state["aliases"][MANAGER_ALIAS]["category"], "boss");
    let boss_hits = retrieve_category(&paths, &workspace, &cache, "boss");
    assert!(
        boss_hits
            .iter()
            .any(|(alias, category)| alias == MANAGER_ALIAS && category.as_deref() == Some("boss"))
    );
    assert_no_private_leaks(&workspace, &renamed);

    build_fake_index(&paths, &workspace, &cache);
    let rebuilt_hits = retrieve_category(&paths, &workspace, &cache, "boss");
    assert!(
        rebuilt_hits
            .iter()
            .any(|(alias, category)| alias == MANAGER_ALIAS && category.as_deref() == Some("boss"))
    );

    // Confirm persists across reload; assign updates the alias and index tag.
    let confirmed = updated(confirm_recipient_category(&paths, &workspace, "boss", NOW));
    let confirmed_alias = confirmed
        .aliases
        .iter()
        .find(|item| item.alias == MANAGER_ALIAS)
        .unwrap();
    assert!(confirmed_alias.confirmed);
    assert_eq!(confirmed_alias.source, "confirmed");
    let assigned = updated(assign_recipient_alias_category(
        &paths,
        &workspace,
        FRIEND_ALIAS,
        "client",
        NOW,
    ));
    let assigned_friend = assigned
        .aliases
        .iter()
        .find(|item| item.alias == FRIEND_ALIAS)
        .unwrap();
    assert_eq!(assigned_friend.category, "client");
    assert!(assigned_friend.confirmed);
    assert_eq!(assigned_friend.source, "user");
    let client_hits = retrieve_category(&paths, &workspace, &cache, "client");
    assert!(client_hits
        .iter()
        .any(|(alias, category)| alias == FRIEND_ALIAS && category.as_deref() == Some("client")));
    let reloaded = get_recipients_snapshot(&workspace);
    assert_eq!(reloaded.aliases, assigned.aliases);
    assert_eq!(reloaded.categories, assigned.categories);
    assert_no_private_leaks(&workspace, &assigned);

    // Re-inference preserves the rename map and user/confirmed assignments.
    let reinferred = updated(run_recipients_inference(&paths, &workspace, NOW));
    let reinferred_manager = reinferred
        .aliases
        .iter()
        .find(|item| item.alias == MANAGER_ALIAS)
        .unwrap();
    assert_eq!(reinferred_manager.category, "boss");
    assert!(reinferred_manager.confirmed);
    let reinferred_friend = reinferred
        .aliases
        .iter()
        .find(|item| item.alias == FRIEND_ALIAS)
        .unwrap();
    assert_eq!(reinferred_friend.category, "client");
    assert_eq!(reinferred_friend.source, "user");
    assert_no_private_leaks(&workspace, &reinferred);
}

#[test]
fn error_states_empty_snapshot_and_private_leak_guards() {
    let paths = repo_pipeline_paths();

    // Empty snapshot before inference: stable shape, no files required.
    let harness = Harness::new("empty");
    let workspace = harness.workspace();
    let snapshot = get_recipients_snapshot(&workspace);
    assert!(!snapshot.has_state);
    assert!(!snapshot.has_people);
    assert!(snapshot.problem.is_none());
    assert!(snapshot.aliases.is_empty());
    assert!(snapshot.categories.is_empty());
    assert_eq!(snapshot.standard_categories.len(), 7);
    assert!(snapshot.markdown.is_none());

    // Missing workspace / missing bundle / no emails.
    let missing_ws = harness.root.join("does-not-exist");
    assert_eq!(
        failure_code(run_recipients_inference(&paths, &missing_ws, NOW)).0,
        RecipientsErrorCode::WorkspaceMissing
    );
    let bad_paths = PipelinePaths::new(harness.root.join("no-pipeline"));
    assert_eq!(
        failure_code(run_recipients_inference(&bad_paths, &workspace, NOW)).0,
        RecipientsErrorCode::MissingBundle
    );
    assert_eq!(
        failure_code(run_recipients_inference(&paths, &workspace, NOW)).0,
        RecipientsErrorCode::NoEmails
    );

    // Emails with no Recipient Alias -> no_recipients.
    fs::write(
        workspace.join("data/safe/emails_redacted.jsonl"),
        serde_json::to_string(&make_record(
            "em_noalias",
            "",
            "Dear <PERSON_1>,",
            &formal_body("project plan"),
            "Best regards,\n<ME>",
        ))
        .unwrap()
            + "\n",
    )
    .unwrap();
    assert_eq!(
        failure_code(run_recipients_inference(&paths, &workspace, NOW)).0,
        RecipientsErrorCode::NoRecipients
    );

    // State-missing mutations before inference.
    for outcome in [
        confirm_recipient_category(&paths, &workspace, "manager", NOW),
        rename_recipient_category(&paths, &workspace, "manager", "boss", NOW),
        assign_recipient_alias_category(&paths, &workspace, MANAGER_ALIAS, "friend", NOW),
    ] {
        assert_eq!(failure_code(outcome).0, RecipientsErrorCode::StateMissing);
    }

    // Valid dataset -> inference; then validation errors are clear and safe.
    let harness = Harness::new("errors");
    let workspace = harness.workspace();
    write_setup(&workspace, &[OWN_ADDRESS]);
    write_private_sentinels(&workspace);
    write_dataset(&workspace);
    updated(run_recipients_inference(&paths, &workspace, NOW));

    for (outcome, expected) in [
        (
            rename_recipient_category(&paths, &workspace, "manager", "../escape", NOW),
            RecipientsErrorCode::InvalidCategory,
        ),
        (
            rename_recipient_category(&paths, &workspace, "manager", "unknown", NOW),
            RecipientsErrorCode::InvalidCategory,
        ),
        (
            rename_recipient_category(&paths, &workspace, "manager", "friend", NOW),
            RecipientsErrorCode::CategoryExists,
        ),
        (
            rename_recipient_category(&paths, &workspace, "missing", "boss", NOW),
            RecipientsErrorCode::UnknownCategory,
        ),
        (
            rename_recipient_category(&paths, &workspace, "unknown", "unsure", NOW),
            RecipientsErrorCode::InvalidCategory,
        ),
        (
            assign_recipient_alias_category(&paths, &workspace, "rcpt_missing", "friend", NOW),
            RecipientsErrorCode::UnknownAlias,
        ),
        (
            assign_recipient_alias_category(&paths, &workspace, MANAGER_ALIAS, "a/b", NOW),
            RecipientsErrorCode::InvalidCategory,
        ),
        (
            confirm_recipient_category(&paths, &workspace, "missing", NOW),
            RecipientsErrorCode::UnknownCategory,
        ),
    ] {
        let (code, text) = failure_code(outcome);
        assert_eq!(code, expected);
        for sentinel in [
            PRIVATE_RAW_SENTINEL,
            PRIVATE_FACT_SENTINEL,
            PRIVATE_NAME_SENTINEL,
            PRIVATE_LOCAL_SENTINEL,
            MANAGER_ADDRESS,
        ] {
            assert!(!text.contains(sentinel));
        }
    }

    // Corrupt state file is surfaced and not overwritten by inference/mutations.
    let state_path = workspace.join(RECIPIENTS_STATE_REL);
    fs::write(&state_path, format!("not json {PRIVATE_RAW_SENTINEL}")).unwrap();
    let corrupt_view = get_recipients_snapshot(&workspace);
    assert!(!corrupt_view.has_state);
    assert!(corrupt_view.problem.is_some());
    assert_eq!(
        failure_code(run_recipients_inference(&paths, &workspace, NOW)).0,
        RecipientsErrorCode::StateInvalid
    );
    assert_eq!(
        failure_code(confirm_recipient_category(
            &paths, &workspace, "manager", NOW
        ))
        .0,
        RecipientsErrorCode::StateInvalid
    );
    assert_eq!(
        fs::read_to_string(&state_path).unwrap(),
        format!("not json {PRIVATE_RAW_SENTINEL}")
    );
    let corrupt_json = serde_json::to_string(&corrupt_view).unwrap();
    assert!(!corrupt_json.contains(PRIVATE_RAW_SENTINEL));
}
