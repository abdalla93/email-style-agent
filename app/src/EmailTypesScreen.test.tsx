import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { invoke } from "@tauri-apps/api/core";
import App from "./App";
import EmailTypesScreen from "./EmailTypesScreen";
import type { EmailTypesApi } from "./emailTypesApi";
import type {
  EmailTypesOutcome,
  EmailTypesSnapshot,
  FreeModelProfile,
  SetupSnapshot,
} from "./types";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

const invokeMock = vi.mocked(invoke);
const NOW = "2026-12-15T10:00:00Z";

function makeSnapshot(overrides: Partial<EmailTypesSnapshot> = {}): EmailTypesSnapshot {
  return {
    workspacePath: "D:\\EmailWorkspace",
    hasState: true,
    statePath: "profile/email_types_state.json",
    weightsPath: "profile/weights.json",
    avoidPhrasesPath: "profile/avoid_phrases.txt",
    generatedAt: NOW,
    updatedAt: NOW,
    problem: null,
    thinBelowEmails: 8,
    totalEmails: 25,
    languages: { en: 15, ar: 10 },
    types: [
      {
        id: "payment",
        label: "Payment / invoice",
        languages: {
          en: {
            language: "en",
            count: 8,
            share: 8 / 15,
            thin: false,
            whenUsed:
              'Used for Payment / invoice emails in English — mostly with client recipients; most often "Short formal question, formal sign-off".',
            markdownPath: "profile/email_types/payment_en.md",
            variations: [
              {
                id: "payment__en__short-formal-formal-s-prose",
                name: "Short formal question, formal sign-off",
                description:
                  "Short email with a formal greeting, plain prose, closing with a formal sign-off.",
                share: 0.625,
                count: 5,
                skeleton:
                  "Greeting: Dear <PERSON> → Body: 1 paragraph, plain statement, short → Sign-off: Best regards, <ME>",
                lengthP10: 18,
                lengthP90: 27.5,
                exampleIds: ["em_en_pay_03", "em_en_pay_04", "em_en_pay_00"],
              },
              {
                id: "payment__en__medium-formal-formal-q-list",
                name: "Standard formal bulleted question, formal sign-off",
                description:
                  "Standard-length email with a formal greeting, a direct question and a bulleted list, closing with a formal sign-off.",
                share: 0.375,
                count: 3,
                skeleton:
                  "Greeting: Dear <PERSON> → Body: 1 paragraph, direct question, bulleted list, standard length → Sign-off: Best regards, <ME>",
                lengthP10: 62,
                lengthP90: 82,
                exampleIds: ["em_en_pay_05", "em_en_pay_06", "em_en_pay_07"],
              },
            ],
          },
          ar: {
            language: "ar",
            count: 8,
            share: 0.8,
            thin: false,
            whenUsed:
              'يستخدم لرسائل الفواتير بالعربية — غالبًا مع العملاء.',
            markdownPath: "profile/email_types/payment_ar.md",
            variations: [
              {
                id: "payment__ar__short-formal-formal-q-prose",
                name: "Short formal question, formal sign-off",
                description:
                  "Short email with a formal greeting, a direct question, closing with a formal sign-off.",
                share: 0.625,
                count: 5,
                skeleton:
                  "Greeting: تحية طيبة <PERSON>، → Body: 1 paragraph, direct question, short → Sign-off: مع التحية، <ME>",
                lengthP10: 12,
                lengthP90: 24,
                exampleIds: ["em_ar_pay_00", "em_ar_pay_01", "em_ar_pay_02"],
              },
            ],
          },
        },
      },
      {
        id: "scheduling",
        label: "Scheduling / meeting",
        languages: {
          en: {
            language: "en",
            count: 7,
            share: 7 / 15,
            thin: true,
            whenUsed:
              'Used for Scheduling / meeting emails in English — mostly with manager recipients; most often "Short casual question, casual sign-off".',
            markdownPath: "profile/email_types/scheduling_en.md",
            variations: [
              {
                id: "scheduling__en__short-casual-casual-q-prose",
                name: "Short casual question, casual sign-off",
                description:
                  "Short email with a casual greeting, a direct question, closing with a casual sign-off.",
                share: 1,
                count: 7,
                skeleton:
                  "Greeting: Hi <PERSON> → Body: 1 paragraph, direct question, short → Sign-off: Thanks, <ME>",
                lengthP10: 15,
                lengthP90: 40,
                exampleIds: ["em_en_sched_00", "em_en_sched_01"],
              },
            ],
          },
        },
      },
    ],
    typeFiles: [
      "profile/email_types/payment_en.md",
      "profile/email_types/payment_ar.md",
      "profile/email_types/scheduling_en.md",
    ],
    weights: {
      path: "profile/weights.json",
      hasFile: true,
      schema: 1,
      updatedAt: NOW,
      minShare: 0.1,
      smoothing: "laplace",
      entries: [
        {
          typeId: "payment",
          language: "en",
          variationId: "payment__en__short-formal-formal-s-prose",
          name: "Short formal question, formal sign-off",
          weight: 0.625,
          observedShare: 0.625,
          count: 5,
          picks: 0,
        },
        {
          typeId: "payment",
          language: "en",
          variationId: "payment__en__medium-formal-formal-q-list",
          name: "Standard formal bulleted question, formal sign-off",
          weight: 0.375,
          observedShare: 0.375,
          count: 3,
          picks: 0,
        },
      ],
      problem: null,
    },
    avoidPhrases: {
      path: "profile/avoid_phrases.txt",
      phrases: [
        "I hope this message finds you well",
        "Please do not hesitate to reach out",
        "لا تتردد في التواصل معي",
      ],
      removed: ["I hope this email finds you well", "أتمنى أن تكون بخير"],
      count: 3,
    },
    signatures: {
      en: {
        language: "en",
        path: "profile/signature_en.txt",
        found: true,
        template: "Best regards,\n<ME>\n<ORG_1>",
        count: 8,
        source: "safe_zone",
      },
      ar: {
        language: "ar",
        path: "profile/signature_ar.txt",
        found: true,
        template: "مع التحية،\n<ME>\n<ORG_1>",
        count: 8,
        source: "safe_zone",
      },
    },
    replyTypeMap: {
      reply_payment: "payment",
      reply_schedule: "scheduling",
      reply_followup: "follow_up",
      reply_request: "request",
      reply_acknowledgement: "acknowledgement",
      reply_general: "general",
    },
    composerLabels: { status: "deterministic", calls: 0, note: null },
    ...overrides,
  };
}

function emptySnapshot(overrides: Partial<EmailTypesSnapshot> = {}): EmailTypesSnapshot {
  return makeSnapshot({
    hasState: false,
    generatedAt: null,
    updatedAt: null,
    totalEmails: 0,
    languages: {},
    types: [],
    typeFiles: [],
    weights: {
      path: "profile/weights.json",
      hasFile: false,
      schema: 0,
      updatedAt: null,
      minShare: 0.1,
      smoothing: "laplace",
      entries: [],
      problem: null,
    },
    avoidPhrases: { path: "profile/avoid_phrases.txt", phrases: [], removed: [], count: 0 },
    signatures: {
      en: {
        language: "en",
        path: "profile/signature_en.txt",
        found: false,
        template: "",
        count: 0,
        source: "none",
      },
      ar: {
        language: "ar",
        path: "profile/signature_ar.txt",
        found: false,
        template: "",
        count: 0,
        source: "none",
      },
    },
    composerLabels: { status: "deterministic", calls: 0, note: null },
    ...overrides,
  });
}

function analyzedOutcome(
  snapshot: EmailTypesSnapshot,
  overrides: Partial<Extract<EmailTypesOutcome, { status: "analyzed" }>["result"]> = {},
): EmailTypesOutcome {
  return {
    status: "analyzed",
    result: {
      generatedAt: NOW,
      updatedAt: NOW,
      composerCalls: 0,
      labelsStatus: "deterministic",
      typesCount: snapshot.types.length,
      typeFiles: snapshot.typeFiles,
      indexUpdated: 26,
      composerNote: null,
      ...overrides,
    },
    snapshot,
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

describe("EmailTypesScreen", () => {
  it("displays types × language × count × variations with weights, avoid phrases, and signatures", async () => {
    const api: EmailTypesApi = {
      getSnapshot: vi.fn().mockResolvedValue(makeSnapshot()),
      analyze: vi.fn(),
    };
    render(<EmailTypesScreen api={api} />);

    expect(await screen.findByTestId("email-types-screen")).toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 1 })).toHaveTextContent("Email types");
    expect(screen.queryByText(/Stage \d|Safe Zone only|Private Zone/i)).not.toBeInTheDocument();
    expect(screen.getByTestId("email-types-last-run")).toHaveTextContent(NOW);

    const payEn = screen.getByTestId("email-type-row-payment-en");
    expect(within(payEn).getByText("Payment / invoice")).toBeInTheDocument();
    expect(within(payEn).getByText("English")).toBeInTheDocument();
    expect(payEn).toHaveTextContent("8 of 15");
    expect(payEn).toHaveTextContent("53.3%");
    expect(within(payEn).queryByTestId("email-types-thin-payment-en")).not.toBeInTheDocument();
    const variation = within(payEn).getByTestId(
      "variation-payment__en__short-formal-formal-s-prose",
    );
    expect(variation).toHaveTextContent("Short formal question, formal sign-off");
    expect(variation).toHaveTextContent("Used in 62.5% of emails · 5");
    expect(variation).toHaveTextContent(/Description:/);
    expect(variation).toHaveTextContent(/plain prose/);
    expect(variation).toHaveTextContent(/Outline:/);
    expect(variation).toHaveTextContent(/Dear <PERSON>/);
    expect(variation).toHaveTextContent(/Typical length: 18–27.5 words/);
    const patternDetails = within(variation).getByTestId(
      "pattern-details-payment__en__short-formal-formal-s-prose",
    );
    expect(patternDetails).not.toHaveAttribute("open");
    expect(variation).toHaveTextContent(/Example ids: em_en_pay_03, em_en_pay_04/);
    expect(payEn).toHaveTextContent(/When you use it:/);

    const payAr = screen.getByTestId("email-type-row-payment-ar");
    expect(payAr).toHaveTextContent("Arabic");
    expect(payAr).toHaveTextContent("8 of 10");
    expect(payAr).toHaveTextContent("80%");
    expect(payAr).toHaveTextContent(/تحية طيبة/);

    const schedEn = screen.getByTestId("email-type-row-scheduling-en");
    expect(schedEn).toHaveTextContent("7 of 15");
    expect(within(schedEn).getByTestId("email-types-thin-scheduling-en")).toHaveTextContent(
      /Limited data \(<8 emails\)/,
    );

    // Pattern frequency summary keeps file details behind a disclosure.
    const weights = screen.getByTestId("email-types-weights");
    expect(weights).toHaveTextContent("How often you use each pattern");
    const weightsDetails = screen.getByTestId("email-types-weights-details");
    expect(weightsDetails).not.toHaveAttribute("open");
    expect(weights).toHaveTextContent("profile/weights.json");
    expect(weights).toHaveTextContent(/schema 1/);
    expect(weights).toHaveTextContent(/min share 10%/);
    const weightRow = screen.getByTestId(
      "weight-row-payment-en-payment__en__short-formal-formal-s-prose",
    );
    expect(weightRow).toHaveTextContent("62.5%");
    expect(weightRow).toHaveTextContent("Short formal question, formal sign-off");
    expect(screen.getByTestId("weight-row-payment-en-payment__en__medium-formal-formal-q-list"))
      .toHaveTextContent("37.5%");

    // Phrases to avoid seeded minus used, with removed list.
    const avoid = screen.getByTestId("email-types-avoid");
    expect(avoid).toHaveTextContent("Phrases to avoid");
    expect(screen.getByTestId("email-types-avoid-details")).not.toHaveAttribute("open");
    expect(avoid).toHaveTextContent("profile/avoid_phrases.txt");
    expect(screen.getByTestId("email-types-avoid-list")).toHaveTextContent(
      "I hope this message finds you well",
    );
    expect(screen.getByTestId("email-types-avoid-list")).toHaveTextContent(
      "لا تتردد في التواصل معي",
    );
    const removed = screen.getByTestId("email-types-avoid-removed");
    expect(removed).toHaveTextContent("I hope this email finds you well");
    expect(removed).toHaveTextContent("أتمنى أن تكون بخير");

    // Verbatim signature templates (newlines preserved in the pre block).
    expect(screen.getByTestId("signature-template-en").textContent).toBe(
      "Best regards,\n<ME>\n<ORG_1>",
    );
    expect(screen.getByTestId("signature-template-ar").textContent).toBe(
      "مع التحية،\n<ME>\n<ORG_1>",
    );
    expect(screen.getByTestId("signature-details-en")).not.toHaveAttribute("open");
    expect(screen.getByTestId("email-types-reply-map")).toHaveTextContent(
      "reply_payment → payment",
    );
    expect(screen.getByTestId("email-types-reply-map-details")).not.toHaveAttribute("open");
  });

  it("shows the empty state, runs analysis with the optional Composer toggle, and updates", async () => {
    const user = userEvent.setup();
    const populated = makeSnapshot({
      composerLabels: { status: "applied", calls: 2, note: null },
    });
    const analyze = vi.fn().mockResolvedValue(
      analyzedOutcome(populated, {
        composerCalls: 2,
        labelsStatus: "applied",
        typesCount: 2,
        typeFiles: populated.typeFiles,
        composerNote: null,
      }),
    );
    const api: EmailTypesApi = {
      getSnapshot: vi.fn().mockResolvedValue(emptySnapshot()),
      analyze,
    };
    render(<EmailTypesScreen api={api} />);

    expect(await screen.findByTestId("email-types-empty")).toHaveTextContent(
      /No email types yet/,
    );
    const toggle = screen.getByTestId("email-types-use-composer");
    expect(toggle).not.toBeChecked();

    await user.click(toggle);
    expect(toggle).toBeChecked();
    await user.click(screen.getByRole("button", { name: "Analyze email types" }));
    await waitFor(() => expect(analyze).toHaveBeenCalledWith(true));
    expect(await screen.findByTestId("email-type-row-payment-en")).toBeInTheDocument();
    expect(screen.queryByTestId("email-types-empty")).not.toBeInTheDocument();
    const result = screen.getByTestId("email-types-result");
    expect(result).toHaveTextContent(/Composer labels: applied \(2 call\(s\)\)/);
    expect(result).toHaveTextContent(/3 type file\(s\)/);
    expect(result).toHaveTextContent(/26 index row\(s\) tagged/);
    expect(screen.getByRole("button", { name: "Re-analyze email types" })).toBeEnabled();
  });

  it("shows a composer fallback note and Composer labels result status", async () => {
    const user = userEvent.setup();
    const populated = makeSnapshot({
      composerLabels: {
        status: "fallback",
        calls: 1,
        note: "Composer labeling was unavailable; deterministic labels were kept.",
      },
    });
    const analyze = vi.fn().mockResolvedValue(
      analyzedOutcome(populated, {
        composerCalls: 1,
        labelsStatus: "fallback",
        composerNote: "Composer labeling was unavailable; deterministic labels were kept.",
      }),
    );
    const api: EmailTypesApi = {
      getSnapshot: vi.fn().mockResolvedValue(makeSnapshot()),
      analyze,
    };
    render(<EmailTypesScreen api={api} />);
    await screen.findByTestId("email-types-table");

    await user.click(screen.getByRole("button", { name: "Re-analyze email types" }));
    await waitFor(() => expect(analyze).toHaveBeenCalledWith(false));
    expect(await screen.findByTestId("email-types-result")).toHaveTextContent(
      /Composer labels: fallback \(1 call\(s\)\)/,
    );
    expect(screen.getByTestId("email-types-result-note")).toHaveTextContent(
      /deterministic labels were kept/,
    );
  });

  it("shows failure outcomes, request errors, and disables the action while busy", async () => {
    const user = userEvent.setup();
    const failure: EmailTypesOutcome = {
      status: "failure",
      code: "no_emails",
      title: "No redacted Safe Zone emails found",
      message: "There are no redacted learning emails yet.",
      hint: "Finish the full redaction run first.",
    };
    let resolveAnalyze: ((outcome: EmailTypesOutcome) => void) | undefined;
    const analyze = vi
      .fn()
      .mockImplementationOnce(
        () =>
          new Promise<EmailTypesOutcome>((resolve) => {
            resolveAnalyze = resolve;
          }),
      )
      .mockRejectedValueOnce(new Error("Tauri command failed"));
    const api: EmailTypesApi = {
      getSnapshot: vi.fn().mockResolvedValue(makeSnapshot()),
      analyze,
    };
    render(<EmailTypesScreen api={api} />);
    await screen.findByTestId("email-types-table");

    await user.click(screen.getByRole("button", { name: "Re-analyze email types" }));
    expect(screen.getByRole("button", { name: /Analyzing/ })).toBeDisabled();
    expect(screen.getByTestId("email-types-use-composer")).toBeDisabled();
    resolveAnalyze?.(failure);
    const errorCard = await screen.findByTestId("email-types-error");
    expect(errorCard).toHaveAttribute("data-error-code", "no_emails");
    expect(errorCard).toHaveTextContent(/No redacted Safe Zone emails found/);
    expect(screen.getByTestId("email-types-error-hint")).toHaveTextContent(
      /full redaction run/,
    );
    expect(screen.queryByTestId("email-types-result")).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Re-analyze email types" }));
    expect(await screen.findByTestId("email-types-request-error")).toHaveTextContent(
      /Tauri command failed/,
    );
    expect(screen.queryByTestId("email-types-error")).not.toBeInTheDocument();
  });

  it("offers one-click switch to the NVIDIA NIM fallback on free-limit and retries on NIM", async () => {
    const user = userEvent.setup();
    const snapshot = makeSnapshot();
    const analyzed = analyzedOutcome(snapshot, {
      composerCalls: 1,
      labelsStatus: "applied",
    });
    const analyze = vi
      .fn()
      .mockResolvedValueOnce({
        status: "failure",
        code: "composer_limit",
        title: "Free usage limit reached",
        message: "OpenCode's free model usage limit was reached while labeling email types.",
        hint: "Switch to the NVIDIA NIM fallback profile with one click.",
        canSwitchToFallback: true,
      } satisfies EmailTypesOutcome)
      .mockResolvedValueOnce(analyzed);
    invokeMock.mockResolvedValueOnce({
      profiles: [],
      activeProfileId: "nvidia-nim",
      nimKeySaved: true,
    });
    const api: EmailTypesApi = {
      getSnapshot: vi.fn().mockResolvedValue(snapshot),
      analyze,
    };
    render(<EmailTypesScreen api={api} />);
    await screen.findByTestId("email-types-table");
    await user.click(screen.getByTestId("email-types-use-composer"));
    await user.click(screen.getByRole("button", { name: "Re-analyze email types" }));
    await screen.findByTestId("email-types-error");
    await user.click(screen.getByRole("button", { name: "Switch to NVIDIA NIM fallback" }));
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith("set_active_profile", {
        profileId: "nvidia-nim",
      }),
    );
    expect(screen.queryByTestId("email-types-error")).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Re-analyze email types" }));
    expect(await screen.findByTestId("email-types-result")).toBeInTheDocument();
    expect(analyze).toHaveBeenCalledTimes(2);
  });

  it("shows an explicit empty signature message when no real signature exists", async () => {
    const snapshot = makeSnapshot({
      signatures: {
        en: {
          language: "en",
          path: "profile/signature_en.txt",
          found: false,
          template: "",
          count: 0,
          source: "none",
        },
        ar: {
          language: "ar",
          path: "profile/signature_ar.txt",
          found: true,
          template: "مع التحية،\n<ME>",
          count: 3,
          source: "private_redacted",
        },
      },
    });
    const api: EmailTypesApi = {
      getSnapshot: vi.fn().mockResolvedValue(snapshot),
      analyze: vi.fn(),
    };
    render(<EmailTypesScreen api={api} />);
    expect(await screen.findByTestId("signature-empty-en")).toHaveTextContent(
      /nothing was made up/,
    );
    expect(screen.queryByTestId("signature-template-en")).not.toBeInTheDocument();
    expect(screen.getByTestId("signature-template-ar").textContent).toBe(
      "مع التحية،\n<ME>",
    );
    expect(screen.getByTestId("signature-ar")).toHaveTextContent(/personal details hidden/);
  });

  it("shows a load error with retry recovery and loading state", async () => {
    const user = userEvent.setup();
    const getSnapshot = vi
      .fn()
      .mockRejectedValueOnce(new Error("snapshot unavailable"))
      .mockResolvedValueOnce(makeSnapshot());
    const api: EmailTypesApi = { getSnapshot, analyze: vi.fn() };
    render(<EmailTypesScreen api={api} />);

    expect(await screen.findByTestId("email-types-load-error")).toHaveTextContent(
      /snapshot unavailable/,
    );
    await user.click(screen.getByRole("button", { name: "Try again" }));
    expect(await screen.findByTestId("email-types-table")).toBeInTheDocument();
    expect(getSnapshot).toHaveBeenCalledTimes(2);
  });

  it("shows a problem banner and weights problems", async () => {
    const snapshot = makeSnapshot({
      problem: "The email types state file could not be read. Run analysis again.",
      weights: {
        ...makeSnapshot().weights,
        problem: "The weights file could not be read.",
      },
    });
    const api: EmailTypesApi = {
      getSnapshot: vi.fn().mockResolvedValue(snapshot),
      analyze: vi.fn(),
    };
    render(<EmailTypesScreen api={api} />);
    expect(await screen.findByTestId("email-types-problem")).toHaveTextContent(
      /state file could not be read/,
    );
    expect(screen.getByTestId("email-types-weights")).toHaveTextContent(
      /weights file could not be read/,
    );
  });
});

describe("App Email types navigation", () => {
  it("opens the Email types screen from the sidebar and loads the snapshot", async () => {
    invokeMock.mockImplementation(((command: string) => {
      if (command === "get_free_model_profile") {
        return Promise.resolve(freeProfile);
      }
      if (command === "get_setup_snapshot") {
        return Promise.resolve(completedWorkspace);
      }
      if (command === "get_email_types_snapshot") {
        return Promise.resolve(makeSnapshot());
      }
      return Promise.reject(new Error(`unexpected command: ${command}`));
    }) as typeof invoke);
    const user = userEvent.setup();

    render(<App />);
    await user.click(await screen.findByRole("button", { name: "Email types" }));

    expect(await screen.findByTestId("email-types-screen")).toBeInTheDocument();
    expect(await screen.findByTestId("email-type-row-payment-en")).toBeInTheDocument();
    expect(invokeMock).toHaveBeenCalledWith("get_email_types_snapshot");
  });
});
