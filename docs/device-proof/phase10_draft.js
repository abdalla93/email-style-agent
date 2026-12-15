const out = {};
__ui.nav('Draft');
await __ui.waitFor(() => __ui.byTest('draft-screen'), 15000, 'draft screen');
await __ui.waitFor(() => !__ui.byTest('draft-loading'), 30000, 'draft loaded');
out.problem = __ui.text('[data-testid="draft-problem"]');
out.aliases = __ui.qa('#draft-recipient-list option').map((o) => o.value);
const alias = out.aliases.find((v) => v.startsWith('rcpt_'));
out.selectedRecipient = alias || 'client';
__ui.setSel('#draft-type', 'payment');
__ui.setSel('#draft-language', 'en');
__ui.setSel('#draft-recipient', out.selectedRecipient);
__ui.setSel(
  '#draft-context',
  'Please confirm the invoice payment for $1,250 is approved and send the receipt to nadia.kamel@example.com by 15 March 2026.',
);
// Exercise the Suggestion picker lookup (safe, read-only until Apply is pressed).
const findBtn = __ui.byTest('suggestion-find');
if (findBtn && !findBtn.disabled) {
  findBtn.click();
  await __ui.waitFor(() => __ui.byTest('suggestion-result') || __ui.byTest('suggestion-error') || __ui.byTest('suggestion-request-error'), 60000, 'suggestion result');
  out.suggestionText = __ui.byTest('suggestion-result')?.innerText?.slice(0, 1500) ?? null;
  out.suggestionError = __ui.byTest('suggestion-error')?.innerText ?? __ui.byTest('suggestion-request-error')?.innerText ?? null;
}
// Generate 3 Options.
__ui.clickText('Generate 3 Options');
await __ui.waitFor(
  () => __ui.byTest('draft-detail') || __ui.byTest('draft-error') || __ui.byTest('draft-invalid') || __ui.byTest('draft-request-error'),
  360000,
  'draft result',
);
out.draftId = __ui.text('[data-testid="draft-id"]');
out.errorCode = __ui.byTest('draft-error')?.getAttribute('data-error-code') ?? null;
out.errorText = __ui.byTest('draft-error')?.innerText ?? null;
out.invalidText = __ui.byTest('draft-invalid')?.innerText ?? null;
out.requestError = __ui.byTest('draft-request-error')?.innerText ?? null;
out.metaType = __ui.text('[data-testid="draft-meta-type"]');
out.metaLanguage = __ui.text('[data-testid="draft-meta-language"]');
out.metaRecipient = __ui.text('[data-testid="draft-meta-recipient"]');
out.metaContextMode = __ui.text('[data-testid="draft-meta-context-mode"]');
out.requestContext = __ui.text('[data-testid="draft-request-context"]');
out.options = [0, 1, 2, 3].map((i) => {
  const el = __ui.byTest(`draft-option-${i}`);
  if (!el) return null;
  return {
    index: i,
    label: __ui.text(`option-label-${i}`),
    subject: __ui.text(`option-subject-${i}`),
    body: __ui.text(`option-body-${i}`),
    voiceBadge: __ui.text(`voice-badge-${i}`),
    factBadge: __ui.text(`fact-badge-${i}`),
    voiceIssues: __ui.text(`voice-issues-${i}`),
    factIssues: __ui.text(`fact-issues-${i}`),
    placeholders: __ui.qa(`[data-testid="draft-option-${i}"] .draft-placeholder-list li`).map((li) => li.innerText),
    restoreButton: Boolean(__ui.byTest(`restore-open-${i}`)),
  };
});
out.detailText = __ui.byTest('draft-detail')?.innerText?.slice(0, 5000) ?? null;
return out;
