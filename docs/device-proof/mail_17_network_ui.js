// Mail Source expansion device proof phase 17: IMAP/Graph UI states without
// live accounts. IMAP presets/custom form, masked password, local connection
// refusal to 127.0.0.1:9 (no live mail server), Graph client-ID validation,
// and the actual real Microsoft device-code endpoint result for a synthetic
// valid-format GUID. Never fabricates a sign-in success.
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

const out = { phase: "17-network-ui" };
const syntheticUiPassword = "SYNTHETIC-PROOF-IMAP-PASSWORD-NOT-REAL";
await gotoSourcesFresh();
const add = buttonByText("Add source");
if (!add) throw new Error("Add source missing");
add.click();
await waitFor(() => byTest("add-source"), 10000, "catalog");
await waitFor(() => qa("li.provider-card").length === 8, 10000, "provider cards");

// ---- IMAP UI states ----
clickButton("Add IMAP source");
await waitFor(() => q("#imap-preset") && byTest("imap-add-form"), 10000, "imap form");
const imap = {
  heading: san(q(".add-source-head h2")?.innerText ?? null),
  presetOptions: Array.from(q("#imap-preset").options).map((option) => ({
    value: option.value,
    label: option.textContent.trim(),
  })),
  presets: {},
  passwordInputType: q("#imap-password")?.getAttribute("type") ?? null,
  passwordAutoComplete: q("#imap-password")?.getAttribute("autocomplete") ?? null,
  tlsNote: san(text('[data-testid="imap-tls-note"]')),
};
for (const option of imap.presetOptions) {
  setSel("#imap-preset", option.value);
  await sleep(80);
  imap.presets[option.value] = {
    serverLine: san(text('[data-testid="imap-preset-server-line"]')),
    hostValue: q("#imap-host")?.value ?? null,
    hostDisabled: q("#imap-host")?.disabled ?? null,
    hostReadOnly: q("#imap-host")?.readOnly ?? null,
    portValue: q("#imap-port")?.value ?? null,
    portReadOnly: q("#imap-port")?.readOnly ?? null,
    securityValue: q("#imap-security")?.value ?? null,
    securityDisabled: q("#imap-security")?.disabled ?? null,
    instructionsText: san(
      q("#imap-preset")?.closest(".add-source")?.querySelector(".outlook-steps")?.innerText ??
        null,
    ),
  };
}
setSel("#imap-preset", "custom");
await sleep(80);
imap.custom = {
  hostEditable: !q("#imap-host").disabled && !q("#imap-host").readOnly,
  portEditable: !q("#imap-port").disabled && !q("#imap-port").readOnly,
  securityEditable: !q("#imap-security").disabled,
  serverLine: san(text('[data-testid="imap-preset-server-line"]')),
};
setSel("#imap-host", "127.0.0.1");
setSel("#imap-port", "9");
setSel("#imap-security", "tls");
setSel("#imap-username", "proof-imap-user@example.com");
setSel("#imap-password", syntheticUiPassword);
await sleep(80);
const secretInDomNow = () =>
  (document.body.innerText || "").includes(syntheticUiPassword) ||
  (document.documentElement.outerHTML || "").includes(syntheticUiPassword);
imap.secretMasking = {
  passwordType: q("#imap-password")?.type ?? null,
  valuePresentInInput: q("#imap-password")?.value === syntheticUiPassword,
  secretInBodyText: (document.body.innerText || "").includes(syntheticUiPassword),
  secretInHtml: (document.documentElement.outerHTML || "").includes(syntheticUiPassword),
};
out.imap = imap;
setSel("#source-label", "Synthetic IMAP local error (no live server)");
clickButton("Check Sent folders");
await waitFor(
  () => byTest("source-error") || byTest("preview-summary"),
  60000,
  "imap local error",
);
out.imapError = captureError();
out.imapPreviewAbsent = !byTest("preview-summary");
out.imapSecretAfterError = {
  stillOnlyMaskedInput: q("#imap-password")?.type === "password",
  secretInDom: secretInDomNow(),
  secretInErrorText: (byTest("source-error")?.innerText || "").includes(
    syntheticUiPassword,
  ),
  errorHasNoLocalPath:
    !(byTest("source-error")?.innerText || "").includes(P.root) &&
    !/[A-Za-z]:\\/.test(byTest("source-error")?.innerText || ""),
};
// Back to catalog from the IMAP form.
clickButton("Back");
await waitFor(() => qa("li.provider-card").length === 8, 10000, "catalog again");

// ---- Graph UI states ----
clickButton("Add Microsoft 365 / Outlook.com source");
await waitFor(() => q("#graph-client-id") && byTest("graph-add-form"), 10000, "graph form");
const graph = {
  heading: san(q(".add-source-head h2")?.innerText ?? null),
  instructionsText: san(text('[data-testid="graph-instructions"]')),
  clientIdInputType: q("#graph-client-id")?.getAttribute("type") ?? null,
  passwordInputCount: qa('input[type="password"]').length,
  signInButtonLabel: byTest("graph-sign-in-button")?.innerText.trim() ?? null,
};
setSel("#source-label", "Synthetic Graph no account");
setSel("#graph-client-id", "not-a-guid");
await waitFor(() => byTest("graph-client-id-error"), 5000, "client id validation");
graph.invalidClientId = {
  inlineError: san(text('[data-testid="graph-client-id-error"]')),
  ariaInvalid: q("#graph-client-id")?.getAttribute("aria-invalid") ?? null,
};
clickButton("Sign in with Microsoft");
await waitFor(() => byTest("source-error"), 10000, "local client id error");
graph.invalidClientId.signInError = captureError();
graph.invalidClientId.devicePanelAbsent = !byTest("graph-device-panel");
graph.clientIdErrorShownLocally =
  /Enter a valid Entra application client ID/i.test(
    graph.invalidClientId.signInError?.message ?? "",
  );

const fakeValidGuid = "11111111-2222-3333-4444-555555555555";
setSel("#graph-client-id", fakeValidGuid);
await waitFor(() => !byTest("graph-client-id-error"), 5000, "client id error cleared");
graph.validFormatClientId = {
  inlineErrorGone: !byTest("graph-client-id-error"),
  ariaInvalid: q("#graph-client-id")?.getAttribute("aria-invalid") ?? null,
  valueIsSyntheticGuid: q("#graph-client-id")?.value === fakeValidGuid,
};
byTest("graph-sign-in-button").click();
await waitFor(
  () => byTest("graph-device-panel") || byTest("source-error"),
  90000,
  "graph sign-in outcome",
);
const devicePanel = byTest("graph-device-panel");
if (devicePanel) {
  graph.signInAttempt = {
    outcome: "device_panel_reached",
    panelVisible: true,
    verificationUrlText: san(text('[data-testid="graph-verification-url"]')),
    userCodeVisible: Boolean(byTest("graph-user-code")),
    userCodeLength: byTest("graph-user-code")?.innerText.trim().length ?? 0,
    expiryNote: san(text('[data-testid="graph-expiry-note"]')),
    buttons: Array.from(devicePanel.querySelectorAll("button")).map((b) =>
      b.innerText.trim(),
    ),
    pollingStatus: san(text('[data-testid="graph-polling-status"]')),
  };
  // Cancel sign-in immediately; do not open the browser or record the code.
  const cancel = Array.from(devicePanel.querySelectorAll("button")).find(
    (b) => b.innerText.trim() === "Cancel sign-in",
  );
  if (cancel) {
    cancel.click();
    await waitFor(
      () => byTest("graph-cancel-status") || byTest("source-error") || !byTest("graph-device-panel"),
      15000,
      "graph cancel",
    );
  }
  graph.signInAttempt.afterCancel = {
    devicePanelStillVisible: Boolean(byTest("graph-device-panel")),
    cancelStatus: san(text('[data-testid="graph-cancel-status"]')),
    error: captureError(),
  };
} else {
  graph.signInAttempt = {
    outcome: "error",
    devicePanelVisible: false,
    error: captureError(),
    note: "Real Microsoft device-code endpoint result for the synthetic valid-format GUID; no sign-in success claimed.",
  };
}
out.graph = graph;
out.graphNoRawTokensInDom = !/eyJ[A-Za-z0-9_-]{20,}/.test(
  document.documentElement.outerHTML || "",
);
return out;
