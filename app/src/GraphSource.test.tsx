import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import MailSources from "./MailSources";
import type { SourceApi } from "./sourceApi";
import type { SourcePicker } from "./sourcePicker";
import type {
  AddSourceOutcome,
  GraphDeviceCodeInfo,
  GraphSignInPollOutcome,
  GraphSignInStartOutcome,
  SourceImportOutcome,
  SourceImportResult,
  SourcePreview,
  SourceProviderOption,
  SourceView,
  SourcesView,
} from "./types";

vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));

const CLIENT_ID = "11111111-2222-3333-4444-555555555555";
const SIGN_IN_ID = "graph-123-1";
const SIGN_IN_ID_2 = "graph-456-2";
const USER_CODE = "ABCD-EFGH";
const VERIFICATION_URL = "https://microsoft.com/devicelogin";
const ACCOUNT = "mira@example.com";
const ACCESS_TOKEN = "synthetic-graph-access-token-hidden-91f";
const REFRESH_TOKEN = "synthetic-graph-refresh-token-hidden-42d";
const DEVICE_CODE = "synthetic-device-code-hidden-77c";

const providers: SourceProviderOption[] = [
  {
    id: "outlook_pst",
    label: "Outlook (classic desktop)",
    description: "Classic PST.",
    available: true,
    availabilityNote: null,
    network: false,
  },
  {
    id: "outlook_new_pst",
    label: "Outlook (new for Windows)",
    description: "New Outlook PST.",
    available: true,
    availabilityNote: null,
    network: false,
  },
  {
    id: "gmail_takeout",
    label: "Gmail / Google Workspace",
    description: "Takeout.",
    available: true,
    availabilityNote: null,
    network: false,
  },
  {
    id: "mbox_file",
    label: "MBOX file",
    description: "Generic mbox.",
    available: true,
    availabilityNote: null,
    network: false,
  },
  {
    id: "eml_files",
    label: "EML files",
    description: "EML folder/zip.",
    available: true,
    availabilityNote: null,
    network: false,
  },
  {
    id: "thunderbird",
    label: "Thunderbird",
    description: "Thunderbird mbox.",
    available: true,
    availabilityNote: null,
    network: false,
  },
  {
    id: "imap",
    label: "IMAP (read-only)",
    description: "Read-only IMAP.",
    available: true,
    availabilityNote: null,
    network: true,
  },
  {
    id: "microsoft_graph",
    label: "Microsoft 365 / Outlook.com (read-only)",
    description: "Read-only Sent Items through Microsoft Graph.",
    available: true,
    availabilityNote: null,
    network: true,
  },
];

function makeSource(overrides: Partial<SourceView> = {}): SourceView {
  return {
    sourceId: "src_graph_0001",
    type: "microsoft_graph",
    typeLabel: "Microsoft 365 / Outlook.com (read-only)",
    label: "Mira Graph",
    createdAt: "2026-12-16T10:00:00Z",
    status: "imported",
    importCounts: { imported: 2, skipped: 1, dropped: 1 },
    lastImportedAt: "2026-12-16T10:05:00Z",
    emlDirectory: "data/private/eml/src_graph_0001",
    manifestPath: "data/private/eml/src_graph_0001/import_manifest.jsonl",
    credentialsSaved: true,
    ...overrides,
  };
}

const graphPreview: SourcePreview = {
  pstFileName: "Microsoft 365 / Outlook.com (read-only)",
  configuredAddressCount: 2,
  folders: [
    {
      folder: "Sent Items",
      totalMessages: 4,
      fromMatchMessages: 3,
      candidate: true,
    },
  ],
  candidateFolderCount: 1,
  candidateMessageCount: 3,
  totalMessageCount: 4,
  fromMatchMessageCount: 3,
};

const reimportPreview: SourcePreview = {
  ...graphPreview,
  folders: [
    {
      folder: "Sent Items",
      totalMessages: 3,
      fromMatchMessages: 2,
      candidate: true,
    },
  ],
  candidateMessageCount: 2,
  totalMessageCount: 3,
  fromMatchMessageCount: 2,
};

const importResult: SourceImportResult = {
  sourceId: "src_graph_0001",
  imported: 2,
  skipped: 1,
  dropped: 1,
  skipReasons: { from_mismatch: 1 },
  dropReasons: { no_body: 1 },
  folders: ["Sent Items"],
  emlDirectory: "data/private/eml/src_graph_0001",
  manifestPath: "data/private/eml/src_graph_0001/import_manifest.jsonl",
};

function makePicker(overrides: Partial<SourcePicker> = {}): SourcePicker {
  return {
    pickFile: vi.fn().mockResolvedValue(null),
    pickFolder: vi.fn().mockResolvedValue(null),
    ...overrides,
  };
}

function viewWith(sources: SourceView[]): SourcesView {
  return { providers, sources, problem: null };
}

function makeApi(overrides: Partial<SourceApi> = {}): SourceApi {
  return {
    getSources: vi.fn().mockResolvedValue(viewWith([])),
    addSource: vi.fn(),
    previewSource: vi.fn(),
    importSource: vi.fn(),
    reimportSource: vi.fn(),
    getSourceCredentialsStatus: vi
      .fn()
      .mockResolvedValue({ kind: "status", status: { sourceId: "src_graph_0001", saved: true } }),
    forgetSourceCredentials: vi.fn(),
    startGraphSignIn: vi.fn(),
    startGraphReauth: vi.fn(),
    pollGraphSignIn: vi.fn(),
    cancelGraphSignIn: vi
      .fn()
      .mockImplementation(async (signInId: string) => ({ kind: "cancelled", signInId })),
    openExternalUrl: vi.fn().mockResolvedValue(undefined),
    ...overrides,
  };
}

function startedOutcome(
  signInId = SIGN_IN_ID,
  extra: Partial<GraphDeviceCodeInfo> = {},
): GraphSignInStartOutcome {
  return {
    kind: "started",
    signIn: {
      signInId,
      verificationUrl: VERIFICATION_URL,
      userCode: USER_CODE,
      expiresInSeconds: 900,
      intervalSeconds: 5,
      ...extra,
    },
  };
}

function approvedPoll(signInId = SIGN_IN_ID): GraphSignInPollOutcome {
  return { kind: "approved", signInId };
}

function addedOutcome(source: SourceView = makeSource()): AddSourceOutcome {
  const registered: SourceView = {
    ...source,
    status: "registered",
    importCounts: null,
    lastImportedAt: null,
    emlDirectory: null,
    manifestPath: null,
    credentialsSaved: false,
  };
  return { kind: "added", source: registered, view: viewWith([registered]) };
}

function importedOutcome(
  source: SourceView = makeSource(),
  result: SourceImportResult = importResult,
): SourceImportOutcome {
  return { kind: "imported", result, view: viewWith([source]) };
}

async function openGraphAddForm(
  user: ReturnType<typeof userEvent.setup>,
  api: SourceApi,
) {
  render(<MailSources api={api} picker={makePicker()} />);
  await user.click(await screen.findByRole("button", { name: "Add source" }));
  await user.click(
    await screen.findByRole("button", {
      name: "Add Microsoft 365 / Outlook.com source",
    }),
  );
  await screen.findByRole("heading", {
    name: "Add Microsoft 365 / Outlook.com source",
  });
}

async function fillGraphIdentity(
  user: ReturnType<typeof userEvent.setup>,
  label = "Mira Graph",
  clientId = CLIENT_ID,
) {
  await user.type(screen.getByLabelText("Source name"), label);
  await user.type(screen.getByLabelText("Client ID (Entra application ID)"), clientId);
}

async function signInToApproval(
  user: ReturnType<typeof userEvent.setup>,
  api: SourceApi,
  signInId = SIGN_IN_ID,
) {
  vi.mocked(api.startGraphSignIn!).mockResolvedValue(startedOutcome(signInId));
  vi.mocked(api.pollGraphSignIn!).mockResolvedValue(approvedPoll(signInId));
  await user.click(screen.getByRole("button", { name: "Sign in with Microsoft" }));
  await screen.findByTestId("graph-signed-in-status");
}

beforeEach(() => {
  vi.clearAllMocks();
});

describe("Microsoft Graph Source Type catalog and guided setup", () => {
  it("enables Microsoft 365 / Outlook.com in catalog order with guided Entra app instructions", async () => {
    const user = userEvent.setup();
    const api = makeApi();
    render(<MailSources api={api} picker={makePicker()} />);
    await user.click(await screen.findByRole("button", { name: "Add source" }));
    await screen.findByRole("heading", { name: "Add a source" });

    const cardIds = screen
      .getAllByRole("listitem")
      .map((item) => item.getAttribute("data-testid"));
    expect(cardIds).toEqual([
      "provider-outlook_pst",
      "provider-outlook_new_pst",
      "provider-gmail_takeout",
      "provider-mbox_file",
      "provider-eml_files",
      "provider-thunderbird",
      "provider-imap",
      "provider-microsoft_graph",
    ]);
    const graphCard = screen.getByTestId("provider-microsoft_graph");
    expect(graphCard).toHaveTextContent("Microsoft 365 / Outlook.com (read-only)");
    expect(graphCard).not.toHaveTextContent(/coming later/i);
    const addButton = within(graphCard).getByRole("button", {
      name: "Add Microsoft 365 / Outlook.com source",
    });
    expect(addButton).toBeEnabled();
    await user.click(addButton);
    await screen.findByRole("heading", {
      name: "Add Microsoft 365 / Outlook.com source",
    });

    const instructions = screen.getByTestId("graph-instructions");
    expect(instructions).toHaveTextContent(/free Microsoft Entra app/i);
    expect(instructions).toHaveTextContent(/Supported account types/i);
    expect(instructions).toHaveTextContent(/personal Microsoft accounts/i);
    expect(instructions).toHaveTextContent(/work or school/i);
    expect(instructions).toHaveTextContent(/Allow public client flows/i);
    expect(instructions).toHaveTextContent(/Mail\.Read/);
    expect(instructions).toHaveTextContent(/User\.Read/);
    expect(instructions).toHaveTextContent(/offline_access Mail\.Read User\.Read/);
    expect(instructions).toHaveTextContent(/no client secret/i);
    expect(instructions).toHaveTextContent(/admin consent/i);
    expect(instructions).toHaveTextContent(/no project-owned client ID/i);
    expect(instructions).toHaveTextContent(/Private Zone/i);
    expect(instructions).toHaveTextContent(/Windows Credential Manager/i);
    expect(instructions).toHaveTextContent(/read-only/i);

    const clientInput = screen.getByLabelText("Client ID (Entra application ID)");
    expect(clientInput).toHaveAttribute("type", "text");
    await user.type(clientInput, "not-a-guid");
    expect(screen.getByTestId("graph-client-id-error")).toHaveTextContent(
      /valid Entra application client ID/i,
    );
    await user.click(screen.getByRole("button", { name: "Sign in with Microsoft" }));
    expect(await screen.findByTestId("source-error")).toHaveTextContent(
      /valid Entra application client ID/i,
    );
    expect(api.startGraphSignIn).not.toHaveBeenCalled();

    await user.clear(clientInput);
    await user.type(clientInput, CLIENT_ID);
    expect(screen.queryByTestId("graph-client-id-error")).toBeNull();
    expect(
      screen.getByRole("button", { name: "Sign in with Microsoft" }),
    ).toBeEnabled();

    // Preview cannot run before sign-in completes.
    await user.type(screen.getByLabelText("Source name"), "Mira Graph");
    await user.click(screen.getByRole("button", { name: "Check Sent items" }));
    expect(await screen.findByTestId("source-error")).toHaveTextContent(
      /valid Entra application client ID and finish Microsoft sign-in/i,
    );
    expect(api.previewSource).not.toHaveBeenCalled();
  });

  it("shows the device-code verification URL and code with copy, open-browser, polling, and approval", async () => {
    const user = userEvent.setup();
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(window.navigator, "clipboard", {
      value: { writeText },
      configurable: true,
    });
    let resolveFirstPoll: (value: GraphSignInPollOutcome) => void = () => {};
    const firstPoll = new Promise<GraphSignInPollOutcome>((resolve) => {
      resolveFirstPoll = resolve;
    });
    const api = makeApi({
      startGraphSignIn: vi.fn().mockResolvedValue(
        startedOutcome(SIGN_IN_ID, {
          // Runtime extras must never be rendered even if a backend regression
          // accidentally attached secret fields to the safe sign-in object.
          ...({
            accessToken: ACCESS_TOKEN,
            refreshToken: REFRESH_TOKEN,
            deviceCode: DEVICE_CODE,
            account: ACCOUNT,
          } as unknown as Partial<GraphDeviceCodeInfo>),
        }),
      ),
      pollGraphSignIn: vi
        .fn()
        .mockReturnValueOnce(firstPoll)
        .mockResolvedValueOnce(approvedPoll()),
      previewSource: vi.fn().mockResolvedValue({ kind: "ready", preview: graphPreview }),
    });
    const consoleSpies = (["log", "info", "warn", "error", "debug"] as const).map(
      (method) => vi.spyOn(console, method).mockImplementation(() => {}),
    );
    try {
      await openGraphAddForm(user, api);
      await fillGraphIdentity(user);
      await user.click(screen.getByRole("button", { name: "Sign in with Microsoft" }));
      expect(api.startGraphSignIn).toHaveBeenCalledWith(CLIENT_ID);

      const panel = await screen.findByTestId("graph-device-panel");
      expect(within(panel).getByTestId("graph-verification-url")).toHaveTextContent(
        VERIFICATION_URL,
      );
      expect(within(panel).getByTestId("graph-user-code")).toHaveTextContent(USER_CODE);
      expect(screen.getByTestId("graph-polling-status")).toHaveTextContent(
        /Waiting for you to approve/i,
      );
      expect(screen.getByTestId("graph-expiry-note")).toHaveTextContent(/expires in 15 minutes/i);
      expect(api.pollGraphSignIn).toHaveBeenCalledWith(SIGN_IN_ID);
      expect(
        screen.getByRole("button", { name: "Sign in with Microsoft" }),
      ).toBeDisabled();

      await user.click(within(panel).getByRole("button", { name: "Copy code" }));
      expect(writeText).toHaveBeenCalledWith(USER_CODE);
      expect(await screen.findByTestId("graph-copy-status")).toHaveTextContent(
        /Code copied to clipboard/i,
      );

      await user.click(within(panel).getByRole("button", { name: "Open in browser" }));
      expect(api.openExternalUrl).toHaveBeenCalledWith(VERIFICATION_URL);
      expect(await screen.findByTestId("graph-open-status")).toHaveTextContent(
        /Opened the Microsoft verification page/i,
      );

      for (const secret of [
        ACCESS_TOKEN,
        REFRESH_TOKEN,
        DEVICE_CODE,
        ACCOUNT,
        "accessToken",
        "refreshToken",
      ]) {
        expect(document.body.textContent).not.toContain(secret);
        expect(document.body.innerHTML).not.toContain(secret);
      }
      for (const spy of consoleSpies) {
        for (const call of spy.mock.calls) {
          const text = call.map(String).join(" ");
          for (const secret of [ACCESS_TOKEN, REFRESH_TOKEN, DEVICE_CODE]) {
            expect(text).not.toContain(secret);
          }
        }
      }

      // Pending poll schedules the next poll, which approves.
      resolveFirstPoll({
        kind: "pending",
        signInId: SIGN_IN_ID,
        intervalSeconds: 0.01,
      });
      expect(await screen.findByTestId("graph-signed-in-status")).toHaveTextContent(
        /Signed in with Microsoft/i,
      );
      await waitFor(() => expect(api.pollGraphSignIn).toHaveBeenCalledTimes(2));
      expect(screen.queryByTestId("graph-device-panel")).toBeNull();
      expect(
        screen.getByRole("button", { name: "Sign in with Microsoft" }),
      ).toBeEnabled();

      await user.click(screen.getByRole("button", { name: "Check Sent items" }));
      await waitFor(() =>
        expect(api.previewSource).toHaveBeenCalledWith("microsoft_graph", {
          clientId: CLIENT_ID,
          signInId: SIGN_IN_ID,
        }),
      );
      await screen.findByRole("heading", { name: "Confirm Sent mail folders" });
    } finally {
      for (const spy of consoleSpies) {
        spy.mockRestore();
      }
    }
  });

  it("cancels sign-in, stops polling, clears the sign-in id, and allows signing in again", async () => {
    const user = userEvent.setup();
    const api = makeApi({
      startGraphSignIn: vi
        .fn()
        .mockResolvedValueOnce(startedOutcome(SIGN_IN_ID))
        .mockResolvedValueOnce(startedOutcome(SIGN_IN_ID_2)),
      pollGraphSignIn: vi
        .fn()
        .mockResolvedValueOnce({
          kind: "pending",
          signInId: SIGN_IN_ID,
          intervalSeconds: 100000,
        })
        .mockResolvedValueOnce(approvedPoll(SIGN_IN_ID_2)),
    });
    await openGraphAddForm(user, api);
    await fillGraphIdentity(user);
    await user.click(screen.getByRole("button", { name: "Sign in with Microsoft" }));
    await screen.findByTestId("graph-device-panel");
    await waitFor(() => expect(api.pollGraphSignIn).toHaveBeenCalledTimes(1));

    await user.click(screen.getByRole("button", { name: "Cancel sign-in" }));
    await waitFor(() => expect(api.cancelGraphSignIn).toHaveBeenCalledWith(SIGN_IN_ID));
    expect(screen.queryByTestId("graph-device-panel")).toBeNull();
    expect(screen.getByTestId("graph-cancel-status")).toHaveTextContent(
      /Sign-in cancelled/i,
    );
    expect(
      screen.getByRole("button", { name: "Sign in with Microsoft" }),
    ).toBeEnabled();
    await new Promise((resolve) => window.setTimeout(resolve, 25));
    expect(api.pollGraphSignIn).toHaveBeenCalledTimes(1);

    // Cleared sign-in id requires signing in before preview.
    await user.click(screen.getByRole("button", { name: "Check Sent items" }));
    expect(await screen.findByTestId("source-error")).toHaveTextContent(
      /finish Microsoft sign-in/i,
    );

    await user.click(screen.getByRole("button", { name: "Sign in with Microsoft" }));
    expect(await screen.findByTestId("graph-signed-in-status")).toBeInTheDocument();
    expect(api.startGraphSignIn).toHaveBeenCalledTimes(2);
  });

  it.each([
    {
      code: "sign_in_expired",
      title: "Sign-in code expired",
      message: "The Microsoft verification code expired before sign-in was approved.",
      hint: "Sign in with Microsoft again to get a fresh code.",
    },
    {
      code: "sign_in_declined",
      title: "Sign-in was declined",
      message: "Microsoft consent was declined or the Mail.Read permission was not granted.",
      hint: "Sign in with Microsoft again and approve the read-only Mail.Read permission; your organization may still need admin approval.",
    },
    {
      code: "admin_consent_required",
      title: "Administrator approval is required",
      message:
        "Microsoft reported that an organization administrator must approve this app before it can read the mailbox. Personal accounts do not need this step.",
      hint: "Ask your work or school Microsoft 365 administrator to grant admin consent for your app registration, then sign in again. Alternatively use a local export Source Type.",
    },
    {
      code: "invalid_client",
      title: "App client ID was rejected",
      message:
        "Microsoft did not recognize this Entra application client ID. Check the app registration is in the supported accounts mode and has public client flows enabled.",
      hint: "Copy the Application (client) ID from your own free Entra app registration again, then sign in.",
    },
  ] as const)(
    "handles device-code $code errors without leaking secrets and allows retry",
    async (failure) => {
      const user = userEvent.setup();
      const api = makeApi({
        startGraphSignIn: vi.fn().mockResolvedValue(startedOutcome()),
        pollGraphSignIn: vi
          .fn()
          .mockResolvedValueOnce({
            kind: "error",
            code: failure.code,
            title: failure.title,
            message: failure.message,
            hint: failure.hint,
          })
          .mockResolvedValueOnce(approvedPoll()),
      });
      await openGraphAddForm(user, api);
      await fillGraphIdentity(user);
      await user.click(screen.getByRole("button", { name: "Sign in with Microsoft" }));

      const alert = await screen.findByTestId("source-error");
      expect(alert).toHaveAttribute("data-error-code", failure.code);
      expect(alert).toHaveTextContent(failure.title);
      expect(alert).toHaveTextContent(failure.message);
      expect(alert).toHaveTextContent(failure.hint);
      expect(screen.queryByTestId("graph-device-panel")).toBeNull();
      expect(
        screen.getByLabelText("Client ID (Entra application ID)"),
      ).toHaveValue(CLIENT_ID);
      expect(
        screen.getByRole("button", { name: "Sign in with Microsoft" }),
      ).toBeEnabled();
      for (const secret of [ACCESS_TOKEN, REFRESH_TOKEN, DEVICE_CODE]) {
        expect(document.body.textContent).not.toContain(secret);
        expect(alert).not.toHaveTextContent(secret);
      }
      expect(api.pollGraphSignIn).toHaveBeenCalledTimes(1);

      // Retry gets a fresh code/session and can approve.
      await user.click(screen.getByRole("button", { name: "Sign in with Microsoft" }));
      expect(await screen.findByTestId("graph-signed-in-status")).toBeInTheDocument();
      expect(api.pollGraphSignIn).toHaveBeenCalledTimes(2);
    },
  );

  it("handles start_sign_in errors safely without showing a device panel", async () => {
    const user = userEvent.setup();
    const api = makeApi({
      startGraphSignIn: vi.fn().mockResolvedValue({
        kind: "error",
        code: "admin_consent_required",
        title: "Administrator approval is required",
        message: "Microsoft reported that an administrator must approve this app.",
        hint: "Ask your Microsoft 365 administrator to grant admin consent, then sign in again.",
      }),
    });
    await openGraphAddForm(user, api);
    await fillGraphIdentity(user);
    await user.click(screen.getByRole("button", { name: "Sign in with Microsoft" }));
    const alert = await screen.findByTestId("source-error");
    expect(alert).toHaveAttribute("data-error-code", "admin_consent_required");
    expect(alert).toHaveTextContent(/administrator/i);
    expect(alert).toHaveTextContent(/admin consent/i);
    expect(screen.queryByTestId("graph-device-panel")).toBeNull();
    expect(api.pollGraphSignIn).not.toHaveBeenCalled();
  });

  it("cancels an approved but unconsumed sign-in when the form unmounts", async () => {
    const user = userEvent.setup();
    const api = makeApi({
      startGraphSignIn: vi.fn().mockResolvedValue(startedOutcome()),
      pollGraphSignIn: vi.fn().mockResolvedValue(approvedPoll()),
    });
    const view = render(<MailSources api={api} picker={makePicker()} />);
    await user.click(await screen.findByRole("button", { name: "Add source" }));
    await user.click(
      await screen.findByRole("button", {
        name: "Add Microsoft 365 / Outlook.com source",
      }),
    );
    await screen.findByRole("heading", {
      name: "Add Microsoft 365 / Outlook.com source",
    });
    await fillGraphIdentity(user);
    await signInToApproval(user, api);
    expect(api.cancelGraphSignIn).not.toHaveBeenCalled();

    view.unmount();
    await waitFor(() =>
      expect(api.cancelGraphSignIn).toHaveBeenCalledWith(SIGN_IN_ID),
    );
  });

  it("cancels an approved sign-in on unmount after a preview failure re-arms handoff", async () => {
    const user = userEvent.setup();
    const api = makeApi({
      startGraphSignIn: vi.fn().mockResolvedValue(startedOutcome()),
      pollGraphSignIn: vi.fn().mockResolvedValue(approvedPoll()),
      previewSource: vi.fn().mockResolvedValue({
        kind: "error",
        code: "rate_limited",
        title: "Microsoft Graph is throttling requests",
        message: "Microsoft asked the app to slow down.",
        hint: "Wait a few minutes, then try again.",
      }),
    });
    const view = render(<MailSources api={api} picker={makePicker()} />);
    await user.click(await screen.findByRole("button", { name: "Add source" }));
    await user.click(
      await screen.findByRole("button", {
        name: "Add Microsoft 365 / Outlook.com source",
      }),
    );
    await screen.findByRole("heading", {
      name: "Add Microsoft 365 / Outlook.com source",
    });
    await fillGraphIdentity(user);
    await signInToApproval(user, api);
    await user.click(screen.getByRole("button", { name: "Check Sent items" }));
    await screen.findByTestId("source-error");
    expect(api.cancelGraphSignIn).not.toHaveBeenCalled();

    view.unmount();
    await waitFor(() =>
      expect(api.cancelGraphSignIn).toHaveBeenCalledWith(SIGN_IN_ID),
    );
  });
});

describe("Microsoft Graph preview, confirmation, import, and result", () => {
  it("previews Sent Items metadata, requires confirmation, imports, and shows safe results and saved status", async () => {
    const user = userEvent.setup();
    const source = makeSource();
    const api = makeApi({
      startGraphSignIn: vi.fn().mockResolvedValue(startedOutcome()),
      pollGraphSignIn: vi.fn().mockResolvedValue(approvedPoll()),
      previewSource: vi.fn().mockResolvedValue({ kind: "ready", preview: graphPreview }),
      addSource: vi.fn().mockResolvedValue(addedOutcome(source)),
      importSource: vi.fn().mockResolvedValue(importedOutcome(source)),
    });
    await openGraphAddForm(user, api);
    await fillGraphIdentity(user);
    await signInToApproval(user, api);
    await user.click(screen.getByRole("button", { name: "Check Sent items" }));

    expect(api.previewSource).toHaveBeenCalledWith("microsoft_graph", {
      clientId: CLIENT_ID,
      signInId: SIGN_IN_ID,
    });
    await screen.findByRole("heading", { name: "Confirm Sent mail folders" });
    expect(api.cancelGraphSignIn).not.toHaveBeenCalled();
    const summary = screen.getByTestId("preview-summary");
    expect(summary).toHaveTextContent("Microsoft 365 / Outlook.com (read-only)");
    expect(summary).toHaveTextContent("2 configured sending addresses");
    expect(summary).toHaveTextContent("1 Sent folder candidate");
    expect(summary).toHaveTextContent("3 messages");
    const row = screen.getByTestId("folder-row-Sent Items");
    expect(row).toHaveTextContent("Sent Items");
    expect(row).toHaveTextContent("4 messages");
    expect(row).toHaveTextContent("3 from your addresses");
    const confirmButton = screen.getByRole("button", { name: "Confirm and import" });
    expect(confirmButton).toBeDisabled();
    expect(api.addSource).not.toHaveBeenCalled();

    await user.click(
      screen.getByLabelText(
        "I confirm these messages are my Sent mail from my configured addresses.",
      ),
    );
    expect(confirmButton).toBeEnabled();
    await user.click(confirmButton);

    await waitFor(() =>
      expect(api.addSource).toHaveBeenCalledWith("microsoft_graph", "Mira Graph"),
    );
    expect(api.importSource).toHaveBeenCalledWith(
      "src_graph_0001",
      { clientId: CLIENT_ID, signInId: SIGN_IN_ID },
      ["Sent Items"],
    );
    const result = await screen.findByTestId("import-result");
    expect(result).toHaveTextContent("Import complete");
    expect(screen.getByTestId("result-imported")).toHaveTextContent("2");
    expect(screen.getByTestId("result-skipped")).toHaveTextContent("1");
    expect(screen.getByTestId("result-dropped")).toHaveTextContent("1");
    expect(result).toHaveTextContent(
      "From address did not match your configured addresses",
    );
    expect(result).toHaveTextContent("No plain, HTML, or attachment content");
    expect(result).toHaveTextContent("src_graph_0001");
    expect(result).toHaveTextContent("Sent Items");
    expect(result).toHaveTextContent(
      "data/private/eml/src_graph_0001/import_manifest.jsonl",
    );
    expect(result).toHaveTextContent(/GET requests only/i);
    for (const secret of [ACCESS_TOKEN, REFRESH_TOKEN, DEVICE_CODE, ACCOUNT]) {
      expect(document.body.textContent).not.toContain(secret);
      expect(document.body.innerHTML).not.toContain(secret);
    }

    expect(api.cancelGraphSignIn).not.toHaveBeenCalled();
    await user.click(screen.getByRole("button", { name: "Done" }));
    const list = await screen.findByTestId("source-list");
    expect(list).toHaveTextContent("Mira Graph");
    expect(list).toHaveTextContent("Microsoft 365 / Outlook.com (read-only)");
    expect(list).toHaveTextContent("src_graph_0001");
    expect(list).toHaveTextContent("Credentials saved");
    expect(
      screen.getByTestId("forget-credentials-src_graph_0001"),
    ).toBeEnabled();
    expect(
      screen.getByTestId("import-again-src_graph_0001"),
    ).toBeEnabled();
  });

  it("shows safe preview/import errors, keeps inputs, and reuses the registered source on retry", async () => {
    const user = userEvent.setup();
    const source = makeSource();
    const api = makeApi({
      startGraphSignIn: vi.fn().mockResolvedValue(startedOutcome()),
      pollGraphSignIn: vi.fn().mockResolvedValue(approvedPoll()),
      previewSource: vi
        .fn()
        .mockResolvedValueOnce({
          kind: "error",
          code: "credential_expired",
          title: "Saved Microsoft sign-in expired",
          message:
            "The saved Microsoft sign-in for this source is expired or was revoked. Existing converted mail was left untouched.",
          hint: "Sign in with Microsoft again to reconnect; no new Source is needed.",
        })
        .mockResolvedValueOnce({ kind: "ready", preview: graphPreview }),
      addSource: vi.fn().mockResolvedValue(addedOutcome(source)),
      importSource: vi
        .fn()
        .mockResolvedValueOnce({
          kind: "error",
          code: "rate_limited",
          title: "Microsoft Graph is throttling requests",
          message: "Microsoft asked the app to slow down and the retry limit was reached.",
          hint: "Wait a few minutes, then try again.",
        })
        .mockResolvedValueOnce(importedOutcome(source)),
    });
    await openGraphAddForm(user, api);
    await fillGraphIdentity(user);
    await signInToApproval(user, api);
    await user.click(screen.getByRole("button", { name: "Check Sent items" }));

    const previewAlert = await screen.findByTestId("source-error");
    expect(previewAlert).toHaveAttribute("data-error-code", "credential_expired");
    expect(previewAlert).toHaveTextContent("Saved Microsoft sign-in expired");
    expect(previewAlert).toHaveTextContent(/left untouched/i);
    expect(previewAlert).toHaveTextContent(/Sign in with Microsoft again/i);
    expect(screen.getByLabelText("Source name")).toHaveValue("Mira Graph");
    expect(screen.getByLabelText("Client ID (Entra application ID)")).toHaveValue(
      CLIENT_ID,
    );

    await user.click(screen.getByRole("button", { name: "Check Sent items" }));
    await screen.findByRole("heading", { name: "Confirm Sent mail folders" });
    await user.click(
      screen.getByLabelText(
        "I confirm these messages are my Sent mail from my configured addresses.",
      ),
    );
    await user.click(screen.getByRole("button", { name: "Confirm and import" }));
    const importAlert = await screen.findByTestId("source-error");
    expect(importAlert).toHaveAttribute("data-error-code", "rate_limited");
    expect(importAlert).toHaveTextContent("Microsoft Graph is throttling requests");
    expect(importAlert).toHaveTextContent(/Wait a few minutes/i);
    expect(api.addSource).toHaveBeenCalledTimes(1);
    expect(api.importSource).toHaveBeenCalledTimes(1);

    await user.click(screen.getByRole("button", { name: "Confirm and import" }));
    await screen.findByTestId("import-result");
    expect(api.addSource).toHaveBeenCalledTimes(1);
    expect(api.importSource).toHaveBeenCalledTimes(2);
    expect(api.importSource).toHaveBeenLastCalledWith(
      "src_graph_0001",
      { clientId: CLIENT_ID, signInId: SIGN_IN_ID },
      ["Sent Items"],
    );
  });
});

describe("Microsoft Graph Import again and Forget credentials", () => {
  it("reuses the stored profile and refresh token on Import again under the same source id", async () => {
    const user = userEvent.setup();
    const source = makeSource();
    const updated = makeSource({
      label: "Mira Graph Refreshed",
      importCounts: { imported: 2, skipped: 1, dropped: 0 },
      lastImportedAt: "2026-12-16T12:00:00Z",
    });
    const api = makeApi({
      getSources: vi.fn().mockResolvedValue(viewWith([source])),
      previewSource: vi.fn().mockResolvedValue({ kind: "ready", preview: reimportPreview }),
      reimportSource: vi.fn().mockResolvedValue(importedOutcome(updated)),
    });
    render(<MailSources api={api} picker={makePicker()} />);
    const card = await screen.findByTestId("source-src_graph_0001");
    expect(
      within(card).getByTestId("credentials-status-src_graph_0001"),
    ).toHaveTextContent("Credentials saved");
    await user.click(
      within(card).getByRole("button", { name: "Import again" }),
    );
    await screen.findByRole("heading", { name: "Import again" });

    expect(screen.queryByLabelText("Client ID (Entra application ID)")).toBeNull();
    expect(screen.getByText("src_graph_0001")).toBeInTheDocument();
    expect(screen.getByTestId("graph-reimport-saved-status")).toHaveTextContent(
      /refresh token.*reused/i,
    );
    expect(screen.getByLabelText("Source name")).toHaveValue("Mira Graph");
    expect(
      screen.getByRole("button", { name: "Sign in with Microsoft again" }),
    ).toBeEnabled();

    const labelInput = screen.getByLabelText("Source name");
    await user.clear(labelInput);
    await user.type(labelInput, "Mira Graph Refreshed");
    await user.click(screen.getByRole("button", { name: "Check Sent items" }));
    await waitFor(() =>
      expect(api.previewSource).toHaveBeenCalledWith("microsoft_graph", {
        sourceId: "src_graph_0001",
      }),
    );
    expect(api.startGraphReauth).not.toHaveBeenCalled();
    await screen.findByRole("heading", { name: "Confirm Sent mail folders" });
    expect(screen.getByTestId("preview-summary")).toHaveTextContent("2 messages");
    await user.click(
      screen.getByLabelText(
        "I confirm these messages are my Sent mail from my configured addresses.",
      ),
    );
    await user.click(screen.getByRole("button", { name: "Confirm and import" }));
    await waitFor(() =>
      expect(api.reimportSource).toHaveBeenCalledWith(
        "src_graph_0001",
        "Mira Graph Refreshed",
        { sourceId: "src_graph_0001" },
        ["Sent Items"],
      ),
    );
    expect(api.addSource).not.toHaveBeenCalled();
    const result = await screen.findByTestId("import-result");
    expect(result).toHaveTextContent(
      /The previous converted mail was replaced only after this import succeeded/i,
    );
    expect(result).toHaveTextContent("src_graph_0001");
    expect(result).toHaveTextContent(/GET requests only/i);
    expect(document.body.textContent).not.toContain(REFRESH_TOKEN);
    await user.click(screen.getByRole("button", { name: "Done" }));
    const list = await screen.findByTestId("source-list");
    expect(list).toHaveTextContent("Mira Graph Refreshed");
    expect(list).toHaveTextContent("src_graph_0001");
  });

  it("cancels an unconfirmed Graph preview when returning from folders", async () => {
    const user = userEvent.setup();
    const source = makeSource();
    const api = makeApi({
      getSources: vi.fn().mockResolvedValue(viewWith([source])),
      previewSource: vi.fn().mockResolvedValue({ kind: "ready", preview: reimportPreview }),
      cancelGraphPreview: vi.fn().mockResolvedValue(undefined),
    });
    render(<MailSources api={api} picker={makePicker()} />);
    const card = await screen.findByTestId("source-src_graph_0001");
    await user.click(within(card).getByRole("button", { name: "Import again" }));
    await user.click(await screen.findByRole("button", { name: "Check Sent items" }));
    await screen.findByRole("heading", { name: "Confirm Sent mail folders" });
    await user.click(screen.getByRole("button", { name: "Back" }));
    await screen.findByRole("heading", { name: "Import again" });
    await waitFor(() =>
      expect(api.cancelGraphPreview).toHaveBeenCalledWith("src_graph_0001"),
    );
  });

  it("prompts sign-in on Import again when credentials are missing or expired", async () => {
    const user = userEvent.setup();
    const source = makeSource({ credentialsSaved: false });
    const updated = makeSource({ label: "Mira Graph Reauthed" });
    const api = makeApi({
      getSources: vi.fn().mockResolvedValue(viewWith([source])),
      previewSource: vi
        .fn()
        .mockResolvedValueOnce({
          kind: "error",
          code: "missing_credentials",
          title: "Microsoft sign-in is required",
          message:
            "This Microsoft 365 / Outlook.com source has no saved refresh token to use.",
          hint: "Sign in with Microsoft again for this source, then try again.",
        })
        .mockResolvedValueOnce({ kind: "ready", preview: reimportPreview }),
      startGraphReauth: vi.fn().mockResolvedValue(startedOutcome(SIGN_IN_ID_2)),
      pollGraphSignIn: vi.fn().mockResolvedValue(approvedPoll(SIGN_IN_ID_2)),
      reimportSource: vi.fn().mockResolvedValue(importedOutcome(updated)),
    });
    render(<MailSources api={api} picker={makePicker()} />);
    const card = await screen.findByTestId("source-src_graph_0001");
    expect(
      within(card).getByTestId("credentials-status-src_graph_0001"),
    ).toHaveTextContent("Credentials not saved");
    await user.click(
      within(card).getByRole("button", { name: "Import again" }),
    );
    await screen.findByRole("heading", { name: "Import again" });
    expect(screen.getByTestId("graph-reimport-saved-status")).toHaveTextContent(
      /No saved refresh token/i,
    );

    await user.click(screen.getByRole("button", { name: "Check Sent items" }));
    const missing = await screen.findByTestId("source-error");
    expect(missing).toHaveAttribute("data-error-code", "missing_credentials");
    expect(missing).toHaveTextContent("Microsoft sign-in is required");
    expect(missing).toHaveTextContent(/Sign in with Microsoft again/i);

    await user.click(
      screen.getByRole("button", { name: "Sign in with Microsoft again" }),
    );
    expect(api.startGraphReauth).toHaveBeenCalledWith("src_graph_0001");
    expect(api.startGraphSignIn).not.toHaveBeenCalled();
    expect(await screen.findByTestId("graph-signed-in-status")).toHaveTextContent(
      /Signed in with Microsoft/i,
    );

    await user.click(screen.getByRole("button", { name: "Check Sent items" }));
    await waitFor(() =>
      expect(api.previewSource).toHaveBeenLastCalledWith("microsoft_graph", {
        sourceId: "src_graph_0001",
        signInId: SIGN_IN_ID_2,
      }),
    );
    await screen.findByRole("heading", { name: "Confirm Sent mail folders" });
    await user.click(
      screen.getByLabelText(
        "I confirm these messages are my Sent mail from my configured addresses.",
      ),
    );
    await user.click(screen.getByRole("button", { name: "Confirm and import" }));
    await waitFor(() =>
      expect(api.reimportSource).toHaveBeenCalledWith(
        "src_graph_0001",
        "Mira Graph",
        { sourceId: "src_graph_0001", signInId: SIGN_IN_ID_2 },
        ["Sent Items"],
      ),
    );
    await screen.findByTestId("import-result");
  });

  it("shows a safe credential_expired prompt on Import again and recovers after re-sign-in", async () => {
    const user = userEvent.setup();
    const source = makeSource({ credentialsSaved: true });
    const api = makeApi({
      getSources: vi.fn().mockResolvedValue(viewWith([source])),
      previewSource: vi
        .fn()
        .mockResolvedValueOnce({
          kind: "error",
          code: "credential_expired",
          title: "Saved Microsoft sign-in expired",
          message:
            "The saved Microsoft sign-in for this source is expired or was revoked. Existing converted mail was left untouched.",
          hint: "Sign in with Microsoft again to reconnect; no new Source is needed.",
        })
        .mockResolvedValueOnce({ kind: "ready", preview: reimportPreview }),
      startGraphReauth: vi.fn().mockResolvedValue(startedOutcome(SIGN_IN_ID_2)),
      pollGraphSignIn: vi.fn().mockResolvedValue(approvedPoll(SIGN_IN_ID_2)),
    });
    render(<MailSources api={api} picker={makePicker()} />);
    const card = await screen.findByTestId("source-src_graph_0001");
    await user.click(
      within(card).getByRole("button", { name: "Import again" }),
    );
    await screen.findByRole("heading", { name: "Import again" });
    await user.click(screen.getByRole("button", { name: "Check Sent items" }));
    const alert = await screen.findByTestId("source-error");
    expect(alert).toHaveAttribute("data-error-code", "credential_expired");
    expect(alert).toHaveTextContent(/expired or was revoked/i);
    expect(alert).toHaveTextContent(/existing converted mail was left untouched/i);

    await user.click(
      screen.getByRole("button", { name: "Sign in with Microsoft again" }),
    );
    expect(await screen.findByTestId("graph-signed-in-status")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Check Sent items" }));
    await waitFor(() =>
      expect(api.previewSource).toHaveBeenLastCalledWith("microsoft_graph", {
        sourceId: "src_graph_0001",
        signInId: SIGN_IN_ID_2,
      }),
    );
    await screen.findByRole("heading", { name: "Confirm Sent mail folders" });
  });

  it("forgets credentials without deleting the Source or imported mail and updates saved status", async () => {
    const user = userEvent.setup();
    const source = makeSource();
    const afterForget = makeSource({ credentialsSaved: false });
    const api = makeApi({
      getSources: vi.fn().mockResolvedValue(viewWith([source])),
      forgetSourceCredentials: vi.fn().mockResolvedValue({
        kind: "forgotten",
        sourceId: source.sourceId,
        view: viewWith([afterForget]),
      }),
    });
    render(<MailSources api={api} picker={makePicker()} />);
    const card = await screen.findByTestId("source-src_graph_0001");
    expect(
      within(card).getByTestId("credentials-status-src_graph_0001"),
    ).toHaveTextContent("Credentials saved");
    await user.click(
      within(card).getByRole("button", { name: "Forget credentials" }),
    );
    await waitFor(() =>
      expect(api.forgetSourceCredentials).toHaveBeenCalledWith("src_graph_0001"),
    );
    await waitFor(() =>
      expect(
        screen.getByTestId("credentials-status-src_graph_0001"),
      ).toHaveTextContent("Credentials not saved"),
    );
    const updated = screen.getByTestId("source-src_graph_0001");
    expect(updated).toHaveTextContent("src_graph_0001");
    expect(updated).toHaveTextContent("Microsoft 365 / Outlook.com (read-only)");
    expect(updated).toHaveTextContent("2 imported");
    expect(updated).toHaveTextContent("1 skipped");
    expect(updated).toHaveTextContent("data/private/eml/src_graph_0001");
    expect(
      within(updated).queryByRole("button", { name: "Forget credentials" }),
    ).toBeNull();
    expect(
      within(updated).getByRole("button", { name: "Import again" }),
    ).toBeEnabled();
    expect(document.body.textContent).not.toContain(REFRESH_TOKEN);
  });

  it("shows safe Forget credentials errors and keeps the saved source usable", async () => {
    const user = userEvent.setup();
    const source = makeSource();
    const api = makeApi({
      getSources: vi.fn().mockResolvedValue(viewWith([source])),
      forgetSourceCredentials: vi.fn().mockResolvedValue({
        kind: "error",
        code: "credential_store_failed",
        title: "Microsoft sign-in could not be saved",
        message:
          "The Microsoft Graph refresh token could not be stored in Windows Credential Manager. No converted mail was replaced.",
        hint: "Check Windows Credential Manager access, then sign in again.",
      }),
    });
    render(<MailSources api={api} picker={makePicker()} />);
    const card = await screen.findByTestId("source-src_graph_0001");
    await user.click(
      within(card).getByRole("button", { name: "Forget credentials" }),
    );
    const alert = await within(card).findByTestId("source-error");
    expect(alert).toHaveAttribute("data-error-code", "credential_store_failed");
    expect(alert).toHaveTextContent("Microsoft sign-in could not be saved");
    expect(alert).not.toHaveTextContent(REFRESH_TOKEN);
    expect(
      within(card).getByTestId("credentials-status-src_graph_0001"),
    ).toHaveTextContent("Credentials saved");
    expect(
      within(card).getByRole("button", { name: "Forget credentials" }),
    ).toBeEnabled();
    expect(
      within(card).getByRole("button", { name: "Import again" }),
    ).toBeEnabled();
  });
});
