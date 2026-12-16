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
    description: "Read-only Microsoft 365 or Outlook.com Sent Items through Microsoft Graph.",
    available: true,
    availabilityNote: null,
    network: true,
  },
];

const emptyView: SourcesView = { providers, sources: [], problem: null };

function emlSource(overrides: Partial<SourceView> = {}): SourceView {
  return {
    sourceId: "src_eml_0001",
    type: "eml_files",
    typeLabel: "EML files",
    label: "EML Export",
    createdAt: "2026-12-16T10:00:00Z",
    status: "imported",
    importCounts: { imported: 3, skipped: 2, dropped: 2 },
    lastImportedAt: "2026-12-16T10:10:00Z",
    emlDirectory: "data/private/eml/src_eml_0001",
    manifestPath: "data/private/eml/src_eml_0001/import_manifest.jsonl",
    ...overrides,
  };
}

const filePreview: SourcePreview = {
  pstFileName: "",
  configuredAddressCount: 2,
  folders: [],
  candidateFolderCount: 0,
  candidateMessageCount: 4,
  files: [
    {
      file: "eml_source",
      totalMessages: 7,
      fromMatchMessages: 4,
      candidate: true,
    },
  ],
};

const zipPreview: SourcePreview = {
  pstFileName: "",
  configuredAddressCount: 2,
  folders: [],
  candidateFolderCount: 0,
  candidateMessageCount: 2,
  files: [
    {
      file: "fresh-eml.zip",
      totalMessages: 2,
      fromMatchMessages: 2,
      candidate: true,
    },
  ],
};

const emlResult: SourceImportResult = {
  sourceId: "src_eml_0001",
  imported: 3,
  skipped: 2,
  dropped: 2,
  skipReasons: { from_mismatch: 2 },
  dropReasons: { message_unreadable: 1, no_body: 1 },
  folders: ["NoMatch", "Sent", "Sent/2025"],
  emlDirectory: "data/private/eml/src_eml_0001",
  manifestPath: "data/private/eml/src_eml_0001/import_manifest.jsonl",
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

function addedOutcome(source: SourceView = emlSource()): AddSourceOutcome {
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

function importedOutcome(
  source: SourceView = emlSource(),
  result: SourceImportResult = emlResult,
): SourceImportOutcome {
  return {
    kind: "imported",
    result,
    view: { providers, sources: [source], problem: null },
  };
}

async function openEmlForm(
  user: ReturnType<typeof userEvent.setup>,
  api: SourceApi,
  picker: SourcePicker = makePicker(),
) {
  render(<MailSources api={api} picker={picker} />);
  await user.click(await screen.findByRole("button", { name: "Add source" }));
  await user.click(await screen.findByRole("button", { name: "Add EML files source" }));
  await screen.findByRole("heading", { name: "Add EML files source" });
}

async function fillEmlForm(
  user: ReturnType<typeof userEvent.setup>,
  label = "EML Export",
  emlPath = "C:\\Mail\\EML Export",
) {
  const labelInput = screen.getByLabelText("Source name");
  const pathInput = screen.getByLabelText("EML folder or .zip archive");
  await user.clear(labelInput);
  await user.type(labelInput, label);
  await user.clear(pathInput);
  await user.type(pathInput, emlPath);
}

async function advanceToEmlPreview(
  user: ReturnType<typeof userEvent.setup>,
  api: SourceApi,
) {
  await openEmlForm(user, api);
  await fillEmlForm(user);
  await user.click(screen.getByRole("button", { name: "Inspect EML files" }));
  await screen.findByRole("heading", { name: "Confirm EML files" });
}

async function openEmlImportAgain(
  user: ReturnType<typeof userEvent.setup>,
  sourceId = "src_eml_0001",
) {
  const card = await screen.findByTestId(`source-${sourceId}`);
  await user.click(within(card).getByRole("button", { name: "Import again" }));
  await screen.findByRole("heading", { name: "Import again" });
}

beforeEach(() => {
  vi.clearAllMocks();
});

describe("EML files Source Type", () => {
  it("enables the EML files catalog tile with instructions for folder or zip exports", async () => {
    const user = userEvent.setup();
    const api = makeApi();
    render(<MailSources api={api} picker={makePicker()} />);
    await user.click(await screen.findByRole("button", { name: "Add source" }));

    expect(await screen.findByRole("heading", { name: "Add a source" })).toBeInTheDocument();
    const card = screen.getByTestId("provider-eml_files");
    expect(card).toHaveTextContent("EML files");
    expect(card).toHaveTextContent(/Folder \(scanned recursively for \.eml files\) or \.zip/i);
    expect(card).not.toHaveTextContent(/coming later/i);
    expect(screen.queryByTestId("provider-coming-eml_files")).toBeNull();
    expect(screen.getByRole("button", { name: "Add EML files source" })).toBeEnabled();

    await user.click(screen.getByRole("button", { name: "Add EML files source" }));
    expect(
      await screen.findByRole("heading", { name: "Add EML files source" }),
    ).toBeInTheDocument();
    const instructions = screen
      .getByRole("heading", { name: "Export EML files as a folder or .zip archive" })
      .closest("section");
    expect(instructions).not.toBeNull();
    expect(instructions).toHaveTextContent(/Windows Mail\/People/i);
    expect(instructions).toHaveTextContent(/recursively/i);
    expect(instructions).toHaveTextContent(/\.zip/i);
    expect(instructions).toHaveTextContent(/original files are not modified/i);
    expect(screen.getByLabelText("Source name")).toBeInTheDocument();
    expect(screen.getByLabelText("EML folder or .zip archive")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Choose folder" })).toBeEnabled();
    expect(screen.getByRole("button", { name: "Choose .zip file" })).toBeEnabled();
  });

  it("supports folder and zip pickers plus editable path fallback without logging paths", async () => {
    const user = userEvent.setup();
    const pickedFolder = "D:\\Exports\\Sent EML Folder";
    const pickedZip = "D:\\Exports\\Sent EML.zip";
    const manualPath = "E:\\Manual\\EML Collection";
    const pickPicker = makePicker({
      pickFolder: vi.fn().mockResolvedValue(pickedFolder),
      pickFile: vi.fn().mockResolvedValue(pickedZip),
    });
    const api = makeApi({
      previewSource: vi.fn().mockResolvedValue({ kind: "ready", preview: filePreview }),
    });
    await openEmlForm(user, api, pickPicker);
    const pathInput = screen.getByLabelText("EML folder or .zip archive");
    expect(pathInput).toHaveValue("");

    await user.click(screen.getByRole("button", { name: "Choose folder" }));
    await waitFor(() => expect(pathInput).toHaveValue(pickedFolder));
    expect(pickPicker.pickFolder).toHaveBeenCalledWith({ title: "Choose EML files folder" });
    expect(pickPicker.pickFile).not.toHaveBeenCalled();

    await user.click(screen.getByRole("button", { name: "Choose .zip file" }));
    await waitFor(() => expect(pathInput).toHaveValue(pickedZip));
    expect(pickPicker.pickFile).toHaveBeenCalledWith(
      expect.objectContaining({
        title: "Choose EML .zip archive",
        filters: expect.arrayContaining([expect.objectContaining({ extensions: ["zip"] })]),
      }),
    );

    await user.type(screen.getByLabelText("Source name"), "EML Export");
    await user.click(screen.getByRole("button", { name: "Inspect EML files" }));
    await waitFor(() =>
      expect(api.previewSource).toHaveBeenCalledWith("eml_files", { emlPath: pickedZip }),
    );
    await screen.findByRole("heading", { name: "Confirm EML files" });

    await user.click(screen.getByRole("button", { name: "Back" }));
    await screen.findByRole("heading", { name: "Add EML files source" });
    const editableInput = screen.getByLabelText("EML folder or .zip archive");
    await user.clear(editableInput);
    await user.type(editableInput, manualPath);
    expect(editableInput).toHaveValue(manualPath);
    await user.click(screen.getByRole("button", { name: "Inspect EML files" }));
    await waitFor(() =>
      expect(api.previewSource).toHaveBeenLastCalledWith("eml_files", { emlPath: manualPath }),
    );
    await screen.findByRole("heading", { name: "Confirm EML files" });
    expect(pickPicker.pickFolder).toHaveBeenCalledTimes(1);
    expect(pickPicker.pickFile).toHaveBeenCalledTimes(1);
  });

  it("keeps the EML path unchanged when a picker is cancelled", async () => {
    const user = userEvent.setup();
    const picker = makePicker();
    const api = makeApi();
    await openEmlForm(user, api, picker);
    const pathInput = screen.getByLabelText("EML folder or .zip archive");

    await user.click(screen.getByRole("button", { name: "Choose folder" }));
    await waitFor(() => expect(picker.pickFolder).toHaveBeenCalledTimes(1));
    expect(pathInput).toHaveValue("");
    expect(screen.queryByTestId("source-error")).toBeNull();

    await user.type(pathInput, "C:\\Mail\\Keep EML");
    await user.click(screen.getByRole("button", { name: "Choose .zip file" }));
    await waitFor(() => expect(picker.pickFile).toHaveBeenCalledTimes(1));
    expect(pathInput).toHaveValue("C:\\Mail\\Keep EML");
    expect(screen.queryByTestId("source-error")).toBeNull();
  });

  it("previews total .eml and From-match counts, gates import on confirmation, and imports under src_eml_0001", async () => {
    const user = userEvent.setup();
    const api = makeApi({
      previewSource: vi.fn().mockResolvedValue({ kind: "ready", preview: filePreview }),
      addSource: vi.fn().mockResolvedValue(addedOutcome()),
      importSource: vi.fn().mockResolvedValue(importedOutcome()),
    });
    await advanceToEmlPreview(user, api);
    expect(api.previewSource).toHaveBeenCalledWith("eml_files", {
      emlPath: "C:\\Mail\\EML Export",
    });

    const summary = screen.getByTestId("preview-summary");
    expect(summary).toHaveTextContent("eml_source");
    expect(summary).toHaveTextContent("2 configured sending addresses");
    expect(summary).toHaveTextContent("7 .eml files");
    expect(summary).toHaveTextContent("4 messages match your addresses");
    const fileRow = screen.getByTestId("file-row-eml_source");
    expect(fileRow).toHaveTextContent("eml_source");
    expect(fileRow).toHaveTextContent("7 .eml files");
    expect(fileRow).toHaveTextContent("4 from your addresses");
    expect(fileRow).toHaveTextContent(/EML candidate/i);
    const fileCheckbox = screen.getByLabelText(/eml_source/);
    expect(fileCheckbox).toBeChecked();
    expect(screen.queryByText("Sent folder candidates")).toBeNull();

    const confirmButton = screen.getByRole("button", { name: "Confirm and import" });
    expect(confirmButton).toBeDisabled();
    expect(api.addSource).not.toHaveBeenCalled();
    expect(api.importSource).not.toHaveBeenCalled();

    const confirmation = screen.getByLabelText(
      "I confirm these messages are my Sent mail from my configured addresses.",
    );
    await user.click(confirmation);
    expect(confirmButton).toBeEnabled();
    await user.click(fileCheckbox);
    expect(confirmButton).toBeDisabled();
    await user.click(fileCheckbox);
    expect(confirmButton).toBeEnabled();

    await user.click(confirmButton);
    await waitFor(() => expect(api.addSource).toHaveBeenCalledWith("eml_files", "EML Export"));
    expect(api.importSource).toHaveBeenCalledWith(
      "src_eml_0001",
      { emlPath: "C:\\Mail\\EML Export" },
      ["eml_source"],
    );

    const result = await screen.findByTestId("import-result");
    expect(result).toHaveTextContent(/Import complete/i);
    expect(screen.getByTestId("result-imported")).toHaveTextContent("3");
    expect(screen.getByTestId("result-skipped")).toHaveTextContent("2");
    expect(screen.getByTestId("result-dropped")).toHaveTextContent("2");
    expect(result).toHaveTextContent("From address did not match your configured addresses");
    expect(result).toHaveTextContent("No plain, HTML, or attachment content");
    expect(result).toHaveTextContent("Message could not be read");
    expect(result).toHaveTextContent("src_eml_0001");
    expect(result).toHaveTextContent("data/private/eml/src_eml_0001/import_manifest.jsonl");
    expect(result).toHaveTextContent(/original EML files or archive were not modified/i);

    await user.click(screen.getByRole("button", { name: "Done" }));
    const list = await screen.findByTestId("source-list");
    expect(list).toHaveTextContent("EML Export");
    expect(list).toHaveTextContent("EML files");
    expect(list).toHaveTextContent("src_eml_0001");
    expect(list).toHaveTextContent("Imported");
    expect(list).toHaveTextContent("3 imported");
    expect(list).toHaveTextContent("2 skipped");
    expect(list).toHaveTextContent("2 dropped");
  });

  it("shows safe preview and import errors, keeps inputs, and retries", async () => {
    const user = userEvent.setup();
    const api = makeApi({
      previewSource: vi
        .fn()
        .mockResolvedValueOnce({
          kind: "error",
          code: "invalid_eml_archive",
          title: "EML archive could not be read",
          message: "The selected .zip file is not a valid archive or it is corrupt.",
          hint: "Choose a valid .zip archive of .eml files, or choose a folder instead.",
        })
        .mockResolvedValueOnce({ kind: "ready", preview: filePreview }),
      addSource: vi.fn().mockResolvedValue(addedOutcome()),
      importSource: vi
        .fn()
        .mockResolvedValueOnce({
          kind: "error",
          code: "adapter_failed",
          title: "EML import failed",
          message: "The EML Adapter could not complete. The original files were not modified.",
          hint: "Check the folder or .zip file and try again, or run Diagnostics.",
        })
        .mockResolvedValueOnce(importedOutcome()),
    });
    await openEmlForm(user, api);
    await fillEmlForm(user, "EML Export", "C:\\Mail\\broken.zip");
    await user.click(screen.getByRole("button", { name: "Inspect EML files" }));

    const previewAlert = await screen.findByTestId("source-error");
    expect(previewAlert).toHaveAttribute("data-error-code", "invalid_eml_archive");
    expect(previewAlert).toHaveTextContent("EML archive could not be read");
    expect(previewAlert).toHaveTextContent(
      "The selected .zip file is not a valid archive or it is corrupt.",
    );
    expect(previewAlert).toHaveTextContent(
      "Choose a valid .zip archive of .eml files, or choose a folder instead.",
    );
    expect(screen.getByRole("heading", { name: "Add EML files source" })).toBeInTheDocument();
    expect(screen.getByLabelText("Source name")).toHaveValue("EML Export");
    expect(screen.getByLabelText("EML folder or .zip archive")).toHaveValue(
      "C:\\Mail\\broken.zip",
    );

    await user.click(screen.getByRole("button", { name: "Inspect EML files" }));
    await screen.findByRole("heading", { name: "Confirm EML files" });
    await user.click(
      screen.getByLabelText(
        "I confirm these messages are my Sent mail from my configured addresses.",
      ),
    );
    await user.click(screen.getByRole("button", { name: "Confirm and import" }));

    const importAlert = await screen.findByTestId("source-error");
    expect(importAlert).toHaveAttribute("data-error-code", "adapter_failed");
    expect(importAlert).toHaveTextContent("EML import failed");
    expect(
      screen.getByRole("heading", { name: "Confirm EML files" }),
    ).toBeInTheDocument();
    expect(api.addSource).toHaveBeenCalledTimes(1);
    expect(api.importSource).toHaveBeenCalledTimes(1);

    await user.click(screen.getByRole("button", { name: "Confirm and import" }));
    expect(await screen.findByTestId("import-result")).toBeInTheDocument();
    expect(api.addSource).toHaveBeenCalledTimes(1);
    expect(api.importSource).toHaveBeenCalledTimes(2);
  });

  it("supports Import again with a fresh zip, preview/confirmation, and same source id", async () => {
    const user = userEvent.setup();
    const freshZip = "D:\\Fresh\\fresh-eml.zip";
    const picker = makePicker({ pickFile: vi.fn().mockResolvedValue(freshZip) });
    const reimportResult: SourceImportResult = {
      ...emlResult,
      imported: 2,
      skipped: 0,
      dropped: 0,
      skipReasons: {},
      dropReasons: {},
      folders: ["One", "Two"],
    };
    const updated = emlSource({
      label: "EML Export Refreshed",
      importCounts: { imported: 2, skipped: 0, dropped: 0 },
      lastImportedAt: "2026-12-16T12:00:00Z",
    });
    const api = makeApi({
      getSources: vi.fn().mockResolvedValue({
        providers,
        sources: [emlSource()],
        problem: null,
      }),
      previewSource: vi.fn().mockResolvedValue({ kind: "ready", preview: zipPreview }),
      reimportSource: vi.fn().mockResolvedValue(importedOutcome(updated, reimportResult)),
    });
    render(<MailSources api={api} picker={picker} />);
    await openEmlImportAgain(user);
    expect(screen.getByText("EML files")).toBeInTheDocument();
    expect(screen.getByLabelText("Source name")).toHaveValue("EML Export");
    const pathInput = screen.getByLabelText("EML folder or .zip archive");
    expect(pathInput).toHaveValue("");
    const reimportHeader = screen
      .getByRole("heading", { name: "Import again" })
      .closest("header");
    expect(reimportHeader).toHaveTextContent(/previous .*eml.*files stay in place/i);

    const labelInput = screen.getByLabelText("Source name");
    await user.clear(labelInput);
    await user.type(labelInput, "EML Export Refreshed");
    await user.click(screen.getByRole("button", { name: "Choose .zip file" }));
    await waitFor(() => expect(pathInput).toHaveValue(freshZip));
    await user.click(screen.getByRole("button", { name: "Inspect EML files" }));
    await waitFor(() =>
      expect(api.previewSource).toHaveBeenCalledWith("eml_files", { emlPath: freshZip }),
    );
    await screen.findByRole("heading", { name: "Confirm EML files" });
    const summary = screen.getByTestId("preview-summary");
    expect(summary).toHaveTextContent("fresh-eml.zip");
    expect(summary).toHaveTextContent("2 .eml files");
    expect(summary).toHaveTextContent("2 messages match your addresses");

    const confirmButton = screen.getByRole("button", { name: "Confirm and import" });
    expect(confirmButton).toBeDisabled();
    expect(api.reimportSource).not.toHaveBeenCalled();
    expect(api.addSource).not.toHaveBeenCalled();

    await user.click(
      screen.getByLabelText(
        "I confirm these messages are my Sent mail from my configured addresses.",
      ),
    );
    await user.click(confirmButton);
    await waitFor(() =>
      expect(api.reimportSource).toHaveBeenCalledWith(
        "src_eml_0001",
        "EML Export Refreshed",
        { emlPath: freshZip },
        ["fresh-eml.zip"],
      ),
    );
    expect(api.addSource).not.toHaveBeenCalled();
    expect(api.importSource).not.toHaveBeenCalled();

    const result = await screen.findByTestId("import-result");
    expect(screen.getByTestId("result-imported")).toHaveTextContent("2");
    expect(result).toHaveTextContent("src_eml_0001");
    expect(result).toHaveTextContent(/previous converted mail/i);

    await user.click(screen.getByRole("button", { name: "Done" }));
    const list = await screen.findByTestId("source-list");
    expect(within(list).getAllByRole("listitem")).toHaveLength(1);
    expect(list).toHaveTextContent("EML Export Refreshed");
    expect(list).toHaveTextContent("src_eml_0001");
    expect(list).toHaveTextContent("2 imported");
  });

  it("validates a missing fresh EML path before calling the backend", async () => {
    const user = userEvent.setup();
    const api = makeApi({
      getSources: vi.fn().mockResolvedValue({
        providers,
        sources: [emlSource()],
        problem: null,
      }),
    });
    render(<MailSources api={api} picker={makePicker()} />);
    await openEmlImportAgain(user);
    await user.click(screen.getByRole("button", { name: "Inspect EML files" }));
    expect(await screen.findByTestId("source-error")).toHaveTextContent(
      /Enter the path to your fresh EML folder or \.zip archive\./,
    );
    expect(api.previewSource).not.toHaveBeenCalled();
    expect(screen.getByLabelText("Source name")).toHaveValue("EML Export");
  });
});
