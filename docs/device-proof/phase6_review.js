const out = {};
__ui.nav('Redaction review');
await __ui.waitFor(() => __ui.byTest('review-screen'), 15000, 'review screen');
await __ui.waitFor(() => !__ui.byTest('review-loading') && (__ui.byTest('side-by-side') || __ui.byTest('review-load-failure')), 30000, 'review loaded');
out.emailCount = __ui.text('[data-testid="review-email-count"]');
out.sideBySideExcerpt = __ui.byTest('side-by-side')?.innerText?.slice(0, 1500) ?? null;
out.candidateCountBefore = __ui.text('[data-testid="candidate-count"]');
out.candidatesBefore = __ui.allTest('candidate-row').length
  ? __ui.qa('[data-testid^="candidate-"]').filter((el) => /^candidate-\d+$/.test(el.getAttribute('data-testid'))).map((el) => el.innerText)
  : [];
out.candidatesText = __ui.byTest('candidate-review')?.innerText?.slice(0, 1200) ?? null;
out.auditHitsBefore = __ui.text('[data-testid="candidate-audit-hits"]');
// Add the first unknown-name candidate through the native review screen if present.
const addFirst = __ui.byTest('candidate-add-0');
if (addFirst) {
  out.addedCandidate = __ui.byTest('candidate-0')?.innerText?.split('\n')[0] ?? 'unknown';
  addFirst.click();
  await __ui.waitFor(() => __ui.byTest('review-action-failure') || __ui.text('[data-testid="candidate-audit-hits"]') === '0 hits' || __ui.byTest('candidate-count')?.innerText !== out.candidateCountBefore, 90000, 'add name rerun');
  await __ui.waitFor(() => !__ui.qa('button').some((b) => (b.innerText || '').includes('Working')), 90000, 'review idle');
}
out.candidateCountAfter = __ui.text('[data-testid="candidate-count"]');
out.auditHitsAfter = __ui.text('[data-testid="candidate-audit-hits"]');
out.actionFailure = __ui.byTest('review-action-failure')?.innerText ?? null;
// Checkpoint 1: ensure the pipeline test gate is green, then pass.
let testsStatus = __ui.text('[data-testid="checkpoint-tests-status"]');
out.checkpointTestsStatusBefore = testsStatus;
if (testsStatus !== 'Passed') {
  const runBtn = __ui.byTest('checkpoint-run-diagnostics');
  if (runBtn) {
    runBtn.click();
    await __ui.waitFor(() => __ui.text('[data-testid="checkpoint-tests-status"]') === 'Passed' || __ui.byTest('checkpoint-diagnostics-error'), 200000, 'checkpoint diagnostics passed');
  }
}
out.checkpointTestsStatus = __ui.text('[data-testid="checkpoint-tests-status"]');
out.checkpointTestsPassed = __ui.text('[data-testid="checkpoint-tests-passed"]');
out.checkpointTestsTotal = __ui.text('[data-testid="checkpoint-tests-total"]');
out.checkpointKept = __ui.text('[data-testid="checkpoint-kept"]');
out.checkpointAuditResult = __ui.text('[data-testid="checkpoint-audit-result"]');
const passBtn = __ui.byTest('pass-checkpoint-button');
out.passButtonDisabledBefore = passBtn ? passBtn.disabled : null;
if (passBtn && !passBtn.disabled) {
  passBtn.click();
  await __ui.waitFor(() => __ui.byTest('full-run-result') || __ui.byTest('checkpoint-failure'), 180000, 'checkpoint full run');
}
out.checkpointPassedText = __ui.text('[data-testid="checkpoint-passed-badge"]');
out.checkpointFailure = __ui.byTest('checkpoint-failure')?.innerText ?? null;
out.fullRunStatus = __ui.text('[data-testid="full-run-status"]');
out.fullRunTotalEmails = __ui.text('[data-testid="full-run-total-emails"]');
out.fullRunLearningEmails = __ui.text('[data-testid="full-run-learning-emails"]');
out.fullRunHoldoutEmails = __ui.text('[data-testid="full-run-holdout-emails"]');
out.fullRunHoldoutThreads = __ui.text('[data-testid="full-run-holdout-threads"]');
out.fullRunTotalThreads = __ui.text('[data-testid="full-run-total-threads"]');
out.fullRunLearningThreads = __ui.text('[data-testid="full-run-learning-threads"]');
out.fullRunSeed = __ui.text('[data-testid="full-run-seed"]');
out.fullRunText = __ui.byTest('full-run-result')?.innerText?.slice(0, 2000) ?? null;
return out;
