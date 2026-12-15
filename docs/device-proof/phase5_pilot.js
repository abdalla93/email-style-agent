const out = {};
__ui.nav('Pilot');
await __ui.waitFor(() => __ui.byTest('pilot-screen'), 15000, 'pilot screen');
__ui.clickText('Run pilot');
await __ui.waitFor(
  () => __ui.byTest('pilot-report') || __ui.byTest('pilot-request-error') || document.body.innerText.includes('Pilot failed') || document.body.innerText.includes('Pilot could not run'),
  240000,
  'pilot report',
);
out.report = __ui.byTest('pilot-report')?.innerText?.slice(0, 6000) ?? null;
out.overallStatus = __ui.text('[data-testid="pilot-overall-status"]');
out.kept = __ui.text('[data-testid="pilot-kept"]');
out.selected = __ui.text('[data-testid="pilot-selected"]');
out.injectionFlagged = __ui.text('[data-testid="pilot-injection-flagged"]');
out.auditHits = __ui.text('[data-testid="pilot-audit-hits"]');
out.auditStatus = __ui.text('[data-testid="pilot-audit-status"]');
out.langEn = __ui.text('[data-testid="pilot-lang-en"]');
out.langAr = __ui.text('[data-testid="pilot-lang-ar"]');
out.langMixed = __ui.text('[data-testid="pilot-lang-mixed"]');
out.sampleCount = __ui.text('[data-testid="pilot-sample-count"]');
out.testsStatus = __ui.text('[data-testid="pilot-tests-status"]');
out.testsPassed = __ui.text('[data-testid="pilot-tests-passed"]');
out.testsFailed = __ui.text('[data-testid="pilot-tests-failed"]');
out.testsSkipped = __ui.text('[data-testid="pilot-tests-skipped"]');
out.testsTotal = __ui.text('[data-testid="pilot-tests-total"]');
out.dropReasons = __ui.text('[data-testid="pilot-drop-reasons"]');
out.error = __ui.byTest('pilot-request-error')?.innerText ?? __ui.byTest('pilot-error')?.innerText ?? null;
return out;
