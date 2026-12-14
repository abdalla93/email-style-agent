//! Headless workflow-contract test harness.
//!
//! `FakeComposer` is the seam used by the contract tests: it records every
//! invocation (including the prompt and the writer-only agent spec) and
//! replays queued raw CLI outputs so the workflow's parsing and error mapping
//! can be tested without spawning OpenCode.

use std::cell::RefCell;
use std::collections::VecDeque;

use crate::composer::{Composer, ComposerFailure, ComposerInvocation, RawComposerOutput};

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
