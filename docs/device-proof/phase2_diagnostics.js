const out = {};
__ui.nav('Diagnostics');
await __ui.waitFor(() => __ui.byTest('bundle-ready') || __ui.byTest('bundle-missing') || __ui.byTest('bundle-error'), 20000, 'bundle status');
out.bundleReady = __ui.byTest('bundle-ready')?.innerText ?? null;
out.pythonPath = __ui.text('[data-testid="bundle-python-path"]');
out.bundleMissing = __ui.byTest('bundle-missing')?.innerText ?? null;
if (__ui.byTest('bundle-ready')) {
  __ui.clickText('Run diagnostics');
  await __ui.waitFor(() => __ui.byTest('pipeline-tests') || __ui.byTest('diagnostics-failure'), 200000, 'diagnostics result');
  out.testsStatus = __ui.byTest('pipeline-tests')?.getAttribute('data-status') ?? null;
  out.testsPassed = __ui.text('[data-testid="tests-passed"]');
  out.testsFailed = __ui.text('[data-testid="tests-failed"]');
  out.testsSkipped = __ui.text('[data-testid="tests-skipped"]');
  out.testsTotal = __ui.text('[data-testid="tests-total"]');
  out.testsExit = __ui.text('[data-testid="tests-exit-code"]');
  out.smokeStatus = __ui.byTest('pipeline-smoke')?.getAttribute('data-status') ?? null;
  out.smokePython = __ui.text('[data-testid="smoke-python"]');
  out.smokeSqlite = __ui.text('[data-testid="smoke-sqlite"]');
  out.smokeFts5 = __ui.text('[data-testid="smoke-fts5"]');
  out.smokeWorkspace = __ui.text('[data-testid="smoke-workspace"]');
  out.smokeNonce = __ui.text('[data-testid="smoke-nonce"]');
  out.smokeExit = __ui.text('[data-testid="smoke-exit-code"]');
  out.failure = __ui.byTest('diagnostics-failure')?.innerText ?? null;
}
return out;
