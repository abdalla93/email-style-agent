import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import MailSources from "./MailSources";
import type { SourceApi } from "./sourceApi";
import type { SourcePicker } from "./sourcePicker";
import type {
  AddSourceOutcome,
  SourceImportOutcome,
  SourceImportResult,
  SourcePreview,
  SourceProviderOption,
  SourceView,
  SourcesView,
} from "./types";

vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));

const SECRET = "synthetic-app-password-secret-42";
const UPDATED_SECRET = "synthetic-updated-app-password-99";
const USERNAME = "mira@example.com";

const providers: SourceProviderOption[] = [
  {
    id: "outlook_pst",
    label: "Outlook (classic desktop)",
    description:
      "Export Sent Items to a .pst file, then convert Sent mail to .eml files in your Private Zone.",
    available: true,
    availabilityNote: null,
    network: false,
  },
  {
    id: "outlook_new_pst",
    label: "Outlook (new for Windows)",
    description:
      "Export Sent mail from new Outlook to a mail-only .pst file (Settings → Files → Export → Get started); calendar and contacts are not included.",
    available: true,
    availabilityNote: null,
    network: false,
  },
  {
    id: "gmail_takeout",
    label: "Gmail / Google Workspace",
    description: "Google Takeout Sent mail (.mbox).",
    available: true,
    availabilityNote: null,
    network: false,
  },
  {
    id: "mbox_file",
    label: "MBOX file",
    description: "Generic .mbox export from Apple Mail, Thunderbird, or another mail tool.",
    available: true,
    availabilityNote: null,
    network: false,
  },
  {
    id: "eml_files",
    label: "EML files",
    description:
      "Folder (scanned recursively for .eml files) or .zip archive of .eml files, such as a Windows Mail/People export or any .eml collection.",
    available: true,
    availabilityNote: null,
    network: false,
  },
  {
    id: "thunderbird",
    label: "Thunderbird",
    description: "Local Thunderbird Sent mbox file.",
    available: true,
    availabilityNote: null,
    network: false,
  },
  {
    id: "imap",
    label: "IMAP (read-only)",
    description: "Read-only IMAP Sent folder with an app password.",
    available: true,
    availabilityNote: null,
    network: true,
  },
  {
    id: "microsoft_graph",
    label: "Microsoft 365 / Outlook.com (read-only)",
    description:
      "Read-only Microsoft 365 or Outlook.com Sent Items through Microsoft Graph.",
    available: true,
    availabilityNote: null,
    network: true,
  },
];

function makeSource(overrides: Partial<SourceView> = {}): SourceView {
  return {
    sourceId: "src_imap_0001",
    type: "imap",
    typeLabel: "IMAP (read-only)",
    label: "Mira Gmail",
    createdAt: "2026-12-16T10:00:00Z",
    status: "imported",
    importCounts: { imported: 2, skipped: 1, dropped: 1 },
    lastImportedAt: "2026-12-16T10:05:00Z",
    emlDirectory: "data/private/eml/src_imap_0001",
    manifestPath: "data/private/eml/src_imap_0001/import_manifest.jsonl",
    credentialsSaved: true,
    ...overrides,
  };
}

const preview: SourcePreview = {
  pstFileName: "IMAP (read-only)",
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
};

const reimportPreview: SourcePreview = {
  ...preview,
  folders: [
    {
      folder: "Sent Items",
      totalMessages: 3,
      fromMatchMessages: 2,
      candidate: true,
    },
  ],
  candidateMessageCount: 2,
};

const importResult: SourceImportResult = {
  sourceId: "src_imap_0001",
  imported: 2,
  skipped: 1,
  dropped: 1,
  skipReasons: { from_mismatch: 1 },
  dropReasons: { no_body: 1 },
  folders: ["Sent Items"],
  emlDirectory: "data/private/eml/src_imap_0001",
  manifestPath: "data/private/eml/src_imap_0001/import_manifest.jsonl",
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
      .mockResolvedValue({ kind: "status", status: { sourceId: "src_imap_0001", saved: true } }),
    forgetSourceCredentials: vi.fn(),
    ...overrides,
  };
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

async function openImapForm(
  user: ReturnType<typeof userEvent.setup>,
  api: SourceApi,
  picker: SourcePicker = makePicker(),
) {
  render(<MailSources api={api} picker={picker} />);
  await user.click(await screen.findByRole("button", { name: "Add source" }));
  await user.click(await screen.findByRole("button", { name: "Add IMAP source" }));
  await screen.findByRole("heading", { name: "Add IMAP (read-only) source" });
}

async function fillImapForm(
  user: ReturnType<typeof userEvent.setup>,
  options: {
    label?: string;
    username?: string;
    password?: string;
  } = {},
) {
  const label = options.label ?? "Mira Gmail";
  const username = options.username ?? USERNAME;
  const password = options.password ?? SECRET;
  await user.type(screen.getByLabelText("Source name"), label);
  await user.type(screen.getByLabelText("IMAP username"), username);
  await user.type(screen.getByLabelText("App password"), password);
}

beforeEach(() => {
  vi.clearAllMocks();
});

describe("IMAP Source Type catalog and form", () => {
  it("enables IMAP (read-only) in catalog order with presets and read-only instructions", async () => {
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
    const imapCard = screen.getByTestId("provider-imap");
    expect(imapCard).toHaveTextContent("IMAP (read-only)");
    expect(imapCard).not.toHaveTextContent(/coming later/i);
    expect(
      within(imapCard).getByRole("button", { name: "Add IMAP source" }),
    ).toBeEnabled();
    expect(screen.getByTestId("provider-microsoft_graph")).not.toHaveTextContent(
      /coming later/i,
    );

    await user.click(within(imapCard).getByRole("button", { name: "Add IMAP source" }));
    await screen.findByRole("heading", { name: "Add IMAP (read-only) source" });

    // Default preset is Gmail with correct host/port and caveats.
    expect(screen.getByLabelText("IMAP preset")).toHaveValue("gmail");
    expect(screen.getByLabelText("IMAP server")).toHaveValue("imap.gmail.com");
    expect(screen.getByLabelText("Port")).toHaveValue("993");
    expect(screen.getByLabelText("Connection security")).toHaveValue("tls");
    expect(screen.getByLabelText("IMAP server")).toBeDisabled();
    const instructions = screen.getByTestId("imap-instructions");
    expect(instructions).toHaveTextContent(/app password/i);
    expect(instructions).toHaveTextContent(/2-Step Verification/i);
    expect(instructions).toHaveTextContent(/admin/i);
    expect(instructions).toHaveTextContent(/security-key/i);
    expect(instructions).toHaveTextContent(/Advanced Protection/i);
    expect(instructions).toHaveTextContent(/imap\.gmail\.com/);
    expect(instructions).toHaveTextContent(/993/);
    expect(instructions).toHaveTextContent(/read-only/i);
    expect(screen.getByTestId("imap-tls-note")).toHaveTextContent(
      /certificate verification is always on/i,
    );
    expect(screen.getByTestId("imap-tls-note")).toHaveTextContent(
      /no option to skip/i,
    );

    // App password input is masked.
    expect(screen.getByLabelText("App password")).toHaveAttribute(
      "type",
      "password",
    );

    // Each preset shows the correct server and port.
    for (const [preset, host, port, hint] of [
      ["icloud", "imap.mail.me.com", "993", /app-specific password/i],
      ["yahoo", "imap.mail.yahoo.com", "993", /Yahoo/],
      ["zoho", "imap.zoho.com", "993", /Zoho/],
      ["fastmail", "imap.fastmail.com", "993", /Fastmail/],
    ] as const) {
      await user.selectOptions(screen.getByLabelText("IMAP preset"), preset);
      expect(screen.getByLabelText("IMAP server")).toHaveValue(host);
      expect(screen.getByLabelText("Port")).toHaveValue(port);
      expect(screen.getByLabelText("Connection security")).toHaveValue("tls");
      expect(screen.getByTestId("imap-instructions")).toHaveTextContent(hint);
    }

    // Custom exposes editable host/port/TLS with certificate verification always on.
    await user.selectOptions(screen.getByLabelText("IMAP preset"), "custom");
    const hostInput = screen.getByLabelText("IMAP server");
    const portInput = screen.getByLabelText("Port");
    const securitySelect = screen.getByLabelText("Connection security");
    expect(hostInput).toBeEnabled();
    expect(portInput).toBeEnabled();
    expect(securitySelect).toBeEnabled();
    await user.type(hostInput, "mail.internal.example");
    await user.clear(portInput);
    await user.type(portInput, "143");
    await user.selectOptions(securitySelect, "starttls");
    expect(hostInput).toHaveValue("mail.internal.example");
    expect(portInput).toHaveValue("143");
    expect(securitySelect).toHaveValue("starttls");
    expect(screen.getByTestId("imap-tls-note")).toHaveTextContent(
      /always on/i,
    );
    expect(screen.queryByLabelText(/skip certificate/i)).toBeNull();
  });

  it("previews Sent folders read-only, requires confirmation, imports, and reports safe results", async () => {
    const user = userEvent.setup();
    const api = makeApi({
      previewSource: vi.fn().mockResolvedValue({ kind: "ready", preview }),
      addSource: vi.fn().mockResolvedValue(addedOutcome()),
      importSource: vi.fn().mockResolvedValue(importedOutcome()),
    });
    await openImapForm(user, api);
    await fillImapForm(user);
    await user.click(screen.getByRole("button", { name: "Check Sent folders" }));

    expect(api.previewSource).toHaveBeenCalledWith("imap", {
      host: "imap.gmail.com",
      port: 993,
      security: "tls",
      username: USERNAME,
      password: SECRET,
    });
    await screen.findByRole("heading", { name: "Confirm Sent mail folders" });
    const summary = screen.getByTestId("preview-summary");
    expect(summary).toHaveTextContent("IMAP (read-only)");
    expect(summary).toHaveTextContent("2 configured sending addresses");
    expect(summary).toHaveTextContent("1 Sent folder candidate");
    expect(summary).toHaveTextContent("3 messages");
    const row = screen.getByTestId("folder-row-Sent Items");
    expect(row).toHaveTextContent("Sent Items");
    expect(row).toHaveTextContent("4 messages");
    expect(row).toHaveTextContent("3 from your addresses");
    const confirmButton = screen.getByRole("button", {
      name: "Confirm and import",
    });
    expect(confirmButton).toBeDisabled();
    expect(api.addSource).not.toHaveBeenCalled();
    expect(document.body.textContent).not.toContain(SECRET);

    await user.click(
      screen.getByLabelText(
        "I confirm these messages are my Sent mail from my configured addresses.",
      ),
    );
    expect(confirmButton).toBeEnabled();
    await user.click(confirmButton);

    await waitFor(() =>
      expect(api.addSource).toHaveBeenCalledWith("imap", "Mira Gmail"),
    );
    expect(api.importSource).toHaveBeenCalledWith(
      "src_imap_0001",
      {
        host: "imap.gmail.com",
        port: 993,
        security: "tls",
        username: USERNAME,
        password: SECRET,
      },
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
    expect(result).toHaveTextContent("src_imap_0001");
    expect(result).toHaveTextContent(
      "data/private/eml/src_imap_0001/import_manifest.jsonl",
    );
    expect(result).toHaveTextContent(/read-only/i);
    expect(document.body.textContent).not.toContain(SECRET);
    expect(document.body.innerHTML).not.toContain(SECRET);

    await user.click(screen.getByRole("button", { name: "Done" }));
    const list = await screen.findByTestId("source-list");
    expect(list).toHaveTextContent("Mira Gmail");
    expect(list).toHaveTextContent("IMAP (read-only)");
    expect(list).toHaveTextContent("src_imap_0001");
    expect(list).toHaveTextContent("Credentials saved");
    expect(
      screen.getByTestId("forget-credentials-src_imap_0001"),
    ).toBeEnabled();
    expect(document.body.textContent).not.toContain(SECRET);
  });

  it("disables double-submit while previewing and validates missing form fields", async () => {
    const user = userEvent.setup();
    let resolvePreview: (value: { kind: "ready"; preview: SourcePreview }) => void =
      () => {};
    const pendingPreview = new Promise<{ kind: "ready"; preview: SourcePreview }>(
      (resolve) => {
        resolvePreview = resolve;
      },
    );
    const api = makeApi({
      previewSource: vi.fn().mockReturnValue(pendingPreview),
    });
    await openImapForm(user, api);

    await user.click(screen.getByRole("button", { name: "Check Sent folders" }));
    expect(await screen.findByTestId("source-error")).toHaveTextContent(
      /Enter a name for this source/,
    );
    expect(api.previewSource).not.toHaveBeenCalled();

    await user.type(screen.getByLabelText("Source name"), "Mira Gmail");
    await user.click(screen.getByRole("button", { name: "Check Sent folders" }));
    expect(await screen.findByTestId("source-error")).toHaveTextContent(
      /mail server settings, username, and app password/i,
    );
    expect(api.previewSource).not.toHaveBeenCalled();

    await user.type(screen.getByLabelText("IMAP username"), USERNAME);
    await user.type(screen.getByLabelText("App password"), SECRET);
    const submit = screen.getByRole("button", { name: "Check Sent folders" });
    await user.click(submit);
    await waitFor(() => expect(api.previewSource).toHaveBeenCalledTimes(1));
    expect(
      screen.getByRole("button", { name: /Checking Sent folders/ }),
    ).toBeDisabled();
    await user.click(screen.getByRole("button", { name: /Checking Sent folders/ }));
    expect(api.previewSource).toHaveBeenCalledTimes(1);

    resolvePreview({ kind: "ready", preview });
    await screen.findByRole("heading", { name: "Confirm Sent mail folders" });
  });

  it("uses custom host, port, and STARTTLS in preview options", async () => {
    const user = userEvent.setup();
    const api = makeApi({
      previewSource: vi.fn().mockResolvedValue({ kind: "ready", preview }),
    });
    await openImapForm(user, api);
    await user.type(screen.getByLabelText("Source name"), "Private IMAP");
    await user.selectOptions(screen.getByLabelText("IMAP preset"), "custom");
    await user.type(
      screen.getByLabelText("IMAP server"),
      "mail.internal.example",
    );
    const portInput = screen.getByLabelText("Port");
    await user.clear(portInput);
    await user.type(portInput, "143");
    await user.selectOptions(
      screen.getByLabelText("Connection security"),
      "starttls",
    );
    await user.type(screen.getByLabelText("IMAP username"), USERNAME);
    await user.type(screen.getByLabelText("App password"), SECRET);
    await user.click(screen.getByRole("button", { name: "Check Sent folders" }));

    await waitFor(() =>
      expect(api.previewSource).toHaveBeenCalledWith("imap", {
        host: "mail.internal.example",
        port: 143,
        security: "starttls",
        username: USERNAME,
        password: SECRET,
      }),
    );
    await screen.findByRole("heading", { name: "Confirm Sent mail folders" });
  });

  it("shows safe IMAP preview and import errors, keeps inputs, and retries without duplicate addSource", async () => {
    const user = userEvent.setup();
    const api = makeApi({
      previewSource: vi
        .fn()
        .mockResolvedValueOnce({
          kind: "error",
          code: "auth_failed",
          title: "IMAP sign-in was rejected",
          message: "The mail server rejected the username or app password.",
          hint: "Check that IMAP is enabled and use an app password.",
        })
        .mockResolvedValueOnce({ kind: "ready", preview }),
      addSource: vi.fn().mockResolvedValue(addedOutcome()),
      importSource: vi
        .fn()
        .mockResolvedValueOnce({
          kind: "error",
          code: "credential_store_failed",
          title: "Credentials could not be saved",
          message:
            "The app password could not be stored in Windows Credential Manager. No converted mail was replaced.",
          hint: "Check Windows Credential Manager access, then try again.",
        })
        .mockResolvedValueOnce(importedOutcome()),
    });
    await openImapForm(user, api);
    await fillImapForm(user);
    await user.click(screen.getByRole("button", { name: "Check Sent folders" }));

    const previewAlert = await screen.findByTestId("source-error");
    expect(previewAlert).toHaveAttribute("data-error-code", "auth_failed");
    expect(previewAlert).toHaveTextContent("IMAP sign-in was rejected");
    expect(previewAlert).toHaveTextContent(
      "The mail server rejected the username or app password.",
    );
    expect(previewAlert).toHaveTextContent(
      "Check that IMAP is enabled and use an app password.",
    );
    expect(previewAlert).not.toHaveTextContent(SECRET);
    expect(
      screen.getByRole("heading", { name: "Add IMAP (read-only) source" }),
    ).toBeInTheDocument();
    expect(screen.getByLabelText("Source name")).toHaveValue("Mira Gmail");
    expect(screen.getByLabelText("IMAP username")).toHaveValue(USERNAME);
    expect(screen.getByLabelText("App password")).toHaveValue(SECRET);
    expect(screen.getByLabelText("App password")).toHaveAttribute(
      "type",
      "password",
    );
    expect(document.body.innerHTML).not.toContain(SECRET);

    await user.click(screen.getByRole("button", { name: "Check Sent folders" }));
    await screen.findByRole("heading", { name: "Confirm Sent mail folders" });
    await user.click(
      screen.getByLabelText(
        "I confirm these messages are my Sent mail from my configured addresses.",
      ),
    );
    await user.click(screen.getByRole("button", { name: "Confirm and import" }));

    const importAlert = await screen.findByTestId("source-error");
    expect(importAlert).toHaveAttribute(
      "data-error-code",
      "credential_store_failed",
    );
    expect(importAlert).toHaveTextContent("Credentials could not be saved");
    expect(importAlert).toHaveTextContent(/No converted mail was replaced/i);
    expect(importAlert).not.toHaveTextContent(SECRET);
    expect(api.addSource).toHaveBeenCalledTimes(1);
    expect(api.importSource).toHaveBeenCalledTimes(1);

    await user.click(screen.getByRole("button", { name: "Confirm and import" }));
    await screen.findByTestId("import-result");
    expect(api.addSource).toHaveBeenCalledTimes(1);
    expect(api.importSource).toHaveBeenCalledTimes(2);
  });
});

describe("IMAP Import again and Forget credentials", () => {
  it("shows saved credentials status and Forget credentials only for Network Sources with saved credentials", async () => {
    const local = makeSource({
      sourceId: "src_outlook_0001",
      type: "outlook_pst",
      typeLabel: "Outlook (classic desktop)",
      label: "Work Outlook",
      credentialsSaved: null,
    });
    const savedImap = makeSource();
    const unsavedImap = makeSource({
      sourceId: "src_imap_0002",
      label: "Unsaved IMAP",
      status: "registered",
      importCounts: null,
      lastImportedAt: null,
      emlDirectory: null,
      manifestPath: null,
      credentialsSaved: false,
    });
    const api = makeApi({
      getSources: vi.fn().mockResolvedValue(viewWith([local, savedImap, unsavedImap])),
    });
    render(<MailSources api={api} picker={makePicker()} />);

    const localCard = await screen.findByTestId("source-src_outlook_0001");
    expect(
      within(localCard).queryByTestId("credentials-status-src_outlook_0001"),
    ).toBeNull();
    expect(
      within(localCard).queryByRole("button", { name: "Forget credentials" }),
    ).toBeNull();

    const savedCard = screen.getByTestId("source-src_imap_0001");
    expect(
      within(savedCard).getByTestId("credentials-status-src_imap_0001"),
    ).toHaveTextContent("Credentials saved");
    expect(
      within(savedCard).getByRole("button", { name: "Forget credentials" }),
    ).toBeEnabled();
    expect(
      within(savedCard).getByRole("button", { name: "Import again" }),
    ).toBeEnabled();
    expect(savedCard).toHaveTextContent("Mira Gmail");

    const unsavedCard = screen.getByTestId("source-src_imap_0002");
    expect(
      within(unsavedCard).getByTestId("credentials-status-src_imap_0002"),
    ).toHaveTextContent("Credentials not saved");
    expect(
      within(unsavedCard).queryByRole("button", { name: "Forget credentials" }),
    ).toBeNull();
  });

  it("forgets credentials idempotently, keeps the Source record and imported files, and updates saved status", async () => {
    const user = userEvent.setup();
    const source = makeSource();
    const afterForget = makeSource({ credentialsSaved: false });
    const api = makeApi({
      getSources: vi.fn().mockResolvedValue(viewWith([source])),
      forgetSourceCredentials: vi
        .fn()
        .mockResolvedValueOnce({
          kind: "forgotten",
          sourceId: source.sourceId,
          view: viewWith([afterForget]),
        })
        .mockResolvedValueOnce({
          kind: "error",
          code: "credential_store_failed",
          title: "Credentials could not be saved",
          message: "The app password could not be stored in Windows Credential Manager.",
          hint: "Check Windows Credential Manager access, then try again.",
        }),
    });
    render(<MailSources api={api} picker={makePicker()} />);
    const card = await screen.findByTestId("source-src_imap_0001");
    expect(
      within(card).getByTestId("credentials-status-src_imap_0001"),
    ).toHaveTextContent("Credentials saved");

    await user.click(
      within(card).getByRole("button", { name: "Forget credentials" }),
    );
    await waitFor(() =>
      expect(api.forgetSourceCredentials).toHaveBeenCalledWith("src_imap_0001"),
    );
    await waitFor(() =>
      expect(
        screen.getByTestId("credentials-status-src_imap_0001"),
      ).toHaveTextContent("Credentials not saved"),
    );
    const updated = screen.getByTestId("source-src_imap_0001");
    expect(updated).toHaveTextContent("src_imap_0001");
    expect(updated).toHaveTextContent("2 imported");
    expect(updated).toHaveTextContent("1 skipped");
    expect(updated).toHaveTextContent("data/private/eml/src_imap_0001");
    expect(
      within(updated).queryByRole("button", { name: "Forget credentials" }),
    ).toBeNull();
    expect(
      within(updated).getByRole("button", { name: "Import again" }),
    ).toBeEnabled();
    expect(document.body.textContent).not.toContain(SECRET);
  });

  it("shows safe Forget credentials errors and keeps the Source usable", async () => {
    const user = userEvent.setup();
    const source = makeSource();
    const api = makeApi({
      getSources: vi.fn().mockResolvedValue(viewWith([source])),
      forgetSourceCredentials: vi.fn().mockResolvedValue({
        kind: "error",
        code: "credential_store_failed",
        title: "Credentials could not be saved",
        message:
          "The app password could not be stored in Windows Credential Manager.",
        hint: "Check Windows Credential Manager access, then try again.",
      }),
    });
    render(<MailSources api={api} picker={makePicker()} />);
    const card = await screen.findByTestId("source-src_imap_0001");
    await user.click(
      within(card).getByRole("button", { name: "Forget credentials" }),
    );
    const alert = await within(card).findByTestId("source-error");
    expect(alert).toHaveAttribute("data-error-code", "credential_store_failed");
    expect(alert).toHaveTextContent("Credentials could not be saved");
    expect(alert).not.toHaveTextContent(SECRET);
    expect(
      within(card).getByTestId("credentials-status-src_imap_0001"),
    ).toHaveTextContent("Credentials saved");
    expect(
      within(card).getByRole("button", { name: "Forget credentials" }),
    ).toBeEnabled();
    expect(
      within(card).getByRole("button", { name: "Import again" }),
    ).toBeEnabled();
  });

  it("reuses stored profile/credentials on Import again and accepts an updated password", async () => {
    const user = userEvent.setup();
    const source = makeSource();
    const updated = makeSource({
      label: "Mira Gmail Refreshed",
      importCounts: { imported: 2, skipped: 1, dropped: 0 },
      lastImportedAt: "2026-12-16T12:00:00Z",
    });
    const api = makeApi({
      getSources: vi.fn().mockResolvedValue(viewWith([source])),
      previewSource: vi
        .fn()
        .mockResolvedValueOnce({ kind: "ready", preview: reimportPreview })
        .mockResolvedValueOnce({ kind: "ready", preview: reimportPreview }),
      reimportSource: vi.fn().mockResolvedValue(importedOutcome(updated)),
    });
    const firstRender = render(
      <MailSources api={api} picker={makePicker()} />,
    );
    const card = await screen.findByTestId("source-src_imap_0001");
    expect(
      within(card).getByTestId("credentials-status-src_imap_0001"),
    ).toHaveTextContent("Credentials saved");
    await user.click(
      within(card).getByRole("button", { name: "Import again" }),
    );
    await screen.findByRole("heading", { name: "Import again" });
    expect(screen.queryByLabelText("IMAP server")).toBeNull();
    expect(screen.queryByLabelText("IMAP username")).toBeNull();
    expect(screen.queryByLabelText("IMAP preset")).toBeNull();
    expect(screen.getByLabelText("Source name")).toHaveValue("Mira Gmail");
    expect(screen.getByTestId("imap-reimport-saved-status")).toHaveTextContent(
      /reused/i,
    );
    expect(screen.getByLabelText("New app password (optional)")).toHaveAttribute(
      "type",
      "password",
    );
    expect(screen.getByLabelText("New app password (optional)")).toHaveValue("");
    expect(screen.getByText("src_imap_0001")).toBeInTheDocument();

    // Reuse saved credential with no new password.
    await user.click(screen.getByRole("button", { name: "Check Sent folders" }));
    await waitFor(() =>
      expect(api.previewSource).toHaveBeenCalledWith("imap", {
        sourceId: "src_imap_0001",
      }),
    );
    await screen.findByRole("heading", { name: "Confirm Sent mail folders" });
    expect(screen.getByTestId("preview-summary")).toHaveTextContent(
      "2 messages",
    );
    const confirmButton = screen.getByRole("button", {
      name: "Confirm and import",
    });
    expect(confirmButton).toBeDisabled();
    await user.click(
      screen.getByLabelText(
        "I confirm these messages are my Sent mail from my configured addresses.",
      ),
    );
    await user.click(confirmButton);
    await waitFor(() =>
      expect(api.reimportSource).toHaveBeenCalledWith(
        "src_imap_0001",
        "Mira Gmail",
        { sourceId: "src_imap_0001" },
        ["Sent Items"],
      ),
    );
    expect(api.addSource).not.toHaveBeenCalled();
    await screen.findByTestId("import-result");
    expect(screen.getByTestId("import-result")).toHaveTextContent(/read-only/i);
    await user.click(screen.getByRole("button", { name: "Done" }));
    await screen.findByTestId("source-list");
    firstRender.unmount();

    // Update password path uses the masked optional input and never renders it.
    const freshApi = makeApi({
      getSources: vi.fn().mockResolvedValue(viewWith([source])),
      previewSource: vi.fn().mockResolvedValue({ kind: "ready", preview }),
      reimportSource: vi.fn().mockResolvedValue(importedOutcome(updated)),
    });
    render(<MailSources api={freshApi} picker={makePicker()} />);
    const freshCard = await screen.findByTestId("source-src_imap_0001");
    await user.click(
      within(freshCard).getByRole("button", { name: "Import again" }),
    );
    await screen.findByRole("heading", { name: "Import again" });
    const passwordInput = screen.getByLabelText("New app password (optional)");
    await user.type(passwordInput, UPDATED_SECRET);
    const consoleSpies = (["log", "info", "warn", "error", "debug"] as const).map(
      (method) => vi.spyOn(console, method).mockImplementation(() => {}),
    );
    try {
      await user.click(
        screen.getByRole("button", { name: "Check Sent folders" }),
      );
      await waitFor(() =>
        expect(freshApi.previewSource).toHaveBeenCalledWith("imap", {
          sourceId: "src_imap_0001",
          password: UPDATED_SECRET,
        }),
      );
      await screen.findByRole("heading", { name: "Confirm Sent mail folders" });
      expect(document.body.textContent).not.toContain(UPDATED_SECRET);
      expect(document.body.innerHTML).not.toContain(UPDATED_SECRET);
      await user.click(
        screen.getByLabelText(
          "I confirm these messages are my Sent mail from my configured addresses.",
        ),
      );
      await user.click(
        screen.getByRole("button", { name: "Confirm and import" }),
      );
      await waitFor(() =>
        expect(freshApi.reimportSource).toHaveBeenCalledWith(
          "src_imap_0001",
          "Mira Gmail",
          { sourceId: "src_imap_0001", password: UPDATED_SECRET },
          ["Sent Items"],
        ),
      );
      await screen.findByTestId("import-result");
      expect(document.body.textContent).not.toContain(UPDATED_SECRET);
      for (const spy of consoleSpies) {
        for (const call of spy.mock.calls) {
          expect(call.join(" ")).not.toContain(UPDATED_SECRET);
          expect(call.join(" ")).not.toContain(SECRET);
        }
        spy.mockRestore();
      }
    } finally {
      for (const spy of consoleSpies) {
        spy.mockRestore();
      }
    }
  });

  it("prompts for a password on Import again when credentials are missing or rejected", async () => {
    const user = userEvent.setup();
    const source = makeSource({ credentialsSaved: false });
    const api = makeApi({
      getSources: vi.fn().mockResolvedValue(viewWith([source])),
      previewSource: vi
        .fn()
        .mockResolvedValueOnce({
          kind: "error",
          code: "missing_credentials",
          title: "Credentials are missing",
          message: "This Network Source has no saved app password to use.",
          hint: "Enter the app password for this Source to reconnect, then try again.",
        })
        .mockResolvedValueOnce({
          kind: "error",
          code: "auth_failed",
          title: "IMAP sign-in was rejected",
          message: "The mail server rejected the username or app password.",
          hint: "Update the password in Import again.",
        })
        .mockResolvedValueOnce({ kind: "ready", preview }),
    });
    render(<MailSources api={api} picker={makePicker()} />);
    const card = await screen.findByTestId("source-src_imap_0001");
    expect(
      within(card).getByTestId("credentials-status-src_imap_0001"),
    ).toHaveTextContent("Credentials not saved");
    await user.click(
      within(card).getByRole("button", { name: "Import again" }),
    );
    await screen.findByRole("heading", { name: "Import again" });
    expect(screen.getByTestId("imap-reimport-saved-status")).toHaveTextContent(
      /No saved app password/i,
    );
    await user.click(screen.getByRole("button", { name: "Check Sent folders" }));
    const alert = await screen.findByTestId("source-error");
    expect(alert).toHaveAttribute("data-error-code", "missing_credentials");
    expect(alert).toHaveTextContent(
      "Enter the app password for this Source to reconnect, then try again.",
    );

    const passwordInput = screen.getByLabelText("New app password (optional)");
    await user.type(passwordInput, UPDATED_SECRET);
    await user.click(screen.getByRole("button", { name: "Check Sent folders" }));
    const rejected = await screen.findByTestId("source-error");
    expect(rejected).toHaveAttribute("data-error-code", "auth_failed");
    expect(rejected).toHaveTextContent("IMAP sign-in was rejected");
    expect(rejected).not.toHaveTextContent(UPDATED_SECRET);
    expect(passwordInput).toHaveValue(UPDATED_SECRET);

    await user.click(screen.getByRole("button", { name: "Check Sent folders" }));
    await screen.findByRole("heading", { name: "Confirm Sent mail folders" });
    expect(api.previewSource).toHaveBeenLastCalledWith("imap", {
      sourceId: "src_imap_0001",
      password: UPDATED_SECRET,
    });
    expect(document.body.textContent).not.toContain(UPDATED_SECRET);
  });
});
