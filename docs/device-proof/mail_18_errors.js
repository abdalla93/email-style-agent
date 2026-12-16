// Mail Source expansion device proof phase 18: safe error states (empty
// export, wrong format, invalid archive, no Sent candidates, empty EML folder)
// with titles/messages/hints and no local path or raw mail leaks in alerts.
const P = window.__proof;
if (!P) throw new Error("window.__proof is not initialized");
const { byTest, q, qa, setSel, waitFor, sleep } = __ui;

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

await gotoSourcesFresh();
const add = buttonByText("Add source");
if (!add) throw new Error("Add source missing");
add.click();
await waitFor(() => byTest("add-source"), 10000, "catalog");
await waitFor(() => qa("li.provider-card").length === 8, 10000, "provider cards");

const cases = [
  {
    key: "gmail_empty_export",
    actionLabel: "Add Gmail / Google Workspace source",
    fieldId: "gmail-paths",
    valueLabel: "errors/empty.mbox",
    value: fx("errors", "empty.mbox"),
    submitLabel: "Inspect Takeout export",
  },
  {
    key: "gmail_wrong_format",
    actionLabel: "Add Gmail / Google Workspace source",
    fieldId: "gmail-paths",
    valueLabel: "errors/not_mbox.mbox",
    value: fx("errors", "not_mbox.mbox"),
    submitLabel: "Inspect Takeout export",
  },
  {
    key: "gmail_invalid_archive",
    actionLabel: "Add Gmail / Google Workspace source",
    fieldId: "gmail-paths",
    valueLabel: "errors/corrupt.zip",
    value: fx("errors", "corrupt.zip"),
    submitLabel: "Inspect Takeout export",
  },
  {
    key: "gmail_no_sent_candidates",
    actionLabel: "Add Gmail / Google Workspace source",
    fieldId: "gmail-paths",
    valueLabel: "errors/InboxOnly.mbox",
    value: fx("errors", "InboxOnly.mbox"),
    submitLabel: "Inspect Takeout export",
  },
  {
    key: "eml_empty_folder",
    actionLabel: "Add EML files source",
    fieldId: "eml-path",
    valueLabel: "errors/empty_eml_folder/",
    value: fx("errors", "empty_eml_folder"),
    submitLabel: "Inspect EML files",
  },
  {
    key: "eml_invalid_archive",
    actionLabel: "Add EML files source",
    fieldId: "eml-path",
    valueLabel: "errors/corrupt_eml.zip",
    value: fx("errors", "corrupt_eml.zip"),
    submitLabel: "Inspect EML files",
  },
  {
    key: "mbox_wrong_format",
    actionLabel: "Add MBOX file source",
    fieldId: "mbox-paths",
    valueLabel: "errors/not_mbox.mbox",
    value: fx("errors", "not_mbox.mbox"),
    submitLabel: "Inspect MBOX files",
  },
];

const out = { phase: "18-errors", cases: [] };
for (const item of cases) {
  clickButton(item.actionLabel);
  await waitFor(() => q("#" + item.fieldId), 10000, "form " + item.key);
  setSel("#source-label", "Synthetic error " + item.key);
  setSel("#" + item.fieldId, item.value);
  await sleep(80);
  clickButton(item.submitLabel);
  await waitFor(
    () => byTest("source-error") || byTest("preview-summary"),
    60000,
    "error preview " + item.key,
  );
  const alert = byTest("source-error");
  const rawText = alert?.innerText ?? "";
  const entry = {
    key: item.key,
    inputLabel: item.valueLabel,
    error: captureError(),
    previewAbsent: !byTest("preview-summary"),
    hasTitleMessageHint:
      Boolean(alert?.querySelector("h3")?.innerText.trim()) &&
      Boolean(alert?.querySelectorAll("p")[0]?.innerText.trim()) &&
      Boolean(alert?.querySelector(".source-error-hint")?.innerText.trim()),
    noLocalPathInError:
      Boolean(alert) &&
      !rawText.includes(P.root) &&
      !rawText.includes(P.fixtures) &&
      !/[A-Za-z]:\\/.test(rawText),
    noRawMailInError:
      Boolean(alert) &&
      !/Synthetic Gmail|Synthetic proof|mira@example|friend@example/i.test(rawText),
  };
  out.cases.push(entry);
  clickButton("Back");
  await waitFor(() => qa("li.provider-card").length === 8, 10000, "catalog after " + item.key);
}
clickButton("Back to sources");
await waitFor(() => byTest("mail-sources") && !byTest("add-source"), 10000, "sources");
out.sourceCountAtEnd = qa('[data-testid^="source-src_"]').length;
out.sourceIdsAtEnd = qa('[data-testid^="source-src_"]').map((el) =>
  el.getAttribute("data-testid").replace(/^source-/, ""),
);
return out;
