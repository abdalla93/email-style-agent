//! Workflow-seam contract tests for first-run Workspace setup.
//!
//! These tests exercise the public Rust workflow entry points against temp
//! directories. No test reads mail; the raw/eml sentinel proves setup leaves
//! existing mail files untouched and creates no mail-derived artifacts.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use email_style_agent_lib::workspace::{
    DetectedOs, DisplayNames, SYNC_OVERRIDE_PHRASE, SetupEnvironment, SetupOutcome, SetupSnapshot,
    SetupStage, SetupState, SetupStatus, SyncRootEnv, SyncRootKind, complete_setup,
    load_setup_snapshot, submit_setup_addresses, submit_setup_names, submit_workspace_location,
    utc_timestamp_now,
};

static COUNTER: AtomicU64 = AtomicU64::new(0);

const T0: &str = "2026-12-15T09:00:00Z";
const T1: &str = "2026-12-15T09:01:00Z";
const T2: &str = "2026-12-15T09:02:00Z";
const T3: &str = "2026-12-15T09:03:00Z";

struct Harness {
    root: PathBuf,
    env: SetupEnvironment,
}

impl Harness {
    fn new(label: &str) -> Self {
        let root = std::env::temp_dir()
            .join("email-style-agent-workspace-tests")
            .join(format!(
                "{label}-{}-{}",
                std::process::id(),
                COUNTER.fetch_add(1, Ordering::Relaxed)
            ));
        fs::create_dir_all(&root).expect("create test root");
        let env = SetupEnvironment::for_tests(root.join("app-config").join("settings.json"));
        Self { root, env }
    }

    fn workspace(&self, relative: &str) -> PathBuf {
        self.root.join(relative)
    }

    fn workspace_str(&self, relative: &str) -> String {
        self.workspace(relative).to_string_lossy().into_owned()
    }

    fn snapshot(&self) -> SetupSnapshot {
        load_setup_snapshot(&self.env)
    }
}

impl Drop for Harness {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn updated(outcome: SetupOutcome) -> SetupSnapshot {
    match outcome {
        SetupOutcome::Updated { snapshot } => snapshot,
        other => panic!("expected Updated outcome, got: {other:?}"),
    }
}

fn invalid(outcome: SetupOutcome) -> (String, String) {
    match outcome {
        SetupOutcome::Invalid { field, message } => (field, message),
        other => panic!("expected Invalid outcome, got: {other:?}"),
    }
}

fn blocked(outcome: SetupOutcome) -> (String, String, String, bool) {
    match outcome {
        SetupOutcome::BlockedSyncRoot {
            path,
            root,
            message,
            override_phrase,
            override_rejected,
        } => {
            assert_eq!(override_phrase, SYNC_OVERRIDE_PHRASE);
            (path, root, message, override_rejected)
        }
        other => panic!("expected BlockedSyncRoot outcome, got: {other:?}"),
    }
}

fn complete_valid_setup(h: &Harness, relative: &str) -> SetupSnapshot {
    let snapshot = updated(submit_workspace_location(
        &h.env,
        T0,
        &h.workspace_str(relative),
        None,
    ));
    assert_eq!(snapshot.state.as_ref().unwrap().stage, SetupStage::Names);
    let snapshot = updated(submit_setup_names(
        &h.env,
        T1,
        DisplayNames {
            latin: "Abdelrahman El-Sayed".to_string(),
            arabic: "عبد الرحمن السيد".to_string(),
        },
    ));
    assert_eq!(
        snapshot.state.as_ref().unwrap().stage,
        SetupStage::Addresses
    );
    let snapshot = updated(submit_setup_addresses(
        &h.env,
        T2,
        vec![
            "abd@example.com".to_string(),
            "abdelrahman.sayed@example.org".to_string(),
        ],
    ));
    assert_eq!(snapshot.state.as_ref().unwrap().stage, SetupStage::Review);
    updated(complete_setup(&h.env, T3))
}

#[test]
fn fresh_creation_writes_two_zone_structure_and_completes_setup() {
    let h = Harness::new("fresh");
    let location = h.workspace("EmailWorkspace");

    let initial = h.snapshot();
    assert_eq!(initial.os, DetectedOs::detect());
    assert!(initial.workspace_path.is_none());
    assert!(initial.state.is_none());
    assert!(!initial.setup_complete);
    assert!(initial.problem.is_none());

    let snap = updated(submit_workspace_location(
        &h.env,
        T0,
        &location.to_string_lossy(),
        None,
    ));
    let state = snap.state.as_ref().expect("state after location");
    assert_eq!(state.stage, SetupStage::Names);
    assert_eq!(state.status, SetupStatus::InProgress);
    assert_eq!(state.timestamp, T0);
    assert_eq!(
        PathBuf::from(&state.workspace_path),
        location,
        "saved workspace path should match chosen folder"
    );
    assert!(!state.sync_override);
    assert!(state.sync_root.is_none());
    assert_eq!(snap.os, DetectedOs::detect());
    assert!(!snap.setup_complete);

    // Profile setup state and app-level setting exist right after choosing.
    let state_file = location.join("profile").join("setup_state.json");
    assert!(state_file.is_file());
    let raw: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&state_file).unwrap()).unwrap();
    assert_eq!(raw["stage"], "names");
    assert_eq!(raw["status"], "in_progress");
    assert_eq!(raw["timestamp"], T0);
    let settings: serde_json::Value = serde_json::from_str(
        &fs::read_to_string(&h.env.settings_path).expect("app settings written"),
    )
    .unwrap();
    assert_eq!(
        PathBuf::from(settings["workspacePath"].as_str().unwrap()),
        location
    );

    // Private Zone / Safe Zone structure is not created before final confirmation.
    assert!(!location.join("data").exists());

    let snap = updated(submit_setup_names(
        &h.env,
        T1,
        DisplayNames {
            latin: "Abdelrahman El-Sayed".to_string(),
            arabic: "عبد الرحمن السيد".to_string(),
        },
    ));
    let state = snap.state.as_ref().unwrap();
    assert_eq!(state.stage, SetupStage::Addresses);
    assert_eq!(state.timestamp, T1);
    assert_eq!(state.display_names.latin, "Abdelrahman El-Sayed");
    assert_eq!(state.display_names.arabic, "عبد الرحمن السيد");

    // Creating the Workspace before the review step is not allowed.
    let (field, _) = invalid(complete_setup(&h.env, T2));
    assert_eq!(field, "stage");
    assert!(!location.join("data").exists());

    let snap = updated(submit_setup_addresses(
        &h.env,
        T2,
        vec![
            "  abd@example.com ".to_string(),
            "abdelrahman.sayed@example.org".to_string(),
            "ABD@example.com".to_string(),
        ],
    ));
    let state = snap.state.as_ref().unwrap();
    assert_eq!(state.stage, SetupStage::Review);
    assert_eq!(state.status, SetupStatus::InProgress);
    assert_eq!(state.timestamp, T2);
    assert_eq!(
        state.addresses,
        vec![
            "abd@example.com".to_string(),
            "abdelrahman.sayed@example.org".to_string()
        ]
    );

    let snap = updated(complete_setup(&h.env, T3));
    assert!(snap.setup_complete);
    let state = snap.state.as_ref().unwrap();
    assert_eq!(state.stage, SetupStage::Complete);
    assert_eq!(state.status, SetupStatus::Completed);
    assert_eq!(state.timestamp, T3);
    assert_eq!(PathBuf::from(&state.workspace_path), location);

    // Workspace areas: Private Zone, Safe Zone, profile, drafts, feedback, tests, prompts.
    for dir in [
        "data/private/raw",
        "data/private/eml",
        "data/private/maps",
        "data/private/inbox",
        "data/private/restored",
        "data/private/review",
        "data/private/edits",
        "data/safe",
        "profile",
        "drafts",
        "feedback",
        "tests",
        "prompts",
    ] {
        assert!(
            location.join(dir).is_dir(),
            "expected Workspace folder {dir} to exist"
        );
    }
    let facts = location.join("data/private/facts.json");
    assert!(facts.is_file(), "facts.json area should exist");
    let facts_json: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&facts).unwrap()).unwrap();
    assert_eq!(facts_json, serde_json::json!({}));

    // Raw mail areas are empty: setup never reads or writes mail.
    assert_eq!(
        fs::read_dir(location.join("data/private/raw"))
            .unwrap()
            .count(),
        0
    );
    assert_eq!(
        fs::read_dir(location.join("data/private/eml"))
            .unwrap()
            .count(),
        0
    );

    // Ticket 05 owns AGENTS.md / opencode.json / commands; ticket 02 must not generate them.
    assert!(!location.join("AGENTS.md").exists());
    assert!(!location.join("opencode.json").exists());
    assert!(!location.join(".opencode").exists());
    assert!(!location.join("README.md").exists());

    // Persisted state matches wire format.
    let persisted: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&state_file).unwrap()).unwrap();
    assert_eq!(persisted["stage"], "complete");
    assert_eq!(persisted["status"], "completed");
    assert_eq!(persisted["timestamp"], T3);
    assert_eq!(persisted["displayNames"]["latin"], "Abdelrahman El-Sayed");
    assert_eq!(persisted["displayNames"]["arabic"], "عبد الرحمن السيد");
    assert_eq!(persisted["addresses"][0], "abd@example.com");
    assert_eq!(persisted["syncOverride"], false);

    // Reopening the app loads the completed Workspace.
    let reopened = h.snapshot();
    assert!(reopened.setup_complete);
    assert_eq!(reopened.state, snap.state);
    assert_eq!(reopened.workspace_path, snap.workspace_path);
    assert!(reopened.problem.is_none());
}

#[test]
fn closing_and_reopening_resumes_at_saved_step_with_answers() {
    let h = Harness::new("resume");
    let location = h.workspace_str("ResumeWorkspace");

    updated(submit_workspace_location(&h.env, T0, &location, None));

    // Simulate closing and reopening: a fresh environment reads the same files.
    let reopened_env = SetupEnvironment::for_tests(h.env.settings_path.clone());
    let snap = load_setup_snapshot(&reopened_env);
    assert!(!snap.setup_complete);
    assert!(snap.problem.is_none());
    let state = snap.state.expect("saved state loaded");
    assert_eq!(state.stage, SetupStage::Names);
    assert_eq!(state.workspace_path, location);
    assert_eq!(state.display_names, DisplayNames::default());
    assert!(state.addresses.is_empty());

    updated(submit_setup_names(
        &reopened_env,
        T1,
        DisplayNames {
            latin: "Mona".to_string(),
            arabic: "منى".to_string(),
        },
    ));

    // Close/reopen again: resumes at Addresses with names preserved.
    let reopened_again = SetupEnvironment::for_tests(h.env.settings_path.clone());
    let snap = load_setup_snapshot(&reopened_again);
    let state = snap.state.expect("saved state loaded");
    assert_eq!(state.stage, SetupStage::Addresses);
    assert_eq!(state.status, SetupStatus::InProgress);
    assert_eq!(state.timestamp, T1);
    assert_eq!(state.display_names.latin, "Mona");
    assert_eq!(state.display_names.arabic, "منى");

    // Resuming at Review works too.
    updated(submit_setup_addresses(
        &reopened_again,
        T2,
        vec!["mona@example.com".to_string()],
    ));
    let reopened_review = SetupEnvironment::for_tests(h.env.settings_path.clone());
    let snap = load_setup_snapshot(&reopened_review);
    assert_eq!(snap.state.as_ref().unwrap().stage, SetupStage::Review);
    assert_eq!(
        snap.state.as_ref().unwrap().addresses,
        vec!["mona@example.com".to_string()]
    );

    let snap = updated(complete_setup(&reopened_review, T3));
    assert!(snap.setup_complete);
    assert_eq!(snap.state.as_ref().unwrap().stage, SetupStage::Complete);
}

#[test]
fn sync_roots_are_blocked_until_the_user_types_the_explicit_override() {
    let blocked_cases: [(&str, &str); 6] = [
        ("OneDrive/EmailWorkspace", "OneDrive"),
        ("OneDrive - Personal/EmailWorkspace", "OneDrive"),
        ("Dropbox/EmailWorkspace", "Dropbox"),
        ("Google Drive/EmailWorkspace", "Google Drive"),
        ("GoogleDrive/EmailWorkspace", "Google Drive"),
        ("//fileserver/share/EmailWorkspace", "Network path"),
    ];

    for (relative, expected_root) in blocked_cases {
        let h = Harness::new("sync-block");
        let location = if relative.starts_with("//") {
            relative.to_string()
        } else {
            h.workspace_str(relative)
        };

        let (path, root, message, rejected) =
            blocked(submit_workspace_location(&h.env, T0, &location, None));
        assert_eq!(path, location);
        assert_eq!(root, expected_root);
        assert!(!rejected);
        assert!(
            message.to_lowercase().contains("override") || message.to_lowercase().contains("type"),
            "blocked message should tell the user how to override: {message}"
        );

        // Nothing was created, and the app still has no Workspace.
        if !relative.starts_with("//") {
            assert!(!h.workspace(relative).exists());
        }
        let snap = h.snapshot();
        assert!(snap.workspace_path.is_none());
        assert!(snap.state.is_none());
        assert!(!h.env.settings_path.exists());

        // A typed phrase that does not match is still blocked and flagged.
        let (_, root, _, rejected) = blocked(submit_workspace_location(
            &h.env,
            T0,
            &location,
            Some("yes please"),
        ));
        assert_eq!(root, expected_root);
        assert!(rejected);
        if !relative.starts_with("//") {
            assert!(!h.workspace(relative).exists());
        }
    }

    // Explicit typed override (with surrounding whitespace, case-insensitive)
    // allows the Workspace and is recorded in state.
    let h = Harness::new("sync-override");
    let location = h.workspace_str("OneDrive - Personal/EmailWorkspace");
    let snap = updated(submit_workspace_location(
        &h.env,
        T0,
        &location,
        Some("  use sync folder  "),
    ));
    let state = snap.state.as_ref().unwrap();
    assert_eq!(state.stage, SetupStage::Names);
    assert!(state.sync_override);
    assert_eq!(state.sync_root.as_deref(), Some("OneDrive"));
    assert!(h.workspace("OneDrive - Personal/EmailWorkspace").is_dir());

    // The override survives resume and completion.
    let reopened = load_setup_snapshot(&h.env);
    assert!(reopened.state.as_ref().unwrap().sync_override);
    updated(submit_setup_names(
        &h.env,
        T1,
        DisplayNames {
            latin: "Override User".to_string(),
            arabic: "مستخدم".to_string(),
        },
    ));
    updated(submit_setup_addresses(
        &h.env,
        T2,
        vec!["override@example.com".to_string()],
    ));
    let done = updated(complete_setup(&h.env, T3));
    assert!(done.setup_complete);
    assert_eq!(
        done.state.as_ref().unwrap().sync_root.as_deref(),
        Some("OneDrive")
    );
    assert!(
        h.workspace("OneDrive - Personal/EmailWorkspace/data/private/raw")
            .is_dir()
    );
}

#[test]
fn unc_and_network_paths_are_blocked_and_other_locations_are_allowed() {
    let h = Harness::new("network");

    for network in [
        r"\\fileserver\share\EmailWorkspace",
        r"\\?\UNC\fileserver\share\EmailWorkspace",
        "//fileserver/share/EmailWorkspace",
    ] {
        let (_, root, _, _) = blocked(submit_workspace_location(&h.env, T0, network, None));
        assert_eq!(root, "Network path");
    }

    // A path merely containing "dropbox" as part of an unrelated folder name is not a sync root.
    let snap = updated(submit_workspace_location(
        &h.env,
        T0,
        &h.workspace_str("projects/dropboxnotes/EmailWorkspace"),
        None,
    ));
    assert_eq!(snap.state.as_ref().unwrap().stage, SetupStage::Names);
}

#[test]
fn environment_sync_roots_are_blocked_even_when_the_folder_name_is_custom() {
    let mut h = Harness::new("env-sync");
    let cloud = h.workspace("MyCloudFolder");
    fs::create_dir_all(&cloud).unwrap();
    h.env.sync_roots.push(SyncRootEnv {
        kind: SyncRootKind::OneDrive,
        path: cloud.clone(),
    });

    let ws = cloud.join("EmailWorkspace");
    let (_, root, _, _) = blocked(submit_workspace_location(
        &h.env,
        T0,
        &ws.to_string_lossy(),
        None,
    ));
    assert_eq!(root, "OneDrive");
    assert!(!ws.exists());

    let snap = updated(submit_workspace_location(
        &h.env,
        T0,
        &ws.to_string_lossy(),
        Some(SYNC_OVERRIDE_PHRASE),
    ));
    assert!(snap.state.as_ref().unwrap().sync_override);
    assert_eq!(
        snap.state.as_ref().unwrap().sync_root.as_deref(),
        Some("OneDrive")
    );
    assert!(ws.is_dir());
}

#[test]
fn invalid_locations_names_and_addresses_are_rejected_with_actionable_fields() {
    let h = Harness::new("invalid");

    for bad in ["", "   "] {
        let (field, message) = invalid(submit_workspace_location(&h.env, T0, bad, None));
        assert_eq!(field, "location");
        assert!(message.to_lowercase().contains("path"));
    }
    let (field, message) = invalid(submit_workspace_location(
        &h.env,
        T0,
        "relative/workspace",
        None,
    ));
    assert_eq!(field, "location");
    assert!(message.to_lowercase().contains("full") || message.to_lowercase().contains("absolute"));
    assert!(!h.env.settings_path.exists());

    // Names require at least one of Latin or Arabic.
    let snapshot = updated(submit_workspace_location(
        &h.env,
        T0,
        &h.workspace_str("ValidatedWorkspace"),
        None,
    ));
    let (field, message) = invalid(submit_setup_names(
        &h.env,
        T1,
        DisplayNames {
            latin: "  ".to_string(),
            arabic: " ".to_string(),
        },
    ));
    assert_eq!(field, "names");
    assert!(message.to_lowercase().contains("name"));
    assert_eq!(
        h.snapshot().state.unwrap().stage,
        SetupStage::Names,
        "invalid names must not advance the stage"
    );
    assert_eq!(snapshot.state.unwrap().stage, SetupStage::Names);

    // Arabic-only names are accepted.
    updated(submit_setup_names(
        &h.env,
        T1,
        DisplayNames {
            latin: "".to_string(),
            arabic: "  منى  ".to_string(),
        },
    ));
    let resumed = h.snapshot().state.unwrap();
    assert_eq!(resumed.stage, SetupStage::Addresses);
    assert_eq!(resumed.display_names.arabic, "منى");

    // Addresses: at least one, valid basic email shape, Unicode local parts allowed.
    for bad in [
        vec![],
        vec!["".to_string()],
        vec!["not-an-email".to_string()],
    ] {
        let (field, message) = invalid(submit_setup_addresses(&h.env, T2, bad));
        assert_eq!(field, "addresses");
        assert!(
            message.to_lowercase().contains("address"),
            "message should name addresses: {message}"
        );
    }
    for bad in [
        "a@b",
        "@example.com",
        "a@",
        "a b@example.com",
        "a@b c.com",
        "a@@example.com",
        "a@.com",
    ] {
        let (field, _) = invalid(submit_setup_addresses(&h.env, T2, vec![bad.to_string()]));
        assert_eq!(field, "addresses", "{bad} should be rejected");
    }
    assert_eq!(
        h.snapshot().state.unwrap().stage,
        SetupStage::Addresses,
        "invalid addresses must not advance the stage"
    );

    let snap = updated(submit_setup_addresses(
        &h.env,
        T2,
        vec![
            "  mona@example.com  ".to_string(),
            "منى@example.com".to_string(),
        ],
    ));
    let state = snap.state.unwrap();
    assert_eq!(state.stage, SetupStage::Review);
    assert_eq!(
        state.addresses,
        vec![
            "mona@example.com".to_string(),
            "منى@example.com".to_string()
        ]
    );
}

#[test]
fn choosing_an_existing_workspace_resumes_or_opens_it_without_resetting_progress() {
    let h = Harness::new("existing");
    let location = h.workspace_str("ExistingWorkspace");

    // Start a workspace and advance to Addresses.
    updated(submit_workspace_location(&h.env, T0, &location, None));
    updated(submit_setup_names(
        &h.env,
        T1,
        DisplayNames {
            latin: "Layla".to_string(),
            arabic: "ليلى".to_string(),
        },
    ));
    let saved_before =
        fs::read_to_string(h.workspace("ExistingWorkspace/profile/setup_state.json")).unwrap();

    // Simulate app-level settings being lost, then choosing the same folder again.
    fs::remove_file(&h.env.settings_path).unwrap();
    assert!(h.snapshot().state.is_none());
    let snap = updated(submit_workspace_location(&h.env, T2, &location, None));
    let state = snap.state.as_ref().unwrap();
    assert_eq!(state.stage, SetupStage::Addresses, "resumes saved step");
    assert_eq!(state.display_names.latin, "Layla");
    assert_eq!(
        state.timestamp, T1,
        "resume does not rewrite progress timestamp"
    );
    assert_eq!(
        fs::read_to_string(h.workspace("ExistingWorkspace/profile/setup_state.json")).unwrap(),
        saved_before
    );
    assert!(
        h.env.settings_path.exists(),
        "workspace path persisted again"
    );

    // Finish, lose settings, choose the same folder: opens as completed, not recreated.
    updated(submit_setup_addresses(
        &h.env,
        T2,
        vec!["layla@example.com".to_string()],
    ));
    updated(complete_setup(&h.env, T3));
    fs::remove_file(&h.env.settings_path).unwrap();
    let snap = updated(submit_workspace_location(&h.env, T3, &location, None));
    assert!(snap.setup_complete);
    assert_eq!(snap.state.as_ref().unwrap().stage, SetupStage::Complete);
    assert_eq!(snap.state.as_ref().unwrap().display_names.latin, "Layla");
}

#[test]
fn corrupt_setup_state_is_reported_and_never_overwritten() {
    let h = Harness::new("corrupt");
    let location = h.workspace("BrokenWorkspace");
    fs::create_dir_all(location.join("profile")).unwrap();
    let state_file = location.join("profile/setup_state.json");
    fs::write(&state_file, "{ this is not json").unwrap();

    let (field, message) = invalid(submit_workspace_location(
        &h.env,
        T0,
        &location.to_string_lossy(),
        None,
    ));
    assert_eq!(field, "location");
    assert!(message.contains("setup_state.json"));
    assert_eq!(
        fs::read_to_string(&state_file).unwrap(),
        "{ this is not json"
    );
    assert!(!h.env.settings_path.exists());

    // If app settings already point at a corrupt workspace, reopening reports the problem.
    fs::create_dir_all(h.env.settings_path.parent().unwrap()).unwrap();
    let settings = serde_json::json!({ "workspacePath": location.to_string_lossy() });
    fs::write(
        &h.env.settings_path,
        serde_json::to_string(&settings).unwrap(),
    )
    .unwrap();
    let snap = h.snapshot();
    assert!(snap.state.is_none());
    assert!(!snap.setup_complete);
    assert!(snap.problem.is_some());
    assert!(snap.problem.unwrap().contains("setup_state.json"));
}

#[test]
fn missing_workspace_folder_from_settings_is_reported_as_a_problem() {
    let h = Harness::new("missing");
    let missing = h.workspace("GoneWorkspace");
    fs::create_dir_all(h.env.settings_path.parent().unwrap()).unwrap();
    let settings = serde_json::json!({ "workspacePath": missing.to_string_lossy() });
    fs::write(
        &h.env.settings_path,
        serde_json::to_string(&settings).unwrap(),
    )
    .unwrap();

    let snap = h.snapshot();
    assert!(snap.state.is_none());
    assert!(!snap.setup_complete);
    assert!(!snap.workspace_exists);
    let problem = snap.problem.expect("missing folder reported");
    assert!(problem.contains("GoneWorkspace") || problem.to_lowercase().contains("not found"));
}

#[test]
fn structure_creation_preserves_existing_facts_and_leaves_raw_mail_untouched() {
    let h = Harness::new("preserve");
    let location = h.workspace("ExistingFilesWorkspace");
    let raw_dir = location.join("data/private/raw");
    fs::create_dir_all(&raw_dir).unwrap();
    let sentinel = raw_dir.join("sent-message.eml");
    let sentinel_bytes =
        b"From: someone@example.com\r\nSubject: Sentinels are data, not mail read by setup\r\n";
    fs::write(&sentinel, sentinel_bytes).unwrap();
    let facts = location.join("data/private/facts.json");
    fs::write(&facts, "{\"existing\": true}\n").unwrap();

    let snap = complete_valid_setup(&h, "ExistingFilesWorkspace");
    assert!(snap.setup_complete);
    assert_eq!(fs::read(&sentinel).unwrap(), sentinel_bytes);
    assert_eq!(
        fs::read_to_string(&facts).unwrap(),
        "{\"existing\": true}\n"
    );
    let raw_entries: Vec<_> = fs::read_dir(&raw_dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(
        raw_entries,
        vec![std::ffi::OsString::from("sent-message.eml")]
    );
    // No parsed/redacted mail artifacts were created by setup.
    assert!(!location.join("data/private/parsed_raw.jsonl").exists());
    assert!(!location.join("data/safe/emails_redacted.jsonl").exists());
}

#[test]
fn wire_format_and_os_detection_are_explicit_for_the_frontend() {
    let mut h = Harness::new("wire");
    h.env.os = DetectedOs {
        id: "plan9".to_string(),
        label: "Plan 9 (test OS)".to_string(),
    };

    let snapshot = h.snapshot();
    let json = serde_json::to_value(&snapshot).unwrap();
    assert_eq!(json["os"]["id"], "plan9");
    assert_eq!(json["os"]["label"], "Plan 9 (test OS)");
    assert_eq!(json["setupComplete"], false);
    assert!(json["workspacePath"].is_null());
    assert!(json["workspaceExists"].is_boolean());

    let outcome = submit_workspace_location(
        &h.env,
        T0,
        &h.workspace_str("OneDrive/EmailWorkspace"),
        None,
    );
    let blocked_json = serde_json::to_value(&outcome).unwrap();
    assert_eq!(blocked_json["kind"], "blocked_sync_root");
    assert_eq!(blocked_json["root"], "OneDrive");
    assert_eq!(blocked_json["overridePhrase"], SYNC_OVERRIDE_PHRASE);
    assert_eq!(blocked_json["overrideRejected"], false);

    let updated_json = serde_json::to_value(updated(submit_workspace_location(
        &h.env,
        T0,
        &h.workspace_str("WireWorkspace"),
        None,
    )))
    .unwrap();
    assert_eq!(updated_json["os"]["label"], "Plan 9 (test OS)");
    assert_eq!(updated_json["workspaceExists"], true);
    assert_eq!(updated_json["state"]["stage"], "names");
    assert_eq!(updated_json["state"]["status"], "in_progress");
    assert_eq!(updated_json["state"]["timestamp"], T0);
    assert!(updated_json["state"]["displayNames"].is_object());

    // Detected OS is derived from the running platform, not hardcoded.
    let detected = DetectedOs::detect();
    assert_eq!(detected.id, std::env::consts::OS);
    assert!(!detected.label.is_empty());
    #[cfg(windows)]
    assert!(detected.label.to_lowercase().contains("windows"));
}

#[test]
fn app_settings_preserve_workspace_path_and_active_profile_side_by_side() {
    use email_style_agent_lib::provider_profiles::{AppSettings, FileSettingsStore, SettingsStore};

    let h = Harness::new("shared-settings");
    let store = FileSettingsStore::new(h.env.settings_path.clone());

    // Provider selection saved first, then Workspace chosen.
    store
        .save(&AppSettings {
            active_profile_id: "nvidia-nim".to_string(),
        })
        .expect("save provider profile");
    updated(submit_workspace_location(
        &h.env,
        T0,
        &h.workspace_str("SharedSettingsWorkspace"),
        None,
    ));
    let raw: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&h.env.settings_path).unwrap()).unwrap();
    assert_eq!(raw["activeProfileId"], "nvidia-nim");
    assert_eq!(
        PathBuf::from(raw["workspacePath"].as_str().unwrap()),
        h.workspace("SharedSettingsWorkspace")
    );

    // Switching Provider later keeps the Workspace path and startup snapshot intact.
    store
        .save(&AppSettings {
            active_profile_id: "opencode-free".to_string(),
        })
        .expect("switch provider profile");
    let raw: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&h.env.settings_path).unwrap()).unwrap();
    assert_eq!(raw["activeProfileId"], "opencode-free");
    assert_eq!(
        PathBuf::from(raw["workspacePath"].as_str().unwrap()),
        h.workspace("SharedSettingsWorkspace")
    );
    let snap = h.snapshot();
    assert!(snap.state.is_some());
    assert_eq!(snap.state.unwrap().stage, SetupStage::Names);
}

#[test]
fn generated_timestamps_are_rfc3339_utc_and_states_round_trip() {
    let now = utc_timestamp_now();
    assert_eq!(
        now.len(),
        20,
        "timestamp should look like 2026-12-15T09:00:00Z: {now}"
    );
    assert!(now.ends_with('Z'));
    assert_eq!(&now[4..5], "-");
    assert_eq!(&now[7..8], "-");
    assert_eq!(&now[10..11], "T");
    assert_eq!(&now[13..14], ":");
    assert_eq!(&now[16..17], ":");
    assert!(now[..4].parse::<u32>().unwrap() >= 2026);

    let state = SetupState {
        stage: SetupStage::Names,
        status: SetupStatus::InProgress,
        timestamp: T0.to_string(),
        workspace_path: "C:\\Users\\me\\EmailWorkspace".to_string(),
        display_names: DisplayNames {
            latin: "Mona".to_string(),
            arabic: "منى".to_string(),
        },
        addresses: vec!["mona@example.com".to_string()],
        sync_override: false,
        sync_root: None,
    };
    let text = serde_json::to_string(&state).unwrap();
    let back: SetupState = serde_json::from_str(&text).unwrap();
    assert_eq!(back, state);
}
