const out = {};
__ui.nav('Index');
await __ui.waitFor(() => __ui.byTest('index-screen'), 15000, 'index screen');
await __ui.waitFor(
  () => __ui.byTest('embedding-approval-dialog') || __ui.byTest('embedding-approved') || __ui.byTest('embedding-not-ready'),
  20000,
  'index approval state',
);
out.cacheDir = __ui.text('[data-testid="embedding-cache-dir"]');
out.primaryModel = __ui.byTest('embedding-model-primary')?.innerText ?? null;
out.fallbackModel = __ui.byTest('embedding-model-fallback')?.innerText ?? null;
out.modeNoteBefore = __ui.text('[data-testid="index-mode-note"]');
if (__ui.byTest('embedding-approval-dialog')) {
  __ui.clickText('Approve and download model');
  await __ui.waitFor(
    () => __ui.byTest('embedding-approved') || __ui.byTest('embedding-not-ready') || __ui.byTest('embedding-approval-error') || document.body.innerText.includes('Embedding download failed'),
    240000,
    'embedding approval finished',
  );
}
out.approvedModelId = __ui.text('[data-testid="approved-model-id"]');
out.approvedSelection = __ui.text('[data-testid="approved-model-selection"]');
out.approvedCard = __ui.byTest('embedding-approved')?.innerText ?? null;
out.notReady = __ui.byTest('embedding-not-ready')?.innerText ?? null;
out.modeNoteAfter = __ui.text('[data-testid="index-mode-note"]');
if (__ui.byTest('embedding-approved') || __ui.byTest('embedding-not-ready')) {
  __ui.clickText('Build index');
  await __ui.waitFor(
    () => __ui.byTest('index-build-result') || __ui.byTest('index-build-error') || __ui.byTest('index-build-request-error'),
    240000,
    'index build finished',
  );
  out.buildTotal = __ui.text('[data-testid="build-result-total"]');
  out.buildLearning = __ui.text('[data-testid="build-result-learning"]');
  out.buildHoldout = __ui.text('[data-testid="build-result-holdout"]');
  out.buildEmbeddings = __ui.text('[data-testid="build-result-embeddings"]');
  out.buildEmbedder = __ui.text('[data-testid="build-result-embedder"]');
  out.buildError = __ui.byTest('index-build-error')?.innerText ?? __ui.byTest('index-build-request-error')?.innerText ?? null;
}
out.indexState = __ui.byTest('index-state')?.innerText ?? null;
// Retrieval test box
const queryInput = __ui.q('#retrieval-query');
if (queryInput) {
  __ui.setSel('#retrieval-query', 'invoice payment due date');
  __ui.clickText('Test retrieval');
  await __ui.waitFor(
    () => __ui.byTest('retrieval-result') || __ui.byTest('retrieval-error') || __ui.byTest('retrieval-request-error'),
    180000,
    'retrieval result',
  );
  out.retrievalVectorStatus = __ui.text('[data-testid="retrieval-vector-status"]');
  out.retrievalSelected = __ui.text('[data-testid="retrieval-selected"]');
  out.retrievalCandidates = __ui.text('[data-testid="retrieval-candidates"]');
  out.retrievalBm25 = __ui.text('[data-testid="retrieval-bm25"]');
  out.retrievalVector = __ui.text('[data-testid="retrieval-vector"]');
  out.retrievalMeta = __ui.text('[data-testid="retrieval-meta"]');
  out.retrievalExemplars = __ui.allTest('retrieval-exemplar').length;
  out.retrievalError = __ui.byTest('retrieval-error')?.innerText ?? __ui.byTest('retrieval-request-error')?.innerText ?? null;
}
return out;
