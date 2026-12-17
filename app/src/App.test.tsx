import { act, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { invoke } from "@tauri-apps/api/core";
import App from "./App";
import type {
  FreeModelFailure,
  FreeModelProfile,
  FreeModelSuccess,
  FreeModelTestOutcome,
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
  summary:
    "DeepSeek V4.1 Flash 1017 through the OpenCode CLI using your stored OpenCode sign-in. Writer-only with all tools denied. No API key needed.",
  isDefault: true,
};

const success: FreeModelSuccess = {
  status: "success",
  replyText: "OK",
  costUsd: 0,
  tokens: {
    input: 10106,
    output: 3,
    reasoning: 0,
    cacheRead: 768,
    cacheWrite: 0,
  },
  model: "opencode/deepseek-v4.1-flash-free",
  agent: "email-writer",
};

const failures: FreeModelFailure[] = [
  {
    status: "failure",
    code: "opencode_missing",
    title: "OpenCode CLI not found",
    message: "The OpenCode CLI (`opencode`) was not found on PATH.",
    hint: "Install OpenCode v2.5.1 or newer and make sure `opencode` is on your PATH, then retry.",
    canSwitchToFallback: false,
    detail: null,
  },
  {
    status: "failure",
    code: "not_signed_in",
    title: "Not signed in to OpenCode",
    message: "OpenCode is installed, but it is not signed in to an OpenCode account.",
    hint: "Run `opencode auth login` in a terminal, then try again.",
    canSwitchToFallback: false,
    detail: "Not logged in",
  },
  {
    status: "failure",
    code: "free_limit",
    title: "Free usage limit reached",
    message: "OpenCode's free model usage limit was reached (HTTP 429).",
    hint: "Switch to the NVIDIA NIM fallback profile in Settings, or wait for the free limit to reset and try again.",
    canSwitchToFallback: true,
    detail: "Free usage limit reached.",
  },
  {
    status: "failure",
    code: "malformed_output",
    title: "Unexpected OpenCode output",
    message: "OpenCode returned output that was not a valid JSON event stream.",
    hint: "Make sure OpenCode is v2.5.1 or newer, then try again.",
    canSwitchToFallback: false,
    detail: null,
  },
  {
    status: "failure",
    code: "empty_output",
    title: "Empty reply from OpenCode",
    message: "OpenCode finished without returning any reply text.",
    hint: "Try the test again.",
    canSwitchToFallback: false,
    detail: null,
  },
];

function queueInvoke(testResponse: FreeModelTestOutcome | Promise<FreeModelTestOutcome>) {
  invokeMock.mockImplementation(((command: string) => {
    if (command === "get_free_model_profile") {
      return Promise.resolve(profile);
    }
    if (command === "test_free_model") {
      return Promise.resolve(testResponse);
    }
    return Promise.reject(new Error(`unexpected command: ${command}`));
  }) as typeof invoke);
}

async function openSettings(user: ReturnType<typeof userEvent.setup>): Promise<void> {
  await user.click(await screen.findByRole("button", { name: "Settings" }));
}

async function renderAndTest(): Promise<void> {
  const user = userEvent.setup();
  render(<App />);
  await openSettings(user);
  const button = await screen.findByRole("button", { name: "Test free model" });
  expect(button).toBeEnabled();
  await user.click(button);
}

beforeEach(() => {
  invokeMock.mockReset();
});

describe("Settings free OpenCode profile", () => {
  it("shows the default free OpenCode profile and test action, with no credential entry", async () => {
    queueInvoke(success);
    const user = userEvent.setup();

    render(<App />);
    await openSettings(user);

    expect(
      await screen.findByText("OpenCode Free — DeepSeek V4.1 Flash"),
    ).toBeInTheDocument();
    expect(screen.getByText("Default")).toBeInTheDocument();
    expect(screen.getAllByText("opencode/deepseek-v4.1-flash-free").length).toBeGreaterThan(0);
    expect(screen.getAllByText("OpenCode CLI").length).toBeGreaterThan(0);
    expect(screen.getByText("$0 while free (limited time)")).toBeInTheDocument();
    expect(screen.getByText("email-writer")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Test free model" })).toBeEnabled();

    // Free path requirement: no API key, no credential entry.
    expect(document.querySelector("input, textarea, select")).toBeNull();
    expect(invokeMock).toHaveBeenCalledWith("get_free_model_profile");
    expect(invokeMock).not.toHaveBeenCalledWith("test_free_model");
  });

  it("runs the test action and displays reply text, tokens, and zero cost", async () => {
    queueInvoke(success);
    const fetchSpy = vi.spyOn(globalThis, "fetch");

    await renderAndTest();

    const result = await screen.findByTestId("test-result");
    expect(result).toHaveTextContent("Free model is working");
    expect(screen.getByTestId("reply-text")).toHaveTextContent("OK");
    expect(screen.getByTestId("cost")).toHaveTextContent("$0.00");
    expect(screen.getByTestId("tokens-input")).toHaveTextContent("10,106");
    expect(screen.getByTestId("tokens-output")).toHaveTextContent("3");
    expect(screen.getByTestId("tokens-reasoning")).toHaveTextContent("0");
    expect(screen.getByTestId("tokens-cache-read")).toHaveTextContent("768");
    expect(screen.getByTestId("tokens-cache-write")).toHaveTextContent("0");

    expect(invokeMock).toHaveBeenCalledWith("test_free_model");
    expect(fetchSpy).not.toHaveBeenCalled();
    // Button is usable again after completion.
    expect(screen.getByRole("button", { name: "Test free model" })).toBeEnabled();
  });

  it("disables the action while the test is running", async () => {
    let resolveTest: (outcome: FreeModelTestOutcome) => void = () => {};
    const pending = new Promise<FreeModelTestOutcome>((resolve) => {
      resolveTest = resolve;
    });
    queueInvoke(pending);

    await renderAndTest();

    expect(screen.getByRole("button", { name: /Testing free model/ })).toBeDisabled();

    await act(async () => {
      resolveTest(success);
    });

    expect(await screen.findByTestId("test-result")).toHaveTextContent("Free model is working");
    expect(screen.getByRole("button", { name: "Test free model" })).toBeEnabled();
  });

  it.each(failures)(
    "renders distinct actionable state for $code",
    async (failure) => {
      queueInvoke(failure);

      await renderAndTest();

      const alert = await screen.findByRole("alert");
      expect(alert).toHaveAttribute("data-error-code", failure.code);
      expect(alert).toHaveTextContent(failure.title);
      expect(alert).toHaveTextContent(failure.message);
      if (failure.hint) {
        expect(screen.getByTestId("failure-hint")).toHaveTextContent(failure.hint);
      }
      if (failure.canSwitchToFallback) {
        const hint = screen.getByTestId("failure-hint");
        expect(hint).toHaveTextContent("Switch to fallback");
        expect(hint).toHaveTextContent("NVIDIA NIM");
        expect(hint).toHaveTextContent(/fallback/i);
      } else {
        expect(screen.getByTestId("failure-hint")).toHaveTextContent(/what to do next/i);
      }
      expect(alert).toHaveTextContent("OpenCode");
    },
  );
});
