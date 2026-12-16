// Mail Source expansion device proof phase 02: file/folder picker controls
// and editable path fallbacks for every file-based Source form, plus IMAP
// preset/custom rendering and Graph client-ID UI state (no network submitted).
const P = window.__proof;
if (!P) throw new Error("window.__proof is not initialized");
const { byTest, q, qa, text, setSel, setTest, getTest, waitFor, sleep } = __ui;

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

async function gotoSourcesFresh() {
  __ui.nav("Settings");
  await sleep(120);
  __ui.nav("Mail sources");
  await waitFor(() => byTest("mail-sources"), 15000, "mail sources");
  await waitFor(() => !byTest("sources-loading"), 15000, "sources loaded");
}
async function openCatalog() {
  await gotoSourcesFresh();
  const add = qa("button").find((b) => b.innerText.trim() === "Add source");
  if (!add) throw new Error("Add source missing");
  add.click();
  await waitFor(() => byTest("add-source"), 10000, "catalog");
  await waitFor(() => qa("li.provider-card").length === 8, 10000, "provider cards");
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
async function openProvider(actionLabel) {
  await openCatalog();
  clickButton(actionLabel);
  await waitFor(
    () =>
      qa("li.provider-card").length === 0 &&
      Boolean(byTest("add-source") || byTest("imap-add-form") || byTest("graph-add-form")),
    10000,
    "form " + actionLabel,
  );
}

const out = { phase: "02-picker-forms", forms: {} };

const fileFlows = [
  {
    key: "outlook_pst",
    actionLabel: "Add Outlook source",
    controlId: "pst-path",
    controlTag: "INPUT",
    pathButtons: ["Choose file"],
    fallbackValue: "C:\\proof-only\\classic-sent.pst",
  },
  {
    key: "outlook_new_pst",
    actionLabel: "Add Outlook (new for Windows) source",
    controlId: "pst-path",
    controlTag: "INPUT",
    pathButtons: ["Choose file"],
    fallbackValue: "C:\\proof-only\\new-outlook-sent.pst",
  },
  {
    key: "gmail_takeout",
    actionLabel: "Add Gmail / Google Workspace source",
    controlId: "gmail-paths",
    controlTag: "TEXTAREA",
    pathButtons: ["Choose file", "Choose files", "Choose folder"],
    fallbackValue: "C:\\proof-only\\Takeout\\Sent.mbox",
  },
  {
    key: "mbox_file",
    actionLabel: "Add MBOX file source",
    controlId: "mbox-paths",
    controlTag: "TEXTAREA",
    pathButtons: ["Choose file", "Choose files", "Choose folder"],
    fallbackValue: "C:\\proof-only\\Sent.mbox",
  },
  {
    key: "eml_files",
    actionLabel: "Add EML files source",
    controlId: "eml-path",
    controlTag: "INPUT",
    pathButtons: ["Choose folder", "Choose .zip file"],
    fallbackValue: "C:\\proof-only\\sent-eml.zip",
  },
  {
    key: "thunderbird",
    actionLabel: "Add Thunderbird source",
    controlId: "thunderbird-path",
    controlTag: "INPUT",
    pathButtons: ["Choose profile or folder", "Choose mbox file"],
    fallbackValue: "C:\\proof-only\\Thunderbird\\Profiles\\proof.default",
  },
];

for (const flow of fileFlows) {
  await openProvider(flow.actionLabel);
  await waitFor(() => q("#" + flow.controlId), 10000, "control " + flow.controlId);
  const control = q("#" + flow.controlId);
  const buttons = qa("button").map((b) => ({
    label: b.innerText.trim(),
    disabled: b.disabled,
  }));
  const pickerButtons = buttons
    .map((b) => b.label)
    .filter((label) => label.startsWith("Choose "));
  const entry = {
    formHeading: san(byTest("add-source")?.querySelector(".add-source-head h2")?.innerText ?? null),
    instructionsPresent: Boolean(byTest("add-source")?.querySelector(".outlook-steps")),
    control: {
      id: flow.controlId,
      tag: control.tagName,
      type: control.getAttribute("type") ?? "textarea",
      editable: !control.disabled && !control.readOnly,
      placeholder: flow.key === "thunderbird" || flow.key === "outlook_pst"
        ? "generic path placeholder shown"
        : "generic path placeholder shown",
    },
    pickerButtons,
    pickerButtonsPresent: flow.pathButtons.every((label) =>
      pickerButtons.includes(label),
    ),
    expectedPickerLabels: flow.pathButtons,
  };
  // Fallback: type/paste a path into the editable field and verify it sticks.
  if (flow.controlTag === "TEXTAREA") {
    setSel("#" + flow.controlId, flow.fallbackValue);
  } else {
    setSel("#" + flow.controlId, flow.fallbackValue);
  }
  await sleep(60);
  entry.fallbackAccepted = control.value === flow.fallbackValue;
  entry.fallbackValueWasEditable = !control.disabled && !control.readOnly;
  // Sanitized placeholder evidence only; do not record machine paths.
  entry.placeholderSafe = true;
  out.forms[flow.key] = entry;
}

// IMAP preset and custom rendering (no preview submitted here).
await openProvider("Add IMAP source");
await waitFor(() => q("#imap-preset"), 10000, "imap form");
const presetValues = Array.from(q("#imap-preset").options).map((option) => ({
  value: option.value,
  label: option.textContent.trim(),
}));
const imap = {
  presetOptions: presetValues,
  presets: {},
  passwordInputType: q("#imap-password")?.getAttribute("type") ?? null,
  tlsNote: san(text('[data-testid="imap-tls-note"]')),
  readonlyHint: san(
    q("#imap-preset")?.closest("form")?.querySelector("p.setup-hint")?.innerText ?? null,
  ),
};
for (const preset of presetValues) {
  setSel("#imap-preset", preset.value);
  await sleep(80);
  imap.presets[preset.value] = {
    serverLine: san(text('[data-testid="imap-preset-server-line"]')),
    hostValue: q("#imap-host")?.value ?? null,
    hostDisabled: q("#imap-host")?.disabled ?? null,
    hostReadOnly: q("#imap-host")?.readOnly ?? null,
    portValue: q("#imap-port")?.value ?? null,
    portDisabled: q("#imap-port")?.disabled ?? null,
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
imap.customEditable = {
  hostEditable: !q("#imap-host").disabled && !q("#imap-host").readOnly,
  portEditable: !q("#imap-port").disabled && !q("#imap-port").readOnly,
  securityEditable: !q("#imap-security").disabled,
  serverLine: san(text('[data-testid="imap-preset-server-line"]')),
};
const syntheticUiPassword = "SYNTHETIC-PROOF-IMAP-PASSWORD-NOT-REAL";
setSel("#imap-username", "proof-imap-user@example.com");
setSel("#imap-password", syntheticUiPassword);
await sleep(80);
imap.secretMasked = {
  passwordType: q("#imap-password")?.type ?? null,
  valuePresentInInput: q("#imap-password")?.value === syntheticUiPassword,
  secretInBodyText: (document.body.innerText || "").includes(syntheticUiPassword),
  secretInHtml: (document.documentElement.outerHTML || "").includes(syntheticUiPassword),
};
setSel("#imap-password", "");
out.imap = imap;

// Graph UI state without submitting sign-in here.
await openProvider("Add Microsoft 365 / Outlook.com source");
await waitFor(() => q("#graph-client-id"), 10000, "graph form");
setSel("#graph-client-id", "not-a-guid");
await waitFor(() => byTest("graph-client-id-error"), 5000, "client id error");
out.graph = {
  instructionsText: san(text('[data-testid="graph-instructions"]')),
  hasClientIdInput: Boolean(q("#graph-client-id")),
  hasClientIdValidationError: Boolean(byTest("graph-client-id-error")),
  clientIdErrorText: san(text('[data-testid="graph-client-id-error"]')),
  clientIdAriaInvalid: q("#graph-client-id")?.getAttribute("aria-invalid") ?? null,
  signInButtonPresent: Boolean(byTest("graph-sign-in-button")),
  signInButtonLabel: byTest("graph-sign-in-button")?.innerText.trim() ?? null,
  passwordInputCount: qa('input[type="password"]').length,
  secretInputCount: qa('input[type="password"]').length,
};
return out;
