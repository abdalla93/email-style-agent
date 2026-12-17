import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { invoke } from "@tauri-apps/api/core";
import App from "./App";
import type {
  FreeModelProfile,
  SetupOutcome,
  SetupSnapshot,
  SetupState,
} from "./types";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

const invokeMock = vi.mocked(invoke);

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

const OS = { id: "windows", label: "Windows" };
const WORKSPACE = "D:\\EmailWorkspace";

function state(overrides: Partial<SetupState> = {}): SetupState {
  return {
    stage: "names",
    status: "in_progress",
    timestamp: "2026-12-15T09:00:00Z",
    workspacePath: WORKSPACE,
    displayNames: { latin: "", arabic: "" },
    addresses: [],
    syncOverride: false,
    syncRoot: null,
    ...overrides,
  };
}

function snapshot(overrides: Partial<SetupSnapshot> = {}): SetupSnapshot {
  const mergedState = overrides.state;
  return {
    os: OS,
    workspacePath: mergedState ? mergedState.workspacePath : null,
    workspaceExists: mergedState ? true : false,
    state: null,
    setupComplete: mergedState ? mergedState.status === "completed" : false,
    problem: null,
    ...overrides,
  };
}

function updated(next: SetupSnapshot): SetupOutcome {
  return { kind: "updated", snapshot: next };
}

function mockCommands(
  handlers: Record<string, (args?: Record<string, unknown>) => unknown>,
) {
  invokeMock.mockImplementation(((command: string, args?: Record<string, unknown>) => {
    const handler = handlers[command];
    if (!handler) {
      return Promise.reject(new Error(`unexpected command: ${command}`));
    }
    try {
      return Promise.resolve(handler(args));
    } catch (error) {
      return Promise.reject(error);
    }
  }) as typeof invoke);
}

beforeEach(() => {
  invokeMock.mockReset();
});

describe("App Workspace setup gate", () => {
  it("shows the first-run wizard for a fresh install and opens Settings after setup", async () => {
    const user = userEvent.setup();
    const captured: Record<string, unknown> = {};
    mockCommands({
      get_free_model_profile: () => profile,
      get_setup_snapshot: () => snapshot(),
      submit_workspace_location: (args) => {
        captured.location = args;
        return updated(snapshot({ state: state({ stage: "names" }) }));
      },
      submit_setup_names: (args) => {
        captured.names = args;
        return updated(
          snapshot({
            state: state({
              stage: "addresses",
              displayNames: { latin: "Mira Hanna", arabic: "ميرا حنا" },
            }),
          }),
        );
      },
      submit_setup_addresses: (args) => {
        captured.addresses = args;
        return updated(
          snapshot({
            state: state({
              stage: "review",
              displayNames: { latin: "Mira Hanna", arabic: "ميرا حنا" },
              addresses: ["mira@example.com"],
            }),
          }),
        );
      },
      complete_workspace_setup: () => {
        captured.complete = true;
        return updated(
          snapshot({
            state: state({
              stage: "complete",
              status: "completed",
              displayNames: { latin: "Mira Hanna", arabic: "ميرا حنا" },
              addresses: ["mira@example.com"],
            }),
            setupComplete: true,
          }),
        );
      },
      test_free_model: () => {
        throw new Error("not called");
      },
    });

    render(<App />);

    expect(await screen.findByTestId("detected-os")).toHaveTextContent("Windows");
    expect(screen.getByRole("heading", { name: "Choose a Workspace folder" })).toBeInTheDocument();
    expect(screen.queryByText("OpenCode Free — DeepSeek V4.1 Flash")).toBeNull();

    await user.type(screen.getByLabelText("Workspace folder"), WORKSPACE);
    await user.click(screen.getByRole("button", { name: "Continue" }));
    expect(captured.location).toEqual({ path: WORKSPACE, overridePhrase: null });

    await user.type(await screen.findByLabelText("Latin display name"), "Mira Hanna");
    await user.type(screen.getByLabelText("Arabic display name"), "ميرا حنا");
    await user.click(screen.getByRole("button", { name: "Continue" }));
    expect(captured.names).toEqual({
      names: { latin: "Mira Hanna", arabic: "ميرا حنا" },
    });

    await user.type(await screen.findByLabelText("Sending address 1"), "mira@example.com");
    await user.click(screen.getByRole("button", { name: "Continue" }));
    expect(captured.addresses).toEqual({ addresses: ["mira@example.com"] });

    expect(
      await screen.findByRole("heading", { name: "Review and create your Workspace" }),
    ).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Create Workspace" }));

    expect(await screen.findByTestId("setup-complete")).toHaveTextContent("Workspace ready");
    expect(captured.complete).toBe(true);

    await user.click(screen.getByRole("button", { name: "Open Workspace" }));

    expect(await screen.findByTestId("get-started-screen")).toBeInTheDocument();
    expect(screen.queryByTestId("workspace-setup")).toBeNull();
    const status = screen.getByTestId("workspace-status");
    expect(status).toHaveTextContent("Your folder");
    expect(status).toHaveTextContent(WORKSPACE);
    expect(status).toHaveTextContent("EmailWorkspace");
  });

  it("resumes an in-progress Workspace at the saved step on reopen", async () => {
    const saved = snapshot({
      state: state({
        stage: "addresses",
        displayNames: { latin: "Mira Hanna", arabic: "ميرا حنا" },
        addresses: ["mira@example.com"],
      }),
    });
    mockCommands({
      get_free_model_profile: () => profile,
      get_setup_snapshot: () => saved,
    });

    render(<App />);

    expect(await screen.findByTestId("resume-banner")).toHaveTextContent(/Resume setup/i);
    expect(screen.getByRole("heading", { name: "Sending addresses" })).toBeInTheDocument();
    expect(screen.getByLabelText("Sending address 1")).toHaveValue("mira@example.com");
    expect(screen.queryByText("OpenCode Free — DeepSeek V4.1 Flash")).toBeNull();
  });

  it("reopens directly into Get started for a completed Workspace and shows the folder in the sidebar", async () => {
    const completed = snapshot({
      state: state({
        stage: "complete",
        status: "completed",
        displayNames: { latin: "Mira Hanna", arabic: "ميرا حنا" },
        addresses: ["mira@example.com"],
      }),
      setupComplete: true,
    });
    mockCommands({
      get_free_model_profile: () => profile,
      get_setup_snapshot: () => completed,
    });

    render(<App />);

    expect(await screen.findByTestId("get-started-screen")).toBeInTheDocument();
    expect(screen.queryByTestId("workspace-setup")).toBeNull();
    expect(screen.getByTestId("workspace-status")).toHaveTextContent("Your folder");
    expect(screen.getByTestId("workspace-status")).toHaveTextContent(WORKSPACE);
  });

  it("keeps Settings available with a non-blocking note when the snapshot cannot load", async () => {
    const user = userEvent.setup();
    mockCommands({
      get_free_model_profile: () => profile,
      get_setup_snapshot: () => {
        throw new Error("workspace command unavailable");
      },
    });

    render(<App />);
    await user.click(await screen.findByRole("button", { name: "Settings" }));

    expect(
      await screen.findByText("OpenCode Free — DeepSeek V4.1 Flash"),
    ).toBeInTheDocument();
    expect(screen.getByTestId("workspace-unavailable")).toHaveTextContent(
      /Workspace setup could not load/i,
    );
    expect(screen.getByRole("button", { name: "Test free model" })).toBeEnabled();
  });
});
