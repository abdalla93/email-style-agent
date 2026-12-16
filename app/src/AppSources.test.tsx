import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { invoke } from "@tauri-apps/api/core";
import App from "./App";
import type {
  FreeModelProfile,
  SetupSnapshot,
  SourceProviderOption,
  SourcesView,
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

const providers: SourceProviderOption[] = [
  {
    id: "outlook_pst",
    label: "Outlook (classic desktop)",
    description: "Export Sent Items to a .pst file.",
    available: true,
    availabilityNote: null,
    network: false,
  },
  {
    id: "gmail_takeout",
    label: "Gmail / Google Workspace",
    description:
      "Export Gmail or Google Workspace mail with Google Takeout: Takeout → Mail, Sent label or all mail, download/unzip, then choose the .mbox, .zip, or .tgz archive.",
    available: true,
    availabilityNote: null,
    network: false,
  },
];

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

const emptySources: SourcesView = {
  providers,
  sources: [],
  problem: null,
};

beforeEach(() => {
  invokeMock.mockReset();
});

describe("App Mail sources navigation", () => {
  it("opens Mail sources from the sidebar and loads the provider list", async () => {
    invokeMock.mockImplementation(((command: string) => {
      if (command === "get_free_model_profile") {
        return Promise.resolve(profile);
      }
      if (command === "get_setup_snapshot") {
        return Promise.resolve(completedWorkspace);
      }
      if (command === "get_sources") {
        return Promise.resolve(emptySources);
      }
      return Promise.reject(new Error(`unexpected command: ${command}`));
    }) as typeof invoke);
    const user = userEvent.setup();

    render(<App />);
    await screen.findByText("OpenCode Free — DeepSeek V4.1 Flash");

    await user.click(screen.getByRole("button", { name: "Mail sources" }));

    expect(await screen.findByTestId("sources-empty")).toHaveTextContent(
      /No mail sources yet/i,
    );
    expect(invokeMock).toHaveBeenCalledWith("get_sources");
    await user.click(screen.getByRole("button", { name: "Add source" }));
    expect(
      await screen.findByRole("button", { name: "Add Outlook source" }),
    ).toBeEnabled();
    expect(
      screen.getByRole("button", { name: "Add Gmail / Google Workspace source" }),
    ).toBeEnabled();
    expect(screen.getByTestId("provider-gmail_takeout")).toHaveTextContent(/Google Takeout/i);
  });
});
