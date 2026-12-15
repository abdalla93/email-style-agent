const out = {};
__ui.nav('Analyze');
await __ui.waitFor(() => __ui.byTest('analysis-screen'), 15000, 'analysis screen');
await __ui.waitFor(() => !__ui.byTest('analysis-loading'), 20000, 'analysis loaded');
out.intro = (document.body.innerText || '').slice(0, 500);
__ui.setSel('#analysis-seed', '42');
__ui.clickText('Run analysis');
await __ui.waitFor(
  () => __ui.byTest('analysis-result') || __ui.byTest('analysis-error') || __ui.byTest('analysis-request-error') || __ui.byTest('analysis-dashboard'),
  240000,
  'analysis finished',
);
out.result = __ui.text('[data-testid="analysis-result"]');
out.error = __ui.byTest('analysis-error')?.innerText ?? __ui.byTest('analysis-request-error')?.innerText ?? null;
out.errorCode = __ui.byTest('analysis-error')?.getAttribute('data-error-code') ?? null;
out.errorHint = __ui.byTest('analysis-error-hint')?.innerText ?? null;
out.statsEn = __ui.byTest('stats-card-en')?.innerText?.slice(0, 2000) ?? null;
out.statsAr = __ui.byTest('stats-card-ar')?.innerText?.slice(0, 2000) ?? null;
out.thinEn = __ui.text('[data-testid="thin-warning-en"]');
out.thinAr = __ui.text('[data-testid="thin-warning-ar"]');
out.profiles = __ui.byTest('analysis-profiles')?.innerText?.slice(0, 4000) ?? null;
out.arabicHabits = __ui.byTest('arabic-habits')?.innerText?.slice(0, 2000) ?? null;
return out;
