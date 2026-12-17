import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { invoke } from "@tauri-apps/api/core";
import App from "./App";
import DraftScreen from "./DraftScreen";
import type { DraftApi } from "./draftApi";
import type {
  DraftOptionView,
  DraftOutcome,
  DraftSnapshot,
  DraftView,
  FreeModelProfile,
  SetupSnapshot,
} from "./types";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

const invokeMock = vi.mocked(invoke);
const SIG = "Best,\n<ME>\n<ORG_1>";

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason?: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

function makeOption(index: number, overrides: Partial<DraftOptionView> = {}): DraftOptionView {
  const labels = ["Short casual note", "Standard formal note", "Detailed note"];
  return {
    index,
    variationId: `payment__en__v${index}`,
    variationLabel: labels[index - 1],
    description: `${labels[index - 1]} description.`,
    subject: `Subject ${index}`,
    body: `Hi <PERSON_1>,\n\nOption ${index} body about the delivery schedule for next week.\n\n${SIG}`,
    signature: SIG,
    isExtrapolation: false,
    placeholders: ["<PERSON_1>", "<ME>", "<ORG_1>"],
    checks: {
      voicePassed: true,
      voiceIssues: [],
      factPassed: true,
      factIssues: [],
      placeholders: ["<PERSON_1>", "<ME>", "<ORG_1>"],
      passed: true,
    },
    ...overrides,
  };
}

function makeDraft(overrides: Partial<DraftView> = {}): DraftView {
  const id = overrides.id ?? "draft_20261215T120000Z_1";
  return {
    schema: 1,
    id,
    createdAt: "2026-12-15T12:00:00Z",
    mode: "draft",
    request: {
      type: "payment",
      language: "en",
      recipient: "client",
      recipientCategory: "client",
      recipientAlias: null,
      context:
        "Tell the client the invoice for <AMOUNT_1> is due <DATE_1> and cover the delivery schedule for next week.",
      contextSendAsTyped: false,
      contextRedacted: true,
      contextPlaceholders: ["<AMOUNT_1>", "<DATE_1>"],
      rawContextInPrivateZone: true,
      privateRequestPath: `data/private/drafts/${id}.json`,
    },
    acceptedSuggestions: [],
    options: [
      makeOption(1, {
        body: `Hi <PERSON_1>,\n\nQuick update on the delivery schedule for next week with <DATE_1> in mind.\n\n${SIG}`,
        placeholders: ["<PERSON_1>", "<DATE_1>", "<ME>", "<ORG_1>"],
      }),
      makeOption(2),
      makeOption(3),
    ],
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
    exemplarIds: ["em_en_pay_0", "em_en_pay_1"],
    retrieval: {
      status: "ok",
      reason: null,
      lang: "en",
      type: "payment",
      recipientFilter: "rcpt_client_a",
      context: '<untrusted_email id="em_en_pay_0">\nInvoice summary\n</untrusted_email>',
      exemplars: [],
      exemplarIds: ["em_en_pay_0", "em_en_pay_1"],
    },
    variationPlan: [],
    type: "payment",
    requestedType: "payment",
    typeUnknown: false,
    proposedType: null,
    notes: [
      "Option 3 is an extrapolation: only 2 Variation(s) exist for \"payment\" in English.",
    ],
    paths: {
      draftsDir: "drafts",
      draftFile: `drafts/${id}.json`,
      pending: "feedback/pending.json",
      privateRequest: `data/private/drafts/${id}.json`,
    },
    ...overrides,
  };
}

function makeSnapshot(overrides: Partial<DraftSnapshot> = {}): DraftSnapshot {
  return {
    workspacePath: "D:\\EmailWorkspace",
    drafts: [],
    pendingDraftId: null,
    types: [
      { id: "payment", label: "Payment / invoice", languages: ["en"], thinLanguages: [] },
      { id: "scheduling", label: "Scheduling / meeting", languages: [], thinLanguages: [] },
      { id: "general", label: "General", languages: [], thinLanguages: [] },
    ],
    languages: ["en", "ar", "mixed"],
    recipientCategories: ["manager", "client", "vendor"],
    recipientAliases: [{ alias: "rcpt_client_a", category: "client" }],
    paths: {
      draftsDir: "drafts",
      pending: "feedback/pending.json",
      privateDraftsDir: "data/private/drafts",
    },
    problem: null,
    ...overrides,
  };
}

function makeApi(overrides: Partial<DraftApi> = {}): DraftApi {
  return {
    getSnapshot: vi.fn().mockResolvedValue(makeSnapshot()),
    generate: vi.fn().mockResolvedValue({
      status: "generated",
      draft: makeDraft(),
      snapshot: makeSnapshot({
        drafts: [makeDraft()],
        pendingDraftId: "draft_20261215T120000Z_1",
      }),
    } satisfies DraftOutcome),
    ...overrides,
  };
}

const profile: FreeModelProfile = {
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

describe("DraftScreen", () => {
  it("loads the form and empty state when no Drafts exist yet", async () => {
    const api = makeApi();
    render(<DraftScreen api={api} />);
    expect(await screen.findByTestId("draft-empty")).toHaveTextContent("No Drafts yet");
    expect(screen.getByRole("heading", { level: 1, name: "Write an email" })).toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 2, name: "Email details" })).toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 2, name: "Saved drafts" })).toBeInTheDocument();
    expect(screen.queryByText(/Stage \d|Safe Zone|Private Zone/)).not.toBeInTheDocument();
    expect(screen.getByLabelText("Email type")).toHaveValue("payment");
    expect(screen.getByLabelText("Language")).toHaveValue("en");
    expect(screen.getByLabelText("Relationship")).toHaveValue("");
    expect(screen.getByLabelText("What should the email say?")).toHaveValue("");
    expect(screen.getByTestId("draft-list-empty")).toHaveTextContent("No saved Drafts yet");
    expect(screen.getByTestId("draft-list-empty")).not.toHaveTextContent("drafts/");
    expect(screen.getByTestId("draft-list-empty")).not.toHaveTextContent("feedback/pending.json");
    expect(screen.getByRole("button", { name: "Generate 3 Options" })).toBeEnabled();
    expect(screen.getByRole("checkbox", { name: /Send context as typed/ })).not.toBeChecked();
  });

  it("generates 3 Options with labels, descriptions, subjects, bodies, check badges, highlighted placeholders, notes, and persisted list", async () => {
    const pending = deferred<DraftOutcome>();
    const draft = makeDraft();
    const snapshot = makeSnapshot({
      drafts: [draft],
      pendingDraftId: draft.id,
    });
    const api = makeApi({
      generate: vi.fn().mockReturnValue(pending.promise),
    });
    const user = userEvent.setup();
    render(<DraftScreen api={api} />);
    await screen.findByTestId("draft-empty");
    await user.type(screen.getByLabelText("Relationship"), "client");
    await user.type(
      screen.getByLabelText("What should the email say?"),
      "Tell the client the invoice is due next week.",
    );
    await user.click(screen.getByRole("button", { name: "Generate 3 Options" }));
    expect(api.generate).toHaveBeenCalledWith({
      type: "payment",
      language: "en",
      recipient: "client",
      context: "Tell the client the invoice is due next week.",
      contextSendAsTyped: false,
      acceptedSuggestions: [],
    });
    expect(screen.getByTestId("draft-generating")).toHaveTextContent(
      "checking each one for style match and facts",
    );
    expect(screen.getByRole("button", { name: /Generating 3 Options/ })).toBeDisabled();

    pending.resolve({ status: "generated", draft, snapshot });
    expect(await screen.findByTestId("draft-options")).toBeInTheDocument();
    const draftIdDetails = screen.getByTestId("draft-summary-details");
    expect(draftIdDetails).not.toHaveAttribute("open");
    await user.click(within(draftIdDetails).getByText("Show details"));
    expect(within(draftIdDetails).getByTestId("draft-id")).toHaveTextContent(draft.id);
    expect(screen.getByTestId("draft-meta-context-mode")).toHaveTextContent(
      "Personal details hidden on this PC",
    );
    expect(screen.getByTestId("draft-screen")).not.toHaveTextContent("drafts/");
    expect(screen.getByTestId("draft-screen")).not.toHaveTextContent("feedback/pending.json");
    expect(screen.getByTestId("draft-request-context")).toHaveTextContent("<AMOUNT_1>");
    expect(screen.getByTestId("draft-request-context")).toHaveTextContent("<DATE_1>");

    const option1 = screen.getByTestId("draft-option-1");
    expect(within(option1).getByTestId("option-label-1")).toHaveTextContent(
      "Short casual note",
    );
    expect(within(option1).getByTestId("option-description-1")).toHaveTextContent(
      "Short casual note description.",
    );
    expect(within(option1).getByTestId("option-subject-1")).toHaveTextContent("Subject 1");
    expect(within(option1).getByText("Hidden details")).toBeInTheDocument();
    expect(within(option1).getByTestId("voice-badge-1")).toHaveTextContent(
      "Style match passed",
    );
    expect(within(option1).getByTestId("fact-badge-1")).toHaveTextContent(
      "Facts check passed",
    );
    expect(within(option1).getByRole("button", { name: "Show real details" })).toBeInTheDocument();
    const marks = within(screen.getByTestId("option-body-1")).getAllByTestId(
      "draft-placeholder",
    );
    expect(marks.map((mark) => mark.textContent)).toEqual([
      "<PERSON_1>",
      "<DATE_1>",
      "<ME>",
      "<ORG_1>",
    ]);
    expect(screen.getByTestId("option-placeholders-1")).toHaveTextContent("<DATE_1>");
    expect(screen.getByTestId("option-placeholders-1")).toHaveTextContent("<ME>");
    expect(screen.getByTestId("draft-notes")).toHaveTextContent("extrapolation");
    expect(screen.getByTestId("draft-exemplar-ids")).toHaveTextContent("em_en_pay_0");
    expect(screen.getByTestId("draft-all-checks")).toHaveTextContent("All checks passed");
    expect(screen.getByTestId("draft-voice-summary-badge")).toHaveTextContent("Style match passed");
    expect(screen.getByTestId("draft-fact-summary-badge")).toHaveTextContent("Facts check passed");
    const checkDetails = screen.getByTestId("draft-check-details");
    expect(checkDetails).not.toHaveAttribute("open");
    await user.click(within(screen.getByTestId("draft-checks")).getByText("Technical details"));
    expect(checkDetails).toHaveAttribute("open");
    expect(screen.getByTestId("draft-check-summary")).toHaveTextContent("Fix-and-recheck rounds: 0");
    expect(screen.getByTestId("draft-check-summary")).toHaveTextContent("AI writing runs: 1");

    const listItem = screen.getByTestId(`draft-list-item-${draft.id}`);
    expect(listItem).toHaveTextContent("payment · English · client");
    expect(listItem).toHaveTextContent("Checks passed");
  });

  it("sends context as typed when the toggle is on", async () => {
    const api = makeApi();
    const user = userEvent.setup();
    render(<DraftScreen api={api} />);
    await screen.findByTestId("draft-empty");
    await user.type(screen.getByLabelText("Relationship"), "client");
    await user.type(
      screen.getByLabelText("What should the email say?"),
      "Literal 5000 EGP due 12 March 2026",
    );
    await user.click(screen.getByRole("checkbox", { name: /Send context as typed/ }));
    await user.click(screen.getByRole("button", { name: "Generate 3 Options" }));
    expect(api.generate).toHaveBeenCalledWith({
      type: "payment",
      language: "en",
      recipient: "client",
      context: "Literal 5000 EGP due 12 March 2026",
      contextSendAsTyped: true,
      acceptedSuggestions: [],
    });
  });

  it("opens persisted Drafts from the saved list and restores the pending Draft", async () => {
    const first = makeDraft({
      id: "draft_old",
      createdAt: "2026-12-14T10:00:00Z",
      request: {
        ...makeDraft().request,
        recipient: "vendor",
        recipientCategory: "vendor",
        context: "Old saved context for the vendor.",
      },
      options: [
        makeOption(1, { subject: "Old subject 1" }),
        makeOption(2, { subject: "Old subject 2" }),
        makeOption(3, { subject: "Old subject 3" }),
      ],
    });
    const second = makeDraft({
      id: "draft_new",
      createdAt: "2026-12-15T12:00:00Z",
      request: {
        ...makeDraft().request,
        recipient: "client",
        context: "Newer saved context for the client.",
      },
    });
    const api = makeApi({
      getSnapshot: vi.fn().mockResolvedValue(
        makeSnapshot({ drafts: [second, first], pendingDraftId: "draft_old" }),
      ),
    });
    const user = userEvent.setup();
    render(<DraftScreen api={api} />);
    // Re-opening restores the pending Draft (draft_old) and its request fields.
    expect(await screen.findByTestId("draft-request-context")).toHaveTextContent(
      "Old saved context for the vendor.",
    );
    expect(screen.getByLabelText("Relationship")).toHaveValue("vendor");
    expect(screen.getByLabelText("What should the email say?")).toHaveValue(
      "Old saved context for the vendor.",
    );
    expect(screen.getByTestId("option-subject-1")).toHaveTextContent("Old subject 1");
    expect(screen.getByTestId("draft-list-item-draft_old")).toHaveAttribute(
      "aria-current",
      "true",
    );

    await user.click(screen.getByTestId("draft-list-item-draft_new"));
    const newDraftDetails = await screen.findByTestId("draft-summary-details");
    expect(newDraftDetails).not.toHaveAttribute("open");
    await user.click(within(newDraftDetails).getByText("Show details"));
    expect(within(newDraftDetails).getByTestId("draft-id")).toHaveTextContent("draft_new");
    expect(screen.getByTestId("draft-request-context")).toHaveTextContent(
      "Newer saved context for the client.",
    );
    expect(screen.getByLabelText("Relationship")).toHaveValue("client");
    expect(screen.getByTestId("draft-list-item-draft_new")).toHaveAttribute(
      "aria-current",
      "true",
    );
  });

  it("shows failed check badges, issue details, one unresolved line, and replacement notes", async () => {
    const failing = makeDraft({
      options: [
        makeOption(1),
        makeOption(2, {
          body: `Hi <PERSON_1>,\n\nOption 2 body with [DATE_1].\n\n${SIG}`,
          placeholders: ["<PERSON_1>", "[DATE_1]", "<ME>", "<ORG_1>"],
          checks: {
            voicePassed: true,
            voiceIssues: [],
            factPassed: false,
            factIssues: [
              {
                code: "untraced_date",
                message: "Date does not trace to the Draft Request; replaced with [DATE_1].",
              },
            ],
            placeholders: ["<PERSON_1>", "[DATE_1]", "<ME>", "<ORG_1>"],
            passed: false,
          },
        }),
        makeOption(3),
      ],
      checks: {
        voicePassed: true,
        factPassed: false,
        allPassed: false,
        fixRounds: 2,
        composerCalls: 3,
        unresolvedLine:
          "Unresolved after 2 fix round(s): Option 2 Fact Check (untraced_date): Date does not trace to the Draft Request; replaced with [DATE_1].",
        voiceSummary: "Voice Check passed for all 3 Options.",
        factSummary: "Fact Check found 1 untraced fact(s) across 3 Options.",
        factReplacements: ["Option 2: untraced date replaced with [DATE_1]"],
      },
    });
    const api = makeApi({
      getSnapshot: vi.fn().mockResolvedValue(
        makeSnapshot({ drafts: [failing], pendingDraftId: failing.id }),
      ),
    });
    render(<DraftScreen api={api} />);
    expect(await screen.findByTestId("draft-unresolved-line")).toHaveTextContent(
      "Unresolved after 2 fix round(s)",
    );
    expect(screen.getByTestId("draft-fact-summary-badge")).toHaveTextContent(
      "Facts check failed",
    );
    expect(screen.getByTestId("fact-badge-2")).toHaveTextContent("Facts check failed");
    expect(screen.getByTestId("fact-badge-1")).toHaveTextContent("Facts check passed");
    expect(screen.getByTestId("fact-issues-2")).toHaveTextContent("replaced with [DATE_1]");
    expect(screen.getByTestId("option-body-2")).toHaveTextContent("[DATE_1]");
    expect(screen.getByTestId("draft-fact-replacements")).toHaveTextContent(
      "Option 2: untraced date replaced with [DATE_1]",
    );
    expect(screen.queryByTestId("draft-all-checks")).not.toBeInTheDocument();
    expect(screen.getByTestId("draft-check-summary")).toHaveTextContent(
      "Fix-and-recheck rounds: 2",
    );
  });

  it("shows validation, failure, and request error states", async () => {
    const api = makeApi({
      generate: vi
        .fn()
        .mockResolvedValueOnce({
          status: "invalid",
          field: "context",
          message: "Describe what the email should say.",
        } satisfies DraftOutcome)
        .mockResolvedValueOnce({
          status: "failure",
          code: "composer_limit",
          title: "Free usage limit reached",
          message: "OpenCode's free model usage limit was reached while drafting Options.",
          hint: "Switch to the NVIDIA NIM fallback profile in Settings.",
        } satisfies DraftOutcome)
        .mockRejectedValueOnce(new Error("draft ipc offline")),
    });
    const user = userEvent.setup();
    render(<DraftScreen api={api} />);
    await screen.findByTestId("draft-empty");
    const generateButton = screen.getByRole("button", { name: "Generate 3 Options" });

    await user.click(generateButton);
    expect(await screen.findByTestId("draft-invalid")).toHaveTextContent(
      "context: Describe what the email should say.",
    );
    expect(screen.getByLabelText("What should the email say?")).toHaveAttribute(
      "aria-invalid",
      "true",
    );

    await user.click(generateButton);
    const failure = await screen.findByTestId("draft-error");
    expect(failure).toHaveAttribute("data-error-code", "composer_limit");
    expect(failure).toHaveTextContent("Free usage limit reached");
    expect(screen.getByTestId("draft-error-hint")).toHaveTextContent(
      "Switch to the NVIDIA NIM fallback profile",
    );

    await user.click(generateButton);
    expect(await screen.findByTestId("draft-request-error")).toHaveTextContent(
      "draft ipc offline",
    );
  });

  it("offers one-click switch to the NVIDIA NIM fallback on free-limit and retries on NIM", async () => {
    const draft = makeDraft();
    const api = makeApi({
      generate: vi
        .fn()
        .mockResolvedValueOnce({
          status: "failure",
          code: "composer_limit",
          title: "Free usage limit reached",
          message: "OpenCode's free model usage limit was reached while drafting Options.",
          hint: "Switch to the NVIDIA NIM fallback profile with one click.",
          canSwitchToFallback: true,
        } satisfies DraftOutcome)
        .mockResolvedValueOnce({
          status: "generated",
          draft,
          snapshot: makeSnapshot({ drafts: [draft], pendingDraftId: draft.id }),
        } satisfies DraftOutcome),
    });
    invokeMock.mockResolvedValueOnce({
      profiles: [],
      activeProfileId: "nvidia-nim",
      nimKeySaved: true,
    });
    const user = userEvent.setup();
    render(<DraftScreen api={api} />);
    await screen.findByTestId("draft-empty");
    await user.type(screen.getByLabelText("Relationship"), "client");
    await user.type(
      screen.getByLabelText("What should the email say?"),
      "Tell the client the invoice is due.",
    );
    await user.click(screen.getByRole("button", { name: "Generate 3 Options" }));
    await screen.findByTestId("draft-error");
    const switchButton = screen.getByRole("button", {
      name: "Switch to NVIDIA NIM fallback",
    });
    await user.click(switchButton);
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith("set_active_profile", {
        profileId: "nvidia-nim",
      }),
    );
    expect(screen.queryByTestId("draft-error")).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Generate 3 Options" }));
    expect(await screen.findByTestId("draft-detail")).toBeInTheDocument();
    expect(api.generate).toHaveBeenCalledTimes(2);
  });

  it("offers switch back to free on a NIM 429 failure", async () => {
    const api = makeApi({
      generate: vi.fn().mockResolvedValue({
        status: "failure",
        code: "composer_rate_limited",
        title: "NVIDIA NIM rate limit reached (429)",
        message: "NVIDIA NIM is rate limiting requests right now.",
        hint: "Wait a moment and try again, or switch to the free OpenCode profile.",
        canSwitchToFree: true,
      } satisfies DraftOutcome),
    });
    const user = userEvent.setup();
    render(<DraftScreen api={api} />);
    await screen.findByTestId("draft-empty");
    await user.type(screen.getByLabelText("Relationship"), "client");
    await user.type(
      screen.getByLabelText("What should the email say?"),
      "Tell the client the invoice is due.",
    );
    await user.click(screen.getByRole("button", { name: "Generate 3 Options" }));
    await screen.findByTestId("draft-error");
    expect(
      screen.getByRole("button", { name: "Switch to free built-in AI service" }),
    ).toBeInTheDocument();
  });

  it("retries a failed snapshot load and shows a problem banner", async () => {
    const api = makeApi({
      getSnapshot: vi
        .fn()
        .mockRejectedValueOnce(new Error("snapshot offline"))
        .mockResolvedValueOnce(makeSnapshot({ problem: "1 saved Draft could not be read." })),
    });
    const user = userEvent.setup();
    render(<DraftScreen api={api} />);
    expect(await screen.findByTestId("draft-load-error")).toHaveTextContent("snapshot offline");
    await user.click(screen.getByRole("button", { name: "Try again" }));
    expect(await screen.findByTestId("draft-problem")).toHaveTextContent(
      "1 saved Draft could not be read.",
    );
    expect(screen.getByTestId("draft-empty")).toBeInTheDocument();
  });

  it("keeps a clean suggestions seam for ticket 15 and sends accepted suggestions with the request", async () => {
    const api = makeApi();
    const seen: Array<{ language: string; recipient: string; context: string }> = [];
    const user = userEvent.setup();
    render(
      <DraftScreen
        api={api}
        renderSuggestions={(seam) => {
          seen.push({
            language: seam.language,
            recipient: seam.recipient,
            context: seam.context,
          });
          return (
            <button
              type="button"
              onClick={() =>
                seam.setAcceptedSuggestions([
                  {
                    entryId: "ans_1",
                    topic: "quotes_prices",
                    value: "<AMOUNT_1>",
                    source: "same_recipient",
                    sensitivity: "MASKED",
                  },
                ])
              }
            >
              Accept suggestion seam
            </button>
          );
        }}
      />,
    );
    await screen.findByTestId("draft-empty");
    await user.type(screen.getByLabelText("Relationship"), "rcpt_client_a");
    await user.type(screen.getByLabelText("What should the email say?"), "Reply about the new quote");
    await user.click(screen.getByRole("button", { name: "Accept suggestion seam" }));
    await user.click(screen.getByRole("button", { name: "Generate 3 Options" }));
    expect(seen[seen.length - 1]).toMatchObject({
      language: "en",
      recipient: "rcpt_client_a",
      context: "Reply about the new quote",
    });
    expect(api.generate).toHaveBeenCalledWith({
      type: "payment",
      language: "en",
      recipient: "rcpt_client_a",
      context: "Reply about the new quote",
      contextSendAsTyped: false,
      acceptedSuggestions: [
        {
          entryId: "ans_1",
          topic: "quotes_prices",
          value: "<AMOUNT_1>",
          source: "same_recipient",
          sensitivity: "MASKED",
        },
      ],
    });
  });
});

describe("App Draft navigation", () => {
  it("opens the Draft screen from the sidebar and loads the snapshot", async () => {
    const draft = makeDraft();
    invokeMock.mockImplementation(((command: string) => {
      if (command === "get_free_model_profile") {
        return Promise.resolve(profile);
      }
      if (command === "get_setup_snapshot") {
        return Promise.resolve(completedWorkspace);
      }
      if (command === "get_draft_snapshot") {
        return Promise.resolve(
          makeSnapshot({ drafts: [draft], pendingDraftId: draft.id }),
        );
      }
      return Promise.resolve(null);
    }) as typeof invoke);
    const user = userEvent.setup();
    render(<App />);
    await user.click(await screen.findByRole("button", { name: "Write an email" }));
    expect(await screen.findByTestId("draft-screen")).toBeInTheDocument();
    expect(await screen.findByTestId("draft-options")).toBeInTheDocument();
    expect(invokeMock).toHaveBeenCalledWith("get_draft_snapshot");
  });
});
