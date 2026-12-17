// Plain-language UI device proof phase 00: first-run wizard, Get started landing,
// grouped navigation, and the folded "What gets created" folder tree.
// Requires window.__proof = { root, workspace, fixtures, appdata } injected via ui.mjs.
const P = window.__proof;
if (!P) throw new Error("window.__proof is not initialized");
const { byTest, q, qa, text, setSel, clickText, waitFor, waitTest, sleep } = __ui;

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

async function settledChecklist() {
  await waitFor(
    () =>
      qa('[data-testid^="get-started-step-"]').length === 5 &&
      qa('[data-testid^="get-started-step-"]').every(
        (el) => el.getAttribute("data-state") !== "loading",
      ),
    20000,
    "Get started checklist settled",
  );
}

function captureChecklist() {
  return qa('[data-testid^="get-started-step-"]').map((el) => ({
    id: el.getAttribute("data-testid"),
    state: el.getAttribute("data-state"),
    next: el.getAttribute("data-next"),
    heading: el.querySelector("h3")?.textContent ?? null,
    badge: el.querySelector(".get-started-step-badge")?.textContent ?? null,
    description: san(el.querySelector(".get-started-step-desc")?.textContent ?? null),
    action: el.querySelector("button")?.textContent ?? null,
  }));
}

const out = { phase: "plain-00-setup" };
await waitFor(() => byTest("workspace-setup") || byTest("get-started-screen"), 25000, "app shell or setup");
out.freshSetup = Boolean(byTest("workspace-setup"));
if (out.freshSetup) {
  await waitFor(() => byTest("detected-os"), 10000, "detected OS");
  out.detectedOs = text('[data-testid="detected-os"]');
  setSel("#workspace-location", P.workspace);
  clickText("Continue");
  await waitFor(() => q("#display-name-latin"), 10000, "names step");
  out.namesHeading = q("h1")?.innerText ?? null;
  setSel("#display-name-latin", "Mira Hanna");
  setSel("#display-name-arabic", "ميرا حنا");
  clickText("Continue");
  await waitFor(() => q("#sending-address-0"), 10000, "addresses step");
  out.addressesHeading = q("h1")?.innerText ?? null;
  setSel("#sending-address-0", "mira@example.com");
  clickText("Add another address");
  await waitFor(() => q("#sending-address-1"), 10000, "second address input");
  setSel("#sending-address-1", "mira.ar@example.org");
  clickText("Continue");
  await waitFor(() => byTest("review-path"), 10000, "review step");
  out.reviewHeading = q("h1")?.innerText ?? null;
  out.reviewPath = san(text('[data-testid="review-path"]'));
  const tree = byTest("what-gets-created");
  out.folderTree = {
    present: Boolean(tree),
    openBefore: tree?.hasAttribute("open") ?? null,
    visibleBefore: tree?.open === true ? san(tree.innerText) : null,
  };
  if (tree) {
    tree.querySelector("summary")?.click();
    await waitFor(() => tree.open === true, 5000, "folder tree opened");
    out.folderTree.openAfter = tree.open;
    out.folderTree.visibleAfter = san(tree.innerText).slice(0, 900);
  }
  clickText("Create folder");
  await waitTest("setup-complete", 30000);
  out.completeHeading = q("h2")?.innerText ?? null;
  out.completePath = san(text('[data-testid="complete-path"]'));
  clickText("Open your folder");
  await waitFor(() => byTest("get-started-screen"), 20000, "Get started landing");
}
await settledChecklist();
out.landing = {
  h1: q("h1")?.innerText ?? null,
  eyebrow: q(".page-header .eyebrow")?.innerText ?? null,
  lede: san(q(".page-header .page-lede")?.innerText ?? null),
  folderLabel: q(".workspace-status .nav-label")?.innerText ?? null,
  folderPath: san(q(".workspace-status-path")?.innerText ?? null),
};
out.sidebar = {
  labels: qa("nav .nav-label").map((el) => el.innerText.trim()),
  buttons: qa("nav button").map((el) => el.innerText.trim()),
  current: qa("nav button[aria-current='page']").map((el) => el.innerText.trim()),
};
out.checklist = captureChecklist();
out.optionalCards = qa(".get-started-optional-card").map((el) => ({
  title: el.querySelector("h3")?.innerText ?? null,
  action: el.querySelector("button")?.innerText ?? null,
}));
out.oldDashboardPlaceholderPresent = qa("nav *").some((el) =>
  (el.innerText || "").includes("Dashboard"),
);
await sleep(300);
return out;
