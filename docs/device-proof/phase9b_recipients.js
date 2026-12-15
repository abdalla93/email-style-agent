const out = {};
__ui.nav('Recipients');
await __ui.waitFor(() => __ui.byTest('recipients-screen'), 15000, 'recipients screen');
await __ui.waitFor(() => !__ui.byTest('recipients-loading'), 20000, 'recipients loaded');
await __ui.sleep(500);
out.hasProblem = Boolean(__ui.byTest('recipients-problem'));
out.problemText = __ui.byTest('recipients-problem')?.innerText ?? null;
const rerun = __ui.qa('button').find((b) => (b.innerText || '').includes('Infer categories') || (b.innerText || '').includes('Re-infer categories'));
out.buttonText = rerun ? rerun.innerText : null;
if (!__ui.byTest('recipient-categories') && rerun) {
  rerun.click();
  await __ui.waitFor(() => !__ui.byTest('recipients-loading') && (__ui.byTest('recipient-categories') || __ui.byTest('recipients-error') || __ui.byTest('recipients-request-error') || __ui.byTest('recipients-empty')), 90000, 'recipients inferred');
  await __ui.waitFor(() => !__ui.qa('button').some((b) => (b.innerText || '').includes('Inferring')), 90000, 'infer idle');
}
await __ui.sleep(600);
out.categories = __ui.qa('[data-testid^="recipient-category-"]').map((el) => ({ testid: el.getAttribute('data-testid'), text: el.innerText.slice(0, 300) }));
out.aliases = __ui.qa('[data-testid^="recipient-alias-"]').map((el) => ({ testid: el.getAttribute('data-testid'), text: el.innerText.slice(0, 300) }));
out.error = __ui.byTest('recipients-error')?.innerText ?? __ui.byTest('recipients-request-error')?.innerText ?? null;
out.text = __ui.byTest('recipients-screen')?.innerText?.slice(0, 2500) ?? null;
out.markdown = __ui.byTest('recipients-markdown')?.innerText?.slice(0, 2000) ?? null;
return out;
