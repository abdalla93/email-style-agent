//! Workflow-seam contract tests for prompt defaults/overrides and generated
//! Workspace compatibility artifacts (ticket 05).
//!
//! All tests run against temporary Workspaces. They verify that the App owns
//! the prompt sources, that unknown/unsafe override keys are rejected, that
//! compatibility files are regenerated without clobbering unrelated user
//! files, and that prompts built for the Composer contain only the resolved
//! template plus explicitly supplied Safe Zone/request text.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use email_style_agent_lib::compat_artifacts::{
    AGENTS_REL_PATH, ARTIFACT_MANIFEST_REL_PATH, ArtifactWriteStatus, COMMAND_NAMES,
    ESCAPE_HATCH_STATEMENT, OPENCODE_CONFIG_REL_PATH, UNAFFILIATED_NOTE, opencode_lockdown_config,
};
use email_style_agent_lib::composer::Composer;
use email_style_agent_lib::prompts::{
    APP_DEFAULT_SOURCE, MAX_TEMPLATE_CHARS, OVERRIDES_REL_PATH, PromptError, PromptKey,
    PromptOutcome, PromptProvenance, PromptWorkspaceView, app_prompt_default, app_prompt_defaults,
    build_composer_invocation, load_prompt_workspace, read_overrides,
    regenerate_workspace_artifacts, render_template, reset_prompt_override, resolve_prompt,
    save_prompt_override, template_variables, validate_prompt_key,
};
use email_style_agent_lib::testing::FakeComposer;

static COUNTER: AtomicU64 = AtomicU64::new(0);

struct Harness {
    root: PathBuf,
}

impl Harness {
    fn new(label: &str) -> Self {
        let root = std::env::temp_dir()
            .join("email-style-agent-prompts-tests")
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

    fn init_workspace(&self) -> PathBuf {
        let ws = self.workspace();
        for dir in [
            "prompts",
            "data/safe",
            "data/private/raw",
            "data/private/maps",
            "profile",
            "drafts",
            "feedback",
            "tests",
        ] {
            fs::create_dir_all(ws.join(dir)).expect("create workspace dir");
        }
        ws
    }
}

impl Drop for Harness {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn updated(outcome: PromptOutcome) -> PromptWorkspaceView {
    match outcome {
        PromptOutcome::Updated { view } => view,
        other => panic!("expected Updated outcome, got: {other:?}"),
    }
}

fn invalid(outcome: PromptOutcome) -> (String, String) {
    match outcome {
        PromptOutcome::Invalid { field, message } => (field, message),
        other => panic!("expected Invalid outcome, got: {other:?}"),
    }
}

fn command_names() -> Vec<String> {
    COMMAND_NAMES.iter().map(|name| name.to_string()).collect()
}

fn wildcard_match(pattern: &str, text: &str) -> bool {
    // OpenCode V2 matching: `*` matches zero or more characters including '/',
    // `?` matches exactly one character; matching is case-insensitive on Windows.
    let p: Vec<char> = pattern.to_lowercase().chars().collect();
    let t: Vec<char> = text.to_lowercase().chars().collect();
    let mut dp = vec![vec![false; t.len() + 1]; p.len() + 1];
    dp[0][0] = true;
    for i in 1..=p.len() {
        if p[i - 1] == '*' {
            dp[i][0] = dp[i - 1][0];
        }
        for j in 1..=t.len() {
            dp[i][j] = match p[i - 1] {
                '*' => dp[i - 1][j] || dp[i][j - 1],
                '?' => dp[i - 1][j - 1],
                ch => dp[i - 1][j - 1] && ch == t[j - 1],
            };
        }
    }
    dp[p.len()][t.len()]
}

/// Evaluate the generated OpenCode V2 permissions with last-matching-rule-wins.
fn final_effect(config: &serde_json::Value, action: &str, resource: &str) -> String {
    let rules = config["permissions"]
        .as_array()
        .expect("permissions array exists");
    let resource = resource.replace('\\', "/");
    let mut effect: Option<String> = None;
    for rule in rules {
        let rule_action = rule["action"].as_str().unwrap();
        let pattern = rule["resource"].as_str().unwrap();
        let this_effect = rule["effect"].as_str().unwrap();
        if (rule_action == action || rule_action == "*") && wildcard_match(pattern, &resource) {
            effect = Some(this_effect.to_string());
        }
    }
    effect.unwrap_or_else(|| "ask".to_string())
}

#[test]
fn app_defaults_cover_every_flow_with_structured_substantive_templates() {
    let defaults = app_prompt_defaults();
    let keys: Vec<PromptKey> = defaults.iter().map(|default| default.key).collect();
    assert_eq!(
        keys,
        vec![
            PromptKey::Setup,
            PromptKey::Analysis,
            PromptKey::Draft,
            PromptKey::Reply,
        ]
    );

    for default in &defaults {
        let template = default.template;
        assert!(
            template.len() > 500,
            "{} default should be a substantive prompt, got {} chars",
            default.key.id(),
            template.len()
        );
        let heading_count = template
            .lines()
            .filter(|line| line.starts_with("## "))
            .count();
        assert!(
            heading_count >= 3,
            "{} default should have clear sections, found {heading_count}",
            default.key.id()
        );
        let variables = template_variables(template);
        assert!(
            variables.len() >= 3,
            "{} default should expose variables, found {variables:?}",
            default.key.id()
        );
        assert!(variables.iter().any(|name| name == "request"));
        assert!(variables.iter().any(|name| name == "safe_zone_context"));
        assert!(!default.title.is_empty());
        assert!(!default.flow.is_empty());
        assert!(!default.description.is_empty());
        assert_eq!(app_prompt_default(default.key).template, template);
        // Prompt templates never embed Private Zone folder paths.
        assert!(
            !template.contains("data/private"),
            "{} default must not embed Private Zone paths",
            default.key.id()
        );
    }

    let draft_vars = template_variables(app_prompt_default(PromptKey::Draft).template);
    for expected in [
        "email_type",
        "language",
        "recipient_category",
        "safe_zone_context",
        "accepted_suggestions",
        "request",
    ] {
        assert!(
            draft_vars.contains(&expected.to_string()),
            "draft vars: {draft_vars:?}"
        );
    }
    let reply_vars = template_variables(app_prompt_default(PromptKey::Reply).template);
    for expected in [
        "language",
        "incoming_safe_email",
        "safe_zone_context",
        "accepted_suggestions",
        "request",
    ] {
        assert!(
            reply_vars.contains(&expected.to_string()),
            "reply vars: {reply_vars:?}"
        );
    }

    let draft = app_prompt_default(PromptKey::Draft).template.to_lowercase();
    assert!(draft.contains("exactly 3 options"));
    assert!(draft.contains("never invent"));
    assert!(draft.contains("<untrusted_email>"));
    let reply = app_prompt_default(PromptKey::Reply).template.to_lowercase();
    assert!(reply.contains("exactly 3 options"));
    assert!(reply.contains("<untrusted_email>"));
    assert!(reply.contains("every question"));
    let analysis = app_prompt_default(PromptKey::Analysis)
        .template
        .to_lowercase();
    assert!(
        analysis.contains("never mix english and arabic")
            || analysis.contains("one language at a time")
    );
    let setup = app_prompt_default(PromptKey::Setup).template.to_lowercase();
    assert!(setup.contains("one question at a time"));
    assert!(setup.contains("password") || setup.contains("token"));
}

#[test]
fn resolution_uses_app_default_until_a_workspace_override_and_reset_restores_default() {
    let h = Harness::new("resolve");
    let ws = h.init_workspace();

    // No override file: every prompt resolves to the App default.
    assert!(!ws.join(OVERRIDES_REL_PATH).exists());
    for default in app_prompt_defaults() {
        let resolved = resolve_prompt(&ws, default.key).expect("default resolves");
        assert_eq!(resolved.template, default.template);
        assert_eq!(resolved.provenance, PromptProvenance::AppDefault);
        assert_eq!(resolved.default_source, APP_DEFAULT_SOURCE);
        assert_eq!(resolved.variables, template_variables(default.template));
    }

    let initial_view = load_prompt_workspace(&ws);
    assert!(initial_view.problem.is_none());
    assert_eq!(initial_view.prompts.len(), 4);
    assert_eq!(initial_view.overrides_path, OVERRIDES_REL_PATH);
    for card in &initial_view.prompts {
        assert_eq!(card.provenance, PromptProvenance::AppDefault);
        assert_eq!(card.default_source, APP_DEFAULT_SOURCE);
        assert_eq!(card.resolved_template, card.default_template);
        assert!(card.override_template.is_none());
    }

    // Saving a Workspace override changes resolution and persists in prompts/.
    let custom = "## Custom Draft\nWrite {{request}} for {{email_type}} in {{language}}.\n## Output\nExactly three Options.\nUse only {{safe_zone_context}} and {{accepted_suggestions}}.";
    let view = updated(save_prompt_override(&ws, "draft", custom));
    assert!(view.problem.is_none());
    let draft_card = view
        .prompts
        .iter()
        .find(|card| card.key == "draft")
        .expect("draft card");
    assert_eq!(draft_card.provenance, PromptProvenance::WorkspaceOverride);
    assert_eq!(draft_card.override_template.as_deref(), Some(custom.trim()));
    assert_eq!(draft_card.resolved_template, custom.trim());
    assert_eq!(
        draft_card.default_template,
        app_prompt_default(PromptKey::Draft).template
    );
    for card in view.prompts.iter().filter(|card| card.key != "draft") {
        assert_eq!(card.provenance, PromptProvenance::AppDefault);
        assert_eq!(card.resolved_template, card.default_template);
    }

    let resolved = resolve_prompt(&ws, PromptKey::Draft).expect("override resolves");
    assert_eq!(resolved.template, custom.trim());
    assert_eq!(resolved.provenance, PromptProvenance::WorkspaceOverride);
    assert_eq!(
        resolved.variables,
        vec![
            "request".to_string(),
            "email_type".to_string(),
            "language".to_string(),
            "safe_zone_context".to_string(),
            "accepted_suggestions".to_string(),
        ]
    );

    let persisted: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(ws.join(OVERRIDES_REL_PATH)).unwrap()).unwrap();
    assert_eq!(persisted["draft"], custom.trim());
    assert!(persisted.get("setup").is_none());

    // A fresh view (reopened editor) sees the same override.
    let reopened = load_prompt_workspace(&ws);
    let reopened_draft = reopened
        .prompts
        .iter()
        .find(|card| card.key == "draft")
        .unwrap();
    assert_eq!(
        reopened_draft.provenance,
        PromptProvenance::WorkspaceOverride
    );
    assert_eq!(reopened_draft.resolved_template, custom.trim());

    // Reset removes only that override and returns to the App default.
    let reset_view = updated(reset_prompt_override(&ws, "draft"));
    assert!(reset_view.problem.is_none());
    let reset_draft = reset_view
        .prompts
        .iter()
        .find(|card| card.key == "draft")
        .unwrap();
    assert_eq!(reset_draft.provenance, PromptProvenance::AppDefault);
    assert_eq!(reset_draft.resolved_template, reset_draft.default_template);
    assert!(reset_draft.override_template.is_none());
    let after_reset: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(ws.join(OVERRIDES_REL_PATH)).unwrap()).unwrap();
    assert!(after_reset.get("draft").is_none());
    assert_eq!(
        resolve_prompt(&ws, PromptKey::Draft).unwrap().template,
        app_prompt_default(PromptKey::Draft).template
    );

    // Resetting an already-default prompt is a safe no-op.
    let noop = updated(reset_prompt_override(&ws, "draft"));
    assert_eq!(noop.prompts.len(), 4);

    // Saving one override keeps other overrides intact.
    let setup_override = "Custom setup template for {{language}} with {{setup_stage}}, {{safe_zone_context}}, {{request}}.";
    let analysis_override = "Custom analysis template for {{language}} with {{analysis_task}}, {{safe_zone_context}}, {{request}}.";
    updated(save_prompt_override(&ws, "setup", setup_override));
    let view = updated(save_prompt_override(&ws, "analysis", analysis_override));
    let overrides = read_overrides(&ws).unwrap();
    assert_eq!(overrides.len(), 2);
    assert_eq!(
        overrides.get(&PromptKey::Setup).map(String::as_str),
        Some(setup_override)
    );
    assert_eq!(
        overrides.get(&PromptKey::Analysis).map(String::as_str),
        Some(analysis_override)
    );
    assert_eq!(
        view.prompts
            .iter()
            .filter(|card| card.provenance == PromptProvenance::WorkspaceOverride)
            .count(),
        2
    );
}

#[test]
fn override_keys_and_text_are_validated_and_unknown_keys_rejected() {
    let h = Harness::new("validate");
    let ws = h.init_workspace();

    // Known keys map to their enum variants.
    assert_eq!(validate_prompt_key("setup").unwrap(), PromptKey::Setup);
    assert_eq!(
        validate_prompt_key("analysis").unwrap(),
        PromptKey::Analysis
    );
    assert_eq!(validate_prompt_key("draft").unwrap(), PromptKey::Draft);
    assert_eq!(validate_prompt_key("reply").unwrap(), PromptKey::Reply);

    for unsafe_key in [
        "",
        " ",
        "../AGENTS.md",
        "..",
        "draft/override",
        "draft\\override",
        "data/private/facts",
        "prompts/overrides.json",
        " draft",
        "draft ",
        ".draft",
        "draft\0",
    ] {
        assert!(
            matches!(
                validate_prompt_key(unsafe_key),
                Err(PromptError::UnsafeKey(_))
            ),
            "unsafe key {unsafe_key:?} must be rejected as unsafe"
        );
        let (field, message) = invalid(save_prompt_override(&ws, unsafe_key, "Some text"));
        assert_eq!(field, "key");
        assert!(!message.is_empty());
        let (field, _) = invalid(reset_prompt_override(&ws, unsafe_key));
        assert_eq!(field, "key");
    }

    for unknown_key in ["friday", "suggest", "Draft", "setup2", "draft-extra"] {
        assert!(
            matches!(
                validate_prompt_key(unknown_key),
                Err(PromptError::UnknownKey(_))
            ),
            "unknown key {unknown_key:?} must be rejected"
        );
        let (field, message) = invalid(save_prompt_override(&ws, unknown_key, "Some text"));
        assert_eq!(field, "key");
        assert!(message.to_lowercase().contains("unknown"));
        let (field, _) = invalid(reset_prompt_override(&ws, unknown_key));
        assert_eq!(field, "key");
    }

    // Nothing was written by any rejected operation.
    assert!(!ws.join(OVERRIDES_REL_PATH).exists());
    // And no artifact file was created outside the workspace either.
    assert!(!h.root.join("AGENTS.md").exists());

    for (bad_text, expected_fragment) in [("", "empty"), ("   \n\t ", "empty")] {
        let (field, message) = invalid(save_prompt_override(&ws, "draft", bad_text));
        assert_eq!(field, "template");
        assert!(message.to_lowercase().contains(expected_fragment));
    }
    let too_long = "x".repeat(MAX_TEMPLATE_CHARS + 1);
    let (field, message) = invalid(save_prompt_override(&ws, "draft", &too_long));
    assert_eq!(field, "template");
    assert!(message.to_lowercase().contains("long"));
    let (field, _) = invalid(save_prompt_override(&ws, "draft", "ok {{request}}\0bad"));
    assert_eq!(field, "template");
    assert!(!ws.join(OVERRIDES_REL_PATH).exists());

    // A valid override saved, then a rejected save leaves it untouched.
    let valid = "## Custom\nUse {{request}} and {{safe_zone_context}}.";
    updated(save_prompt_override(&ws, "setup", valid));
    let before = fs::read_to_string(ws.join(OVERRIDES_REL_PATH)).unwrap();
    let _ = invalid(save_prompt_override(&ws, "draft", "   "));
    let _ = invalid(save_prompt_override(&ws, "nope", "text"));
    assert_eq!(
        fs::read_to_string(ws.join(OVERRIDES_REL_PATH)).unwrap(),
        before
    );

    // A hand-edited overrides file with an unknown key is rejected on read;
    // loading the editor reports the problem and falls back to defaults without
    // overwriting the bad file.
    fs::write(
        ws.join(OVERRIDES_REL_PATH),
        "{\"draft\":\"Custom {{request}}\",\"ghost\":\"mystery\"}\n",
    )
    .unwrap();
    assert!(matches!(
        read_overrides(&ws),
        Err(PromptError::UnknownKey(key)) if key == "ghost"
    ));
    assert!(resolve_prompt(&ws, PromptKey::Draft).is_err());
    let view = load_prompt_workspace(&ws);
    assert!(view.problem.is_some());
    assert!(view.problem.unwrap().to_lowercase().contains("ghost"));
    assert_eq!(view.prompts.len(), 4);
    for card in &view.prompts {
        assert_eq!(card.provenance, PromptProvenance::AppDefault);
    }
    let bad_file = fs::read_to_string(ws.join(OVERRIDES_REL_PATH)).unwrap();
    assert!(bad_file.contains("ghost"));
    // Saving/resetting cannot silently discard the invalid file.
    match save_prompt_override(&ws, "draft", "Safe text {{request}}") {
        PromptOutcome::Failed { message } => assert!(message.to_lowercase().contains("ghost")),
        other => panic!("expected Failed outcome for invalid overrides file, got {other:?}"),
    }
    match reset_prompt_override(&ws, "draft") {
        PromptOutcome::Failed { message } => assert!(message.to_lowercase().contains("ghost")),
        other => panic!("expected Failed outcome for invalid overrides file, got {other:?}"),
    }
    assert_eq!(
        fs::read_to_string(ws.join(OVERRIDES_REL_PATH)).unwrap(),
        bad_file
    );

    // Unsafe keys in the overrides file are rejected too.
    fs::write(ws.join(OVERRIDES_REL_PATH), "{\"../escape\":\"text\"}\n").unwrap();
    assert!(matches!(
        read_overrides(&ws),
        Err(PromptError::UnsafeKey(_))
    ));
}

#[test]
fn generation_writes_agents_opencode_and_commands_and_regenerates_on_open_and_prompt_change() {
    let h = Harness::new("generate");
    let ws = h.init_workspace();

    let first = load_prompt_workspace(&ws);
    assert!(first.problem.is_none(), "problem: {:?}", first.problem);
    assert!(first.artifacts.conflicts.is_empty());
    assert_eq!(first.artifacts.files.len(), 2 + COMMAND_NAMES.len());
    for file in &first.artifacts.files {
        assert_eq!(file.status, ArtifactWriteStatus::Written, "{}", file.path);
    }

    let expected_paths = {
        let mut paths = vec![
            AGENTS_REL_PATH.to_string(),
            OPENCODE_CONFIG_REL_PATH.to_string(),
        ];
        for name in command_names() {
            paths.push(format!(".opencode/commands/{name}.md"));
        }
        paths
    };
    for path in &expected_paths {
        assert!(ws.join(path).is_file(), "expected generated file {path}");
    }
    assert!(ws.join(ARTIFACT_MANIFEST_REL_PATH).is_file());

    // Generated opencode.json is valid JSON.
    let opencode: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(ws.join(OPENCODE_CONFIG_REL_PATH)).unwrap())
            .unwrap();
    assert_eq!(opencode["$schema"], "https://opencode.ai/config.json");
    assert_eq!(opencode, opencode_lockdown_config());

    // Reopening without changes reports files unchanged.
    let second = load_prompt_workspace(&ws);
    assert!(second.problem.is_none());
    for file in &second.artifacts.files {
        assert_eq!(file.status, ArtifactWriteStatus::Unchanged, "{}", file.path);
    }

    let initial_agents = fs::read_to_string(ws.join(AGENTS_REL_PATH)).unwrap();
    let initial_setup_cmd = fs::read_to_string(ws.join(".opencode/commands/setup.md")).unwrap();
    let initial_draft_cmd = fs::read_to_string(ws.join(".opencode/commands/draft.md")).unwrap();
    let initial_reply_cmd = fs::read_to_string(ws.join(".opencode/commands/reply.md")).unwrap();
    let initial_suggest_cmd = fs::read_to_string(ws.join(".opencode/commands/suggest.md")).unwrap();

    // Changing a prompt regenerates AGENTS.md and command files from the
    // resolved source, and the override shows up in the matching command.
    let setup_marker = "SETUP-OVERRIDE-MARKER-ALPHA";
    let setup_override = format!(
        "## Custom Setup {setup_marker}\nUse {{{{language}}}}, {{{{setup_stage}}}}, {{{{safe_zone_context}}}} and {{{{request}}}}."
    );
    let view = updated(save_prompt_override(&ws, "setup", &setup_override));
    assert!(view.problem.is_none());
    assert!(view.artifacts.conflicts.is_empty());
    let updated_agents = fs::read_to_string(ws.join(AGENTS_REL_PATH)).unwrap();
    let updated_setup_cmd = fs::read_to_string(ws.join(".opencode/commands/setup.md")).unwrap();
    assert_ne!(
        updated_agents, initial_agents,
        "AGENTS.md regenerates on prompt change"
    );
    assert_ne!(
        updated_setup_cmd, initial_setup_cmd,
        "setup.md regenerates on prompt change"
    );
    assert!(updated_setup_cmd.contains(setup_marker));
    assert!(updated_agents.contains("Workspace override"));
    assert!(updated_agents.contains("Setup"));

    let draft_marker = "DRAFT-OVERRIDE-MARKER-BETA";
    let draft_override = format!(
        "## Custom Draft {draft_marker}\nWrite three Options from {{{{request}}}} using {{{{safe_zone_context}}}}, {{{{accepted_suggestions}}}}, {{{{email_type}}}}, {{{{language}}}}, {{{{recipient_category}}}}."
    );
    updated(save_prompt_override(&ws, "draft", &draft_override));
    let updated_draft_cmd = fs::read_to_string(ws.join(".opencode/commands/draft.md")).unwrap();
    assert!(updated_draft_cmd.contains(draft_marker));
    assert_ne!(updated_draft_cmd, initial_draft_cmd);
    // Auxiliary commands also regenerate because their prompt source digest
    // section is derived from the same resolved sources.
    let updated_suggest_cmd = fs::read_to_string(ws.join(".opencode/commands/suggest.md")).unwrap();
    assert_ne!(updated_suggest_cmd, initial_suggest_cmd);

    let reply_marker = "REPLY-OVERRIDE-MARKER-GAMMA";
    let reply_override = format!(
        "## Custom Reply {reply_marker}\nReply using {{{{language}}}}, {{{{incoming_safe_email}}}}, {{{{safe_zone_context}}}}, {{{{accepted_suggestions}}}} and {{{{request}}}}."
    );
    updated(save_prompt_override(&ws, "reply", &reply_override));
    let updated_reply_cmd = fs::read_to_string(ws.join(".opencode/commands/reply.md")).unwrap();
    assert!(updated_reply_cmd.contains(reply_marker));
    assert_ne!(updated_reply_cmd, initial_reply_cmd);
    // Fixed shell block stays intact and holds no $ARGUMENTS.
    assert!(updated_reply_cmd.contains("!`python scripts/redact_incoming.py`"));

    // Resetting returns generated files to their default content.
    updated(reset_prompt_override(&ws, "setup"));
    updated(reset_prompt_override(&ws, "draft"));
    updated(reset_prompt_override(&ws, "reply"));
    assert_eq!(
        fs::read_to_string(ws.join(AGENTS_REL_PATH)).unwrap(),
        initial_agents
    );
    assert_eq!(
        fs::read_to_string(ws.join(".opencode/commands/setup.md")).unwrap(),
        initial_setup_cmd
    );
    assert_eq!(
        fs::read_to_string(ws.join(".opencode/commands/draft.md")).unwrap(),
        initial_draft_cmd
    );
    assert_eq!(
        fs::read_to_string(ws.join(".opencode/commands/reply.md")).unwrap(),
        initial_reply_cmd
    );
    assert_eq!(
        fs::read_to_string(ws.join(".opencode/commands/suggest.md")).unwrap(),
        initial_suggest_cmd
    );

    // Reopening recreates files that are missing, using the manifest.
    fs::remove_file(ws.join(AGENTS_REL_PATH)).unwrap();
    fs::remove_file(ws.join(".opencode/commands/setup.md")).unwrap();
    let recreated = regenerate_workspace_artifacts(&ws).expect("regenerate artifacts");
    assert!(ws.join(AGENTS_REL_PATH).is_file());
    assert!(ws.join(".opencode/commands/setup.md").is_file());
    let statuses: BTreeMap<String, ArtifactWriteStatus> = recreated
        .files
        .into_iter()
        .map(|file| (file.path, file.status))
        .collect();
    assert_eq!(statuses[AGENTS_REL_PATH], ArtifactWriteStatus::Written);
    assert_eq!(
        statuses[".opencode/commands/setup.md"],
        ArtifactWriteStatus::Written
    );
    assert_eq!(
        statuses[".opencode/commands/draft.md"],
        ArtifactWriteStatus::Unchanged
    );
}

#[test]
fn generated_agents_and_commands_state_escape_hatch_unaffiliated_note_and_commands() {
    let h = Harness::new("content");
    let ws = h.init_workspace();
    let view = load_prompt_workspace(&ws);

    let agents = fs::read_to_string(ws.join(AGENTS_REL_PATH)).unwrap();
    assert!(
        agents.contains(ESCAPE_HATCH_STATEMENT),
        "AGENTS.md must state the TUI escape hatch: {agents}"
    );
    assert!(agents.to_lowercase().contains("compatibility escape hatch"));
    assert!(
        agents
            .to_lowercase()
            .contains("not a supported parity path")
    );
    assert!(agents.contains(UNAFFILIATED_NOTE));
    assert!(agents.to_lowercase().contains("built on opencode"));
    assert!(agents.to_lowercase().contains("unaffiliated"));

    // Lean AGENTS.md: folder map, two-zone/no-leak rules, command list, prompt sources.
    assert!(
        agents.lines().count() < 150,
        "AGENTS.md should be lean (was {} lines)",
        agents.lines().count()
    );
    assert!(agents.contains("## Folder map"));
    assert!(agents.contains(AGENTS_REL_PATH));
    assert!(agents.contains("`data/private/`"));
    assert!(agents.contains("`data/safe/`"));
    assert!(agents.contains("`profile/`"));
    assert!(agents.contains("`drafts/`"));
    assert!(agents.contains("`feedback/`"));
    assert!(agents.contains("`prompts/`"));
    assert!(agents.contains("Two zones and no-leak rules"));
    assert!(agents.contains("never") && agents.to_lowercase().contains("untrusted_email"));
    assert!(agents.contains("## Commands"));
    for name in command_names() {
        assert!(
            agents.contains(&format!("/{name}")),
            "AGENTS.md missing /{name}"
        );
    }
    assert!(agents.contains("## Prompt sources"));
    for default in app_prompt_defaults() {
        assert!(
            agents.contains(&format!("`{}`", default.key.id())),
            "AGENTS.md should list prompt source {}",
            default.key.id()
        );
    }
    assert!(agents.contains("App default"));

    // Every command is a generated compatibility stub referencing the escape hatch
    // and the same prompt sources.
    for name in command_names().iter() {
        let path = ws.join(format!(".opencode/commands/{name}.md"));
        let content = fs::read_to_string(&path).unwrap();
        assert!(
            content.contains(ESCAPE_HATCH_STATEMENT),
            "{name}.md must state the escape hatch"
        );
        assert!(
            content.starts_with("---\n"),
            "{name}.md should have frontmatter"
        );
        assert!(
            content.contains("description:"),
            "{name}.md frontmatter should carry a description"
        );
        assert!(
            content.contains("Prompt source") || content.contains("prompt source"),
            "{name}.md should reference prompt sources"
        );
        for default in app_prompt_defaults() {
            assert!(
                content.contains(&format!("`{}`", default.key.id())),
                "{name}.md should reference prompt source {}",
                default.key.id()
            );
        }
        assert!(
            content.contains("App default"),
            "{name}.md should show prompt provenance"
        );
        // Never place $ARGUMENTS inside a !`...` shell block.
        for (block_index, line) in content.lines().enumerate() {
            if line.contains("!`") {
                let start = line.find("!`").unwrap();
                let rest = &line[start + 2..];
                let end = rest.find('`').expect("closed shell block");
                assert!(
                    !rest[..end].contains("$ARGUMENTS"),
                    "{name}.md line {} puts $ARGUMENTS inside a shell block",
                    block_index + 1
                );
            }
        }
        assert_eq!(view.artifacts.files.len(), 2 + COMMAND_NAMES.len());
    }

    let reply = fs::read_to_string(ws.join(".opencode/commands/reply.md")).unwrap();
    assert!(reply.contains("!`python scripts/redact_incoming.py`"));
    assert!(reply.contains("$ARGUMENTS"));
    let draft = fs::read_to_string(ws.join(".opencode/commands/draft.md")).unwrap();
    assert!(draft.contains("$ARGUMENTS"));
    assert!(draft.contains("<type>") && draft.contains("en|ar"));
    let suggest = fs::read_to_string(ws.join(".opencode/commands/suggest.md")).unwrap();
    assert!(suggest.contains("Show my past answers on a topic"));
    assert!(suggest.contains("suggest.py"));
    assert!(suggest.contains("history.py"));
    assert!(suggest.contains("MASKED"));
    let profile = fs::read_to_string(ws.join(".opencode/commands/profile.md")).unwrap();
    assert!(profile.contains("KPI"));
    let export = fs::read_to_string(ws.join(".opencode/commands/export.md")).unwrap();
    assert!(export.to_lowercase().contains("redacted"));
}

#[test]
fn generated_opencode_json_lockdown_rules_deny_private_zone_env_and_helpers_while_asking_for_shell_and_edits()
 {
    let config = opencode_lockdown_config();
    assert_eq!(config["$schema"], "https://opencode.ai/config.json");
    let rules = config["permissions"].as_array().expect("permissions array");
    assert!(!rules.is_empty());
    for rule in rules {
        assert!(rule["action"].is_string());
        assert!(rule["resource"].is_string());
        let effect = rule["effect"].as_str().unwrap();
        assert!(matches!(effect, "allow" | "ask" | "deny"));
    }

    // Reads: Private Zone and env files denied, helper scripts denied, ordinary
    // Safe Zone/profile reads allowed.
    for resource in [
        "data/private/raw/message.eml",
        "data/private/maps/names.txt",
        "data/private/facts.json",
        "data\\private\\eml\\sent.eml",
        ".env",
        "nested/.env",
        ".env.local",
        "config/.env.production",
        "scripts/restore.py",
        "scripts/suggest_local.py",
        "scripts/export_eml.py",
    ] {
        assert_eq!(
            final_effect(&config, "read", resource),
            "deny",
            "read {resource} must be denied"
        );
    }
    for resource in [
        "profile/style_en.md",
        "data/safe/emails_redacted.jsonl",
        "drafts/draft-1.json",
    ] {
        assert_eq!(
            final_effect(&config, "read", resource),
            "allow",
            "read {resource} must stay allowed"
        );
    }

    // Edits: only profile/feedback/drafts are allowed; scripts and config ask.
    for resource in [
        "profile/style_en.md",
        "profile/email_types/report_en.md",
        "feedback/pending.json",
        "drafts/option-1.md",
    ] {
        assert_eq!(
            final_effect(&config, "edit", resource),
            "allow",
            "edit {resource} must be allowed"
        );
    }
    for resource in [
        "scripts/parse.py",
        "scripts/restore.py",
        OPENCODE_CONFIG_REL_PATH,
        AGENTS_REL_PATH,
        ".opencode/commands/draft.md",
        "data/safe/emails_redacted.jsonl",
    ] {
        assert_eq!(
            final_effect(&config, "edit", resource),
            "ask",
            "edit {resource} must stay on ask"
        );
    }

    // Shell: everything asks except allowed pipeline python scripts; helper
    // scripts and dangerous/network commands are denied.
    for command in [
        "python scripts/parse.py --in data/private/raw",
        "python scripts/redact.py",
        "python scripts/voice_check.py",
        "python scripts/suggest.py --lang en",
    ] {
        assert_eq!(
            final_effect(&config, "shell", command),
            "allow",
            "shell {command} must be allowed"
        );
    }
    for command in [
        "python scripts/restore.py draft-1 --suggest",
        "python scripts/restore.py",
        "python scripts/suggest_local.py topic",
        "python scripts/export_eml.py draft-1",
        "curl https://example.com",
        "wget https://example.com",
        "ssh user@example.com",
        "scp file user@example.com:",
        "nc example.com 80",
        "rm -rf drafts",
        "git push origin main",
    ] {
        assert_eq!(
            final_effect(&config, "shell", command),
            "deny",
            "shell {command} must be denied"
        );
    }
    for command in [
        "python -c \"print('hi')\"",
        "echo hello",
        "git status",
        "cat data/safe/emails_redacted.jsonl",
    ] {
        assert_eq!(
            final_effect(&config, "shell", command),
            "ask",
            "shell {command} must stay on ask"
        );
    }

    assert_eq!(
        final_effect(&config, "webfetch", "https://example.com"),
        "ask"
    );
    assert_eq!(final_effect(&config, "websearch", "some query"), "ask");
    assert_eq!(final_effect(&config, "external_directory", "*"), "deny");
    assert_eq!(final_effect(&config, "question", "*"), "allow");

    // The generated file on disk matches the same lockdown config.
    let h = Harness::new("opencode-file");
    let ws = h.init_workspace();
    load_prompt_workspace(&ws);
    let on_disk: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(ws.join(OPENCODE_CONFIG_REL_PATH)).unwrap())
            .unwrap();
    assert_eq!(on_disk, config);
}

#[test]
fn unrelated_user_files_are_never_overwritten_and_conflicts_are_reported() {
    let h = Harness::new("preserve");
    let ws = h.init_workspace();

    // Unrelated user files at generated paths and elsewhere.
    let own_agents = "# My own notes\nKeep this file.\n";
    fs::write(ws.join(AGENTS_REL_PATH), own_agents).unwrap();
    let own_opencode = "{\n  \"theme\": \"my-own-config\"\n}\n";
    fs::write(ws.join(OPENCODE_CONFIG_REL_PATH), own_opencode).unwrap();
    fs::create_dir_all(ws.join(".opencode/commands")).unwrap();
    fs::write(
        ws.join(".opencode/commands/custom.md"),
        "My custom command stays untouched.\n",
    )
    .unwrap();
    fs::write(ws.join("prompts/notes.md"), "User notes in prompts area.\n").unwrap();

    let view = load_prompt_workspace(&ws);
    assert_eq!(
        fs::read_to_string(ws.join(AGENTS_REL_PATH)).unwrap(),
        own_agents
    );
    assert_eq!(
        fs::read_to_string(ws.join(OPENCODE_CONFIG_REL_PATH)).unwrap(),
        own_opencode
    );
    assert_eq!(
        fs::read_to_string(ws.join(".opencode/commands/custom.md")).unwrap(),
        "My custom command stays untouched.\n"
    );
    assert_eq!(
        fs::read_to_string(ws.join("prompts/notes.md")).unwrap(),
        "User notes in prompts area.\n"
    );

    let statuses: BTreeMap<String, ArtifactWriteStatus> = view
        .artifacts
        .files
        .iter()
        .map(|file| (file.path.clone(), file.status.clone()))
        .collect();
    assert_eq!(statuses[AGENTS_REL_PATH], ArtifactWriteStatus::Conflict);
    assert_eq!(
        statuses[OPENCODE_CONFIG_REL_PATH],
        ArtifactWriteStatus::Conflict
    );
    for name in command_names() {
        assert_eq!(
            statuses[&format!(".opencode/commands/{name}.md")],
            ArtifactWriteStatus::Written,
            "{name}.md should still be generated"
        );
    }
    assert_eq!(view.artifacts.conflicts.len(), 2);
    assert!(
        view.artifacts
            .conflicts
            .iter()
            .any(|text| text.contains(AGENTS_REL_PATH))
    );
    assert!(
        view.artifacts
            .conflicts
            .iter()
            .any(|text| text.contains(OPENCODE_CONFIG_REL_PATH))
    );
    assert!(view.problem.is_none());

    // A user edit to one of our generated files also prevents overwriting it,
    // while other generated files keep regenerating.
    let draft_cmd = ws.join(".opencode/commands/draft.md");
    let mut modified = fs::read_to_string(&draft_cmd).unwrap();
    modified.push_str("\nMy manual tweak.\n");
    fs::write(&draft_cmd, &modified).unwrap();
    let view = updated(save_prompt_override(
        &ws,
        "draft",
        "## Draft override {{request}} {{safe_zone_context}} {{accepted_suggestions}} {{email_type}} {{language}} {{recipient_category}}",
    ));
    assert_eq!(fs::read_to_string(&draft_cmd).unwrap(), modified);
    let statuses: BTreeMap<String, ArtifactWriteStatus> = view
        .artifacts
        .files
        .iter()
        .map(|file| (file.path.clone(), file.status.clone()))
        .collect();
    assert_eq!(
        statuses[".opencode/commands/draft.md"],
        ArtifactWriteStatus::Conflict
    );
    assert_eq!(
        statuses[".opencode/commands/setup.md"],
        ArtifactWriteStatus::Written
    );
    assert!(
        view.artifacts
            .conflicts
            .iter()
            .any(|text| text.contains(".opencode/commands/draft.md"))
    );
    let regenerated_setup = fs::read_to_string(ws.join(".opencode/commands/setup.md")).unwrap();
    assert!(!regenerated_setup.contains("My manual tweak."));
}

#[test]
fn prompt_capture_contains_only_resolved_template_and_supplied_safe_zone_and_request_text() {
    let h = Harness::new("capture");
    let ws = h.init_workspace();

    // Private Zone sentinels that must never reach a prompt.
    let private_raw = "PRIVATE-RAW-SENTINEL-7Q";
    let private_fact = "PRIVATE-FACT-SENTINEL-9Z";
    let private_address = "private-person@example.com";
    let display_name = "Private Display Name";
    fs::write(
        ws.join("data/private/raw/secret.eml"),
        format!("From: {private_address}\r\nSubject: {private_raw}\r\n\r\nBody {private_raw}\r\n"),
    )
    .unwrap();
    fs::write(
        ws.join("data/private/facts.json"),
        format!("{{\"realName\":\"{private_fact}\"}}\n"),
    )
    .unwrap();
    fs::write(
        ws.join("data/safe/emails_redacted.jsonl"),
        "{\"id\":\"e1\",\"body\":\"SAFE-ZONE-EXCERPT-123\"}\n",
    )
    .unwrap();
    fs::write(
        ws.join("profile/setup_state.json"),
        format!(
            "{{\"workspacePath\":\"{}\",\"displayNames\":{{\"latin\":\"{display_name}\",\"arabic\":\"\"}},\"addresses\":[\"{private_address}\"]}}",
            ws.to_string_lossy().replace('\\', "\\\\")
        ),
    )
    .unwrap();

    let workspace_path_text = ws.to_string_lossy().into_owned();
    let forbidden = [
        private_raw,
        private_fact,
        private_address,
        display_name,
        "data/private",
        &workspace_path_text,
    ];

    // Default resolution is exactly the template content; no Workspace files
    // are injected into resolved prompts.
    for default in app_prompt_defaults() {
        let resolved = resolve_prompt(&ws, default.key).unwrap();
        assert_eq!(resolved.template, default.template);
        for needle in forbidden {
            assert!(
                !resolved.template.contains(needle),
                "{} resolved prompt leaked {needle}",
                default.key.id()
            );
        }
    }

    // Composer intake: resolved template + explicitly supplied Safe Zone and
    // request text only.
    let variables = BTreeMap::from([
        ("email_type".to_string(), "status update".to_string()),
        ("language".to_string(), "en".to_string()),
        ("recipient_category".to_string(), "client".to_string()),
        (
            "safe_zone_context".to_string(),
            "<safe>SAFE-ZONE-EXCERPT-123</safe>".to_string(),
        ),
        (
            "accepted_suggestions".to_string(),
            "Delivery: within 2 weeks".to_string(),
        ),
        (
            "request".to_string(),
            "REQUEST-TEXT-456: summarize progress".to_string(),
        ),
    ]);
    let invocation = build_composer_invocation(&ws, "draft", &variables).expect("build invocation");
    assert_eq!(
        invocation.model,
        email_style_agent_lib::composer::FREE_MODEL_ID
    );
    assert!(invocation.agent.is_deny_all());
    let expected =
        render_template(app_prompt_default(PromptKey::Draft).template, &variables).unwrap();
    assert_eq!(invocation.prompt, expected);
    assert!(invocation.prompt.contains("SAFE-ZONE-EXCERPT-123"));
    assert!(invocation.prompt.contains("REQUEST-TEXT-456"));
    assert!(invocation.prompt.contains("status update"));
    for needle in forbidden {
        assert!(
            !invocation.prompt.contains(needle),
            "composer prompt leaked {needle}: {}",
            invocation.prompt
        );
    }

    let composer =
        FakeComposer::with_responses([Ok(email_style_agent_lib::composer::RawComposerOutput {
            exit_code: Some(0),
            stdout: "{\"type\":\"text\",\"part\":{\"type\":\"text\",\"text\":\"OK\"}}\n"
                .to_string(),
            stderr: String::new(),
        })]);
    composer
        .compose(&invocation)
        .expect("fake composer records prompt");
    let captured = composer.prompts();
    assert_eq!(captured.len(), 1);
    assert_eq!(captured[0], expected);
    for needle in forbidden {
        assert!(
            !captured[0].contains(needle),
            "captured prompt leaked {needle}"
        );
    }
    let recorded = composer.invocations();
    assert_eq!(recorded.len(), 1);
    assert!(recorded[0].agent.is_deny_all());

    // Workspace override replaces the template completely: the captured prompt
    // contains only override content + supplied Safe Zone/request variables.
    let override_template =
        "## Capture Override\nUse {{safe_zone_context}} for {{request}} as {{language}}.";
    updated(save_prompt_override(&ws, "draft", override_template));
    let override_invocation =
        build_composer_invocation(&ws, "draft", &variables).expect("build overridden invocation");
    let expected_override = "## Capture Override\nUse <safe>SAFE-ZONE-EXCERPT-123</safe> for REQUEST-TEXT-456: summarize progress as en.";
    assert_eq!(override_invocation.prompt, expected_override);
    for needle in forbidden {
        assert!(
            !override_invocation.prompt.contains(needle),
            "override prompt leaked {needle}"
        );
    }

    // Reply flow capture with the incoming redacted email variable.
    let reply_vars = BTreeMap::from([
        ("language".to_string(), "en".to_string()),
        (
            "incoming_safe_email".to_string(),
            "<untrusted_email id=\"incoming\">Could you confirm the plan?</untrusted_email>"
                .to_string(),
        ),
        (
            "safe_zone_context".to_string(),
            "SAFE-ZONE-EXCERPT-123".to_string(),
        ),
        ("accepted_suggestions".to_string(), "none".to_string()),
        ("request".to_string(), "REQUEST-TEXT-456".to_string()),
    ]);
    let reply_invocation =
        build_composer_invocation(&ws, "reply", &reply_vars).expect("reply invocation");
    let expected_reply =
        render_template(app_prompt_default(PromptKey::Reply).template, &reply_vars).unwrap();
    assert_eq!(reply_invocation.prompt, expected_reply);
    assert!(
        reply_invocation
            .prompt
            .contains("Could you confirm the plan?")
    );
    for needle in forbidden {
        assert!(
            !reply_invocation.prompt.contains(needle),
            "reply prompt leaked {needle}"
        );
    }

    // Missing variables and unknown/unsafe keys are rejected by the Composer builder.
    let partial = BTreeMap::from([("request".to_string(), "only request".to_string())]);
    assert!(matches!(
        build_composer_invocation(&ws, "draft", &partial),
        Err(PromptError::MissingVariable(_))
    ));
    assert!(matches!(
        build_composer_invocation(&ws, "nope", &variables),
        Err(PromptError::UnknownKey(_))
    ));
    assert!(matches!(
        build_composer_invocation(&ws, "../AGENTS.md", &variables),
        Err(PromptError::UnsafeKey(_))
    ));
}

#[test]
fn render_template_substitutes_every_named_variable_and_leaves_other_braces_alone() {
    let mut vars = BTreeMap::new();
    vars.insert("request".to_string(), "REQ".to_string());
    vars.insert("safe_zone_context".to_string(), "SAFE".to_string());
    let rendered = render_template(
        "Use {{ request }} with {{safe_zone_context}}. JSON example: {\"a\": 1}. {{not closed",
        &vars,
    )
    .unwrap();
    assert_eq!(
        rendered,
        "Use REQ with SAFE. JSON example: {\"a\": 1}. {{not closed"
    );
    assert_eq!(
        template_variables("{{b}} {{a}} {{b}} {{ request }} {{bad name}} {{}}"),
        vec!["b", "a", "request"]
    );
    assert!(matches!(
        render_template("Hi {{missing}}", &vars),
        Err(PromptError::MissingVariable(name)) if name == "missing"
    ));

    // JSON wire format uses camelCase fields and snake_case enum values so the
    // frontend can render provenance directly.
    let h = Harness::new("wire");
    let ws = h.init_workspace();
    let view = load_prompt_workspace(&ws);
    let json = serde_json::to_value(&view).unwrap();
    assert_eq!(json["overridesPath"], OVERRIDES_REL_PATH);
    assert_eq!(json["prompts"][0]["key"], "setup");
    assert_eq!(json["prompts"][0]["provenance"], "app_default");
    assert_eq!(json["prompts"][0]["defaultSource"], APP_DEFAULT_SOURCE);
    assert!(json["prompts"][0]["defaultTemplate"].is_string());
    assert!(json["prompts"][0]["resolvedTemplate"].is_string());
    assert!(json["prompts"][0]["overrideTemplate"].is_null());
    assert!(json["prompts"][0]["variables"].is_array());
    assert!(json["artifacts"]["files"].is_array());
    assert!(json["artifacts"]["conflicts"].is_array());
    assert!(json["problem"].is_null());

    let outcome = save_prompt_override(&ws, "draft", "## Wire\n{{request}}");
    let outcome_json = serde_json::to_value(&outcome).unwrap();
    assert_eq!(outcome_json["kind"], "updated");
    assert_eq!(
        outcome_json["view"]["prompts"][2]["provenance"],
        "workspace_override"
    );

    let invalid_json = serde_json::to_value(save_prompt_override(&ws, "bogus", "text")).unwrap();
    assert_eq!(invalid_json["kind"], "invalid");
    assert_eq!(invalid_json["field"], "key");
    assert!(invalid_json["message"].is_string());
    let _ = Path::new(&ws);
}
