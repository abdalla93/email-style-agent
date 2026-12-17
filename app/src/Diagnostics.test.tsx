import { act, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { invoke } from "@tauri-apps/api/core";
import App from "./App";
import Diagnostics from "./Diagnostics";
import type {
  FreeModelProfile,
  PipelineBundleInfo,
  PipelineBundleView,
  PipelineDiagnosticsOutcome,
  PipelineSmokeReport,
  PipelineTestReport,
  SetupSnapshot,
} from "./types";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

const invokeMock = vi.mocked(invoke);

const bundleInfo: PipelineBundleInfo = {
  pipelineRoot: "H:\\work\\email\\pipeline",
  pythonExe: "H:\\work\\email\\pipeline\\vendor\\python\\python.exe",
  pythonVersion: "3.13.17",
  requiredImports: [],
  installedPackages: [],
};

const readyBundle: PipelineBundleView = { status: "ready", bundle: bundleInfo };

const missingBundle: PipelineBundleView = {
  status: "missing",
  missing: [
    "vendor/python/python.exe",
    "wheel libpff-python==20261030 (import pypff)",
  ],
  message:
    "The bundled Python pipeline is incomplete: vendor/python/python.exe, wheel libpff-python==20261030 (import pypff).",
  hint: "On the build machine run `python pipeline/scripts/vendor_python.py` and `python pipeline/scripts/vendor_wheels.py`, then rebuild the App.",
};

const passingTests: PipelineTestReport = {
  status: "passed",
  passed: 20,
  failed: 0,
  skipped: 0,
  total: 20,
  exitCode: 0,
  failedIds: [],
};

const failingTests: PipelineTestReport = {
  status: "failed",
  passed: 17,
  failed: 3,
  skipped: 1,
  total: 21,
  exitCode: 1,
  failedIds: [
    "test_redact.RedactTests.test_iban",
    "test_parse.ParseTests.test_hidden_html",
  ],
};

const passingSmoke: PipelineSmokeReport = {
  status: "passed",
  pythonVersion: "3.13.17",
  sqliteVersion: "3.50.4",
  fts5: true,
  workspaceRoundtrip: true,
  nonceVerified: true,
  exitCode: 0,
  error: null,
};

const passingOutcome: PipelineDiagnosticsOutcome = {
  status: "ran",
  bundle: bundleInfo,
  tests: passingTests,
  smoke: passingSmoke,
};

function mockCommands(handlers: {
  bundle?: PipelineBundleView | Promise<PipelineBundleView>;
  run?: PipelineDiagnosticsOutcome | Promise<PipelineDiagnosticsOutcome>;
  extra?: Record<string, unknown>;
}) {
  invokeMock.mockImplementation(((command: string) => {
    if (command === "get_pipeline_bundle" && handlers.bundle !== undefined) {
      return Promise.resolve(handlers.bundle);
    }
    if (command === "run_pipeline_diagnostics" && handlers.run !== undefined) {
      return Promise.resolve(handlers.run);
    }
    if (handlers.extra && command in handlers.extra) {
      return Promise.resolve(handlers.extra[command]);
    }
    return Promise.reject(new Error(`unexpected command: ${command}`));
  }) as typeof invoke);
}

async function renderAndRun() {
  const user = userEvent.setup();
  render(<Diagnostics />);
  const button = await screen.findByRole("button", { name: "Run diagnostics" });
  await user.click(button);
}

beforeEach(() => {
  invokeMock.mockReset();
});

describe("Diagnostics pipeline screen", () => {
  it("shows the ready bundle and runs diagnostics with passed counts and smoke roundtrip", async () => {
    mockCommands({ bundle: readyBundle, run: passingOutcome });

    render(<Diagnostics />);

    expect(
      screen.getByRole("heading", { level: 1, name: "Troubleshooting" }),
    ).toBeInTheDocument();
    expect(screen.getByText("Advanced")).toBeInTheDocument();
    expect(screen.getByText(/checks that the app's bundled helpers/i)).toBeInTheDocument();

    const ready = await screen.findByTestId("bundle-ready");
    expect(ready).toHaveTextContent("Bundled Python 3.13.17");
    expect(screen.getByTestId("bundle-python-path")).toHaveTextContent(
      "vendor\\python\\python.exe",
    );
    expect(invokeMock).toHaveBeenCalledWith("get_pipeline_bundle");
    expect(invokeMock).not.toHaveBeenCalledWith("run_pipeline_diagnostics");

    const user = userEvent.setup();
    await user.click(screen.getByRole("button", { name: "Run diagnostics" }));

    const tests = await screen.findByTestId("pipeline-tests");
    expect(tests).toHaveAttribute("data-status", "passed");
    expect(tests).toHaveTextContent("Pipeline tests passed");
    expect(screen.getByTestId("tests-passed")).toHaveTextContent("20");
    expect(screen.getByTestId("tests-failed")).toHaveTextContent("0");
    expect(screen.getByTestId("tests-skipped")).toHaveTextContent("0");
    expect(screen.getByTestId("tests-total")).toHaveTextContent("20");
    expect(screen.getByTestId("tests-exit-code")).toHaveTextContent("0");

    const smoke = screen.getByTestId("pipeline-smoke");
    expect(smoke).toHaveAttribute("data-status", "passed");
    expect(smoke).toHaveTextContent("Smoke roundtrip passed");
    expect(screen.getByTestId("smoke-python")).toHaveTextContent("3.13.17");
    expect(screen.getByTestId("smoke-sqlite")).toHaveTextContent("3.50.4");
    expect(screen.getByTestId("smoke-fts5")).toHaveTextContent("OK");
    expect(screen.getByTestId("smoke-workspace")).toHaveTextContent("OK");
    expect(screen.getByTestId("smoke-nonce")).toHaveTextContent("OK");
    expect(screen.getByTestId("smoke-exit-code")).toHaveTextContent("0");
    expect(screen.queryByTestId("smoke-error")).toBeNull();
    expect(invokeMock).toHaveBeenCalledWith("run_pipeline_diagnostics");
    expect(screen.getByRole("button", { name: "Run diagnostics" })).toBeEnabled();
  });

  it("shows failed test counts, exit status, and failed test ids", async () => {
    mockCommands({
      bundle: readyBundle,
      run: { status: "ran", bundle: bundleInfo, tests: failingTests, smoke: passingSmoke },
    });

    await renderAndRun();

    const tests = await screen.findByTestId("pipeline-tests");
    expect(tests).toHaveAttribute("data-status", "failed");
    expect(tests).toHaveTextContent("Pipeline tests failed");
    expect(screen.getByTestId("tests-passed")).toHaveTextContent("17");
    expect(screen.getByTestId("tests-failed")).toHaveTextContent("3");
    expect(screen.getByTestId("tests-skipped")).toHaveTextContent("1");
    expect(screen.getByTestId("tests-total")).toHaveTextContent("21");
    expect(screen.getByTestId("tests-exit-code")).toHaveTextContent("1");
    const failedIds = screen.getByTestId("tests-failed-ids");
    expect(failedIds).toHaveTextContent("test_redact.RedactTests.test_iban");
    expect(failedIds).toHaveTextContent("test_parse.ParseTests.test_hidden_html");
    expect(screen.getByTestId("pipeline-smoke")).toHaveAttribute("data-status", "passed");
  });

  it("disables the action while diagnostics are running", async () => {
    let resolveRun: (outcome: PipelineDiagnosticsOutcome) => void = () => {};
    const pending = new Promise<PipelineDiagnosticsOutcome>((resolve) => {
      resolveRun = resolve;
    });
    mockCommands({ bundle: readyBundle, run: pending });

    await renderAndRun();

    expect(screen.getByRole("button", { name: /Running diagnostics/ })).toBeDisabled();
    expect(screen.queryByTestId("pipeline-tests")).toBeNull();

    await act(async () => {
      resolveRun(passingOutcome);
    });

    expect(await screen.findByTestId("pipeline-tests")).toHaveAttribute(
      "data-status",
      "passed",
    );
    expect(screen.getByRole("button", { name: "Run diagnostics" })).toBeEnabled();
  });

  it("shows missing bundle state with missing items and vendor hint", async () => {
    mockCommands({ bundle: missingBundle });

    render(<Diagnostics />);

    const alert = await screen.findByTestId("bundle-missing");
    expect(alert).toHaveAttribute("role", "alert");
    expect(alert).toHaveAttribute("data-error-code", "missing_bundle");
    expect(alert).toHaveTextContent("Bundled Python pipeline is missing");
    expect(alert).toHaveTextContent(missingBundle.status === "missing" ? missingBundle.message : "");
    expect(screen.getByTestId("bundle-missing-hint")).toHaveTextContent(
      "python pipeline/scripts/vendor_python.py",
    );
    const items = screen.getByTestId("bundle-missing-items");
    expect(items).toHaveTextContent("vendor/python/python.exe");
    expect(items).toHaveTextContent("wheel libpff-python==20261030 (import pypff)");
    expect(screen.queryByRole("button", { name: "Run diagnostics" })).toBeNull();
    expect(invokeMock).not.toHaveBeenCalledWith("run_pipeline_diagnostics");
  });

  it("renders a failure outcome from the diagnostics command", async () => {
    mockCommands({
      bundle: readyBundle,
      run: {
        status: "failure",
        code: "malformed_output",
        title: "Unexpected pipeline output",
        message: "The pipeline test runner did not report a result.",
        hint: "Re-run the pipeline tests from the build machine and check the pipeline scripts.",
        missing: [],
      },
    });

    await renderAndRun();

    const alert = await screen.findByTestId("diagnostics-failure");
    expect(alert).toHaveAttribute("data-error-code", "malformed_output");
    expect(alert).toHaveTextContent("Unexpected pipeline output");
    expect(alert).toHaveTextContent("The pipeline test runner did not report a result.");
    expect(screen.getByTestId("diagnostics-failure-hint")).toHaveTextContent(
      "Re-run the pipeline tests from the build machine",
    );
    expect(screen.queryByTestId("pipeline-tests")).toBeNull();
  });

  it("renders smoke failure details while tests still pass", async () => {
    mockCommands({
      bundle: readyBundle,
      run: {
        status: "ran",
        bundle: bundleInfo,
        tests: passingTests,
        smoke: {
          status: "failed",
          pythonVersion: null,
          sqliteVersion: null,
          fts5: false,
          workspaceRoundtrip: false,
          nonceVerified: false,
          exitCode: 1,
          error: "FileNotFoundError at smoke.py:64",
        },
      },
    });

    await renderAndRun();

    expect(await screen.findByTestId("pipeline-tests")).toHaveAttribute(
      "data-status",
      "passed",
    );
    const smoke = screen.getByTestId("pipeline-smoke");
    expect(smoke).toHaveAttribute("data-status", "failed");
    expect(smoke).toHaveTextContent("Smoke roundtrip failed");
    expect(screen.getByTestId("smoke-error")).toHaveTextContent(
      "FileNotFoundError at smoke.py:64",
    );
    expect(screen.getByTestId("smoke-exit-code")).toHaveTextContent("1");
  });

  it("opens Troubleshooting from the sidebar and returns to Settings", async () => {
    const profile: FreeModelProfile = {
      id: "opencode-free",
      displayName: "OpenCode Free - DeepSeek V4.1 Flash",
      provider: "OpenCode",
      model: "opencode/deepseek-v4.1-flash-free",
      runtime: "OpenCode CLI",
      agent: "email-writer",
      priceNote: "$0 while free (limited time)",
      contextNote: "200K context - zero-retention provider",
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
        timestamp: "2026-12-15T09:00:00Z",
        workspacePath: "D:\\EmailWorkspace",
        displayNames: { latin: "Test User", arabic: "" },
        addresses: ["test@example.com"],
        syncOverride: false,
        syncRoot: null,
      },
    };
    mockCommands({
      bundle: readyBundle,
      extra: {
        get_free_model_profile: profile,
        get_setup_snapshot: snapshot,
        get_provider_profiles: {
          profiles: [],
          activeProfileId: "opencode-free",
          nimKeySaved: false,
        },
      },
    });

    const user = userEvent.setup();
    render(<App />);

    await user.click(await screen.findByRole("button", { name: "Troubleshooting" }));

    expect(await screen.findByTestId("diagnostics-screen")).toBeInTheDocument();
    expect(
      screen.getByRole("heading", { level: 1, name: "Troubleshooting" }),
    ).toBeInTheDocument();
    expect(await screen.findByTestId("bundle-ready")).toHaveTextContent(
      "Bundled Python 3.13.17",
    );
    expect(screen.queryByRole("heading", { name: "AI service" })).toBeNull();

    await user.click(screen.getByRole("button", { name: "Settings" }));
    expect(
      await screen.findByRole("heading", { level: 1, name: "AI service" }),
    ).toBeInTheDocument();
    expect(screen.queryByTestId("diagnostics-screen")).toBeNull();
  });
});
