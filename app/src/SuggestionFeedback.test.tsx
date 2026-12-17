import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import SuggestionFeedbackPanel from "./SuggestionFeedbackPanel";
import type { SuggestionFeedbackApi } from "./suggestionFeedbackApi";
import type {
  AnswerBankSnapshot,
  AnswerSuggestionView,
  DraftSuggestionsOutcome,
  DraftSuggestionsView,
  SuggestionFeedbackOutcome,
  SuggestionFeedbackResultView,
  SuggestionValueView,
} from "./types";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

function makeValue(overrides: Partial<SuggestionValueView> = {}): SuggestionValueView {
  return {
    value: "within 3 weeks",
    count: 2,
    firstUsed: "2026-09-10T09:30:00+00:00",
    lastUsed: "2026-11-20T09:30:00+00:00",
    recipientAliases: ["rcpt_client_a"],
    recipientCategories: ["client"],
    sourceIds: ["src_outlook_0001"],
    usedWithRecipient: true,
    fromOtherRecipients: false,
    outdated: false,
    outdatedNote: null,
    mostRecent: true,
    ...overrides,
  };
}

function makeSuggestion(overrides: Partial<AnswerSuggestionView> = {}): AnswerSuggestionView {
  const entryId = overrides.entryId ?? "ans_en_durations_1";
  const topic = overrides.topic ?? "durations";
  return {
    entryId,
    topic,
    topicLabel: overrides.topicLabel ?? "Durations",
    lang: "en",
    sensitivity: overrides.sensitivity ?? "LOW",
    answerPattern: overrides.answerPattern ?? "I will deliver the report <DURATION>",
    source: overrides.source ?? "same_recipient",
    label: overrides.label ?? "same recipient",
    fromOtherRecipients: false,
    patternLevel: true,
    timesUsed: 3,
    firstUsed: "2026-01-10T09:30:00+00:00",
    lastUsed: "2026-11-20T09:30:00+00:00",
    recipientCategories: ["client"],
    recipientAliases: ["rcpt_client_a"],
    sourceIds: ["src_outlook_0001"],
    outdated: false,
    outdatedNote: null,
    changed: false,
    change: null,
    changeNote: null,
    values: [
      makeValue(),
      makeValue({
        value: "within 5 weeks",
        count: 1,
        firstUsed: "2026-01-10T09:30:00+00:00",
        lastUsed: "2026-01-10T09:30:00+00:00",
        mostRecent: false,
      }),
    ],
    score: 3,
    ...overrides,
  };
}

function makeView(overrides: Partial<DraftSuggestionsView> = {}): DraftSuggestionsView {
  return {
    language: "en",
    recipient: "rcpt_client_a",
    suggestions: [],
    historyLine: null,
    history: [],
    note: null,
    ...overrides,
  };
}

function makeSnapshot(): AnswerBankSnapshot {
  return {
    workspacePath: "D:\\EmailWorkspace",
    hasBank: true,
    bankPath: "profile/answer_bank.jsonl",
    statePath: "profile/answer_bank_state.json",
    generatedAt: "2026-12-15T00:00:00Z",
    updatedAt: "2026-12-20T10:00:00Z",
    problem: null,
    entries: [],
    summary: [],
    counts: { entries: 2, low: 1, masked: 1, values: 3 },
    neverStoreSkipped: 0,
    languages: { en: 2 },
    policy: {},
  };
}

function makeFeedbackResult(
  overrides: Partial<SuggestionFeedbackResultView> = {},
): SuggestionFeedbackResultView {
  return {
    action: "suggestion_feedback",
    summary:
      "Suggestion feedback: accepted 1 value(s) (count/recency raised) · recorded 1 value change(s) · rejected 1 topic rejection(s); rank lowered for quotes_prices.",
    snapshotPath: "profile/history/20261220T100000Z",
    changelogPath: "profile/CHANGELOG.md",
    feedbackPath: "feedback/suggestion_feedback.jsonl",
    language: "en",
    recipient: "rcpt_client_a",
    counts: {
      accepted: 1,
      custom: 0,
      changes: 1,
      totalAccepted: 2,
      rejections: 1,
      neverStoreRejected: 0,
      rejectedCustom: 0,
      entriesUpdated: 2,
    },
    acceptedValues: [],
    changes: [
      {
        entryId: "ans_en_durations_1",
        topic: "durations",
        from: "within 5 weeks",
        to: "within 2 weeks",
        date: "2026-12-20T10:00:00Z",
      },
    ],
    rejections: [
      {
        topic: "quotes_prices",
        lang: "en",
        count: 3,
        lastRejectedAt: "2026-12-20T10:00:00Z",
        rankPenalty: 0.25,
        rankLowered: true,
      },
    ],
    rejectedCustom: [],
    ...overrides,
  };
}

function makeApi(overrides: Partial<SuggestionFeedbackApi> = {}): SuggestionFeedbackApi {
  return {
    preview: vi.fn(async () => ({ status: "suggested", view: makeView() }) as DraftSuggestionsOutcome),
    record: vi.fn(
      async () =>
        ({
          status: "applied",
          result: makeFeedbackResult(),
          snapshot: makeSnapshot(),
        }) satisfies SuggestionFeedbackOutcome,
    ),
    ...overrides,
  };
}

async function fillAndLoad(user: ReturnType<typeof userEvent.setup>) {
  await user.type(screen.getByTestId("feedback-recipient"), "rcpt_client_a");
  await user.type(screen.getByTestId("feedback-context"), "delivery report timeline");
  await user.click(screen.getByTestId("feedback-load"));
}

describe("SuggestionFeedbackPanel", () => {
  it("shows loading, empty, and error states", async () => {
    const user = userEvent.setup();
    let resolvePreview: (value: DraftSuggestionsOutcome) => void = () => {};
    const pending = new Promise<DraftSuggestionsOutcome>((resolve) => {
      resolvePreview = resolve;
    });
    const api = makeApi({ preview: vi.fn(() => pending) });
    const { unmount } = render(<SuggestionFeedbackPanel api={api} />);
    expect(screen.getByRole("heading", { name: "Feedback on suggested answers" })).toBeInTheDocument();
    expect(screen.queryByText(/Stage \d/)).not.toBeInTheDocument();
    expect(screen.getByTestId("feedback-intro-details")).not.toHaveAttribute("open");
    expect(screen.getByTestId("feedback-load")).toBeDisabled();
    await fillAndLoad(user);
    expect(api.preview).toHaveBeenCalledWith("en", "rcpt_client_a", "delivery report timeline");
    expect(screen.getByTestId("feedback-loading")).toBeInTheDocument();
    expect(screen.getByTestId("feedback-load")).toHaveAttribute("aria-busy", "true");
    resolvePreview({ status: "suggested", view: makeView({ suggestions: [] }) });
    expect(await screen.findByTestId("feedback-empty")).toBeInTheDocument();
    unmount();

    const failureApi = makeApi({
      preview: vi.fn(
        async (): Promise<DraftSuggestionsOutcome> => ({
          status: "failure",
          code: "answer_bank_missing",
          title: "No Answer Bank entries yet",
          message: "Extract the Answer Bank first.",
          hint: "Open Answer bank.",
        }),
      ),
    });
    const second = render(<SuggestionFeedbackPanel api={failureApi} />);
    await fillAndLoad(user);
    expect(await screen.findByTestId("feedback-preview-error")).toHaveAttribute(
      "data-error-code",
      "answer_bank_missing",
    );
    expect(second.getByText("Extract the Answer Bank first.")).toBeInTheDocument();
    second.unmount();

    const rejectionApi = makeApi({
      preview: vi.fn(async () => {
        throw new Error("backend unavailable");
      }),
    });
    render(<SuggestionFeedbackPanel api={rejectionApi} />);
    await fillAndLoad(user);
    expect(await screen.findByTestId("feedback-request-error")).toHaveTextContent(
      "backend unavailable",
    );
  });

  it("records accept, reject-topic, and change feedback with one-line summary", async () => {
    const user = userEvent.setup();
    const suggestions = [
      makeSuggestion({
        changed: true,
        changeNote: "Value changed from 'within 5 weeks' to 'within 3 weeks'.",
      }),
      makeSuggestion({
        entryId: "ans_en_quotes_2",
        topic: "quotes_prices",
        topicLabel: "Quotes / prices",
        sensitivity: "MASKED",
        answerPattern: "The quote is <AMOUNT_1>",
        values: [makeValue({ value: "<AMOUNT_1>", count: 1, mostRecent: true })],
      }),
    ];
    const record = vi.fn(
      async () =>
        ({
          status: "applied",
          result: makeFeedbackResult(),
          snapshot: makeSnapshot(),
        }) satisfies SuggestionFeedbackOutcome,
    );
    const api = makeApi({
      preview: vi.fn(
        async (): Promise<DraftSuggestionsOutcome> => ({
          status: "suggested",
          view: makeView({ suggestions }),
        }),
      ),
      record,
    });
    render(<SuggestionFeedbackPanel api={api} />);
    await fillAndLoad(user);
    expect(await screen.findByTestId("feedback-preview")).toBeInTheDocument();
    expect(screen.getByTestId("feedback-change-note-ans_en_durations_1")).toHaveTextContent(
      "Value changed",
    );
    // MASKED value is shown as a placeholder only.
    expect(screen.getByTestId("feedback-suggestion-ans_en_quotes_2")).toHaveTextContent(
      "<AMOUNT_1>",
    );
    expect(screen.getByTestId("feedback-submit")).toBeDisabled();

    await user.click(screen.getByTestId("feedback-accept-ans_en_durations_1-0"));
    expect(screen.getByTestId("feedback-accept-ans_en_durations_1-0")).toHaveAttribute(
      "aria-pressed",
      "true",
    );
    await user.click(screen.getByTestId("feedback-reject-ans_en_quotes_2"));
    expect(screen.getByTestId("feedback-reject-ans_en_quotes_2")).toHaveAttribute(
      "aria-pressed",
      "true",
    );
    await user.selectOptions(
      screen.getByTestId("feedback-change-from-ans_en_durations_1"),
      "within 5 weeks",
    );
    await user.type(
      screen.getByTestId("feedback-change-to-ans_en_durations_1"),
      "within 2 weeks",
    );
    const submit = screen.getByTestId("feedback-submit");
    expect(submit).toBeEnabled();
    await user.click(submit);

    await waitFor(() => expect(record).toHaveBeenCalledTimes(1));
    const input = (record.mock.calls[0] as unknown[])[0] as {
      language: string;
      recipient: string;
      selected: Array<{ entryId: string; topic: string; value: string }>;
      rejected: Array<{ entryId: string; topic: string }>;
      changes: Array<{ entryId: string; topic: string; from: string; toText: string }>;
    };
    expect(input.language).toBe("en");
    expect(input.recipient).toBe("rcpt_client_a");
    expect(input.selected).toEqual([
      expect.objectContaining({
        entryId: "ans_en_durations_1",
        topic: "durations",
        value: "within 3 weeks",
        sensitivity: "LOW",
      }),
    ]);
    expect(input.rejected).toEqual([
      { entryId: "ans_en_quotes_2", topic: "quotes_prices", lang: "en" },
    ]);
    expect(input.changes).toEqual([
      {
        entryId: "ans_en_durations_1",
        topic: "durations",
        from: "within 5 weeks",
        toText: "within 2 weeks",
      },
    ]);

    const applied = await screen.findByTestId("feedback-applied");
    expect(applied).toHaveTextContent("Suggestion feedback:");
    expect(screen.getByTestId("feedback-summary")).toHaveTextContent("rank lowered");
    expect(screen.getByTestId("feedback-changes")).toHaveTextContent("within 5 weeks");
    expect(screen.getByTestId("feedback-changes")).toHaveTextContent("within 2 weeks");
    expect(screen.getByTestId("feedback-applied-details")).not.toHaveAttribute("open");
    expect(screen.getByTestId("feedback-rejections")).toHaveTextContent("rank lowered");
    expect(screen.getByTestId("feedback-updated-snapshot")).toHaveTextContent("shown normally");
    // Selection cleared after apply.
    expect(screen.getByTestId("feedback-accept-ans_en_durations_1-0")).toHaveAttribute(
      "aria-pressed",
      "false",
    );
  });

  it("shows record failure and invalid outcomes safely", async () => {
    const user = userEvent.setup();
    const suggestions = [makeSuggestion()];
    const api = makeApi({
      preview: vi.fn(
        async (): Promise<DraftSuggestionsOutcome> => ({
          status: "suggested",
          view: makeView({ suggestions }),
        }),
      ),
      record: vi
        .fn()
        .mockResolvedValueOnce({
          status: "invalid",
          field: "recipient",
          message: "Enter a recipient.",
        } satisfies SuggestionFeedbackOutcome)
        .mockResolvedValueOnce({
          status: "failure",
          code: "unknown_entry",
          title: "Answer Bank entry not found",
          message: "Reload the suggestions.",
          hint: "Try again.",
        } satisfies SuggestionFeedbackOutcome),
    });
    render(<SuggestionFeedbackPanel api={api} />);
    await fillAndLoad(user);
    await screen.findByTestId("feedback-preview");
    await user.click(screen.getByTestId("feedback-accept-ans_en_durations_1-0"));
    await user.click(screen.getByTestId("feedback-submit"));
    expect(await screen.findByTestId("feedback-invalid")).toHaveTextContent("recipient");
    await user.click(screen.getByTestId("feedback-submit"));
    expect(await screen.findByTestId("feedback-error")).toHaveAttribute(
      "data-error-code",
      "unknown_entry",
    );
  });
});
