import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import DraftScreen from "./DraftScreen";
import LearningPanel from "./LearningPanel";
import ReplyScreen from "./ReplyScreen";
import type { DraftApi } from "./draftApi";
import type { LearningApi } from "./learningApi";
import type { ReplyApi } from "./replyApi";
import type {
  DraftOptionView,
  DraftSnapshot,
  DraftView,
  LearningEditInput,
  LearningEditResultView,
  LearningFinalInput,
  LearningFinalResultView,
  LearningOutcome,
  LearningResultView,
  ReplyIntakeResult,
  ReplyOutcome,
} from "./types";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

const NOW = "2026-12-15T12:00:00Z";

function makeOption(index: number): DraftOptionView {
  const labels = ["Short casual note", "Standard formal note", "Detailed note"];
  const subjects = ["Invoice update", "Signed copy request", "Payment approval"];
  return {
    index,
    variationId: `payment__en__v${index}`,
    variationLabel: labels[index - 1],
    description: `${labels[index - 1]} description.`,
    subject: subjects[index - 1],
    body: `Hi <PERSON_1>,\n\nInvoice payment option ${index} for <AMOUNT_1>.\n\nBest,\n<ME>`,
    signature: "Best,\n<ME>",
    isExtrapolation: false,
    placeholders: ["<PERSON_1>", "<AMOUNT_1>", "<ME>"],
    checks: {
      voicePassed: true,
      voiceIssues: [],
      factPassed: true,
      factIssues: [],
      placeholders: ["<PERSON_1>", "<AMOUNT_1>", "<ME>"],
      passed: true,
    },
  };
}

function makeDraft(mode: "draft" | "reply" = "draft"): DraftView {
  return {
    schema: 1,
    id: mode === "reply" ? "draft_reply_1" : "draft_1",
    createdAt: NOW,
    mode,
    request: {
      type: "payment",
      language: "en",
      recipient: "client",
      recipientCategory: "client",
      recipientAlias: "rcpt_client_a",
      context: "Please confirm the invoice payment is approved.",
      contextSendAsTyped: false,
      contextRedacted: true,
      contextPlaceholders: ["<AMOUNT_1>"],
      rawContextInPrivateZone: true,
      privateRequestPath: "data/private/drafts/draft_1.json",
    },
    acceptedSuggestions: [],
    options: [makeOption(1), makeOption(2), makeOption(3)],
    checks: {
      voicePassed: true,
      factPassed: true,
      allPassed: true,
      fixRounds: 0,
      composerCalls: 1,
      unresolvedLine: null,
      voiceSummary: "Voice Check passed.",
      factSummary: "Fact Check passed.",
      factReplacements: [],
    },
    exemplarIds: ["em_en_pay_0"],
    retrieval: {
      status: "ok",
      reason: null,
      lang: "en",
      type: "payment",
      recipientFilter: "rcpt_client_a",
      context: "",
      exemplars: [],
      exemplarIds: ["em_en_pay_0"],
    },
    variationPlan: [],
    type: "payment",
    requestedType: "payment",
    typeUnknown: false,
    proposedType: null,
    notes: [],
    paths: {
      draftsDir: "drafts",
      draftFile: `drafts/${mode === "reply" ? "draft_reply_1" : "draft_1"}.json`,
      pending: "feedback/pending.json",
      privateRequest: null,
    },
    reply:
      mode === "reply"
        ? {
            incomingSummary: { type: "payment", tone: "urgent", senderCategory: "client" },
            replyType: { id: "reply_payment", label: "Payment or invoice reply", emailType: "payment" },
            incomingLanguage: "en",
            effectiveLanguage: "en",
            languageOverridden: false,
            coverage: {
              passed: true,
              totalQuestions: 1,
              answeredQuestions: 1,
              summary: "Coverage Check passed.",
              options: [1, 2, 3].map((index) => ({
                index,
                passed: true,
                answered: 1,
                total: 1,
                unanswered: [],
                issues: [],
              })),
            },
          }
        : null,
  };
}

function makeSnapshot(drafts: DraftView[]): DraftSnapshot {
  return {
    workspacePath: "D:\\EmailWorkspace",
    drafts,
    pendingDraftId: drafts[0]?.id ?? null,
    types: [],
    languages: ["en", "ar", "mixed"],
    recipientCategories: ["client"],
    recipientAliases: [{ alias: "rcpt_client_a", category: "client" }],
    paths: {
      draftsDir: "drafts",
      pending: "feedback/pending.json",
      privateDraftsDir: "data/private/drafts",
    },
    problem: null,
  };
}

function makeEditResult(overrides: Partial<LearningEditResultView> = {}): LearningEditResultView {
  return {
    editId: "edit_20261215T120000Z",
    privatePath: "data/private/edits/edit_20261215T120000Z.json",
    feedbackPath: "feedback/edits.jsonl",
    original: {
      subject: "Invoice update",
      body: "Hi <PERSON_1>,\n\nInvoice payment option 1 for <AMOUNT_1>.\n\nBest,\n<ME>",
    },
    final: {
      subject: "Invoice update",
      body: "Hi <PERSON_1>,\n\nInvoice payment for <AMOUNT_2>.\n\nThanks,\n<ME>",
    },
    diff: {
      originalWords: 12,
      finalWords: 9,
      wordDelta: -3,
      removedPhrases: ["option 1", "Best"],
      addedPhrases: ["Thanks"],
      greetingBefore: "Hi <PERSON_1>,",
      greetingAfter: "Hi <PERSON_1>,",
      greetingChanged: false,
      signoffBefore: "Best,",
      signoffAfter: "Thanks,",
      signoffChanged: true,
      subjectChanged: false,
    },
    critiqueProvided: true,
    critique: "Avoid the extra wording",
    ...overrides,
  };
}

function makeFinalResult(overrides: Partial<LearningFinalResultView> = {}): LearningFinalResultView {
  return {
    finalId: "final_20261215T120000Z",
    indexId: "final_20261215T120000Z",
    privatePath: "data/private/finals/final_20261215T120000Z.json",
    feedbackPath: "feedback/finals.jsonl",
    approvedDraftsPath: "data/safe/approved_drafts.jsonl",
    indexPath: "data/safe/index.sqlite",
    promoted: true,
    source: "approved_draft",
    subject: "Invoice update",
    body: "Hi <PERSON_1>,\n\nInvoice payment for <AMOUNT_2>.\n\nThanks,\n<ME>",
    greeting: "Hi <PERSON_1>,",
    signoff: "Thanks,",
    capFraction: 0.4,
    ...overrides,
  };
}

function makeResult(
  action: "pick" | "edit" | "final",
  mode: "draft" | "reply" = "draft",
  overrides: Partial<LearningResultView> = {},
): LearningOutcome {
  const result: LearningResultView = {
    action,
    summary:
      action === "pick"
        ? "Picked Option 2 (Standard formal note) at client · weight 0.300 → 0.650; other Variations lowered (floor 10%)."
        : action === "edit"
          ? "Edited Option 1 (Short casual note) · 12 → 9 words (-3) · 2 removed / 1 added phrase(s) · sign-off changed."
          : "Final saved and promoted as approved_draft (final_20261215T120000Z) · redacted locally before promotion; retrieval caps approved drafts at 40%.",
    draftId: mode === "reply" ? "draft_reply_1" : "draft_1",
    mode,
    type: "payment",
    language: "en",
    recipientCategory: "client",
    chosenOption: 2,
    chosenVariationId: "payment__en__v2",
    chosenVariationLabel: "Standard formal note",
    snapshotPath: "profile/history/20261215T120000Z",
    changelogPath: "profile/CHANGELOG.md",
    choicesPath: action === "pick" ? "feedback/choices.jsonl" : null,
    editsPath: action === "edit" ? "feedback/edits.jsonl" : null,
    finalsPath: action === "final" ? "feedback/finals.jsonl" : null,
    avoidedPhrasesAdded: action === "edit" ? ["I hope this email finds you well"] : [],
    weights:
      action === "pick"
        ? {
            updated: true,
            minShare: 0.1,
            changes: [
              {
                variationId: "payment__en__v2",
                label: "Standard formal note",
                before: 0.3,
                after: 0.65,
                picks: 1,
              },
            ],
            categoryPreference: null,
          }
        : { updated: false, minShare: 0.1, changes: [], categoryPreference: null },
    edit: action === "edit" ? makeEditResult() : null,
    final: action === "final" ? makeFinalResult() : null,
    ...overrides,
  };
  return { status: "completed", result };
}

function makeLearningApi(overrides: Partial<LearningApi> = {}): LearningApi {
  return {
    pick: vi.fn(async () => makeResult("pick")),
    edit: vi.fn(async () => makeResult("edit")),
    finalize: vi.fn(async () => makeResult("final")),
    ...overrides,
  };
}

function makeDraftApi(): DraftApi {
  return {
    getSnapshot: vi.fn(async () => makeSnapshot([makeDraft("draft")])),
    generate: vi.fn(async () => {
      throw new Error("not used");
    }),
  };
}

function makeIntake(): ReplyIntakeResult {
  return {
    schema: 1,
    savedAt: NOW,
    redactedPreview: '<untrusted_email id="incoming">\nPlease confirm the invoice payment.\n</untrusted_email>',
    injectionFlagged: false,
    injectionWarning: null,
    detectedLanguage: "en",
    analysis: {
      text: "analysis",
      senderCategory: "client",
      language: "en",
      tone: "urgent",
      questionsRequests: ["confirm the invoice payment for <AMOUNT_1>"],
      deadlines: [],
      clarifyingQuestion: null,
    },
    replyType: { id: "reply_payment", label: "Payment or invoice reply", emailType: "payment" },
    retrieval: {
      status: "ok",
      reason: null,
      lang: "en",
      tone: "urgent",
      type: "payment",
      typeApplied: true,
      toneApplied: true,
      context: "",
      exemplars: [],
    },
    paths: {
      inbox: "data/private/inbox/incoming.txt",
      intakeState: "data/safe/reply/intake.json",
      placeholderMap: "data/private/maps/placeholder_map.json",
    },
  };
}

function makeReplyApi(): ReplyApi {
  return {
    getIntake: vi.fn(async (): Promise<ReplyOutcome> => ({ status: "analyzed", result: makeIntake() })),
    submitIncoming: vi.fn(async () => {
      throw new Error("not used");
    }),
    getDraftSnapshot: vi.fn(async () => makeSnapshot([makeDraft("reply")])),
    generateReplyDraft: vi.fn(async () => {
      throw new Error("not used");
    }),
    previewQuestionSuggestions: vi.fn(async () => {
      throw new Error("not used");
    }),
  };
}

describe("LearningPanel (ticket 19)", () => {
  it("renders Pick 1/2/3 in DraftScreen, logs the pick, and shows summary + weights", async () => {
    const user = userEvent.setup();
    const learningApi = makeLearningApi();
    const draftApi = makeDraftApi();
    render(<DraftScreen api={draftApi} learningApi={learningApi} />);

    await waitFor(() => expect(screen.getByTestId("learning-panel")).toBeInTheDocument());
    expect(screen.getByTestId("learning-pick-1")).toHaveTextContent("Choose 1");
    expect(screen.getByTestId("learning-pick-2")).toHaveTextContent("Choose 2");
    expect(screen.getByTestId("learning-pick-3")).toHaveTextContent("Choose 3");
    expect(screen.getByRole("heading", { name: "Choose, edit, and finalize" })).toBeInTheDocument();
    expect(screen.queryByText(/Stage \d/)).not.toBeInTheDocument();
    expect(screen.getByTestId("learning-intro-details")).not.toHaveAttribute("open");
    expect(screen.getByTestId("learning-edit-body")).toHaveValue(makeOption(1).body);

    await user.click(screen.getByTestId("learning-pick-2"));
    expect(learningApi.pick).toHaveBeenCalledWith({
      draftId: "draft_1",
      optionIndex: 2,
    });
    const summary = await screen.findByTestId("learning-summary");
    expect(summary).toHaveTextContent("Picked Option 2");
    expect(summary.textContent).not.toContain("\n");
    expect(screen.getByTestId("learning-weights")).toHaveTextContent("0.300 → 0.650");
    expect(screen.getByTestId("learning-picked")).toHaveTextContent("Chosen: Option 2");
    expect(screen.getByTestId("learning-snapshot")).toHaveTextContent(
      "profile/history/20261215T120000Z",
    );
    expect(screen.getByTestId("learning-snapshot")).toHaveTextContent("Restore point");
    // Picking Option 2 moves the edit form + Final source to Option 2.
    expect(screen.getByTestId("learning-edit-body")).toHaveValue(makeOption(2).body);
    expect(screen.getByTestId("learning-final-source")).toHaveTextContent("Option 2");
  });

  it("applies an edit with optional critique and shows the redacted new version + diff", async () => {
    const user = userEvent.setup();
    const learningApi = makeLearningApi();
    render(<LearningPanel draft={makeDraft("draft")} api={learningApi} />);

    fireEvent.change(screen.getByTestId("learning-edit-subject"), {
      target: { value: "Invoice update" },
    });
    fireEvent.change(screen.getByTestId("learning-edit-body"), {
      target: { value: "Hi <PERSON_1>,\n\nInvoice payment for 7,500 EGP.\n\nThanks,\n<ME>" },
    });
    fireEvent.change(screen.getByTestId("learning-critique"), {
      target: { value: "Avoid the extra wording" },
    });
    await user.click(screen.getByTestId("learning-edit-apply"));

    const expected: LearningEditInput = {
      draftId: "draft_1",
      optionIndex: 1,
      subject: "Invoice update",
      body: "Hi <PERSON_1>,\n\nInvoice payment for 7,500 EGP.\n\nThanks,\n<ME>",
      critique: "Avoid the extra wording",
    };
    expect(learningApi.edit).toHaveBeenCalledWith(expected);

    const newVersion = await screen.findByTestId("learning-new-version");
    expect(newVersion).toHaveTextContent("<AMOUNT_2>");
    expect(newVersion).toHaveTextContent("Thanks");
    expect(screen.getByTestId("learning-diff-length")).toHaveTextContent(
      "12 → 9 words (-3)",
    );
    expect(screen.getByTestId("learning-diff-greeting")).toHaveTextContent("unchanged");
    expect(screen.getByTestId("learning-diff-signoff")).toHaveTextContent("changed");
    expect(screen.getByTestId("learning-diff-removed")).toHaveTextContent("option 1");
    expect(screen.getByTestId("learning-diff-added")).toHaveTextContent("Thanks");
    expect(screen.getByTestId("learning-avoid-added")).toHaveTextContent(
      "I hope this email finds you well",
    );
    expect(screen.getByTestId("learning-private-path")).toHaveTextContent(
      "data/private/edits/",
    );
    expect(screen.getByTestId("learning-edit-details")).not.toHaveAttribute("open");
    expect(screen.getByTestId("learning-summary")).toHaveTextContent("Edited Option 1");
  });

  it("Final uses the edited raw text after Apply edit and shows approved_draft promotion", async () => {
    const user = userEvent.setup();
    const learningApi = makeLearningApi();
    render(<LearningPanel draft={makeDraft("draft")} api={learningApi} />);

    const rawBody = "Hi <PERSON_1>,\n\nInvoice payment for 7,500 EGP.\n\nThanks,\n<ME>";
    fireEvent.change(screen.getByTestId("learning-edit-subject"), {
      target: { value: "Updated invoice subject" },
    });
    fireEvent.change(screen.getByTestId("learning-edit-body"), {
      target: { value: rawBody },
    });
    await user.click(screen.getByTestId("learning-edit-apply"));
    await screen.findByTestId("learning-edit-result");
    expect(screen.getByTestId("learning-final-source")).toHaveTextContent(
      "Option 1 (with your changes)",
    );

    await user.click(screen.getByTestId("learning-final"));
    const expected: LearningFinalInput = {
      draftId: "draft_1",
      optionIndex: 1,
      subject: "Updated invoice subject",
      body: rawBody,
    };
    expect(learningApi.finalize).toHaveBeenCalledWith(expected);
    const finalResult = await screen.findByTestId("learning-final-result");
    expect(finalResult).toHaveTextContent("promoted");
    expect(screen.getByTestId("learning-final-source-badge")).toHaveTextContent(
      "approved_draft",
    );
    expect(finalResult).toHaveTextContent("40%");
    expect(screen.getByTestId("learning-summary")).toHaveTextContent("approved_draft");
  });

  it("Pick 3 makes Final use Option 3 as chosen when no edit was applied", async () => {
    const user = userEvent.setup();
    const learningApi = makeLearningApi();
    render(<LearningPanel draft={makeDraft("draft")} api={learningApi} />);

    await user.click(screen.getByTestId("learning-pick-3"));
    await screen.findByTestId("learning-summary");
    await user.click(screen.getByTestId("learning-final"));
    expect(learningApi.finalize).toHaveBeenCalledWith({
      draftId: "draft_1",
      optionIndex: 3,
      subject: makeOption(3).subject,
      body: makeOption(3).body,
    });
  });

  it("shows clear failure, invalid, request-error, and busy states", async () => {
    const user = userEvent.setup();
    let resolvePick: ((value: LearningOutcome) => void) | null = null;
    const pickPromise = new Promise<LearningOutcome>((resolve) => {
      resolvePick = resolve;
    });
    const learningApi = makeLearningApi({
      pick: vi.fn(() => pickPromise),
      edit: vi.fn(async (): Promise<LearningOutcome> => ({
        status: "invalid",
        field: "body",
        message: "Enter the edited email body.",
      })),
      finalize: vi.fn(async () => {
        throw new Error("backend unavailable");
      }),
    });
    render(<LearningPanel draft={makeDraft("draft")} api={learningApi} />);

    await user.click(screen.getByTestId("learning-pick-1"));
    expect(screen.getByTestId("learning-busy")).toHaveTextContent("Saving your choice");
    expect(screen.getByTestId("learning-pick-1")).toBeDisabled();
    expect(screen.getByTestId("learning-edit-apply")).toBeDisabled();
    expect(screen.getByTestId("learning-final")).toBeDisabled();

    resolvePick!({
      status: "failure",
      code: "audit_hits",
      title: "Redaction audit found residual private data",
      message: "Nothing was written.",
      hint: "Review your private name map.",
    });
    const failure = await screen.findByTestId("learning-error");
    expect(failure).toHaveAttribute("data-error-code", "audit_hits");
    expect(failure).toHaveTextContent("Redaction audit found residual private data");
    expect(screen.getByTestId("learning-error-hint")).toHaveTextContent(
      "Review your private name map.",
    );
    expect(screen.queryByTestId("learning-success")).not.toBeInTheDocument();

    fireEvent.change(screen.getByTestId("learning-edit-body"), { target: { value: "  " } });
    await user.click(screen.getByTestId("learning-edit-apply"));
    expect(await screen.findByTestId("learning-invalid")).toHaveTextContent(
      "body: Enter the edited email body.",
    );

    await user.click(screen.getByTestId("learning-final"));
    expect(await screen.findByTestId("learning-request-error")).toHaveTextContent(
      "backend unavailable",
    );
  });

  it("renders the learning panel in ReplyScreen for reply Drafts and calls the reply Draft", async () => {
    const user = userEvent.setup();
    const learningApi = makeLearningApi({
      pick: vi.fn(async () => {
        const outcome = makeResult("pick", "reply");
        if (outcome.status === "completed") {
          outcome.result.summary =
            "Picked Option 1 (Short casual note) at client · weight 0.500 → 0.750; other Variations lowered (floor 10%).";
        }
        return outcome;
      }),
      finalize: vi.fn(async () => makeResult("final", "reply")),
    });
    render(
      <ReplyScreen
        api={makeReplyApi()}
        learningApi={learningApi}
      />,
    );

    await waitFor(() => expect(screen.getByTestId("reply-draft-detail")).toBeInTheDocument());
    expect(screen.getByTestId("learning-panel")).toBeInTheDocument();
    expect(screen.getByTestId("learning-mode")).toHaveTextContent("reply mode");

    await user.click(screen.getByTestId("learning-pick-1"));
    expect(learningApi.pick).toHaveBeenCalledWith({
      draftId: "draft_reply_1",
      optionIndex: 1,
    });
    expect(await screen.findByTestId("learning-summary")).toHaveTextContent("Picked Option 1");

    await user.click(screen.getByTestId("learning-final"));
    expect(learningApi.finalize).toHaveBeenCalledWith({
      draftId: "draft_reply_1",
      optionIndex: 1,
      subject: makeOption(1).subject,
      body: makeOption(1).body,
    });
    const finalResult = await screen.findByTestId("learning-final-result");
    expect(finalResult).toHaveTextContent("approved_draft");
  });
});
