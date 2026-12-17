import { act, render, screen, within } from "@testing-library/react";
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
    hint: "Switch to the NVIDIA NIM fallback in Settings, or wait for the free limit to reset and try again.",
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

async function renderAndTest() {
  const user = userEvent.setup();
  render(<App />);
  await openSettings(user);
  const button = await screen.findByRole("button", { name: "Test free model" });
  expect(button).toBeEnabled();
  await user.click(button);
  return user;
}

beforeEach(() => {
  invokeMock.mockReset();
});

describe("Settings free OpenCode profile", () => {
  it("uses plain AI service copy and keeps technical profile facts behind Show details", async () => {
    queueInvoke(success);
    const user = userEvent.setup();

    render(<App />);
    await openSettings(user);

    const heading = screen.getByRole("heading", { level: 1, name: "AI service" });
    expect(heading).toBeInTheDocument();
    const header = heading.closest("header");
    expect(header).toHaveTextContent("Settings");
    expect(header).toHaveTextContent(/Choose the AI service that writes your emails/i);
    expect(screen.queryByText("Model provider")).toBeNull();
    expect(screen.queryByText("Provider profiles")).toBeNull();

    expect(
      await screen.findByText("OpenCode Free — DeepSeek V4.1 Flash"),
    ).toBeInTheDocument();
    expect(screen.getByText("Default")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Test free model" })).toBeEnabled();

    // Technical facts are collapsed behind Show details by default.
    const details = screen.getByTestId("free-model-details");
    expect(details).not.toHaveAttribute("open");
    await user.click(within(details).getByText("Show details"));
    expect(details).toHaveAttribute("open");
    expect(within(details).getByText("Provider")).toBeInTheDocument();
    expect(within(details).getByText("opencode/deepseek-v4.1-flash-free")).toBeInTheDocument();
    expect(within(details).getByText("OpenCode CLI")).toBeInTheDocument();
    expect(within(details).getByText("$0 while free (limited time)")).toBeInTheDocument();
    expect(within(details).getByText("email-writer")).toBeInTheDocument();
    expect(within(details).getByText(/200K context/)).toBeInTheDocument();

    // Free path requirement: no API key, no credential entry.
    expect(document.querySelector("input, textarea, select")).toBeNull();
    expect(invokeMock).toHaveBeenCalledWith("get_free_model_profile");
    expect(invokeMock).not.toHaveBeenCalledWith("test_free_model");
  });

  it("runs the test action and reveals reply text, tokens, and zero cost", async () => {
    queueInvoke(success);
    const fetchSpy = vi.spyOn(globalThis, "fetch");

    const user = await renderAndTest();

    const result = await screen.findByTestId("test-result");
    expect(result).toHaveTextContent("Free model is working");
    expect(screen.getByTestId("reply-text")).toHaveTextContent("OK");

    const details = within(result).getByTestId("free-test-details");
    expect(details).not.toHaveAttribute("open");
    await user.click(within(details).getByText("Technical details"));
    expect(details).toHaveAttribute("open");
    expect(within(details).getByTestId("cost")).toHaveTextContent("$0.00");
    expect(within(details).getByTestId("tokens-input")).toHaveTextContent("10,106");
    expect(within(details).getByTestId("tokens-output")).toHaveTextContent("3");
    expect(within(details).getByTestId("tokens-reasoning")).toHaveTextContent("0");
    expect(within(details).getByTestId("tokens-cache-read")).toHaveTextContent("768");
    expect(within(details).getByTestId("tokens-cache-write")).toHaveTextContent("0");
    expect(within(details).getByText("opencode/deepseek-v4.1-flash-free")).toBeInTheDocument();
    expect(within(details).getByText("email-writer")).toBeInTheDocument();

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
