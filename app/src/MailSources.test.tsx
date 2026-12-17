import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { open } from "@tauri-apps/plugin-dialog";
import { beforeEach, describe, expect, it, vi } from "vitest";

import MailSources from "./MailSources";
import type { SourceApi } from "./sourceApi";
import type { SourcePicker } from "./sourcePicker";

import { sourceTypeCatalogFixture } from "./sourceCatalogTestFixtures";

vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));

const openMock = vi.mocked(open);
import type {
  AddSourceOutcome,
  SourceImportOutcome,
  SourceImportResult,
  SourcePreview,
  SourceView,
  SourcesView,
} from "./types";

const providers = sourceTypeCatalogFixture();

const emptyView: SourcesView = { providers, sources: [], problem: null };

function importedSource(overrides: Partial<SourceView> = {}): SourceView {
  return {
    sourceId: "src_outlook_0001",
    type: "outlook_pst",
    typeLabel: "Outlook (classic desktop)",
    label: "Work Outlook",
    createdAt: "2026-12-15T10:00:00Z",
    status: "imported",
    importCounts: { imported: 3, skipped: 1, dropped: 0 },
    lastImportedAt: "2026-12-15T10:05:00Z",
    emlDirectory: "data/private/eml/src_outlook_0001",
    manifestPath: "data/private/eml/src_outlook_0001/import_manifest.jsonl",
    ...overrides,
  };
}

function newOutlookSource(overrides: Partial<SourceView> = {}): SourceView {
  return importedSource({
    sourceId: "src_outlook_new_0001",
    type: "outlook_new_pst",
    typeLabel: "Outlook (new for Windows)",
    label: "New Outlook",
    emlDirectory: "data/private/eml/src_outlook_new_0001",
    manifestPath: "data/private/eml/src_outlook_new_0001/import_manifest.jsonl",
    ...overrides,
  });
}

const preview: SourcePreview = {
  pstFileName: "synthetic_sent.pst",
  configuredAddressCount: 2,
  folders: [
    {
      folder: "Sent Items",
      totalMessages: 4,
      fromMatchMessages: 3,
      candidate: true,
    },
    { folder: "Inbox", totalMessages: 1, fromMatchMessages: 0, candidate: false },
    { folder: "Archive", totalMessages: 1, fromMatchMessages: 1, candidate: false },
  ],
  candidateFolderCount: 1,
  candidateMessageCount: 3,
};

const importResult: SourceImportResult = {
  sourceId: "src_outlook_0001",
  imported: 3,
  skipped: 1,
  dropped: 0,
  skipReasons: { from_mismatch: 1 },
  dropReasons: {},
  folders: ["Sent Items"],
  emlDirectory: "data/private/eml/src_outlook_0001",
  manifestPath: "data/private/eml/src_outlook_0001/import_manifest.jsonl",
};

const newImportResult: SourceImportResult = {
  ...importResult,
  sourceId: "src_outlook_new_0001",
  emlDirectory: "data/private/eml/src_outlook_new_0001",
  manifestPath: "data/private/eml/src_outlook_new_0001/import_manifest.jsonl",
};

function makePicker(overrides: Partial<SourcePicker> = {}): SourcePicker {
  return {
    pickFile: vi.fn().mockResolvedValue(null),
    pickFolder: vi.fn().mockResolvedValue(null),
    ...overrides,
  };
}

function makeApi(overrides: Partial<SourceApi> = {}): SourceApi {
  return {
    getSources: vi.fn().mockResolvedValue(emptyView),
    addSource: vi.fn(),
    previewSource: vi.fn(),
    importSource: vi.fn(),
    reimportSource: vi.fn(),
    getSourceCredentialsStatus: vi.fn(),
    forgetSourceCredentials: vi.fn(),
    ...overrides,
  };
}

function addedOutcome(source: SourceView = importedSource()): AddSourceOutcome {
  const registered: SourceView = {
    ...source,
    status: "registered",
    importCounts: null,
    lastImportedAt: null,
    emlDirectory: null,
    manifestPath: null,
  };
  return {
    kind: "added",
    source: registered,
    view: {
      providers,
      sources: [registered],
      problem: null,
    },
  };
}

function importedOutcome(
  source: SourceView = importedSource(),
  result: SourceImportResult = importResult,
): SourceImportOutcome {
  return {
    kind: "imported",
    result,
    view: { providers, sources: [source], problem: null },
  };
}

async function openOutlookForm(
  user: ReturnType<typeof userEvent.setup>,
  api: SourceApi,
  picker: SourcePicker = makePicker(),
) {
  render(<MailSources api={api} picker={picker} />);
  await user.click(await screen.findByRole("button", { name: "Add mail" }));
  await user.click(await screen.findByRole("button", { name: "Add Outlook (classic desktop)" }));
  await screen.findByRole("heading", { name: "Add Outlook (classic desktop)" });
}

async function openNewOutlookForm(
  user: ReturnType<typeof userEvent.setup>,
  api: SourceApi,
  picker: SourcePicker = makePicker(),
) {
  render(<MailSources api={api} picker={picker} />);
  await user.click(await screen.findByRole("button", { name: "Add mail" }));
  await user.click(
    await screen.findByRole("button", { name: "Add Outlook (new for Windows)" }),
  );
  await screen.findByRole("heading", { name: "Add Outlook (new for Windows)" });
}

beforeEach(() => {
  openMock.mockReset();
});

async function fillOutlookForm(
  user: ReturnType<typeof userEvent.setup>,
  label = "Work Outlook",
  pstPath = "C:\\Mail\\synthetic_sent.pst",
) {
  const labelInput = screen.getByLabelText("Mail import name");
  const pathInput = screen.getByLabelText("Exported PST file");
  await user.clear(labelInput);
  await user.type(labelInput, label);
  await user.clear(pathInput);
  await user.type(pathInput, pstPath);
}

async function advanceToFolders(
  user: ReturnType<typeof userEvent.setup>,
  api: SourceApi,
) {
  await openOutlookForm(user, api);
  await fillOutlookForm(user);
  await user.click(screen.getByRole("button", { name: "Inspect PST" }));
  await screen.findByRole("heading", { name: "Confirm Sent mail folders" });
}

async function advanceNewToFolders(
  user: ReturnType<typeof userEvent.setup>,
  api: SourceApi,
) {
  await openNewOutlookForm(user, api);
  await fillOutlookForm(user, "New Outlook", "C:\\Mail\\new_outlook.pst");
  await user.click(screen.getByRole("button", { name: "Inspect PST" }));
  await screen.findByRole("heading", { name: "Confirm Sent mail folders" });
}

describe("Your mail panel", () => {
  it("shows the empty state and lists added mail imports with type, status, counts, and hidden details", async () => {
    const api = makeApi({ getSources: vi.fn().mockResolvedValue(emptyView) });
    const { unmount } = render(<MailSources api={api} picker={makePicker()} />);
    expect(await screen.findByRole("heading", { name: "Your mail" })).toBeInTheDocument();
    expect(screen.queryByText(/Mail sources|Private Zone|Safe Zone|Source Type/i)).toBeNull();
    expect(await screen.findByTestId("sources-empty")).toHaveTextContent(
      /No mail imports yet/i,
    );
    expect(screen.getByRole("button", { name: "Add mail" })).toBeEnabled();
    unmount();

    const withSources = makeApi({
      getSources: vi.fn().mockResolvedValue({
        providers,
        sources: [
          importedSource(),
          newOutlookSource(),
          importedSource({
            sourceId: "src_outlook_0002",
            label: "Personal Outlook",
            typeLabel: "Outlook (classic desktop)",
            status: "registered",
            importCounts: null,
            lastImportedAt: null,
            emlDirectory: null,
            manifestPath: null,
          }),
        ],
        problem: null,
      }),
    });
    const user = userEvent.setup();
    render(<MailSources api={withSources} picker={makePicker()} />);
    const list = await screen.findByTestId("source-list");
    expect(list).toHaveTextContent("Work Outlook");
    expect(list).toHaveTextContent("Outlook (classic desktop)");
    expect(list).toHaveTextContent("Imported");
    expect(list).toHaveTextContent("3 imported");
    expect(list).toHaveTextContent("1 skipped");
    expect(list).toHaveTextContent("0 dropped");
    expect(list).toHaveTextContent("New Outlook");
    expect(list).toHaveTextContent("Outlook (new for Windows)");
    expect(list).toHaveTextContent("Personal Outlook");
    expect(list).toHaveTextContent("Not imported yet");
    expect(await screen.findByText("3 mail imports in this folder.")).toBeInTheDocument();

    const listDetails = screen.getByTestId("sources-technical-details");
    expect(listDetails).not.toHaveAttribute("open");
    expect(screen.queryByText("data/safe/sources.json")).not.toBeVisible();
    await user.click(within(listDetails).getByText("Technical details"));
    expect(listDetails).toHaveAttribute("open");
    expect(listDetails).toHaveTextContent("data/safe/sources.json");

    const classicDetails = screen.getByTestId("source-details-src_outlook_0001");
    expect(classicDetails).not.toHaveAttribute("open");
    await user.click(within(classicDetails).getByText("Show details"));
    expect(classicDetails).toHaveAttribute("open");
    expect(classicDetails).toHaveTextContent("src_outlook_0001");
    expect(classicDetails).toHaveTextContent("data/private/eml/src_outlook_0001");
    expect(classicDetails).toHaveTextContent("import_manifest.jsonl");

    const newDetails = screen.getByTestId("source-details-src_outlook_new_0001");
    expect(newDetails).not.toHaveAttribute("open");
    await user.click(within(newDetails).getByText("Show details"));
    expect(newDetails).toHaveTextContent("src_outlook_new_0001");

    const personalDetails = screen.getByTestId("source-details-src_outlook_0002");
    expect(personalDetails).not.toHaveAttribute("open");
    await user.click(within(personalDetails).getByText("Show details"));
    expect(personalDetails).toHaveTextContent("src_outlook_0002");
  });

  it("shows a problem notice and a load error without breaking the screen", async () => {
    const api = makeApi({
      getSources: vi.fn().mockResolvedValue({
        providers,
        sources: [],
        problem: "data/safe/sources.json could not be read.",
      }),
    });
    const { unmount } = render(<MailSources api={api} picker={makePicker()} />);
    expect(await screen.findByTestId("sources-problem")).toHaveTextContent(
      "data/safe/sources.json could not be read.",
    );
    unmount();

    const failing = makeApi({
      getSources: vi.fn().mockRejectedValueOnce(new Error("backend unavailable")),
    });
    render(<MailSources api={failing} picker={makePicker()} />);
    expect(await screen.findByTestId("sources-load-error")).toHaveTextContent(
      "backend unavailable",
    );
  });
});

describe("Add source flow", () => {
  it("offers all eight Source Types available in catalog order with no coming-later controls", async () => {
    const user = userEvent.setup();
    const api = makeApi();
    render(<MailSources api={api} picker={makePicker()} />);
    await user.click(await screen.findByRole("button", { name: "Add mail" }));

    expect(await screen.findByRole("heading", { name: "Add mail" })).toBeInTheDocument();
    expect(screen.queryByText(/Private Zone|Add a source/i)).toBeNull();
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

    const classicCard = screen.getByTestId("provider-outlook_pst");
    expect(classicCard).toHaveTextContent("Outlook (classic desktop)");
    expect(classicCard).toHaveTextContent(/Export Sent Items to a \.pst file/i);
    expect(screen.getByRole("button", { name: "Add Outlook (classic desktop)" })).toBeEnabled();

    const newCard = screen.getByTestId("provider-outlook_new_pst");
    expect(newCard).toHaveTextContent("Outlook (new for Windows)");
    expect(newCard).toHaveTextContent(/mail-only \.pst/i);
    expect(newCard).toHaveTextContent(/Settings → Files → Export → Get started/);
    expect(newCard).toHaveTextContent(/calendar and contacts are not included/i);
    expect(
      screen.getByRole("button", { name: "Add Outlook (new for Windows)" }),
    ).toBeEnabled();

    const gmailCard = screen.getByTestId("provider-gmail_takeout");
    expect(gmailCard).toHaveTextContent("Gmail / Google Workspace");
    expect(gmailCard).toHaveTextContent(/Google Takeout/i);
    expect(gmailCard).toHaveTextContent(/Takeout → Mail/i);
    expect(gmailCard).toHaveTextContent(/\.mbox, \.zip, or \.tgz archive/i);
    expect(
      screen.getByRole("button", { name: "Add Gmail / Google Workspace" }),
    ).toBeEnabled();
    const imapCard = screen.getByTestId("provider-imap");
    expect(imapCard).toHaveTextContent("IMAP (read-only)");
    expect(imapCard).not.toHaveTextContent(/coming later/i);
    expect(
      screen.getByRole("button", { name: "Add IMAP (read-only)" }),
    ).toBeEnabled();
    const emlCard = screen.getByTestId("provider-eml_files");
    expect(emlCard).not.toHaveTextContent(/coming later/i);
    expect(
      screen.getByRole("button", { name: "Add EML files" }),
    ).toBeEnabled();
    const graphCard = screen.getByTestId("provider-microsoft_graph");
    expect(graphCard).toHaveTextContent("Microsoft 365 / Outlook.com (read-only)");
    expect(graphCard).not.toHaveTextContent(/coming later/i);
    expect(
      screen.getByRole("button", { name: "Add Microsoft 365 / Outlook.com (read-only)" }),
    ).toBeEnabled();

    const mboxCard = screen.getByTestId("provider-mbox_file");
    expect(mboxCard).toHaveTextContent("MBOX file");
    expect(mboxCard).toHaveTextContent(/Apple Mail, Thunderbird/i);
    expect(mboxCard).not.toHaveTextContent(/coming later/i);
    expect(screen.queryByTestId("provider-coming-mbox_file")).toBeNull();
    expect(
      screen.getByRole("button", { name: "Add MBOX file" }),
    ).toBeEnabled();

    const thunderbirdCard = screen.getByTestId("provider-thunderbird");
    expect(thunderbirdCard).toHaveTextContent("Thunderbird");
    expect(thunderbirdCard).not.toHaveTextContent(/coming later/i);
    expect(
      screen.getByRole("button", { name: "Add Thunderbird" }),
    ).toBeEnabled();
    expect(screen.queryByTestId("provider-coming-thunderbird")).toBeNull();
    for (const provider of providers) {
      expect(
        screen.queryByTestId(`provider-coming-${provider.id}`),
      ).toBeNull();
    }

    await user.click(screen.getByRole("button", { name: "Add Outlook (classic desktop)" }));
    expect(
      await screen.findByRole("heading", { name: "Add Outlook (classic desktop)" }),
    ).toBeInTheDocument();
    expect(screen.getByText(/Export to a file/i)).toBeInTheDocument();
    expect(screen.getByText(/original .pst file is not modified/i)).toBeInTheDocument();
    expect(screen.getByLabelText("Mail import name")).toBeInTheDocument();
    expect(screen.getByLabelText("Exported PST file")).toBeInTheDocument();
  });

  it("shows folder candidates with counts and requires explicit confirmation", async () => {
    const user = userEvent.setup();
    const api = makeApi({
      previewSource: vi.fn().mockResolvedValue({ kind: "ready", preview }),
    });
    await openOutlookForm(user, api);
    await fillOutlookForm(user, "Work Outlook", "C:\\Mail\\synthetic_sent.pst");
    await user.click(screen.getByRole("button", { name: "Inspect PST" }));

    expect(api.previewSource).toHaveBeenCalledWith("outlook_pst", {
      pstPath: "C:\\Mail\\synthetic_sent.pst",
    });
    expect(
      await screen.findByRole("heading", { name: "Confirm Sent mail folders" }),
    ).toBeInTheDocument();
    const summary = screen.getByTestId("preview-summary");
    expect(summary).toHaveTextContent("synthetic_sent.pst");
    expect(summary).toHaveTextContent("2 sending addresses");
    expect(summary).toHaveTextContent("1 Sent folder candidate");
    expect(summary).toHaveTextContent("3 messages");

    const sentRow = screen.getByTestId("folder-row-Sent Items");
    expect(sentRow).toHaveTextContent("Sent Items");
    expect(sentRow).toHaveTextContent("4 messages");
    expect(sentRow).toHaveTextContent("3 from your addresses");
    expect(sentRow).toHaveTextContent(/Sent folder candidate/i);
    const sentCheckbox = screen.getByLabelText(/Sent Items/);
    expect(sentCheckbox).toBeChecked();

    const other = screen.getByTestId("other-folders");
    expect(other).toHaveTextContent("Inbox");
    expect(other).toHaveTextContent("1 message");
    expect(other).toHaveTextContent("0 from your addresses");
    expect(other).toHaveTextContent("Archive");
    expect(other).toHaveTextContent("1 from your addresses");
    expect(screen.queryByLabelText(/Inbox/)).toBeNull();

    const confirmButton = screen.getByRole("button", { name: "Confirm and import" });
    expect(confirmButton).toBeDisabled();
    expect(api.addSource).not.toHaveBeenCalled();

    const confirmation = screen.getByLabelText(
      "I confirm these messages are my Sent mail from my configured addresses.",
    );
    await user.click(confirmation);
    expect(confirmButton).toBeEnabled();

    await user.click(sentCheckbox);
    expect(confirmButton).toBeDisabled();
    await user.click(sentCheckbox);
    expect(confirmButton).toBeEnabled();
  });

  it("imports confirmed folders, shows counts and skip reasons, and updates the source list", async () => {
    const user = userEvent.setup();
    const api = makeApi({
      previewSource: vi.fn().mockResolvedValue({ kind: "ready", preview }),
      addSource: vi.fn().mockResolvedValue(addedOutcome()),
      importSource: vi.fn().mockResolvedValue(importedOutcome()),
    });
    await advanceToFolders(user, api);
    await user.click(
      screen.getByLabelText(
        "I confirm these messages are my Sent mail from my configured addresses.",
      ),
    );
    await user.click(screen.getByRole("button", { name: "Confirm and import" }));

    await waitFor(() =>
      expect(api.addSource).toHaveBeenCalledWith("outlook_pst", "Work Outlook"),
    );
    expect(api.importSource).toHaveBeenCalledWith(
      "src_outlook_0001",
      { pstPath: "C:\\Mail\\synthetic_sent.pst" },
      ["Sent Items"],
    );

    const result = await screen.findByTestId("import-result");
    expect(result).toHaveTextContent(/Import complete/i);
    expect(screen.getByTestId("result-imported")).toHaveTextContent("3");
    expect(screen.getByTestId("result-skipped")).toHaveTextContent("1");
    expect(screen.getByTestId("result-dropped")).toHaveTextContent("0");
    expect(result).toHaveTextContent(
      "From address did not match your configured addresses",
    );
    const techDetails = screen.getByTestId("import-result-details");
    expect(techDetails).not.toHaveAttribute("open");
    await user.click(within(techDetails).getByText("Technical details"));
    expect(techDetails).toHaveAttribute("open");
    expect(techDetails).toHaveTextContent("src_outlook_0001");
    expect(techDetails).toHaveTextContent(
      "data/private/eml/src_outlook_0001/import_manifest.jsonl",
    );
    expect(result).toHaveTextContent(/original .pst file was not modified/i);

    await user.click(screen.getByRole("button", { name: "Done" }));
    const list = await screen.findByTestId("source-list");
    expect(list).toHaveTextContent("Work Outlook");
    expect(list).toHaveTextContent("Imported");
    expect(list).toHaveTextContent("3 imported");
    expect(list).toHaveTextContent("1 skipped");
    const sourceDetails = screen.getByTestId("source-details-src_outlook_0001");
    await user.click(within(sourceDetails).getByText("Show details"));
    expect(sourceDetails).toHaveTextContent("src_outlook_0001");
  });

  it.each([
    {
      code: "invalid_pst" as const,
      title: "PST file could not be read",
      message: "The selected file is not a valid Outlook PST file or it is malformed.",
      hint: "Re-export Sent Items from Outlook classic and try again.",
    },
    {
      code: "empty_pst" as const,
      title: "PST file has no mail",
      message: "The PST file opened but contains no mail folders with messages.",
      hint: "Make sure the export includes Sent Items, then try again.",
    },
  ])(
    "shows a distinct $code preview error with title, message, and hint",
    async (errorOutcome) => {
      const user = userEvent.setup();
      const api = makeApi({
        previewSource: vi
          .fn()
          .mockResolvedValueOnce({ kind: "error", ...errorOutcome })
          .mockResolvedValueOnce({ kind: "ready", preview }),
      });
      await openOutlookForm(user, api);
      await fillOutlookForm(user);
      await user.click(screen.getByRole("button", { name: "Inspect PST" }));

      const alert = await screen.findByTestId("source-error");
      expect(alert).toHaveAttribute("data-error-code", errorOutcome.code);
      expect(alert).toHaveTextContent(errorOutcome.title);
      expect(alert).toHaveTextContent(errorOutcome.message);
      expect(alert).toHaveTextContent(errorOutcome.hint);
      expect(
        screen.getByRole("heading", { name: "Add Outlook (classic desktop)" }),
      ).toBeInTheDocument();

      // Retrying with a valid PST recovers into the folder confirmation step.
      await user.click(screen.getByRole("button", { name: "Inspect PST" }));
      expect(
        await screen.findByRole("heading", { name: "Confirm Sent mail folders" }),
      ).toBeInTheDocument();
    },
  );

  it("validates empty form fields and shows add/import errors and retries safely", async () => {
    const user = userEvent.setup();
    const api = makeApi({
      previewSource: vi.fn().mockResolvedValue({ kind: "ready", preview }),
      addSource: vi
        .fn()
        .mockResolvedValueOnce({ kind: "failed", message: "Could not save data/safe/sources.json: denied" })
        .mockResolvedValue(addedOutcome()),
      importSource: vi
        .fn()
        .mockResolvedValueOnce({
          kind: "error",
          code: "adapter_failed",
          title: "PST conversion failed",
          message: "The PST Adapter could not complete.",
          hint: "Check the PST file and try again.",
        })
        .mockResolvedValue(importedOutcome()),
    });
    await openOutlookForm(user, api);
    await user.click(screen.getByRole("button", { name: "Inspect PST" }));
    expect(await screen.findByTestId("source-error")).toHaveTextContent(
      "Enter a name for this mail import.",
    );
    expect(api.previewSource).not.toHaveBeenCalled();

    await fillOutlookForm(user);
    await user.click(screen.getByRole("button", { name: "Inspect PST" }));
    await screen.findByRole("heading", { name: "Confirm Sent mail folders" });
    await user.click(
      screen.getByLabelText(
        "I confirm these messages are my Sent mail from my configured addresses.",
      ),
    );
    await user.click(screen.getByRole("button", { name: "Confirm and import" }));

    // addSource failure keeps the user on the confirmation step.
    const addAlert = await screen.findByTestId("source-error");
    expect(addAlert).toHaveTextContent("Could not save data/safe/sources.json: denied");
    expect(api.importSource).not.toHaveBeenCalled();
    expect(
      screen.getByRole("heading", { name: "Confirm Sent mail folders" }),
    ).toBeInTheDocument();

    // Retry registers the source and hits an import error.
    await user.click(screen.getByRole("button", { name: "Confirm and import" }));
    await waitFor(() => expect(api.importSource).toHaveBeenCalledTimes(1));
    const importAlert = await screen.findByTestId("source-error");
    expect(importAlert).toHaveAttribute("data-error-code", "adapter_failed");
    expect(importAlert).toHaveTextContent("PST conversion failed");
    expect(importAlert).toHaveTextContent("Check the PST file and try again.");

    // Second import retry reuses the already-registered source (no duplicate addSource).
    await user.click(screen.getByRole("button", { name: "Confirm and import" }));
    expect(await screen.findByTestId("import-result")).toBeInTheDocument();
    expect(api.addSource).toHaveBeenCalledTimes(2);
    expect(api.importSource).toHaveBeenCalledTimes(2);
    expect(api.addSource).toHaveBeenLastCalledWith("outlook_pst", "Work Outlook");
  });

  it("reuses the source id registered for the current flow after import failure, Back, preview, and re-confirm", async () => {
    const user = userEvent.setup();
    const api = makeApi({
      previewSource: vi.fn().mockResolvedValue({ kind: "ready", preview }),
      addSource: vi.fn().mockResolvedValue(addedOutcome()),
      importSource: vi
        .fn()
        .mockResolvedValueOnce({
          kind: "error",
          code: "adapter_failed",
          title: "PST conversion failed",
          message: "The PST Adapter could not complete.",
          hint: "Check the PST file and try again.",
        })
        .mockResolvedValue(importedOutcome()),
    });
    await advanceToFolders(user, api);
    await user.click(
      screen.getByLabelText(
        "I confirm these messages are my Sent mail from my configured addresses.",
      ),
    );
    await user.click(screen.getByRole("button", { name: "Confirm and import" }));
    const importAlert = await screen.findByTestId("source-error");
    expect(importAlert).toHaveAttribute("data-error-code", "adapter_failed");
    await waitFor(() => expect(api.importSource).toHaveBeenCalledTimes(1));
    expect(api.addSource).toHaveBeenCalledTimes(1);
    expect(api.importSource).toHaveBeenCalledWith(
      "src_outlook_0001",
      { pstPath: "C:\\Mail\\synthetic_sent.pst" },
      ["Sent Items"],
    );

    // Back from folders, preview again, and confirm: the already-added Source
    // id is retained so the retry does not register a duplicate Source.
    await user.click(screen.getByRole("button", { name: "Back" }));
    await screen.findByRole("heading", { name: "Add Outlook (classic desktop)" });
    await user.click(screen.getByRole("button", { name: "Inspect PST" }));
    await screen.findByRole("heading", { name: "Confirm Sent mail folders" });
    await user.click(
      screen.getByLabelText(
        "I confirm these messages are my Sent mail from my configured addresses.",
      ),
    );
    await user.click(screen.getByRole("button", { name: "Confirm and import" }));
    const result = await screen.findByTestId("import-result");
    expect(result).toHaveTextContent("src_outlook_0001");
    expect(api.addSource).toHaveBeenCalledTimes(1);
    expect(api.importSource).toHaveBeenCalledTimes(2);
    expect(api.importSource).toHaveBeenLastCalledWith(
      "src_outlook_0001",
      { pstPath: "C:\\Mail\\synthetic_sent.pst" },
      ["Sent Items"],
    );
  });

  it("shows an invalid label error from addSource and supports back navigation", async () => {
    const user = userEvent.setup();
    const api = makeApi({
      previewSource: vi.fn().mockResolvedValue({ kind: "ready", preview }),
      addSource: vi
        .fn()
        .mockResolvedValueOnce({
          kind: "invalid",
          field: "label",
          message: "Enter a name for this mail import.",
        }),
      importSource: vi.fn(),
    });
    await advanceToFolders(user, api);
    await user.click(
      screen.getByLabelText(
        "I confirm these messages are my Sent mail from my configured addresses.",
      ),
    );
    await user.click(screen.getByRole("button", { name: "Confirm and import" }));
    expect(await screen.findByTestId("source-error")).toHaveTextContent(
      "Enter a name for this mail import.",
    );
    expect(api.importSource).not.toHaveBeenCalled();

    await user.click(screen.getByRole("button", { name: "Back" }));
    expect(
      await screen.findByRole("heading", { name: "Add Outlook (classic desktop)" }),
    ).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Back" }));
    expect(await screen.findByRole("heading", { name: "Add mail" })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Back to your mail" }));
    expect(screen.getByRole("heading", { name: "Your mail" })).toBeInTheDocument();
    expect(await screen.findByTestId("sources-empty")).toBeInTheDocument();
  });
});

describe("Outlook (new for Windows) source flow", () => {
  it("shows new Outlook mail-only PST instructions and supports picker fill plus path fallback", async () => {
    const user = userEvent.setup();
    const pickedPath = "D:\\Exports\\New Outlook.pst";
    const manualPath = "E:\\Manual\\New Outlook.pst";
    const picker = makePicker({
      pickFile: vi.fn().mockResolvedValue(pickedPath),
    });
    const api = makeApi({
      previewSource: vi.fn().mockResolvedValue({ kind: "ready", preview }),
    });
    await openNewOutlookForm(user, api, picker);

    const instructions = screen
      .getByRole("heading", { name: "Export mail to a .pst file in new Outlook" })
      .closest("section");
    expect(instructions).not.toBeNull();
    expect(instructions).toHaveTextContent(/Settings → Files → Export → Get started/);
    expect(instructions).toHaveTextContent(/mail-only/i);
    expect(instructions).toHaveTextContent(/calendar and contacts are not included/i);
    expect(screen.getByText(/original .pst file is not modified/i)).toBeInTheDocument();
    expect(screen.queryByText(/Export to a file/i)).toBeNull();
    expect(screen.getByLabelText("Mail import name")).toBeInTheDocument();
    expect(screen.getByLabelText("Exported PST file")).toBeInTheDocument();

    await user.type(screen.getByLabelText("Mail import name"), "New Outlook");
    await user.click(screen.getByRole("button", { name: "Choose file" }));
    const pathInput = screen.getByLabelText("Exported PST file");
    await waitFor(() => expect(pathInput).toHaveValue(pickedPath));
    expect(picker.pickFile).toHaveBeenCalledTimes(1);
    expect(picker.pickFile).toHaveBeenCalledWith(
      expect.objectContaining({
        title: expect.any(String),
        filters: expect.arrayContaining([
          expect.objectContaining({ extensions: ["pst"] }),
        ]),
      }),
    );
    expect(picker.pickFolder).not.toHaveBeenCalled();

    await user.click(screen.getByRole("button", { name: "Inspect PST" }));
    await waitFor(() =>
      expect(api.previewSource).toHaveBeenCalledWith("outlook_new_pst", {
        pstPath: pickedPath,
      }),
    );
    await screen.findByRole("heading", { name: "Confirm Sent mail folders" });

    await user.click(screen.getByRole("button", { name: "Back" }));
    await screen.findByRole("heading", { name: "Add Outlook (new for Windows)" });
    const editableInput = screen.getByLabelText("Exported PST file");
    await user.clear(editableInput);
    await user.type(editableInput, manualPath);
    expect(editableInput).toHaveValue(manualPath);
    await user.click(screen.getByRole("button", { name: "Inspect PST" }));
    await waitFor(() =>
      expect(api.previewSource).toHaveBeenLastCalledWith("outlook_new_pst", {
        pstPath: manualPath,
      }),
    );
    expect(picker.pickFile).toHaveBeenCalledTimes(1);
    await screen.findByRole("heading", { name: "Confirm Sent mail folders" });
  });

  it("leaves the new Outlook path unchanged when the picker is cancelled", async () => {
    const user = userEvent.setup();
    const pickFile = vi.fn().mockResolvedValue(null);
    const picker = makePicker({ pickFile });
    const api = makeApi({
      previewSource: vi.fn().mockResolvedValue({ kind: "ready", preview }),
    });
    await openNewOutlookForm(user, api, picker);
    const pathInput = screen.getByLabelText("Exported PST file");
    expect(pathInput).toHaveValue("");

    await user.click(screen.getByRole("button", { name: "Choose file" }));
    await waitFor(() => expect(pickFile).toHaveBeenCalledTimes(1));
    expect(pathInput).toHaveValue("");
    expect(screen.queryByTestId("source-error")).toBeNull();

    await user.type(pathInput, "C:\\Mail\\keep_new.pst");
    await user.click(screen.getByRole("button", { name: "Choose file" }));
    await waitFor(() => expect(pickFile).toHaveBeenCalledTimes(2));
    expect(pathInput).toHaveValue("C:\\Mail\\keep_new.pst");
    expect(screen.queryByTestId("source-error")).toBeNull();
  });

  it("previews folders, requires confirmation, imports under src_outlook_new_0001, and shows the result", async () => {
    const user = userEvent.setup();
    const api = makeApi({
      previewSource: vi.fn().mockResolvedValue({ kind: "ready", preview }),
      addSource: vi.fn().mockResolvedValue(addedOutcome(newOutlookSource())),
      importSource: vi
        .fn()
        .mockResolvedValue(importedOutcome(newOutlookSource(), newImportResult)),
    });
    await advanceNewToFolders(user, api);
    expect(api.previewSource).toHaveBeenCalledWith("outlook_new_pst", {
      pstPath: "C:\\Mail\\new_outlook.pst",
    });

    const summary = screen.getByTestId("preview-summary");
    expect(summary).toHaveTextContent("synthetic_sent.pst");
    expect(summary).toHaveTextContent("2 sending addresses");
    expect(summary).toHaveTextContent("1 Sent folder candidate");
    expect(summary).toHaveTextContent("3 messages");
    const sentRow = screen.getByTestId("folder-row-Sent Items");
    expect(sentRow).toHaveTextContent("Sent Items");
    expect(sentRow).toHaveTextContent("4 messages");
    expect(sentRow).toHaveTextContent("3 from your addresses");
    expect(sentRow).toHaveTextContent(/Sent folder candidate/i);
    expect(screen.getByTestId("other-folders")).toHaveTextContent("Inbox");

    const confirmButton = screen.getByRole("button", { name: "Confirm and import" });
    expect(confirmButton).toBeDisabled();
    expect(api.addSource).not.toHaveBeenCalled();
    expect(api.importSource).not.toHaveBeenCalled();

    const confirmation = screen.getByLabelText(
      "I confirm these messages are my Sent mail from my configured addresses.",
    );
    await user.click(confirmation);
    expect(confirmButton).toBeEnabled();
    await user.click(confirmButton);

    await waitFor(() =>
      expect(api.addSource).toHaveBeenCalledWith("outlook_new_pst", "New Outlook"),
    );
    expect(api.importSource).toHaveBeenCalledWith(
      "src_outlook_new_0001",
      { pstPath: "C:\\Mail\\new_outlook.pst" },
      ["Sent Items"],
    );

    const result = await screen.findByTestId("import-result");
    expect(result).toHaveTextContent(/Import complete/i);
    expect(screen.getByTestId("result-imported")).toHaveTextContent("3");
    expect(screen.getByTestId("result-skipped")).toHaveTextContent("1");
    expect(screen.getByTestId("result-dropped")).toHaveTextContent("0");
    expect(result).toHaveTextContent(
      "From address did not match your configured addresses",
    );
    const techDetails = screen.getByTestId("import-result-details");
    expect(techDetails).not.toHaveAttribute("open");
    await user.click(within(techDetails).getByText("Technical details"));
    expect(techDetails).toHaveTextContent("src_outlook_new_0001");
    expect(techDetails).toHaveTextContent(
      "data/private/eml/src_outlook_new_0001/import_manifest.jsonl",
    );
    expect(result).toHaveTextContent(/original .pst file was not modified/i);

    await user.click(screen.getByRole("button", { name: "Done" }));
    const list = await screen.findByTestId("source-list");
    expect(list).toHaveTextContent("New Outlook");
    expect(list).toHaveTextContent("Outlook (new for Windows)");
    expect(list).toHaveTextContent("Imported");
    expect(list).toHaveTextContent("3 imported");
    expect(list).toHaveTextContent("1 skipped");
    const details = screen.getByTestId("source-details-src_outlook_new_0001");
    await user.click(within(details).getByText("Show details"));
    expect(details).toHaveTextContent("src_outlook_new_0001");
  });

  it("shows safe new Outlook preview errors and retries without losing inputs", async () => {
    const user = userEvent.setup();
    const api = makeApi({
      previewSource: vi
        .fn()
        .mockResolvedValueOnce({
          kind: "error",
          code: "invalid_pst",
          title: "PST file could not be read",
          message: "The selected file is not a valid Outlook PST file or it is malformed.",
          hint: "Re-export Sent Items from Outlook classic and try again.",
        })
        .mockResolvedValueOnce({ kind: "ready", preview }),
    });
    await openNewOutlookForm(user, api);
    await fillOutlookForm(user, "New Outlook", "C:\\Mail\\broken.pst");
    await user.click(screen.getByRole("button", { name: "Inspect PST" }));

    const alert = await screen.findByTestId("source-error");
    expect(alert).toHaveAttribute("data-error-code", "invalid_pst");
    expect(alert).toHaveTextContent("PST file could not be read");
    expect(alert).toHaveTextContent(
      "The selected file is not a valid Outlook PST file or it is malformed.",
    );
    expect(alert).toHaveTextContent("Re-export Sent Items from Outlook classic and try again.");
    expect(
      screen.getByRole("heading", { name: "Add Outlook (new for Windows)" }),
    ).toBeInTheDocument();
    expect(screen.getByLabelText("Mail import name")).toHaveValue("New Outlook");
    expect(screen.getByLabelText("Exported PST file")).toHaveValue("C:\\Mail\\broken.pst");

    await user.click(screen.getByRole("button", { name: "Inspect PST" }));
    expect(
      await screen.findByRole("heading", { name: "Confirm Sent mail folders" }),
    ).toBeInTheDocument();
  });

  it("shows new Outlook import errors and reuses the registered source on retry", async () => {
    const user = userEvent.setup();
    const api = makeApi({
      previewSource: vi.fn().mockResolvedValue({ kind: "ready", preview }),
      addSource: vi.fn().mockResolvedValue(addedOutcome(newOutlookSource())),
      importSource: vi
        .fn()
        .mockResolvedValueOnce({
          kind: "error",
          code: "timeout",
          title: "PST Adapter timed out",
          message: "The PST Adapter did not finish in time.",
          hint: "Try again; for a very large PST, export Sent Items to a smaller PST first.",
        })
        .mockResolvedValueOnce(importedOutcome(newOutlookSource(), newImportResult)),
    });
    await advanceNewToFolders(user, api);
    await user.click(
      screen.getByLabelText(
        "I confirm these messages are my Sent mail from my configured addresses.",
      ),
    );
    await user.click(screen.getByRole("button", { name: "Confirm and import" }));

    const alert = await screen.findByTestId("source-error");
    expect(alert).toHaveAttribute("data-error-code", "timeout");
    expect(alert).toHaveTextContent("PST Adapter timed out");
    expect(alert).toHaveTextContent("The PST Adapter did not finish in time.");
    expect(alert).toHaveTextContent("Try again; for a very large PST, export Sent Items to a smaller PST first.");
    expect(
      screen.getByRole("heading", { name: "Confirm Sent mail folders" }),
    ).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Confirm and import" }));
    expect(await screen.findByTestId("import-result")).toBeInTheDocument();
    expect(api.addSource).toHaveBeenCalledTimes(1);
    expect(api.addSource).toHaveBeenCalledWith("outlook_new_pst", "New Outlook");
    expect(api.importSource).toHaveBeenCalledTimes(2);
    expect(api.importSource).toHaveBeenLastCalledWith(
      "src_outlook_new_0001",
      { pstPath: "C:\\Mail\\new_outlook.pst" },
      ["Sent Items"],
    );
  });
});

describe("Add source native picker", () => {
  it("fills the editable path input from the picker and previews the chosen file", async () => {
    const user = userEvent.setup();
    const pickedPath = "D:\\Exports\\Sent Items.pst";
    const picker = makePicker({
      pickFile: vi.fn().mockResolvedValue(pickedPath),
    });
    const api = makeApi({
      previewSource: vi.fn().mockResolvedValue({ kind: "ready", preview }),
    });
    await openOutlookForm(user, api, picker);
    await user.type(screen.getByLabelText("Mail import name"), "Work Outlook");

    await user.click(screen.getByRole("button", { name: "Choose file" }));
    const pathInput = screen.getByLabelText("Exported PST file");
    await waitFor(() => expect(pathInput).toHaveValue(pickedPath));
    expect(picker.pickFile).toHaveBeenCalledTimes(1);
    expect(picker.pickFile).toHaveBeenCalledWith(
      expect.objectContaining({
        title: expect.any(String),
        filters: expect.arrayContaining([
          expect.objectContaining({ extensions: ["pst"] }),
        ]),
      }),
    );
    expect(picker.pickFolder).not.toHaveBeenCalled();
    expect(openMock).not.toHaveBeenCalled();

    await user.click(screen.getByRole("button", { name: "Inspect PST" }));
    await waitFor(() =>
      expect(api.previewSource).toHaveBeenCalledWith("outlook_pst", {
        pstPath: pickedPath,
      }),
    );
    await screen.findByRole("heading", { name: "Confirm Sent mail folders" });

    await user.click(screen.getByRole("button", { name: "Back" }));
    await screen.findByRole("heading", { name: "Add Outlook (classic desktop)" });
    const editableInput = screen.getByLabelText("Exported PST file");
    await user.clear(editableInput);
    await user.type(editableInput, "E:\\Manual\\Edited.pst");
    expect(editableInput).toHaveValue("E:\\Manual\\Edited.pst");
    await user.click(screen.getByRole("button", { name: "Inspect PST" }));
    await waitFor(() =>
      expect(api.previewSource).toHaveBeenLastCalledWith("outlook_pst", {
        pstPath: "E:\\Manual\\Edited.pst",
      }),
    );
  });

  it("leaves the path input unchanged when the picker is cancelled", async () => {
    const user = userEvent.setup();
    const pickFile = vi.fn().mockResolvedValue(null);
    const picker = makePicker({ pickFile });
    const api = makeApi({
      previewSource: vi.fn().mockResolvedValue({ kind: "ready", preview }),
    });
    await openOutlookForm(user, api, picker);
    const pathInput = screen.getByLabelText("Exported PST file");
    expect(pathInput).toHaveValue("");

    await user.click(screen.getByRole("button", { name: "Choose file" }));
    await waitFor(() => expect(pickFile).toHaveBeenCalledTimes(1));
    expect(pathInput).toHaveValue("");
    expect(screen.queryByTestId("source-error")).toBeNull();

    await user.type(pathInput, "C:\\Mail\\keep_me.pst");
    await user.click(screen.getByRole("button", { name: "Choose file" }));
    await waitFor(() => expect(pickFile).toHaveBeenCalledTimes(2));
    expect(pathInput).toHaveValue("C:\\Mail\\keep_me.pst");
    expect(screen.queryByTestId("source-error")).toBeNull();
    expect(openMock).not.toHaveBeenCalled();
  });

  it("keeps manual path entry as a fallback for preview and import without calling the picker", async () => {
    const user = userEvent.setup();
    const pickFile = vi.fn().mockResolvedValue("D:\\Should\\Not\\Be\\Used.pst");
    const pickFolder = vi.fn().mockResolvedValue(null);
    const picker = makePicker({ pickFile, pickFolder });
    const api = makeApi({
      previewSource: vi.fn().mockResolvedValue({ kind: "ready", preview }),
      addSource: vi.fn().mockResolvedValue(addedOutcome()),
      importSource: vi.fn().mockResolvedValue(importedOutcome()),
    });
    await openOutlookForm(user, api, picker);
    await fillOutlookForm(user, "Manual Outlook", "C:\\Manual\\manual.pst");
    await user.click(screen.getByRole("button", { name: "Inspect PST" }));
    await waitFor(() =>
      expect(api.previewSource).toHaveBeenCalledWith("outlook_pst", {
        pstPath: "C:\\Manual\\manual.pst",
      }),
    );
    await screen.findByRole("heading", { name: "Confirm Sent mail folders" });
    await user.click(
      screen.getByLabelText(
        "I confirm these messages are my Sent mail from my configured addresses.",
      ),
    );
    await user.click(screen.getByRole("button", { name: "Confirm and import" }));
    expect(await screen.findByTestId("import-result")).toBeInTheDocument();
    expect(api.addSource).toHaveBeenCalledWith("outlook_pst", "Manual Outlook");
    expect(api.importSource).toHaveBeenCalledWith(
      "src_outlook_0001",
      { pstPath: "C:\\Manual\\manual.pst" },
      ["Sent Items"],
    );
    expect(pickFile).not.toHaveBeenCalled();
    expect(pickFolder).not.toHaveBeenCalled();
  });

  it("never writes picked or typed paths to the console", async () => {
    const user = userEvent.setup();
    const pickedPath = "C:\\Private\\Chosen Sent.pst";
    const typedPath = "C:\\Private\\Typed Manual.pst";
    const picker = makePicker({
      pickFile: vi.fn().mockResolvedValue(pickedPath),
    });
    const api = makeApi({
      previewSource: vi.fn().mockResolvedValue({ kind: "ready", preview }),
    });
    await openOutlookForm(user, api, picker);
    const spies = (["log", "info", "warn", "error", "debug"] as const).map((method) =>
      vi.spyOn(console, method).mockImplementation(() => {}),
    );
    try {
      await user.type(screen.getByLabelText("Mail import name"), "Work Outlook");
      await user.click(screen.getByRole("button", { name: "Choose file" }));
      const pathInput = screen.getByLabelText("Exported PST file");
      await waitFor(() => expect(pathInput).toHaveValue(pickedPath));
      await user.click(screen.getByRole("button", { name: "Inspect PST" }));
      await screen.findByRole("heading", { name: "Confirm Sent mail folders" });
      await user.click(screen.getByRole("button", { name: "Back" }));
      await screen.findByRole("heading", { name: "Add Outlook (classic desktop)" });
      const editableInput = screen.getByLabelText("Exported PST file");
      await user.clear(editableInput);
      await user.type(editableInput, typedPath);
      await user.click(screen.getByRole("button", { name: "Inspect PST" }));
      await screen.findByRole("heading", { name: "Confirm Sent mail folders" });

      const forbidden = [pickedPath, typedPath, "Chosen Sent.pst", "Typed Manual.pst", "Private"];
      for (const spy of spies) {
        for (const call of spy.mock.calls) {
          const rendered = call
            .map((arg) =>
              typeof arg === "string"
                ? arg
                : arg instanceof Error
                  ? arg.message
                  : String(arg),
            )
            .join(" ");
          for (const value of forbidden) {
            expect(rendered).not.toContain(value);
          }
        }
      }
    } finally {
      for (const spy of spies) {
        spy.mockRestore();
      }
    }
  });
});
