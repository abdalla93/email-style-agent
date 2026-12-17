import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { invoke } from "@tauri-apps/api/core";
import App from "./App";
import AnswerBankScreen from "./AnswerBankScreen";
import type { AnswerBankApi } from "./answerBankApi";
import type {
  AnswerBankOutcome,
  AnswerBankSnapshot,
  FreeModelProfile,
  SetupSnapshot,
  SuggestionOutcome,
} from "./types";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

const invokeMock = vi.mocked(invoke);
const NOW = "2026-12-15T10:00:00Z";

function makeSnapshot(overrides: Partial<AnswerBankSnapshot> = {}): AnswerBankSnapshot {
  return {
    workspacePath: "D:\\EmailWorkspace",
    hasBank: true,
    bankPath: "profile/answer_bank.jsonl",
    statePath: "profile/answer_bank_state.json",
    generatedAt: NOW,
    updatedAt: NOW,
    problem: null,
    entries: [
      {
        id: "ans_en_durations_1111111111",
        topic: "durations",
        topicLabel: "Durations",
        lang: "en",
        answerPattern: "I will deliver the report <DURATION>",
        valuesSeen: [
          {
            value: "within 3 weeks",
            count: 2,
            firstUsed: "2026-09-10T09:30:00+00:00",
            lastUsed: "2026-11-20T09:30:00+00:00",
            recipientAliases: ["rcpt_client_a"],
            recipientCategories: ["client"],
            sourceIds: ["src_outlook_0001"],
          },
        ],
        lastUsed: "2026-11-20T09:30:00+00:00",
        firstUsed: "2026-09-10T09:30:00+00:00",
        recipientCategories: ["client"],
        recipientAliases: ["rcpt_client_a"],
        sourceIds: ["src_outlook_0001"],
        sensitivity: "LOW",
        count: 2,
        classSource: "policy",
        sensitivityHistory: [],
      },
      {
        id: "ans_en_quotes_prices_2222222222",
        topic: "quotes_prices",
        topicLabel: "Quotes / prices",
        lang: "en",
        answerPattern: "The quote for the project is <AMOUNT_1>",
        valuesSeen: [
          {
            value: "<AMOUNT_1>",
            count: 1,
            firstUsed: "2026-09-10T09:30:00+00:00",
            lastUsed: "2026-09-10T09:30:00+00:00",
            recipientAliases: ["rcpt_client_a"],
            recipientCategories: ["client"],
            sourceIds: ["src_outlook_0001"],
          },
        ],
        lastUsed: "2026-09-10T09:30:00+00:00",
        firstUsed: "2026-09-10T09:30:00+00:00",
        recipientCategories: ["client"],
        recipientAliases: ["rcpt_client_a"],
        sourceIds: ["src_outlook_0001"],
        sensitivity: "MASKED",
        count: 1,
        classSource: "policy",
        sensitivityHistory: [],
      },
      {
        id: "ans_ar_durations_3333333333",
        topic: "durations",
        topicLabel: "Durations",
        lang: "ar",
        answerPattern: "سنقوم بالتسليم <DURATION>",
        valuesSeen: [
          {
            value: "خلال 3 أسابيع",
            count: 1,
            firstUsed: "2026-11-01T09:30:00+00:00",
            lastUsed: "2026-11-01T09:30:00+00:00",
            recipientAliases: ["rcpt_ar_client"],
            recipientCategories: ["client"],
            sourceIds: ["src_outlook_0001"],
          },
        ],
        lastUsed: "2026-11-01T09:30:00+00:00",
        firstUsed: "2026-11-01T09:30:00+00:00",
        recipientCategories: ["client"],
        recipientAliases: ["rcpt_ar_client"],
        sourceIds: ["src_outlook_0001"],
        sensitivity: "LOW",
        count: 1,
        classSource: "policy",
        sensitivityHistory: [],
      },
    ],
    summary: [
      {
        entryId: "ans_en_durations_1111111111",
        topic: "durations",
        topicLabel: "Durations",
        lang: "en",
        count: 2,
        sensitivity: "LOW",
      },
      {
        entryId: "ans_en_quotes_prices_2222222222",
        topic: "quotes_prices",
        topicLabel: "Quotes / prices",
        lang: "en",
        count: 1,
        sensitivity: "MASKED",
      },
      {
        entryId: "ans_ar_durations_3333333333",
        topic: "durations",
        topicLabel: "Durations",
        lang: "ar",
        count: 1,
        sensitivity: "LOW",
      },
    ],
    counts: { entries: 3, low: 2, masked: 1, values: 3 },
    neverStoreSkipped: 2,
    languages: { en: 2, ar: 1 },
    policy: {
      LOW: ["durations", "policies", "availability habits"],
      MASKED: ["money amounts", "absolute dates/deadlines", "people/org names"],
      "NEVER STORE": ["IBAN", "card numbers", "IDs", "passwords"],
    },
    ...overrides,
  };
}

function emptySnapshot(): AnswerBankSnapshot {
  return makeSnapshot({
    hasBank: false,
    generatedAt: null,
    updatedAt: null,
    entries: [],
    summary: [],
    counts: { entries: 0, low: 0, masked: 0, values: 0 },
    neverStoreSkipped: 0,
    languages: {},
  });
}

function extractedOutcome(snapshot: AnswerBankSnapshot): AnswerBankOutcome {
  return {
    status: "extracted",
    result: {
      action: "extract",
      generatedAt: NOW,
      updatedAt: NOW,
      counts: snapshot.counts,
      neverStoreSkipped: snapshot.neverStoreSkipped,
      languages: snapshot.languages,
      entryId: null,
      sensitivity: null,
      factsMigrated: null,
      factsRemoved: null,
    },
    snapshot,
  };
}

function updatedSnapshot(): AnswerBankSnapshot {
  const base = makeSnapshot();
  return makeSnapshot({
    updatedAt: "2026-12-15T11:00:00Z",
    entries: base.entries.map((entry) =>
      entry.id === "ans_en_durations_1111111111"
        ? {
            ...entry,
            sensitivity: "MASKED",
            classSource: "user",
            answerPattern: "I will deliver the report <MASKED_1>",
            valuesSeen: [
              {
                ...entry.valuesSeen[0],
                value: "<MASKED_1>",
              },
            ],
            sensitivityHistory: [
              { from: "LOW", to: "MASKED", at: "2026-12-15T11:00:00Z" },
            ],
          }
        : entry,
    ),
    summary: base.summary.map((row) =>
      row.entryId === "ans_en_durations_1111111111"
        ? { ...row, sensitivity: "MASKED" }
        : row,
    ),
    counts: { entries: 3, low: 1, masked: 2, values: 3 },
  });
}

function updatedOutcome(): AnswerBankOutcome {
  const snapshot = updatedSnapshot();
  return {
    status: "updated",
    result: {
      action: "set-class",
      generatedAt: NOW,
      updatedAt: "2026-12-15T11:00:00Z",
      counts: snapshot.counts,
      neverStoreSkipped: snapshot.neverStoreSkipped,
      languages: snapshot.languages,
      entryId: "ans_en_durations_1111111111",
      sensitivity: "MASKED",
      factsMigrated: 2,
      factsRemoved: null,
    },
    snapshot,
  };
}

function suggestionOutcome(): SuggestionOutcome {
  const suggestions = [
    {
      entryId: "ans_en_policies_4444444444",
      topic: "policies",
      topicLabel: "Policies",
      lang: "en",
      sensitivity: "LOW",
      answerPattern: "Our policy is no refunds after delivery.",
      source: "other_recipients",
      label: "from other recipients",
      fromOtherRecipients: true,
      patternLevel: true,
      timesUsed: 2,
      firstUsed: "2026-09-10T09:30:00+00:00",
      lastUsed: "2026-11-20T09:30:00+00:00",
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
          value: "Our policy is no refunds after delivery.",
          count: 2,
          firstUsed: "2026-09-10T09:30:00+00:00",
          lastUsed: "2026-11-20T09:30:00+00:00",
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
      score: 2,
    },
    {
      entryId: "ans_en_durations_1111111111",
      topic: "durations",
      topicLabel: "Durations",
      lang: "en",
      sensitivity: "MASKED",
      answerPattern: "The quote for the project is <AMOUNT_1>",
      source: "same_recipient",
      label: "same recipient",
      fromOtherRecipients: false,
      patternLevel: true,
      timesUsed: 3,
      firstUsed: "2025-01-10T09:30:00+00:00",
      lastUsed: "2025-02-20T09:30:00+00:00",
      recipientCategories: ["client"],
      recipientAliases: ["rcpt_client_a"],
      sourceIds: ["src_outlook_0001"],
      outdated: true,
      outdatedNote: "may be outdated",
      changed: true,
      change: {
        from: "within 5 weeks",
        to: "within 3 weeks",
        date: "2026-09-10T09:30:00+00:00",
      },
      changeNote:
        "Value changed from 'within 5 weeks' to 'within 3 weeks' on 2026-09-10T09:30:00+00:00; the most recent value is shown first.",
      values: [
        {
          value: "<AMOUNT_1>",
          count: 1,
          firstUsed: "2025-01-10T09:30:00+00:00",
          lastUsed: "2025-02-20T09:30:00+00:00",
          recipientAliases: ["rcpt_client_a"],
          recipientCategories: ["client"],
          sourceIds: ["src_outlook_0001"],
          usedWithRecipient: true,
          fromOtherRecipients: false,
          outdated: true,
          outdatedNote: "may be outdated",
          mostRecent: true,
        },
      ],
      score: 1.5,
    },
  ];
  return {
    status: "suggested",
    result: {
      status: "ok",
      lang: "en",
      query: "quote project price",
      recipient: "rcpt_client_a",
      k: 5,
      count: suggestions.length,
      candidates: 2,
      suggestions,
    },
  };
}

const freeProfile: FreeModelProfile = {
  id: "opencode-free",
  displayName: "OpenCode Free — DeepSeek V4.1 Flash",
  provider: "OpenCode",
  model: "opencode/deepseek-v4.1-flash-free",
  runtime: "OpenCode CLI",
  agent: "email-writer",
  priceNote: "$0 while free (limited time)",
  contextNote: "200K context · zero-retention provider",
  summary: "Writer-only free model.",
  isDefault: true,
};

const completedWorkspace: SetupSnapshot = {
  os: { id: "windows", label: "Windows" },
  workspacePath: "D:\\EmailWorkspace",
  workspaceExists: true,
  setupComplete: true,
  problem: null,
  state: {
    stage: "complete",
    status: "completed",
    timestamp: "2026-12-15T09:05:00Z",
    workspacePath: "D:\\EmailWorkspace",
    displayNames: { latin: "Mira Hanna", arabic: "ميرا حنا" },
    addresses: ["mira@example.com"],
    syncOverride: false,
    syncRoot: null,
  },
};

beforeEach(() => {
  invokeMock.mockReset();
});

describe("AnswerBankScreen", () => {
  it("shows topics with counts, language, privacy handling, values/history, and Review step 2 summary", async () => {
    const api: AnswerBankApi = {
      getSnapshot: vi.fn().mockResolvedValue(makeSnapshot()),
      extract: vi.fn(),
      setSensitivity: vi.fn(),
      previewSuggestions: vi.fn(),
    };
    render(<AnswerBankScreen api={api} />);

    expect(await screen.findByTestId("answer-bank-table")).toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 1 })).toHaveTextContent("Saved answers");
    expect(screen.queryByText(/Stage \d|Safe Zone|Private Zone/i)).not.toBeInTheDocument();

    const lowRow = screen.getByTestId("answer-bank-row-ans_en_durations_1111111111");
    expect(within(lowRow).getByText("Durations")).toBeInTheDocument();
    expect(within(lowRow).getByText("English")).toBeInTheDocument();
    expect(within(lowRow).getAllByText("Show normally").length).toBeGreaterThan(0);
    expect(within(lowRow).getByText("within 3 weeks")).toBeInTheDocument();
    expect(within(lowRow).getByText(/2×/)).toBeInTheDocument();
    expect(within(lowRow).getByText(/rcpt_client_a/)).toBeInTheDocument();
    expect(within(lowRow).getByText(/src_outlook_0001/)).toBeInTheDocument();
    expect(within(lowRow).getByText(/First: 2026-09-10/)).toBeInTheDocument();
    expect(within(lowRow).getByText(/Shown normally/)).toBeInTheDocument();
    expect(
      screen.getByTestId("entry-provenance-ans_en_durations_1111111111"),
    ).not.toHaveAttribute("open");
    expect(screen.getByTestId("entry-details-ans_en_durations_1111111111")).not.toHaveAttribute(
      "open",
    );

    const maskedRow = screen.getByTestId("answer-bank-row-ans_en_quotes_prices_2222222222");
    expect(within(maskedRow).getByText("Quotes / prices")).toBeInTheDocument();
    expect(within(maskedRow).getAllByText("Show as hidden detail").length).toBeGreaterThan(0);
    expect(within(maskedRow).getByText("<AMOUNT_1>")).toBeInTheDocument();
    expect(
      within(maskedRow).getByText(/Shown as hidden detail — real values stay on this PC/),
    ).toBeInTheDocument();

    const summary = screen.getByTestId("checkpoint2-summary");
    expect(within(summary).getByText("Review step 2: Saved answers")).toBeInTheDocument();
    const summaryLow = within(summary).getByTestId(
      "checkpoint2-row-ans_en_durations_1111111111",
    );
    expect(within(summaryLow).getByText("Durations")).toBeInTheDocument();
    expect(within(summaryLow).getByText("2")).toBeInTheDocument();
    expect(within(summaryLow).getByText("Show normally")).toBeInTheDocument();
    expect(within(summaryLow).getByTestId("checkpoint2-details-ans_en_durations_1111111111"))
      .not.toHaveAttribute("open");
    const summaryMasked = within(summary).getByTestId(
      "checkpoint2-row-ans_en_quotes_prices_2222222222",
    );
    expect(within(summaryMasked).getByText("Quotes / prices")).toBeInTheDocument();
    expect(within(summaryMasked).getByText("1")).toBeInTheDocument();
    expect(within(summaryMasked).getByText("Show as hidden detail")).toBeInTheDocument();
    expect(within(summary).getByText("Arabic")).toBeInTheDocument();

    expect(screen.getByTestId("answer-bank-policy")).toHaveTextContent("Privacy handling");
    expect(screen.getByTestId("answer-bank-policy")).toHaveTextContent("Never save");
    expect(screen.getByTestId("answer-bank-policy")).toHaveTextContent("IBAN");
    expect(screen.getByTestId("answer-bank-updated")).toHaveTextContent(NOW);
  });

  it("extracts from the empty state and updates the snapshot", async () => {
    const populated = makeSnapshot();
    const api: AnswerBankApi = {
      getSnapshot: vi.fn().mockResolvedValue(emptySnapshot()),
      extract: vi.fn().mockResolvedValue(extractedOutcome(populated)),
      setSensitivity: vi.fn(),
      previewSuggestions: vi.fn(),
    };
    const user = userEvent.setup();
    render(<AnswerBankScreen api={api} />);

    expect(await screen.findByTestId("answer-bank-empty")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Find saved answers" }));

    await waitFor(() => expect(api.extract).toHaveBeenCalledTimes(1));
    expect(await screen.findByTestId("answer-bank-table")).toBeInTheDocument();
    expect(screen.getByTestId("answer-bank-result")).toHaveTextContent(
      "Saved 3 answers (2 shown normally, 1 shown as hidden detail; 2 never-save clause(s) skipped).",
    );
    expect(
      screen.getByRole("button", { name: "Find saved answers again" }),
    ).toBeInTheDocument();
    expect(screen.queryByTestId("answer-bank-empty")).not.toBeInTheDocument();
  });

  it("shows extraction failure and request error states", async () => {
    const api: AnswerBankApi = {
      getSnapshot: vi.fn().mockResolvedValue(emptySnapshot()),
      extract: vi
        .fn()
        .mockResolvedValueOnce({
          status: "failure",
          code: "no_emails",
          title: "No redacted Safe Zone emails found",
          message: "There are no redacted learning emails yet.",
          hint: "Run the pilot first.",
        })
        .mockRejectedValueOnce(new Error("ipc unavailable")),
      setSensitivity: vi.fn(),
      previewSuggestions: vi.fn(),
    };
    const user = userEvent.setup();
    render(<AnswerBankScreen api={api} />);
    await screen.findByTestId("answer-bank-empty");

    const button = screen.getByRole("button", { name: "Find saved answers" });
    await user.click(button);
    const error = await screen.findByTestId("answer-bank-error");
    expect(error).toHaveAttribute("data-error-code", "no_emails");
    expect(error).toHaveTextContent("No redacted Safe Zone emails found");
    expect(screen.getByTestId("answer-bank-error-hint")).toHaveTextContent(
      "Run the pilot first.",
    );

    await user.click(button);
    expect(await screen.findByTestId("answer-bank-request-error")).toHaveTextContent(
      "ipc unavailable",
    );
  });

  it("moves a topic between LOW and MASKED with the sensitivity-class editor", async () => {
    const updated = updatedOutcome();
    const api: AnswerBankApi = {
      getSnapshot: vi.fn().mockResolvedValue(makeSnapshot()),
      extract: vi.fn(),
      setSensitivity: vi.fn().mockResolvedValue(updated),
      previewSuggestions: vi.fn(),
    };
    const user = userEvent.setup();
    render(<AnswerBankScreen api={api} />);
    await screen.findByTestId("answer-bank-table");

    const select = screen.getByTestId("sensitivity-select-ans_en_durations_1111111111");
    await user.selectOptions(select, "MASKED");

    await waitFor(() =>
      expect(api.setSensitivity).toHaveBeenCalledWith(
        "ans_en_durations_1111111111",
        "MASKED",
      ),
    );
    expect(await screen.findByTestId("answer-bank-result")).toHaveTextContent(
      "Privacy handling changed to Show as hidden detail · 2 real detail(s) saved on this PC.",
    );
    const row = screen.getByTestId("answer-bank-row-ans_en_durations_1111111111");
    expect(within(row).getAllByText("Show as hidden detail").length).toBeGreaterThan(0);
    expect(within(row).getByText("<MASKED_1>")).toBeInTheDocument();
    expect(within(row).queryByText("within 3 weeks")).not.toBeInTheDocument();
    expect(within(row).getByText("Changed by you")).toBeInTheDocument();
    expect(
      within(screen.getByTestId("checkpoint2-row-ans_en_durations_1111111111")).getByText(
        "Show as hidden detail",
      ),
    ).toBeInTheDocument();
  });

  it("shows class-editor failures without changing the row", async () => {
    const api: AnswerBankApi = {
      getSnapshot: vi.fn().mockResolvedValue(makeSnapshot()),
      extract: vi.fn(),
      setSensitivity: vi.fn().mockResolvedValue({
        status: "failure",
        code: "unknown_entry",
        title: "Answer Bank entry not found",
        message: "That entry is gone.",
        hint: "Reload and try again.",
      }),
      previewSuggestions: vi.fn(),
    };
    const user = userEvent.setup();
    render(<AnswerBankScreen api={api} />);
    await screen.findByTestId("answer-bank-table");

    await user.selectOptions(
      screen.getByTestId("sensitivity-select-ans_en_durations_1111111111"),
      "MASKED",
    );
    const error = await screen.findByTestId("answer-bank-error");
    expect(error).toHaveAttribute("data-error-code", "unknown_entry");
    expect(error).toHaveTextContent("Answer Bank entry not found");
    const row = screen.getByTestId("answer-bank-row-ans_en_durations_1111111111");
    expect(within(row).getAllByText("Show normally").length).toBeGreaterThan(0);
    expect(within(row).getByText("within 3 weeks")).toBeInTheDocument();
  });

  it("previews suggestions with provenance labels, outdated flag, and change note", async () => {
    const api: AnswerBankApi = {
      getSnapshot: vi.fn().mockResolvedValue(makeSnapshot()),
      extract: vi.fn(),
      setSensitivity: vi.fn(),
      previewSuggestions: vi.fn().mockResolvedValue(suggestionOutcome()),
    };
    const user = userEvent.setup();
    render(<AnswerBankScreen api={api} />);
    await screen.findByTestId("answer-bank-table");

    await user.type(screen.getByTestId("suggestion-query"), "quote project price");
    await user.type(screen.getByTestId("suggestion-recipient"), "rcpt_client_a");
    await user.click(screen.getByTestId("suggestion-preview-button"));

    await waitFor(() =>
      expect(api.previewSuggestions).toHaveBeenCalledWith(
        "en",
        "quote project price",
        "rcpt_client_a",
      ),
    );
    expect(await screen.findByTestId("suggestion-result")).toHaveTextContent(
      "2 suggested answer(s) in English",
    );
    const suggestionDetails = screen.getByTestId("suggestion-result-details");
    expect(suggestionDetails).not.toHaveAttribute("open");
    expect(screen.getByTestId("suggestion-result")).toHaveTextContent("rcpt_client_a");
    expect(screen.getByTestId("suggestion-result")).toHaveTextContent("2 candidate(s)");
    const crossCard = screen.getByTestId("suggestion-ans_en_policies_4444444444");
    expect(within(crossCard).getByText("from other recipients")).toBeInTheDocument();
    expect(crossCard).toHaveTextContent("Our policy is no refunds after delivery.");
    expect(
      within(crossCard).getByText(/hidden for other recipients/),
    ).toBeInTheDocument();
    expect(screen.getByTestId("suggestion-details-ans_en_policies_4444444444"))
      .not.toHaveAttribute("open");
    const maskedCard = screen.getByTestId("suggestion-ans_en_durations_1111111111");
    expect(within(maskedCard).getByText("same recipient")).toBeInTheDocument();
    expect(within(maskedCard).getAllByText("Show as hidden detail").length).toBeGreaterThan(0);
    expect(within(maskedCard).getByText("<AMOUNT_1>")).toBeInTheDocument();
    expect(within(maskedCard).getAllByText("may be outdated").length).toBeGreaterThan(0);
    expect(
      within(maskedCard).getByTestId("suggestion-change-ans_en_durations_1111111111"),
    ).toHaveTextContent("within 5 weeks");
    expect(within(maskedCard).getByText(/Used 3×/)).toBeInTheDocument();
  });

  it("shows suggestion failure and request errors", async () => {
    const api: AnswerBankApi = {
      getSnapshot: vi.fn().mockResolvedValue(makeSnapshot()),
      extract: vi.fn(),
      setSensitivity: vi.fn(),
      previewSuggestions: vi
        .fn()
        .mockResolvedValueOnce({
          status: "failure",
          code: "invalid_query",
          title: "Enter a suggestion query",
          message: "The query is empty.",
          hint: "Type a context query.",
        })
        .mockRejectedValueOnce(new Error("preview ipc failed")),
    };
    const user = userEvent.setup();
    render(<AnswerBankScreen api={api} />);
    await screen.findByTestId("answer-bank-table");

    await user.click(screen.getByTestId("suggestion-preview-button"));
    const failure = await screen.findByTestId("suggestion-error");
    expect(failure).toHaveAttribute("data-error-code", "invalid_query");
    expect(failure).toHaveTextContent("Enter a suggestion query");

    await user.click(screen.getByTestId("suggestion-preview-button"));
    expect(await screen.findByTestId("suggestion-request-error")).toHaveTextContent(
      "preview ipc failed",
    );
  });

  it("shows a problem banner and retries a failed snapshot load", async () => {
    const api: AnswerBankApi = {
      getSnapshot: vi
        .fn()
        .mockRejectedValueOnce(new Error("snapshot offline"))
        .mockResolvedValueOnce(
          makeSnapshot({ problem: "1 Answer Bank line could not be read." }),
        ),
      extract: vi.fn(),
      setSensitivity: vi.fn(),
      previewSuggestions: vi.fn(),
    };
    const user = userEvent.setup();
    render(<AnswerBankScreen api={api} />);

    const loadError = await screen.findByTestId("answer-bank-load-error");
    expect(loadError).toHaveTextContent("snapshot offline");
    await user.click(screen.getByRole("button", { name: "Try again" }));

    expect(await screen.findByTestId("answer-bank-problem")).toHaveTextContent(
      "1 Answer Bank line could not be read.",
    );
    expect(screen.getByTestId("answer-bank-table")).toBeInTheDocument();
  });
});

describe("App Answer bank navigation", () => {
  it("opens the Answer bank screen from the sidebar and loads the snapshot", async () => {
    invokeMock.mockImplementation(((command: string) => {
      if (command === "get_free_model_profile") {
        return Promise.resolve(freeProfile);
      }
      if (command === "get_setup_snapshot") {
        return Promise.resolve(completedWorkspace);
      }
      if (command === "get_answer_bank_snapshot") {
        return Promise.resolve(makeSnapshot());
      }
      return Promise.resolve(null);
    }) as typeof invoke);
    const user = userEvent.setup();
    render(<App />);

    await user.click(await screen.findByRole("button", { name: "Saved answers" }));

    expect(await screen.findByTestId("answer-bank-screen")).toBeInTheDocument();
    expect(await screen.findByTestId("answer-bank-table")).toBeInTheDocument();
    expect(invokeMock).toHaveBeenCalledWith("get_answer_bank_snapshot");
  });
});
