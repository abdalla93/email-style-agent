// Plain-language UI device proof phase 02: leave the app on a given screen for
// the screenshot step. Pass the nav label in window.__proof.captureNav.
const P = window.__proof;
if (!P) throw new Error("window.__proof is not initialized");
await __ui.waitFor(() => __ui.q("nav"), 15000, "app shell");
if (P.captureNav) {
  __ui.nav(P.captureNav);
  await __ui.sleep(500);
}
const out = {
  screen: P.captureNav,
  h1: __ui.q("h1")?.innerText ?? null,
  navCurrent: __ui.qa("nav button[aria-current='page']").map((b) => b.innerText.trim()),
};
return out;
