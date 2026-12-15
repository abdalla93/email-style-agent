// Phase 12d: click "Draft reply" with the synthetic saved intake fixture.
// The real free OpenCode model is expected to return the live 429/free-limit
// failure (composer_limit); capture it honestly, plus the persisted reply
// Draft fixture's Voice/Fact/Coverage summary already in the panel.
const out = {};
await __ui.waitFor(() => __ui.byTest('reply-draft-panel'), 15000, 'reply draft panel');
out.draftListView = __ui.text('[data-testid="reply-draft-list"]');
out.detailBefore = __ui.byTest('reply-draft-detail')?.innerText?.slice(0, 800) ?? null;

const draftBtn = __ui.byTest('reply-draft-button');
out.draftButtonEnabled = Boolean(draftBtn && !draftBtn.disabled);
if (draftBtn) {
  draftBtn.click();
  await __ui.waitFor(
    () =>
      __ui.byTest('reply-draft-generating') ||
      __ui.byTest('reply-draft-detail') ||
      __ui.byTest('reply-draft-error') ||
      __ui.byTest('reply-draft-invalid') ||
      __ui.byTest('reply-draft-request-error'),
    30000,
    'draft reply started',
  );
  await __ui.waitFor(
    () =>
      __ui.byTest('reply-draft-error') ||
      __ui.byTest('reply-draft-invalid') ||
      __ui.byTest('reply-draft-request-error') ||
      !__ui.byTest('reply-draft-generating'),
    300000,
    'draft reply finished',
  );
}
out.errorCode = __ui.byTest('reply-draft-error')?.getAttribute('data-error-code') ?? null;
out.errorText = __ui.byTest('reply-draft-error')?.innerText ?? null;
out.errorHint = __ui.byTest('reply-draft-error-hint')?.innerText ?? null;
out.invalidText = __ui.byTest('reply-draft-invalid')?.innerText ?? null;
out.requestError = __ui.byTest('reply-draft-request-error')?.innerText ?? null;

// Persisted reply Draft fixture display (Voice/Fact/Coverage checks + 3 Options).
out.draftId = __ui.text('[data-testid="reply-draft-id"]');
out.notes = __ui.text('[data-testid="reply-draft-notes"]');
out.summaryMeta = __ui.text('[data-testid="reply-draft-summary-meta"]');
out.draftLanguage = __ui.text('[data-testid="reply-draft-language"]');
out.draftType = __ui.text('[data-testid="reply-draft-type"]');
out.coverageIndicator = __ui.text('[data-testid="reply-coverage-indicator"]');
out.coverageSummary = __ui.text('[data-testid="reply-coverage-summary"]');
out.coverageList = __ui.text('[data-testid="reply-coverage-list"]');
out.voiceBadge = __ui.text('[data-testid="reply-draft-voice-summary-badge"]');
out.factBadge = __ui.text('[data-testid="reply-draft-fact-summary-badge"]');
out.allChecks = __ui.text('[data-testid="reply-draft-all-checks"]');
out.checkSummary = __ui.text('[data-testid="reply-draft-check-summary"]');
out.unresolvedLine = __ui.text('[data-testid="reply-draft-unresolved-line"]');
out.exemplarIds = __ui.text('[data-testid="reply-draft-exemplar-ids"]');
out.options = [1, 2, 3].map((i) => {
  if (!__ui.byTest(`reply-option-${i}`)) return null;
  return {
    index: i,
    label: __ui.text(`reply-option-label-${i}`),
    description: __ui.text(`reply-option-description-${i}`),
    subject: __ui.text(`reply-option-subject-${i}`),
    body: __ui.text(`reply-option-body-${i}`),
    voiceBadge: __ui.text(`reply-voice-badge-${i}`),
    factBadge: __ui.text(`reply-fact-badge-${i}`),
    coverageBadge: __ui.text(`reply-coverage-badge-${i}`),
    unanswered: __ui.text(`reply-option-unanswered-${i}`),
    placeholders: __ui.byTest(`reply-option-placeholders-${i}`)?.innerText ?? null,
    restoreButton: Boolean(__ui.byTest(`reply-restore-open-${i}`)),
  };
});
out.pendingSummary = (() => {
  try {
    const pre = document.querySelector('[data-testid="reply-draft-paths"]');
    return pre ? pre.innerText : null;
  } catch (e) {
    return null;
  }
})();
return out;
