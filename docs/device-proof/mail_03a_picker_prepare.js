// Mail Source expansion device proof phase 03a: open the real Outlook PST form
// and click the native "Choose file" picker button. The shell then drives the
// real Windows file dialog with mail_native_picker.ps1.
const P = window.__proof;
if (!P) throw new Error("window.__proof is not initialized");
const { byTest, q, qa, setSel, waitFor, sleep } = __ui;

async function gotoSourcesFresh() {
  __ui.nav("Settings");
  await sleep(120);
  __ui.nav("Mail sources");
  await waitFor(() => byTest("mail-sources"), 15000, "mail sources");
  await waitFor(() => !byTest("sources-loading"), 15000, "sources loaded");
}
function buttonByText(label) {
  return qa("button").find((b) => b.innerText.trim() === label);
}

const out = { phase: "03a-picker-dialog-prepare" };
await gotoSourcesFresh();
const add = buttonByText("Add source");
if (!add) throw new Error("Add source missing");
add.click();
await waitFor(() => byTest("add-source"), 10000, "catalog");
await waitFor(() => qa("li.provider-card").length === 8, 10000, "provider cards");
const addOutlook = buttonByText("Add Outlook source");
if (!addOutlook) throw new Error("Add Outlook source missing");
addOutlook.click();
await waitFor(() => q("#pst-path"), 10000, "pst form");
out.formHeading = q(".add-source-head h2")?.innerText ?? null;
out.pathEmptyBeforePick = q("#pst-path").value === "";
setSel("#source-label", "Synthetic Native Picker Preview");
const choose = qa("button").find((b) => b.innerText.trim() === "Choose file");
if (!choose) throw new Error("Choose file button missing");
out.chooseButtonDisabledBefore = choose.disabled;
out.chooseButtonClicked = true;
choose.click();
return out;
