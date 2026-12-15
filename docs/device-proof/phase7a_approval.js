const out = {};
__ui.nav('Index');
await __ui.waitFor(() => __ui.byTest('index-screen'), 15000, 'index screen');
await __ui.waitFor(() => __ui.byTest('embedding-approval-dialog') || __ui.byTest('embedding-approved') || __ui.byTest('embedding-not-ready'), 20000, 'index state');
out.cacheDir = __ui.text('[data-testid="embedding-cache-dir"]');
out.primaryModel = __ui.byTest('embedding-model-primary')?.innerText ?? null;
out.fallbackModel = __ui.byTest('embedding-model-fallback')?.innerText ?? null;
out.indexModeNote = __ui.text('[data-testid="index-mode-note"]');
return out;
