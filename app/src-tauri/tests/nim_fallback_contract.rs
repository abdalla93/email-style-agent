//! Workflow-seam contract tests for the NVIDIA NIM fallback profile.
//!
//! These tests run headlessly against the real workflow entry points with a
//! fake HTTP transport, an in-memory credential store, and a temp settings
//! file. No real network call is made.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use email_style_agent_lib::composer::{ComposerInvocation, FREE_MODEL_ID, WriterAgentSpec};
use email_style_agent_lib::credential_store::{
    CredentialError, CredentialStore, InMemoryCredentialStore, NIM_CREDENTIAL_TARGET,
};
use email_style_agent_lib::free_model::FREE_MODEL_TEST_PROMPT;
use email_style_agent_lib::nim::{
    HttpResponse, NIM_ENDPOINT_URL, NIM_MODEL_ID, NimErrorCode, NimFailure, NimTestOutcome,
    TransportError, build_chat_request, clear_nim_key, run_nim_test_call, save_nim_key,
    validate_nim_key,
};
use email_style_agent_lib::provider_profiles::{
    FILE_SETTINGS_NAME, FREE_PROFILE_ID, FileSettingsStore, NIM_PROFILE_ID, SettingsStore,
    activate_provider_profile, provider_profiles_view,
};
use email_style_agent_lib::testing::FakeHttpTransport;

const TEST_KEY: &str = "nvapi-test-secret-0123456789abcdef";
const SUCCESS_BODY: &str = r#"{
  "id": "chatcmpl-test",
  "object": "chat.completion",
  "model": "deepseek-ai/deepseek-v4.1-flash",
  "choices": [
    {"index": 0, "message": {"role": "assistant", "content": "OK"}, "finish_reason": "stop"}
  ],
  "usage": {
    "prompt_tokens": 14,
    "completion_tokens": 2,
    "total_tokens": 16,
    "completion_tokens_details": {"reasoning_tokens": 0}
  }
}"#;

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

fn temp_settings_store(label: &str) -> (FileSettingsStore, PathBuf) {
    let dir = std::env::temp_dir()
        .join("email-style-agent-nim-tests")
        .join(format!(
            "{label}-{}-{}",
            std::process::id(),
            TEMP_COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
    fs::create_dir_all(&dir).expect("create temp test dir");
    let path = dir.join(FILE_SETTINGS_NAME);
    (FileSettingsStore::new(path.clone()), dir)
}

fn failure(outcome: NimTestOutcome) -> NimFailure {
    match outcome {
        NimTestOutcome::Failure(failure) => failure,
        other => panic!("expected a failure outcome, got: {other:?}"),
    }
}

fn ok_body(status: u16, body: &str) -> FakeHttpTransport {
    FakeHttpTransport::with_responses([Ok(HttpResponse {
        status,
        body: body.to_string(),
    })])
}

fn key_store() -> InMemoryCredentialStore {
    InMemoryCredentialStore::with_secret(TEST_KEY)
}

#[test]
fn success_returns_reply_text_usage_and_cost_note_from_the_real_request_shape() {
    let http = ok_body(200, SUCCESS_BODY);
    let credentials = key_store();

    let outcome = run_nim_test_call(&http, &credentials, FREE_MODEL_TEST_PROMPT);

    match outcome {
        NimTestOutcome::Success(success) => {
            assert_eq!(success.reply_text, "OK");
            assert_eq!(success.tokens.input, 14);
            assert_eq!(success.tokens.output, 2);
            assert_eq!(success.tokens.reasoning, 0);
            assert_eq!(success.model, NIM_MODEL_ID);
            assert_eq!(success.endpoint, NIM_ENDPOINT_URL);
            assert!(
                success.cost_note.to_lowercase().contains("credit")
                    || success.cost_note.to_lowercase().contains("cost"),
                "cost note was: {}",
                success.cost_note
            );
        }
        other => panic!("expected success, got: {other:?}"),
    }

    assert_eq!(http.call_count(), 1);
    let requests = http.requests();
    let request = &requests[0];
    assert_eq!(
        request.url,
        "https://integrate.api.nvidia.com/v1/chat/completions"
    );
    assert_eq!(request.url, NIM_ENDPOINT_URL);
    let auth = request
        .header("Authorization")
        .expect("Authorization header is present");
    assert_eq!(auth, format!("Bearer {TEST_KEY}"));
    assert_eq!(request.header("Content-Type"), Some("application/json"));

    let body: serde_json::Value =
        serde_json::from_str(&request.body).expect("request body is JSON");
    assert_eq!(body["model"], "deepseek-ai/deepseek-v4.1-flash");
    assert_eq!(body["model"], NIM_MODEL_ID);
    assert_eq!(body["stream"], false);
    let messages = body["messages"].as_array().expect("messages array");
    assert_eq!(messages.len(), 2);
    assert_eq!(messages[0]["role"], "system");
    assert_eq!(messages[1]["role"], "user");
    assert_eq!(messages[1]["content"], FREE_MODEL_TEST_PROMPT);
    assert!(
        messages[0]["content"]
            .as_str()
            .expect("system prompt is text")
            .to_lowercase()
            .contains("writer-only")
    );

    // The API key travels only in the Authorization header, never in the body.
    assert!(!request.body.contains(TEST_KEY));
    assert!(!request.url.contains(TEST_KEY));
}

#[test]
fn nim_request_reuses_the_same_writer_only_prompt_path_as_the_free_profile() {
    let prompt = "Draft a short reply saying the report arrives Friday.";
    let invocation = ComposerInvocation::writer_only(prompt);
    let request = build_chat_request(&invocation, TEST_KEY);
    let body: serde_json::Value = serde_json::from_str(&request.body).expect("body JSON");

    // Same writer-only agent spec the free OpenCode CLI path uses.
    assert_eq!(invocation.agent, WriterAgentSpec::writer_only());
    assert!(invocation.agent.is_deny_all());
    assert_eq!(body["messages"][1]["content"], prompt);
    assert_eq!(
        body["messages"][0]["content"],
        WriterAgentSpec::writer_only().description
    );
    // The fallback keeps the free model's test prompt constant unchanged.
    assert_eq!(
        run_nim_request_prompt(
            &FakeHttpTransport::with_responses([Ok(HttpResponse {
                status: 200,
                body: SUCCESS_BODY.to_string()
            })]),
            &key_store()
        ),
        FREE_MODEL_TEST_PROMPT
    );
}

/// Helper: captures the user prompt sent in a test call using a fresh fake.
fn run_nim_request_prompt(http: &FakeHttpTransport, credentials: &dyn CredentialStore) -> String {
    let _ = run_nim_test_call(http, credentials, FREE_MODEL_TEST_PROMPT);
    let request = &http.requests()[0];
    let body: serde_json::Value = serde_json::from_str(&request.body).expect("body JSON");
    body["messages"][1]["content"]
        .as_str()
        .expect("user prompt")
        .to_string()
}

#[test]
fn missing_key_fails_without_making_any_http_call() {
    let http = FakeHttpTransport::new();
    let credentials = InMemoryCredentialStore::new();

    let failure = failure(run_nim_test_call(
        &http,
        &credentials,
        FREE_MODEL_TEST_PROMPT,
    ));

    assert_eq!(failure.code, NimErrorCode::MissingKey);
    assert_eq!(http.call_count(), 0);
    let hint = failure.hint.expect("missing key has a hint");
    assert!(hint.to_lowercase().contains("nvapi-"));
    assert!(hint.to_lowercase().contains("key"));
    assert!(!failure.can_switch_to_free);
}

#[test]
fn http_401_maps_to_auth_failure_with_replace_key_hint() {
    let http = ok_body(
        401,
        r#"{"error":{"message":"Invalid API key","type":"invalid_request_error"}}"#,
    );

    let failure = failure(run_nim_test_call(
        &http,
        &key_store(),
        FREE_MODEL_TEST_PROMPT,
    ));

    assert_eq!(failure.code, NimErrorCode::AuthFailed);
    assert!(failure.title.to_lowercase().contains("key"));
    let combined = format!(
        "{} {}",
        failure.message,
        failure.hint.clone().unwrap_or_default()
    );
    assert!(combined.contains("401"), "combined was: {combined}");
    let hint = failure.hint.expect("auth failure has a hint");
    assert!(hint.to_lowercase().contains("replace") || hint.to_lowercase().contains("paste"));
    assert!(hint.contains("nvapi-"));
    assert!(!failure.can_switch_to_free);
}

#[test]
fn http_402_maps_to_credits_exhausted_with_switch_to_free_hint() {
    let http = ok_body(
        402,
        r#"{"error":{"message":"Credits exhausted. Please purchase more credits."}}"#,
    );

    let failure = failure(run_nim_test_call(
        &http,
        &key_store(),
        FREE_MODEL_TEST_PROMPT,
    ));

    assert_eq!(failure.code, NimErrorCode::CreditsExhausted);
    assert!(failure.title.to_lowercase().contains("credit"));
    assert!(failure.message.contains("402"));
    assert!(failure.can_switch_to_free);
    let hint = failure.hint.expect("402 has a switch-profile hint");
    assert!(hint.to_lowercase().contains("switch"), "hint was: {hint}");
    assert!(hint.to_lowercase().contains("free"), "hint was: {hint}");
}

#[test]
fn http_429_maps_to_rate_limit_with_switch_to_free_hint() {
    let http = ok_body(
        429,
        r#"{"error":{"message":"Too many requests, rate limit exceeded"}}"#,
    );

    let failure = failure(run_nim_test_call(
        &http,
        &key_store(),
        FREE_MODEL_TEST_PROMPT,
    ));

    assert_eq!(failure.code, NimErrorCode::RateLimited);
    assert!(failure.title.to_lowercase().contains("rate limit"));
    assert!(failure.message.contains("429"));
    assert!(failure.can_switch_to_free);
    let hint = failure.hint.expect("429 has a switch-profile hint");
    assert!(hint.to_lowercase().contains("switch"), "hint was: {hint}");
    assert!(hint.to_lowercase().contains("free"), "hint was: {hint}");
}

#[test]
fn timeout_and_network_errors_map_to_distinct_clear_messages() {
    let timeout_http = FakeHttpTransport::with_responses([Err(TransportError::Timeout)]);
    let timeout = failure(run_nim_test_call(
        &timeout_http,
        &key_store(),
        FREE_MODEL_TEST_PROMPT,
    ));
    assert_eq!(timeout.code, NimErrorCode::Timeout);
    assert!(timeout.title.to_lowercase().contains("timed out"));
    assert!(!timeout.can_switch_to_free);
    assert!(timeout.hint.is_some());

    let network_http = FakeHttpTransport::with_responses([Err(TransportError::Network(
        "connection refused".to_string(),
    ))]);
    let network = failure(run_nim_test_call(
        &network_http,
        &key_store(),
        FREE_MODEL_TEST_PROMPT,
    ));
    assert_eq!(network.code, NimErrorCode::Network);
    assert!(
        network.title.to_lowercase().contains("reach")
            || network.title.to_lowercase().contains("connect")
    );
    assert!(network.message.to_lowercase().contains("network"));
    assert!(!network.can_switch_to_free);
    assert!(network.hint.is_some());
}

#[test]
fn malformed_empty_and_unexpected_status_responses_map_to_distinct_states() {
    let malformed = failure(run_nim_test_call(
        &ok_body(200, "not json"),
        &key_store(),
        FREE_MODEL_TEST_PROMPT,
    ));
    assert_eq!(malformed.code, NimErrorCode::MalformedResponse);
    assert!(malformed.hint.is_some());

    let empty = failure(run_nim_test_call(
        &ok_body(
            200,
            r#"{"choices":[{"message":{"role":"assistant","content":"   "}}]}"#,
        ),
        &key_store(),
        FREE_MODEL_TEST_PROMPT,
    ));
    assert_eq!(empty.code, NimErrorCode::EmptyOutput);

    let server = failure(run_nim_test_call(
        &ok_body(503, r#"{"error":{"message":"service unavailable"}}"#),
        &key_store(),
        FREE_MODEL_TEST_PROMPT,
    ));
    assert_eq!(server.code, NimErrorCode::HttpError);
    assert!(server.message.contains("503") || server.title.contains("503"));
    assert!(server.detail.is_some());
    assert!(!server.can_switch_to_free);
}

#[test]
fn key_is_never_disclosed_in_outcomes_errors_or_serialized_wire_format() {
    let echoing_body = |_status: u16| -> String {
        format!(r#"{{"error":{{"message":"bad request for {TEST_KEY}"}}}}"#)
    };
    let cases: Vec<Result<HttpResponse, TransportError>> = vec![
        Ok(HttpResponse {
            status: 401,
            body: echoing_body(401),
        }),
        Ok(HttpResponse {
            status: 402,
            body: echoing_body(402),
        }),
        Ok(HttpResponse {
            status: 429,
            body: echoing_body(429),
        }),
        Ok(HttpResponse {
            status: 500,
            body: format!("upstream echoed {TEST_KEY}"),
        }),
        Ok(HttpResponse {
            status: 200,
            body: format!("not json but contains {TEST_KEY}"),
        }),
        Err(TransportError::Network(format!(
            "TLS handshake failed while sending Bearer {TEST_KEY}"
        ))),
    ];

    for response in cases {
        let http = FakeHttpTransport::with_responses([response]);
        let outcome = run_nim_test_call(&http, &key_store(), FREE_MODEL_TEST_PROMPT);
        let json = serde_json::to_string(&outcome).expect("outcome serializes");
        let debug = format!("{outcome:?}");
        assert!(!json.contains(TEST_KEY), "JSON leaked key: {json}");
        assert!(!debug.contains(TEST_KEY), "Debug leaked key: {debug}");
        if let NimTestOutcome::Failure(failure) = &outcome {
            if let Some(detail) = &failure.detail {
                assert!(!detail.contains(TEST_KEY), "detail leaked key: {detail}");
                assert!(
                    detail.contains("[redacted]"),
                    "detail was not scrubbed: {detail}"
                );
            }
            assert!(!failure.message.contains(TEST_KEY));
            assert!(!failure.hint.clone().unwrap_or_default().contains(TEST_KEY));
        }
        // The HTTP request header still carried the key to the endpoint.
        assert_eq!(
            http.requests()[0].header("Authorization"),
            Some(format!("Bearer {TEST_KEY}").as_str())
        );
    }
}

#[test]
fn success_wire_format_serializes_to_frontend_camel_case() {
    let outcome = run_nim_test_call(
        &ok_body(200, SUCCESS_BODY),
        &key_store(),
        FREE_MODEL_TEST_PROMPT,
    );
    let json = serde_json::to_value(&outcome).expect("outcome serializes");
    assert_eq!(json["status"], "success");
    assert_eq!(json["replyText"], "OK");
    assert_eq!(json["tokens"]["input"], 14);
    assert_eq!(json["tokens"]["output"], 2);
    assert!(
        json["costNote"]
            .as_str()
            .expect("costNote is a string")
            .to_lowercase()
            .contains("credit")
    );
    assert_eq!(json["model"], NIM_MODEL_ID);
    assert_eq!(json["endpoint"], NIM_ENDPOINT_URL);

    let failure_outcome = run_nim_test_call(
        &ok_body(429, r#"{"error":{"message":"slow down"}}"#),
        &key_store(),
        FREE_MODEL_TEST_PROMPT,
    );
    let failure_json = serde_json::to_value(&failure_outcome).expect("failure serializes");
    assert_eq!(failure_json["status"], "failure");
    assert_eq!(failure_json["code"], "rate_limited");
    assert_eq!(failure_json["canSwitchToFree"], true);
    assert!(failure_json["hint"].is_string());
    assert!(failure_json["title"].is_string());
    assert!(failure_json["message"].is_string());
}

#[test]
fn key_validation_requires_nvapi_prefix_and_never_echoes_the_input() {
    assert!(validate_nim_key("  nvapi-valid-key-1234  ").is_ok());
    let trimmed = validate_nim_key("  nvapi-valid-key-1234  ").expect("valid key");
    assert_eq!(trimmed, "nvapi-valid-key-1234");

    for bad in [
        "",
        "   ",
        "sk-not-an-nvidia-key",
        "nvapi-",
        "nvapi-a",
        "nvapi-has space inside",
        "nvapi-line\nbreak-1234",
    ] {
        let err = validate_nim_key(bad).expect_err("invalid key is rejected");
        let message = err.to_string();
        let trimmed = bad.trim();
        if trimmed.len() > "nvapi-".len() {
            assert!(!message.contains(trimmed), "error echoed key: {message}");
        }
        assert!(
            message.to_lowercase().contains("nvapi-"),
            "error should explain the nvapi- prefix: {message}"
        );
    }
}

#[test]
fn saving_key_stores_it_in_the_credential_store_and_never_writes_it_to_settings() {
    let credentials = InMemoryCredentialStore::new();
    let (settings, dir) = temp_settings_store("no-key-in-settings");

    let before = provider_profiles_view(&settings, &credentials);
    assert!(!before.nim_key_saved);

    let status = save_nim_key(&credentials, &format!("  {TEST_KEY}  ")).expect("key saves");
    assert!(status.saved);
    assert_eq!(status.storage, "Windows Credential Manager");
    let status_json = serde_json::to_string(&status).expect("status serializes");
    assert!(!status_json.contains(TEST_KEY));

    assert_eq!(
        credentials
            .load(NIM_CREDENTIAL_TARGET)
            .expect("load works")
            .as_deref(),
        Some(TEST_KEY)
    );
    let after = provider_profiles_view(&settings, &credentials);
    assert!(after.nim_key_saved);
    assert!(!serde_json::to_string(&after).unwrap().contains(TEST_KEY));

    activate_provider_profile(NIM_PROFILE_ID, &settings, &credentials).expect("switch to NIM");
    let settings_text = fs::read_to_string(settings.path()).expect("settings file exists");
    assert!(!settings_text.contains(TEST_KEY));
    assert!(settings_text.contains(NIM_PROFILE_ID));
    assert!(
        !settings_text.to_lowercase().contains("nvapi-"),
        "settings file contained a key-like string: {settings_text}"
    );

    // Nothing else in the app-settings directory holds the key either.
    for entry in fs::read_dir(&dir).expect("read temp dir") {
        let entry = entry.expect("dir entry");
        if entry.file_type().expect("file type").is_file() {
            let bytes = fs::read(entry.path()).expect("read file");
            let text = String::from_utf8_lossy(&bytes);
            assert!(
                !text.contains(TEST_KEY),
                "file leaked key: {:?}",
                entry.path()
            );
        }
    }

    let cleared = clear_nim_key(&credentials).expect("clear key");
    assert!(!cleared.saved);
    assert_eq!(
        credentials.load(NIM_CREDENTIAL_TARGET).expect("load works"),
        None
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn provider_profiles_list_free_default_and_nim_fallback() {
    let credentials = InMemoryCredentialStore::new();
    let (settings, dir) = temp_settings_store("listing");

    let view = provider_profiles_view(&settings, &credentials);
    assert_eq!(view.profiles.len(), 2);
    assert_eq!(view.active_profile_id, FREE_PROFILE_ID);
    assert_eq!(view.active_profile_id, "opencode-free");
    assert!(!view.nim_key_saved);

    let free = &view.profiles[0];
    assert_eq!(free.id, FREE_PROFILE_ID);
    assert_eq!(free.display_name, "OpenCode Free");
    assert_eq!(free.model, FREE_MODEL_ID);
    assert_eq!(free.provider, "OpenCode");
    assert!(free.is_default);
    assert!(!free.is_fallback);
    assert!(!free.requires_api_key);
    assert!(
        !free.summary.to_lowercase().contains("api key needed")
            || free.summary.to_lowercase().contains("no api key")
    );

    let nim = &view.profiles[1];
    assert_eq!(nim.id, NIM_PROFILE_ID);
    assert_eq!(nim.id, "nvidia-nim");
    assert_eq!(nim.display_name, "NVIDIA NIM fallback");
    assert_eq!(nim.provider, "NVIDIA NIM");
    assert_eq!(nim.model, NIM_MODEL_ID);
    assert!(!nim.is_default);
    assert!(nim.is_fallback);
    assert!(nim.requires_api_key);
    assert!(
        nim.price_note.to_lowercase().contains("credit")
            || nim.price_note.to_lowercase().contains("trial")
    );
    let wire = serde_json::to_value(&view).expect("view serializes");
    assert_eq!(wire["activeProfileId"], FREE_PROFILE_ID);
    assert_eq!(wire["nimKeySaved"], false);
    assert_eq!(wire["profiles"][1]["displayName"], "NVIDIA NIM fallback");
    assert_eq!(wire["profiles"][1]["requiresApiKey"], true);
    assert_eq!(wire["profiles"][1]["isFallback"], true);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn switching_profile_is_explicit_validated_and_persisted_across_reloads() {
    let credentials = InMemoryCredentialStore::new();
    let (settings, dir) = temp_settings_store("switching");

    let switched = activate_provider_profile(NIM_PROFILE_ID, &settings, &credentials)
        .expect("switch to NIM succeeds");
    assert_eq!(switched.active_profile_id, NIM_PROFILE_ID);

    // A fresh FileSettingsStore over the same file sees the persisted choice.
    let reloaded = FileSettingsStore::new(settings.path().to_path_buf());
    let reloaded_view = provider_profiles_view(&reloaded, &credentials);
    assert_eq!(reloaded_view.active_profile_id, NIM_PROFILE_ID);

    let saved: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(settings.path()).unwrap()).unwrap();
    assert_eq!(saved["activeProfileId"], NIM_PROFILE_ID);

    // Invalid profile ids are rejected and leave the persisted choice intact.
    let err = activate_provider_profile("not-a-profile", &settings, &credentials)
        .expect_err("unknown profile is rejected");
    assert!(err.to_string().contains("not-a-profile"));
    assert_eq!(
        provider_profiles_view(&reloaded, &credentials).active_profile_id,
        NIM_PROFILE_ID
    );

    let back = activate_provider_profile(FREE_PROFILE_ID, &settings, &credentials)
        .expect("switch back to free succeeds");
    assert_eq!(back.active_profile_id, FREE_PROFILE_ID);
    assert_eq!(
        provider_profiles_view(&reloaded, &credentials).active_profile_id,
        FREE_PROFILE_ID
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn unknown_profile_in_settings_file_falls_back_to_free_default() {
    let credentials = InMemoryCredentialStore::new();
    let (settings, dir) = temp_settings_store("unknown-in-file");
    fs::create_dir_all(settings.path().parent().unwrap()).unwrap();
    fs::write(
        settings.path(),
        r#"{"activeProfileId":"some-removed-profile"}"#,
    )
    .unwrap();
    assert_eq!(
        settings.load().unwrap().active_profile_id,
        "some-removed-profile"
    );
    let view = provider_profiles_view(&settings, &credentials);
    assert_eq!(view.active_profile_id, FREE_PROFILE_ID);
    let _ = fs::remove_dir_all(&dir);
}

struct FailingCredentialStore;

impl CredentialStore for FailingCredentialStore {
    fn save(&self, _target: &str, _secret: &str) -> Result<(), CredentialError> {
        Err(CredentialError("credential store unavailable".to_string()))
    }
    fn load(&self, _target: &str) -> Result<Option<String>, CredentialError> {
        Err(CredentialError("credential store unavailable".to_string()))
    }
    fn delete(&self, _target: &str) -> Result<(), CredentialError> {
        Err(CredentialError("credential store unavailable".to_string()))
    }
}

#[test]
fn credential_store_failures_are_surfaced_without_disclosing_the_key() {
    let err = save_nim_key(&FailingCredentialStore, TEST_KEY).expect_err("save fails");
    let message = err.to_string();
    assert!(message.to_lowercase().contains("credential"));
    assert!(!message.contains(TEST_KEY));

    let http = FakeHttpTransport::new();
    let failure = failure(run_nim_test_call(
        &http,
        &FailingCredentialStore,
        FREE_MODEL_TEST_PROMPT,
    ));
    assert_eq!(failure.code, NimErrorCode::CredentialStoreFailed);
    assert_eq!(http.call_count(), 0);
    assert!(!failure.message.contains(TEST_KEY));
}

#[cfg(windows)]
#[test]
fn windows_credential_manager_round_trips_an_isolated_test_target() {
    use email_style_agent_lib::credential_store::WindowsCredentialStore;

    let target = format!(
        "email-style-agent/test-{}-{}",
        std::process::id(),
        TEMP_COUNTER.fetch_add(1, Ordering::Relaxed)
    );
    let store = WindowsCredentialStore::new();
    let _ = store.delete(&target);
    assert_eq!(store.load(&target).expect("initial load"), None);

    let secret = "nvapi-windows-roundtrip-test-123456";
    store
        .save(&target, secret)
        .expect("save to Windows Credential Manager");
    assert_eq!(
        store.load(&target).expect("load after save").as_deref(),
        Some(secret)
    );
    store.delete(&target).expect("delete test credential");
    assert_eq!(store.load(&target).expect("load after delete"), None);
}
