// Mail Source expansion device proof phase 01: Add source catalog order,
// labels, availability, and absence of "coming later" states in the real App.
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

async function gotoSourcesFresh() {
  __ui.nav("Settings");
  await sleep(120);
  __ui.nav("Mail sources");
  await waitFor(() => byTest("mail-sources"), 15000, "mail sources");
  await waitFor(() => !byTest("sources-loading"), 15000, "sources loaded");
}

const out = { phase: "01-catalog" };
await gotoSourcesFresh();
out.initialSourcesEmpty = Boolean(byTest("sources-empty"));
out.initialSourcesText = san(text('[data-testid="mail-sources"]'));
const addButton = qa("button").find((b) => b.innerText.trim() === "Add source");
if (!addButton) throw new Error("Add source button missing");
addButton.click();
await waitFor(() => byTest("add-source"), 10000, "add source catalog");
await waitFor(
  () => qa("li.provider-card").length === 8,
  10000,
  "eight provider cards",
);
out.catalogHeading = san(q('[data-testid="add-source"] h2')?.innerText ?? null);
out.catalogIntro = san(
  q('[data-testid="add-source"] .add-source-head p')?.innerText ?? null,
);
out.cards = qa("li.provider-card").map((card) => {
  const button = card.querySelector("button");
  return {
    testid: card.getAttribute("data-testid"),
    label: card.querySelector("h3")?.innerText.trim() ?? null,
    description: san(card.querySelector(".provider-copy p")?.innerText.trim() ?? null),
    actionLabel: button?.innerText.trim() ?? null,
    buttonDisabled: button ? button.disabled : null,
    hasComingBadge: Boolean(card.querySelector(".provider-coming")),
  };
});
const expectedOrder = [
  "outlook_pst",
  "outlook_new_pst",
  "gmail_takeout",
  "mbox_file",
  "eml_files",
  "thunderbird",
  "imap",
  "microsoft_graph",
];
out.catalogOrder = out.cards.map((card) => card.testid.replace(/^provider-/, ""));
out.catalogOrderMatches = JSON.stringify(out.catalogOrder) === JSON.stringify(expectedOrder);
out.allEnabled = out.cards.every((card) => card.buttonDisabled === false);
out.noComingLaterStates =
  out.cards.every((card) => !card.hasComingBadge) &&
  !/coming later/i.test(text('[data-testid="add-source"]') ?? "");
out.catalogText = san(text('[data-testid="add-source"]'));
return out;
