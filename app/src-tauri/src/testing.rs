//! Headless workflow-contract test harness.
//!
//! `FakeComposer` is the seam used by the contract tests: it records every
//! invocation (including the prompt and the writer-only agent spec) and
//! replays queued raw CLI outputs so the workflow's parsing and error mapping
//! can be tested without spawning OpenCode.

use std::cell::RefCell;
use std::collections::VecDeque;

use crate::composer::{Composer, ComposerFailure, ComposerInvocation, RawComposerOutput};
use crate::nim::{HttpRequest, HttpResponse, HttpTransport, TransportError};
use crate::restore::{Clipboard, ClipboardError};

pub type FakeResponse = Result<RawComposerOutput, ComposerFailure>;

#[derive(Default)]
pub struct FakeComposer {
    responses: RefCell<VecDeque<FakeResponse>>,
    invocations: RefCell<Vec<ComposerInvocation>>,
}

impl FakeComposer {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_responses(responses: impl IntoIterator<Item = FakeResponse>) -> Self {
        Self {
            responses: RefCell::new(responses.into_iter().collect()),
            invocations: RefCell::new(Vec::new()),
        }
    }

    pub fn push_response(&self, response: FakeResponse) {
        self.responses.borrow_mut().push_back(response);
    }

    pub fn invocations(&self) -> Vec<ComposerInvocation> {
        self.invocations.borrow().clone()
    }

    pub fn prompts(&self) -> Vec<String> {
        self.invocations
            .borrow()
            .iter()
            .map(|invocation| invocation.prompt.clone())
            .collect()
    }

    pub fn call_count(&self) -> usize {
        self.invocations.borrow().len()
    }
}

impl Composer for FakeComposer {
    fn compose(
        &self,
        invocation: &ComposerInvocation,
    ) -> Result<RawComposerOutput, ComposerFailure> {
        self.invocations.borrow_mut().push(invocation.clone());
        self.responses.borrow_mut().pop_front().unwrap_or_else(|| {
            Err(ComposerFailure::SpawnFailed(
                "FakeComposer has no queued response".to_string(),
            ))
        })
    }
}

pub type FakeHttpResult = Result<HttpResponse, TransportError>;

/// Mock HTTP transport for headless NIM fallback workflow tests: records every
/// request (URL, headers, body, timeout) and replays queued responses. No
/// socket is ever opened.
#[derive(Default)]
pub struct FakeHttpTransport {
    responses: RefCell<VecDeque<FakeHttpResult>>,
    requests: RefCell<Vec<HttpRequest>>,
}

impl FakeHttpTransport {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_responses(responses: impl IntoIterator<Item = FakeHttpResult>) -> Self {
        Self {
            responses: RefCell::new(responses.into_iter().collect()),
            requests: RefCell::new(Vec::new()),
        }
    }

    pub fn push_response(&self, response: FakeHttpResult) {
        self.responses.borrow_mut().push_back(response);
    }

    pub fn requests(&self) -> Vec<HttpRequest> {
        self.requests.borrow().clone()
    }

    pub fn call_count(&self) -> usize {
        self.requests.borrow().len()
    }
}

impl HttpTransport for FakeHttpTransport {
    fn post_json(&self, request: &HttpRequest) -> Result<HttpResponse, TransportError> {
        self.requests.borrow_mut().push(request.clone());
        self.responses.borrow_mut().pop_front().unwrap_or_else(|| {
            Err(TransportError::Network(
                "FakeHttpTransport has no queued response".to_string(),
            ))
        })
    }
}

/// Mock clipboard for headless Restore workflow tests: records every copied
/// text without touching the real Windows clipboard.
#[derive(Default)]
pub struct FakeClipboard {
    texts: RefCell<Vec<String>>,
    failure: RefCell<Option<String>>,
}

impl FakeClipboard {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_failure(message: impl Into<String>) -> Self {
        Self {
            texts: RefCell::new(Vec::new()),
            failure: RefCell::new(Some(message.into())),
        }
    }

    pub fn texts(&self) -> Vec<String> {
        self.texts.borrow().clone()
    }

    pub fn text(&self) -> Option<String> {
        self.texts.borrow().last().cloned()
    }

    pub fn call_count(&self) -> usize {
        self.texts.borrow().len()
    }
}

impl Clipboard for FakeClipboard {
    fn set_text(&self, text: &str) -> Result<(), ClipboardError> {
        if let Some(message) = self.failure.borrow().clone() {
            return Err(ClipboardError(message));
        }
        self.texts.borrow_mut().push(text.to_string());
        Ok(())
    }

    fn label(&self) -> &'static str {
        "test clipboard"
    }
}
