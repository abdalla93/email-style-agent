import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { invoke } from "@tauri-apps/api/core";
import App from "./App";
import RedactionReview from "./RedactionReview";
import type { ReviewApi, ReviewDiagnosticsApi } from "./reviewApi";
import type {
  CheckpointOutcome,
  FreeModelProfile,
  FullRunReport,
  PipelineDiagnosticsOutcome,
  PipelineTestReport,
  ReviewOutcome,
  ReviewSnapshot,
  SetupSnapshot,
} from "./types";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

const invokeMock = vi.mocked(invoke);

const passingTests: PipelineTestReport = {
  status: "passed",
  passed: 62,
  failed: 0,
  skipped: 0,
  total: 62,
  exitCode: 0,
  failedIds: [],
};

const failingTests: PipelineTestReport = {
  status: "failed",
  passed: 60,
  failed: 2,
  skipped: 0,
  total: 62,
  exitCode: 1,
  failedIds: [
    "test_redact.RedactionPatternTests.test_full_redaction",
    "test_full_run.FullRunTests.test_holdout",
  ],
};

function makeSnapshot(overrides: Partial<ReviewSnapshot> = {}): ReviewSnapshot {
  const base: ReviewSnapshot = {
    pilot: {
      seed: 42,
      limit: 50,
      selected: 12,
      kept: 5,
      languageCounts: { en: 3, ar: 1, mixed: 1 },
      dateRange: { from: "2026-01-05", to: "2026-02-12" },
      dropReasons: {
        auto_reply: 1,
        bounce: 1,
        calendar: 1,
        duplicate: 1,
        injection_flagged: 1,
        out_of_office: 1,
        too_short: 1,
      },
      injectionFlagged: 1,
      audit: {
        hits: 0,
        categories: {
          emails: 0,
          phones: 0,
          ids: 0,
          ibans: 0,
          cards: 0,
          amounts: 0,
          dates: 0,
          names: 0,
        },
        scannedFiles: 2,
      },
      redaction: { placeholders: { person: 4, email: 2 }, candidates: 2 },
      samples: [],
      paths: {
        parsedRaw: "data/private/parsed_raw.jsonl",
        emailsRedacted: "data/safe/emails_redacted.jsonl",
        report: "data/safe/stats/pilot_report.json",
        sideBySide: "data/private/review/side_by_side.html",
        candidates: "data/private/review/unredacted_candidates.txt",
        names: "data/private/maps/names.txt",
        placeholderMap: "data/private/maps/placeholder_map.json",
      },
      tests: null,
    },
    redaction: { placeholders: { person: 4, email: 2 }, candidates: 2 },
    audit: {
      hits: 0,
      categories: {
        emails: 0,
        phones: 0,
        ids: 0,
        ibans: 0,
        cards: 0,
        amounts: 0,
        dates: 0,
        names: 0,
      },
      scannedFiles: 2,
    },
    tests: null,
    review: {
      emails: [
        {
          id: "em_review01",
          threadId: "thr_review01",
          language: "en",
          date: "2026-01-05T09:30:00+00:00",
          raw: {
            subject: "Project update for Tarek",
            greeting: "Dear Friend One,",
            body: "Dear Friend One, Dr. Tarek sent review-sentinel@example.org the details before the meeting next week.",
            signoff: "Best, Mira Hanna",
            incomingText: "Incoming raw quote from Friend One",
          },
          redacted: {
            subject: "Project update for <PERSON_2>",
            greeting: "Dear <PERSON_1>,",
            body: "Dear <PERSON_1>, Dr. <PERSON_2> sent <EMAIL_1> the details before the meeting next week.",
            signoff: "Best, <ME>",
            incomingText: "Incoming raw quote from <PERSON_1>",
          },
          isHoldout: false,
        },
        {
          id: "em_review02",
          threadId: "thr_review02",
          language: "ar",
          date: "2026-02-12T12:00:00+00:00",
          raw: {
            subject: "تحديث",
            greeting: "تحية طيبة خالد،",
            body: "نص عربي خام لخالد قبل الموعد القادم.",
            signoff: "مع التحية،",
            incomingText: "",
          },
          redacted: {
            subject: "تحديث",
            greeting: "تحية طيبة <PERSON_3>،",
            body: "نص عربي منسوخ لـ <PERSON_3> قبل الموعد القادم.",
            signoff: "مع التحية،",
            incomingText: "",
          },
          isHoldout: true,
        },
      ],
      candidates: ["Tarek", "Zylophone"],
      names: ["Mira Hanna", "Mira", "ميرا حنا"],
    },
    fullRun: null,
    checkpoint: null,
  };
  return { ...base, ...overrides };
}

function makeApi(snapshot: ReviewSnapshot = makeSnapshot()): ReviewApi {
  return {
    getSnapshot: vi.fn().mockResolvedValue({ status: "ready", snapshot } satisfies ReviewOutcome),
    addName: vi.fn(),
    rerunRedaction: vi.fn(),
    approve: vi.fn(),
  };
}

function makeDiagnostics(
  outcome: PipelineDiagnosticsOutcome,
): ReviewDiagnosticsApi & { runDiagnostics: ReturnType<typeof vi.fn> } {
  return { runDiagnostics: vi.fn().mockResolvedValue(outcome) };
}

const ranDiagnostics = (tests: PipelineTestReport): PipelineDiagnosticsOutcome => ({
  status: "ran",
  bundle: {
    pipelineRoot: "H:\\work\\email\\pipeline",
    pythonExe: "H:\\work\\email\\pipeline\\vendor\\python\\python.exe",
    pythonVersion: "3.13.17",
    requiredImports: ["pypff", "mailparser_reply"],
    installedPackages: ["libpff-python 20261030"],
  },
  tests,
  smoke: {
    status: "passed",
    pythonVersion: "3.13.17",
    sqliteVersion: "3.50.4",
    fts5: true,
    workspaceRoundtrip: true,
    nonceVerified: true,
    exitCode: 0,
    error: null,
  },
});

function makeFullRun(): FullRunReport {
  return {
    seed: 777,
    holdoutFraction: 0.1,
    selected: 12,
    kept: 5,
    totalThreads: 4,
    learningThreads: 3,
    holdoutThreads: 1,
    learningEmails: 4,
    holdoutEmails: 1,
    languageCounts: { en: 3, ar: 1, mixed: 1 },
    dateRange: { from: "2026-01-05", to: "2026-02-12" },
    dropReasons: { too_short: 1 },
    injectionFlagged: 1,
    audit: {
      hits: 0,
      categories: {
        emails: 0,
        phones: 0,
        ids: 0,
        ibans: 0,
        cards: 0,
        amounts: 0,
        dates: 0,
        names: 0,
      },
      scannedFiles: 4,
    },
    redaction: { placeholders: { person: 4, email: 2 }, candidates: 2 },
    paths: {
      parsedRaw: "data/private/parsed_raw.jsonl",
      holdoutRaw: "data/private/holdout_raw.jsonl",
      emailsRedacted: "data/safe/emails_redacted.jsonl",
      holdoutRedacted: "data/safe/holdout_redacted.jsonl",
      report: "data/safe/stats/full_run_report.json",
      sideBySide: "data/private/review/side_by_side.html",
      candidates: "data/private/review/unredacted_candidates.txt",
      names: "data/private/maps/names.txt",
      placeholderMap: "data/private/maps/placeholder_map.json",
      auditResult: "data/private/review/audit_result.json",
    },
  };
}

beforeEach(() => {
  invokeMock.mockReset();
});

describe("Native redaction review screens", () => {
  it("renders the side-by-side raw-vs-redacted viewer, candidates, and Checkpoint 1 summary", async () => {
    const snapshot = makeSnapshot();
    const api = makeApi(snapshot);
    const diagnosticsApi = makeDiagnostics(ranDiagnostics(passingTests));
    render(<RedactionReview api={api} diagnosticsApi={diagnosticsApi} />);

    await screen.findByTestId("review-screen");
    await screen.findByTestId("side-by-side");
    expect(
      screen.getByRole("heading", { name: "Check what's hidden" }),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("heading", { name: "Original and hidden emails" }),
    ).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "Names to check" })).toBeInTheDocument();
    expect(
      screen.getByRole("heading", { name: "Review step 1: Check hidden details" }),
    ).toBeInTheDocument();
    expect(
      screen.queryByText(
        /Stage 2|Checkpoint 1|Private Zone|Safe Zone|Redaction review|Unknown-name candidates|Raw vs redacted/i,
      ),
    ).toBeNull();
    expect(screen.getByTestId("review-email-count")).toHaveTextContent("2 emails");
    expect(screen.getByTestId("review-private-note")).toHaveTextContent(
      "never sent to the AI",
    );
    const emailDetails = screen.getByTestId("review-email-details");
    expect(emailDetails).not.toHaveAttribute("open");
    expect(emailDetails).toHaveTextContent("em_review01");

    // Raw private values appear only in the in-app raw column; the redacted
    // column shows placeholders.
    const rawPanel = screen.getByTestId("raw-panel");
    const redactedPanel = screen.getByTestId("redacted-panel");
    expect(rawPanel).toHaveTextContent("Dr. Tarek");
    expect(rawPanel).toHaveTextContent("review-sentinel@example.org");
    expect(rawPanel).toHaveTextContent("Dear Friend One,");
    expect(redactedPanel).toHaveTextContent("<PERSON_2>");
    expect(redactedPanel).toHaveTextContent("<EMAIL_1>");
    expect(redactedPanel).not.toHaveTextContent("Tarek");
    expect(redactedPanel).not.toHaveTextContent("review-sentinel@example.org");
    expect(redactedPanel).not.toHaveTextContent("Friend One");

    // Switching the selected email shows the holdout Arabic record.
    const user = userEvent.setup();
    await user.click(screen.getByTestId("review-email-1"));
    expect(await screen.findByTestId("review-email-detail")).toHaveAttribute("data-id", "em_review02");
    expect(screen.getByTestId("raw-panel")).toHaveTextContent("خالد");
    expect(screen.getByTestId("redacted-panel")).toHaveTextContent("<PERSON_3>");
    expect(screen.getByTestId("redacted-panel")).not.toHaveTextContent("خالد");
    expect(screen.getByTestId("review-email-detail")).toHaveTextContent("Held-back email");

    // Names to check with add controls and re-run.
    expect(screen.getByTestId("candidate-count")).toHaveTextContent("2 names to check");
    expect(screen.getByTestId("candidate-list")).toHaveTextContent("Tarek");
    expect(screen.getByTestId("candidate-list")).toHaveTextContent("Zylophone");
    expect(screen.getByTestId("candidate-add-0")).toBeEnabled();
    expect(screen.getByTestId("rerun-redaction-button")).toBeEnabled();
    expect(screen.getByTestId("name-input")).toBeInTheDocument();

    // Review step 1 summary: counts, languages, date range, drops, injection,
    // tests, audit.
    expect(screen.getByTestId("checkpoint-kept")).toHaveTextContent("5");
    expect(screen.getByTestId("checkpoint-selected")).toHaveTextContent("12");
    expect(screen.getByTestId("checkpoint-injection-flagged")).toHaveTextContent("1");
    expect(screen.getByTestId("checkpoint-lang-en")).toHaveTextContent("3");
    expect(screen.getByTestId("checkpoint-lang-ar")).toHaveTextContent("1");
    expect(screen.getByTestId("checkpoint-lang-mixed")).toHaveTextContent("1");
    expect(screen.getByTestId("checkpoint-date-range")).toHaveTextContent(
      "2026-01-05 to 2026-02-12",
    );
    const dropDetails = screen.getByTestId("checkpoint-drop-details");
    expect(dropDetails).not.toHaveAttribute("open");
    await user.click(within(dropDetails).getByText("Technical details"));
    expect(screen.getByTestId("checkpoint-drop-reasons")).toHaveTextContent("too_short");
    expect(screen.getByTestId("checkpoint-drop-reasons")).toHaveTextContent("injection_flagged");
    expect(screen.getByTestId("checkpoint-drop-too_short")).toHaveTextContent("1");
    expect(screen.getByTestId("checkpoint-audit-result")).toHaveTextContent(
      "Privacy check passed with 0 matches",
    );
    expect(screen.getByTestId("checkpoint-audit-hits")).toHaveTextContent("0");

    // Tests have not run yet at the checkpoint: the gate is closed.
    expect(screen.getByTestId("checkpoint-tests-status")).toHaveTextContent("Not run");
    expect(screen.getByTestId("pass-checkpoint-button")).toBeDisabled();
    expect(screen.getByTestId("checkpoint-blockers")).toHaveTextContent(
      "Run the checks below",
    );
  });

  it("shows the Diagnostics test result at the checkpoint and gates the Checkpoint on failing then passing tests", async () => {
    const snapshot = makeSnapshot();
    const api = makeApi(snapshot);
    const diagnosticsApi = makeDiagnostics(ranDiagnostics(failingTests));
    diagnosticsApi.runDiagnostics
      .mockResolvedValueOnce(ranDiagnostics(failingTests))
      .mockResolvedValueOnce(ranDiagnostics(passingTests));
    const user = userEvent.setup();
    render(<RedactionReview api={api} diagnosticsApi={diagnosticsApi} />);

    await screen.findByTestId("checkpoint-panel");
    expect(screen.getByTestId("pass-checkpoint-button")).toBeDisabled();

    // Failing pipeline tests are visible at the checkpoint and keep the Checkpoint disabled.
    await user.click(screen.getByTestId("checkpoint-run-diagnostics"));
    await waitFor(() =>
      expect(screen.getByTestId("checkpoint-tests-status")).toHaveTextContent("Failed"),
    );
    expect(screen.getByTestId("checkpoint-tests-failed")).toHaveTextContent("2");
    expect(screen.getByTestId("checkpoint-tests-passed")).toHaveTextContent("60");
    const failedDetails = screen.getByTestId("checkpoint-tests-details");
    expect(failedDetails).not.toHaveAttribute("open");
    await user.click(within(failedDetails).getByText("Technical details"));
    expect(screen.getByTestId("checkpoint-tests-failed-ids")).toHaveTextContent(
      "test_redact.RedactionPatternTests.test_full_redaction",
    );
    expect(screen.getByTestId("pass-checkpoint-button")).toBeDisabled();
    expect(screen.getByTestId("checkpoint-blockers")).toHaveTextContent(
      "built-in checks failed (2 failed, 60 passed)",
    );

    // Passing Diagnostics result turns the test gate green.
    await user.click(screen.getByTestId("checkpoint-run-diagnostics"));
    await waitFor(() =>
      expect(screen.getByTestId("checkpoint-tests-status")).toHaveTextContent("Passed"),
    );
    expect(screen.getByTestId("checkpoint-tests-total")).toHaveTextContent("62");
    expect(screen.getByTestId("checkpoint-tests-failed")).toHaveTextContent("0");
    expect(screen.getByTestId("pass-checkpoint-button")).toBeEnabled();
    expect(screen.getByTestId("checkpoint-ready-note")).toHaveTextContent(
      "The checks passed and the privacy check found 0 matches",
    );
  });

  it("disables passing the Checkpoint when audit hits are greater than zero even with green tests", async () => {
    const snapshot = makeSnapshot({
      tests: passingTests,
      audit: {
        hits: 2,
        categories: {
          emails: 1,
          phones: 0,
          ids: 0,
          ibans: 0,
          cards: 0,
          amounts: 0,
          dates: 1,
          names: 0,
        },
        scannedFiles: 2,
      },
    });
    const api = makeApi(snapshot);
    const diagnosticsApi = makeDiagnostics(ranDiagnostics(passingTests));
    const user = userEvent.setup();
    render(<RedactionReview api={api} diagnosticsApi={diagnosticsApi} />);

    await screen.findByTestId("checkpoint-panel");
    expect(screen.getByTestId("checkpoint-tests-status")).toHaveTextContent("Passed");
    expect(screen.getByTestId("checkpoint-audit-result")).toHaveTextContent(
      "Privacy check found 2 possible matches",
    );
    expect(screen.getByTestId("pass-checkpoint-button")).toBeDisabled();
    expect(screen.getByTestId("checkpoint-blockers")).toHaveTextContent(
      "The privacy check found 2 possible match(es)",
    );

    // Running diagnostics green does not clear an audit hit blocker.
    await user.click(screen.getByTestId("checkpoint-run-diagnostics"));
    await waitFor(() => expect(diagnosticsApi.runDiagnostics).toHaveBeenCalledTimes(1));
    expect(screen.getByTestId("pass-checkpoint-button")).toBeDisabled();
  });

  it("shows a Diagnostics failure at the checkpoint and keeps the Checkpoint disabled", async () => {
    const api = makeApi(makeSnapshot({ tests: passingTests }));
    const diagnosticsApi = makeDiagnostics({
      status: "failure",
      code: "missing_bundle",
      title: "Bundled Python pipeline is missing",
      message: "The bundled Python interpreter is incomplete.",
      hint: "Run vendor_python.py on the build machine.",
      missing: ["vendor/python/python.exe"],
    });
    const user = userEvent.setup();
    render(<RedactionReview api={api} diagnosticsApi={diagnosticsApi} />);

    await screen.findByTestId("checkpoint-panel");
    expect(screen.getByTestId("pass-checkpoint-button")).toBeEnabled();
    await user.click(screen.getByTestId("checkpoint-run-diagnostics"));
    expect(await screen.findByTestId("checkpoint-diagnostics-error")).toHaveTextContent(
      "Bundled Python pipeline is missing",
    );
    expect(screen.getByTestId("pass-checkpoint-button")).toBeDisabled();
  });

  it("adds a name to the private map and re-runs redaction, clearing the candidate and keeping the placeholder", async () => {
    const snapshot = makeSnapshot({ tests: passingTests });
    const updated: ReviewSnapshot = {
      ...snapshot,
      redaction: { placeholders: { person: 4, email: 2 }, candidates: 1 },
      review: {
        ...snapshot.review,
        candidates: ["Zylophone"],
        names: ["Mira Hanna", "Mira", "ميرا حنا", "Tarek"],
      },
    };
    const api = makeApi(snapshot);
    vi.mocked(api.addName).mockResolvedValue({
      status: "ready",
      snapshot: updated,
    } satisfies ReviewOutcome);
    const diagnosticsApi = makeDiagnostics(ranDiagnostics(passingTests));
    const user = userEvent.setup();
    render(<RedactionReview api={api} diagnosticsApi={diagnosticsApi} />);

    await screen.findByTestId("candidate-review");
    expect(screen.getByTestId("candidate-count")).toHaveTextContent("2 names to check");
    expect(screen.getByTestId("redacted-panel")).toHaveTextContent("<PERSON_2>");

    await user.click(screen.getByTestId("candidate-add-0"));
    await waitFor(() => expect(api.addName).toHaveBeenCalledWith("Tarek"));
    await waitFor(() =>
      expect(screen.getByTestId("candidate-count")).toHaveTextContent("1 name to check"),
    );
    expect(screen.getByTestId("candidate-list")).not.toHaveTextContent("Tarek");
    expect(screen.getByTestId("candidate-list")).toHaveTextContent("Zylophone");
    // Same placeholder remains after the name-map update re-run.
    expect(screen.getByTestId("redacted-panel")).toHaveTextContent("<PERSON_2>");
    expect(screen.getByTestId("candidate-audit-hits")).toHaveTextContent("clean");
    expect(screen.getByTestId("candidate-review")).toHaveTextContent("4 names hidden");

    // Add a custom alias via the input, then explicitly re-run redaction.
    vi.mocked(api.addName).mockResolvedValue({
      status: "ready",
      snapshot: {
        ...updated,
        review: { ...updated.review, candidates: [], names: [...updated.review.names, "New Alias"] },
      },
    } satisfies ReviewOutcome);
    await user.type(screen.getByTestId("name-input"), "New Alias");
    await user.click(screen.getByTestId("add-name-button"));
    await waitFor(() => expect(api.addName).toHaveBeenCalledWith("New Alias"));
    expect(await screen.findByTestId("candidates-empty")).toBeInTheDocument();

    vi.mocked(api.rerunRedaction).mockResolvedValue({
      status: "ready",
      snapshot: { ...updated, review: { ...updated.review, candidates: [] } },
    } satisfies ReviewOutcome);
    await user.click(screen.getByTestId("rerun-redaction-button"));
    await waitFor(() => expect(api.rerunRedaction).toHaveBeenCalledTimes(1));
    expect(screen.getByTestId("candidate-audit-hits")).toHaveTextContent("clean");
  });

  it("shows an invalid-name failure from the add-name re-run without losing the snapshot", async () => {
    const api = makeApi(makeSnapshot({ tests: passingTests }));
    vi.mocked(api.addName).mockResolvedValue({
      status: "failure",
      code: "invalid_name",
      title: "Invalid name or alias",
      message: "Names cannot contain line breaks.",
      hint: "Type a single name or alias.",
    } satisfies ReviewOutcome);
    const user = userEvent.setup();
    render(<RedactionReview api={api} />);

    await screen.findByTestId("candidate-review");
    await user.type(screen.getByTestId("name-input"), "Bad Name");
    await user.click(screen.getByTestId("add-name-button"));
    const failure = await screen.findByTestId("review-action-failure");
    expect(failure).toHaveAttribute("role", "alert");
    expect(failure).toHaveAttribute("data-error-code", "invalid_name");
    expect(failure).toHaveTextContent("Invalid name or alias");
    expect(screen.getByTestId("candidate-count")).toHaveTextContent("2 names to check");
  });

  it("passes Checkpoint 1, runs the full pipeline, and renders the recorded holdout counts", async () => {
    const snapshot = makeSnapshot({
      tests: passingTests,
      review: { ...makeSnapshot().review, candidates: [] },
    });
    const api = makeApi(snapshot);
    const report = makeFullRun();
    const approved: CheckpointOutcome = {
      status: "approved",
      report,
      tests: passingTests,
      checkpoint: {
        schema: 1,
        checkpoint: 1,
        status: "approved",
        approvedAt: "2026-12-15T10:15:00Z",
        seed: 777,
        holdoutFraction: 0.1,
        tests: passingTests,
        audit: report.audit,
        totalEmails: 5,
        learningEmails: 4,
        holdoutEmails: 1,
        learningThreads: 3,
        holdoutThreads: 1,
      },
    };
    vi.mocked(api.approve).mockResolvedValue(approved);
    const user = userEvent.setup();
    render(<RedactionReview api={api} />);

    await screen.findByTestId("checkpoint-panel");
    expect(screen.queryByTestId("full-run-result")).toBeNull();
    const approveButton = screen.getByTestId("pass-checkpoint-button");
    expect(approveButton).toBeEnabled();
    expect(screen.getByTestId("checkpoint-status-badge")).toHaveTextContent(
      "Ready for review step 1",
    );

    await user.click(approveButton);
    await waitFor(() => expect(api.approve).toHaveBeenCalledTimes(1));
    const fullRun = await screen.findByTestId("full-run-result");
    expect(fullRun).toHaveTextContent("Privacy check clean");
    expect(
      fullRun.querySelector(".review-section-head p")?.textContent,
    ).toBe("Review step 1 complete");
    expect(screen.getByTestId("full-run-total-emails")).toHaveTextContent("5");
    expect(screen.getByTestId("full-run-learning-emails")).toHaveTextContent("4");
    expect(screen.getByTestId("full-run-holdout-emails")).toHaveTextContent("1");
    expect(screen.getByTestId("full-run-holdout-threads")).toHaveTextContent("1");
    expect(screen.getByTestId("full-run-total-threads")).toHaveTextContent("4");
    expect(screen.getByTestId("full-run-learning-threads")).toHaveTextContent("3");
    expect(screen.getByTestId("full-run-holdout-fraction")).toHaveTextContent("10%");
    const fullRunDetails = screen.getByTestId("full-run-details");
    expect(fullRunDetails).not.toHaveAttribute("open");
    await user.click(within(fullRunDetails).getByText("Technical details"));
    expect(fullRunDetails).toHaveAttribute("open");
    expect(screen.getByTestId("full-run-seed")).toHaveTextContent("777");
    expect(fullRunDetails).toHaveTextContent("data/safe/holdout_redacted.jsonl");
    expect(screen.getByTestId("checkpoint-passed-badge")).toHaveTextContent("Passed");
    expect(screen.getByTestId("checkpoint-passed-note")).toHaveTextContent(
      "2026-12-15T10:15:00Z",
    );
    const passedDetails = screen.getByTestId("checkpoint-passed-details");
    expect(passedDetails).not.toHaveAttribute("open");
    await user.click(within(passedDetails).getByText("Technical details"));
    expect(passedDetails).toHaveTextContent("777");
    expect(screen.getByTestId("checkpoint-status-badge")).toHaveTextContent(
      "Review step 1 passed",
    );
    expect(screen.getByTestId("pass-checkpoint-button")).toBeDisabled();
  });

  it("shows a Checkpoint failure from the workflow and keeps the Checkpoint disabled for audit hits", async () => {
    const snapshot = makeSnapshot({ tests: passingTests });
    const api = makeApi(snapshot);
    vi.mocked(api.approve).mockResolvedValue({
      status: "failure",
      code: "audit_hits",
      title: "Redaction audit found residual private data",
      message: "The Safe Zone audit found 1 residual private match(es).",
      hint: "Review the side-by-side viewer and re-run redaction.",
    } satisfies CheckpointOutcome);
    const user = userEvent.setup();
    render(<RedactionReview api={api} />);

    await screen.findByTestId("checkpoint-panel");
    await user.click(screen.getByTestId("pass-checkpoint-button"));
    const failure = await screen.findByTestId("checkpoint-failure");
    expect(failure).toHaveAttribute("role", "alert");
    expect(failure).toHaveAttribute("data-error-code", "audit_hits");
    expect(failure).toHaveTextContent("residual private match");
    expect(screen.getByTestId("checkpoint-failure-hint")).toHaveTextContent(
      "re-run redaction",
    );
    expect(screen.queryByTestId("full-run-result")).toBeNull();
  });

  it("opens Check what's hidden from the sidebar and loads only the review snapshot", async () => {
    const profile: FreeModelProfile = {
      id: "opencode-free",
      displayName: "OpenCode Free — DeepSeek V4.1 Flash",
      provider: "OpenCode",
      model: "opencode/deepseek-v4.1-flash-free",
      runtime: "OpenCode CLI",
      agent: "email-writer",
      priceNote: "$0 while free (limited time)",
      contextNote: "200K context",
      summary: "Writer-only free model.",
      isDefault: true,
    };
    const snapshot: SetupSnapshot = {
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
    const reviewSnapshot = makeSnapshot();
    invokeMock.mockImplementation(((command: string) => {
      if (command === "get_free_model_profile") {
        return Promise.resolve(profile);
      }
      if (command === "get_setup_snapshot") {
        return Promise.resolve(snapshot);
      }
      if (command === "get_provider_profiles") {
        return Promise.resolve({
          profiles: [],
          activeProfileId: "opencode-free",
          nimKeySaved: false,
        });
      }
      if (command === "get_prompt_workspace") {
        return Promise.resolve({
          kind: "failed",
          message: "not needed",
        });
      }
      if (command === "get_redaction_review") {
        return Promise.resolve({ status: "ready", snapshot: reviewSnapshot });
      }
      return Promise.reject(new Error(`unexpected command: ${command}`));
    }) as typeof invoke);
    const user = userEvent.setup();

    render(<App />);
    await user.click(await screen.findByRole("button", { name: "Check what's hidden" }));
    expect(await screen.findByTestId("review-screen")).toBeInTheDocument();
    expect(await screen.findByTestId("side-by-side")).toBeInTheDocument();
    const commands = invokeMock.mock.calls.map((call) => call[0]);
    expect(commands).toContain("get_redaction_review");
    expect(commands).not.toContain("approve_checkpoint1");
    expect(commands).not.toContain("add_private_name");
  });
});
