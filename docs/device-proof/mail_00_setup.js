// Mail Source expansion device proof phase 00: fresh Workspace setup through
// the real first-run wizard. Requires window.__proof.workspace (injected via
// ui.mjs eval before running; no machine paths are stored in this file).
const P = window.__proof;
if (!P) throw new Error("window.__proof is not initialized");
const { byTest, q, qa, setSel, text, clickText, waitFor, waitTest, sleep } = __ui;

function san(value) {
  if (value === null || value === undefined) return value;
  let s = String(value);
  for (const [from, to] of [
    [P.workspace, "<workspace>"],
    [P.fixtures, "<fixtures>"],
    [P.appdata, "<appdata>"],
    [P.root, "<proof-root>"],
  ]) {
    if (!from) continue;
    s = s.split(from).join(to);
    s = s.split(from.replace(/\\/g, "/")).join(to);
  }
  return s.replace(/[A-Za-z]:\\[^\s"'<>|]+/g, "<local-path>");
}

const out = { phase: "00-setup", proofWorkspaceLabel: "<workspace>" };
await waitFor(
  () => byTest("workspace-setup") || q(".app-shell"),
  20000,
  "app shell or setup",
);
out.setupRanFresh = Boolean(byTest("workspace-setup"));
if (out.setupRanFresh) {
  out.detectedOs = text('[data-testid="detected-os"]');
  setSel("#workspace-location", P.workspace);
  clickText("Continue");
  await waitFor(() => q("#display-name-latin"), 10000, "names step");
  setSel("#display-name-latin", "Mira Hanna");
  setSel("#display-name-arabic", "ميرا حنا");
  clickText("Continue");
  await waitFor(() => q("#sending-address-0"), 10000, "addresses step");
  setSel("#sending-address-0", "mira@example.com");
  clickText("Add another address");
  await waitFor(() => q("#sending-address-1"), 10000, "second address input");
  setSel("#sending-address-1", "mira.ar@example.org");
  clickText("Continue");
  await waitFor(() => byTest("review-path"), 10000, "review step");
  out.reviewPath = san(text('[data-testid="review-path"]'));
  clickText("Create Workspace");
  await waitTest("setup-complete", 30000);
  out.completePath = san(text('[data-testid="complete-path"]'));
  out.completeText = san(text('[data-testid="setup-complete"]'));
  clickText("Open Workspace");
  await waitFor(() => q("nav"), 15000, "main shell nav");
}
out.nav = qa("nav button").map((b) => b.innerText.trim());
await sleep(250);
out.profileHeading = qa("h2")
  .map((h) => h.innerText.trim())
  .slice(0, 5);
return out;
