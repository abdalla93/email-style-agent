// Mail Source expansion device proof phase 14: Thunderbird discovery in a
// proof-only APPDATA tree, Use this profile path fill, preview/confirm/import.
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

const out = { phase: "14-thunderbird" };
await gotoSourcesFresh();
const add = buttonByText("Add source");
if (!add) throw new Error("Add source missing");
add.click();
await waitFor(() => byTest("add-source"), 10000, "catalog");
await waitFor(() => qa("li.provider-card").length === 8, 10000, "provider cards");
clickButton("Add Thunderbird source");
await waitFor(() => q("#thunderbird-path"), 10000, "thunderbird form");
await waitFor(
  () =>
    byTest("thunderbird-profile-0") ||
    byTest("thunderbird-no-profiles") ||
    byTest("thunderbird-discovery-error") ||
    byTest("thunderbird-discovery-problem"),
  15000,
  "thunderbird discovery",
);
out.form = {
  eyebrow: san(q(".add-source-head .eyebrow")?.innerText ?? null),
  heading: san(q(".add-source-head h2")?.innerText ?? null),
  instructions: san(q(".outlook-steps")?.innerText ?? null),
  controlTag: q("#thunderbird-path")?.tagName ?? null,
  controlEditable: !q("#thunderbird-path")?.disabled && !q("#thunderbird-path")?.readOnly,
  pickerButtons: qa("button")
    .map((b) => b.innerText.trim())
    .filter((item) => item.startsWith("Choose ")),
  pathHint: san(
    q("#thunderbird-path")?.closest(".setup-field")?.querySelector(".setup-hint")?.innerText ??
      null,
  ),
};
out.discovery = {
  discoveryCardPresent: Boolean(byTest("thunderbird-discovery")),
  profileCount: qa('[data-testid^="thunderbird-profile-"]').length,
  profiles: qa('[data-testid^="thunderbird-profile-"]').map((el) => ({
    testid: el.getAttribute("data-testid"),
    text: san(el.innerText),
  })),
  problem: san(text('[data-testid="thunderbird-discovery-problem"]')),
  error: san(text('[data-testid="thunderbird-discovery-error"]')),
  noProfiles: san(text('[data-testid="thunderbird-no-profiles"]')),
};
const firstProfile = byTest("thunderbird-profile-0");
if (!firstProfile) throw new Error("synthetic Thunderbird profile was not discovered");
const useButton = Array.from(firstProfile.querySelectorAll("button")).find(
  (b) => b.innerText.trim() === "Use this profile",
);
if (!useButton) throw new Error("Use this profile button missing");
useButton.click();
await sleep(100);
const expectedProfilePath = [P.appdata, "Thunderbird", "Profiles", "proof.default"].join("\\");
out.pathFilledByDiscovery = q("#thunderbird-path")?.value === expectedProfilePath;
out.pathValueLabel = san(q("#thunderbird-path")?.value ?? null);
setSel("#source-label", "Synthetic Thunderbird profile");
await sleep(80);
clickButton("Inspect Thunderbird mail");
await waitFor(
  () => byTest("preview-summary") || byTest("source-error"),
  60000,
  "thunderbird preview",
);
out.previewError = captureError();
if (!out.previewError) {
  out.preview = {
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
    "thunderbird import result",
  );
  out.gating = { before, after };
  const card = byTest("import-result");
  const codes = card
    ? Array.from(card.querySelectorAll("code")).map((el) => san(el.innerText.trim()))
    : [];
  out.result = {
    imported: text('[data-testid="result-imported"]'),
    skipped: text('[data-testid="result-skipped"]'),
    dropped: text('[data-testid="result-dropped"]'),
    skipReasons: san(text('[data-testid="skip-reasons"]')),
    dropReasons: san(text('[data-testid="drop-reasons"]')),
    text: san(card?.innerText ?? null),
    codes,
    sourceId: codes.find((code) => /^src_/.test(code)) ?? null,
    error: captureError(),
    originalNotePresent: /original Thunderbird profile was not modified/i.test(
      card?.innerText ?? "",
    ),
  };
  out.sourceId = out.result.sourceId;
  clickButton("Done");
  await waitFor(() => byTest("mail-sources") && !byTest("add-source"), 10000, "sources");
  await waitFor(() => !byTest("sources-loading"), 10000, "sources loaded");
  out.sourceCardAfter = san(byTest("source-" + out.sourceId)?.innerText ?? null);
  out.sourceIdsAfter = qa('[data-testid^="source-src_"]').map((el) =>
    el.getAttribute("data-testid").replace(/^source-/, ""),
  );
}
out.profileDecoyNotInDom = !(
  (document.body.innerText || "").includes("SYNTHETIC-PROFILE-DECOY-NOT-REAL") ||
  (document.body.innerText || "").includes("SYNTHETIC-KEY4-DECOY-NOT-REAL")
);
return out;
