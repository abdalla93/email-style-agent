import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { invoke } from "@tauri-apps/api/core";
import App from "./App";
import type {
  FreeModelFailure,
  FreeModelProfile,
  FreeModelSuccess,
  FreeModelTestOutcome,
  NimFailure,
  NimSuccess,
  NimTestOutcome,
  ProviderProfile,
  ProviderProfilesView,
} from "./types";

import { expectNoSecretInDom } from "./test/secretAssertions";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

const invokeMock = vi.mocked(invoke);

const freeProfile: ProviderProfile = {
  id: "opencode-free",
  displayName: "OpenCode Free",
  provider: "OpenCode",
  model: "opencode/deepseek-v4.1-flash-free",
  runtime: "OpenCode CLI",
  priceNote: "$0 while free",
  contextNote: "200K context · zero-retention provider",
  summary:
    "Free DeepSeek V4.1 Flash through the OpenCode CLI using your stored OpenCode sign-in. Writer-only (email-writer) with all tools denied; no API key needed.",
  isDefault: true,
  isFallback: false,
  requiresApiKey: false,
};

const nimProfile: ProviderProfile = {
  id: "nvidia-nim",
  displayName: "NVIDIA NIM fallback",
  provider: "NVIDIA NIM",
  model: "deepseek-ai/deepseek-v4.1-flash",
  runtime: "Direct HTTPS",
  priceNote: "Free trial credits (~1,000 credits · 40 RPM)",
  contextNote: "DeepSeek V4.1 Flash · OpenAI-compatible API",
  summary:
    "Fallback DeepSeek V4.1 Flash called directly at https://integrate.api.nvidia.com/v1/chat/completions with a nvapi- key stored in Windows Credential Manager.",
  isDefault: false,
  isFallback: true,
  requiresApiKey: true,
};

const legacyFreeProfile: FreeModelProfile = {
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

const freeSuccess: FreeModelSuccess = {
  status: "success",
  replyText: "OK",
  costUsd: 0,
  tokens: { input: 10, output: 3, reasoning: 0, cacheRead: 0, cacheWrite: 0 },
  model: "opencode/deepseek-v4.1-flash-free",
  agent: "email-writer",
};

const freeLimitFailure: FreeModelFailure = {
  status: "failure",
  code: "free_limit",
  title: "Free usage limit reached",
  message: "OpenCode's free model usage limit was reached (HTTP 429).",
  hint: "Switch to the NVIDIA NIM fallback in Settings, or wait for the free limit to reset and try again.",
  canSwitchToFallback: true,
  detail: "Free usage limit reached.",
};

const nimSuccess: NimSuccess = {
  status: "success",
  replyText: "OK",
  tokens: { input: 14, output: 2, reasoning: 0, cacheRead: 0, cacheWrite: 0 },
  costNote: "NVIDIA NIM free trial credits — no per-call dollar cost is reported.",
  model: "deepseek-ai/deepseek-v4.1-flash",
  endpoint: "https://integrate.api.nvidia.com/v1/chat/completions",
};

const nimFailures: Omit<NimFailure, "status">[] = [
  {
    code: "auth_failed",
    title: "NVIDIA NIM rejected the API key (401)",
    message: "The saved NVIDIA NIM key was not accepted (HTTP 401 unauthorized).",
    hint: "Replace the key in the NVIDIA NIM fallback settings with a valid nvapi- key, save it, and test again.",
    canSwitchToFree: false,
    detail: null,
  },
  {
    code: "credits_exhausted",
    title: "NVIDIA NIM credits exhausted (402)",
    message:
      "NVIDIA NIM reported that the account has no credits left (HTTP 402 payment required).",
    hint: "Switch to the free built-in service in Settings to keep drafting, or check your NVIDIA NIM trial credits.",
    canSwitchToFree: true,
    detail: null,
  },
  {
    code: "rate_limited",
    title: "NVIDIA NIM rate limit reached (429)",
    message: "NVIDIA NIM is rate limiting requests right now (HTTP 429 too many requests).",
    hint: "Switch to the free built-in service in Settings, or wait a moment and test again.",
    canSwitchToFree: true,
    detail: null,
  },
  {
    code: "timeout",
    title: "NVIDIA NIM request timed out",
    message: "NVIDIA NIM did not respond before the request timed out.",
    hint: "Check your internet connection and try the test again.",
    canSwitchToFree: false,
    detail: null,
  },
];

function makeView(activeProfileId: string, nimKeySaved: boolean): ProviderProfilesView {
  return {
    profiles: [freeProfile, nimProfile],
    activeProfileId,
    nimKeySaved,
  };
}

interface MockOptions {
  initialActiveProfileId?: string;
  initialKeySaved?: boolean;
  freeResponse?: FreeModelTestOutcome;
  nimResponse?: NimTestOutcome;
  keyError?: string;
}

interface RecordedCall {
  command: string;
  args: unknown;
}

function installMock(options: MockOptions = {}) {
  const calls: RecordedCall[] = [];
  const state = {
    activeProfileId: options.initialActiveProfileId ?? "opencode-free",
    nimKeySaved: options.initialKeySaved ?? false,
  };

  invokeMock.mockImplementation((async (command: string, args?: unknown) => {
    calls.push({ command, args });
    switch (command) {
      case "get_free_model_profile":
        return legacyFreeProfile;
      case "get_provider_profiles":
        return makeView(state.activeProfileId, state.nimKeySaved);
      case "set_active_profile": {
        const { profileId } = args as { profileId: string };
        state.activeProfileId = profileId;
        return makeView(state.activeProfileId, state.nimKeySaved);
      }
      case "test_free_model":
        return options.freeResponse ?? freeSuccess;
      case "save_nim_api_key": {
        if (options.keyError) {
          throw new Error(options.keyError);
        }
        state.nimKeySaved = true;
        return { saved: true, storage: "Windows Credential Manager" };
      }
      case "clear_nim_api_key":
        state.nimKeySaved = false;
        return { saved: false, storage: "Windows Credential Manager" };
      case "test_nim_model":
        return options.nimResponse ?? nimSuccess;
      default:
        throw new Error(`unexpected command: ${command}`);
    }
  }) as typeof invoke);

  return { calls, state };
}

async function renderPanel() {
  const user = userEvent.setup();
  render(<App />);
  await user.click(await screen.findByRole("button", { name: "Settings" }));
  return screen.findByTestId("provider-profiles");
}

beforeEach(() => {
  invokeMock.mockReset();
});

describe("Settings AI service options", () => {
  it("lists the free built-in service and the NVIDIA NIM fallback with plain status labels", async () => {
    const { calls } = installMock();

    const panel = await renderPanel();

    expect(within(panel).getByRole("heading", { name: "Choose your AI service" })).toBeInTheDocument();
    expect(within(panel).getByText("OpenCode Free")).toBeInTheDocument();
    expect(within(panel).getByText("NVIDIA NIM fallback")).toBeInTheDocument();
    expect(within(panel).getByText("Free built-in")).toBeInTheDocument();
    expect(within(panel).getByText("Fallback")).toBeInTheDocument();
    expect(within(panel).getByTestId("profile-opencode-free")).toHaveAttribute(
      "data-active",
      "true",
    );
    expect(within(panel).getByTestId("profile-nvidia-nim")).toHaveAttribute(
      "data-active",
      "false",
    );
    expect(within(panel).getByTestId("active-badge-opencode-free")).toHaveTextContent("In use");
    expect(within(panel).getByText("Not in use")).toBeInTheDocument();
    expect(within(panel).getByTestId("nim-key-status")).toHaveTextContent(
      /no api key saved/i,
    );
    expect(within(panel).getByRole("button", { name: "Use NVIDIA NIM fallback" })).toBeEnabled();
    // Key entry stays hidden until the user asks for it.
    expect(within(panel).queryByLabelText(/NVIDIA NIM API key/i)).toBeNull();
    expect(screen.queryByText("Provider profiles")).toBeNull();
    expect(calls.some((call) => call.command === "get_provider_profiles")).toBe(true);
  });

  it("keeps technical profile facts behind Show details and reveals them on toggle", async () => {
    installMock();
    const user = userEvent.setup();

    const panel = await renderPanel();
    const details = within(panel).getByTestId("profile-details-opencode-free");
    expect(details).not.toHaveAttribute("open");
    await user.click(within(details).getByText("Show details"));
    expect(details).toHaveAttribute("open");
    expect(within(details).getByText("OpenCode")).toBeInTheDocument();
    expect(within(details).getByText("opencode/deepseek-v4.1-flash-free")).toBeInTheDocument();
    expect(within(details).getByText("OpenCode CLI")).toBeInTheDocument();
    expect(within(details).getByText("$0 while free")).toBeInTheDocument();

    const nimDetails = within(panel).getByTestId("profile-details-nvidia-nim");
    expect(nimDetails).not.toHaveAttribute("open");
    await user.click(within(nimDetails).getByText("Show details"));
    expect(nimDetails).toHaveAttribute("open");
    expect(within(nimDetails).getByText("NVIDIA NIM")).toBeInTheDocument();
    expect(within(nimDetails).getByText("deepseek-ai/deepseek-v4.1-flash")).toBeInTheDocument();
    expect(within(nimDetails).getByText("Direct HTTPS")).toBeInTheDocument();
  });

  it("accepts a pasted nvapi- key in a password field, saves it, and never shows it again", async () => {
    const { calls } = installMock();
    const user = userEvent.setup();
    const secret = "nvapi-ui-secret-0123456789";

    const panel = await renderPanel();
    await user.click(within(panel).getByRole("button", { name: "Add API key" }));

    const input = within(panel).getByLabelText(/NVIDIA NIM API key/i);
    expect(input).toHaveAttribute("type", "password");
    expect(input).toHaveAttribute("autocomplete", "off");

    await user.type(input, secret);
    expect(input).toHaveValue(secret);
    await user.click(within(panel).getByRole("button", { name: "Save key" }));

    await waitFor(() =>
      expect(within(panel).getByTestId("nim-key-status")).toHaveTextContent(
        /saved in Windows Credential Manager/i,
      ),
    );
    expect(
      calls.find((call) => call.command === "save_nim_api_key"),
    ).toEqual({ command: "save_nim_api_key", args: { apiKey: secret } });
    expect(within(panel).queryByLabelText(/NVIDIA NIM API key/i)).toBeNull();
    expect(within(panel).getByTestId("nim-key-notice")).toHaveTextContent(
      /not be shown again/i,
    );
    expect(within(panel).getByRole("button", { name: "Replace API key" })).toBeInTheDocument();
    // Key non-disclosure in the UI: never rendered or left in an input.
    expectNoSecretInDom(secret);
    expect(screen.queryByDisplayValue(secret)).toBeNull();
  });

  it("surfaces key validation errors without echoing the pasted key and clears the field", async () => {
    installMock({
      keyError: "NVIDIA NIM API keys start with nvapi-. Paste the full key and try again.",
    });
    const user = userEvent.setup();
    const badKey = "sk-not-a-nvidia-key";

    const panel = await renderPanel();
    await user.click(within(panel).getByRole("button", { name: "Add API key" }));
    const input = within(panel).getByLabelText(/NVIDIA NIM API key/i);
    await user.type(input, badKey);
    await user.click(within(panel).getByRole("button", { name: "Save key" }));

    expect(await within(panel).findByTestId("nim-key-error")).toHaveTextContent(/nvapi-/);
    expect(input).toHaveValue("");
    expectNoSecretInDom(badKey);
    expect(within(panel).getByTestId("nim-key-status")).toHaveTextContent(
      /no api key saved/i,
    );
  });

  it("runs a NIM test call and reveals reply text, usage, cost note, model, and endpoint", async () => {
    const { calls } = installMock();
    const user = userEvent.setup();
    const fetchSpy = vi.spyOn(globalThis, "fetch");

    const panel = await renderPanel();
    await user.click(within(panel).getByRole("button", { name: "Test NIM fallback" }));

    const result = await within(panel).findByTestId("nim-test-result");
    expect(result).toHaveTextContent("NIM fallback is working");
    expect(within(result).getByTestId("nim-reply-text")).toHaveTextContent("OK");

    const details = within(result).getByTestId("nim-test-details");
    expect(details).not.toHaveAttribute("open");
    await user.click(within(details).getByText("Technical details"));
    expect(details).toHaveAttribute("open");
    expect(within(details).getByTestId("nim-tokens-input")).toHaveTextContent("14");
    expect(within(details).getByTestId("nim-tokens-output")).toHaveTextContent("2");
    expect(within(details).getByTestId("nim-cost-note")).toHaveTextContent(/credits/i);
    expect(within(details).getByText("deepseek-ai/deepseek-v4.1-flash")).toBeInTheDocument();
    expect(
      within(details).getByText("https://integrate.api.nvidia.com/v1/chat/completions"),
    ).toBeInTheDocument();
    expect(calls.some((call) => call.command === "test_nim_model")).toBe(true);
    expect(fetchSpy).not.toHaveBeenCalled();
    expect(within(panel).getByRole("button", { name: "Test NIM fallback" })).toBeEnabled();
  });

  it("disables the NIM test action while the call is running", async () => {
    let resolveNim: (outcome: NimTestOutcome) => void = () => {};
    const pending = new Promise<NimTestOutcome>((resolve) => {
      resolveNim = resolve;
    });
    const { calls } = installMock();
    const original = invokeMock.getMockImplementation();
    invokeMock.mockImplementation((async (command: string, args?: unknown) => {
      if (command === "test_nim_model") {
        calls.push({ command, args });
        return pending;
      }
      return original!(command as never, args as never);
    }) as typeof invoke);
    const user = userEvent.setup();

    const panel = await renderPanel();
    await user.click(within(panel).getByRole("button", { name: "Test NIM fallback" }));

    expect(within(panel).getByRole("button", { name: /Testing NIM fallback/ })).toBeDisabled();

    await act(async () => {
      resolveNim(nimSuccess);
    });

    expect(await within(panel).findByTestId("nim-test-result")).toHaveTextContent(
      "NIM fallback is working",
    );
    expect(within(panel).getByRole("button", { name: "Test NIM fallback" })).toBeEnabled();
  });

  it.each(nimFailures)(
    "renders a distinct actionable state for NIM $code",
    async (failure) => {
      installMock({
        initialActiveProfileId: "nvidia-nim",
        nimResponse: { status: "failure", ...failure },
      });
      const user = userEvent.setup();

      const panel = await renderPanel();
      await user.click(within(panel).getByRole("button", { name: "Test NIM fallback" }));

      const alert = await within(panel).findByRole("alert");
      expect(alert).toHaveAttribute("data-error-code", failure.code);
      expect(alert).toHaveTextContent(failure.title);
      expect(alert).toHaveTextContent(failure.message);
      const hint = within(alert).getByTestId("nim-failure-hint");
      expect(hint).toHaveTextContent(failure.hint ?? "");
      if (failure.canSwitchToFree) {
        expect(hint).toHaveTextContent(/switch/i);
        expect(hint).toHaveTextContent(/free built-in service/i);
        expect(
          within(alert).getByRole("button", { name: "Switch to built-in free service" }),
        ).toBeEnabled();
      } else {
        expect(
          within(alert).queryByRole("button", { name: "Switch to built-in free service" }),
        ).toBeNull();
      }
    },
  );

  it("switches back to the free profile in one click from a 402/429 hint", async () => {
    const { calls } = installMock({
      initialActiveProfileId: "nvidia-nim",
      nimResponse: {
        status: "failure",
        ...nimFailures.find((failure) => failure.code === "credits_exhausted")!,
      },
    });
    const user = userEvent.setup();

    const panel = await renderPanel();
    expect(within(panel).getByTestId("active-badge-nvidia-nim")).toBeInTheDocument();
    await user.click(within(panel).getByRole("button", { name: "Test NIM fallback" }));

    const alert = await within(panel).findByRole("alert");
    await user.click(
      within(alert).getByRole("button", { name: "Switch to built-in free service" }),
    );

    await waitFor(() =>
      expect(within(panel).getByTestId("active-badge-opencode-free")).toBeInTheDocument(),
    );
    expect(calls.find((call) => call.command === "set_active_profile")).toEqual({
      command: "set_active_profile",
      args: { profileId: "opencode-free" },
    });
    expect(within(panel).getByTestId("profile-opencode-free")).toHaveAttribute(
      "data-active",
      "true",
    );
  });

  it("switches profiles explicitly in both directions and persists each choice", async () => {
    const { calls } = installMock();
    const user = userEvent.setup();

    const panel = await renderPanel();
    await user.click(within(panel).getByRole("button", { name: "Use NVIDIA NIM fallback" }));

    await waitFor(() =>
      expect(within(panel).getByTestId("active-badge-nvidia-nim")).toBeInTheDocument(),
    );
    expect(within(panel).getByTestId("profile-opencode-free")).toHaveAttribute(
      "data-active",
      "false",
    );
    expect(calls.filter((call) => call.command === "set_active_profile")).toEqual([
      { command: "set_active_profile", args: { profileId: "nvidia-nim" } },
    ]);

    await user.click(within(panel).getByRole("button", { name: "Use built-in free service" }));

    await waitFor(() =>
      expect(within(panel).getByTestId("active-badge-opencode-free")).toBeInTheDocument(),
    );
    expect(calls.filter((call) => call.command === "set_active_profile")).toEqual([
      { command: "set_active_profile", args: { profileId: "nvidia-nim" } },
      { command: "set_active_profile", args: { profileId: "opencode-free" } },
    ]);
  });

  it("offers one-click switch to the NIM fallback from the free-limit state", async () => {
    const { calls } = installMock({ freeResponse: freeLimitFailure });
    const user = userEvent.setup();

    render(<App />);
    await user.click(await screen.findByRole("button", { name: "Settings" }));
    const testFreeButton = await screen.findByRole("button", { name: "Test free model" });
    await user.click(testFreeButton);

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveAttribute("data-error-code", "free_limit");
    expect(within(alert).getByTestId("failure-hint")).toHaveTextContent("NVIDIA NIM");
    await user.click(
      within(alert).getByRole("button", { name: "Switch to NVIDIA NIM fallback" }),
    );

    const panel = await screen.findByTestId("provider-profiles");
    await waitFor(() =>
      expect(within(panel).getByTestId("active-badge-nvidia-nim")).toBeInTheDocument(),
    );
    expect(calls.filter((call) => call.command === "set_active_profile")).toEqual([
      { command: "set_active_profile", args: { profileId: "nvidia-nim" } },
    ]);
  });
});
