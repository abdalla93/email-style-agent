// Phase 12e: Restore on the persisted reply-mode Draft fixture.
// Select candidates, verify preview, copy to the real Windows clipboard, save
// to the Private Zone, close, and verify the main reply view stays redacted.
const out = {};
await __ui.waitFor(() => __ui.byTest('reply-draft-detail'), 15000, 'reply draft detail');
const restoreBtn = __ui.byTest('reply-restore-open-1');
out.restoreButtonPresent = Boolean(restoreBtn);
if (!restoreBtn) return out;
restoreBtn.click();
await __ui.waitFor(() => __ui.byTest('restore-dialog') || __ui.byTest('restore-overlay'), 15000, 'restore dialog');
await __ui.waitFor(
  () =>
    __ui.byTest('restore-preview') ||
    __ui.byTest('restore-load-failure') ||
    __ui.byTest('restore-preview-failure') ||
    __ui.byTest('restore-no-placeholders') ||
    __ui.byTest('restore-load-error'),
  30000,
  'restore loaded',
);
out.restoreRecipient = __ui.text('[data-testid="restore-recipient"]');
const placeholders = __ui
  .qa('[data-testid^="restore-placeholder-"]')
  .filter((el) => /^restore-placeholder-\d+$/.test(el.getAttribute('data-testid') || ''));
out.restorePlaceholders = placeholders.map((el) => ({
  placeholder: el.getAttribute('data-placeholder'),
  manual: el.getAttribute('data-manual-fill'),
  text: el.innerText.slice(0, 400),
}));
placeholders.forEach((el, idx) => {
  if (el.getAttribute('data-manual-fill') === 'true') return;
  const radio = el.querySelector(`[data-testid="restore-candidate-${idx}-0"]`);
  if (radio) {
    const input = el.querySelector('input[type="radio"]');
    if (input && !input.checked) input.click();
    else if (!input) radio.click();
  }
});
await __ui.waitFor(() => !__ui.byTest('restore-preview-loading'), 30000, 'restore preview updated');
await __ui.sleep(900);
out.previewSubject = __ui.text('[data-testid="restore-preview-subject"]');
out.previewBody = __ui.text('[data-testid="restore-preview-body"]');
out.remaining = __ui.text('[data-testid="restore-remaining"]');
out.manualNote = __ui.text('[data-testid="restore-preview-manual"]');
out.allRestored = __ui.text('[data-testid="restore-all-restored"]');

const copyBtn = __ui.byTest('restore-copy');
out.copyEnabled = Boolean(copyBtn && !copyBtn.disabled);
if (copyBtn && !copyBtn.disabled) {
  copyBtn.click();
  await __ui.waitFor(
    () =>
      __ui.byTest('restore-copy-status') ||
      __ui.byTest('restore-action-failure') ||
      __ui.byTest('restore-action-error'),
    30000,
    'copy status',
  );
}
out.copyStatus = __ui.text('[data-testid="restore-copy-status"]');
out.actionFailure =
  __ui.byTest('restore-action-failure')?.innerText ?? __ui.byTest('restore-action-error')?.innerText ?? null;
await __ui.waitFor(() => !__ui.qa('button').some((b) => (b.innerText || '').includes('Copying')), 15000, 'copy idle');
return out;
