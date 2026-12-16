import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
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
    description: "Folder or .zip of .eml files.",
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

const emptyView: SourcesView = { providers, sources: [], problem: null };

const SENT_ENTRY = "takeout_split.zip/Takeout/Mail/Sent.mbox";
const ALL_ENTRY = "takeout_split.zip/Takeout/Mail/AllMail.mbox";
const OTHER_ENTRY = "takeout_split.zip/Takeout/Mail/Other.mbox";

const gmailPreview: SourcePreview = {
  pstFileName: "takeout_split.zip",
  configuredAddressCount: 2,
  totalMessageCount: 8,
  sentLabelMessageCount: 5,
  fromMatchMessageCount: 6,
  folders: [
    {
      folder: SENT_ENTRY,
      totalMessages: 4,
      sentLabelMessages: 3,
      fromMatchMessages: 3,
      candidateMessages: 2,
      candidate: true,
    },
    {
      folder: ALL_ENTRY,
      totalMessages: 4,
      sentLabelMessages: 2,
      fromMatchMessages: 3,
      candidateMessages: 2,
      candidate: true,
    },
    {
      folder: OTHER_ENTRY,
      totalMessages: 1,
      sentLabelMessages: 0,
      fromMatchMessages: 0,
      candidateMessages: 0,
      candidate: false,
    },
  ],
  candidateFolderCount: 2,
  candidateMessageCount: 2,
};

const gmailImportResult: SourceImportResult = {
  sourceId: "src_gmail_0001",
  imported: 2,
  skipped: 6,
  dropped: 0,
  skipReasons: {
    from_mismatch: 2,
    sent_label_mismatch: 2,
    duplicate_message: 2,
  },
  dropReasons: {},
  folders: [SENT_ENTRY, ALL_ENTRY],
  emlDirectory: "data/private/eml/src_gmail_0001",
  manifestPath: "data/private/eml/src_gmail_0001/import_manifest.jsonl",
};

function gmailSource(overrides: Partial<SourceView> = {}): SourceView {
  return {
    sourceId: "src_gmail_0001",
    type: "gmail_takeout",
    typeLabel: "Gmail / Google Workspace",
    label: "Work Gmail",
    createdAt: "2026-12-16T10:00:00Z",
    status: "imported",
    importCounts: { imported: 2, skipped: 6, dropped: 0 },
    lastImportedAt: "2026-12-16T10:10:00Z",
    emlDirectory: "data/private/eml/src_gmail_0001",
    manifestPath: "data/private/eml/src_gmail_0001/import_manifest.jsonl",
    ...overrides,
  };
}

function makePicker(overrides: Partial<SourcePicker> = {}): SourcePicker {
  return {
    pickFile: vi.fn().mockResolvedValue(null),
    pickFiles: vi.fn().mockResolvedValue([]),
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

function addedGmailOutcome(source: SourceView = gmailSource()): AddSourceOutcome {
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
    view: { providers, sources: [registered], problem: null },
  };
}

function importedGmailOutcome(
  source: SourceView = gmailSource(),
  result: SourceImportResult = gmailImportResult,
): SourceImportOutcome {
  return {
    kind: "imported",
    result,
    view: { providers, sources: [source], problem: null },
  };
}

async function openGmailForm(
  user: ReturnType<typeof userEvent.setup>,
  api: SourceApi,
  picker: SourcePicker = makePicker(),
) {
  render(<MailSources api={api} picker={picker} />);
  await user.click(await screen.findByRole("button", { name: "Add source" }));
  await user.click(
    await screen.findByRole("button", { name: "Add Gmail / Google Workspace source" }),
  );
  await screen.findByRole("heading", { name: "Add Gmail / Google Workspace source" });
}

beforeEach(() => {
  vi.clearAllMocks();
});

describe("Gmail / Google Workspace Takeout flow", () => {
  it("shows Takeout instructions, fills paths via single/multi/folder picker, and accepts editable path fallback", async () => {
    const user = userEvent.setup();
    const pickFile = vi.fn().mockResolvedValue("D:\\Takeout\\Sent.mbox");
    const pickFiles = vi
      .fn()
      .mockResolvedValue(["D:\\Takeout\\Part 1.mbox", "D:\\Takeout\\Part 2.mbox"]);
    const pickFolder = vi.fn().mockResolvedValue("D:\\Takeout\\Mail");
    const picker = makePicker({ pickFile, pickFiles, pickFolder });
    const api = makeApi({
      previewSource: vi.fn().mockResolvedValue({ kind: "ready", preview: gmailPreview }),
    });
    await openGmailForm(user, api, picker);

    const instructions = screen
      .getByRole("heading", { name: "Export mail with Google Takeout" })
      .closest("section");
    expect(instructions).not.toBeNull();
    expect(instructions).toHaveTextContent(/Takeout → Mail/);
    expect(instructions).toHaveTextContent(/Sent label or all mail/);
    expect(instructions).toHaveTextContent(/\.mbox parts or per-label \.mbox files/);
    expect(instructions).toHaveTextContent(/unzip\/extract the archive/);
    expect(instructions).toHaveTextContent(/\.zip or \.tgz archive/);
    expect(
      screen
        .getByRole("heading", { name: "Add Gmail / Google Workspace source" })
        .closest("header"),
    ).toHaveTextContent(/original \.mbox files and archives are not modified/i);

    await user.type(screen.getByLabelText("Source name"), "Work Gmail");
    const pathsInput = screen.getByLabelText("Takeout export, archive, or folder");
    expect(pathsInput).toHaveValue("");

    await user.click(screen.getByRole("button", { name: "Choose file" }));
    await waitFor(() => expect(pathsInput).toHaveValue("D:\\Takeout\\Sent.mbox"));
    expect(pickFile).toHaveBeenCalledWith(
      expect.objectContaining({
        title: expect.any(String),
        filters: expect.arrayContaining([
          expect.objectContaining({
            extensions: expect.arrayContaining(["mbox", "zip", "tgz"]),
          }),
        ]),
      }),
    );
    expect(pickFiles).not.toHaveBeenCalled();
    expect(pickFolder).not.toHaveBeenCalled();

    await user.click(screen.getByRole("button", { name: "Choose files" }));
    await waitFor(() =>
      expect(pathsInput).toHaveValue("D:\\Takeout\\Part 1.mbox\nD:\\Takeout\\Part 2.mbox"),
    );
    expect(pickFiles).toHaveBeenCalledWith(
      expect.objectContaining({
        multiple: true,
        filters: expect.arrayContaining([
          expect.objectContaining({
            extensions: expect.arrayContaining(["mbox", "zip", "tgz"]),
          }),
        ]),
      }),
    );

    await user.click(screen.getByRole("button", { name: "Choose folder" }));
    await waitFor(() => expect(pathsInput).toHaveValue("D:\\Takeout\\Mail"));
    expect(pickFolder).toHaveBeenCalledWith(expect.objectContaining({ title: expect.any(String) }));

    // Editable path fallback replaces picker values.
    await user.clear(pathsInput);
    await user.type(pathsInput, "E:\\Manual\\Sent.mbox");
    await user.click(screen.getByRole("button", { name: "Inspect Takeout export" }));
    await waitFor(() =>
      expect(api.previewSource).toHaveBeenCalledWith("gmail_takeout", {
        gmailPaths: ["E:\\Manual\\Sent.mbox"],
      }),
    );
    await screen.findByRole("heading", { name: "Confirm Sent mail files" });
  });

  it("keeps multi-line paths and validates missing input and picker errors", async () => {
    const user = userEvent.setup();
    const pickFile = vi.fn().mockRejectedValue(new Error("dialog unavailable"));
    const picker = makePicker({ pickFile });
    const api = makeApi({
      previewSource: vi.fn().mockResolvedValue({ kind: "ready", preview: gmailPreview }),
    });
    await openGmailForm(user, api, picker);

    await user.type(screen.getByLabelText("Source name"), "Work Gmail");
    await user.click(screen.getByRole("button", { name: "Inspect Takeout export" }));
    expect(await screen.findByTestId("source-error")).toHaveTextContent(
      "Enter or choose a Takeout mail export, archive, or folder.",
    );
    expect(api.previewSource).not.toHaveBeenCalled();

    await user.click(screen.getByRole("button", { name: "Choose file" }));
    expect(await screen.findByTestId("source-error")).toHaveTextContent(
      "The file picker could not be opened. Enter the path manually.",
    );
    expect(screen.getByLabelText("Takeout export, archive, or folder")).toHaveValue("");

    const pathsInput = screen.getByLabelText("Takeout export, archive, or folder");
    fireEvent.change(pathsInput, {
      target: { value: "D:\\Part1.mbox\n\nD:\\Part2.mbox\nD:\\Part1.mbox" },
    });
    await user.click(screen.getByRole("button", { name: "Inspect Takeout export" }));
    await waitFor(() =>
      expect(api.previewSource).toHaveBeenCalledWith("gmail_takeout", {
        gmailPaths: ["D:\\Part1.mbox", "D:\\Part2.mbox"],
      }),
    );
  });

  it("previews counts per entry, gates on explicit confirmation, imports, and shows reasons", async () => {
    const user = userEvent.setup();
    const api = makeApi({
      previewSource: vi.fn().mockResolvedValue({ kind: "ready", preview: gmailPreview }),
      addSource: vi.fn().mockResolvedValue(addedGmailOutcome()),
      importSource: vi.fn().mockResolvedValue(importedGmailOutcome()),
    });
    await openGmailForm(user, api);
    await user.type(screen.getByLabelText("Source name"), "Work Gmail");
    fireEvent.change(screen.getByLabelText("Takeout export, archive, or folder"), {
      target: { value: "D:\\Takeout\\Sent.mbox\nD:\\Takeout\\AllMail.mbox" },
    });
    await user.click(screen.getByRole("button", { name: "Inspect Takeout export" }));
    await screen.findByRole("heading", { name: "Confirm Sent mail files" });

    expect(api.previewSource).toHaveBeenCalledWith("gmail_takeout", {
      gmailPaths: ["D:\\Takeout\\Sent.mbox", "D:\\Takeout\\AllMail.mbox"],
    });
    const summary = screen.getByTestId("preview-summary");
    expect(summary).toHaveTextContent("takeout_split.zip");
    expect(summary).toHaveTextContent("2 configured sending addresses");
    expect(summary).toHaveTextContent("8 total messages");
    expect(summary).toHaveTextContent("5 with the Gmail Sent label");
    expect(summary).toHaveTextContent("6 from your addresses");
    expect(summary).toHaveTextContent("2 candidate files");
    expect(summary).toHaveTextContent("2 Sent candidates");

    const sentRow = screen.getByTestId(`folder-row-${SENT_ENTRY}`);
    expect(sentRow).toHaveTextContent("Sent.mbox");
    expect(sentRow).toHaveTextContent("4 messages");
    expect(sentRow).toHaveTextContent("3 Sent label");
    expect(sentRow).toHaveTextContent("3 from your addresses");
    expect(sentRow).toHaveTextContent("2 Sent candidates");
    expect(sentRow).toHaveTextContent("Sent mail candidate");
    const sentCheckbox = within(sentRow).getByRole("checkbox");
    expect(sentCheckbox).toBeChecked();
    const allCheckbox = within(screen.getByTestId(`folder-row-${ALL_ENTRY}`)).getByRole(
      "checkbox",
    );
    expect(allCheckbox).toBeChecked();

    const other = screen.getByTestId("other-folders");
    expect(other).toHaveTextContent("Other.mbox");
    expect(other).toHaveTextContent("1 message");
    expect(other).toHaveTextContent("0 Sent label");
    expect(other).toHaveTextContent("No Sent candidates");

    const confirmButton = screen.getByRole("button", { name: "Confirm and import" });
    expect(confirmButton).toBeDisabled();
    const confirmation = screen.getByLabelText(
      "I confirm these messages are my Sent mail from my configured addresses.",
    );
    await user.click(confirmation);
    expect(confirmButton).toBeEnabled();

    await user.click(allCheckbox);
    expect(confirmButton).toBeEnabled();
    await user.click(allCheckbox);
    await user.click(confirmButton);

    await waitFor(() =>
      expect(api.addSource).toHaveBeenCalledWith("gmail_takeout", "Work Gmail"),
    );
    expect(api.importSource).toHaveBeenCalledWith(
      "src_gmail_0001",
      { gmailPaths: ["D:\\Takeout\\Sent.mbox", "D:\\Takeout\\AllMail.mbox"] },
      [SENT_ENTRY, ALL_ENTRY],
    );

    const result = await screen.findByTestId("import-result");
    expect(result).toHaveTextContent("Import complete");
    expect(screen.getByTestId("result-imported")).toHaveTextContent("2");
    expect(screen.getByTestId("result-skipped")).toHaveTextContent("6");
    expect(screen.getByTestId("result-dropped")).toHaveTextContent("0");
    expect(result).toHaveTextContent("Gmail Sent label missing: 2");
    expect(result).toHaveTextContent("Duplicate message across export files: 2");
    expect(result).toHaveTextContent("From address did not match your configured addresses: 2");
    expect(result).toHaveTextContent("src_gmail_0001");
    expect(result).toHaveTextContent("data/private/eml/src_gmail_0001/import_manifest.jsonl");
    expect(result).toHaveTextContent("The original Takeout export was not modified.");
    expect(result).toHaveTextContent("Entries");

    await user.click(screen.getByRole("button", { name: "Done" }));
    const list = await screen.findByTestId("source-list");
    expect(list).toHaveTextContent("Work Gmail");
    expect(list).toHaveTextContent("Gmail / Google Workspace");
    expect(list).toHaveTextContent("src_gmail_0001");
    expect(list).toHaveTextContent("2 imported");
    expect(list).toHaveTextContent("6 skipped");
  });

  it.each([
    {
      code: "no_sent_candidates" as const,
      title: "No Sent mail candidates found",
      message: "No messages matched your configured sending addresses and the Gmail Sent label.",
      hint: "Export the Sent label (or all mail) from Google Takeout, or check your configured sending addresses and try again.",
    },
    {
      code: "invalid_archive" as const,
      title: "Takeout archive could not be opened",
      message: "The selected .zip or .tgz archive is damaged or contains unsafe paths.",
      hint: "Download the Takeout archive again, or extract it and choose the .mbox files or folder.",
    },
  ])(
    "shows safe $code preview errors on add and retries without losing the path",
    async (previewError) => {
      const user = userEvent.setup();
      const api = makeApi({
        previewSource: vi
          .fn()
          .mockResolvedValueOnce({ kind: "error", ...previewError })
          .mockResolvedValueOnce({ kind: "ready", preview: gmailPreview }),
      });
      await openGmailForm(user, api);
      await user.type(screen.getByLabelText("Source name"), "Work Gmail");
      await user.type(
        screen.getByLabelText("Takeout export, archive, or folder"),
        "C:\\Broken\\export.zip",
      );
      await user.click(screen.getByRole("button", { name: "Inspect Takeout export" }));

      const alert = await screen.findByTestId("source-error");
      expect(alert).toHaveAttribute("data-error-code", previewError.code);
      expect(alert).toHaveTextContent(previewError.title);
      expect(alert).toHaveTextContent(previewError.message);
      expect(alert).toHaveTextContent(previewError.hint);
      expect(
        screen.getByRole("heading", { name: "Add Gmail / Google Workspace source" }),
      ).toBeInTheDocument();
      expect(screen.getByLabelText("Takeout export, archive, or folder")).toHaveValue(
        "C:\\Broken\\export.zip",
      );
      expect(api.addSource).not.toHaveBeenCalled();

      await user.click(screen.getByRole("button", { name: "Inspect Takeout export" }));
      expect(
        await screen.findByRole("heading", { name: "Confirm Sent mail files" }),
      ).toBeInTheDocument();
    },
  );

  it("shows import errors on the confirmation step and retries without duplicating the Source", async () => {
    const user = userEvent.setup();
    const api = makeApi({
      previewSource: vi.fn().mockResolvedValue({ kind: "ready", preview: gmailPreview }),
      addSource: vi.fn().mockResolvedValue(addedGmailOutcome()),
      importSource: vi
        .fn()
        .mockResolvedValueOnce({
          kind: "error",
          code: "invalid_archive",
          title: "Takeout archive could not be opened",
          message: "The selected .zip or .tgz archive is damaged or contains unsafe paths.",
          hint: "Download the Takeout archive again.",
        })
        .mockResolvedValueOnce(importedGmailOutcome()),
    });
    await openGmailForm(user, api);
    await user.type(screen.getByLabelText("Source name"), "Work Gmail");
    await user.type(
      screen.getByLabelText("Takeout export, archive, or folder"),
      "C:\\Takeout\\export.zip",
    );
    await user.click(screen.getByRole("button", { name: "Inspect Takeout export" }));
    await screen.findByRole("heading", { name: "Confirm Sent mail files" });
    await user.click(
      screen.getByLabelText(
        "I confirm these messages are my Sent mail from my configured addresses.",
      ),
    );
    await user.click(screen.getByRole("button", { name: "Confirm and import" }));

    const alert = await screen.findByTestId("source-error");
    expect(alert).toHaveAttribute("data-error-code", "invalid_archive");
    expect(alert).toHaveTextContent("Takeout archive could not be opened");
    expect(
      screen.getByRole("heading", { name: "Confirm Sent mail files" }),
    ).toBeInTheDocument();
    expect(api.addSource).toHaveBeenCalledTimes(1);

    await user.click(screen.getByRole("button", { name: "Confirm and import" }));
    expect(await screen.findByTestId("import-result")).toBeInTheDocument();
    expect(api.addSource).toHaveBeenCalledTimes(1);
    expect(api.importSource).toHaveBeenCalledTimes(2);
  });

  it("imports again for a Gmail Source with fresh input, preview, confirmation, and the same source id", async () => {
    const user = userEvent.setup();
    const freshPath = "D:\\Fresh\\Sent.mbox";
    const picker = makePicker({
      pickFile: vi.fn().mockResolvedValue(freshPath),
    });
    const reimportResult: SourceImportResult = {
      ...gmailImportResult,
      imported: 1,
      skipped: 1,
      skipReasons: { sent_label_mismatch: 1 },
      folders: [SENT_ENTRY],
    };
    const updated = gmailSource({
      label: "Work Gmail Refreshed",
      importCounts: { imported: 1, skipped: 1, dropped: 0 },
      lastImportedAt: "2026-12-16T12:00:00Z",
    });
    const api = makeApi({
      getSources: vi.fn().mockResolvedValue({
        providers,
        sources: [gmailSource()],
        problem: null,
      }),
      previewSource: vi.fn().mockResolvedValue({ kind: "ready", preview: gmailPreview }),
      reimportSource: vi.fn().mockResolvedValue({
        kind: "imported",
        result: reimportResult,
        view: { providers, sources: [updated], problem: null },
      }),
    });
    render(<MailSources api={api} picker={picker} />);

    const card = await screen.findByTestId("source-src_gmail_0001");
    expect(within(card).getByRole("button", { name: "Import again" })).toBeEnabled();
    await user.click(within(card).getByRole("button", { name: "Import again" }));
    await screen.findByRole("heading", { name: "Import again" });
    expect(screen.getByText("Gmail / Google Workspace")).toBeInTheDocument();
    expect(screen.getByText(/Existing source id/i)).toHaveTextContent("src_gmail_0001");
    expect(screen.getByLabelText("Source name")).toHaveValue("Work Gmail");
    const pathsInput = screen.getByLabelText("Takeout export, archive, or folder");
    expect(pathsInput).toHaveValue("");
    expect(
      screen.getByRole("heading", { name: "Import again" }).closest("header"),
    ).toHaveTextContent(/previous \.eml files stay in place until the new import succeeds/i);

    await user.click(screen.getByRole("button", { name: "Inspect Takeout export" }));
    expect(await screen.findByTestId("source-error")).toHaveTextContent(
      "Enter or choose a fresh Takeout mail export, archive, or folder.",
    );
    expect(api.previewSource).not.toHaveBeenCalled();
    expect(api.reimportSource).not.toHaveBeenCalled();
    expect(api.addSource).not.toHaveBeenCalled();

    await user.click(screen.getByRole("button", { name: "Choose file" }));
    await waitFor(() => expect(pathsInput).toHaveValue(freshPath));
    const labelInput = screen.getByLabelText("Source name");
    await user.clear(labelInput);
    await user.type(labelInput, "Work Gmail Refreshed");
    await user.click(screen.getByRole("button", { name: "Inspect Takeout export" }));
    await waitFor(() =>
      expect(api.previewSource).toHaveBeenCalledWith("gmail_takeout", {
        gmailPaths: [freshPath],
      }),
    );
    await screen.findByRole("heading", { name: "Confirm Sent mail files" });
    const confirmButton = screen.getByRole("button", { name: "Confirm and import" });
    expect(confirmButton).toBeDisabled();
    await user.click(
      screen.getByLabelText(
        "I confirm these messages are my Sent mail from my configured addresses.",
      ),
    );
    await user.click(confirmButton);

    await waitFor(() =>
      expect(api.reimportSource).toHaveBeenCalledWith(
        "src_gmail_0001",
        "Work Gmail Refreshed",
        { gmailPaths: [freshPath] },
        [SENT_ENTRY, ALL_ENTRY],
      ),
    );
    expect(api.addSource).not.toHaveBeenCalled();
    expect(api.importSource).not.toHaveBeenCalled();

    const result = await screen.findByTestId("import-result");
    expect(result).toHaveTextContent("src_gmail_0001");
    expect(screen.getByTestId("add-source")).toHaveTextContent(
      /Import again replaced the converted \.eml files/i,
    );
    expect(result).toHaveTextContent("1");
    expect(result).toHaveTextContent("Gmail Sent label missing: 1");
    expect(result).toHaveTextContent(/previous converted mail was replaced only after/i);

    await user.click(screen.getByRole("button", { name: "Done" }));
    const list = await screen.findByTestId("source-list");
    expect(within(list).getAllByRole("listitem")).toHaveLength(1);
    expect(list).toHaveTextContent("Work Gmail Refreshed");
    expect(list).toHaveTextContent("src_gmail_0001");
    expect(list).toHaveTextContent("1 imported");
    expect(list).toHaveTextContent("1 skipped");
  });

  it("shows a safe zero-candidate error on Import again and keeps the existing Source", async () => {
    const user = userEvent.setup();
    const api = makeApi({
      getSources: vi.fn().mockResolvedValue({
        providers,
        sources: [gmailSource()],
        problem: null,
      }),
      previewSource: vi.fn().mockResolvedValue({
        kind: "error",
        code: "no_sent_candidates",
        title: "No Sent mail candidates found",
        message: "No messages matched your configured sending addresses and the Gmail Sent label.",
        hint: "Export the Sent label (or all mail) from Google Takeout, or check your configured sending addresses and try again.",
      }),
    });
    render(<MailSources api={api} picker={makePicker()} />);
    const card = await screen.findByTestId("source-src_gmail_0001");
    await user.click(within(card).getByRole("button", { name: "Import again" }));
    await screen.findByRole("heading", { name: "Import again" });
    await user.type(
      screen.getByLabelText("Takeout export, archive, or folder"),
      "D:\\Fresh\\NoSent.mbox",
    );
    await user.click(screen.getByRole("button", { name: "Inspect Takeout export" }));
    const alert = await screen.findByTestId("source-error");
    expect(alert).toHaveAttribute("data-error-code", "no_sent_candidates");
    expect(alert).toHaveTextContent("No Sent mail candidates found");
    expect(api.reimportSource).not.toHaveBeenCalled();
    expect(api.addSource).not.toHaveBeenCalled();

    await user.click(screen.getByRole("button", { name: "Back" }));
    const list = await screen.findByTestId("source-list");
    expect(list).toHaveTextContent("Work Gmail");
    expect(list).toHaveTextContent("src_gmail_0001");
  });
});
