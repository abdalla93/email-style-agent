// Phase 12c: Reply screen loaded from the synthetic saved intake fixture
// (live model analysis was 429-blocked). Exercises the real UI: redacted
// preview, injection warning, analysis fields, reply type/exemplars, and the
// local per-question Suggestions lookup.
const out = {};
__ui.nav('Draft');
await __ui.sleep(600);
__ui.nav('Reply');
await __ui.waitFor(() => __ui.byTest('reply-screen'), 15000, 'reply screen');
await __ui.waitFor(() => !__ui.byTest('reply-loading'), 20000, 'reply loaded');
await __ui.waitFor(() => __ui.byTest('reply-preview'), 15000, 'saved intake preview');

out.previewText = __ui.text('[data-testid="reply-preview-text"]');
out.injectionWarning = __ui.text('[data-testid="reply-injection-warning"]');
out.injectionFlagged = Boolean(__ui.byTest('reply-injection-warning'));
out.senderCategory = __ui.text('[data-testid="reply-sender-category"]');
out.language = __ui.text('[data-testid="reply-analysis-language"]');
out.tone = __ui.text('[data-testid="reply-tone"]');
out.questions = __ui.text('[data-testid="reply-questions"]');
out.deadlines = __ui.text('[data-testid="reply-deadlines"]');
out.clarifyingQuestion = __ui.text('[data-testid="reply-clarifying-question"]');
out.replyType = __ui.text('[data-testid="reply-type"]');
out.retrievalFilters = __ui.text('[data-testid="reply-retrieval-filters"]');
out.retrievalExemplars = __ui.allTest('reply-exemplar').map((el) => el.innerText.slice(0, 500));
out.stateNote = __ui.text('[data-testid="reply-state-note"]');

// Local per-question Suggestions lookup (no Composer call).
const findBtn = __ui.byTest('reply-suggestions-find');
out.findEnabled = Boolean(findBtn && !findBtn.disabled);
if (findBtn) {
  findBtn.click();
  await __ui.waitFor(
    () =>
      __ui.byTest('reply-suggestions-view') ||
      __ui.byTest('reply-suggestions-error') ||
      __ui.byTest('reply-suggestions-invalid') ||
      __ui.byTest('reply-suggestions-request-error'),
    60000,
    'question suggestions',
  );
}
await __ui.sleep(400);
out.suggestionsViewText = __ui.byTest('reply-suggestions-view')?.innerText?.slice(0, 4500) ?? null;
out.suggestionQuestions = __ui.allTest('reply-question').map((el) => ({
  testid: el.getAttribute('data-testid'),
  needsFact: el.getAttribute('data-needs-fact'),
  text: el.innerText.slice(0, 1200),
}));
out.suggestionGroups = __ui.qa('[data-testid^="reply-group-"]').map((el) => el.getAttribute('data-testid'));
out.suggestionOptions = __ui.qa('[data-testid^="reply-suggestion-option-"]').length;
out.suggestionsError =
  __ui.byTest('reply-suggestions-error')?.innerText ??
  __ui.byTest('reply-suggestions-invalid')?.innerText ??
  __ui.byTest('reply-suggestions-request-error')?.innerText ??
  null;
out.draftButtonEnabled = __ui.byTest('reply-draft-button') ? !__ui.byTest('reply-draft-button').disabled : false;
out.savedReplyDraftsText = __ui.text('[data-testid="reply-draft-list"]');
out.activeReplyDraftId = __ui.text('[data-testid="reply-draft-id"]');
return out;
