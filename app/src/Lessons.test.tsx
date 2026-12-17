import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { invoke } from "@tauri-apps/api/core";
import App from "./App";
import LearningPanel from "./LearningPanel";
import LessonsScreen from "./LessonsScreen";
import RememberPreferencePrompt from "./RememberPreferencePrompt";
import type { LearningApi } from "./learningApi";
import type { LessonsApi } from "./lessonsApi";
import type {
  DraftView,
  FreeModelProfile,
  LearningLessonView,
  LearningOutcome,
  LessonConfirmOutcome,
  LessonPendingQuestionView,
  LessonRuleView,
  LessonsSnapshot,
  LessonsSnapshotOutcome,
  SetupSnapshot,
} from "./types";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
const invokeMock = vi.mocked(invoke);

const NOW = "2026-12-15T12:00:00Z";

function makeRule(overrides: Partial<LessonRuleView> = {}): LessonRuleView {
  return {
    id: "lesson_20261215T120000Z",
    text: "Always use 'Thanks,' as the sign-off.",
    kind: "signoff",
    lang: "en",
    topicKey: "signoff:en",
    patternKey: "explicit|en|signoff:en|always use thanks as the sign off",
    active: true,
    createdAt: NOW,
    updatedAt: NOW,
    provenance: {
      source: "edit",
      editId: "edit_20261215T120000Z",
      mode: "draft",
      reason: "explicit_always_never_from_now_on",
      occurrences: 1,
      firstSeenAt: NOW,
      lastSeenAt: NOW,
      explicitMarker: true,
      editIds: ["edit_20261215T120000Z"],
    },
    supersedes: [],
    supersededBy: null,
    supersededAt: null,
    ...overrides,
  };
}

function makePending(
  overrides: Partial<LessonPendingQuestionView> = {},
): LessonPendingQuestionView {
  return {
    id: "lesson_q_20261215T120000Z",
    question: "Should I remember this as a general preference?",
    proposedRule: 'Use sign-off "Thanks," instead of "Best,"',
    kind: "signoff",
    lang: "en",
    topicKey: "signoff:en",
    patternKey: "signoff|en|thanks|best",
    editId: "edit_20261215T120000Z",
    mode: "draft",
    createdAt: NOW,
    occurrences: 1,
    status: "pending",
    ...overrides,
  };
}

function makeSnapshot(overrides: Partial<LessonsSnapshot> = {}): LessonsSnapshot {
  return {
    workspacePath: "D:\\EmailWorkspace",
    hasState: true,
    updatedAt: NOW,
    rules: [],
    inactiveRules: [],
    pending: [],
    log: [],
    markdown: "# Lessons\n",
    questionText: "Should I remember this as a general preference?",
    counts: { activeRules: 0, pending: 0, logged: 0 },
    paths: {
      lessons: "profile/lessons.md",
      state: "profile/lessons_state.json",
      changelog: "profile/CHANGELOG.md",
    },
    problem: null,
    ...overrides,
  };
}

function snapshotOutcome(snapshot: LessonsSnapshot): LessonsSnapshotOutcome {
  return { status: "snapshot", snapshot };
}

function makeLessonsApi(overrides: Partial<LessonsApi> = {}): LessonsApi {
  return {
    getSnapshot: vi.fn(async () => snapshotOutcome(makeSnapshot())),
    confirm: vi.fn(async () => ({
      status: "completed",
      result: {
        action: "lesson_confirm",
        decision: "accept",
        outcome: "rule_added",
        summary:
          "Lesson remembered as a general preference: Use sign-off \"Thanks,\" instead of \"Best,\" (confirmed by you; 1 occurrence(s)).",
        rule: makeRule({ text: 'Use sign-off "Thanks," instead of "Best,"', provenance: { ...makeRule().provenance, reason: "user_confirmed", explicitMarker: false } }),
        pendingQuestion: null,
        conflict: null,
        snapshotPath: "profile/history/20261215T120000Z",
        changelogPath: "profile/CHANGELOG.md",
        lessonsPath: "profile/lessons.md",
        logPath: "profile/lessons_state.json",
      },
      snapshot: makeSnapshot(),
    }) satisfies LessonConfirmOutcome),
    ...overrides,
  };
}

beforeEach(() => {
  invokeMock.mockReset();
});

describe("LessonsScreen", () => {
  it("shows loading, empty, and load-error/retry states", async () => {
    const user = userEvent.setup();
    let resolveLoad: (value: LessonsSnapshotOutcome) => void = () => {};
    const pending = new Promise<LessonsSnapshotOutcome>((resolve) => {
      resolveLoad = resolve;
    });
    const api = makeLessonsApi({ getSnapshot: vi.fn(() => pending) });
    const { unmount } = render(<LessonsScreen api={api} />);
    expect(screen.getByTestId("lessons-loading")).toBeInTheDocument();
    resolveLoad(
      snapshotOutcome(
        makeSnapshot({
          hasState: false,
          rules: [],
          pending: [],
          log: [],
          counts: { activeRules: 0, pending: 0, logged: 0 },
        }),
      ),
    );
    expect(await screen.findByTestId("lessons-empty")).toHaveTextContent(
      "No learned preferences yet",
    );
    expect(screen.getByTestId("lessons-pending-empty")).toBeInTheDocument();
    expect(screen.getByTestId("lessons-log-empty")).toBeInTheDocument();
    unmount();

    const load = vi
      .fn()
      .mockResolvedValueOnce({
        status: "failure",
        code: "state_invalid",
        title: "Lessons state could not be read",
        message: "profile/lessons_state.json is not valid.",
        hint: "Fix the file and try again.",
      } satisfies LessonsSnapshotOutcome)
      .mockResolvedValueOnce(
        snapshotOutcome(
          makeSnapshot({
            rules: [makeRule()],
            counts: { activeRules: 1, pending: 0, logged: 1 },
          }),
        ),
      );
    render(<LessonsScreen api={makeLessonsApi({ getSnapshot: load })} />);
    expect(await screen.findByTestId("lessons-load-error")).toHaveTextContent(
      "Lessons state could not be read",
    );
    await user.click(screen.getByTestId("lessons-retry"));
    expect(await screen.findByTestId("lesson-rule-lesson_20261215T120000Z")).toBeInTheDocument();
    expect(load).toHaveBeenCalledTimes(2);
  });

  it("shows active Lessons with provenance and handles pending accept/decline", async () => {
    const user = userEvent.setup();
    const rule = makeRule({
      supersedes: ["lesson_old"],
    });
    const pending = makePending();
    const log = [
      {
        at: NOW,
        editId: "edit_20261215T120000Z",
        mode: "draft",
        outcome: "pending_confirmation",
        proposedRule: pending.proposedRule,
        summary: 'Lesson pending confirmation: "Should I remember this as a general preference?"',
      },
      {
        at: NOW,
        editId: "edit_old",
        mode: "draft",
        outcome: "rule_added",
        proposedRule: rule.text,
        summary: `Lesson added: ${rule.text}`,
      },
    ];
    const initial = makeSnapshot({
      rules: [rule],
      pending: [pending],
      log,
      counts: { activeRules: 1, pending: 1, logged: 2 },
    });
    const updated = makeSnapshot({
      rules: [
        ...initial.rules,
        makeRule({
          id: "lesson_new",
          text: pending.proposedRule,
          provenance: { ...rule.provenance, reason: "user_confirmed", explicitMarker: false },
        }),
      ],
      pending: [],
      log,
      counts: { activeRules: 2, pending: 0, logged: 2 },
    });
    const confirm = vi
      .fn()
      .mockResolvedValueOnce({
        status: "completed",
        result: {
          action: "lesson_confirm",
          decision: "decline",
          outcome: "logged_only",
          summary:
            "Lesson logged only: kept out of profile/lessons.md (you declined the general preference prompt).",
          rule: null,
          pendingQuestion: null,
          conflict: null,
          snapshotPath: "profile/history/20261215T120001Z",
          changelogPath: "profile/CHANGELOG.md",
          lessonsPath: "profile/lessons.md",
          logPath: "profile/lessons_state.json",
        },
        snapshot: makeSnapshot({ ...initial, pending: [] }),
      } satisfies LessonConfirmOutcome)
      .mockResolvedValueOnce({
        status: "completed",
        result: {
          action: "lesson_confirm",
          decision: "accept",
          outcome: "rule_added",
          summary: "Lesson remembered as a general preference: Use sign-off \"Thanks,\" instead of \"Best,\".",
          rule: updated.rules[1],
          pendingQuestion: null,
          conflict: null,
          snapshotPath: "profile/history/20261215T120002Z",
          changelogPath: "profile/CHANGELOG.md",
          lessonsPath: "profile/lessons.md",
          logPath: "profile/lessons_state.json",
        },
        snapshot: updated,
      } satisfies LessonConfirmOutcome);
    const api = makeLessonsApi({
      getSnapshot: vi.fn(async () => snapshotOutcome(initial)),
      confirm,
    });
    render(<LessonsScreen api={api} />);
    expect(await screen.findByTestId("lesson-rule-text-lesson_20261215T120000Z")).toHaveTextContent(
      "Always use 'Thanks,' as the sign-off.",
    );
    expect(screen.getByRole("heading", { level: 1 })).toHaveTextContent("What I've learned");
    expect(screen.getByRole("heading", { name: "Learned preferences" })).toBeInTheDocument();
    expect(screen.queryByText(/Stage \d|Safe Zone only|Private Zone/)).not.toBeInTheDocument();
    expect(screen.getByTestId("lesson-rule-details-lesson_20261215T120000Z")).not.toHaveAttribute(
      "open",
    );
    expect(screen.getByTestId("lesson-rule-provenance-lesson_20261215T120000Z")).toHaveTextContent(
      "edit_20261215T120000Z",
    );
    expect(screen.getByTestId("lesson-rule-provenance-lesson_20261215T120000Z")).toHaveTextContent(
      "you said always, never, or from now on",
    );
    expect(screen.getByTestId("lesson-rule-supersedes-lesson_20261215T120000Z")).toHaveTextContent(
      "newer learned preference wins",
    );
    expect(screen.getByTestId("lesson-log-0")).toHaveTextContent("rule_added");
    expect(screen.getByTestId("lesson-log-details-0")).not.toHaveAttribute("open");

    // Pending prompt: decline is the log-only/no-op path.
    expect(
      screen.getByTestId("lessons-question-lesson_q_20261215T120000Z-question"),
    ).toHaveTextContent("Should I remember this as a general preference?");
    expect(
      screen.getByTestId("lessons-question-lesson_q_20261215T120000Z-proposed"),
    ).toHaveTextContent('Use sign-off "Thanks," instead of "Best,"');
    await user.click(
      screen.getByTestId("lessons-question-lesson_q_20261215T120000Z-decline"),
    );
    await waitFor(() =>
      expect(confirm).toHaveBeenCalledWith({
        questionId: pending.id,
        decision: "decline",
      }),
    );
    expect(await screen.findByTestId("lessons-result")).toHaveAttribute(
      "data-outcome",
      "logged_only",
    );
    expect(screen.getByTestId("lessons-result-summary")).toHaveTextContent("kept out of");
    expect(screen.getByTestId("lessons-pending-empty")).toBeInTheDocument();
  });

  it("accepts a pending question and reloads the rules with provenance", async () => {
    const user = userEvent.setup();
    const pending = makePending();
    const initial = makeSnapshot({
      pending: [pending],
      counts: { activeRules: 0, pending: 1, logged: 1 },
    });
    const newRule = makeRule({
      id: "lesson_new",
      text: pending.proposedRule,
      provenance: {
        ...makeRule().provenance,
        reason: "user_confirmed",
        explicitMarker: false,
      },
    });
    const confirm = vi.fn(async () => ({
      status: "completed",
      result: {
        action: "lesson_confirm",
        decision: "accept",
        outcome: "rule_added",
        summary: "Lesson remembered as a general preference: Use sign-off \"Thanks,\" instead of \"Best,\".",
        rule: newRule,
        pendingQuestion: null,
        conflict: null,
        snapshotPath: "profile/history/20261215T120000Z",
        changelogPath: "profile/CHANGELOG.md",
        lessonsPath: "profile/lessons.md",
        logPath: "profile/lessons_state.json",
      },
      snapshot: makeSnapshot({
        rules: [newRule],
        pending: [],
        counts: { activeRules: 1, pending: 0, logged: 1 },
      }),
    }) satisfies LessonConfirmOutcome);
    render(
      <LessonsScreen
        api={makeLessonsApi({
          getSnapshot: vi.fn(async () => snapshotOutcome(initial)),
          confirm,
        })}
      />,
    );
    const accept = await screen.findByTestId(
      "lessons-question-lesson_q_20261215T120000Z-accept",
    );
    expect(accept).toHaveTextContent("Remember as a general preference");
    await user.click(accept);
    await waitFor(() =>
      expect(confirm).toHaveBeenCalledWith({ questionId: pending.id, decision: "accept" }),
    );
    expect(await screen.findByTestId("lessons-result")).toHaveAttribute(
      "data-outcome",
      "rule_added",
    );
    expect(await screen.findByTestId("lesson-rule-lesson_new")).toHaveTextContent(
      'Use sign-off "Thanks," instead of "Best,"',
    );
    expect(screen.getByTestId("lessons-result-summary")).toHaveTextContent(
      "remembered as a general preference",
    );
  });

  it("shows confirmation failure states in the prompt", async () => {
    const user = userEvent.setup();
    const api = makeLessonsApi({
      confirm: vi.fn(
        async (): Promise<LessonConfirmOutcome> => ({
          status: "failure",
          code: "unknown_question",
          title: "Lesson question not found",
          message: "That confirmation question is no longer pending.",
          hint: "Reload the Lessons screen.",
        }),
      ),
    });
    render(
      <RememberPreferencePrompt question={makePending()} api={api} testIdPrefix="prompt" />,
    );
    await user.click(screen.getByTestId("prompt-accept"));
    expect(await screen.findByTestId("prompt-error")).toHaveAttribute(
      "data-error-code",
      "unknown_question",
    );
  });
});

function makeDraft(): DraftView {
  return {
    schema: 1,
    id: "draft_1",
    createdAt: NOW,
    mode: "draft",
    request: {
      type: "payment",
      language: "en",
      recipient: "client",
      recipientCategory: "client",
      recipientAlias: "rcpt_client_a",
      context: "Please confirm the invoice payment.",
      contextSendAsTyped: false,
      contextRedacted: true,
      contextPlaceholders: [],
      rawContextInPrivateZone: false,
      privateRequestPath: null,
    },
    acceptedSuggestions: [],
    options: [
      {
        index: 1,
        variationId: "payment__en__v1",
        variationLabel: "Short casual note",
        description: "Short casual note.",
        subject: "Invoice update",
        body: "Hi <PERSON_1>,\n\nInvoice payment <AMOUNT_1>.\n\nBest,\n<ME>",
        signature: "Best,\n<ME>",
        isExtrapolation: false,
        placeholders: ["<PERSON_1>", "<AMOUNT_1>"],
        checks: {
          voicePassed: true,
          voiceIssues: [],
          factPassed: true,
          factIssues: [],
          placeholders: ["<PERSON_1>", "<AMOUNT_1>"],
          passed: true,
        },
      },
      {
        index: 2,
        variationId: "payment__en__v2",
        variationLabel: "Standard formal note",
        description: "Standard formal note.",
        subject: "Invoice confirmation",
        body: "Hi <PERSON_1>,\n\nConfirmed invoice payment <AMOUNT_1>.\n\nBest,\n<ME>",
        signature: "Best,\n<ME>",
        isExtrapolation: false,
        placeholders: ["<PERSON_1>", "<AMOUNT_1>"],
        checks: {
          voicePassed: true,
          voiceIssues: [],
          factPassed: true,
          factIssues: [],
          placeholders: ["<PERSON_1>", "<AMOUNT_1>"],
          passed: true,
        },
      },
      {
        index: 3,
        variationId: "payment__en__v3",
        variationLabel: "Detailed note",
        description: "Detailed note.",
        subject: "Detailed invoice status",
        body: "Hi <PERSON_1>,\n\nDetailed invoice payment <AMOUNT_1>.\n\nBest,\n<ME>",
        signature: "Best,\n<ME>",
        isExtrapolation: false,
        placeholders: ["<PERSON_1>", "<AMOUNT_1>"],
        checks: {
          voicePassed: true,
          voiceIssues: [],
          factPassed: true,
          factIssues: [],
          placeholders: ["<PERSON_1>", "<AMOUNT_1>"],
          passed: true,
        },
      },
    ],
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
    exemplarIds: [],
    retrieval: {
      status: "ok",
      reason: null,
      lang: "en",
      type: "payment",
      recipientFilter: "rcpt_client_a",
      context: "",
      exemplars: [],
      exemplarIds: [],
    },
    variationPlan: [],
    type: "payment",
    requestedType: "payment",
    typeUnknown: false,
    proposedType: null,
    notes: [],
    paths: {
      draftsDir: "drafts",
      draftFile: "drafts/draft_1.json",
      pending: "feedback/pending.json",
      privateRequest: null,
    },
  };
}

function makeEditOutcome(lesson: LearningLessonView | null): LearningOutcome {
  return {
    status: "completed",
    result: {
      action: "edit",
      summary:
        "Edited Option 1 (Short casual note) · 10 → 10 words (+0) · raw pair saved in Private Zone; redacted copy in feedback/edits.jsonl",
      draftId: "draft_1",
      mode: "draft",
      type: "payment",
      language: "en",
      recipientCategory: "client",
      chosenOption: 1,
      chosenVariationId: "payment__en__v1",
      chosenVariationLabel: "Short casual note",
      snapshotPath: "profile/history/20261215T120000Z",
      changelogPath: "profile/CHANGELOG.md",
      choicesPath: null,
      editsPath: "feedback/edits.jsonl",
      finalsPath: null,
      avoidedPhrasesAdded: [],
      weights: { updated: false, minShare: 0.1, changes: [], categoryPreference: null },
      lesson,
      edit: {
        editId: "edit_20261215T120000Z",
        privatePath: "data/private/edits/edit_20261215T120000Z.json",
        feedbackPath: "feedback/edits.jsonl",
        original: { subject: "Invoice update", body: "Original body" },
        final: { subject: "Invoice update", body: "Thanks body" },
        diff: {
          originalWords: 10,
          finalWords: 10,
          wordDelta: 0,
          removedPhrases: [],
          addedPhrases: [],
          greetingBefore: "Hi <PERSON_1>,",
          greetingAfter: "Hi <PERSON_1>,",
          greetingChanged: false,
          signoffBefore: "Best,",
          signoffAfter: "Thanks,",
          signoffChanged: true,
          subjectChanged: false,
        },
        critiqueProvided: false,
        critique: null,
      },
      final: null,
    },
  };
}

describe("LearningPanel Lesson prompt", () => {
  it("shows the pending 'Should I remember this as a general preference?' prompt and accepts it", async () => {
    const user = userEvent.setup();
    const pending = makePending();
    const learningApi: LearningApi = {
      pick: vi.fn(async () => makeEditOutcome(null)),
      edit: vi.fn(async () =>
        makeEditOutcome({
          action: "lesson",
          outcome: "pending_confirmation",
          summary:
            'Lesson pending confirmation: "Should I remember this as a general preference?" (proposed: Use sign-off "Thanks," instead of "Best,").',
          rule: null,
          pendingQuestion: pending,
          conflict: null,
          loggedOnly: true,
          snapshotPath: "profile/history/20261215T120000Z",
          logPath: "profile/lessons_state.json",
          lessonsPath: "profile/lessons.md",
        }),
      ),
      finalize: vi.fn(async () => makeEditOutcome(null)),
    };
    const lessonsApi = makeLessonsApi();
    render(<LearningPanel draft={makeDraft()} api={learningApi} lessonsApi={lessonsApi} />);
    await user.click(screen.getByTestId("learning-edit-apply"));
    expect(await screen.findByTestId("learning-lesson-summary")).toHaveTextContent(
      "Lesson pending confirmation",
    );
    expect(screen.getByTestId("learning-lesson-prompt-question")).toHaveTextContent(
      "Should I remember this as a general preference?",
    );
    await user.click(screen.getByTestId("learning-lesson-prompt-accept"));
    await waitFor(() =>
      expect(lessonsApi.confirm).toHaveBeenCalledWith({
        questionId: pending.id,
        decision: "accept",
      }),
    );
    expect(await screen.findByTestId("learning-lesson-prompt-result")).toHaveTextContent(
      "remembered as a general preference",
    );
  });

  it("shows a generalized Lesson and conflict notice after an explicit edit Lesson", async () => {
    const user = userEvent.setup();
    const rule = makeRule();
    const learningApi: LearningApi = {
      pick: vi.fn(async () => makeEditOutcome(null)),
      edit: vi.fn(async () =>
        makeEditOutcome({
          action: "lesson",
          outcome: "rule_added",
          summary:
            'Lesson added: Always use \'Thanks,\' as the sign-off. (explicit always/never/from now on). Superseded 1 older conflicting rule(s); newer rule wins.',
          rule: {
            ...rule,
            supersedes: ["lesson_old"],
          },
          pendingQuestion: null,
          conflict: { superseded: [{ id: "lesson_old", text: "Old rule" }], newerWins: true },
          loggedOnly: false,
          snapshotPath: "profile/history/20261215T120000Z",
          logPath: "profile/lessons_state.json",
          lessonsPath: "profile/lessons.md",
        }),
      ),
      finalize: vi.fn(async () => makeEditOutcome(null)),
    };
    render(
      <LearningPanel
        draft={makeDraft()}
        api={learningApi}
        lessonsApi={makeLessonsApi()}
      />,
    );
    await user.click(screen.getByTestId("learning-edit-apply"));
    expect(await screen.findByTestId("learning-lesson-rule")).toHaveTextContent(
      "Always use 'Thanks,' as the sign-off.",
    );
    expect(screen.getByTestId("learning-lesson-conflict")).toHaveTextContent(
      "Newer learned preference wins",
    );
    expect(screen.queryByTestId("learning-lesson-prompt")).toBeNull();
  });
});

describe("App Lessons navigation", () => {
  it("opens the Lessons view from the sidebar and loads the snapshot", async () => {
    const user = userEvent.setup();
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
    const setup: SetupSnapshot = {
      os: { id: "windows", label: "Windows" },
      workspacePath: "D:\\EmailWorkspace",
      workspaceExists: true,
      setupComplete: true,
      problem: null,
      state: {
        stage: "complete",
        status: "completed",
        timestamp: NOW,
        workspacePath: "D:\\EmailWorkspace",
        displayNames: { latin: "Mira Hanna", arabic: "ميرا حنا" },
        addresses: ["mira@example.com"],
        syncOverride: false,
        syncRoot: null,
      },
    };
    invokeMock.mockImplementation(((command: string) => {
      if (command === "get_free_model_profile") {
        return Promise.resolve(profile);
      }
      if (command === "get_setup_snapshot") {
        return Promise.resolve(setup);
      }
      if (command === "get_lessons_snapshot") {
        return Promise.resolve(
          snapshotOutcome(
            makeSnapshot({
              rules: [makeRule()],
              counts: { activeRules: 1, pending: 0, logged: 1 },
            }),
          ),
        );
      }
      return Promise.reject(new Error(`unexpected command: ${command}`));
    }) as typeof invoke);
    render(<App />);
    await user.click(await screen.findByRole("button", { name: "What I've learned" }));
    expect(await screen.findByTestId("lessons-screen")).toBeInTheDocument();
    expect(await screen.findByTestId("lesson-rule-lesson_20261215T120000Z")).toHaveTextContent(
      "Always use 'Thanks,' as the sign-off.",
    );
  });
});
