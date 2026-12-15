// Phase 12f: reopen the persisted reply Draft restore, select candidates, save
// to the Private Zone, close, and verify the main reply view stays redacted.
const out = {};
__ui.nav('Reply');
await __ui.waitFor(() => __ui.byTest('reply-screen'), 15000, 'reply screen');
await __ui.waitFor(() => !__ui.byTest('reply-loading'), 20000, 'reply loaded');
await __ui.waitFor(() => __ui.byTest('reply-draft-detail'), 20000, 'reply draft detail');
const restoreBtn = __ui.byTest('reply-restore-open-1');
if (!restoreBtn) throw new Error('missing reply restore button');
restoreBtn.click();
await __ui.waitFor(() => __ui.byTest('restore-dialog'), 15000, 'restore dialog');
await __ui.waitFor(() => __ui.byTest('restore-preview'), 30000, 'restore preview');
const placeholders = __ui
  .qa('[data-testid^="restore-placeholder-"]')
  .filter((el) => /^restore-placeholder-\d+$/.test(el.getAttribute('data-testid') || ''));
placeholders.forEach((el, idx) => {
  if (el.getAttribute('data-manual-fill') === 'true') return;
  const input = el.querySelector('input[type="radio"]');
  if (input && !input.checked) input.click();
});
await __ui.waitFor(() => !__ui.byTest('restore-preview-loading'), 30000, 'restore preview updated');
await __ui.sleep(800);
out.previewBody = __ui.text('[data-testid="restore-preview-body"]');
const saveBtn = __ui.byTest('restore-save');
out.saveEnabled = Boolean(saveBtn && !saveBtn.disabled);
if (saveBtn && !saveBtn.disabled) {
  saveBtn.click();
  await __ui.waitFor(
    () =>
      __ui.byTest('restore-save-status') ||
      __ui.byTest('restore-action-failure') ||
      __ui.byTest('restore-action-error'),
    30000,
    'reply save status',
  );
}
out.saveStatus = __ui.text('[data-testid="restore-save-status"]');
out.saveFailure =
  __ui.byTest('restore-action-failure')?.innerText ?? __ui.byTest('restore-action-error')?.innerText ?? null;
const closeBtn = __ui.byTest('restore-close');
if (closeBtn) closeBtn.click();
await __ui.waitFor(() => !__ui.byTest('restore-dialog'), 10000, 'restore closed');
const mainBody = __ui.text('reply-option-body-1') || '';
out.mainReplyBodyAfterRestore = mainBody;
out.mainReplyStillRedacted =
  mainBody.includes('<PERSON_9>') &&
  mainBody.includes('<AMOUNT_4>') &&
  mainBody.includes('<EMAIL_1>') &&
  mainBody.includes('<DATE_5>');
out.mainReplyLeaksRealValues =
  mainBody.includes('Omar Hassan') ||
  mainBody.includes('$3,400') ||
  mainBody.includes('nadia.kamel@example.com') ||
  mainBody.includes('22 April 2026');
return out;
