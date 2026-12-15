// Creates a SYNTHETIC saved Draft fixture in the device-proof Workspace
// (drafts/draft_proof_fixture_2112.json + feedback/pending.json) so the real
// portable app UI can exercise Pick/Edit/Final learning + Restore -> Windows
// clipboard even while the live free model returns HTTP 429.
// This is NOT a model output; it is labelled as a fixture in notes and in the
// device-proof doc. All placeholder real values are synthetic fixtures already
// present in the Workspace's own placeholder map / facts.
import fs from "node:fs";
import path from "node:path";

const ws = "H:\\work\\email-target\\device-proof-21\\Workspace";
const id = process.argv[2] || "draft_proof_fixture_2112";
const now = process.argv[3] || "2026-12-15T10:32:00Z";
const signature = "Best,";

const placeholders1 = ["<PERSON_9>", "<AMOUNT_4>", "<DATE_5>", "<PERSON_3>"];
const placeholders2 = ["<PERSON_9>", "<AMOUNT_4>", "<DATE_5>"];
const placeholders3 = ["<PERSON_9>", "<AMOUNT_4>", "<DATE_5>"];

function option(index, variationId, label, description, subject, body, placeholders) {
  return {
    index,
    variationId,
    variationLabel: label,
    description,
    subject,
    body,
    signature,
    isExtrapolation: false,
    placeholders,
    checks: {
      voicePassed: true,
      voiceIssues: [],
      factPassed: true,
      factIssues: [],
      placeholders,
      passed: true,
    },
  };
}

const options = [
  option(
    1,
    "payment__en__short-casual-casual-s-prose",
    "Short casual note, casual sign-off",
    "Short email with a casual greeting, plain prose, closing with a casual sign-off.",
    "Invoice <AMOUNT_4> payment confirmation",
    "Hi <PERSON_9>,\n\nThanks for confirming the invoice of <AMOUNT_4>. The payment is due on <DATE_5>, and I will send the receipt once it is settled. Please coordinate with <PERSON_3> if anything changes.\n\nBest,",
    placeholders1,
  ),
  option(
    2,
    "payment__en__medium-formal-formal-s-prose",
    "Standard formal note, formal sign-off",
    "Standard-length email with a formal greeting, plain prose, closing with a formal sign-off.",
    "Payment confirmation for invoice <AMOUNT_4>",
    "Dear <PERSON_9>,\n\nThank you for confirming the invoice of <AMOUNT_4>. The payment is scheduled for <DATE_5>. I will forward the receipt once the transfer is complete.\n\nBest,",
    placeholders2,
  ),
  option(
    3,
    "payment__en__short-casual-casual-q-prose",
    "Short casual question, casual sign-off",
    "Short email with a casual greeting, a direct question, closing with a casual sign-off.",
    "Receipt for <AMOUNT_4>",
    "Hello <PERSON_9>,\n\nCould you confirm whether the payment of <AMOUNT_4> went through on <DATE_5>? Once confirmed, I will send the receipt right away.\n\nBest,",
    placeholders3,
  ),
];

const request = {
  type: "payment",
  language: "en",
  recipient: "rcpt_4cszqh47sl",
  recipientCategory: "client",
  recipientAlias: "rcpt_4cszqh47sl",
  context:
    "Please confirm the invoice payment of <AMOUNT_4> is approved and send the receipt to <EMAIL_1> by <DATE_5>.",
  contextSendAsTyped: false,
  contextRedacted: true,
  contextPlaceholders: ["<AMOUNT_4>", "<EMAIL_1>", "<DATE_5>"],
  rawContextInPrivateZone: false,
  privateRequestPath: null,
};

const checks = {
  voicePassed: true,
  factPassed: true,
  allPassed: true,
  fixRounds: 0,
  composerCalls: 0,
  unresolvedLine: "Unresolved placeholders: <PERSON_9>, <AMOUNT_4>, <DATE_5>, <PERSON_3>",
  voiceSummary: "Voice Check passed for all 3 Options (fixture).",
  factSummary: "Fact Check passed for all 3 Options (fixture).",
  factReplacements: [],
};

const exemplarIds = ["em_4n7lbl7ari", "em_653ilsmyrh", "em_qoqpprxmje"];

const draft = {
  schema: 1,
  id,
  createdAt: now,
  mode: "draft",
  request,
  acceptedSuggestions: [],
  options,
  checks,
  exemplarIds,
  retrieval: {
    status: "ok",
    reason: null,
    lang: "en",
    type: "payment",
    recipientFilter: "rcpt_4cszqh47sl",
    context: "",
    exemplars: [],
    exemplarIds,
  },
  variationPlan: [
    {
      index: 0,
      variationId: "payment__en__short-casual-casual-s-prose",
      label: options[0].variationLabel,
      description: options[0].description,
      skeleton: "Greeting: Hello <PERSON>, body: 1 paragraph -> Sign-off: Thanks,",
      lengthP10: 25,
      lengthP90: 40,
      extrapolation: false,
      weight: 0.375,
    },
    {
      index: 1,
      variationId: "payment__en__medium-formal-formal-s-prose",
      label: options[1].variationLabel,
      description: options[1].description,
      skeleton: "Greeting: Dear <PERSON>, body: 1 paragraph -> Sign-off: Regards,",
      lengthP10: 40,
      lengthP90: 50,
      extrapolation: false,
      weight: 0.375,
    },
    {
      index: 2,
      variationId: "payment__en__short-casual-casual-q-prose",
      label: options[2].variationLabel,
      description: options[2].description,
      skeleton: "Greeting: Hello <PERSON>, body: direct question -> Sign-off: Best,",
      lengthP10: 25,
      lengthP90: 40,
      extrapolation: false,
      weight: 0.25,
    },
  ],
  type: "payment",
  requestedType: "payment",
  typeUnknown: false,
  proposedType: null,
  notes: [
    "SYNTHETIC DEVICE-PROOF FIXTURE: saved Draft written by make_draft_fixture.mjs, not generated by the live free model. The live OpenCode free model returned HTTP 429 (composer_limit) during the ticket 21 device pass; this fixture is used only to exercise the real Pick/Edit/Final learning and Restore UI paths.",
  ],
  paths: {
    draftsDir: "drafts",
    draftFile: `drafts/${id}.json`,
    pending: "feedback/pending.json",
    privateRequest: null,
  },
};

const unresolvedPlaceholders = ["<PERSON_9>", "<AMOUNT_4>", "<DATE_5>", "<PERSON_3>"];
const pending = {
  schema: 1,
  mode: draft.mode,
  draftId: id,
  savedAt: now,
  request: draft.request,
  acceptedSuggestions: draft.acceptedSuggestions,
  options: draft.options,
  checks: draft.checks,
  exemplarIds: draft.exemplarIds,
  unresolvedPlaceholders,
  unresolvedLine: draft.checks.unresolvedLine,
  paths: draft.paths,
};

fs.mkdirSync(path.join(ws, "drafts"), { recursive: true });
fs.mkdirSync(path.join(ws, "feedback"), { recursive: true });
fs.writeFileSync(path.join(ws, "drafts", `${id}.json`), JSON.stringify(draft, null, 2) + "\n", "utf8");
fs.writeFileSync(path.join(ws, "feedback", "pending.json"), JSON.stringify(pending, null, 2) + "\n", "utf8");
console.log(`wrote synthetic fixture draft ${id} to ${ws}`);
