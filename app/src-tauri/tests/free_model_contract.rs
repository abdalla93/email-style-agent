//! Workflow-seam contract tests for the free-model pipe.
//!
//! These tests run the Rust core headlessly against `FakeComposer`. They
//! exercise the public workflow entry point (`run_free_model_test`) rather
//! than internal parser helpers so refactors stay safe.

use email_style_agent_lib::composer::{
    ComposerFailure, ComposerInvocation, FREE_MODEL_ID, PermissionRule, RawComposerOutput,
    WRITER_AGENT_ID, build_run_args, generated_opencode_config,
};
use email_style_agent_lib::free_model::{
    FREE_MODEL_TEST_PROMPT, FreeModelErrorCode, FreeModelFailure, FreeModelTestOutcome,
    free_model_profile, run_free_model_test,
};
use email_style_agent_lib::testing::FakeComposer;

const SUCCESS_STREAM: &str = r#"{"type":"step_start","timestamp":1797288545201,"sessionID":"ses_test","part":{"type":"step-start"}}
{"type":"text","timestamp":1797288545202,"sessionID":"ses_test","part":{"type":"text","text":"OK"}}
{"type":"step_finish","timestamp":1797288545203,"sessionID":"ses_test","part":{"type":"step-finish","reason":"stop","cost":0,"tokens":{"input":10106,"output":3,"reasoning":0,"cache":{"read":768,"write":0}}}}
"#;

/// Captured from `opencode run --model opencode/deepseek-v4.1-flash-free --agent email-writer --format json --archived ...` (OpenCode v2.5.1) while the free limit was exhausted.
const FREE_LIMIT_STREAM: &str = r#"{"type":"step_start","timestamp":1797288545201,"sessionID":"ses_test","part":{"type":"step-start"}}
{"type":"error","timestamp":1797288545217,"sessionID":"ses_test","error":{"type":"provider.free-limit","message":"Free usage limit reached. Connect a provider or subscribe to OpenCode Go to keep going, or switch models.","status":429,"response":{"body":"{\"type\":\"error\",\"error\":{\"type\":\"FreeUsageLimitError\",\"message\":\"Free usage limit reached. Free models work in OpenCode (https://opencode.ai); subscribe to OpenCode Go to keep going: https://opencode.ai/go\"}}"},"retryAfterMs":3909000}}
"#;

fn raw(stdout: &str, exit_code: Option<i32>) -> RawComposerOutput {
    RawComposerOutput {
        exit_code,
        stdout: stdout.to_string(),
        stderr: String::new(),
    }
}

fn raw_with_stderr(stdout: &str, stderr: &str, exit_code: Option<i32>) -> RawComposerOutput {
    RawComposerOutput {
        exit_code,
        stdout: stdout.to_string(),
        stderr: stderr.to_string(),
    }
}

fn failure(outcome: FreeModelTestOutcome) -> FreeModelFailure {
    match outcome {
        FreeModelTestOutcome::Failure(failure) => failure,
        other => panic!("expected a failure outcome, got: {other:?}"),
    }
}

#[test]
fn success_returns_reply_text_tokens_and_zero_cost() {
    let composer = FakeComposer::with_responses([Ok(raw(SUCCESS_STREAM, Some(0)))]);

    let outcome = run_free_model_test(&composer, FREE_MODEL_TEST_PROMPT);

    match outcome {
        FreeModelTestOutcome::Success(success) => {
            assert_eq!(success.reply_text, "OK");
            assert_eq!(success.cost_usd, 0.0);
            assert_eq!(success.tokens.input, 10106);
            assert_eq!(success.tokens.output, 3);
            assert_eq!(success.tokens.reasoning, 0);
            assert_eq!(success.tokens.cache_read, 768);
            assert_eq!(success.tokens.cache_write, 0);
            assert_eq!(success.model, FREE_MODEL_ID);
            assert_eq!(success.agent, WRITER_AGENT_ID);
        }
        other => panic!("expected success, got: {other:?}"),
    }
    assert_eq!(composer.prompts(), vec![FREE_MODEL_TEST_PROMPT]);
}

#[test]
fn multiple_text_events_are_combined_in_order() {
    let stream = r#"{"type":"step_start","part":{"type":"step-start"}}
{"type":"text","part":{"type":"text","text":"First paragraph."}}
{"type":"text","part":{"type":"text","text":"Second paragraph."}}
{"type":"step_finish","part":{"type":"step-finish","cost":0,"tokens":{"input":10,"output":7,"reasoning":0,"cache":{"read":0,"write":0}}}}
"#;
    let composer = FakeComposer::with_responses([Ok(raw(stream, Some(0)))]);

    let outcome = run_free_model_test(&composer, FREE_MODEL_TEST_PROMPT);

    match outcome {
        FreeModelTestOutcome::Success(success) => {
            assert_eq!(success.reply_text, "First paragraph.\nSecond paragraph.");
            assert_eq!(success.tokens.output, 7);
        }
        other => panic!("expected success, got: {other:?}"),
    }
}

#[test]
fn missing_opencode_cli_maps_to_distinct_state() {
    let composer = FakeComposer::with_responses([Err(ComposerFailure::OpenCodeMissing)]);

    let failure = failure(run_free_model_test(&composer, FREE_MODEL_TEST_PROMPT));

    assert_eq!(failure.code, FreeModelErrorCode::OpencodeMissing);
    assert!(failure.title.to_lowercase().contains("opencode"));
    assert!(
        failure.message.to_lowercase().contains("not found")
            || failure.message.to_lowercase().contains("could not find")
    );
    let hint = failure
        .hint
        .expect("missing CLI should have an actionable hint");
    assert!(hint.to_lowercase().contains("install"));
    assert!(!failure.can_switch_to_fallback);
}

#[test]
fn real_composer_reports_missing_binary_as_opencode_missing() {
    let composer = email_style_agent_lib::composer::OpenCodeComposer::with_binary(
        "definitely-not-an-installed-opencode-binary-xyz",
    );

    let failure = failure(run_free_model_test(&composer, FREE_MODEL_TEST_PROMPT));

    assert_eq!(failure.code, FreeModelErrorCode::OpencodeMissing);
}

#[test]
fn not_signed_in_maps_to_distinct_state_with_login_hint() {
    let auth_event = r#"{"type":"error","error":{"type":"provider.auth","message":"Not logged in. Run `opencode auth login`."}}
"#;
    let cases = vec![
        raw(auth_event, Some(1)),
        raw_with_stderr(
            "",
            "Error: Not signed in to OpenCode. Run `opencode auth login` in a terminal.",
            Some(1),
        ),
        raw(
            r#"{"type":"error","error":{"type":"unknown","message":"Unauthorized (401): no credentials for provider opencode"}}
"#,
            Some(1),
        ),
    ];

    for case in cases {
        let composer = FakeComposer::with_responses([Ok(case)]);
        let failure = failure(run_free_model_test(&composer, FREE_MODEL_TEST_PROMPT));
        assert_eq!(failure.code, FreeModelErrorCode::NotSignedIn);
        assert!(
            failure.title.to_lowercase().contains("signed in")
                || failure.title.to_lowercase().contains("sign")
        );
        let hint = failure
            .hint
            .expect("not-signed-in should have an actionable hint");
        assert!(hint.to_lowercase().contains("opencode auth login"));
        assert!(!failure.can_switch_to_fallback);
    }
}

#[test]
fn free_limit_and_429_map_to_fallback_hint() {
    let generic_429 = r#"{"type":"error","error":{"type":"provider.rate-limit","message":"Too many requests","status":429}}
"#;
    let cases = vec![raw(FREE_LIMIT_STREAM, Some(1)), raw(generic_429, Some(1))];

    for case in cases {
        let composer = FakeComposer::with_responses([Ok(case)]);
        let failure = failure(run_free_model_test(&composer, FREE_MODEL_TEST_PROMPT));
        assert_eq!(failure.code, FreeModelErrorCode::FreeLimit);
        assert!(failure.can_switch_to_fallback);
        let hint = failure
            .hint
            .expect("free limit should have a fallback hint");
        assert!(hint.contains("NVIDIA NIM"), "hint was: {hint}");
        assert!(hint.to_lowercase().contains("fallback"), "hint was: {hint}");
        assert!(failure.title.to_lowercase().contains("limit"));
    }
}

#[test]
fn malformed_output_maps_to_distinct_state() {
    let cases = vec![
        raw("not json at all\n", Some(0)),
        raw("{\"type\":\"text\",\"part\":{}}\n", Some(0)),
        raw(
            "{\"type\":\"text\",\"part\":{\"text\":\"OK\"}}\n{broken json\n",
            Some(0),
        ),
        raw("[]\n", Some(0)),
    ];

    for case in cases {
        let composer = FakeComposer::with_responses([Ok(case)]);
        let failure = failure(run_free_model_test(&composer, FREE_MODEL_TEST_PROMPT));
        assert_eq!(failure.code, FreeModelErrorCode::MalformedOutput);
        assert!(failure.hint.is_some());
        assert!(!failure.can_switch_to_fallback);
    }
}

#[test]
fn empty_output_maps_to_distinct_state() {
    let no_text_stream = r#"{"type":"step_start","part":{"type":"step-start"}}
{"type":"step_finish","part":{"type":"step-finish","reason":"stop","cost":0,"tokens":{"input":10,"output":0,"reasoning":0,"cache":{"read":0,"write":0}}}}
"#;
    let cases = vec![
        raw("", Some(0)),
        raw("   \n\n", Some(0)),
        raw(no_text_stream, Some(0)),
        raw(
            r#"{"type":"text","part":{"type":"text","text":"   "}}"#,
            Some(0),
        ),
    ];

    for case in cases {
        let composer = FakeComposer::with_responses([Ok(case)]);
        let failure = failure(run_free_model_test(&composer, FREE_MODEL_TEST_PROMPT));
        assert_eq!(failure.code, FreeModelErrorCode::EmptyOutput);
        assert!(failure.hint.is_some());
        assert!(!failure.can_switch_to_fallback);
    }
}

#[test]
fn every_invocation_uses_free_model_and_deny_all_writer_agent_and_records_every_prompt() {
    let responses = vec![
        Ok(raw(SUCCESS_STREAM, Some(0))),
        Ok(raw(FREE_LIMIT_STREAM, Some(1))),
        Err(ComposerFailure::OpenCodeMissing),
        Ok(raw("garbage", Some(0))),
    ];
    let composer = FakeComposer::with_responses(responses);
    let prompts = [
        "Reply with exactly: OK",
        "Draft a short reply saying the report arrives Friday.",
        "Summarize in one line.",
        "Test again.",
    ];

    for prompt in prompts {
        let _ = run_free_model_test(&composer, prompt);
    }

    assert_eq!(composer.call_count(), prompts.len());
    assert_eq!(
        composer.prompts(),
        prompts.iter().map(|p| p.to_string()).collect::<Vec<_>>()
    );

    for invocation in composer.invocations() {
        assert_eq!(invocation.model, FREE_MODEL_ID);
        assert_eq!(invocation.agent.name, WRITER_AGENT_ID);
        assert_eq!(
            invocation.agent.permissions,
            vec![PermissionRule {
                action: "*".to_string(),
                resource: "*".to_string(),
                effect: "deny".to_string(),
            }]
        );
        assert!(invocation.agent.is_deny_all());
    }
}

#[test]
fn generated_config_has_v2_deny_all_agent_and_command_uses_json_free_model_and_agent() {
    let invocation = ComposerInvocation::writer_only("Reply with exactly: OK");

    let config_text = generated_opencode_config(&invocation.agent);
    let config: serde_json::Value = serde_json::from_str(&config_text).expect("config is JSON");
    let agent = &config["agents"][WRITER_AGENT_ID];
    assert_eq!(agent["mode"], "primary");
    let permissions = agent["permissions"].as_array().expect("permissions array");
    assert_eq!(permissions.len(), 1);
    assert_eq!(permissions[0]["action"], "*");
    assert_eq!(permissions[0]["resource"], "*");
    assert_eq!(permissions[0]["effect"], "deny");

    let args = build_run_args(&invocation);
    assert_eq!(args[0], "run");
    let joined = args.join(" ");
    assert!(joined.contains("--format json"));
    assert!(joined.contains(&format!("--model {FREE_MODEL_ID}")));
    assert!(joined.contains(&format!("--agent {WRITER_AGENT_ID}")));
    assert!(joined.contains("--archived"));
    assert_eq!(
        args.last().map(String::as_str),
        Some("Reply with exactly: OK")
    );

    // No API key, credential, or direct provider HTTP on the free path.
    let lower_config = config_text.to_lowercase();
    let lower_args = joined.to_lowercase();
    for forbidden in [
        "apikey",
        "api_key",
        "authorization",
        "http://",
        "https://",
        "nvapi-",
    ] {
        assert!(
            !lower_config.contains(forbidden),
            "config contained {forbidden}"
        );
        assert!(
            !lower_args.contains(forbidden),
            "args contained {forbidden}"
        );
    }
}

#[test]
fn outcomes_and_profile_serialize_to_frontend_wire_format() {
    let success = run_free_model_test(
        &FakeComposer::with_responses([Ok(raw(SUCCESS_STREAM, Some(0)))]),
        FREE_MODEL_TEST_PROMPT,
    );
    let success_json = serde_json::to_value(&success).expect("success serializes");
    assert_eq!(success_json["status"], "success");
    assert_eq!(success_json["replyText"], "OK");
    assert_eq!(success_json["costUsd"], 0.0);
    assert_eq!(success_json["tokens"]["input"], 10106);
    assert_eq!(success_json["tokens"]["output"], 3);
    assert_eq!(success_json["tokens"]["reasoning"], 0);
    assert_eq!(success_json["tokens"]["cacheRead"], 768);
    assert_eq!(success_json["tokens"]["cacheWrite"], 0);
    assert_eq!(success_json["model"], FREE_MODEL_ID);
    assert_eq!(success_json["agent"], WRITER_AGENT_ID);

    let failure = run_free_model_test(
        &FakeComposer::with_responses([Ok(raw(FREE_LIMIT_STREAM, Some(1)))]),
        FREE_MODEL_TEST_PROMPT,
    );
    let failure_json = serde_json::to_value(&failure).expect("failure serializes");
    assert_eq!(failure_json["status"], "failure");
    assert_eq!(failure_json["code"], "free_limit");
    assert_eq!(failure_json["canSwitchToFallback"], true);
    assert!(
        failure_json["hint"]
            .as_str()
            .expect("hint is a string")
            .contains("NVIDIA NIM")
    );
    assert!(failure_json["title"].is_string());
    assert!(failure_json["message"].is_string());

    let profile_json = serde_json::to_value(free_model_profile()).expect("profile serializes");
    assert_eq!(
        profile_json["displayName"],
        "OpenCode Free — DeepSeek V4.1 Flash"
    );
    assert_eq!(profile_json["model"], FREE_MODEL_ID);
    assert_eq!(profile_json["agent"], WRITER_AGENT_ID);
    assert_eq!(profile_json["isDefault"], true);
    assert_eq!(profile_json["priceNote"], "$0 while free (limited time)");
}

#[test]
fn default_profile_is_the_free_opencode_model_without_api_key() {
    let profile = free_model_profile();
    assert!(profile.is_default);
    assert_eq!(profile.model, FREE_MODEL_ID);
    assert_eq!(profile.agent, WRITER_AGENT_ID);
    assert_eq!(profile.provider, "OpenCode");
    assert!(profile.summary.to_lowercase().contains("no api key"));
    assert!(profile.price_note.contains("$0"));
}
