const out = {};
// Recipients
__ui.nav('Recipients');
await __ui.waitFor(() => __ui.byTest('recipients-screen'), 15000, 'recipients screen');
await __ui.waitFor(() => !__ui.byTest('recipients-loading'), 20000, 'recipients loaded');
const inferBtn = __ui.qa('button').find((b) => (b.innerText || '').includes('Infer categories') || (b.innerText || '').includes('Re-infer categories'));
if (inferBtn) {
  inferBtn.click();
  await __ui.waitFor(
    () => __ui.byTest('recipient-categories') || __ui.byTest('recipients-error') || __ui.byTest('recipients-request-error') || __ui.byTest('recipients-empty'),
    60000,
    'recipients inferred',
  );
}
out.recipientsText = __ui.byTest('recipients-screen')?.innerText?.slice(0, 3000) ?? null;
out.recipientsError = __ui.byTest('recipients-error')?.innerText ?? __ui.byTest('recipients-request-error')?.innerText ?? null;
out.recipientCategories = __ui.allTest('recipient-category-recipient') ? '' : __ui.qa('[data-testid^="recipient-category-"]').length;
out.recipientAliases = __ui.qa('[data-testid^="recipient-alias-"]').length;

// Email types
__ui.nav('Email types');
await __ui.waitFor(() => __ui.byTest('email-types-screen'), 15000, 'types screen');
await __ui.waitFor(() => !__ui.byTest('email-types-loading'), 20000, 'types loaded');
const analyzeBtn = __ui.qa('button').find((b) => (b.innerText || '').includes('Analyze email types'));
if (analyzeBtn) {
  analyzeBtn.click();
  await __ui.waitFor(
    () => __ui.byTest('email-types-result') || __ui.byTest('email-types-error') || __ui.byTest('email-types-request-error') || __ui.byTest('email-types-table'),
    120000,
    'email types analyzed',
  );
}
out.typesResult = __ui.byTest('email-types-result')?.innerText ?? null;
out.typesError = __ui.byTest('email-types-error')?.innerText ?? __ui.byTest('email-types-request-error')?.innerText ?? null;
out.typesTable = __ui.byTest('email-types-table')?.innerText?.slice(0, 3000) ?? null;
out.typesText = __ui.byTest('email-types-screen')?.innerText?.slice(0, 2500) ?? null;

// Answer Bank
__ui.nav('Answer bank');
await __ui.waitFor(() => __ui.byTest('answer-bank-screen'), 15000, 'answer bank screen');
await __ui.waitFor(() => !__ui.byTest('answer-bank-loading'), 20000, 'answer bank loaded');
const extractBtn = __ui.qa('button').find((b) => (b.innerText || '').includes('Extract Answer Bank'));
if (extractBtn) {
  extractBtn.click();
  await __ui.waitFor(
    () => __ui.byTest('answer-bank-result') || __ui.byTest('answer-bank-error') || __ui.byTest('answer-bank-request-error') || __ui.byTest('checkpoint2-summary'),
    60000,
    'answer bank extracted',
  );
}
out.answerResult = __ui.byTest('answer-bank-result')?.innerText ?? null;
out.answerError = __ui.byTest('answer-bank-error')?.innerText ?? __ui.byTest('answer-bank-request-error')?.innerText ?? null;
out.answerCheckpoint2 = __ui.byTest('checkpoint2-summary')?.innerText?.slice(0, 2500) ?? null;
out.answerText = __ui.byTest('answer-bank-screen')?.innerText?.slice(0, 2500) ?? null;
return out;
