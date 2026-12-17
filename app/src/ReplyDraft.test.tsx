import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { invoke } from "@tauri-apps/api/core";
import ReplyScreen from "./ReplyScreen";
import type { ReplyApi } from "./replyApi";
import type { RestoreApi } from "./restoreApi";
import type { SuggestionApi } from "./suggestionApi";
import type {
  AnswerSuggestionView,
  DraftSnapshot,
  DraftView,
  ReplyDraftOutcome,
  ReplyIntakeResult,
  ReplyOutcome,
  ReplyQuestionSuggestionsOutcome,
  RestoreSnapshot,
  SuggestionAnswersOutcome,
} from "./types";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason?: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

const NOW = "2026-12-15T12:00:00Z";

function makeIntake(overrides: Partial<ReplyIntakeResult> = {}): ReplyIntakeResult {
  return {
    schema: 1,
    savedAt: NOW,
    redactedPreview:
      '<untrusted_email id="incoming">\nDear <ME>,\nplease confirm the invoice payment for <AMOUNT_1> and send the signed copy to <EMAIL_1>.\nThe phoenix ledger is inside the preview.\n</untrusted_email>',
    injectionFlagged: false,
    injectionWarning: null,
    detectedLanguage: "en",
    analysis: {
      text: "analysis",
      senderCategory: "client",
      language: "en",
      tone: "urgent",
      questionsRequests: [
        "confirm the invoice payment for <AMOUNT_1> is approved",
        "send the signed copy to <EMAIL_1>",
      ],
      deadlines: ["<DATE_1>"],
      clarifyingQuestion: null,
    },
    replyType: {
      id: "reply_payment",
      label: "Payment or invoice reply",
      emailType: "payment",
    },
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
    ...overrides,
  };
}

function makeOption(index: number) {
  const labels = ["Detailed note", "Standard formal note", "Short casual note"];
  const subjects = ["Invoice confirmation", "Signed copy request", "Payment approval"];
  return {
    index,
    variationId: `payment__en__v${index}`,
    variationLabel: labels[index - 1],
    description: `${labels[index - 1]} description.`,
    subject: subjects[index - 1],
    body: `Hi <PERSON_1>,\n\nApproved: invoice payment <AMOUNT_1>. Sent the signed copy to <EMAIL_1>. Delivery takes within 3 weeks.\n\nBest,\n<ME>\n<ORG_1>`,
    signature: "Best,\n<ME>\n<ORG_1>",
    isExtrapolation: false,
    placeholders: ["<PERSON_1>", "<AMOUNT_1>", "<EMAIL_1>", "<ME>"],
    checks: {
      voicePassed: true,
      voiceIssues: [],
      factPassed: true,
      factIssues: [],
      placeholders: ["<PERSON_1>", "<AMOUNT_1>", "<EMAIL_1>", "<ME>"],
      passed: true,
    },
  };
}

function makeReplyDraft(overrides: Partial<DraftView> = {}): DraftView {
  return {
    schema: 1,
    id: "draft_reply_1",
    createdAt: NOW,
    mode: "reply",
    request: {
      type: "payment",
      language: "en",
      recipient: "client",
      recipientCategory: "client",
      recipientAlias: null,
      context: "Reply to a client payment email (urgent tone), written in English (en).",
      contextSendAsTyped: false,
      contextRedacted: true,
      contextPlaceholders: ["<AMOUNT_1>", "<EMAIL_1>"],
      rawContextInPrivateZone: false,
      privateRequestPath: null,
    },
    acceptedSuggestions: [
      {
        entryId: "ans_en_payment_terms_1",
        topic: "payment_terms",
        value: "within 3 weeks",
        source: "other_recipients",
        sensitivity: "LOW",
      },
    ],
    options: [makeOption(1), makeOption(2), makeOption(3)],
    checks: {
      voicePassed: true,
      factPassed: true,
      allPassed: true,
      fixRounds: 0,
      composerCalls: 1,
      unresolvedLine: null,
      voiceSummary: "Voice Check passed for all 3 Options.",
      factSummary: "Fact Check passed for all 3 Options.",
      factReplacements: [],
    },
    exemplarIds: ["em_en_pay_0"],
    retrieval: {
      status: "ok",
      reason: null,
      lang: "en",
      type: "payment",
      recipientFilter: null,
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
      draftFile: "drafts/draft_reply_1.json",
      pending: "feedback/pending.json",
      privateRequest: null,
    },
    reply: {
      incomingSummary: { type: "payment", tone: "urgent", senderCategory: "client" },
      replyType: {
        id: "reply_payment",
        label: "Payment or invoice reply",
        emailType: "payment",
      },
      incomingLanguage: "en",
      effectiveLanguage: "en",
      languageOverridden: false,
      coverage: {
        passed: true,
        totalQuestions: 2,
        answeredQuestions: 2,
        summary:
          "Coverage Check passed: all 3 Options answer every one of 2 question(s)/request(s).",
        options: [1, 2, 3].map((index) => ({
          index,
          passed: true,
          answered: 2,
          total: 2,
          unanswered: [],
          issues: [],
        })),
      },
    },
    ...overrides,
  };
}

function makeSnapshot(
  drafts: DraftView[] = [],
  pendingDraftId: string | null = null,
): DraftSnapshot {
  return {
    workspacePath: "D:\\EmailWorkspace",
    drafts,
    pendingDraftId,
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

function makeSuggestion(): AnswerSuggestionView {
  return {
    entryId: "ans_en_payment_terms_1",
    topic: "payment_terms",
    topicLabel: "Payment terms",
    lang: "en",
    sensitivity: "LOW",
    answerPattern: "Invoice payment is approved and will be sent within 3 weeks.",
    source: "other_recipients",
    label: "from other recipients",
    fromOtherRecipients: true,
    patternLevel: true,
    timesUsed: 2,
    firstUsed: "2026-08-01T09:00:00Z",
    lastUsed: "2026-11-20T09:00:00Z",
    recipientCategories: ["client"],
    recipientAliases: [],
    sourceIds: ["src_outlook_0001"],
    outdated: false,
    outdatedNote: null,
    changed: false,
    change: null,
    changeNote: null,
    values: [
      {
        value: "within 3 weeks",
        count: 2,
        firstUsed: "2026-08-01T09:00:00Z",
        lastUsed: "2026-11-20T09:00:00Z",
        recipientAliases: [],
        recipientCategories: ["client"],
        sourceIds: ["src_outlook_0001"],
        usedWithRecipient: false,
        fromOtherRecipients: true,
        outdated: false,
        outdatedNote: null,
        mostRecent: true,
      },
    ],
    score: 3.5,
  };
}

function makeSuggestionsView(): ReplyQuestionSuggestionsOutcome {
  return {
    status: "suggested",
    view: {
      language: "en",
      recipient: "client",
      note: null,
      questions: [
        {
          index: 1,
          text: "confirm the invoice payment for <AMOUNT_1> is approved",
          needsFact: true,
          suggestions: [makeSuggestion()],
          historyLine: null,
          note: null,
        },
        {
          index: 2,
          text: "send the signed copy to <EMAIL_1>",
          needsFact: true,
          suggestions: [],
          historyLine: null,
          note: "No Answer Bank suggestions matched this question; type a custom answer.",
        },
      ],
    },
  };
}

function makeRestoreSnapshot(draftId: string): RestoreSnapshot {
  return {
    draftId,
    draftMode: "reply",
    recipientAlias: null,
    recipientCategory: "client",
    recipientLabel: "client",
    options: [
      {
        index: 1,
        variationLabel: "Detailed note",
        subject: "Invoice confirmation",
        body: "Hi <PERSON_1>,\n\nApproved: invoice payment <AMOUNT_1>.",
        placeholders: [
          {
            placeholder: "<AMOUNT_1>",
            kind: "amount",
            manualFill: false,
            candidates: [
              {
                value: "5,000 EGP",
                kind: "amount",
                count: 1,
                firstUsed: "",
                lastUsed: "",
                source: "draft_request",
                entryId: null,
                topic: null,
                provenance: "This Draft's request context (local redaction mapping)",
              },
            ],
          },
        ],
      },
    ],
    paths: {
      restoredDir: "data/private/restored",
      facts: "data/private/facts.json",
      placeholderMap: "data/private/maps/placeholder_map.json",
    },
    notes: [],
    problem: null,
  };
}

function makeRestoreApi(draftId = "draft_reply_1"): RestoreApi {
  return {
    getSnapshot: vi.fn().mockResolvedValue({
      status: "snapshot",
      snapshot: makeRestoreSnapshot(draftId),
    }),
    preview: vi.fn().mockResolvedValue({
      status: "previewed",
      preview: {
        draftId,
        optionIndex: 1,
        subject: "Invoice confirmation",
        body: "Hi <PERSON_1>,\n\nApproved: invoice payment 5,000 EGP.",
        text: "Invoice confirmation\n\nHi <PERSON_1>,\n\nApproved: invoice payment 5,000 EGP.",
        applied: [{ placeholder: "<AMOUNT_1>", value: "5,000 EGP" }],
        remainingPlaceholders: ["<PERSON_1>"],
        manualFill: [],
      },
    }),
    copy: vi.fn(),
    save: vi.fn(),
  };
}

function makeSuggestionApi(overrides: Partial<SuggestionApi> = {}): SuggestionApi {
  return {
    getSuggestions: vi.fn().mockResolvedValue(makeSuggestionsView()),
    applyAnswers: vi.fn().mockResolvedValue({
      status: "applied",
      acceptedSuggestions: [
        {
          entryId: "ans_en_payment_terms_1",
          topic: "payment_terms",
          value: "within 3 weeks",
          source: "other_recipients",
          sensitivity: "LOW",
        },
        {
          entryId: "custom_en_question_2_abc",
          topic: "question_2",
          value: "Attached is the signed copy as requested.",
          source: "custom",
          sensitivity: "LOW",
        },
      ],
      customAnswers: [
        {
          entryId: "custom_en_question_2_abc",
          topic: "question_2",
          value: "Attached is the signed copy as requested.",
          source: "custom",
          sensitivity: "LOW",
        },
      ],
      rejected: [{ topic: "question_3", reason: "never_store" }],
      events: [],
      pendingPath: "feedback/pending.json",
    } satisfies SuggestionAnswersOutcome),
    ...overrides,
  };
}

function makeApi(overrides: Partial<ReplyApi> = {}): ReplyApi {
  return {
    getIntake: vi.fn().mockResolvedValue({
      status: "analyzed",
      result: makeIntake(),
    } satisfies ReplyOutcome),
    submitIncoming: vi.fn(),
    getDraftSnapshot: vi.fn().mockResolvedValue(makeSnapshot()),
    generateReplyDraft: vi.fn().mockResolvedValue({
      status: "generated",
      draft: makeReplyDraft(),
      snapshot: makeSnapshot([makeReplyDraft()], "draft_reply_1"),
    } satisfies ReplyDraftOutcome),
    previewQuestionSuggestions: vi.fn().mockResolvedValue(makeSuggestionsView()),
    ...overrides,
  };
}

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

const invokeMock = vi.mocked(invoke);

beforeEach(() => {
  vi.clearAllMocks();
  invokeMock.mockReset();
});

describe("Reply drafting + coverage UI", () => {
  it("drafts 3 Options after intake with labels/descriptions/subject/body, checks, coverage, placeholders, and Restore action", async () => {
    const draft = makeReplyDraft();
    const api = makeApi({
      generateReplyDraft: vi.fn().mockResolvedValue({
        status: "generated",
        draft,
        snapshot: makeSnapshot([draft], draft.id),
      } satisfies ReplyDraftOutcome),
    });
    const restoreApi = makeRestoreApi(draft.id);
    const user = userEvent.setup();
    render(<ReplyScreen api={api} restoreApi={restoreApi} />);

    await screen.findByTestId("reply-analysis");
    const draftButton = await screen.findByTestId("reply-draft-button");
    expect(draftButton).toHaveTextContent("Draft reply");
    await user.click(draftButton);

    expect(api.generateReplyDraft).toHaveBeenCalledWith({
      language: null,
      acceptedSuggestions: [],
    });
    const detail = await screen.findByTestId("reply-draft-detail");
    expect(within(detail).getByTestId("reply-draft-id")).toHaveTextContent("draft_reply_1");
    expect(within(detail).getByTestId("reply-draft-summary-meta")).toHaveTextContent(
      "payment · urgent · client",
    );
    expect(within(detail).getByTestId("reply-draft-language")).toHaveTextContent("English");
    expect(within(detail).getByTestId("reply-coverage-indicator")).toHaveTextContent(
      "Every question answered (2/2)",
    );

    const options = screen.getAllByTestId(/^reply-option-\d$/);
    expect(options).toHaveLength(3);
    expect(screen.getByTestId("reply-option-label-1")).toHaveTextContent("Detailed note");
    expect(screen.getByTestId("reply-option-description-1")).toHaveTextContent(
      "Detailed note description.",
    );
    expect(screen.getByTestId("reply-option-subject-1")).toHaveTextContent(
      "Invoice confirmation",
    );
    expect(screen.getByTestId("reply-option-body-1")).toHaveTextContent("invoice payment");
    expect(screen.getByTestId("reply-option-body-1").querySelectorAll("mark").length).toBeGreaterThan(0);
    expect(screen.getByTestId("reply-option-placeholders-1")).toHaveTextContent("<AMOUNT_1>");
    expect(screen.getByTestId("reply-option-placeholders-1")).toHaveTextContent("<EMAIL_1>");
    expect(screen.getByTestId("reply-voice-badge-1")).toHaveTextContent("Style match passed");
    expect(screen.getByTestId("reply-fact-badge-1")).toHaveTextContent("Facts check passed");
    expect(screen.getByTestId("reply-coverage-badge-1")).toHaveTextContent(
      "Answers 2/2 questions",
    );
    expect(screen.getByTestId("reply-draft-all-checks")).toHaveTextContent("All checks passed");
    expect(screen.getByTestId("reply-accepted-suggestions")).toHaveTextContent(
      "within 3 weeks",
    );
    const checkDetails = screen.getByTestId("reply-draft-check-details");
    expect(checkDetails).not.toHaveAttribute("open");
    await user.click(
      within(screen.getByTestId("reply-draft-checks")).getByText("Technical details"),
    );
    expect(checkDetails).toHaveAttribute("open");
    expect(screen.getByTestId("reply-draft-exemplar-ids")).toHaveTextContent("em_en_pay_0");
    expect(screen.getByTestId("reply-draft-paths")).toHaveTextContent("Saved on this PC");
    expect(screen.getByTestId("reply-draft-paths")).not.toHaveTextContent("drafts/");
    expect(screen.getByTestId("reply-draft-paths")).not.toHaveTextContent(
      "feedback/pending.json",
    );
    expect(
      within(screen.getByTestId("reply-option-1")).getByRole("button", {
        name: "Show real details",
      }),
    ).toBeInTheDocument();

    await user.click(screen.getByTestId("reply-restore-open-1"));
    await waitFor(() =>
      expect(restoreApi.getSnapshot).toHaveBeenCalledWith("draft_reply_1"),
    );
    expect(await screen.findByTestId("restore-dialog")).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "Show real details" })).toBeInTheDocument();
  });

  it("honors an explicit language override for suggestions and Draft reply", async () => {
    const api = makeApi();
    const user = userEvent.setup();
    render(<ReplyScreen api={api} />);
    const select = await screen.findByTestId("reply-language-select");
    await user.selectOptions(select, "ar");
    expect(screen.getByTestId("reply-language-override-note")).toHaveTextContent(
      "Language override active",
    );
    await user.click(screen.getByTestId("reply-suggestions-find"));
    await waitFor(() =>
      expect(api.previewQuestionSuggestions).toHaveBeenCalledWith("ar"),
    );
    await user.click(screen.getByTestId("reply-draft-button"));
    expect(api.generateReplyDraft).toHaveBeenCalledWith({
      language: "ar",
      acceptedSuggestions: [],
    });
  });

  it("shows per-question Suggestions, applies accepted/custom answers, and feeds them into Draft reply", async () => {
    const api = makeApi();
    const suggestionApi = makeSuggestionApi();
    const user = userEvent.setup();
    render(
      <ReplyScreen api={api} suggestionApi={suggestionApi} />,
    );
    await screen.findByTestId("reply-draft-button");

    await user.click(screen.getByTestId("reply-suggestions-find"));
    await waitFor(() =>
      expect(api.previewQuestionSuggestions).toHaveBeenCalledWith(null),
    );
    const questionOne = await screen.findByTestId("reply-question-1");
    expect(questionOne).toHaveTextContent(
      "confirm the invoice payment for <AMOUNT_1> is approved",
    );
    expect(questionOne).toHaveTextContent("Needs a real detail from you");
    expect(screen.getByTestId("reply-suggestion-option-1-payment_terms-0")).toHaveTextContent(
      "within 3 weeks",
    );
    expect(screen.getByTestId("reply-suggestion-option-1-payment_terms-0")).toHaveTextContent(
      "Other relationships",
    );
    expect(screen.getByTestId("reply-suggestion-description-1-payment_terms-0")).toHaveTextContent(
      "Used 2×",
    );
    expect(screen.getByTestId("reply-suggestion-description-1-payment_terms-0")).toHaveTextContent(
      "Used with other relationships",
    );
    expect(screen.getByTestId("reply-suggestion-option-1-payment_terms-0")).toHaveTextContent(
      "Show normally",
    );
    expect(screen.getByTestId("reply-question-2")).toHaveTextContent(
      "send the signed copy to <EMAIL_1>",
    );
    expect(screen.getByTestId("reply-question-note-2")).toHaveTextContent(
      "No Answer Bank suggestions matched",
    );

    await user.click(
      within(screen.getByTestId("reply-suggestion-option-1-payment_terms-0")).getByRole(
        "checkbox",
      ),
    );
    await user.type(
      screen.getByTestId("reply-custom-question-2"),
      "Attached is the signed copy as requested.",
    );
    await user.click(screen.getByTestId("reply-suggestions-apply"));

    await waitFor(() =>
      expect(suggestionApi.applyAnswers).toHaveBeenCalledWith({
        language: "en",
        recipient: "client",
        selected: [
          {
            entryId: "ans_en_payment_terms_1",
            topic: "payment_terms",
            value: "within 3 weeks",
            source: "other_recipients",
            sensitivity: "LOW",
          },
        ],
        custom: [
          {
            topic: "question_2",
            text: "Attached is the signed copy as requested.",
          },
        ],
      }),
    );
    const applied = await screen.findByTestId("reply-suggestions-applied");
    expect(applied).toHaveTextContent("Applied 2 answer(s)");
    expect(applied).toHaveTextContent("2 answer(s) attached to this reply");
    expect(applied).not.toHaveTextContent("feedback/pending.json");
    expect(screen.getByTestId("reply-suggestions-rejected")).toHaveTextContent(
      "question_3 (never save)",
    );
    expect(screen.getByTestId("reply-suggestions-rejected")).toHaveTextContent("Never save");

    await user.click(screen.getByTestId("reply-draft-button"));
    expect(api.generateReplyDraft).toHaveBeenCalledWith({
      language: null,
      acceptedSuggestions: [
        {
          entryId: "ans_en_payment_terms_1",
          topic: "payment_terms",
          value: "within 3 weeks",
          source: "other_recipients",
          sensitivity: "LOW",
        },
        {
          entryId: "custom_en_question_2_abc",
          topic: "question_2",
          value: "Attached is the signed copy as requested.",
          source: "custom",
          sensitivity: "LOW",
        },
      ],
    });
  });

  it("opens persisted reply Drafts from the snapshot and restores them, hiding non-reply drafts", async () => {
    const replyDraft = makeReplyDraft();
    const normalDraft = makeReplyDraft({ id: "draft_normal_1", mode: "draft", reply: null });
    const api = makeApi({
      getDraftSnapshot: vi
        .fn()
        .mockResolvedValue(
          makeSnapshot([normalDraft, replyDraft], replyDraft.id),
        ),
    });
    const restoreApi = makeRestoreApi(replyDraft.id);
    const user = userEvent.setup();
    render(<ReplyScreen api={api} restoreApi={restoreApi} />);

    const list = await screen.findByTestId("reply-draft-list");
    expect(within(list).getByTestId("reply-draft-item-draft_reply_1")).toHaveTextContent(
      "payment · urgent · client",
    );
    expect(within(list).queryByTestId("reply-draft-item-draft_normal_1")).toBeNull();
    // Pending reply Draft opens automatically.
    expect(await screen.findByTestId("reply-draft-detail")).toBeInTheDocument();
    expect(screen.getByTestId("reply-draft-id")).toHaveTextContent("draft_reply_1");

    await user.click(screen.getByTestId("reply-draft-item-draft_reply_1"));
    await user.click(screen.getByTestId("reply-restore-open-2"));
    await waitFor(() =>
      expect(restoreApi.getSnapshot).toHaveBeenCalledWith("draft_reply_1"),
    );
    expect(await screen.findByTestId("restore-dialog")).toBeInTheDocument();
  });

  it("shows missed-question coverage indicators, unresolved lines, and per-option unanswered questions", async () => {
    const base = makeReplyDraft();
    const failedDraft = makeReplyDraft({
      id: "draft_reply_missed",
      checks: {
        ...base.checks,
        allPassed: false,
        fixRounds: 2,
        composerCalls: 3,
        unresolvedLine:
          "Unresolved after 2 fix round(s): Option 2 Coverage Check (unanswered_question): Option 2 does not answer question 2.",
      },
      options: base.options.map((option) =>
        option.index === 2
          ? {
              ...option,
              checks: { ...option.checks, passed: false },
              placeholders: ["<PERSON_1>", "<AMOUNT_1>"],
            }
          : option,
      ),
      reply: {
        ...base.reply!,
        coverage: {
          passed: false,
          totalQuestions: 2,
          answeredQuestions: 1,
          summary:
            "Coverage Check found 1 unanswered question(s)/request(s) across 3 Options (2 total question(s)/request(s)).",
          options: [1, 2, 3].map((index) => ({
            index,
            passed: index !== 2,
            answered: index === 2 ? 1 : 2,
            total: 2,
            unanswered: index === 2 ? [2] : [],
            issues:
              index === 2
                ? [
                    {
                      code: "unanswered_question",
                      message: "Option 2 does not answer question 2.",
                    },
                  ]
                : [],
          })),
        },
      },
    });
    const api = makeApi({
      generateReplyDraft: vi.fn().mockResolvedValue({
        status: "generated",
        draft: failedDraft,
        snapshot: makeSnapshot([failedDraft], failedDraft.id),
      } satisfies ReplyDraftOutcome),
    });
    const user = userEvent.setup();
    render(<ReplyScreen api={api} />);
    await screen.findByTestId("reply-draft-button");
    await user.click(screen.getByTestId("reply-draft-button"));

    const indicator = await screen.findByTestId("reply-coverage-indicator");
    expect(indicator).toHaveAttribute("data-passed", "false");
    expect(indicator).toHaveTextContent("Some questions unanswered (1/2 answered)");
    expect(screen.getByTestId("reply-coverage-option-2")).toHaveTextContent(
      "does not answer question 2",
    );
    expect(screen.getByTestId("reply-coverage-option-2")).toHaveTextContent(
      "Question 2: send the signed copy to <EMAIL_1>",
    );
    expect(screen.getByTestId("reply-option-unanswered-2")).toHaveTextContent(
      "Question 2: send the signed copy to <EMAIL_1>",
    );
    expect(screen.getByTestId("reply-draft-unresolved-line")).toHaveTextContent(
      "Unresolved after 2 fix round(s)",
    );
    expect(screen.getByTestId("reply-draft-check-summary")).toHaveTextContent(
      "Fix-and-recheck rounds: 2 · AI writing runs: 3",
    );
  });

  it("handles loading, empty, invalid, failure, request-error, load-error, and suggestion error states", async () => {
    // Empty no-intake state.
    const emptyApi = makeApi({
      getIntake: vi.fn().mockResolvedValue({
        status: "empty",
        message: "No reply intake yet.",
      } satisfies ReplyOutcome),
    });
    const { unmount } = render(<ReplyScreen api={emptyApi} />);
    expect(await screen.findByTestId("reply-draft-empty")).toHaveTextContent(
      "Hide personal details and analyze an incoming email first",
    );
    expect(screen.queryByTestId("reply-draft-button")).toBeNull();
    unmount();

    // Loading -> invalid -> failure -> request error on Draft reply.
    const pending = deferred<ReplyDraftOutcome>();
    const generate = vi
      .fn()
      .mockReturnValueOnce(pending.promise)
      .mockResolvedValueOnce({
        status: "invalid",
        field: "language",
        message: "Choose a supported reply language.",
      } satisfies ReplyDraftOutcome)
      .mockResolvedValueOnce({
        status: "failure",
        code: "composer_limit",
        title: "Free usage limit reached",
        message: "The free limit was reached while drafting reply Options.",
        hint: "Switch to the NVIDIA NIM fallback profile in Settings.",
      } satisfies ReplyDraftOutcome)
      .mockRejectedValueOnce(new Error("command failed"));
    const api = makeApi({ generateReplyDraft: generate });
    const user = userEvent.setup();
    const { unmount: unmountErrors } = render(<ReplyScreen api={api} />);
    await screen.findByTestId("reply-draft-button");

    await user.click(screen.getByTestId("reply-draft-button"));
    expect(screen.getByTestId("reply-draft-generating")).toHaveTextContent(
      "style match, facts, and every question",
    );
    expect(screen.getByTestId("reply-draft-button")).toBeDisabled();
    pending.resolve({
      status: "generated",
      draft: makeReplyDraft(),
      snapshot: makeSnapshot(),
    });
    await screen.findByTestId("reply-draft-detail");

    await user.click(screen.getByTestId("reply-draft-button"));
    expect(await screen.findByTestId("reply-draft-invalid")).toHaveTextContent(
      "language: Choose a supported reply language.",
    );

    await user.click(screen.getByTestId("reply-draft-button"));
    const failure = await screen.findByTestId("reply-draft-error");
    expect(failure).toHaveAttribute("data-error-code", "composer_limit");
    expect(failure).toHaveTextContent("Free usage limit reached");
    expect(screen.getByTestId("reply-draft-error-hint")).toHaveTextContent(
      "Switch to the NVIDIA NIM fallback profile",
    );

    await user.click(screen.getByTestId("reply-draft-button"));
    expect(await screen.findByTestId("reply-draft-request-error")).toHaveTextContent(
      "command failed",
    );
    unmountErrors();

    // Suggestion preview failure and request error.
    const suggestionApi = makeSuggestionApi();
    const preview = vi
      .fn()
      .mockResolvedValueOnce({
        status: "failure",
        code: "workspace_missing",
        title: "Workspace not ready",
        message: "Workspace is missing.",
        hint: "Open a Workspace.",
      } satisfies ReplyQuestionSuggestionsOutcome)
      .mockRejectedValueOnce(new Error("preview boom"));
    const previewApi = makeApi({ previewQuestionSuggestions: preview });
    render(<ReplyScreen api={previewApi} suggestionApi={suggestionApi} />);
    const find = await screen.findByTestId("reply-suggestions-find");
    await user.click(find);
    expect(await screen.findByTestId("reply-suggestions-error")).toHaveTextContent(
      "Workspace not ready",
    );
    await user.click(find);
    expect(await screen.findByTestId("reply-suggestions-request-error")).toHaveTextContent(
      "preview boom",
    );
  });

  it("offers one-click switch to the NVIDIA NIM fallback on reply-draft free limit and retries on NIM", async () => {
    const draft = makeReplyDraft();
    const generateReplyDraft = vi
      .fn()
      .mockResolvedValueOnce({
        status: "failure",
        code: "composer_limit",
        title: "Free usage limit reached",
        message: "OpenCode's free model usage limit was reached while drafting reply Options.",
        hint: "Switch to the NVIDIA NIM fallback profile with one click.",
        canSwitchToFallback: true,
      } satisfies ReplyDraftOutcome)
      .mockResolvedValueOnce({
        status: "generated",
        draft,
        snapshot: makeSnapshot([draft], draft.id),
      } satisfies ReplyDraftOutcome);
    invokeMock.mockResolvedValueOnce({
      profiles: [],
      activeProfileId: "nvidia-nim",
      nimKeySaved: true,
    });
    const api = makeApi({ generateReplyDraft });
    const user = userEvent.setup();
    render(<ReplyScreen api={api} />);
    await screen.findByTestId("reply-draft-button");
    await user.click(screen.getByTestId("reply-draft-button"));
    await screen.findByTestId("reply-draft-error");
    await user.click(screen.getByRole("button", { name: "Switch to NVIDIA NIM fallback" }));
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith("set_active_profile", {
        profileId: "nvidia-nim",
      }),
    );
    expect(screen.queryByTestId("reply-draft-error")).not.toBeInTheDocument();
    await user.click(screen.getByTestId("reply-draft-button"));
    expect(await screen.findByTestId("reply-draft-detail")).toBeInTheDocument();
    expect(generateReplyDraft).toHaveBeenCalledTimes(2);
  });

  it("shows saved reply Draft load error with retry", async () => {
    const api = makeApi({
      getDraftSnapshot: vi
        .fn()
        .mockRejectedValueOnce(new Error("snapshot boom"))
        .mockResolvedValueOnce(makeSnapshot([makeReplyDraft()], "draft_reply_1")),
    });
    const user = userEvent.setup();
    render(<ReplyScreen api={api} />);
    expect(await screen.findByTestId("reply-draft-load-error")).toHaveTextContent(
      "snapshot boom",
    );
    await user.click(screen.getByRole("button", { name: "Try again" }));
    expect(await screen.findByTestId("reply-draft-item-draft_reply_1")).toBeInTheDocument();
  });
});
