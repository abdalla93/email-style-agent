// Mail Source expansion device proof phase 19: pre-seeded synthetic Network
// Source shows Credentials saved; Forget credentials removes the secret while
// the Source record and converted .eml stay in place. Credential Manager
// cleanup/verification runs outside this UI script.
const P = window.__proof;
if (!P) throw new Error("window.__proof is not initialized");
const { byTest, qa, text, waitFor, sleep } = __ui;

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
function captureError() {
  const alert = byTest("source-error");
  if (!alert) return null;
  return {
    code: alert.getAttribute("data-error-code"),
    title: alert.querySelector("h3")?.innerText ?? null,
    message: san(alert.querySelectorAll("p")[0]?.innerText ?? null),
    hint: san(alert.querySelector(".source-error-hint")?.innerText ?? null),
  };
}
async function gotoSourcesFresh() {
  __ui.nav("Settings");
  await sleep(120);
  __ui.nav("Mail sources");
  await waitFor(() => byTest("mail-sources"), 15000, "mail sources");
  await waitFor(() => !byTest("sources-loading"), 15000, "sources loaded");
}

const out = { phase: "19-credentials" };
await gotoSourcesFresh();
const seededId = "src_imap_0001";
out.sourceIdsBefore = qa('[data-testid^="source-src_"]').map((el) =>
  el.getAttribute("data-testid").replace(/^source-/, ""),
);
out.sourceCountBefore = out.sourceIdsBefore.length;
out.localSourceHasCredentialsField = Boolean(
  byTest("credentials-status-src_outlook_0001"),
);
const card = byTest("source-" + seededId);
if (!card) throw new Error("seeded synthetic Network Source card missing");
out.sourceCardBefore = san(card.innerText);
out.credentialsStatusBefore = text('[data-testid="credentials-status-' + seededId + '"]');
out.forgetButtonBefore = Boolean(byTest("forget-credentials-" + seededId));
out.importAgainButtonBefore = Boolean(byTest("import-again-" + seededId));
if (!out.forgetButtonBefore) throw new Error("Forget credentials button missing");
byTest("forget-credentials-" + seededId).click();
await waitFor(
  () =>
    (text('[data-testid="credentials-status-' + seededId + '"]') || "").includes(
      "Credentials not saved",
    ),
  15000,
  "credentials forgotten",
);
await sleep(120);
out.credentialsStatusAfter = text('[data-testid="credentials-status-' + seededId + '"]');
out.forgetButtonAfter = Boolean(byTest("forget-credentials-" + seededId));
out.importAgainButtonAfter = Boolean(byTest("import-again-" + seededId));
out.sourceCardAfter = san(byTest("source-" + seededId)?.innerText ?? null);
out.sourceIdsAfter = qa('[data-testid^="source-src_"]').map((el) =>
  el.getAttribute("data-testid").replace(/^source-/, ""),
);
out.sourceCountAfter = out.sourceIdsAfter.length;
out.recordKept =
  Boolean(byTest("source-" + seededId)) &&
  out.sourceIdsAfter.length === out.sourceIdsBefore.length &&
  out.sourceIdsAfter.includes(seededId);
out.convertedMailStillShown = /data\/private\/eml\/src_imap_0001/.test(
  out.sourceCardAfter ?? "",
);
out.errorAfter = captureError();
return out;
