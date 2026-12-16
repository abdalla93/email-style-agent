// Mail Source expansion device proof phase 16: failed Import again preview
// with a missing MBOX path must leave the previous Source record and files
// untouched (artifact snapshot comparison runs outside this UI script).
const P = window.__proof;
if (!P) throw new Error("window.__proof is not initialized");
const { byTest, q, qa, setSel, text, waitFor, sleep } = __ui;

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

const out = { phase: "16-reimport-failure" };
await gotoSourcesFresh();
out.sourceIdsBefore = qa('[data-testid^="source-src_"]').map((el) =>
  el.getAttribute("data-testid").replace(/^source-/, ""),
);
out.mboxCardBefore = san(byTest("source-src_mbox_0001")?.innerText ?? null);
byTest("import-again-src_mbox_0001").click();
await waitFor(() => q("#mbox-paths") && byTest("add-source"), 10000, "mbox reimport form");
await waitFor(
  () => /Existing source id/i.test(byTest("add-source")?.innerText ?? ""),
  5000,
  "existing source hint",
);
out.formHeading = san(q(".add-source-head h2")?.innerText ?? null);
setSel("#mbox-paths", fx("errors", "missing.mbox"));
await sleep(80);
clickButton("Inspect MBOX files");
await waitFor(
  () => byTest("source-error") || byTest("preview-summary"),
  60000,
  "missing reimport preview",
);
const alert = byTest("source-error");
out.error = captureError();
out.rawErrorText = alert?.innerText ?? "";
out.previewAbsentOnError = !byTest("preview-summary");
out.errorHasNoLocalPath =
  Boolean(alert) &&
  !(alert.innerText || "").includes(P.root) &&
  !/[A-Za-z]:\\/.test(alert.innerText || "");
out.errorHasNoRawMail =
  Boolean(alert) &&
  !/Synthetic Gmail|Synthetic refreshed|mira@example|friend@example/i.test(
    alert.innerText || "",
  );
delete out.rawErrorText;
clickButton("Back");
await waitFor(() => byTest("mail-sources") && !byTest("add-source"), 10000, "sources after back");
await waitFor(() => !byTest("sources-loading"), 10000, "sources loaded");
out.sourceIdsAfter = qa('[data-testid^="source-src_"]').map((el) =>
  el.getAttribute("data-testid").replace(/^source-/, ""),
);
out.mboxCardAfter = san(byTest("source-src_mbox_0001")?.innerText ?? null);
out.sourceCountUnchanged =
  out.sourceIdsBefore.length === out.sourceIdsAfter.length &&
  JSON.stringify(out.sourceIdsBefore) === JSON.stringify(out.sourceIdsAfter);
out.errorClearedAfterClose = !byTest("source-error");
return out;
