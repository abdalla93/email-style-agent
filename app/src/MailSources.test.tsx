import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { open } from "@tauri-apps/plugin-dialog";
import { beforeEach, describe, expect, it, vi } from "vitest";

import MailSources from "./MailSources";
import type { SourceApi } from "./sourceApi";
import type { SourcePicker } from "./sourcePicker";

vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));

const openMock = vi.mocked(open);
import type {
  AddSourceOutcome,
  PstImportOutcome,
  PstPreview,
  SourceProviderOption,
  SourceView,
  SourcesView,
} from "./types";

const providers: SourceProviderOption[] = [
  {
    id: "outlook_pst",
    label: "Outlook (classic desktop)",
    description: "Export Sent Items to a .pst file.",
    available: true,
    availabilityNote: null,
  },
  {
    id: "gmail_takeout",
    label: "Gmail / Google Workspace",
    description: "Google Takeout Sent mail (.mbox).",
    available: false,
    availabilityNote: "Coming later",
  },
  {
    id: "imap",
    label: "IMAP (read-only)",
    description: "Read-only IMAP Sent folder.",
    available: false,
    availabilityNote: "Coming later",
  },
  {
    id: "thunderbird",
    label: "Thunderbird",
    description: "Local Thunderbird Sent mbox file.",
    available: false,
    availabilityNote: "Coming later",
  },
];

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

const preview: PstPreview = {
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

const importResult = {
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
    previewPst: vi.fn(),
    importPst: vi.fn(),
    ...overrides,
  };
}

function addedOutcome(source: SourceView = importedSource()): AddSourceOutcome {
  return {
    kind: "added",
    source: { ...source, status: "registered", importCounts: null, lastImportedAt: null, emlDirectory: null, manifestPath: null },
    view: {
      providers,
      sources: [
        { ...source, status: "registered", importCounts: null, lastImportedAt: null, emlDirectory: null, manifestPath: null },
      ],
      problem: null,
    },
  };
}

function importedOutcome(source: SourceView = importedSource()): PstImportOutcome {
  return {
    kind: "imported",
    result: importResult,
    view: { providers, sources: [source], problem: null },
  };
}

async function openOutlookForm(
  user: ReturnType<typeof userEvent.setup>,
  api: SourceApi,
  picker: SourcePicker = makePicker(),
) {
  render(<MailSources api={api} picker={picker} />);
  await user.click(await screen.findByRole("button", { name: "Add source" }));
  await user.click(await screen.findByRole("button", { name: "Add Outlook source" }));
  await screen.findByRole("heading", { name: "Add Outlook source" });
}

beforeEach(() => {
  openMock.mockReset();
});

async function fillOutlookForm(
  user: ReturnType<typeof userEvent.setup>,
  label = "Work Outlook",
  pstPath = "C:\\Mail\\synthetic_sent.pst",
) {
  const labelInput = screen.getByLabelText("Source name");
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

describe("Mail sources panel", () => {
  it("shows the empty state and lists added sources with type, id, status, and counts", async () => {
    const api = makeApi({ getSources: vi.fn().mockResolvedValue(emptyView) });
    const { unmount } = render(<MailSources api={api} picker={makePicker()} />);
    expect(await screen.findByTestId("sources-empty")).toHaveTextContent(
      /No mail sources yet/i,
    );
    expect(screen.getByRole("button", { name: "Add source" })).toBeEnabled();
    unmount();

    const withSources = makeApi({
      getSources: vi.fn().mockResolvedValue({
        providers,
        sources: [
          importedSource(),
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
    render(<MailSources api={withSources} picker={makePicker()} />);
    const list = await screen.findByTestId("source-list");
    expect(list).toHaveTextContent("Work Outlook");
    expect(list).toHaveTextContent("Outlook (classic desktop)");
    expect(list).toHaveTextContent("src_outlook_0001");
    expect(list).toHaveTextContent("Imported");
    expect(list).toHaveTextContent("3 imported");
    expect(list).toHaveTextContent("1 skipped");
    expect(list).toHaveTextContent("0 dropped");
    expect(list).toHaveTextContent("data/private/eml/src_outlook_0001");
    expect(list).toHaveTextContent("Personal Outlook");
    expect(list).toHaveTextContent("src_outlook_0002");
    expect(list).toHaveTextContent("Not imported");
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
  it("offers Outlook as enabled and Gmail, IMAP, and Thunderbird as coming later", async () => {
    const user = userEvent.setup();
    const api = makeApi();
    render(<MailSources api={api} picker={makePicker()} />);
    await user.click(await screen.findByRole("button", { name: "Add source" }));

    expect(await screen.findByRole("heading", { name: "Add a source" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Add Outlook source" })).toBeEnabled();
    for (const [id, label] of [
      ["gmail_takeout", "Gmail / Google Workspace"],
      ["imap", "IMAP (read-only)"],
      ["thunderbird", "Thunderbird"],
    ]) {
      const card = screen.getByTestId(`provider-${id}`);
      expect(card).toHaveTextContent(label);
      expect(card).toHaveTextContent(/coming later/i);
      expect(screen.getByTestId(`provider-coming-${id}`)).toBeDisabled();
    }

    await user.click(screen.getByRole("button", { name: "Add Outlook source" }));
    expect(
      await screen.findByRole("heading", { name: "Add Outlook source" }),
    ).toBeInTheDocument();
    expect(screen.getByText(/Export to a file/i)).toBeInTheDocument();
    expect(screen.getByText(/original .pst file is not modified/i)).toBeInTheDocument();
    expect(screen.getByLabelText("Source name")).toBeInTheDocument();
    expect(screen.getByLabelText("Exported PST file")).toBeInTheDocument();
  });

  it("shows folder candidates with counts and requires explicit confirmation", async () => {
    const user = userEvent.setup();
    const api = makeApi({
      previewPst: vi.fn().mockResolvedValue({ kind: "ready", preview }),
    });
    await openOutlookForm(user, api);
    await fillOutlookForm(user, "Work Outlook", "C:\\Mail\\synthetic_sent.pst");
    await user.click(screen.getByRole("button", { name: "Inspect PST" }));

    expect(api.previewPst).toHaveBeenCalledWith("C:\\Mail\\synthetic_sent.pst");
    expect(
      await screen.findByRole("heading", { name: "Confirm Sent mail folders" }),
    ).toBeInTheDocument();
    const summary = screen.getByTestId("preview-summary");
    expect(summary).toHaveTextContent("synthetic_sent.pst");
    expect(summary).toHaveTextContent("2 configured sending addresses");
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
      previewPst: vi.fn().mockResolvedValue({ kind: "ready", preview }),
      addSource: vi.fn().mockResolvedValue(addedOutcome()),
      importPst: vi.fn().mockResolvedValue(importedOutcome()),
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
    expect(api.importPst).toHaveBeenCalledWith(
      "src_outlook_0001",
      "C:\\Mail\\synthetic_sent.pst",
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
    expect(result).toHaveTextContent("src_outlook_0001");
    expect(result).toHaveTextContent(
      "data/private/eml/src_outlook_0001/import_manifest.jsonl",
    );
    expect(result).toHaveTextContent(/original .pst file was not modified/i);

    await user.click(screen.getByRole("button", { name: "Done" }));
    const list = await screen.findByTestId("source-list");
    expect(list).toHaveTextContent("Work Outlook");
    expect(list).toHaveTextContent("src_outlook_0001");
    expect(list).toHaveTextContent("Imported");
    expect(list).toHaveTextContent("3 imported");
    expect(list).toHaveTextContent("1 skipped");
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
        previewPst: vi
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
        screen.getByRole("heading", { name: "Add Outlook source" }),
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
      previewPst: vi.fn().mockResolvedValue({ kind: "ready", preview }),
      addSource: vi
        .fn()
        .mockResolvedValueOnce({ kind: "failed", message: "Could not save data/safe/sources.json: denied" })
        .mockResolvedValue(addedOutcome()),
      importPst: vi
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
      "Enter a name for this source.",
    );
    expect(api.previewPst).not.toHaveBeenCalled();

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
    expect(api.importPst).not.toHaveBeenCalled();
    expect(
      screen.getByRole("heading", { name: "Confirm Sent mail folders" }),
    ).toBeInTheDocument();

    // Retry registers the source and hits an import error.
    await user.click(screen.getByRole("button", { name: "Confirm and import" }));
    await waitFor(() => expect(api.importPst).toHaveBeenCalledTimes(1));
    const importAlert = await screen.findByTestId("source-error");
    expect(importAlert).toHaveAttribute("data-error-code", "adapter_failed");
    expect(importAlert).toHaveTextContent("PST conversion failed");
    expect(importAlert).toHaveTextContent("Check the PST file and try again.");

    // Second import retry reuses the already-registered source (no duplicate addSource).
    await user.click(screen.getByRole("button", { name: "Confirm and import" }));
    expect(await screen.findByTestId("import-result")).toBeInTheDocument();
    expect(api.addSource).toHaveBeenCalledTimes(2);
    expect(api.importPst).toHaveBeenCalledTimes(2);
    expect(api.addSource).toHaveBeenLastCalledWith("outlook_pst", "Work Outlook");
  });

  it("shows an invalid label error from addSource and supports back navigation", async () => {
    const user = userEvent.setup();
    const api = makeApi({
      previewPst: vi.fn().mockResolvedValue({ kind: "ready", preview }),
      addSource: vi
        .fn()
        .mockResolvedValueOnce({
          kind: "invalid",
          field: "label",
          message: "Enter a name for this source.",
        }),
      importPst: vi.fn(),
    });
    await advanceToFolders(user, api);
    await user.click(
      screen.getByLabelText(
        "I confirm these messages are my Sent mail from my configured addresses.",
      ),
    );
    await user.click(screen.getByRole("button", { name: "Confirm and import" }));
    expect(await screen.findByTestId("source-error")).toHaveTextContent(
      "Enter a name for this source.",
    );
    expect(api.importPst).not.toHaveBeenCalled();

    await user.click(screen.getByRole("button", { name: "Back" }));
    expect(
      await screen.findByRole("heading", { name: "Add Outlook source" }),
    ).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Back" }));
    expect(await screen.findByRole("heading", { name: "Add a source" })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Back to sources" }));
    expect(await screen.findByTestId("sources-empty")).toBeInTheDocument();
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
      previewPst: vi.fn().mockResolvedValue({ kind: "ready", preview }),
    });
    await openOutlookForm(user, api, picker);
    await user.type(screen.getByLabelText("Source name"), "Work Outlook");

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
    await waitFor(() => expect(api.previewPst).toHaveBeenCalledWith(pickedPath));
    await screen.findByRole("heading", { name: "Confirm Sent mail folders" });

    await user.click(screen.getByRole("button", { name: "Back" }));
    await screen.findByRole("heading", { name: "Add Outlook source" });
    const editableInput = screen.getByLabelText("Exported PST file");
    await user.clear(editableInput);
    await user.type(editableInput, "E:\\Manual\\Edited.pst");
    expect(editableInput).toHaveValue("E:\\Manual\\Edited.pst");
    await user.click(screen.getByRole("button", { name: "Inspect PST" }));
    await waitFor(() =>
      expect(api.previewPst).toHaveBeenLastCalledWith("E:\\Manual\\Edited.pst"),
    );
  });

  it("leaves the path input unchanged when the picker is cancelled", async () => {
    const user = userEvent.setup();
    const pickFile = vi.fn().mockResolvedValue(null);
    const picker = makePicker({ pickFile });
    const api = makeApi({
      previewPst: vi.fn().mockResolvedValue({ kind: "ready", preview }),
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
      previewPst: vi.fn().mockResolvedValue({ kind: "ready", preview }),
      addSource: vi.fn().mockResolvedValue(addedOutcome()),
      importPst: vi.fn().mockResolvedValue(importedOutcome()),
    });
    await openOutlookForm(user, api, picker);
    await fillOutlookForm(user, "Manual Outlook", "C:\\Manual\\manual.pst");
    await user.click(screen.getByRole("button", { name: "Inspect PST" }));
    await waitFor(() =>
      expect(api.previewPst).toHaveBeenCalledWith("C:\\Manual\\manual.pst"),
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
    expect(api.importPst).toHaveBeenCalledWith(
      "src_outlook_0001",
      "C:\\Manual\\manual.pst",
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
      previewPst: vi.fn().mockResolvedValue({ kind: "ready", preview }),
    });
    await openOutlookForm(user, api, picker);
    const spies = (["log", "info", "warn", "error", "debug"] as const).map((method) =>
      vi.spyOn(console, method).mockImplementation(() => {}),
    );
    try {
      await user.type(screen.getByLabelText("Source name"), "Work Outlook");
      await user.click(screen.getByRole("button", { name: "Choose file" }));
      const pathInput = screen.getByLabelText("Exported PST file");
      await waitFor(() => expect(pathInput).toHaveValue(pickedPath));
      await user.click(screen.getByRole("button", { name: "Inspect PST" }));
      await screen.findByRole("heading", { name: "Confirm Sent mail folders" });
      await user.click(screen.getByRole("button", { name: "Back" }));
      await screen.findByRole("heading", { name: "Add Outlook source" });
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
