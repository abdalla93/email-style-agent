// Plain-language UI device proof phase 01: Get started → Add mail → Try a few emails →
// Check what's hidden → Review step 1 → progress ticks; plain Write an email / Reply to
// an email screens; Settings detail disclosure; AI instructions; Troubleshooting.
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
function buttonExact(label) {
  return qa("button").find((b) => (b.innerText || "").trim() === label);
}
function allButtonsContaining(label) {
  return qa("button").filter((b) => (b.innerText || "").includes(label));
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
function disclosureState(el) {
  if (!el) return null;
  return {
    summary: el.querySelector("summary")?.innerText ?? null,
    open: el.open === true,
    textBefore: el.open ? san(el.innerText).slice(0, 700) : san(el.querySelector("summary")?.innerText ?? ""),
  };
}

const out = { phase: "plain-01-flow-progress" };
await waitFor(() => byTest("get-started-screen"), 15000, "Get started");
await settledChecklist();
out.before = { checklist: captureChecklist() };

// Step 1: Add your sent mail -> Your mail -> Add mail -> Outlook classic synthetic PST.
const mailStep = byTest("get-started-step-mail");
mailStep.querySelector("button").click();
await waitFor(() => byTest("mail-sources"), 15000, "Your mail screen");
await waitFor(() => qa("h1").some((h) => h.innerText.trim() === "Your mail"), 10000, "Your mail heading");
out.yourMail = {
  h1: q("h1")?.innerText ?? null,
  lede: san(q(".sources-head .sources-lede")?.innerText ?? null),
  emptyState: san(byTest("sources-empty")?.innerText ?? null),
};
const addMail = buttonExact("Add mail");
if (!addMail) throw new Error("missing Add mail button");
addMail.click();
await waitTest("add-source", 10000);
await waitFor(() => qa("li.provider-card").length === 8, 10000, "all 8 catalog cards");
out.catalog = qa("li.provider-card").map((el) => ({
  title: el.querySelector("h3")?.innerText ?? null,
  action: el.querySelector("button")?.innerText ?? null,
}));
const addOutlook = buttonExact("Add Outlook (classic desktop)");
if (!addOutlook) throw new Error("missing Add Outlook (classic desktop)");
addOutlook.click();
await waitFor(() => q("#pst-path"), 10000, "classic Outlook form");
setSel("#source-label", "Synthetic proof mail");
setSel("#pst-path", [P.fixtures, "synthetic_sent.pst"].join("\\"));
out.mailForm = {
  heading: q(".add-source-head h2")?.innerText ?? null,
  pathLabel: q("label[for='pst-path']")?.innerText ?? null,
};
buttonExact("Inspect PST").click();
await waitFor(() => byTest("preview-summary") || byTest("source-error"), 60000, "preview summary");
if (byTest("source-error")) throw new Error("preview failed: " + san(byTest("source-error").innerText));
out.preview = san(byTest("preview-summary")?.innerText ?? null);
const confirmBox = q('.confirm-check input[type="checkbox"]');
if (!confirmBox) throw new Error("missing confirm checkbox");
out.importGate = {
  importDisabledBeforeConfirm: buttonExact("Confirm and import")?.disabled ?? null,
  confirmCheckedBefore: confirmBox.checked,
};
confirmBox.click();
await waitFor(
  () => buttonExact("Confirm and import") && !buttonExact("Confirm and import").disabled,
  10000,
  "confirm enabled",
);
buttonExact("Confirm and import").click();
await waitFor(() => byTest("import-result") || byTest("source-error"), 120000, "import result");
if (byTest("source-error")) throw new Error("import failed: " + san(byTest("source-error").innerText));
out.importResult = {
  imported: text('[data-testid="result-imported"]'),
  skipped: text('[data-testid="result-skipped"]'),
  dropped: text('[data-testid="result-dropped"]'),
  text: san(byTest("import-result")?.innerText ?? null).slice(0, 900),
};
const sourceDetails = byTest("sources-technical-details");
out.mailDetailsAfterImport = disclosureState(sourceDetails);

// Step 2a: Try a few emails (deterministic, model-free).
__ui.nav("Try a few emails");
await waitTest("pilot-screen", 15000);
out.pilot = {
  h1: q("h1")?.innerText ?? null,
  lede: san(q(".page-lede")?.innerText ?? null),
  buttonLabel: buttonExact("Run on a few emails")?.innerText ?? null,
};
buttonExact("Run on a few emails").click();
await waitFor(() => byTest("pilot-report") || byTest("pilot-failure") || byTest("pilot-request-error"), 180000, "pilot report");
if (byTest("pilot-failure")) throw new Error("pilot failed: " + san(byTest("pilot-failure").innerText));
if (byTest("pilot-request-error")) throw new Error("pilot request failed: " + san(byTest("pilot-request-error").innerText));
out.pilot.report = san(byTest("pilot-report")?.innerText ?? null).slice(0, 1200);
out.pilot.technicalDetails = disclosureState(byTest("pilot-summary-details"));
out.pilot.summaryHeading = q("#pilot-summary-title")?.innerText ?? null;

// Step 2b: Check what's hidden -> run checks -> Review step 1 approval (model-free).
__ui.nav("Check what's hidden");
await waitTest("review-screen", 15000);
await waitTest("checkpoint-panel", 15000);
out.review = {
  h1: q("h1")?.innerText ?? null,
  lede: san(q(".page-lede")?.innerText ?? null),
  actionNoteBefore: q("#checkpoint-pass-title")?.innerText ?? null,
};
const runChecks = buttonExact("Run checks");
if (runChecks && !runChecks.disabled) {
  runChecks.click();
  await waitFor(
    () => {
      const b = buttonExact("Run checks");
      return b && !b.disabled && !b.innerText.includes("Running");
    },
    180000,
    "checks finished",
  );
}
await waitFor(
  () => {
    const btn = byTest("pass-checkpoint-button");
    return btn && !btn.disabled;
  },
  180000,
  "approve button enabled",
);
out.review.approveButton = byTest("pass-checkpoint-button")?.innerText ?? null;
byTest("pass-checkpoint-button").click();
await waitFor(
  () =>
    (byTest("pass-checkpoint-button")?.innerText ?? "").includes("Review step 1 passed") &&
    byTest("full-run-result"),
  240000,
  "full run complete",
);
out.review.passedNote = san(byTest("checkpoint-passed-note")?.innerText ?? null);
out.review.fullRun = san(byTest("full-run-result")?.innerText ?? null).slice(0, 900);

// Get started reflects real progress: first two steps done, Set up search is next.
__ui.nav("Get started");
await waitFor(() => byTest("get-started-screen"), 15000, "Get started after progress");
await settledChecklist();
out.afterProgress = {
  h1: q("h1")?.innerText ?? null,
  checklist: captureChecklist(),
};

// Writing screens: plain labels, model-free (no generate click).
__ui.nav("Write an email");
await waitTest("draft-screen", 15000);
out.writeEmail = {
  h1: q("h1")?.innerText ?? null,
  lede: san(q(".page-lede")?.innerText ?? null),
  text: san(byTest("draft-screen")?.innerText ?? null).slice(0, 1200),
  oldStageJargon: /Stage \d|Safe Zone|Private Zone|Draft Request|Voice Check|Fact Check/.test(
    byTest("draft-screen")?.innerText ?? "",
  ),
  persistencePathCopy: /drafts\/|feedback\/pending\.json/.test(
    byTest("draft-screen")?.innerText ?? "",
  ),
};
__ui.nav("Reply to an email");
await waitTest("reply-screen", 15000);
out.reply = {
  h1: q("h1")?.innerText ?? null,
  lede: san(q(".page-lede")?.innerText ?? null),
  text: san(byTest("reply-screen")?.innerText ?? null).slice(0, 900),
  oldStageJargon: /Stage \d|Safe Zone|Private Zone/.test(byTest("reply-screen")?.innerText ?? ""),
};

// Settings: technical facts hidden behind Show details, revealed on toggle.
__ui.nav("Settings");
await waitFor(() => byTest("free-model-details"), 15000, "Settings AI service");
out.settings = {
  eyebrow: q(".page-header .eyebrow")?.innerText ?? null,
  h1: q("h1")?.innerText ?? null,
  lede: san(q(".page-lede")?.innerText ?? null),
  cardMainText: san(q(".profile-card")?.innerText ?? null).slice(0, 900),
};
const freeDetails = byTest("free-model-details");
out.settings.details = disclosureState(freeDetails);
if (freeDetails && !freeDetails.open) {
  freeDetails.querySelector("summary").click();
  await waitFor(() => freeDetails.open === true, 5000, "free details open");
  out.settings.detailsOpenText = san(freeDetails.innerText).slice(0, 900);
}
out.settings.profilesHeading = q("#provider-profiles-title")?.innerText ?? null;
const serviceDetails = byTest("profile-opencode-free")?.querySelector("details");
out.settings.serviceDetails = disclosureState(serviceDetails);

// Advanced screens remain reachable and keep technical detail.
__ui.nav("AI instructions");
await waitTest("prompt-editor", 15000);
out.aiInstructions = {
  h1: q("h1")?.innerText ?? null,
  eyebrow: q(".page-header .eyebrow")?.innerText ?? null,
  editorEyebrow: q(".prompt-editor .eyebrow")?.innerText ?? null,
  text: san(byTest("prompt-editor")?.innerText ?? null).slice(0, 700),
};
__ui.nav("Troubleshooting");
await waitTest("diagnostics-screen", 15000);
out.troubleshooting = {
  h1: q("h1")?.innerText ?? null,
  eyebrow: q(".page-header .eyebrow")?.innerText ?? null,
  lede: san(q(".page-lede")?.innerText ?? null),
  hasBundleDetail: qa('[data-testid="bundle-ready"], [data-testid="bundle-loading"]').length > 0,
};

await sleep(250);
return out;
