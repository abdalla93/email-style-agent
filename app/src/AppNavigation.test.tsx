import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { invoke } from "@tauri-apps/api/core";
import App from "./App";
import type { FreeModelProfile, SetupSnapshot } from "./types";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

const invokeMock = vi.mocked(invoke);

const profile: FreeModelProfile = {
  id: "opencode-free",
  displayName: "OpenCode Free",
  provider: "OpenCode",
  model: "opencode/deepseek-v4.1-flash-free",
  runtime: "OpenCode CLI",
  agent: "email-writer",
  priceNote: "$0 while free",
  contextNote: "200K context",
  summary: "Free built-in AI service.",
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
    timestamp: "2026-12-17T09:00:00Z",
    workspacePath: "D:\\EmailWorkspace",
    displayNames: { latin: "Mira Hanna", arabic: "ميرا حنا" },
    addresses: ["mira@example.com"],
    syncOverride: false,
    syncRoot: null,
  },
};

beforeEach(() => {
  invokeMock.mockReset();
  invokeMock.mockImplementation(((command: string) => {
    switch (command) {
      case "get_free_model_profile":
        return Promise.resolve(profile);
      case "get_setup_snapshot":
        return Promise.resolve(setup);
      case "get_provider_profiles":
        return Promise.resolve({
          profiles: [],
          activeProfileId: "opencode-free",
          nimKeySaved: false,
        });
      default:
        return Promise.reject(new Error(`not needed in navigation test: ${command}`));
    }
  }) as typeof invoke);
});

describe("App shell navigation", () => {
  it("opens on Get started with the grouped sidebar and no upcoming placeholders", async () => {
    render(<App />);

    expect(await screen.findByTestId("get-started-screen")).toBeInTheDocument();
    const nav = screen.getByRole("navigation", { name: "Sections" });
    expect(within(nav).getByRole("button", { name: "Get started" })).toHaveAttribute(
      "aria-current",
      "page",
    );
    const labels = Array.from(nav.querySelectorAll(".nav-label")).map((node) => node.textContent);
    expect(labels).toEqual(["Write", "Your writing", "Set up", "Advanced"]);
    expect(within(nav).getByRole("button", { name: "Write an email" })).toBeInTheDocument();
    expect(within(nav).getByRole("button", { name: "Reply to an email" })).toBeInTheDocument();
    expect(within(nav).getByRole("button", { name: "Writing style" })).toBeInTheDocument();
    expect(within(nav).getByRole("button", { name: "Email types" })).toBeInTheDocument();
    expect(within(nav).getByRole("button", { name: "People you email" })).toBeInTheDocument();
    expect(within(nav).getByRole("button", { name: "Saved answers" })).toBeInTheDocument();
    expect(within(nav).getByRole("button", { name: "What I've learned" })).toBeInTheDocument();
    expect(within(nav).getByRole("button", { name: "Your mail" })).toBeInTheDocument();
    expect(within(nav).getByRole("button", { name: "Try a few emails" })).toBeInTheDocument();
    expect(within(nav).getByRole("button", { name: "Check what's hidden" })).toBeInTheDocument();
    expect(within(nav).getByRole("button", { name: "Search" })).toBeInTheDocument();
    expect(within(nav).getByRole("button", { name: "Troubleshooting" })).toBeInTheDocument();
    expect(within(nav).getByRole("button", { name: "AI instructions" })).toBeInTheDocument();
    expect(within(nav).getByRole("button", { name: "Settings" })).toBeInTheDocument();
    expect(within(nav).queryByText(/Dashboard/)).toBeNull();
    expect(screen.getByTestId("workspace-status")).toHaveTextContent("Your folder");
  });

  it("moves the prompt editor out of Settings into Advanced → AI instructions", async () => {
    const user = userEvent.setup();
    render(<App />);
    await screen.findByTestId("get-started-screen");

    await user.click(screen.getByRole("button", { name: "Settings" }));
    expect(
      await screen.findByRole("heading", { level: 1, name: "AI service" }),
    ).toBeInTheDocument();
    expect(screen.queryByText("Model provider")).toBeNull();
    expect(screen.queryByTestId("prompt-editor")).toBeNull();

    await user.click(screen.getByRole("button", { name: "AI instructions" }));
    expect(await screen.findByTestId("prompt-editor")).toBeInTheDocument();
    expect(
      screen.getByRole("heading", { level: 1, name: "AI instructions" }),
    ).toBeInTheDocument();
  });
});
