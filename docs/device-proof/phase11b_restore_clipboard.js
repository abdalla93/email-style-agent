// Phase 11b: with the Restore dialog open and candidates selected, click
// Copy restored text and Save to Private Zone, then close and verify the main
// Draft view is still redacted.
const out = {};
await __ui.waitFor(() => __ui.byTest('restore-dialog'), 10000, 'restore dialog open');
out.previewBeforeCopy = __ui.text('[data-testid="restore-preview-body"]');
const copyBtn = __ui.byTest('restore-copy');
out.copyEnabled = Boolean(copyBtn && !copyBtn.disabled);
if (copyBtn && !copyBtn.disabled) {
  copyBtn.click();
  await __ui.waitFor(
    () => __ui.byTest('restore-copy-status') || __ui.byTest('restore-action-failure') || __ui.byTest('restore-action-error'),
    30000,
    'copy status',
  );
}
out.restoreCopyStatus = __ui.text('[data-testid="restore-copy-status"]');
out.restoreActionFailure =
  __ui.byTest('restore-action-failure')?.innerText ?? __ui.byTest('restore-action-error')?.innerText ?? null;
await __ui.waitFor(() => !__ui.qa('button').some((b) => (b.innerText || '').includes('Copying')), 15000, 'copy idle');

const saveBtn = __ui.byTest('restore-save');
out.saveEnabled = Boolean(saveBtn && !saveBtn.disabled);
if (saveBtn && !saveBtn.disabled) {
  saveBtn.click();
  await __ui.waitFor(
    () => __ui.byTest('restore-save-status') || __ui.byTest('restore-action-failure') || __ui.byTest('restore-action-error'),
    30000,
    'save status',
  );
}
out.restoreSaveStatus = __ui.text('[data-testid="restore-save-status"]');
out.restoreSaveFailure =
  __ui.byTest('restore-action-failure')?.innerText ?? __ui.byTest('restore-action-error')?.innerText ?? null;
await __ui.waitFor(() => !__ui.qa('button').some((b) => (b.innerText || '').includes('Saving')), 15000, 'save idle');

out.restorePreviewSubjectAfter = __ui.text('[data-testid="restore-preview-subject"]');
out.restorePreviewBodyAfter = __ui.text('[data-testid="restore-preview-body"]');

const closeBtn = __ui.byTest('restore-close');
if (closeBtn) closeBtn.click();
await __ui.waitFor(() => !__ui.byTest('restore-dialog'), 10000, 'restore closed');
// Verify main Draft view stays redacted (no real values).
const mainBody = __ui.text('option-body-1') || '';
out.mainViewBodyAfterRestore = mainBody;
out.mainViewStillRedacted = mainBody.includes('<PERSON_9>') && mainBody.includes('<AMOUNT_4>') && mainBody.includes('<DATE_5>');
out.mainViewLeaksRealValues =
  mainBody.includes('Omar Hassan') || mainBody.includes('$3,400') || mainBody.includes('22 April 2026');
out.finalLearningText = __ui.byTest('learning-final-result')?.innerText?.slice(0, 1500) ?? null;
return out;
