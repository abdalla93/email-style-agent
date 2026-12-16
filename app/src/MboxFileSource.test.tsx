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
    description:
      "Generic .mbox export from Apple Mail, Thunderbird export, or another mail tool; choose one or more .mbox files or a folder of .mbox files.",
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

const emptyView: SourcesView = { providers, sources: [], problem: null };

const INBOX_ENTRY = "Inbox.mbox";
const SENT_TWO_ENTRY = "Sent-2.mbox";
const SENT_ENTRY = "Sent.mbox";

const mboxPreview: SourcePreview = {
  pstFileName: "MailExport",
  configuredAddressCount: 2,
  totalMessageCount: 8,
  fromMatchMessageCount: 5,
  folders: [
    {
      folder: INBOX_ENTRY,
      totalMessages: 2,
      fromMatchMessages: 1,
      candidateMessages: 0,
      candidate: false,
    },
    {
      folder: SENT_TWO_ENTRY,
      totalMessages: 1,
      fromMatchMessages: 1,
      candidateMessages: 1,
      candidate: true,
    },
    {
      folder: SENT_ENTRY,
      totalMessages: 5,
      fromMatchMessages: 3,
      candidateMessages: 3,
      candidate: true,
    },
  ],
  candidateFolderCount: 2,
  candidateMessageCount: 4,
};

const freshPreview: SourcePreview = {
  pstFileName: "FreshSent.mbox",
  configuredAddressCount: 2,
  totalMessageCount: 2,
  fromMatchMessageCount: 1,
  folders: [
    {
      folder: "FreshSent.mbox",
      totalMessages: 2,
      fromMatchMessages: 1,
      candidateMessages: 1,
      candidate: true,
    },
  ],
  candidateFolderCount: 1,
  candidateMessageCount: 1,
};

const mboxResult: SourceImportResult = {
  sourceId: "src_mbox_0001",
  imported: 3,
  skipped: 1,
  dropped: 2,
  skipReasons: { from_mismatch: 1 },
  dropReasons: { message_unreadable: 1, no_body: 1 },
  folders: [SENT_TWO_ENTRY, SENT_ENTRY],
  emlDirectory: "data/private/eml/src_mbox_0001",
  manifestPath: "data/private/eml/src_mbox_0001/import_manifest.jsonl",
};

function mboxSource(overrides: Partial<SourceView> = {}): SourceView {
  return {
    sourceId: "src_mbox_0001",
    type: "mbox_file",
    typeLabel: "MBOX file",
    label: "Apple Mail",
    createdAt: "2026-12-16T10:00:00Z",
    status: "imported",
    importCounts: { imported: 3, skipped: 1, dropped: 2 },
    lastImportedAt: "2026-12-16T10:10:00Z",
    emlDirectory: "data/private/eml/src_mbox_0001",
    manifestPath: "data/private/eml/src_mbox_0001/import_manifest.jsonl",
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

function addedMboxOutcome(source: SourceView = mboxSource()): AddSourceOutcome {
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

function importedMboxOutcome(
  source: SourceView = mboxSource(),
  result: SourceImportResult = mboxResult,
): SourceImportOutcome {
  return {
    kind: "imported",
    result,
    view: { providers, sources: [source], problem: null },
  };
}

async function openMboxForm(
  user: ReturnType<typeof userEvent.setup>,
  api: SourceApi,
  picker: SourcePicker = makePicker(),
) {
  render(<MailSources api={api} picker={picker} />);
  await user.click(await screen.findByRole("button", { name: "Add source" }));
  await user.click(await screen.findByRole("button", { name: "Add MBOX file source" }));
  await screen.findByRole("heading", { name: "Add MBOX file source" });
}

async function fillMboxForm(
  user: ReturnType<typeof userEvent.setup>,
  label = "Apple Mail",
  paths = "C:\\Mail\\Sent.mbox\nC:\\Mail\\Sent-2.mbox",
) {
  const labelInput = screen.getByLabelText("Source name");
  const pathInput = screen.getByLabelText("MBOX files or folder");
  await user.clear(labelInput);
  await user.type(labelInput, label);
  fireEvent.change(pathInput, { target: { value: paths } });
}

async function advanceToMboxPreview(
  user: ReturnType<typeof userEvent.setup>,
  api: SourceApi,
) {
  await openMboxForm(user, api);
  await fillMboxForm(user);
  await user.click(screen.getByRole("button", { name: "Inspect MBOX files" }));
  await screen.findByRole("heading", { name: "Confirm Sent mail files" });
}

beforeEach(() => {
  vi.clearAllMocks();
});

describe("MBOX file Source Type", () => {
  it("enables the MBOX file catalog tile in order with generic mbox instructions", async () => {
    const user = userEvent.setup();
    const api = makeApi();
    render(<MailSources api={api} picker={makePicker()} />);
    await user.click(await screen.findByRole("button", { name: "Add source" }));
    expect(await screen.findByRole("heading", { name: "Add a source" })).toBeInTheDocument();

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

    const card = screen.getByTestId("provider-mbox_file");
    expect(card).toHaveTextContent("MBOX file");
    expect(card).toHaveTextContent(/Apple Mail, Thunderbird/i);
    expect(card).toHaveTextContent(/\.mbox files or a folder/i);
    expect(card).not.toHaveTextContent(/coming later/i);
    expect(screen.queryByTestId("provider-coming-mbox_file")).toBeNull();
    const addButton = screen.getByRole("button", { name: "Add MBOX file source" });
    expect(addButton).toBeEnabled();

    await user.click(addButton);
    expect(
      await screen.findByRole("heading", { name: "Add MBOX file source" }),
    ).toBeInTheDocument();
    const instructions = screen
      .getByRole("heading", { name: "Export Sent mail as .mbox files" })
      .closest("section");
    expect(instructions).not.toBeNull();
    expect(instructions).toHaveTextContent(/Apple Mail/i);
    expect(instructions).toHaveTextContent(/Thunderbird/i);
    expect(instructions).toHaveTextContent(/another mail tool/i);
    expect(instructions).toHaveTextContent(/split into multiple parts/i);
    expect(instructions).toHaveTextContent(/folder/i);
    expect(instructions).toHaveTextContent(/Sent-named \.mbox files/i);
    expect(instructions).toHaveTextContent(/original files are not modified/i);
    expect(
      screen.getByRole("heading", { name: "Add MBOX file source" }).closest("header"),
    ).toHaveTextContent(/original \.mbox files are not modified/i);
    expect(screen.getByLabelText("Source name")).toBeInTheDocument();
    expect(screen.getByLabelText("MBOX files or folder")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Choose file" })).toBeEnabled();
    expect(screen.getByRole("button", { name: "Choose files" })).toBeEnabled();
    expect(screen.getByRole("button", { name: "Choose folder" })).toBeEnabled();
  });

  it("fills paths via single/multi-file/folder pickers and accepts editable multi-line paths", async () => {
    const user = userEvent.setup();
    const pickFile = vi.fn().mockResolvedValue("D:\\Mail\\Sent.mbox");
    const pickFiles = vi
      .fn()
      .mockResolvedValue(["D:\\Mail\\Sent.mbox", "D:\\Mail\\Sent-2.mbox"]);
    const pickFolder = vi.fn().mockResolvedValue("D:\\Mail\\MailExport");
    const picker = makePicker({ pickFile, pickFiles, pickFolder });
    const api = makeApi({
      previewSource: vi.fn().mockResolvedValue({ kind: "ready", preview: mboxPreview }),
    });
    await openMboxForm(user, api, picker);

    await user.type(screen.getByLabelText("Source name"), "Apple Mail");
    const pathsInput = screen.getByLabelText("MBOX files or folder");
    expect(pathsInput).toHaveValue("");

    await user.click(screen.getByRole("button", { name: "Choose file" }));
    await waitFor(() => expect(pathsInput).toHaveValue("D:\\Mail\\Sent.mbox"));
    expect(pickFile).toHaveBeenCalledWith(
      expect.objectContaining({
        title: "Choose MBOX file",
        filters: expect.arrayContaining([
          expect.objectContaining({ extensions: ["mbox"] }),
        ]),
      }),
    );
    expect(pickFiles).not.toHaveBeenCalled();
    expect(pickFolder).not.toHaveBeenCalled();

    await user.click(screen.getByRole("button", { name: "Choose files" }));
    await waitFor(() =>
      expect(pathsInput).toHaveValue("D:\\Mail\\Sent.mbox\nD:\\Mail\\Sent-2.mbox"),
    );
    expect(pickFiles).toHaveBeenCalledWith(
      expect.objectContaining({
        title: "Choose MBOX files",
        multiple: true,
        filters: expect.arrayContaining([
          expect.objectContaining({ extensions: ["mbox"] }),
        ]),
      }),
    );

    await user.click(screen.getByRole("button", { name: "Choose folder" }));
    await waitFor(() => expect(pathsInput).toHaveValue("D:\\Mail\\MailExport"));
    expect(pickFolder).toHaveBeenCalledWith({ title: "Choose MBOX folder" });

    // Editable path fallback replaces picker values and keeps one path per line.
    fireEvent.change(pathsInput, {
      target: {
        value:
          "E:\\Manual\\Sent.mbox\n\nE:\\Manual\\Sent-2.mbox\nE:\\Manual\\Sent.mbox",
      },
    });
    await user.click(screen.getByRole("button", { name: "Inspect MBOX files" }));
    await waitFor(() =>
      expect(api.previewSource).toHaveBeenCalledWith("mbox_file", {
        mboxPaths: ["E:\\Manual\\Sent.mbox", "E:\\Manual\\Sent-2.mbox"],
      }),
    );
    await screen.findByRole("heading", { name: "Confirm Sent mail files" });
  });

  it("validates missing input, reports picker failures safely, and retries", async () => {
    const user = userEvent.setup();
    const pickFile = vi.fn().mockRejectedValue(new Error("dialog unavailable"));
    const picker = makePicker({ pickFile });
    const api = makeApi({
      previewSource: vi.fn().mockResolvedValue({ kind: "ready", preview: mboxPreview }),
    });
    await openMboxForm(user, api, picker);

    await user.type(screen.getByLabelText("Source name"), "Apple Mail");
    await user.click(screen.getByRole("button", { name: "Inspect MBOX files" }));
    expect(await screen.findByTestId("source-error")).toHaveTextContent(
      "Enter or choose one or more .mbox files or a folder.",
    );
    expect(api.previewSource).not.toHaveBeenCalled();

    await user.click(screen.getByRole("button", { name: "Choose file" }));
    expect(await screen.findByTestId("source-error")).toHaveTextContent(
      "The file picker could not be opened. Enter the path manually.",
    );
    expect(screen.getByLabelText("MBOX files or folder")).toHaveValue("");

    const pathsInput = screen.getByLabelText("MBOX files or folder");
    fireEvent.change(pathsInput, {
      target: { value: "D:\\Part1.mbox\nD:\\Part2.mbox" },
    });
    await user.click(screen.getByRole("button", { name: "Inspect MBOX files" }));
    await waitFor(() =>
      expect(api.previewSource).toHaveBeenCalledWith("mbox_file", {
        mboxPaths: ["D:\\Part1.mbox", "D:\\Part2.mbox"],
      }),
    );
  });

  it("previews Sent-named candidates and counts, gates import on confirmation, and reports results", async () => {
    const user = userEvent.setup();
    const api = makeApi({
      previewSource: vi.fn().mockResolvedValue({ kind: "ready", preview: mboxPreview }),
      addSource: vi.fn().mockResolvedValue(addedMboxOutcome()),
      importSource: vi.fn().mockResolvedValue(importedMboxOutcome()),
    });
    await advanceToMboxPreview(user, api);
    expect(api.previewSource).toHaveBeenCalledWith("mbox_file", {
      mboxPaths: ["C:\\Mail\\Sent.mbox", "C:\\Mail\\Sent-2.mbox"],
    });

    const summary = screen.getByTestId("preview-summary");
    expect(summary).toHaveTextContent("MailExport");
    expect(summary).toHaveTextContent("2 configured sending addresses");
    expect(summary).toHaveTextContent("8 total messages");
    expect(summary).toHaveTextContent("5 from your addresses");
    expect(summary).toHaveTextContent("2 Sent-named files");
    expect(summary).toHaveTextContent("4 Sent candidates");

    const sentRow = screen.getByTestId(`folder-row-${SENT_ENTRY}`);
    expect(sentRow).toHaveTextContent("Sent.mbox");
    expect(sentRow).toHaveTextContent("5 messages");
    expect(sentRow).toHaveTextContent("3 from your addresses");
    expect(sentRow).toHaveTextContent("3 Sent candidates");
    expect(sentRow).toHaveTextContent("Sent-named .mbox candidate");
    const sentCheckbox = within(sentRow).getByRole("checkbox");
    expect(sentCheckbox).toBeChecked();
    const sentTwoRow = screen.getByTestId(`folder-row-${SENT_TWO_ENTRY}`);
    expect(sentTwoRow).toHaveTextContent("Sent-2.mbox");
    expect(sentTwoRow).toHaveTextContent("1 message");
    expect(sentTwoRow).toHaveTextContent("1 from your addresses");
    expect(sentTwoRow).toHaveTextContent("1 Sent candidate");
    const sentTwoCheckbox = within(sentTwoRow).getByRole("checkbox");
    expect(sentTwoCheckbox).toBeChecked();

    const heading = screen.getByRole("heading", { name: "Sent-named MBOX file candidates" });
    expect(heading).toBeInTheDocument();
    const other = screen.getByTestId("other-folders");
    expect(other).toHaveTextContent("Other .mbox files (not imported)");
    expect(other).toHaveTextContent("Inbox.mbox");
    expect(other).toHaveTextContent("2 messages");
    expect(other).toHaveTextContent("1 from your addresses");
    expect(other).toHaveTextContent("No Sent candidates");

    const confirmButton = screen.getByRole("button", { name: "Confirm and import" });
    expect(confirmButton).toBeDisabled();
    expect(api.addSource).not.toHaveBeenCalled();
    expect(api.importSource).not.toHaveBeenCalled();

    const confirmation = screen.getByLabelText(
      "I confirm these messages are my Sent mail from my configured addresses.",
    );
    await user.click(confirmation);
    expect(confirmButton).toBeEnabled();

    await user.click(sentCheckbox);
    expect(confirmButton).toBeEnabled();
    await user.click(sentCheckbox);
    await user.click(sentTwoCheckbox);
    expect(confirmButton).toBeEnabled();
    await user.click(sentTwoCheckbox);
    expect(confirmButton).toBeEnabled();

    await user.click(confirmButton);
    await waitFor(() => expect(api.addSource).toHaveBeenCalledWith("mbox_file", "Apple Mail"));
    expect(api.importSource).toHaveBeenCalledWith(
      "src_mbox_0001",
      { mboxPaths: ["C:\\Mail\\Sent.mbox", "C:\\Mail\\Sent-2.mbox"] },
      [SENT_TWO_ENTRY, SENT_ENTRY],
    );

    const result = await screen.findByTestId("import-result");
    expect(result).toHaveTextContent("Import complete");
    expect(screen.getByTestId("result-imported")).toHaveTextContent("3");
    expect(screen.getByTestId("result-skipped")).toHaveTextContent("1");
    expect(screen.getByTestId("result-dropped")).toHaveTextContent("2");
    expect(result).toHaveTextContent(
      "From address did not match your configured addresses: 1",
    );
    expect(result).toHaveTextContent("Message could not be read: 1");
    expect(result).toHaveTextContent("No plain, HTML, or attachment content: 1");
    expect(result).toHaveTextContent("src_mbox_0001");
    expect(result).toHaveTextContent("data/private/eml/src_mbox_0001/import_manifest.jsonl");
    expect(result).toHaveTextContent("The original .mbox files were not modified.");
    expect(result).toHaveTextContent("Files");

    await user.click(screen.getByRole("button", { name: "Done" }));
    const list = await screen.findByTestId("source-list");
    expect(list).toHaveTextContent("Apple Mail");
    expect(list).toHaveTextContent("MBOX file");
    expect(list).toHaveTextContent("src_mbox_0001");
    expect(list).toHaveTextContent("3 imported");
    expect(list).toHaveTextContent("1 skipped");
    expect(list).toHaveTextContent("2 dropped");
  });

  it.each([
    {
      code: "no_sent_candidates" as const,
      title: "No Sent mail candidates found",
      message: "No Sent-named .mbox files contained messages from your configured sending addresses.",
      hint: "Choose Sent-named .mbox files exported from your mail app, or check your configured sending addresses and try again.",
    },
    {
      code: "invalid_export" as const,
      title: "MBOX export could not be read",
      message: "The selected file is not a valid .mbox export or it is malformed.",
      hint: "Choose a standard .mbox file exported from Apple Mail, Thunderbird, or another mail tool, or a folder of .mbox files.",
    },
  ])(
    "shows safe $code preview errors on add and retries without losing the path",
    async (previewError) => {
      const user = userEvent.setup();
      const api = makeApi({
        previewSource: vi
          .fn()
          .mockResolvedValueOnce({ kind: "error", ...previewError })
          .mockResolvedValueOnce({ kind: "ready", preview: mboxPreview }),
      });
      await openMboxForm(user, api);
      await fillMboxForm(user, "Apple Mail", "C:\\Broken\\Inbox.mbox");
      await user.click(screen.getByRole("button", { name: "Inspect MBOX files" }));

      const alert = await screen.findByTestId("source-error");
      expect(alert).toHaveAttribute("data-error-code", previewError.code);
      expect(alert).toHaveTextContent(previewError.title);
      expect(alert).toHaveTextContent(previewError.message);
      expect(alert).toHaveTextContent(previewError.hint);
      expect(
        screen.getByRole("heading", { name: "Add MBOX file source" }),
      ).toBeInTheDocument();
      expect(screen.getByLabelText("MBOX files or folder")).toHaveValue(
        "C:\\Broken\\Inbox.mbox",
      );
      expect(api.addSource).not.toHaveBeenCalled();

      await user.click(screen.getByRole("button", { name: "Inspect MBOX files" }));
      expect(
        await screen.findByRole("heading", { name: "Confirm Sent mail files" }),
      ).toBeInTheDocument();
    },
  );

  it("shows import errors on the confirmation step and retries without duplicating the Source", async () => {
    const user = userEvent.setup();
    const api = makeApi({
      previewSource: vi.fn().mockResolvedValue({ kind: "ready", preview: mboxPreview }),
      addSource: vi.fn().mockResolvedValue(addedMboxOutcome()),
      importSource: vi
        .fn()
        .mockResolvedValueOnce({
          kind: "error",
          code: "adapter_failed",
          title: "MBOX import failed",
          message: "The MBOX Adapter could not complete. The original export was not modified.",
          hint: "Check the .mbox files or folder and try again, or run Diagnostics.",
        })
        .mockResolvedValueOnce(importedMboxOutcome()),
    });
    await advanceToMboxPreview(user, api);
    await user.click(
      screen.getByLabelText(
        "I confirm these messages are my Sent mail from my configured addresses.",
      ),
    );
    const confirmButton = screen.getByRole("button", { name: "Confirm and import" });
    await user.click(confirmButton);

    const alert = await screen.findByTestId("source-error");
    expect(alert).toHaveAttribute("data-error-code", "adapter_failed");
    expect(alert).toHaveTextContent("MBOX import failed");
    expect(
      screen.getByRole("heading", { name: "Confirm Sent mail files" }),
    ).toBeInTheDocument();
    expect(api.addSource).toHaveBeenCalledTimes(1);

    await user.click(confirmButton);
    expect(await screen.findByTestId("import-result")).toBeInTheDocument();
    expect(api.addSource).toHaveBeenCalledTimes(1);
    expect(api.importSource).toHaveBeenCalledTimes(2);
  });

  it("imports again for an MBOX Source with fresh selection, preview, confirmation, and same source id", async () => {
    const user = userEvent.setup();
    const freshPath = "D:\\Fresh\\FreshSent.mbox";
    const picker = makePicker({ pickFile: vi.fn().mockResolvedValue(freshPath) });
    const reimportResult: SourceImportResult = {
      ...mboxResult,
      imported: 1,
      skipped: 1,
      dropped: 0,
      skipReasons: { from_mismatch: 1 },
      dropReasons: {},
      folders: ["FreshSent.mbox"],
    };
    const updated = mboxSource({
      label: "Apple Mail Refreshed",
      importCounts: { imported: 1, skipped: 1, dropped: 0 },
      lastImportedAt: "2026-12-16T12:00:00Z",
    });
    const api = makeApi({
      getSources: vi.fn().mockResolvedValue({
        providers,
        sources: [mboxSource()],
        problem: null,
      }),
      previewSource: vi.fn().mockResolvedValue({ kind: "ready", preview: freshPreview }),
      reimportSource: vi.fn().mockResolvedValue({
        kind: "imported",
        result: reimportResult,
        view: { providers, sources: [updated], problem: null },
      }),
    });
    render(<MailSources api={api} picker={picker} />);

    const card = await screen.findByTestId("source-src_mbox_0001");
    expect(within(card).getByRole("button", { name: "Import again" })).toBeEnabled();
    await user.click(within(card).getByRole("button", { name: "Import again" }));
    await screen.findByRole("heading", { name: "Import again" });
    expect(screen.getByText("MBOX file")).toBeInTheDocument();
    expect(screen.getByText(/Existing source id/i)).toHaveTextContent("src_mbox_0001");
    expect(screen.getByLabelText("Source name")).toHaveValue("Apple Mail");
    const pathsInput = screen.getByLabelText("MBOX files or folder");
    expect(pathsInput).toHaveValue("");
    expect(
      screen.getByRole("heading", { name: "Import again" }).closest("header"),
    ).toHaveTextContent(/previous \.eml files stay in place until the new import succeeds/i);

    await user.click(screen.getByRole("button", { name: "Inspect MBOX files" }));
    expect(await screen.findByTestId("source-error")).toHaveTextContent(
      "Enter or choose fresh .mbox files or a folder.",
    );
    expect(api.previewSource).not.toHaveBeenCalled();
    expect(api.reimportSource).not.toHaveBeenCalled();
    expect(api.addSource).not.toHaveBeenCalled();

    await user.click(screen.getByRole("button", { name: "Choose file" }));
    await waitFor(() => expect(pathsInput).toHaveValue(freshPath));
    const labelInput = screen.getByLabelText("Source name");
    await user.clear(labelInput);
    await user.type(labelInput, "Apple Mail Refreshed");
    await user.click(screen.getByRole("button", { name: "Inspect MBOX files" }));
    await waitFor(() =>
      expect(api.previewSource).toHaveBeenCalledWith("mbox_file", {
        mboxPaths: [freshPath],
      }),
    );
    await screen.findByRole("heading", { name: "Confirm Sent mail files" });
    const summary = screen.getByTestId("preview-summary");
    expect(summary).toHaveTextContent("FreshSent.mbox");
    expect(summary).toHaveTextContent("2 total messages");
    expect(summary).toHaveTextContent("1 from your addresses");
    expect(summary).toHaveTextContent("1 Sent-named file");
    expect(summary).toHaveTextContent("1 Sent candidate");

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
        "src_mbox_0001",
        "Apple Mail Refreshed",
        { mboxPaths: [freshPath] },
        ["FreshSent.mbox"],
      ),
    );
    expect(api.addSource).not.toHaveBeenCalled();
    expect(api.importSource).not.toHaveBeenCalled();

    const result = await screen.findByTestId("import-result");
    expect(result).toHaveTextContent("src_mbox_0001");
    expect(screen.getByTestId("add-source")).toHaveTextContent(
      /Import again replaced the converted \.eml files/i,
    );
    expect(screen.getByTestId("result-imported")).toHaveTextContent("1");
    expect(result).toHaveTextContent("From address did not match your configured addresses: 1");
    expect(result).toHaveTextContent(/previous converted mail was replaced only after/i);

    await user.click(screen.getByRole("button", { name: "Done" }));
    const list = await screen.findByTestId("source-list");
    expect(within(list).getAllByRole("listitem")).toHaveLength(1);
    expect(list).toHaveTextContent("Apple Mail Refreshed");
    expect(list).toHaveTextContent("src_mbox_0001");
    expect(list).toHaveTextContent("1 imported");
    expect(list).toHaveTextContent("1 skipped");
  });

  it("shows a safe zero-candidate error on Import again and keeps the existing Source", async () => {
    const user = userEvent.setup();
    const api = makeApi({
      getSources: vi.fn().mockResolvedValue({
        providers,
        sources: [mboxSource()],
        problem: null,
      }),
      previewSource: vi.fn().mockResolvedValue({
        kind: "error",
        code: "no_sent_candidates",
        title: "No Sent mail candidates found",
        message:
          "No Sent-named .mbox files contained messages from your configured sending addresses.",
        hint: "Choose Sent-named .mbox files exported from your mail app, or check your configured sending addresses and try again.",
      }),
    });
    render(<MailSources api={api} picker={makePicker()} />);
    const card = await screen.findByTestId("source-src_mbox_0001");
    await user.click(within(card).getByRole("button", { name: "Import again" }));
    await screen.findByRole("heading", { name: "Import again" });
    fireEvent.change(screen.getByLabelText("MBOX files or folder"), {
      target: { value: "D:\\Fresh\\InboxOnly.mbox" },
    });
    await user.click(screen.getByRole("button", { name: "Inspect MBOX files" }));
    const alert = await screen.findByTestId("source-error");
    expect(alert).toHaveAttribute("data-error-code", "no_sent_candidates");
    expect(alert).toHaveTextContent("No Sent mail candidates found");
    expect(api.reimportSource).not.toHaveBeenCalled();
    expect(api.addSource).not.toHaveBeenCalled();

    await user.click(screen.getByRole("button", { name: "Back" }));
    const list = await screen.findByTestId("source-list");
    expect(list).toHaveTextContent("Apple Mail");
    expect(list).toHaveTextContent("src_mbox_0001");
  });
});
