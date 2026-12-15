// Phase 11a: Pick / Edit / Final on the saved fixture Draft, then open Restore,
// select candidates, and leave the dialog open for a screenshot.
// The Draft is a synthetic saved-Draft fixture because the live free model
// returned HTTP 429 (composer_limit) during this device pass.
const out = {};
__ui.nav('Draft');
await __ui.waitFor(() => __ui.byTest('draft-screen'), 15000, 'draft screen');
await __ui.waitFor(() => __ui.byTest('learning-panel'), 30000, 'learning panel');
await __ui.waitFor(() => !__ui.byTest('draft-loading'), 20000, 'draft loaded');
out.draftId = __ui.text('[data-testid="draft-id"]');
out.draftNotes = __ui.text('[data-testid="draft-notes"]');

async function waitIdle(label, timeoutMs = 90000) {
  await __ui.sleep(350);
  await __ui.waitFor(() => !__ui.byTest('learning-busy'), timeoutMs, label + ' idle');
  await __ui.sleep(250);
}

// PICK option 1
__ui.clickTest('learning-pick-1');
await waitIdle('pick');
out.pickSummary = __ui.text('[data-testid="learning-summary"]');
out.pickError =
  __ui.byTest('learning-error')?.innerText ??
  __ui.byTest('learning-invalid')?.innerText ??
  __ui.byTest('learning-request-error')?.innerText ??
  null;
out.pickWeights = __ui.text('[data-testid="learning-weights"]');
out.pickSnapshot = __ui.text('[data-testid="learning-snapshot"]');

// EDIT option 1
const editOption = __ui.byTest('learning-edit-option');
if (editOption) __ui.setValue(editOption, '1');
await __ui.waitFor(() => __ui.byTest('learning-edit-body')?.value?.length > 0, 10000, 'edit body prefilled');
const currentBody = __ui.byTest('learning-edit-body').value;
out.editOriginalBody = currentBody;
out.editOriginalSubject = __ui.byTest('learning-edit-subject').value;
const newBody = currentBody.replace(/\n+$/, '') + '\n\nI appreciate your prompt confirmation.';
__ui.setTest('learning-edit-body', newBody);
__ui.setTest('learning-edit-subject', __ui.byTest('learning-edit-subject').value + ' (updated)');
__ui.setTest('learning-critique', 'Keep it short and polite; avoid extra filler.');
__ui.clickTest('learning-edit-apply');
await waitIdle('edit');
out.editSummary = __ui.text('[data-testid="learning-summary"]');
out.editDiff = __ui.text('[data-testid="learning-diff"]');
out.editResultText = __ui.byTest('learning-edit-result')?.innerText?.slice(0, 2000) ?? null;
out.editError =
  __ui.byTest('learning-error')?.innerText ??
  __ui.byTest('learning-invalid')?.innerText ??
  __ui.byTest('learning-request-error')?.innerText ??
  null;
out.lessonText = __ui.byTest('learning-lesson')?.innerText ?? null;
out.snapshotText = __ui.text('[data-testid="learning-snapshot"]');

// FINAL
__ui.clickTest('learning-final');
await waitIdle('final');
await __ui.waitFor(
  () =>
    __ui.byTest('learning-final-result') ||
    __ui.byTest('learning-error') ||
    __ui.byTest('learning-invalid') ||
    __ui.byTest('learning-request-error'),
  30000,
  'final result',
);
out.finalSummary = __ui.text('[data-testid="learning-summary"]');
out.finalId = __ui.text('[data-testid="learning-final-id"]');
out.finalSourceBadge = __ui.text('[data-testid="learning-final-source-badge"]');
out.finalResultText = __ui.byTest('learning-final-result')?.innerText?.slice(0, 2000) ?? null;
out.finalError =
  __ui.byTest('learning-error')?.innerText ??
  __ui.byTest('learning-invalid')?.innerText ??
  __ui.byTest('learning-request-error')?.innerText ??
  null;
out.finalSnapshot = __ui.text('[data-testid="learning-snapshot"]');

// RESTORE from Option 1
const restoreBtn = __ui.byTest('restore-open-1');
out.restoreButtonPresent = Boolean(restoreBtn);
if (restoreBtn) {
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
  out.restoreDialogText = __ui.byTest('restore-dialog')?.innerText?.slice(0, 3000) ?? null;
  out.restoreRecipient = __ui.text('[data-testid="restore-recipient"]');
  const placeholders = __ui
    .qa('[data-testid^="restore-placeholder-"]')
    .filter((el) => /^restore-placeholder-\d+$/.test(el.getAttribute('data-testid') || ''));
  out.restorePlaceholders = placeholders.map((el) => ({
    placeholder: el.getAttribute('data-placeholder'),
    manual: el.getAttribute('data-manual-fill'),
    text: el.innerText.slice(0, 500),
  }));
  // Pick the first candidate for every placeholder that has candidates.
  placeholders.forEach((el, idx) => {
    if (el.getAttribute('data-manual-fill') === 'true') return;
    const radio = el.querySelector(`[data-testid="restore-candidate-${idx}-0"]`);
    if (radio) {
      const input = el.querySelector('input[type="radio"]');
      if (input && !input.checked) {
        input.click();
      } else if (!input) {
        radio.click();
      }
    }
  });
  await __ui.waitFor(() => !__ui.byTest('restore-preview-loading'), 30000, 'restore preview updated');
  await __ui.sleep(900);
  out.restorePreviewSubject = __ui.text('[data-testid="restore-preview-subject"]');
  out.restorePreviewBody = __ui.text('[data-testid="restore-preview-body"]');
  out.restoreRemaining = __ui.text('[data-testid="restore-remaining"]');
  out.restoreAllRestored = __ui.text('[data-testid="restore-all-restored"]');
  out.restoreManualNote = __ui.text('[data-testid="restore-preview-manual"]');
  out.restoreCopyEnabled = __ui.byTest('restore-copy') ? !__ui.byTest('restore-copy').disabled : false;
  out.restoreSaveEnabled = __ui.byTest('restore-save') ? !__ui.byTest('restore-save').disabled : false;
}
return out;
