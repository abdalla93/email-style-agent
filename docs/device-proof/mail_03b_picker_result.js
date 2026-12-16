// Mail Source expansion device proof phase 03b: verify the native file dialog
// selection filled the editable path field and drove a real preview (discarded
// without importing).
const P = window.__proof;
if (!P) throw new Error("window.__proof is not initialized");
const { byTest, q, qa, text, waitFor, sleep } = __ui;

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
function captureError() {
  const alert = byTest("source-error");
  if (!alert) return null;
  return {
    code: alert.getAttribute("data-error-code"),
    title: san(alert.querySelector("h3")?.innerText ?? null),
    message: san(alert.querySelectorAll("p")[0]?.innerText ?? null),
    hint: san(alert.querySelector(".source-error-hint")?.innerText ?? null),
  };
}

const expected = P.fixtures + "\\synthetic_sent.pst";
await waitFor(
  () => q("#pst-path") && q("#pst-path").value.length > 0,
  15000,
  "native dialog path selection",
);
const capturedPath = q("#pst-path").value;
const out = {
  phase: "03b-picker-result",
  pickerControlId: "pst-path",
  capturedPathLabel: san(capturedPath),
  capturedPathMatchesFixture: capturedPath === expected,
  pathFieldEditable: !q("#pst-path").disabled && !q("#pst-path").readOnly,
  pathFieldRetainedAfterPick: capturedPath === expected,
};
const inspect = buttonByText("Inspect PST");
if (!inspect) throw new Error("Inspect PST button missing");
inspect.click();
await waitFor(
  () => byTest("preview-summary") || byTest("source-error"),
  60000,
  "preview from native picker path",
);
out.previewError = captureError();
if (!out.previewError) {
  out.previewSummary = san(text('[data-testid="preview-summary"]'));
  out.folderRows = qa('[data-testid^="folder-row-"]').map((el) => ({
    testid: el.getAttribute("data-testid"),
    text: san(el.innerText),
  }));
  out.previewDrivenByPickerPath = true;
}
// Discard the preview form without importing or creating a Source.
__ui.nav("Settings");
await sleep(120);
__ui.nav("Mail sources");
await waitFor(() => byTest("mail-sources"), 15000, "mail sources");
await waitFor(() => !byTest("sources-loading"), 15000, "sources loaded");
out.discardedWithoutImport = !byTest("add-source");
return out;
