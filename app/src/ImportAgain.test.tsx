import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import MailSources from "./MailSources";
import type { SourceApi } from "./sourceApi";
import type { SourcePicker } from "./sourcePicker";
import type {
  SourceImportOutcome,
  SourceImportResult,
  SourcePreview,
  SourceProviderOption,
  SourceView,
  SourcesView,
} from "./types";

vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));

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
    description:
      "Export Gmail or Google Workspace mail with Google Takeout: Takeout → Mail, Sent label or all mail, download/unzip, then choose the .mbox, .zip, or .tgz archive.",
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
    description: "Read-only Microsoft 365 or Outlook.com Sent Items through Microsoft Graph.",
    available: true,
    availabilityNote: null,
    network: true,
  },
];

function makeSource(overrides: Partial<SourceView> = {}): SourceView {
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
  return makeSource({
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
  pstFileName: "synthetic_sent_new.pst",
  configuredAddressCount: 2,
  folders: [
    {
      folder: "Sent Items",
      totalMessages: 5,
      fromMatchMessages: 2,
      candidate: true,
    },
    { folder: "Inbox", totalMessages: 1, fromMatchMessages: 0, candidate: false },
  ],
  candidateFolderCount: 1,
  candidateMessageCount: 2,
};

const reimportResult: SourceImportResult = {
  sourceId: "src_outlook_0001",
  imported: 2,
  skipped: 3,
  dropped: 0,
  skipReasons: { from_mismatch: 3 },
  dropReasons: {},
  folders: ["Sent Items"],
  emlDirectory: "data/private/eml/src_outlook_0001",
  manifestPath: "data/private/eml/src_outlook_0001/import_manifest.jsonl",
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
    getSources: vi.fn().mockResolvedValue({
      providers,
      sources: [makeSource()],
      problem: null,
    }),
    addSource: vi.fn(),
    previewSource: vi.fn(),
    importSource: vi.fn(),
    reimportSource: vi.fn(),
    getSourceCredentialsStatus: vi.fn(),
    forgetSourceCredentials: vi.fn(),
    ...overrides,
  };
}

function viewWith(sources: SourceView[]): SourcesView {
  return { providers, sources, problem: null };
}

function updatedOutcome(
  source: SourceView = makeSource({
    label: "Work Outlook 2026",
    importCounts: { imported: 2, skipped: 3, dropped: 0 },
    lastImportedAt: "2026-12-16T12:00:00Z",
  }),
  result: SourceImportResult = reimportResult,
): SourceImportOutcome {
  return {
    kind: "imported",
    result,
    view: viewWith([source]),
  };
}

beforeEach(() => {
  vi.clearAllMocks();
});

async function openImportAgain(
  user: ReturnType<typeof userEvent.setup>,
  sourceId = "src_outlook_0001",
) {
  const card = await screen.findByTestId(`source-${sourceId}`);
  await user.click(within(card).getByRole("button", { name: "Import again" }));
  await screen.findByRole("heading", { name: "Import again" });
}

describe("Import again flow", () => {
  it("shows Import again for classic, new Outlook, and registered Sources and prefills Source Type and label", async () => {
    const user = userEvent.setup();
    const registered = makeSource({
      sourceId: "src_outlook_0002",
      label: "Personal Outlook",
      status: "registered",
      importCounts: null,
      lastImportedAt: null,
      emlDirectory: null,
      manifestPath: null,
    });
    const api = makeApi({
      getSources: vi.fn().mockResolvedValue(
        viewWith([makeSource(), newOutlookSource(), registered]),
      ),
    });
    render(<MailSources api={api} picker={makePicker()} />);

    for (const sourceId of [
      "src_outlook_0001",
      "src_outlook_new_0001",
      "src_outlook_0002",
    ]) {
      const card = await screen.findByTestId(`source-${sourceId}`);
      expect(within(card).getByRole("button", { name: "Import again" })).toBeEnabled();
    }

    await openImportAgain(user);
    expect(screen.queryByRole("heading", { name: "Add a source" })).toBeNull();
    expect(screen.getByText("Outlook (classic desktop)")).toBeInTheDocument();
    expect(screen.getByLabelText("Source name")).toHaveValue("Work Outlook");
    expect(screen.getByLabelText("Exported PST file")).toHaveValue("");
    expect(screen.getByText(/Export to a file/i)).toBeInTheDocument();
    expect(screen.getByText(/original .pst file is not modified/i)).toBeInTheDocument();

    // Back from a re-import form returns to the Sources list, not the catalog.
    await user.click(screen.getByRole("button", { name: "Back" }));
    await screen.findByTestId("source-list");

    await openImportAgain(user, "src_outlook_new_0001");
    expect(screen.getByText("Outlook (new for Windows)")).toBeInTheDocument();
    expect(screen.getByLabelText("Source name")).toHaveValue("New Outlook");
    expect(screen.getByLabelText("Exported PST file")).toHaveValue("");
    expect(screen.getByText(/Settings → Files → Export → Get started/i)).toBeInTheDocument();
    expect(screen.queryByText(/Export to a file/i)).toBeNull();
    expect(api.addSource).not.toHaveBeenCalled();
    expect(api.reimportSource).not.toHaveBeenCalled();
  });

  it("requires a fresh PST, preview, and explicit confirmation, then replaces the same Source without addSource", async () => {
    const user = userEvent.setup();
    const freshPath = "D:\\Fresh Exports\\sent-new.pst";
    const picker = makePicker({
      pickFile: vi.fn().mockResolvedValue(freshPath),
    });
    const updated = makeSource({
      label: "Work Outlook 2026",
      importCounts: { imported: 2, skipped: 3, dropped: 0 },
      lastImportedAt: "2026-12-16T12:00:00Z",
    });
    const api = makeApi({
      previewSource: vi.fn().mockResolvedValue({ kind: "ready", preview }),
      reimportSource: vi.fn().mockResolvedValue(updatedOutcome(updated)),
    });
    render(<MailSources api={api} picker={picker} />);
    await openImportAgain(user);

    const pathInput = screen.getByLabelText("Exported PST file");
    expect(pathInput).toHaveValue("");
    await user.click(screen.getByRole("button", { name: "Choose file" }));
    await waitFor(() => expect(pathInput).toHaveValue(freshPath));
    expect(picker.pickFile).toHaveBeenCalledWith(
      expect.objectContaining({
        title: expect.any(String),
        filters: expect.arrayContaining([expect.objectContaining({ extensions: ["pst"] })]),
      }),
    );

    const labelInput = screen.getByLabelText("Source name");
    await user.clear(labelInput);
    await user.type(labelInput, "Work Outlook 2026");
    await user.click(screen.getByRole("button", { name: "Inspect PST" }));

    await waitFor(() =>
      expect(api.previewSource).toHaveBeenCalledWith("outlook_pst", {
        pstPath: freshPath,
      }),
    );
    expect(
      await screen.findByRole("heading", { name: "Confirm Sent mail folders" }),
    ).toBeInTheDocument();
    const summary = screen.getByTestId("preview-summary");
    expect(summary).toHaveTextContent("synthetic_sent_new.pst");
    expect(summary).toHaveTextContent("2 messages");
    expect(screen.getByTestId("folder-row-Sent Items")).toHaveTextContent("5 messages");
    expect(screen.getByTestId("folder-row-Sent Items")).toHaveTextContent(
      "2 from your addresses",
    );

    const confirmButton = screen.getByRole("button", { name: "Confirm and import" });
    expect(confirmButton).toBeDisabled();
    expect(api.reimportSource).not.toHaveBeenCalled();
    expect(api.addSource).not.toHaveBeenCalled();

    await user.click(
      screen.getByLabelText(
        "I confirm these messages are my Sent mail from my configured addresses.",
      ),
    );
    expect(confirmButton).toBeEnabled();
    await user.click(confirmButton);

    await waitFor(() =>
      expect(api.reimportSource).toHaveBeenCalledWith(
        "src_outlook_0001",
        "Work Outlook 2026",
        { pstPath: freshPath },
        ["Sent Items"],
      ),
    );
    expect(api.addSource).not.toHaveBeenCalled();
    expect(api.importSource).not.toHaveBeenCalled();

    const result = await screen.findByTestId("import-result");
    expect(result).toHaveTextContent("2");
    expect(result).toHaveTextContent("3");
    expect(result).toHaveTextContent("src_outlook_0001");
    expect(screen.getByTestId("result-imported")).toHaveTextContent("2");
    expect(screen.getByTestId("result-skipped")).toHaveTextContent("3");
    expect(screen.getByTestId("result-dropped")).toHaveTextContent("0");
    expect(result).toHaveTextContent(/previous converted mail/i);

    await user.click(screen.getByRole("button", { name: "Done" }));
    const list = await screen.findByTestId("source-list");
    expect(within(list).getAllByRole("listitem")).toHaveLength(1);
    expect(list).toHaveTextContent("Work Outlook 2026");
    expect(list).toHaveTextContent("src_outlook_0001");
    expect(list).toHaveTextContent("2 imported");
    expect(list).toHaveTextContent("3 skipped");
    expect(list).not.toHaveTextContent("Work Outlook\n");
  });

  it("shows preview and import errors safely and retries against the same Source", async () => {
    const user = userEvent.setup();
    const freshPath = "C:\\Broken\\fresh.pst";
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
      reimportSource: vi
        .fn()
        .mockResolvedValueOnce({
          kind: "error",
          code: "adapter_failed",
          title: "PST conversion failed",
          message: "The PST Adapter could not complete. Your previous converted mail was kept.",
          hint: "Check the PST file and try again.",
        })
        .mockResolvedValueOnce(updatedOutcome()),
    });
    render(<MailSources api={api} picker={makePicker()} />);
    await openImportAgain(user);

    const pathInput = screen.getByLabelText("Exported PST file");
    await user.type(pathInput, freshPath);
    await user.click(screen.getByRole("button", { name: "Inspect PST" }));

    const previewAlert = await screen.findByTestId("source-error");
    expect(previewAlert).toHaveAttribute("data-error-code", "invalid_pst");
    expect(previewAlert).toHaveTextContent("PST file could not be read");
    expect(previewAlert).toHaveTextContent(
      "The selected file is not a valid Outlook PST file or it is malformed.",
    );
    expect(previewAlert).toHaveTextContent(
      "Re-export Sent Items from Outlook classic and try again.",
    );
    expect(screen.getByRole("heading", { name: "Import again" })).toBeInTheDocument();
    expect(screen.getByLabelText("Source name")).toHaveValue("Work Outlook");
    expect(pathInput).toHaveValue(freshPath);
    expect(api.reimportSource).not.toHaveBeenCalled();
    expect(api.addSource).not.toHaveBeenCalled();

    await user.click(screen.getByRole("button", { name: "Inspect PST" }));
    await screen.findByRole("heading", { name: "Confirm Sent mail folders" });
    await user.click(
      screen.getByLabelText(
        "I confirm these messages are my Sent mail from my configured addresses.",
      ),
    );
    await user.click(screen.getByRole("button", { name: "Confirm and import" }));

    const importAlert = await screen.findByTestId("source-error");
    expect(importAlert).toHaveAttribute("data-error-code", "adapter_failed");
    expect(importAlert).toHaveTextContent("PST conversion failed");
    expect(importAlert).toHaveTextContent(/previous converted mail was kept/i);
    expect(
      screen.getByRole("heading", { name: "Confirm Sent mail folders" }),
    ).toBeInTheDocument();
    expect(api.addSource).not.toHaveBeenCalled();
    expect(api.reimportSource).toHaveBeenCalledTimes(1);
    expect(api.reimportSource).toHaveBeenCalledWith(
      "src_outlook_0001",
      "Work Outlook",
      { pstPath: freshPath },
      ["Sent Items"],
    );

    await user.click(screen.getByRole("button", { name: "Confirm and import" }));
    expect(await screen.findByTestId("import-result")).toBeInTheDocument();
    expect(api.reimportSource).toHaveBeenCalledTimes(2);
    expect(api.reimportSource).toHaveBeenLastCalledWith(
      "src_outlook_0001",
      "Work Outlook",
      { pstPath: freshPath },
      ["Sent Items"],
    );
    expect(api.addSource).not.toHaveBeenCalled();

    await user.click(screen.getByRole("button", { name: "Done" }));
    const list = await screen.findByTestId("source-list");
    expect(within(list).getAllByRole("listitem")).toHaveLength(1);
  });

  it("imports again for an Outlook (new for Windows) Source with its own Type and id", async () => {
    const user = userEvent.setup();
    const freshPath = "D:\\Fresh\\new-outlook.pst";
    const picker = makePicker({ pickFile: vi.fn().mockResolvedValue(freshPath) });
    const result: SourceImportResult = {
      ...reimportResult,
      sourceId: "src_outlook_new_0001",
      imported: 2,
      skipped: 3,
      skipReasons: { from_mismatch: 3 },
      emlDirectory: "data/private/eml/src_outlook_new_0001",
      manifestPath: "data/private/eml/src_outlook_new_0001/import_manifest.jsonl",
    };
    const updated = newOutlookSource({
      label: "New Outlook Refreshed",
      importCounts: { imported: 2, skipped: 3, dropped: 0 },
      lastImportedAt: "2026-12-16T12:30:00Z",
    });
    const api = makeApi({
      getSources: vi.fn().mockResolvedValue(viewWith([newOutlookSource()])),
      previewSource: vi.fn().mockResolvedValue({ kind: "ready", preview }),
      reimportSource: vi.fn().mockResolvedValue(updatedOutcome(updated, result)),
    });
    render(<MailSources api={api} picker={picker} />);
    await openImportAgain(user, "src_outlook_new_0001");

    const labelInput = screen.getByLabelText("Source name");
    await user.clear(labelInput);
    await user.type(labelInput, "New Outlook Refreshed");
    await user.click(screen.getByRole("button", { name: "Choose file" }));
    const pathInput = screen.getByLabelText("Exported PST file");
    await waitFor(() => expect(pathInput).toHaveValue(freshPath));
    await user.click(screen.getByRole("button", { name: "Inspect PST" }));
    await waitFor(() =>
      expect(api.previewSource).toHaveBeenCalledWith("outlook_new_pst", {
        pstPath: freshPath,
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
        "src_outlook_new_0001",
        "New Outlook Refreshed",
        { pstPath: freshPath },
        ["Sent Items"],
      ),
    );
    expect(api.addSource).not.toHaveBeenCalled();
    await screen.findByTestId("import-result");
    await user.click(screen.getByRole("button", { name: "Done" }));
    const list = await screen.findByTestId("source-list");
    expect(within(list).getAllByRole("listitem")).toHaveLength(1);
    expect(list).toHaveTextContent("Outlook (new for Windows)");
    expect(list).toHaveTextContent("src_outlook_new_0001");
    expect(list).toHaveTextContent("New Outlook Refreshed");
  });

  it("validates missing fresh path and keeps the prefilled label/type", async () => {
    const user = userEvent.setup();
    const api = makeApi({
      getSources: vi.fn().mockResolvedValue(viewWith([newOutlookSource()])),
    });
    render(<MailSources api={api} picker={makePicker()} />);
    await openImportAgain(user, "src_outlook_new_0001");

    await user.click(screen.getByRole("button", { name: "Inspect PST" }));
    expect(await screen.findByTestId("source-error")).toHaveTextContent(
      /Enter the path to your fresh exported \.pst file\./,
    );
    expect(api.previewSource).not.toHaveBeenCalled();
    expect(screen.getByLabelText("Source name")).toHaveValue("New Outlook");
  });
});
