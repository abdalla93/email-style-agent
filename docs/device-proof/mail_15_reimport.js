// Mail Source expansion device proof phase 15: Import again atomic replacement
// on Gmail (fresh .tgz archive) and MBOX (fresh folder), preserving source_id
// and keeping one Source record per re-imported source.
const P = window.__proof;
if (!P) throw new Error("window.__proof is not initialized");
const { byTest, q, qa, text, setSel, waitFor, sleep } = __ui;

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
const fx = (...parts) => [P.fixtures, ...parts].join("\\");
function buttonByText(label) {
  return qa("button").find((b) => b.innerText.trim() === label);
}
function clickButton(label) {
  const button = buttonByText(label);
  if (!button) throw new Error("missing button " + label);
  if (button.disabled) throw new Error("button disabled " + label);
  button.click();
}
function captureError() {
  const alert = byTest("source-error");
  if (!alert) return null;
  return {
    code: alert.getAttribute("data-error-code"),
    title: san(alert.querySelector("h3")?.innerText ?? null),
    message: san(alert.querySelectorAll("p")[0]?.innerText ?? null),
    hint: san(alert.querySelector(".source-error-hint")?.innerText ?? null),
    text: san(alert.innerText),
  };
}
async function gotoSourcesFresh() {
  __ui.nav("Settings");
  await sleep(120);
  __ui.nav("Mail sources");
  await waitFor(() => byTest("mail-sources"), 15000, "mail sources");
  await waitFor(() => !byTest("sources-loading"), 15000, "sources loaded");
}
function sourceIds() {
  return qa('[data-testid^="source-src_"]').map((el) =>
    el.getAttribute("data-testid").replace(/^source-/, ""),
  );
}
async function finishImport(sourceId) {
  const card = byTest("import-result");
  const codes = card
    ? Array.from(card.querySelectorAll("code")).map((el) => san(el.innerText.trim()))
    : [];
  const result = {
    imported: text('[data-testid="result-imported"]'),
    skipped: text('[data-testid="result-skipped"]'),
    dropped: text('[data-testid="result-dropped"]'),
    skipReasons: san(text('[data-testid="skip-reasons"]')),
    dropReasons: san(text('[data-testid="drop-reasons"]')),
    text: san(card?.innerText ?? null),
    codes,
    sourceId: codes.find((code) => /^src_/.test(code)) ?? null,
    error: captureError(),
  };
  clickButton("Done");
  await waitFor(() => byTest("mail-sources") && !byTest("add-source"), 10000, "sources");
  await waitFor(() => !byTest("sources-loading"), 10000, "sources loaded");
  return { result, cardAfter: san(byTest("source-" + sourceId)?.innerText ?? null) };
}

const out = { phase: "15-reimport" };

// Gmail source 1: Import again with gmail_refresh.tgz.
await gotoSourcesFresh();
out.sourceIdsBefore = sourceIds();
out.gmailCardBefore = san(byTest("source-src_gmail_0001")?.innerText ?? null);
byTest("import-again-src_gmail_0001").click();
await waitFor(() => q("#gmail-paths") && byTest("add-source"), 10000, "gmail reimport form");
await waitFor(
  () => /Existing source id/i.test(byTest("add-source")?.innerText ?? ""),
  5000,
  "existing source hint",
);
const gmailPrefilledLabel = q("#source-label")?.value ?? null;
const gmailReimportForm = {
  heading: san(q(".add-source-head h2")?.innerText ?? null),
  existingSourceHint: san(
    Array.from(byTest("add-source").querySelectorAll(".setup-hint"))
      .map((el) => el.innerText)
      .find((line) => /Existing source id/.test(line)) ?? null,
  ),
  prefilledLabel: gmailPrefilledLabel,
  intro: san(byTest("add-source")?.querySelector(".add-source-head")?.innerText ?? null),
};
setSel("#gmail-paths", fx("gmail_refresh.tgz"));
await sleep(80);
clickButton("Inspect Takeout export");
await waitFor(
  () => byTest("preview-summary") || byTest("source-error"),
  60000,
  "gmail reimport preview",
);
const gmailPreviewError = captureError();
let gmailOut = { form: gmailReimportForm, previewError: gmailPreviewError };
if (!gmailPreviewError) {
  gmailOut.preview = {
    summary: san(text('[data-testid="preview-summary"]')),
    folderRows: qa('[data-testid^="folder-row-"]').map((el) => ({
      testid: el.getAttribute("data-testid"),
      text: san(el.innerText),
    })),
    confirmCheckedBefore: q('.confirm-check input[type="checkbox"]')?.checked ?? null,
    importDisabledBeforeConfirm:
      buttonByText("Confirm and import")?.disabled ?? null,
  };
  const confirm = () => q('.confirm-check input[type="checkbox"]');
  const before = {
    confirmChecked: confirm()?.checked ?? null,
    importButtonDisabled: buttonByText("Confirm and import")?.disabled ?? null,
  };
  if (confirm() && !confirm().checked) confirm().click();
  await waitFor(
    () => {
      const button = buttonByText("Confirm and import");
      return button && !button.disabled;
    },
    5000,
    "confirm enabled",
  );
  const after = {
    confirmChecked: confirm()?.checked ?? null,
    importButtonDisabled: buttonByText("Confirm and import")?.disabled ?? null,
  };
  buttonByText("Confirm and import").click();
  await waitFor(
    () => byTest("import-result") || byTest("source-error"),
    120000,
    "gmail reimport result",
  );
  gmailOut.gating = { before, after };
  const done = await finishImport("src_gmail_0001");
  gmailOut.result = done.result;
  gmailOut.sourceCardAfter = done.cardAfter;
  gmailOut.sourceIdPreserved = done.result.sourceId === "src_gmail_0001";
  gmailOut.sourceIdsAfter = sourceIds();
  gmailOut.sourceCountBefore = out.sourceIdsBefore.length;
  gmailOut.sourceCountAfter = gmailOut.sourceIdsAfter.length;
  gmailOut.noDuplicateSource =
    gmailOut.sourceIdsAfter.filter((id) => id === "src_gmail_0001").length === 1 &&
    gmailOut.sourceIdsAfter.length === out.sourceIdsBefore.length;
}
out.gmail = gmailOut;

// MBOX source 1: Import again with the fresh mbox_refresh folder.
await gotoSourcesFresh();
out.mboxCardBefore = san(byTest("source-src_mbox_0001")?.innerText ?? null);
out.sourceIdsBeforeMbox = sourceIds();
byTest("import-again-src_mbox_0001").click();
await waitFor(() => q("#mbox-paths") && byTest("add-source"), 10000, "mbox reimport form");
await waitFor(
  () => /Existing source id/i.test(byTest("add-source")?.innerText ?? ""),
  5000,
  "existing source hint",
);
const mboxPrefilledLabel = q("#source-label")?.value ?? null;
const mboxReimportForm = {
  heading: san(q(".add-source-head h2")?.innerText ?? null),
  existingSourceHint: san(
    Array.from(byTest("add-source").querySelectorAll(".setup-hint"))
      .map((el) => el.innerText)
      .find((line) => /Existing source id/.test(line)) ?? null,
  ),
  prefilledLabel: mboxPrefilledLabel,
  intro: san(byTest("add-source")?.querySelector(".add-source-head")?.innerText ?? null),
};
setSel("#mbox-paths", fx("mbox_refresh"));
await sleep(80);
clickButton("Inspect MBOX files");
await waitFor(
  () => byTest("preview-summary") || byTest("source-error"),
  60000,
  "mbox reimport preview",
);
const mboxPreviewError = captureError();
let mboxOut = { form: mboxReimportForm, previewError: mboxPreviewError };
if (!mboxPreviewError) {
  mboxOut.preview = {
    summary: san(text('[data-testid="preview-summary"]')),
    folderRows: qa('[data-testid^="folder-row-"]').map((el) => ({
      testid: el.getAttribute("data-testid"),
      text: san(el.innerText),
    })),
    otherFolders: qa('[data-testid^="other-folder-"]').map((el) => ({
      testid: el.getAttribute("data-testid"),
      text: san(el.innerText),
    })),
    confirmCheckedBefore: q('.confirm-check input[type="checkbox"]')?.checked ?? null,
    importDisabledBeforeConfirm:
      buttonByText("Confirm and import")?.disabled ?? null,
  };
  const confirm = () => q('.confirm-check input[type="checkbox"]');
  const before = {
    confirmChecked: confirm()?.checked ?? null,
    importButtonDisabled: buttonByText("Confirm and import")?.disabled ?? null,
  };
  if (confirm() && !confirm().checked) confirm().click();
  await waitFor(
    () => {
      const button = buttonByText("Confirm and import");
      return button && !button.disabled;
    },
    5000,
    "confirm enabled",
  );
  const after = {
    confirmChecked: confirm()?.checked ?? null,
    importButtonDisabled: buttonByText("Confirm and import")?.disabled ?? null,
  };
  buttonByText("Confirm and import").click();
  await waitFor(
    () => byTest("import-result") || byTest("source-error"),
    120000,
    "mbox reimport result",
  );
  mboxOut.gating = { before, after };
  const done = await finishImport("src_mbox_0001");
  mboxOut.result = done.result;
  mboxOut.sourceCardAfter = done.cardAfter;
  mboxOut.sourceIdPreserved = done.result.sourceId === "src_mbox_0001";
  mboxOut.sourceIdsAfter = sourceIds();
  mboxOut.sourceCountBefore = out.sourceIdsBeforeMbox.length;
  mboxOut.sourceCountAfter = mboxOut.sourceIdsAfter.length;
  mboxOut.noDuplicateSource =
    mboxOut.sourceIdsAfter.filter((id) => id === "src_mbox_0001").length === 1 &&
    mboxOut.sourceIdsAfter.length === out.sourceIdsBeforeMbox.length;
}
out.mbox = mboxOut;
return out;
