import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { invoke } from "@tauri-apps/api/core";
import App from "./App";
import PilotReport from "./PilotReport";
import type { PilotApi } from "./pilotApi";
import type {
  FreeModelProfile,
  PipelineTestReport,
  PilotOutcome,
  PilotRedactedSample,
  PilotReport as PilotReportData,
  SetupSnapshot,
} from "./types";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

const invokeMock = vi.mocked(invoke);

const passingTests: PipelineTestReport = {
  status: "passed",
  passed: 54,
  failed: 0,
  skipped: 0,
  total: 54,
  exitCode: 0,
  failedIds: [],
};

function makeSamples(count: number): PilotRedactedSample[] {
  return Array.from({ length: count }, (_, index) => ({
    id: `em_sample${String(index + 1).padStart(2, "0")}`,
    language: index % 3 === 0 ? "ar" : index % 3 === 1 ? "en" : "mixed",
    subject: `Redacted subject <PERSON_${index + 1}>`,
    greeting: index % 3 === 0 ? "تحية طيبة <PERSON_1>،" : "Dear <PERSON_1>,",
    body: `Redacted body number ${index + 1}. Email <EMAIL_1>, amount <AMOUNT_1>, date <DATE_1>, call <PHONE_1>.`,
    signoff: index % 3 === 0 ? "مع التحية،" : "Best,",
    incomingText: index === 0 ? "Incoming <ME> text" : "",
  }));
}

const report: PilotReportData = {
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
    scannedFiles: 1,
  },
  redaction: {
    placeholders: { email: 2, person: 4, date: 1 },
    candidates: 3,
  },
  samples: makeSamples(10),
  paths: {
    parsedRaw: "data/private/parsed_raw.jsonl",
    emailsRedacted: "data/safe/emails_redacted.jsonl",
    report: "data/safe/stats/pilot_report.json",
    sideBySide: "data/private/review/side_by_side.html",
    candidates: "data/private/review/unredacted_candidates.txt",
    names: "data/private/maps/names.txt",
    placeholderMap: "data/private/maps/placeholder_map.json",
  },
  tests: passingTests,
};

const ranOutcome: PilotOutcome = { status: "ran", report };

function makeApi(outcome: PilotOutcome | Promise<PilotOutcome> = ranOutcome): PilotApi {
  return { runPilot: vi.fn().mockResolvedValue(outcome) };
}

beforeEach(() => {
  invokeMock.mockReset();
});

describe("Pilot report UI", () => {
  it("shows the plain Try a few emails screen and renders the report aggregates and 10 hidden emails", async () => {
    const api = makeApi();
    const user = userEvent.setup();
    render(<PilotReport api={api} />);

    expect(
      screen.getByRole("heading", { name: "Try a few emails" }),
    ).toBeInTheDocument();
    expect(
      screen.queryByText(/Stage 2|Pilot redaction|Safe Zone only|Private Zone|Redaction audit/i),
    ).toBeNull();
    const button = screen.getByRole("button", { name: "Run on a few emails" });
    expect(button).toBeEnabled();
    expect(api.runPilot).not.toHaveBeenCalled();
    expect(screen.queryByTestId("pilot-report")).toBeNull();

    await user.click(button);

    const reportView = await screen.findByTestId("pilot-report");
    expect(reportView).toBeInTheDocument();
    expect(api.runPilot).toHaveBeenCalledTimes(1);
    expect(
      within(reportView).queryByText(/Stage 2|Safe Zone|Private Zone|Pilot report|Redaction audit/i),
    ).toBeNull();

    expect(screen.getByTestId("pilot-kept")).toHaveTextContent("5");
    expect(screen.getByTestId("pilot-selected")).toHaveTextContent("12");
    expect(screen.getByTestId("pilot-injection-flagged")).toHaveTextContent("1");
    expect(screen.getByTestId("pilot-lang-en")).toHaveTextContent("3");
    expect(screen.getByTestId("pilot-lang-ar")).toHaveTextContent("1");
    expect(screen.getByTestId("pilot-lang-mixed")).toHaveTextContent("1");
    expect(screen.getByTestId("pilot-date-range")).toHaveTextContent(
      "2026-01-05 to 2026-02-12",
    );

    const drops = screen.getByTestId("pilot-drop-reasons");
    const dropDetails = screen.getByTestId("pilot-drop-details");
    expect(dropDetails).not.toHaveAttribute("open");
    expect(drops).toHaveTextContent(/7 emails were left out/);
    await user.click(within(dropDetails).getByText("Technical details"));
    expect(dropDetails).toHaveAttribute("open");
    expect(drops).toHaveTextContent("too_short");
    expect(drops).toHaveTextContent("auto_reply");
    expect(drops).toHaveTextContent("out_of_office");
    expect(drops).toHaveTextContent("injection_flagged");
    expect(screen.getByTestId("pilot-drop-too_short")).toHaveTextContent("1");

    expect(screen.getByTestId("pilot-tests-status")).toHaveTextContent("Passed");
    expect(screen.getByTestId("pilot-tests-passed")).toHaveTextContent("54");
    expect(screen.getByTestId("pilot-tests-failed")).toHaveTextContent("0");
    expect(screen.getByTestId("pilot-tests-total")).toHaveTextContent("54");

    const audit = screen.getByTestId("pilot-audit");
    expect(audit).toHaveTextContent("0 matches");
    expect(screen.getByTestId("pilot-audit-hits")).toHaveTextContent("0");
    expect(screen.getByTestId("pilot-audit-status")).toHaveTextContent("Clean");
    const auditDetails = screen.getByTestId("pilot-audit-details");
    expect(auditDetails).not.toHaveAttribute("open");
    await user.click(within(auditDetails).getByText("Technical details"));
    expect(screen.getByTestId("pilot-audit-categories")).toHaveTextContent("names: 0");

    const samples = screen.getAllByTestId("pilot-sample");
    expect(samples).toHaveLength(10);
    expect(screen.getByTestId("pilot-sample-count")).toHaveTextContent("10 emails");
    expect(samples[0]).toHaveTextContent("تحية طيبة <PERSON_1>،");
    expect(samples[0]).toHaveTextContent("Incoming <ME> text");
    expect(samples[1]).toHaveTextContent("<EMAIL_1>");

    const summaryDetails = screen.getByTestId("pilot-summary-details");
    expect(summaryDetails).not.toHaveAttribute("open");
    await user.click(within(summaryDetails).getByText("Technical details"));
    expect(screen.getByTestId("pilot-seed")).toHaveTextContent("42");

    const sampleDetails = screen.getByTestId("pilot-samples-details");
    expect(sampleDetails).not.toHaveAttribute("open");
    await user.click(within(sampleDetails).getByText("Technical details"));
    expect(sampleDetails).toHaveAttribute("open");
    expect(sampleDetails).toHaveTextContent("data/private/review/side_by_side.html");
    expect(sampleDetails).toHaveTextContent(
      "data/private/review/unredacted_candidates.txt",
    );
    expect(sampleDetails).toHaveTextContent("em_sample01");

    // Never raw mail: no addresses, passwords, or hidden sentinels in the view.
    const text = document.body.textContent ?? "";
    expect(text).not.toContain("friend@example.net");
    expect(text).not.toContain("SyntheticPass-9988");
    expect(text).not.toContain("HIDDEN-TEXT-SENTINEL");
    expect(button).toBeEnabled();
  });

  it("disables the action while the pilot is running", async () => {
    let resolvePilot: (outcome: PilotOutcome) => void = () => {};
    const pending = new Promise<PilotOutcome>((resolve) => {
      resolvePilot = resolve;
    });
    const api: PilotApi = { runPilot: vi.fn().mockReturnValue(pending) };
    const user = userEvent.setup();
    render(<PilotReport api={api} />);

    await user.click(screen.getByRole("button", { name: "Run on a few emails" }));

    expect(screen.getByRole("button", { name: /Running/ })).toBeDisabled();
    resolvePilot(ranOutcome);
    expect(await screen.findByTestId("pilot-report")).toBeInTheDocument();
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Run on a few emails" })).toBeEnabled(),
    );
  });

  it("renders clear failure states with hints for no mail, failed tests, audit hits, and timeouts", async () => {
    const failures: Array<{
      code: Extract<PilotOutcome, { status: "failure" }>["code"];
      title: string;
      message: string;
      hint: string;
    }> = [
      {
        code: "no_emails",
        title: "No imported mail found",
        message: "There are no imported .eml files in this Workspace yet.",
        hint: "Open Mail sources, add your Outlook source, and import Sent Items first.",
      },
      {
        code: "tests_failed",
        title: "Pipeline tests failed",
        message: "The pipeline test suite did not pass (2 failed).",
        hint: "Open Diagnostics to see the failed test ids.",
      },
      {
        code: "audit_hits",
        title: "Redaction audit found residual private data",
        message: "The Safe Zone audit found 2 residual private matches.",
        hint: "Review the side-by-side file and unredacted candidates, then run again.",
      },
      {
        code: "timeout",
        title: "Pilot timed out",
        message: "The pilot pipeline did not finish in time.",
        hint: "Try again with a smaller export.",
      },
    ];

    for (const item of failures) {
      const api = makeApi({
        status: "failure",
        code: item.code,
        title: item.title,
        message: item.message,
        hint: item.hint,
      });
      const user = userEvent.setup();
      const { unmount } = render(<PilotReport api={api} />);
      await user.click(screen.getByRole("button", { name: "Run on a few emails" }));
      const failure = await screen.findByTestId("pilot-failure");
      expect(failure).toHaveAttribute("role", "alert");
      expect(failure).toHaveAttribute("data-error-code", item.code);
      expect(failure).toHaveTextContent(item.title);
      expect(failure).toHaveTextContent(item.message);
      expect(screen.getByTestId("pilot-failure-hint")).toHaveTextContent(item.hint);
      expect(screen.queryByTestId("pilot-report")).toBeNull();
      unmount();
    }
  });

  it("shows a request error when the Tauri command rejects", async () => {
    const api: PilotApi = {
      runPilot: vi.fn().mockRejectedValue(new Error("command failed")),
    };
    const user = userEvent.setup();
    render(<PilotReport api={api} />);
    await user.click(screen.getByRole("button", { name: "Run on a few emails" }));
    const error = await screen.findByTestId("pilot-request-error");
    expect(error).toHaveAttribute("role", "alert");
    expect(error).toHaveTextContent("command failed");
  });

  it("opens the Pilot screen from the sidebar and invokes only the run_pilot command", async () => {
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
    invokeMock.mockImplementation(((command: string) => {
      if (command === "get_free_model_profile") {
        return Promise.resolve(profile);
      }
      if (command === "get_setup_snapshot") {
        return Promise.resolve(snapshot);
      }
      if (command === "run_pilot") {
        return Promise.resolve(ranOutcome);
      }
      return Promise.reject(new Error(`unexpected command: ${command}`));
    }) as typeof invoke);
    const user = userEvent.setup();

    render(<App />);
    await user.click(await screen.findByRole("button", { name: "Try a few emails" }));
    expect(await screen.findByTestId("pilot-screen")).toBeInTheDocument();
    expect(invokeMock).not.toHaveBeenCalledWith("run_pilot");

    await user.click(screen.getByRole("button", { name: "Run on a few emails" }));
    expect(await screen.findByTestId("pilot-report")).toBeInTheDocument();
    expect(invokeMock).toHaveBeenCalledWith("run_pilot");
    const commands = invokeMock.mock.calls.map((call) => call[0]);
    expect(commands).toContain("run_pilot");
    expect(
      commands.every((command) =>
        [
          "get_free_model_profile",
          "get_setup_snapshot",
          "get_provider_profiles",
          "get_prompt_workspace",
          "get_sources",
          "get_redaction_review",
          "get_index_snapshot",
          "get_analysis_snapshot",
          "get_draft_snapshot",
          "run_pilot",
        ].includes(command),
      ),
    ).toBe(true);
  });
});
