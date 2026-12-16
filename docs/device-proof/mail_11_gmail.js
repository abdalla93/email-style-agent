// Mail Source expansion device proof phase 11: Gmail / Google Workspace
// Takeout flows using a synthetic split .zip archive and split multi-file input.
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
async function openProvider(actionLabel) {
  await gotoSourcesFresh();
  const add = buttonByText("Add source");
  if (!add) throw new Error("Add source missing");
  add.click();
  await waitFor(() => byTest("add-source"), 10000, "catalog");
  await waitFor(() => qa("li.provider-card").length === 8, 10000, "provider cards");
  clickButton(actionLabel);
  await waitFor(
    () => byTest("add-source") && qa("li.provider-card").length === 0,
    10000,
    "gmail form",
  );
}
function capturePreview() {
  return {
    heading: san(q(".add-source-head h2")?.innerText ?? null),
    summary: san(text('[data-testid="preview-summary"]')),
    folderRows: qa('[data-testid^="folder-row-"]').map((el) => ({
      testid: el.getAttribute("data-testid"),
      text: san(el.innerText),
      checked: Boolean(el.querySelector('input[type="checkbox"]')?.checked),
    })),
    otherFolders: qa('[data-testid^="other-folder-"]').map((el) => ({
      testid: el.getAttribute("data-testid"),
      text: san(el.innerText),
    })),
    confirmCheckedBefore: q('.confirm-check input[type="checkbox"]')?.checked ?? null,
    importDisabledBeforeConfirm:
      buttonByText("Confirm and import")?.disabled ?? null,
  };
}
async function confirmAndImport() {
  const confirm = () => q('.confirm-check input[type="checkbox"]');
  const before = {
    confirmChecked: confirm()?.checked ?? null,
    importButtonDisabled: buttonByText("Confirm and import")?.disabled ?? null,
    candidateChecks: qa('.preview-folder input[type="checkbox"]').map((cb) => cb.checked),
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
    "import result",
  );
  return { before, after };
}
function captureResult() {
  const card = byTest("import-result");
  const codes = card
    ? Array.from(card.querySelectorAll("code")).map((el) => san(el.innerText.trim()))
    : [];
  return {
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
}

async function runGmailAdd({ label, paths, inputLabel }) {
  await openProvider("Add Gmail / Google Workspace source");
  await waitFor(() => q("#gmail-paths"), 10000, "gmail form");
  const entry = {
    label,
    input: inputLabel,
    form: {
      eyebrow: san(q(".add-source-head .eyebrow")?.innerText ?? null),
      heading: san(q(".add-source-head h2")?.innerText ?? null),
      instructionsTitle: san(q(".outlook-steps h3")?.innerText ?? null),
      instructions: san(q(".outlook-steps")?.innerText ?? null),
      controlTag: q("#gmail-paths")?.tagName ?? null,
      controlEditable: !q("#gmail-paths")?.disabled && !q("#gmail-paths")?.readOnly,
      pickerButtons: qa("button")
        .map((b) => b.innerText.trim())
        .filter((item) => item.startsWith("Choose ")),
      pathHint: san(
        q("#gmail-paths")?.closest(".setup-field")?.querySelector(".setup-hint")?.innerText ??
          null,
      ),
    },
  };
  setSel("#source-label", label);
  setSel("#gmail-paths", paths.join("\n"));
  await sleep(80);
  entry.inputAccepted = q("#gmail-paths")?.value === paths.join("\n");
  clickButton("Inspect Takeout export");
  await waitFor(
    () => byTest("preview-summary") || byTest("source-error"),
    60000,
    "gmail preview",
  );
  entry.previewError = captureError();
  if (entry.previewError) return entry;
  entry.preview = capturePreview();
  entry.gating = await confirmAndImport();
  entry.result = captureResult();
  entry.sourceId = entry.result.sourceId;
  clickButton("Done");
  await waitFor(() => byTest("mail-sources") && !byTest("add-source"), 10000, "sources");
  await waitFor(() => !byTest("sources-loading"), 10000, "sources loaded");
  entry.sourceIdsAfter = qa('[data-testid^="source-src_"]').map((el) =>
    el.getAttribute("data-testid").replace(/^source-/, ""),
  );
  entry.sourceCardAfter = san(byTest("source-" + entry.sourceId)?.innerText ?? null);
  return entry;
}

const out = { phase: "11-gmail" };
out.archive = await runGmailAdd({
  label: "Synthetic Gmail Takeout archive",
  paths: [fx("gmail_split.zip")],
  inputLabel: "gmail_split.zip",
});
out.splitFiles = await runGmailAdd({
  label: "Synthetic Gmail Takeout split files",
  paths: [
    fx("gmail_takeout", "Sent.mbox"),
    fx("gmail_takeout", "AllMail.mbox"),
  ],
  inputLabel: "gmail_takeout/Sent.mbox + AllMail.mbox",
});
out.sourceCountAfterAdds = qa('[data-testid^="source-src_"]').length;
return out;
