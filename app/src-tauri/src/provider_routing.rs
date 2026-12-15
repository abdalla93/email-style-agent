//! Active Provider profile routing for every real writer-only Composer call.
//!
//! Settings persists only the active profile id (`opencode-free` or
//! `nvidia-nim`). Each Composer call resolves that selection at call time:
//! the free profile delegates to the existing OpenCode CLI composer, while the
//! NVIDIA NIM fallback uses direct HTTPS with the key from the credential
//! store and the same writer-only invocation shape. Both paths return the
//! existing raw/structured failure seam so every workflow maps errors the same
//! way.

use crate::composer::{
    Composer, ComposerFailure, ComposerInvocation, ProviderErrorCode, ProviderFailure,
    RawComposerOutput,
};
use crate::credential_store::CredentialStore;
use crate::nim::{HttpTransport, NimErrorCode, NimFailure, NimTestOutcome, run_nim_completion};
use crate::provider_profiles::{NIM_PROFILE_ID, SettingsStore, active_provider_profile_id};
use serde_json::json;

/// Composer that routes each call to the active persisted Provider profile.
pub struct RoutedComposer<'a> {
    settings: &'a dyn SettingsStore,
    credentials: &'a dyn CredentialStore,
    http: &'a dyn HttpTransport,
    free: &'a dyn Composer,
}

impl<'a> RoutedComposer<'a> {
    pub fn new(
        settings: &'a dyn SettingsStore,
        credentials: &'a dyn CredentialStore,
        http: &'a dyn HttpTransport,
        free: &'a dyn Composer,
    ) -> Self {
        Self {
            settings,
            credentials,
            http,
            free,
        }
    }

    pub fn active_profile_id(&self) -> &'static str {
        active_provider_profile_id(self.settings)
    }
}

impl Composer for RoutedComposer<'_> {
    fn compose(
        &self,
        invocation: &ComposerInvocation,
    ) -> Result<RawComposerOutput, ComposerFailure> {
        if self.active_profile_id() == NIM_PROFILE_ID {
            return match run_nim_completion(self.http, self.credentials, invocation) {
                NimTestOutcome::Success(success) => {
                    let event = json!({
                        "type": "text",
                        "part": {"type": "text", "text": success.reply_text}
                    });
                    Ok(RawComposerOutput {
                        exit_code: Some(0),
                        stdout: format!("{event}\n"),
                        stderr: String::new(),
                    })
                }
                NimTestOutcome::Failure(failure) => {
                    Err(ComposerFailure::Provider(provider_failure(failure)))
                }
            };
        }
        self.free.compose(invocation)
    }
}

/// Convert a scrubbed NIM failure into the shared Provider failure seam.
pub fn provider_failure(failure: NimFailure) -> ProviderFailure {
    let code = match failure.code {
        NimErrorCode::MissingKey => ProviderErrorCode::MissingKey,
        NimErrorCode::AuthFailed => ProviderErrorCode::AuthFailed,
        NimErrorCode::CreditsExhausted => ProviderErrorCode::CreditsExhausted,
        NimErrorCode::RateLimited => ProviderErrorCode::RateLimited,
        NimErrorCode::Timeout => ProviderErrorCode::Timeout,
        NimErrorCode::Network => ProviderErrorCode::Network,
        NimErrorCode::MalformedResponse => ProviderErrorCode::MalformedResponse,
        NimErrorCode::EmptyOutput => ProviderErrorCode::EmptyOutput,
        NimErrorCode::CredentialStoreFailed => ProviderErrorCode::CredentialStoreFailed,
        NimErrorCode::HttpError => ProviderErrorCode::HttpError,
        NimErrorCode::InvocationFailed => ProviderErrorCode::InvocationFailed,
    };
    ProviderFailure {
        code,
        title: failure.title,
        message: failure.message,
        hint: failure.hint,
        detail: failure.detail,
        can_switch_to_free: failure.can_switch_to_free,
    }
}
