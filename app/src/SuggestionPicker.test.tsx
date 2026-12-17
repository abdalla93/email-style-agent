import { useState } from "react";
import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { invoke } from "@tauri-apps/api/core";
import App from "./App";
import DraftScreen from "./DraftScreen";
import SuggestionPicker from "./SuggestionPicker";
import type { DraftApi } from "./draftApi";
import type { SuggestionApi } from "./suggestionApi";
import type {
  AcceptedSuggestion,
  AnswerSuggestionView,
  DraftOutcome,
  DraftSnapshot,
  DraftSuggestionsOutcome,
  DraftSuggestionsView,
  FreeModelProfile,
  SetupSnapshot,
  SuggestionAnswersOutcome,
} from "./types";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
const invokeMock = vi.mocked(invoke);

function makeSuggestion(
  overrides: Partial<AnswerSuggestionView> = {},
): AnswerSuggestionView {
  const entryId = overrides.entryId ?? "ans_en_durations_1";
  const topic = overrides.topic ?? "durations";
  return {
    entryId,
    topic,
    topicLabel: overrides.topicLabel ?? "Durations",
    lang: "en",
    sensitivity: "LOW",
    answerPattern: "I will deliver the report <DURATION>",
    source: "same_recipient",
    label: "same recipient",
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
      {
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
      },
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

function suggestedOutcome(
  view: Partial<DraftSuggestionsView> = {},
): DraftSuggestionsOutcome {
  return { status: "suggested", view: makeView(view) };
}

function makeSuggestionApi(
  overrides: Partial<SuggestionApi> = {},
): SuggestionApi {
  return {
    getSuggestions: vi.fn().mockResolvedValue(suggestedOutcome()),
    applyAnswers: vi.fn().mockResolvedValue({
      status: "applied",
      acceptedSuggestions: [],
      customAnswers: [],
      rejected: [],
      events: [],
      pendingPath: "feedback/pending.json",
    } satisfies SuggestionAnswersOutcome),
    ...overrides,
  };
}

function PickerHost({
  api,
  initialAccepted = [],
  language = "en",
  recipient = "rcpt_client_a",
  context = "Reply about the delivery report timeline",
}: {
  api: SuggestionApi;
  initialAccepted?: AcceptedSuggestion[];
  language?: string;
  recipient?: string;
  context?: string;
}) {
  const [accepted, setAccepted] = useState<AcceptedSuggestion[]>(initialAccepted);
  return (
    <>
      <SuggestionPicker
        api={api}
        seam={{
          language,
          recipient,
          context,
          acceptedSuggestions: accepted,
          setAcceptedSuggestions: setAccepted,
        }}
      />
      <pre data-testid="accepted-state">{JSON.stringify(accepted)}</pre>
    </>
  );
}

const profile: FreeModelProfile = {
  id: "opencode-free",
  displayName: "OpenCode Free — DeepSeek V4.1 Flash",
  provider: "OpenCode",
  model: "opencode/deepseek-v4.1-flash-free",
  runtime: "OpenCode CLI",
  agent: "email-writer",
  priceNote: "$0 while free",
  contextNote: "200K context",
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

function makeSnapshot(): DraftSnapshot {
  return {
    workspacePath: "D:\\EmailWorkspace",
    drafts: [],
    pendingDraftId: null,
    types: [
      { id: "payment", label: "Payment / invoice", languages: ["en"], thinLanguages: [] },
    ],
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

function makeDraftApi(overrides: Partial<DraftApi> = {}): DraftApi {
  return {
    getSnapshot: vi.fn().mockResolvedValue(makeSnapshot()),
    generate: vi.fn().mockResolvedValue({
      status: "failure",
      code: "composer_limit",
      title: "Free usage limit reached",
      message: "Limit reached.",
      hint: "Switch provider.",
    } satisfies DraftOutcome),
    ...overrides,
  };
}

beforeEach(() => {
  invokeMock.mockReset();
});

describe("SuggestionPicker", () => {
  it("renders at most 3 question groups and 5 options with provenance, history line, labels, and change/outdated notes", async () => {
    const suggestions: AnswerSuggestionView[] = [
      makeSuggestion({
        entryId: "ans_durations",
        topic: "durations",
        topicLabel: "Durations",
        changed: true,
        change: { from: "within 5 weeks", to: "within 3 weeks", date: "2026-09-10T09:30:00+00:00" },
        changeNote:
          "Value changed from 'within 5 weeks' to 'within 3 weeks' on 2026-09-10T09:30:00+00:00; the most recent value is shown first.",
        values: [
          {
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
          },
          {
            value: "within 5 weeks",
            count: 1,
            firstUsed: "2026-01-10T09:30:00+00:00",
            lastUsed: "2026-01-10T09:30:00+00:00",
            recipientAliases: ["rcpt_client_a"],
            recipientCategories: ["client"],
            sourceIds: ["src_outlook_0001"],
            usedWithRecipient: true,
            fromOtherRecipients: false,
            outdated: false,
            outdatedNote: null,
            mostRecent: false,
          },
        ],
      }),
      makeSuggestion({
        entryId: "ans_quote",
        topic: "quotes_prices",
        topicLabel: "Quotes / prices",
        sensitivity: "MASKED",
        answerPattern: "The quote for the project is <AMOUNT_1>",
        timesUsed: 1,
        values: [
          {
            value: "<AMOUNT_1>",
            count: 1,
            firstUsed: "2026-09-10T09:30:00+00:00",
            lastUsed: "2026-09-10T09:30:00+00:00",
            recipientAliases: ["rcpt_client_a"],
            recipientCategories: ["client"],
            sourceIds: ["src_outlook_0001"],
            usedWithRecipient: true,
            fromOtherRecipients: false,
            outdated: false,
            outdatedNote: null,
            mostRecent: true,
          },
        ],
      }),
      makeSuggestion({
        entryId: "ans_policy",
        topic: "policies",
        topicLabel: "Policies",
        source: "other_recipients",
        label: "from other recipients",
        fromOtherRecipients: true,
        recipientAliases: [],
        timesUsed: 2,
        outdated: true,
        outdatedNote: "may be outdated",
        values: [
          {
            value: "Our policy is no refunds after delivery",
            count: 2,
            firstUsed: "2025-01-01T09:30:00+00:00",
            lastUsed: "2025-01-01T09:30:00+00:00",
            recipientAliases: [],
            recipientCategories: ["client"],
            sourceIds: ["src_outlook_0001"],
            usedWithRecipient: false,
            fromOtherRecipients: true,
            outdated: true,
            outdatedNote: "may be outdated",
            mostRecent: true,
          },
          {
            value: "Our policy is no returns after delivery",
            count: 1,
            firstUsed: "2025-01-01T09:30:00+00:00",
            lastUsed: "2025-01-01T09:30:00+00:00",
            recipientAliases: [],
            recipientCategories: ["client"],
            sourceIds: ["src_outlook_0001"],
            usedWithRecipient: false,
            fromOtherRecipients: true,
            outdated: true,
            outdatedNote: "may be outdated",
            mostRecent: false,
          },
        ],
      }),
      makeSuggestion({
        entryId: "ans_reasons",
        topic: "reasons",
        topicLabel: "Reasons for declining or delaying",
        values: [
          {
            value: "because the team is busy",
            count: 1,
            firstUsed: "2026-09-10T09:30:00+00:00",
            lastUsed: "2026-09-10T09:30:00+00:00",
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
      }),
    ];
    const api = makeSuggestionApi({
      getSuggestions: vi.fn().mockResolvedValue(
        suggestedOutcome({
          suggestions,
          historyLine:
            "Previous with this recipient: 2026-11-20 durations (I will deliver the report <DURATION>)",
          history: [
            {
              date: "2026-11-20T09:30:00+00:00",
              topic: "durations",
              answerPattern: "I will deliver the report <DURATION>",
              emailId: "em_1",
              sourceId: "src_outlook_0001",
              sensitivity: "LOW",
            },
          ],
        }),
      ),
    });
    const user = userEvent.setup();
    render(<PickerHost api={api} />);
    expect(
      screen.getByRole("heading", { level: 3, name: "Suggested answers for missing details" }),
    ).toBeInTheDocument();
    expect(screen.getByTestId("suggestion-picker")).not.toHaveTextContent("Safe Zone");
    expect(screen.getByTestId("suggestion-picker")).not.toHaveTextContent("Answer Bank");
    expect(screen.getByTestId("suggestion-picker")).not.toHaveTextContent("Draft Request");
    expect(screen.getByRole("button", { name: "Find suggested answers" })).toBeInTheDocument();

    await user.click(screen.getByTestId("suggestion-find"));
    expect(await screen.findByTestId("suggestion-result")).toBeInTheDocument();
    expect(api.getSuggestions).toHaveBeenCalledWith(
      "en",
      "rcpt_client_a",
      "Reply about the delivery report timeline",
    );
    expect(screen.getByTestId("suggestion-history-line")).toHaveTextContent(
      "Previous with this recipient:",
    );
    // At most 3 question groups and at most 5 options.
    const groups = screen.getAllByTestId(/^suggestion-group-/);
    expect(groups).toHaveLength(3);
    expect(screen.queryByTestId("suggestion-group-reasons")).not.toBeInTheDocument();
    expect(screen.getAllByTestId(/^suggestion-option-(durations|quotes_prices|policies)-/)).toHaveLength(5);

    const durationGroup = screen.getByTestId("suggestion-group-durations");
    expect(durationGroup).toHaveAttribute("data-multiselect", "false");
    const radios = within(durationGroup).getAllByRole("radio");
    expect(radios).toHaveLength(2);
    expect(radios[0]).toHaveAccessibleName(/within 3 weeks/);
    expect(radios[0]).toHaveAccessibleName(/Used 2×/);
    expect(radios[0]).toHaveAccessibleName(/Last used 2026-11-20/);
    expect(radios[0]).toHaveAccessibleName(/Used for this relationship/);
    expect(within(durationGroup).getAllByText("Show normally").length).toBeGreaterThan(0);
    expect(screen.getByTestId("suggestion-option-description-durations-0")).not.toHaveTextContent(
      "same recipient",
    );
    expect(screen.getByTestId("suggestion-change-durations-0")).toHaveTextContent(
      "Value changed from 'within 5 weeks' to 'within 3 weeks'",
    );
    // Multi-select where sensible: policies uses checkboxes.
    const policyGroup = screen.getByTestId("suggestion-group-policies");
    expect(policyGroup).toHaveAttribute("data-multiselect", "true");
    expect(within(policyGroup).getAllByRole("checkbox")).toHaveLength(2);
    expect(within(policyGroup).getAllByText("Other relationships").length).toBeGreaterThan(0);
    expect(within(policyGroup).getAllByText("may be outdated").length).toBeGreaterThan(0);
    // A hidden answer shows only its hidden detail, never a real value.
    const quoteGroup = screen.getByTestId("suggestion-group-quotes_prices");
    const maskedRadio = within(quoteGroup).getByRole("radio", { name: /<AMOUNT_1>/ });
    expect(maskedRadio).toHaveAccessibleName(/Hidden detail only/);
    expect(within(quoteGroup).getByText("Show as hidden detail")).toBeInTheDocument();
    expect(within(quoteGroup).getByText("<AMOUNT_1>")).toBeInTheDocument();
    // Every question group always offers a custom answer.
    for (const group of groups) {
      expect(within(group).getByLabelText("Custom answer")).toBeInTheDocument();
    }
  });

  it("supports multi-select checkboxes and single-select radios, then applies selected and custom answers", async () => {
    const policies = makeSuggestion({
      entryId: "ans_policy",
      topic: "policies",
      topicLabel: "Policies",
      values: [
        {
          value: "No refunds after delivery",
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
        },
        {
          value: "Free cancellation within 24 hours",
          count: 1,
          firstUsed: "2026-09-10T09:30:00+00:00",
          lastUsed: "2026-10-20T09:30:00+00:00",
          recipientAliases: ["rcpt_client_a"],
          recipientCategories: ["client"],
          sourceIds: ["src_outlook_0001"],
          usedWithRecipient: true,
          fromOtherRecipients: false,
          outdated: false,
          outdatedNote: null,
          mostRecent: false,
        },
      ],
    });
    const durations = makeSuggestion({
      entryId: "ans_durations",
      topic: "durations",
      topicLabel: "Durations",
      changed: true,
      values: [
        {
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
        },
      ],
    });
    const customAccepted: AcceptedSuggestion = {
      entryId: "custom_en_policies_abc",
      topic: "policies",
      value: "Returns accepted within 14 days",
      source: "custom",
      sensitivity: "LOW",
    };
    const applied: SuggestionAnswersOutcome = {
      status: "applied",
      acceptedSuggestions: [
        {
          entryId: "ans_policy",
          topic: "policies",
          value: "No refunds after delivery",
          source: "same_recipient",
          sensitivity: "LOW",
        },
        {
          entryId: "ans_policy",
          topic: "policies",
          value: "Free cancellation within 24 hours",
          source: "same_recipient",
          sensitivity: "LOW",
        },
        customAccepted,
      ],
      customAnswers: [customAccepted],
      rejected: [{ topic: "contacts", reason: "never_store" }],
      events: [],
      pendingPath: "feedback/pending.json",
    };
    const api = makeSuggestionApi({
      getSuggestions: vi
        .fn()
        .mockResolvedValue(suggestedOutcome({ suggestions: [policies, durations] })),
      applyAnswers: vi.fn().mockResolvedValue(applied),
    });
    const user = userEvent.setup();
    render(<PickerHost api={api} />);

    await user.click(screen.getByTestId("suggestion-find"));
    await screen.findByTestId("suggestion-result");
    expect(screen.getByTestId("suggestion-apply")).toBeDisabled();

    const policyGroup = screen.getByTestId("suggestion-group-policies");
    const policyOne = within(policyGroup).getByRole("checkbox", {
      name: /No refunds after delivery/,
    });
    const policyTwo = within(policyGroup).getByRole("checkbox", {
      name: /Free cancellation within 24 hours/,
    });
    await user.click(policyOne);
    await user.click(policyTwo);
    expect(policyOne).toBeChecked();
    expect(policyTwo).toBeChecked();

    const durationGroup = screen.getByTestId("suggestion-group-durations");
    const durationRadio = within(durationGroup).getByRole("radio", {
      name: /within 3 weeks/,
    });
    await user.click(durationRadio);
    expect(durationRadio).toBeChecked();

    await user.type(
      within(policyGroup).getByLabelText("Custom answer"),
      "Returns accepted within 14 days",
    );
    expect(screen.getByTestId("suggestion-apply")).toBeEnabled();
    await user.click(screen.getByTestId("suggestion-apply"));

    expect(api.applyAnswers).toHaveBeenCalledWith({
      language: "en",
      recipient: "rcpt_client_a",
      selected: [
        {
          entryId: "ans_policy",
          topic: "policies",
          value: "No refunds after delivery",
          source: "same_recipient",
          sensitivity: "LOW",
        },
        {
          entryId: "ans_policy",
          topic: "policies",
          value: "Free cancellation within 24 hours",
          source: "same_recipient",
          sensitivity: "LOW",
        },
        {
          entryId: "ans_durations",
          topic: "durations",
          value: "within 3 weeks",
          source: "same_recipient",
          sensitivity: "LOW",
        },
      ],
      custom: [{ topic: "policies", text: "Returns accepted within 14 days" }],
    });
    expect(await screen.findByTestId("suggestion-applied")).toHaveTextContent(
      "Applied 3 answer(s)",
    );
    expect(screen.getByTestId("suggestion-applied")).not.toHaveTextContent(
      "feedback/pending.json",
    );
    expect(screen.getByTestId("suggestion-rejected")).toHaveTextContent("never save");
    expect(screen.getByTestId("suggestion-rejected")).toHaveTextContent("Never save");
    expect(screen.getByTestId("accepted-state")).toHaveTextContent(
      "Returns accepted within 14 days",
    );
  });

  it("applies picker answers to Draft generation through the DraftScreen seam", async () => {
    const suggestionApi = makeSuggestionApi({
      getSuggestions: vi.fn().mockResolvedValue(
        suggestedOutcome({
          suggestions: [
            makeSuggestion({
              entryId: "ans_durations",
              topic: "durations",
              values: [
                {
                  value: "within 2 weeks",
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
                },
              ],
            }),
          ],
          historyLine:
            "Previous with this recipient: 2026-11-20 durations (I will deliver the report <DURATION>)",
        }),
      ),
      applyAnswers: vi.fn().mockResolvedValue({
        status: "applied",
        acceptedSuggestions: [
          {
            entryId: "ans_durations",
            topic: "durations",
            value: "within 2 weeks",
            source: "same_recipient",
            sensitivity: "LOW",
          },
          {
            entryId: "custom_en_durations_xyz",
            topic: "durations",
            value: "within 6 weeks",
            source: "custom",
            sensitivity: "LOW",
          },
        ],
        customAnswers: [
          {
            entryId: "custom_en_durations_xyz",
            topic: "durations",
            value: "within 6 weeks",
            source: "custom",
            sensitivity: "LOW",
          },
        ],
        rejected: [],
        events: [],
        pendingPath: "feedback/pending.json",
      } satisfies SuggestionAnswersOutcome),
    });
    const draftApi = makeDraftApi();
    const user = userEvent.setup();
    render(
      <DraftScreen
        api={draftApi}
        renderSuggestions={(seam) => (
          <SuggestionPicker seam={seam} api={suggestionApi} />
        )}
      />,
    );
    await screen.findByTestId("draft-empty");
    expect(screen.getByTestId("suggestion-find")).toBeDisabled();
    await user.type(screen.getByLabelText("Relationship"), "rcpt_client_a");
    await user.type(
      screen.getByLabelText("What should the email say?"),
      "Tell the client the delivery schedule for next week.",
    );
    expect(screen.getByTestId("suggestion-find")).toBeEnabled();
    await user.click(screen.getByTestId("suggestion-find"));
    expect(await screen.findByTestId("suggestion-history-line")).toHaveTextContent(
      "Previous with this recipient:",
    );
    const group = screen.getByTestId("suggestion-group-durations");
    await user.click(within(group).getByRole("radio", { name: /within 2 weeks/ }));
    await user.type(
      within(group).getByLabelText("Custom answer"),
      "within 6 weeks",
    );
    await user.click(screen.getByTestId("suggestion-apply"));
    expect(await screen.findByTestId("suggestion-applied")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Generate 3 Options" }));
    expect(draftApi.generate).toHaveBeenCalledWith({
      type: "payment",
      language: "en",
      recipient: "rcpt_client_a",
      context: "Tell the client the delivery schedule for next week.",
      contextSendAsTyped: false,
      acceptedSuggestions: [
        {
          entryId: "ans_durations",
          topic: "durations",
          value: "within 2 weeks",
          source: "same_recipient",
          sensitivity: "LOW",
        },
        {
          entryId: "custom_en_durations_xyz",
          topic: "durations",
          value: "within 6 weeks",
          source: "custom",
          sensitivity: "LOW",
        },
      ],
    });
  });

  it("shows empty suggestions with the history line and handles find/apply error states", async () => {
    const emptyApi = makeSuggestionApi({
      getSuggestions: vi.fn().mockResolvedValue(
        suggestedOutcome({
          suggestions: [],
          historyLine:
            "Previous with this recipient: 2026-11-20 durations (I will deliver the report <DURATION>)",
          note: "No Answer Bank entries are available yet.",
        }),
      ),
    });
    const user = userEvent.setup();
    const { unmount } = render(<PickerHost api={emptyApi} />);
    await user.click(screen.getByTestId("suggestion-find"));
    expect(await screen.findByTestId("suggestion-empty")).toHaveTextContent(
      "No suggested answers for the missing details",
    );
    expect(screen.getByTestId("suggestion-history-line")).toHaveTextContent(
      "Previous with this recipient:",
    );
    expect(screen.getByTestId("suggestion-note")).toHaveTextContent(
      "No Answer Bank entries",
    );
    expect(screen.queryByTestId("suggestion-apply")).not.toBeInTheDocument();
    unmount();

    const failureApi = makeSuggestionApi({
      getSuggestions: vi
        .fn()
        .mockResolvedValueOnce({
          status: "failure",
          code: "timeout",
          title: "Suggestions timed out",
          message: "Pipeline timeout.",
          hint: "Try again.",
        } satisfies DraftSuggestionsOutcome)
        .mockResolvedValueOnce({
          status: "invalid",
          field: "context",
          message: "Describe what the email should say.",
        } satisfies DraftSuggestionsOutcome)
        .mockRejectedValueOnce(new Error("suggestion ipc offline")),
    });
    const failureRender = render(<PickerHost api={failureApi} />);
    await user.click(screen.getByTestId("suggestion-find"));
    const failure = await screen.findByTestId("suggestion-error");
    expect(failure).toHaveAttribute("data-error-code", "timeout");
    expect(failure).toHaveTextContent("Suggestions timed out");
    await user.click(screen.getByTestId("suggestion-find"));
    expect(await screen.findByTestId("suggestion-invalid")).toHaveTextContent(
      "context: Describe what the email should say.",
    );
    await user.click(screen.getByTestId("suggestion-find"));
    expect(await screen.findByTestId("suggestion-request-error")).toHaveTextContent(
      "suggestion ipc offline",
    );
    failureRender.unmount();

    const applyErrorApi = makeSuggestionApi({
      getSuggestions: vi.fn().mockResolvedValue(
        suggestedOutcome({
          suggestions: [makeSuggestion({ values: [makeSuggestion().values[0]] })],
        }),
      ),
      applyAnswers: vi
        .fn()
        .mockResolvedValueOnce({
          status: "failure",
          code: "store_failed",
          title: "Suggestion answers could not be saved",
          message: "Write failed.",
          hint: "Check folder.",
        } satisfies SuggestionAnswersOutcome)
        .mockResolvedValueOnce({
          status: "invalid",
          field: "custom",
          message: "Enter a custom answer.",
        } satisfies SuggestionAnswersOutcome)
        .mockRejectedValueOnce(new Error("apply ipc offline")),
    });
    render(<PickerHost api={applyErrorApi} />);
    await user.click(screen.getByTestId("suggestion-find"));
    await screen.findByTestId("suggestion-result");
    const applyButton = screen.getByTestId("suggestion-apply");
    const group = screen.getByTestId("suggestion-group-durations");
    await user.click(within(group).getByRole("radio", { name: /within 3 weeks/ }));
    await user.click(applyButton);
    const applyFailure = await screen.findByTestId("suggestion-apply-error");
    expect(applyFailure).toHaveAttribute("data-error-code", "store_failed");
    await user.click(applyButton);
    expect(await screen.findByTestId("suggestion-apply-invalid")).toHaveTextContent(
      "custom: Enter a custom answer.",
    );
    await user.click(applyButton);
    expect(
      await screen.findByTestId("suggestion-apply-request-error"),
    ).toHaveTextContent("apply ipc offline");
  });
});

describe("App Draft suggestions wiring", () => {
  it("renders the suggestion picker in the Draft screen and calls the suggestion commands", async () => {
    invokeMock.mockImplementation(((command: string, args?: Record<string, unknown>) => {
      if (command === "get_free_model_profile") {
        return Promise.resolve(profile);
      }
      if (command === "get_setup_snapshot") {
        return Promise.resolve(completedWorkspace);
      }
      if (command === "get_draft_snapshot") {
        return Promise.resolve(makeSnapshot());
      }
      if (command === "preview_draft_suggestions") {
        return Promise.resolve(
          suggestedOutcome({
            suggestions: [makeSuggestion()],
            historyLine: "Previous with this recipient: 2026-11-20 durations (<DURATION>)",
          }),
        );
      }
      if (command === "apply_draft_suggestion_answers") {
        return Promise.resolve({
          status: "applied",
          acceptedSuggestions: args
            ? [
                {
                  entryId: "ans_en_durations_1",
                  topic: "durations",
                  value: "within 3 weeks",
                  source: "same_recipient",
                  sensitivity: "LOW",
                },
              ]
            : [],
          customAnswers: [],
          rejected: [],
          events: [],
          pendingPath: "feedback/pending.json",
        } satisfies SuggestionAnswersOutcome);
      }
      return Promise.resolve(null);
    }) as typeof invoke);
    const user = userEvent.setup();
    render(<App />);
    await user.click(await screen.findByRole("button", { name: "Write an email" }));
    expect(await screen.findByTestId("draft-screen")).toBeInTheDocument();
    expect(screen.getByTestId("suggestion-picker")).toBeInTheDocument();
    await user.type(screen.getByLabelText("Relationship"), "rcpt_client_a");
    await user.type(
      screen.getByLabelText("What should the email say?"),
      "Reply about the delivery report timeline",
    );
    await user.click(screen.getByTestId("suggestion-find"));
    expect(await screen.findByTestId("suggestion-history-line")).toHaveTextContent(
      "Previous with this recipient:",
    );
    expect(invokeMock).toHaveBeenCalledWith("preview_draft_suggestions", {
      language: "en",
      recipient: "rcpt_client_a",
      context: "Reply about the delivery report timeline",
    });
  });
});
