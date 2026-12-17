import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { invoke } from "@tauri-apps/api/core";
import AnalysisScreen from "./AnalysisScreen";
import App from "./App";
import type { AnalysisApi } from "./analysisApi";
import type {
  AnalysisLanguageView,
  AnalysisOutcome,
  AnalysisSnapshot,
  FreeModelProfile,
  SetupSnapshot,
  StatsArabicHabits,
  StatsLanguageBucket,
  StatsReport,
} from "./types";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

const invokeMock = vi.mocked(invoke);
const NOW = "2026-12-15T10:00:00Z";

const EN_PROFILE = `# Style Profile — English (en)

## Tone
- Warm and direct — e.g. "Thanks for the update <PERSON_1>."

## Formality
- Semi-formal — e.g. "Dear <PERSON_1>,"

## Register
`;

const AR_PROFILE = `# Style Profile — Arabic (ar)

## Tone
- ودود ومباشر — e.g. "تحية طيبة <PERSON_1>،"

## Register by recipient category
- manager — register: MSA — confidence: medium — e.g. "تحية طيبة <PERSON_1>،"
- client — register: mixed — confidence: low — e.g. "مرحبا <PERSON_1>،"
`;

const ARABIC_HABITS: StatsArabicHabits = {
  digits: {
    arabicIndic: 12,
    persian: 0,
    ascii: 3,
    dominant: "arabic_indic",
    emailsWithArabicIndic: 10,
    emailsWithAsciiDigits: 2,
    shareEmailsWithDigits: 0.55,
  },
  punctuation: {
    arabicComma: 20,
    asciiComma: 2,
    arabicQuestion: 8,
    asciiQuestion: 1,
    arabicSemicolon: 0,
    asciiSemicolon: 0,
    commaStyle: "arabic",
    questionStyle: "arabic",
  },
  honorifics: {
    count: 15,
    emails: 12,
    share: 0.5,
    tokens: [
      { text: "أستاذ", count: 8 },
      { text: "د.", count: 7 },
    ],
  },
  tashkeel: { marks: 4, emails: 2, share: 0.08 },
  tatweel: { marks: 6, emails: 3, share: 0.12 },
  arabizi: {
    tokens: 5,
    emails: 4,
    share: 0.17,
    topTokens: [
      { token: "7abibi", count: 3 },
      { token: "5alas", count: 2 },
    ],
  },
  codeSwitching: {
    emailsWithLatin: 40,
    share: 0.8,
    latinTokens: 120,
    avgPerEmail: 0.75,
    byKind: { business: 40, technical: 60, abbreviations: 10, general: 10 },
    topTerms: [
      { term: "meeting", kind: "business", count: 12 },
      { term: "email", kind: "technical", count: 20 },
    ],
    latinScript: { tokens: 120, emails: 40 },
    transliterated: {
      tokens: 15,
      emails: 9,
      share: 0.2,
      topTerms: [
        { term: "ميتنج", english: "meeting", count: 8 },
        { term: "إيميل", english: "email", count: 7 },
      ],
    },
  },
};

function makeBucket(
  language: string,
  overrides: Partial<StatsLanguageBucket> = {},
): StatsLanguageBucket {
  const base: StatsLanguageBucket = {
    language,
    emailCount: 180,
    dateRange: { from: "2022-01-01", to: "2026-12-01" },
    thin: false,
    tooThin: false,
    thinState: "ok",
    notes: [],
    noise: {
      shortEmailThresholdWords: 150,
      shortEmails: 0,
      shortShare: 0,
      noisy: false,
      notes: [],
    },
    length: {
      wordCount: {
        min: 12,
        p10: 20,
        p25: 30,
        p50: 55,
        p75: 90,
        p90: 140,
        max: 320,
        mean: 68.5,
      },
      paragraphCount: { min: 1, p10: 1, p25: 1, p50: 2, p75: 3, p90: 4, max: 6, mean: 2.1 },
    },
    greetings: {
      withGreeting: 150,
      share: 0.83,
      top: [{ text: "Dear <PERSON_1>,", count: 80, share: 0.44 }],
    },
    signoffs: {
      withSignoff: 140,
      share: 0.78,
      top: [{ text: "Best regards, <ME>", count: 70, share: 0.39 }],
    },
    questions: { emailsWithQuestion: 60, rate: 0.33, questionMarks: 72, marksPerEmail: 0.4 },
    punctuation: {
      exclamation: { count: 18, perEmail: 0.1 },
      comma: { count: 90, perEmail: 0.5 },
      arabicComma: { count: 0, perEmail: 0 },
      question: { count: 72, perEmail: 0.4 },
      arabicQuestion: { count: 0, perEmail: 0 },
      period: { count: 210, perEmail: 1.17 },
      ellipsis: { count: 2, perEmail: 0.01 },
      semicolon: { count: 1, perEmail: 0.01 },
      colon: { count: 4, perEmail: 0.02 },
    },
    emoji: {
      count: 5,
      emails: 4,
      share: 0.02,
      perEmail: 0.03,
      top: [{ emoji: "😊", count: 3 }],
    },
    recencyWeighted: {
      halfLifeDays: 365.25,
      now: NOW,
      totalWeight: 42.5,
      recent12MonthsShare: 0.31,
      questionRate: 0.36,
      meanWords: 57.2,
      meanParagraphs: 2.1,
      exclamationPerEmail: 0.11,
      topGreeting: "Dear <PERSON_1>,",
      topSignoff: "Best regards, <ME>",
    },
    ...overrides,
  };
  if (language === "ar") {
    base.arabicHabits = overrides.arabicHabits ?? ARABIC_HABITS;
  }
  return base;
}

function makeStats(
  overrides: {
    en?: Partial<StatsLanguageBucket>;
    ar?: Partial<StatsLanguageBucket>;
    mixed?: Partial<StatsLanguageBucket> | null;
    mode?: string;
    seed?: number;
  } = {},
): StatsReport {
  const languages: Record<string, StatsLanguageBucket> = {
    en: makeBucket("en", overrides.en),
    ar: makeBucket("ar", overrides.ar),
    mixed: makeBucket("mixed", { emailCount: 3, ...overrides.mixed }),
  };
  if (overrides.mixed === null) {
    delete languages.mixed;
  }
  const mode = overrides.mode ?? "full";
  return {
    status: "ok",
    schema: 1,
    generatedAt: NOW,
    seed: overrides.seed ?? 42,
    mode,
    source: "data/safe/emails_redacted.jsonl",
    holdoutExcluded: true,
    thresholds: {
      thinBelowEmails: 150,
      tooThinBelowEmails: 40,
      shortEmailWords: 150,
      sampleTargetFull: 150,
      sampleTargetQuick: 40,
      recencyHalfLifeDays: 365.25,
    },
    languages,
    samples: {
      en: {
        language: "en",
        mode,
        target: mode === "quick" ? 40 : 150,
        provisional: mode === "quick",
        count: mode === "quick" ? 40 : 150,
        seed: overrides.seed ?? 42,
        path: "data/safe/samples/en.jsonl",
      },
      ar: {
        language: "ar",
        mode,
        target: mode === "quick" ? 40 : 150,
        provisional: mode === "quick",
        count: mode === "quick" ? 40 : 150,
        seed: overrides.seed ?? 42,
        path: "data/safe/samples/ar.jsonl",
      },
    },
    paths: {
      stats: "data/safe/stats/stats.json",
      samples: {
        en: "data/safe/samples/en.jsonl",
        ar: "data/safe/samples/ar.jsonl",
      },
    },
  };
}

function makeView(
  language: "en" | "ar",
  overrides: Partial<AnalysisLanguageView> = {},
): AnalysisLanguageView {
  return {
    language,
    label: language === "en" ? "English" : "Arabic",
    emailCount: 180,
    thin: false,
    tooThin: false,
    thinState: "ok",
    thinMessage: null,
    needsMoreSamples: false,
    provisional: false,
    profileBuilt: true,
    profilePath: `profile/style_${language}.md`,
    profileMarkdown: language === "en" ? EN_PROFILE : AR_PROFILE,
    generatedAt: NOW,
    sampleCount: 150,
    sampleTarget: 150,
    mode: "full",
    defaultsNote: null,
    feedbackPath: null,
    problem: null,
    ...overrides,
  };
}

function makeSnapshot(
  options: {
    stats?: StatsReport | null;
    en?: Partial<AnalysisLanguageView>;
    ar?: Partial<AnalysisLanguageView>;
    mode?: string;
    seed?: number;
  } = {},
): AnalysisSnapshot {
  const stats = options.stats === undefined ? makeStats() : options.stats;
  return {
    workspacePath: "D:\\EmailWorkspace",
    hasStats: stats !== null,
    statsPath: "data/safe/stats/stats.json",
    stats,
    generatedAt: stats ? stats.generatedAt : null,
    mode: stats ? options.mode ?? stats.mode : null,
    seed: stats ? options.seed ?? stats.seed : null,
    problem: null,
    languages: {
      en: makeView("en", options.en),
      ar: makeView("ar", options.ar),
    },
  };
}

function emptySnapshot(): AnalysisSnapshot {
  const base = makeSnapshot({ stats: null });
  return {
    ...base,
    languages: {
      en: makeView("en", {
        emailCount: 0,
        thin: true,
        tooThin: true,
        thinState: "too_thin",
        thinMessage:
          "Too thin for a full Style Profile: fewer than 40 emails in English (0 found). Drafting uses sensible defaults and learns mainly from your feedback; add more samples (other accounts, older exports).",
        needsMoreSamples: true,
        profileBuilt: false,
        profileMarkdown: null,
        generatedAt: null,
        sampleCount: null,
        defaultsNote:
          "Sensible defaults apply until more sent emails are available. Drafts learn mainly from your feedback.",
        feedbackPath: "feedback/pending.json",
      }),
      ar: makeView("ar", {
        emailCount: 0,
        thin: true,
        tooThin: true,
        thinState: "too_thin",
        thinMessage:
          "Too thin for a full Style Profile: fewer than 40 emails in Arabic (0 found). Drafting uses sensible defaults and learns mainly from your feedback; add more samples (other accounts, older exports).",
        needsMoreSamples: true,
        profileBuilt: false,
        profileMarkdown: null,
        generatedAt: null,
        sampleCount: null,
        defaultsNote:
          "Sensible defaults apply until more sent emails are available. Drafts learn mainly from your feedback.",
        feedbackPath: "feedback/pending.json",
      }),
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

describe("AnalysisScreen", () => {
  it("shows the empty state then runs a full analysis and renders the dashboard", async () => {
    const user = userEvent.setup();
    const snapshot = makeSnapshot();
    const runAnalysis = vi.fn().mockResolvedValue({
      status: "analyzed",
      result: {
        mode: "full",
        seed: 42,
        generatedAt: NOW,
        statsPath: "data/safe/stats/stats.json",
        composerCalls: 2,
        profilesWritten: ["profile/style_en.md", "profile/style_ar.md"],
        languages: snapshot.languages,
      },
      snapshot,
    } satisfies AnalysisOutcome);
    const api: AnalysisApi = {
      getSnapshot: vi.fn().mockResolvedValue(emptySnapshot()),
      runAnalysis,
    };

    render(<AnalysisScreen api={api} />);

    expect(await screen.findByTestId("analysis-empty")).toHaveTextContent(/No writing style yet/i);
    expect(screen.getByRole("heading", { level: 1 })).toHaveTextContent("Writing style");
    expect(screen.queryByText(/Stage \d|Safe Zone only|Private Zone/i)).not.toBeInTheDocument();
    expect(screen.queryByTestId("analysis-dashboard")).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Run analysis" }));
    await waitFor(() => expect(runAnalysis).toHaveBeenCalledWith("full", null));

    expect(await screen.findByTestId("analysis-result")).toHaveTextContent(
      /Writing style updated/i,
    );
    const resultDetails = screen.getByTestId("analysis-result-details");
    expect(resultDetails).not.toHaveAttribute("open");
    await user.click(within(resultDetails).getByText("Technical details"));
    expect(screen.getByTestId("analysis-result")).toHaveTextContent(/2 Composer call/i);
    expect(screen.getByTestId("analysis-dashboard")).toBeInTheDocument();
    expect(screen.getByTestId("stats-count-en")).toHaveTextContent("180");
    expect(screen.getByTestId("stats-count-ar")).toHaveTextContent("180");
    expect(screen.getByTestId("stats-question-rate-en")).toHaveTextContent("33%");
    expect(screen.getByTestId("profile-markdown-en")).toHaveTextContent(/Warm and direct/);
    expect(screen.getByTestId("profile-markdown-ar")).toHaveTextContent(
      /Register by recipient category/,
    );
    expect(screen.queryByTestId("analysis-empty")).not.toBeInTheDocument();
  });

  it("runs a quick provisional analysis with an explicit seed", async () => {
    const user = userEvent.setup();
    const quickSnapshot = makeSnapshot({
      stats: makeStats({ mode: "quick", seed: 77 }),
      mode: "quick",
      seed: 77,
      en: {
        provisional: true,
        mode: "quick",
        sampleCount: 40,
        sampleTarget: 40,
        thin: true,
        thinState: "thin",
        thinMessage:
          "Thin data: fewer than 150 emails in English (45 found). The Style Profile is weaker; rely on retrieval plus explicit rules, and consider adding more samples (other accounts, older exports).",
        needsMoreSamples: true,
      },
    });
    const runAnalysis = vi.fn().mockResolvedValue({
      status: "analyzed",
      result: {
        mode: "quick",
        seed: 77,
        generatedAt: NOW,
        statsPath: "data/safe/stats/stats.json",
        composerCalls: 1,
        profilesWritten: ["profile/style_en.md"],
        languages: quickSnapshot.languages,
      },
      snapshot: quickSnapshot,
    } satisfies AnalysisOutcome);
    const api: AnalysisApi = {
      getSnapshot: vi.fn().mockResolvedValue(emptySnapshot()),
      runAnalysis,
    };

    render(<AnalysisScreen api={api} />);
    await screen.findByTestId("analysis-empty");

    await user.selectOptions(screen.getByLabelText("Analysis mode"), "quick");
    await user.type(screen.getByLabelText(/seed/i), "77");
    await user.click(screen.getByRole("button", { name: "Run analysis" }));

    await waitFor(() => expect(runAnalysis).toHaveBeenCalledWith("quick", 77));
    expect(await screen.findByTestId("provisional-en")).toHaveTextContent("Provisional");
    expect(screen.queryByTestId("provisional-ar")).not.toBeInTheDocument();
    expect(screen.getByTestId("profile-meta-en")).toHaveTextContent(/mode quick/);
    expect(screen.getByTestId("analysis-result")).toHaveTextContent(/seed 77/);
  });

  it("renders stats dashboard details, noise warnings, and Arabic script habits", async () => {
    const user = userEvent.setup();
    const thinSnapshot: AnalysisSnapshot = makeSnapshot({
      stats: makeStats({
        en: {
          emailCount: 45,
          thin: true,
          tooThin: false,
          thinState: "thin",
          notes: ["Thin data: fewer than 150 emails in English (45 found)."],
          noise: {
            shortEmailThresholdWords: 150,
            shortEmails: 30,
            shortShare: 0.67,
            noisy: true,
            notes: [
              "Emails under 150 words are small samples; aggregates that include them are noisy — read medians and ranges.",
            ],
          },
        },
      }),
      en: {
        emailCount: 45,
        thin: true,
        tooThin: false,
        thinState: "thin",
        thinMessage:
          "Thin data: fewer than 150 emails in English (45 found). The Style Profile is weaker; rely on retrieval plus explicit rules, and consider adding more samples (other accounts, older exports).",
        needsMoreSamples: true,
        sampleCount: 45,
      },
      ar: makeView("ar"),
    });
    const api: AnalysisApi = {
      getSnapshot: vi.fn().mockResolvedValue(thinSnapshot),
      runAnalysis: vi.fn(),
    };

    render(<AnalysisScreen api={api} />);

    expect(await screen.findByTestId("stats-card-en")).toBeInTheDocument();
    expect(screen.getByTestId("stats-state-en")).toHaveTextContent(/Limited data/i);
    expect(screen.getByTestId("thin-warning-en")).toHaveTextContent(/Limited data/i);
    expect(screen.getByTestId("noise-warning-en")).toHaveTextContent(/30 of 45/);
    expect(screen.getByTestId("noise-warning-en")).toHaveTextContent(/under 150 words/i);
    expect(screen.getByTestId("stats-words-en")).toHaveTextContent(/median 55/);
    expect(screen.getByTestId("stats-greetings-en")).toHaveTextContent(/Dear <PERSON_1>,/);
    expect(screen.getByTestId("stats-signoffs-en")).toHaveTextContent(/Best regards, <ME>/);
    expect(screen.getByTestId("stats-punctuation-en")).toHaveTextContent(/exclamation/);
    const recency = screen.getByTestId("stats-recency-en");
    expect(recency).toHaveTextContent(/Average words, recent first/);
    const recencyDetails = screen.getByTestId("stats-recency-details-en");
    expect(recencyDetails).not.toHaveAttribute("open");
    await user.click(within(recencyDetails).getByText("Technical details"));
    expect(recency).toHaveTextContent(/Half-life 365.25 days/);

    const habits = screen.getByTestId("arabic-habits");
    expect(screen.getByTestId("habits-digits")).toHaveTextContent(/arabic_indic/);
    expect(screen.getByTestId("habits-punctuation")).toHaveTextContent(/Comma: arabic/);
    expect(screen.getByTestId("habits-punctuation")).toHaveTextContent(/Question mark: arabic/);
    expect(screen.getByTestId("habits-honorifics")).toHaveTextContent(/أستاذ/);
    expect(screen.getByTestId("habits-tashkeel")).toHaveTextContent(/Tashkeel marks: 4/);
    expect(screen.getByTestId("habits-tashkeel")).toHaveTextContent(/Tatweel marks: 6/);
    expect(screen.getByTestId("habits-arabizi")).toHaveTextContent(/7abibi/);
    expect(screen.getByTestId("habits-code-switching")).toHaveTextContent(/business 40/);
    expect(screen.getByTestId("habits-code-switching")).toHaveTextContent(/technical 60/);
    expect(screen.getByTestId("habits-code-switching")).toHaveTextContent(/meeting/);
    expect(screen.getByTestId("habits-transliterated")).toHaveTextContent(/ميتنج/);
    expect(screen.getByTestId("habits-transliterated")).toHaveTextContent(/meeting/);
    expect(habits).toBeInTheDocument();

    const arProfile = screen.getByTestId("profile-markdown-ar");
    expect(arProfile).toHaveAttribute("dir", "auto");
    expect(arProfile).toHaveTextContent(/register: MSA/);
    expect(arProfile).toHaveTextContent(/confidence: medium/);
    expect(screen.getByTestId("profile-thin-en")).toHaveTextContent(/weaker/i);
    expect(screen.queryByTestId("too-thin-en")).not.toBeInTheDocument();
  });

  it("shows too-thin defaults and feedback path without loading a profile", async () => {
    const snapshot = makeSnapshot({
      stats: makeStats({
        en: {
          emailCount: 5,
          thin: true,
          tooThin: true,
          thinState: "too_thin",
          notes: [
            "Too thin for a full Style Profile: fewer than 40 emails in English (5 found).",
          ],
        },
      }),
      en: {
        emailCount: 5,
        thin: true,
        tooThin: true,
        thinState: "too_thin",
        thinMessage:
          "Too thin for a full Style Profile: fewer than 40 emails in English (5 found). Drafting uses sensible defaults and learns mainly from your feedback; add more samples (other accounts, older exports).",
        needsMoreSamples: true,
        profileBuilt: false,
        profileMarkdown: null,
        sampleCount: 5,
        defaultsNote:
          "Sensible defaults apply until more sent emails are available. Drafts learn mainly from your feedback.",
        feedbackPath: "feedback/pending.json",
      },
      ar: {
        thin: true,
        thinState: "thin",
        thinMessage: "Thin data: fewer than 150 emails in Arabic.",
        needsMoreSamples: true,
        sampleCount: 50,
      },
    });
    const api: AnalysisApi = {
      getSnapshot: vi.fn().mockResolvedValue(snapshot),
      runAnalysis: vi.fn(),
    };

    render(<AnalysisScreen api={api} />);

    const tooThin = await screen.findByTestId("too-thin-en");
    expect(tooThin).toHaveTextContent(/Not enough emails for a full writing style/i);
    expect(tooThin).toHaveTextContent(/sensible defaults/i);
    expect(tooThin).toHaveTextContent(/feedback/i);
    expect(screen.getByTestId("defaults-note-en")).toHaveTextContent(/Sensible defaults/i);
    expect(screen.getByTestId("feedback-path-details-en")).not.toHaveAttribute("open");
    expect(screen.getByTestId("too-thin-en")).toHaveTextContent(/feedback\/pending\.json/);
    expect(screen.getByTestId("profile-state-en")).toHaveTextContent(
      /No full writing style yet/i,
    );
    expect(screen.queryByTestId("profile-markdown-en")).not.toBeInTheDocument();
    expect(screen.queryByTestId("profile-empty-en")).not.toBeInTheDocument();
    expect(screen.getByTestId("profile-thin-ar")).toHaveTextContent(/Limited data/i);
    expect(screen.getByTestId("profile-markdown-ar")).toBeInTheDocument();
    expect(screen.getByTestId("stats-state-en")).toHaveTextContent(/Not enough emails/i);
    expect(screen.getByTestId("noise-clean-en")).toBeInTheDocument();
  });

  it("shows analysis failure outcomes and request errors", async () => {
    const user = userEvent.setup();
    const failure: AnalysisOutcome = {
      status: "failure",
      code: "composer_limit",
      title: "Free usage limit reached",
      message: "OpenCode's free model usage limit was reached while writing the Style Profile.",
      hint: "Switch to the NVIDIA NIM fallback profile in Settings.",
    };
    const runAnalysis = vi
      .fn()
      .mockResolvedValueOnce(failure)
      .mockRejectedValueOnce(new Error("Tauri command failed"));
    const api: AnalysisApi = {
      getSnapshot: vi.fn().mockResolvedValue(makeSnapshot()),
      runAnalysis,
    };

    render(<AnalysisScreen api={api} />);
    await screen.findByTestId("analysis-dashboard");

    await user.click(screen.getByRole("button", { name: "Run analysis" }));
    const errorCard = await screen.findByTestId("analysis-error");
    expect(errorCard).toHaveAttribute("data-error-code", "composer_limit");
    expect(errorCard).toHaveTextContent(/Free usage limit reached/);
    expect(screen.getByTestId("analysis-error-hint")).toHaveTextContent(/NVIDIA NIM fallback/);

    await user.click(screen.getByRole("button", { name: "Run analysis" }));
    expect(await screen.findByTestId("analysis-request-error")).toHaveTextContent(
      /Tauri command failed/,
    );
    expect(screen.queryByTestId("analysis-error")).not.toBeInTheDocument();
  });

  it("offers one-click switch to the NVIDIA NIM fallback on free-limit and retries on NIM", async () => {
    const user = userEvent.setup();
    const snapshot = makeSnapshot();
    const runAnalysis = vi
      .fn()
      .mockResolvedValueOnce({
        status: "failure",
        code: "composer_limit",
        title: "Free usage limit reached",
        message: "OpenCode's free model usage limit was reached while writing the Style Profile.",
        hint: "Switch to the NVIDIA NIM fallback profile with one click.",
        canSwitchToFallback: true,
      } satisfies AnalysisOutcome)
      .mockResolvedValueOnce({
        status: "analyzed",
        result: {
          mode: "full",
          seed: 42,
          generatedAt: NOW,
          statsPath: "data/safe/stats/stats.json",
          composerCalls: 2,
          profilesWritten: ["profile/style_en.md", "profile/style_ar.md"],
          languages: snapshot.languages,
        },
        snapshot,
      } satisfies AnalysisOutcome);
    invokeMock.mockResolvedValueOnce({
      profiles: [],
      activeProfileId: "nvidia-nim",
      nimKeySaved: true,
    });
    const api: AnalysisApi = {
      getSnapshot: vi.fn().mockResolvedValue(snapshot),
      runAnalysis,
    };
    render(<AnalysisScreen api={api} />);
    await screen.findByTestId("analysis-dashboard");
    await user.click(screen.getByRole("button", { name: "Run analysis" }));
    await screen.findByTestId("analysis-error");
    await user.click(screen.getByRole("button", { name: "Switch to NVIDIA NIM fallback" }));
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith("set_active_profile", {
        profileId: "nvidia-nim",
      }),
    );
    expect(screen.queryByTestId("analysis-error")).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Run analysis" }));
    expect(await screen.findByTestId("analysis-result")).toBeInTheDocument();
    expect(runAnalysis).toHaveBeenCalledTimes(2);
  });

  it("shows a load error with retry recovery", async () => {
    const user = userEvent.setup();
    const getSnapshot = vi
      .fn()
      .mockRejectedValueOnce(new Error("snapshot unavailable"))
      .mockResolvedValueOnce(makeSnapshot());
    const api: AnalysisApi = {
      getSnapshot,
      runAnalysis: vi.fn(),
    };

    render(<AnalysisScreen api={api} />);

    expect(await screen.findByTestId("analysis-load-error")).toHaveTextContent(
      /snapshot unavailable/,
    );
    await user.click(screen.getByRole("button", { name: "Try again" }));
    expect(await screen.findByTestId("analysis-dashboard")).toBeInTheDocument();
    expect(getSnapshot).toHaveBeenCalledTimes(2);
  });

  it("disables Run while analysis is in progress", async () => {
    const user = userEvent.setup();
    const pending: { resolve?: (outcome: AnalysisOutcome) => void } = {};
    const snapshot = makeSnapshot();
    const runAnalysis = vi.fn(
      () =>
        new Promise<AnalysisOutcome>((resolve) => {
          pending.resolve = resolve;
        }),
    );
    const api: AnalysisApi = {
      getSnapshot: vi.fn().mockResolvedValue(snapshot),
      runAnalysis,
    };

    render(<AnalysisScreen api={api} />);
    await screen.findByTestId("analysis-dashboard");
    const button = screen.getByRole("button", { name: "Run analysis" });
    await user.click(button);
    expect(screen.getByRole("button", { name: /Running analysis/ })).toBeDisabled();
    expect(screen.getByRole("button", { name: /Running analysis/ })).toHaveAttribute(
      "aria-busy",
      "true",
    );

    pending.resolve?.({
      status: "analyzed",
      result: {
        mode: "full",
        seed: 42,
        generatedAt: NOW,
        statsPath: "data/safe/stats/stats.json",
        composerCalls: 2,
        profilesWritten: ["profile/style_en.md", "profile/style_ar.md"],
        languages: snapshot.languages,
      },
      snapshot,
    });
    expect(await screen.findByTestId("analysis-result")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Run analysis" })).toBeEnabled();
  });
});

describe("App Analyze navigation", () => {
  it("opens the Analyze screen from the sidebar and loads the snapshot", async () => {
    invokeMock.mockImplementation(((command: string) => {
      if (command === "get_free_model_profile") {
        return Promise.resolve(freeProfile);
      }
      if (command === "get_setup_snapshot") {
        return Promise.resolve(completedWorkspace);
      }
      if (command === "get_analysis_snapshot") {
        return Promise.resolve(makeSnapshot());
      }
      return Promise.reject(new Error(`unexpected command: ${command}`));
    }) as typeof invoke);
    const user = userEvent.setup();

    render(<App />);
    await user.click(await screen.findByRole("button", { name: "Writing style" }));

    expect(await screen.findByTestId("analysis-screen")).toBeInTheDocument();
    expect(await screen.findByTestId("analysis-dashboard")).toBeInTheDocument();
    expect(invokeMock).toHaveBeenCalledWith("get_analysis_snapshot");
  });
});
