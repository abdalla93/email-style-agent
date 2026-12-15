const out = {};
async function importPst(label, pstPath, expectedName) {
  __ui.nav('Mail sources');
  await __ui.waitFor(() => __ui.byTest('mail-sources'), 15000, 'mail sources');
  await __ui.waitFor(() => !__ui.byTest('sources-loading'), 15000, 'sources loaded');
  if (__ui.byTest('sources-empty')) {
    __ui.clickText('Add source');
  } else {
    const addBtn = __ui.qa('button').find((b) => (b.innerText || '').trim() === 'Add source');
    if (!addBtn) throw new Error('Add source button missing');
    addBtn.click();
  }
  await __ui.waitTest('add-source', 10000);
  await __ui.waitFor(() => __ui.qa('button').some((b) => (b.innerText || '').trim() === 'Add Outlook source'), 10000, 'provider list');
  __ui.clickText('Add Outlook source');
  await __ui.waitFor(() => __ui.q('#source-label'), 10000, 'outlook form');
  __ui.setSel('#source-label', label);
  __ui.setSel('#pst-path', pstPath);
  __ui.clickText('Inspect PST');
  await __ui.waitFor(() => __ui.byTest('preview-summary') || __ui.byTest('source-error'), 60000, 'pst preview');
  const preview = {
    summary: __ui.text('[data-testid="preview-summary"]'),
    folderRows: __ui.allTest('folder-row-Sent Items').map((el) => el.innerText),
    otherFolders: __ui.qa('[data-testid^="other-folder-"]').map((el) => el.innerText),
    error: __ui.byTest('source-error')?.innerText ?? null,
  };
  if (preview.error) return { label, preview };
  // Select the Sent Items candidate checkbox.
  const folderRow = __ui.byTest('folder-row-Sent Items');
  const cb = folderRow.querySelector('input[type="checkbox"]');
  if (!cb.checked) cb.click();
  // Confirm checkbox (label.confirm-check input).
  const confirm = __ui.q('label.confirm-check input[type="checkbox"]');
  if (!confirm.checked) confirm.click();
  const confirmBtn = __ui.qa('button').find((b) => (b.innerText || '').trim() === 'Confirm and import');
  await __ui.waitFor(() => confirmBtn && !confirmBtn.disabled, 5000, 'confirm enabled');
  confirmBtn.click();
  await __ui.waitFor(() => __ui.byTest('import-result') || __ui.byTest('source-error'), 120000, 'import result');
  const result = {
    imported: __ui.text('[data-testid="result-imported"]'),
    skipped: __ui.text('[data-testid="result-skipped"]'),
    dropped: __ui.text('[data-testid="result-dropped"]'),
    skipReasons: __ui.text('[data-testid="skip-reasons"]'),
    dropReasons: __ui.text('[data-testid="drop-reasons"]'),
    resultText: __ui.byTest('import-result')?.innerText ?? null,
    error: __ui.byTest('source-error')?.innerText ?? null,
  };
  const done = __ui.qa('button').find((b) => (b.innerText || '').trim() === 'Done');
  if (done) done.click();
  await __ui.waitFor(() => __ui.byTest('mail-sources'), 10000, 'sources list');
  await __ui.waitFor(() => !__ui.byTest('sources-loading'), 10000, 'sources list loaded');
  result.sourcesText = __ui.byTest('mail-sources')?.innerText?.slice(0, 2500) ?? null;
  return { label, preview, result };
}
out.source1 = await importPst('Synthetic committed fixture', 'H:\\work\\email-target\\device-proof-21\\synthetic_sent.pst', 'synthetic_sent.pst');
out.source2 = await importPst('Synthetic 90-message proof corpus', 'H:\\work\\email-target\\device-proof-21\\device-proof-corpus.pst', 'device-proof-corpus.pst');
out.finalSources = __ui.byTest('mail-sources')?.innerText ?? null;
return out;
