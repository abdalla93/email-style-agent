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
  ThunderbirdDiscovery,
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
    description:
      "Import local Sent mail from a Thunderbird profile folder or plain mbox file. Close Thunderbird before importing; the profile is never modified and password stores are not read.",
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

const PROFILE_PATH =
  "C:\\Users\\you\\AppData\\Roaming\\Thunderbird\\Profiles\\abcdef.default-release";
const SENT_ENTRY = "Mail/Local Folders/Sent";
const SENT_ITEMS_ENTRY = "ImapMail/imap.example.com/Sent Items";

const defaultDiscovery: ThunderbirdDiscovery = {
  profiles: [
    {
      name: "default-release",
      profilePath: PROFILE_PATH,
      isDefault: true,
    },
    {
      name: "work",
      profilePath: "D:\\Thunderbird\\Profiles\\work",
      isDefault: false,
    },
  ],
  problem: null,
};

const thunderbirdPreview: SourcePreview = {
  pstFileName: "abcdef.default-release",
  configuredAddressCount: 2,
  totalMessageCount: 5,
  fromMatchMessageCount: 3,
  candidateFolderCount: 2,
  candidateMessageCount: 3,
  folders: [
    {
      folder: SENT_ENTRY,
      totalMessages: 3,
      fromMatchMessages: 2,
      candidateMessages: 2,
      candidate: true,
    },
    {
      folder: SENT_ITEMS_ENTRY,
      totalMessages: 2,
      fromMatchMessages: 1,
      candidateMessages: 1,
      candidate: true,
    },
  ],
  files: [],
};

const thunderbirdImportResult: SourceImportResult = {
  sourceId: "src_thunderbird_0001",
  imported: 3,
  skipped: 2,
  dropped: 2,
  skipReasons: { from_mismatch: 2 },
  dropReasons: { message_unreadable: 1, no_body: 1 },
  folders: [SENT_ENTRY, SENT_ITEMS_ENTRY],
  emlDirectory: "data/private/eml/src_thunderbird_0001",
  manifestPath: "data/private/eml/src_thunderbird_0001/import_manifest.jsonl",
};

function thunderbirdSource(overrides: Partial<SourceView> = {}): SourceView {
  return {
    sourceId: "src_thunderbird_0001",
    type: "thunderbird",
    typeLabel: "Thunderbird",
    label: "Work Thunderbird",
    createdAt: "2026-12-16T10:00:00Z",
    status: "imported",
    importCounts: { imported: 3, skipped: 2, dropped: 2 },
    lastImportedAt: "2026-12-16T10:10:00Z",
    emlDirectory: "data/private/eml/src_thunderbird_0001",
    manifestPath: "data/private/eml/src_thunderbird_0001/import_manifest.jsonl",
    ...overrides,
  };
}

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
    discoverThunderbirdProfiles: vi.fn().mockResolvedValue(defaultDiscovery),
    addSource: vi.fn(),
    previewSource: vi.fn(),
    importSource: vi.fn(),
    reimportSource: vi.fn(),
    getSourceCredentialsStatus: vi.fn(),
    forgetSourceCredentials: vi.fn(),
    ...overrides,
  };
}

function addedOutcome(source: SourceView = thunderbirdSource()): AddSourceOutcome {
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
  source: SourceView = thunderbirdSource(),
  result: SourceImportResult = thunderbirdImportResult,
): SourceImportOutcome {
  return {
    kind: "imported",
    result,
    view: { providers, sources: [source], problem: null },
  };
}

async function openThunderbirdForm(
  user: ReturnType<typeof userEvent.setup>,
  api: SourceApi,
  picker: SourcePicker = makePicker(),
) {
  render(<MailSources api={api} picker={picker} />);
  await user.click(await screen.findByRole("button", { name: "Add source" }));
  await user.click(await screen.findByRole("button", { name: "Add Thunderbird source" }));
  await screen.findByRole("heading", { name: "Add Thunderbird source" });
}

async function fillThunderbirdForm(
  user: ReturnType<typeof userEvent.setup>,
  label = "Work Thunderbird",
  path = PROFILE_PATH,
) {
  await user.type(screen.getByLabelText("Source name"), label);
  await user.type(
    screen.getByLabelText("Thunderbird profile folder, mail folder, or mbox file"),
    path,
  );
}

beforeEach(() => {
  vi.clearAllMocks();
});

describe("Thunderbird Source Type", () => {
  it("enables the catalog tile with instructions, discovery, and picker/path selection", async () => {
    const user = userEvent.setup();
    const pickFolder = vi.fn().mockResolvedValue("E:\\Thunderbird\\OtherProfile");
    const pickFile = vi.fn().mockResolvedValue("E:\\Mail\\Sent");
    const picker = makePicker({ pickFolder, pickFile });
    const api = makeApi({
      previewSource: vi.fn().mockResolvedValue({ kind: "ready", preview: thunderbirdPreview }),
    });
    render(<MailSources api={api} picker={picker} />);
    await user.click(await screen.findByRole("button", { name: "Add source" }));

    const card = await screen.findByTestId("provider-thunderbird");
    expect(card).toHaveTextContent("Thunderbird");
    expect(card).not.toHaveTextContent(/coming later/i);
    expect(screen.queryByTestId("provider-coming-thunderbird")).toBeNull();
    const tileButton = screen.getByRole("button", { name: "Add Thunderbird source" });
    expect(tileButton).toBeEnabled();
    await user.click(tileButton);

    expect(
      await screen.findByRole("heading", { name: "Add Thunderbird source" }),
    ).toBeInTheDocument();
    const instructions = screen
      .getByRole("heading", { name: "Prepare Thunderbird Sent mail" })
      .closest("section");
    expect(instructions).not.toBeNull();
    expect(instructions).toHaveTextContent(/Close Thunderbird/);
    expect(instructions).toHaveTextContent(/default local Thunderbird profile locations/);
    expect(instructions).toHaveTextContent(/Profiles\.ini/);
    expect(instructions).toHaveTextContent(/Sent and Sent Items/);
    expect(instructions).toHaveTextContent(/plain local mbox files/);
    expect(instructions).toHaveTextContent(/password stores are not opened or decrypted/);
    expect(
      screen
        .getByRole("heading", { name: "Add Thunderbird source" })
        .closest("header"),
    ).toHaveTextContent(/never changes your Thunderbird profile/i);

    // Injectable discovery shows detected profiles and fills the path on demand.
    expect(api.discoverThunderbirdProfiles).toHaveBeenCalledTimes(1);
    const discoveryCard = await screen.findByTestId("thunderbird-discovery");
    await waitFor(() =>
      expect(within(discoveryCard).getByTestId("thunderbird-profile-0")).toHaveTextContent(
        PROFILE_PATH,
      ),
    );
    const firstProfile = within(discoveryCard).getByTestId("thunderbird-profile-0");
    expect(firstProfile).toHaveTextContent("default-release");
    expect(firstProfile).toHaveTextContent("Default profile");
    expect(within(discoveryCard).getByTestId("thunderbird-profile-1")).toHaveTextContent(
      "work",
    );
    expect(within(discoveryCard).getByTestId("thunderbird-profile-1")).not.toHaveTextContent(
      "Default profile",
    );

    const pathInput = screen.getByLabelText(
      "Thunderbird profile folder, mail folder, or mbox file",
    );
    expect(pathInput).toHaveValue("");
    await user.click(within(firstProfile).getByRole("button", { name: "Use this profile" }));
    expect(pathInput).toHaveValue(PROFILE_PATH);

    // Browse to another profile folder and to an mbox file via the pickers.
    await user.click(screen.getByRole("button", { name: "Choose profile or folder" }));
    await waitFor(() => expect(pathInput).toHaveValue("E:\\Thunderbird\\OtherProfile"));
    expect(pickFolder).toHaveBeenCalledWith(
      expect.objectContaining({ title: "Choose Thunderbird profile or mail folder" }),
    );
    await user.click(screen.getByRole("button", { name: "Choose mbox file" }));
    await waitFor(() => expect(pathInput).toHaveValue("E:\\Mail\\Sent"));
    expect(pickFile).toHaveBeenCalledWith(
      expect.objectContaining({ title: "Choose Thunderbird mbox file" }),
    );

    // Editable path fallback still drives preview.
    await user.clear(pathInput);
    await user.type(pathInput, "F:\\Manual\\Sent Items");
    await user.type(screen.getByLabelText("Source name"), "Work Thunderbird");
    await user.click(screen.getByRole("button", { name: "Inspect Thunderbird mail" }));
    await waitFor(() =>
      expect(api.previewSource).toHaveBeenCalledWith("thunderbird", {
        thunderbirdPath: "F:\\Manual\\Sent Items",
      }),
    );
    await screen.findByRole("heading", { name: "Confirm Sent mbox files" });
  });

  it("shows empty, problem, and failed discovery states safely while keeping path fallback", async () => {
    const user = userEvent.setup();
    const emptyApi = makeApi({
      discoverThunderbirdProfiles: vi.fn().mockResolvedValue({
        profiles: [],
        problem: null,
      }),
    });
    const { unmount } = render(<MailSources api={emptyApi} picker={makePicker()} />);
    await user.click(await screen.findByRole("button", { name: "Add source" }));
    await user.click(await screen.findByRole("button", { name: "Add Thunderbird source" }));
    expect(await screen.findByTestId("thunderbird-no-profiles")).toHaveTextContent(
      /No default Thunderbird profiles were found/i,
    );
    expect(
      screen.getByLabelText("Thunderbird profile folder, mail folder, or mbox file"),
    ).toBeEnabled();
    unmount();

    const problemApi = makeApi({
      discoverThunderbirdProfiles: vi.fn().mockResolvedValue({
        profiles: [],
        problem: "Some Thunderbird profile folders listed in profiles.ini were not found.",
      }),
    });
    const second = render(<MailSources api={problemApi} picker={makePicker()} />);
    await user.click(await screen.findByRole("button", { name: "Add source" }));
    await user.click(await screen.findByRole("button", { name: "Add Thunderbird source" }));
    expect(await screen.findByTestId("thunderbird-discovery-problem")).toHaveTextContent(
      "Some Thunderbird profile folders listed in profiles.ini were not found.",
    );
    second.unmount();

    const failingApi = makeApi({
      discoverThunderbirdProfiles: vi.fn().mockRejectedValue(new Error("backend unavailable")),
    });
    render(<MailSources api={failingApi} picker={makePicker()} />);
    await user.click(await screen.findByRole("button", { name: "Add source" }));
    await user.click(await screen.findByRole("button", { name: "Add Thunderbird source" }));
    expect(await screen.findByTestId("thunderbird-discovery-error")).toHaveTextContent(
      "Default Thunderbird profiles could not be checked. Browse to a profile folder or mbox below, or type its path.",
    );
  });

  it("validates missing input and shows picker errors without losing editable paths", async () => {
    const user = userEvent.setup();
    const pickFile = vi.fn().mockRejectedValue(new Error("dialog unavailable"));
    const picker = makePicker({ pickFile });
    const api = makeApi();
    await openThunderbirdForm(user, api, picker);
    await user.type(screen.getByLabelText("Source name"), "Work Thunderbird");

    await user.click(screen.getByRole("button", { name: "Inspect Thunderbird mail" }));
    expect(await screen.findByTestId("source-error")).toHaveTextContent(
      "Enter or choose a Thunderbird profile folder, mail folder, or mbox file.",
    );
    expect(api.previewSource).not.toHaveBeenCalled();
    expect(api.addSource).not.toHaveBeenCalled();

    await user.click(screen.getByRole("button", { name: "Choose mbox file" }));
    expect(await screen.findByTestId("source-error")).toHaveTextContent(
      "The file picker could not be opened. Enter the path manually.",
    );
    expect(
      screen.getByLabelText("Thunderbird profile folder, mail folder, or mbox file"),
    ).toHaveValue("");

    const pathInput = screen.getByLabelText(
      "Thunderbird profile folder, mail folder, or mbox file",
    );
    fireEvent.change(pathInput, { target: { value: "  D:\\Manual\\Sent  " } });
    await user.click(screen.getByRole("button", { name: "Inspect Thunderbird mail" }));
    await waitFor(() =>
      expect(api.previewSource).toHaveBeenCalledWith("thunderbird", {
        thunderbirdPath: "D:\\Manual\\Sent",
      }),
    );
  });

  it("previews Sent mbox candidates with counts, gates on confirmation, imports, and shows reasons", async () => {
    const user = userEvent.setup();
    const api = makeApi({
      previewSource: vi.fn().mockResolvedValue({ kind: "ready", preview: thunderbirdPreview }),
      addSource: vi.fn().mockResolvedValue(addedOutcome()),
      importSource: vi.fn().mockResolvedValue(importedOutcome()),
    });
    await openThunderbirdForm(user, api);
    await fillThunderbirdForm(user);
    await user.click(screen.getByRole("button", { name: "Inspect Thunderbird mail" }));
    await screen.findByRole("heading", { name: "Confirm Sent mbox files" });
    expect(api.previewSource).toHaveBeenCalledWith("thunderbird", {
      thunderbirdPath: PROFILE_PATH,
    });

    const summary = screen.getByTestId("preview-summary");
    expect(summary).toHaveTextContent("abcdef.default-release");
    expect(summary).toHaveTextContent("2 configured sending addresses");
    expect(summary).toHaveTextContent("5 total messages");
    expect(summary).toHaveTextContent("3 from your addresses");
    expect(summary).toHaveTextContent("2 candidate mbox files");
    expect(summary).toHaveTextContent("3 matching messages");
    expect(summary).not.toHaveTextContent(/Gmail Sent label/i);

    const sentRow = screen.getByTestId(`folder-row-${SENT_ENTRY}`);
    expect(sentRow).toHaveTextContent("Sent");
    expect(sentRow).toHaveTextContent("3 messages");
    expect(sentRow).toHaveTextContent("2 from your addresses");
    expect(sentRow).toHaveTextContent("Sent mbox candidate");
    const sentCheckbox = within(sentRow).getByRole("checkbox");
    expect(sentCheckbox).toBeChecked();
    const sentItemsCheckbox = within(
      screen.getByTestId(`folder-row-${SENT_ITEMS_ENTRY}`),
    ).getByRole("checkbox");
    expect(sentItemsCheckbox).toBeChecked();
    expect(screen.getByRole("heading", { name: "Sent mbox candidates" })).toBeInTheDocument();

    const confirmButton = screen.getByRole("button", { name: "Confirm and import" });
    expect(confirmButton).toBeDisabled();
    expect(api.addSource).not.toHaveBeenCalled();
    const confirmation = screen.getByLabelText(
      "I confirm these messages are my Sent mail from my configured addresses.",
    );
    await user.click(confirmation);
    expect(confirmButton).toBeEnabled();

    await user.click(sentItemsCheckbox);
    expect(confirmButton).toBeEnabled();
    await user.click(sentItemsCheckbox);
    await user.click(confirmButton);

    await waitFor(() =>
      expect(api.addSource).toHaveBeenCalledWith("thunderbird", "Work Thunderbird"),
    );
    expect(api.importSource).toHaveBeenCalledWith(
      "src_thunderbird_0001",
      { thunderbirdPath: PROFILE_PATH },
      [SENT_ENTRY, SENT_ITEMS_ENTRY],
    );

    const result = await screen.findByTestId("import-result");
    expect(result).toHaveTextContent("Import complete");
    expect(screen.getByTestId("result-imported")).toHaveTextContent("3");
    expect(screen.getByTestId("result-skipped")).toHaveTextContent("2");
    expect(screen.getByTestId("result-dropped")).toHaveTextContent("2");
    expect(result).toHaveTextContent(
      "From address did not match your configured addresses: 2",
    );
    expect(result).toHaveTextContent("Message could not be read: 1");
    expect(result).toHaveTextContent("No plain, HTML, or attachment content: 1");
    expect(result).toHaveTextContent("Mbox files");
    expect(result).toHaveTextContent("src_thunderbird_0001");
    expect(result).toHaveTextContent("data/private/eml/src_thunderbird_0001/import_manifest.jsonl");
    expect(result).toHaveTextContent("The original Thunderbird profile was not modified.");

    await user.click(screen.getByRole("button", { name: "Done" }));
    const list = await screen.findByTestId("source-list");
    expect(list).toHaveTextContent("Work Thunderbird");
    expect(list).toHaveTextContent("Thunderbird");
    expect(list).toHaveTextContent("src_thunderbird_0001");
    expect(list).toHaveTextContent("3 imported");
    expect(list).toHaveTextContent("2 skipped");
    expect(list).toHaveTextContent("2 dropped");
  });

  it.each([
    {
      code: "export_not_found" as const,
      title: "Thunderbird profile or mbox not found",
      message:
        "The selected Thunderbird profile folder, mail folder, or mbox file was not found. It may have been moved or renamed.",
      hint: "Close Thunderbird, then choose a Thunderbird profile folder, mail folder, or Sent mbox file, or type its path.",
    },
    {
      code: "no_sent_candidates" as const,
      title: "No Thunderbird Sent mail candidates found",
      message:
        "No messages in the Sent-named Thunderbird mbox files matched your configured sending addresses.",
      hint: "Close Thunderbird, check that the Sent mbox files contain mail from your configured addresses, then try again.",
    },
  ])(
    "shows safe $code preview errors and retries without losing the path",
    async (previewError) => {
      const user = userEvent.setup();
      const api = makeApi({
        previewSource: vi
          .fn()
          .mockResolvedValueOnce({ kind: "error", ...previewError })
          .mockResolvedValueOnce({ kind: "ready", preview: thunderbirdPreview }),
      });
      await openThunderbirdForm(user, api);
      await fillThunderbirdForm(user, "Work Thunderbird", "C:\\Broken\\profile");
      await user.click(screen.getByRole("button", { name: "Inspect Thunderbird mail" }));

      const alert = await screen.findByTestId("source-error");
      expect(alert).toHaveAttribute("data-error-code", previewError.code);
      expect(alert).toHaveTextContent(previewError.title);
      expect(alert).toHaveTextContent(previewError.message);
      expect(alert).toHaveTextContent(previewError.hint);
      expect(
        screen.getByRole("heading", { name: "Add Thunderbird source" }),
      ).toBeInTheDocument();
      expect(
        screen.getByLabelText("Thunderbird profile folder, mail folder, or mbox file"),
      ).toHaveValue("C:\\Broken\\profile");
      expect(api.addSource).not.toHaveBeenCalled();

      await user.click(screen.getByRole("button", { name: "Inspect Thunderbird mail" }));
      expect(
        await screen.findByRole("heading", { name: "Confirm Sent mbox files" }),
      ).toBeInTheDocument();
    },
  );

  it("shows import errors on confirmation and retries without duplicating the Source", async () => {
    const user = userEvent.setup();
    const api = makeApi({
      previewSource: vi.fn().mockResolvedValue({ kind: "ready", preview: thunderbirdPreview }),
      addSource: vi.fn().mockResolvedValue(addedOutcome()),
      importSource: vi
        .fn()
        .mockResolvedValueOnce({
          kind: "error",
          code: "invalid_export",
          title: "Thunderbird mail could not be read",
          message:
            "A selected Thunderbird profile or Sent mbox file could not be read. The original profile was not modified.",
          hint: "Close Thunderbird, check that the profile folder is readable, or choose a plain local Sent mbox file, then try again.",
        })
        .mockResolvedValueOnce(importedOutcome()),
    });
    await openThunderbirdForm(user, api);
    await fillThunderbirdForm(user);
    await user.click(screen.getByRole("button", { name: "Inspect Thunderbird mail" }));
    await screen.findByRole("heading", { name: "Confirm Sent mbox files" });
    await user.click(
      screen.getByLabelText(
        "I confirm these messages are my Sent mail from my configured addresses.",
      ),
    );
    await user.click(screen.getByRole("button", { name: "Confirm and import" }));

    const alert = await screen.findByTestId("source-error");
    expect(alert).toHaveAttribute("data-error-code", "invalid_export");
    expect(alert).toHaveTextContent("Thunderbird mail could not be read");
    expect(
      screen.getByRole("heading", { name: "Confirm Sent mbox files" }),
    ).toBeInTheDocument();
    expect(api.addSource).toHaveBeenCalledTimes(1);

    await user.click(screen.getByRole("button", { name: "Confirm and import" }));
    expect(await screen.findByTestId("import-result")).toBeInTheDocument();
    expect(api.addSource).toHaveBeenCalledTimes(1);
    expect(api.importSource).toHaveBeenCalledTimes(2);
  });

  it("imports again for a Thunderbird Source with fresh profile/mbox preview, confirmation, and same source id", async () => {
    const user = userEvent.setup();
    const freshPath = "D:\\Fresh\\abcdef.default-release";
    const pickFolder = vi.fn().mockResolvedValue(freshPath);
    const picker = makePicker({ pickFolder });
    const reimportResult: SourceImportResult = {
      ...thunderbirdImportResult,
      imported: 1,
      skipped: 1,
      dropped: 0,
      skipReasons: { from_mismatch: 1 },
      dropReasons: {},
      folders: [SENT_ENTRY],
    };
    const updated = thunderbirdSource({
      label: "Work Thunderbird Refreshed",
      importCounts: { imported: 1, skipped: 1, dropped: 0 },
      lastImportedAt: "2026-12-16T12:00:00Z",
    });
    const api = makeApi({
      getSources: vi.fn().mockResolvedValue({
        providers,
        sources: [thunderbirdSource()],
        problem: null,
      }),
      previewSource: vi.fn().mockResolvedValue({ kind: "ready", preview: thunderbirdPreview }),
      reimportSource: vi.fn().mockResolvedValue({
        kind: "imported",
        result: reimportResult,
        view: { providers, sources: [updated], problem: null },
      }),
    });
    render(<MailSources api={api} picker={picker} />);

    const card = await screen.findByTestId("source-src_thunderbird_0001");
    expect(within(card).getByRole("button", { name: "Import again" })).toBeEnabled();
    await user.click(within(card).getByRole("button", { name: "Import again" }));
    await screen.findByRole("heading", { name: "Import again" });
    expect(screen.getByText("Thunderbird")).toBeInTheDocument();
    expect(screen.getByText(/Existing source id/i)).toHaveTextContent("src_thunderbird_0001");
    expect(screen.getByLabelText("Source name")).toHaveValue("Work Thunderbird");
    const pathInput = screen.getByLabelText(
      "Thunderbird profile folder, mail folder, or mbox file",
    );
    expect(pathInput).toHaveValue("");
    expect(
      screen.getByRole("heading", { name: "Import again" }).closest("header"),
    ).toHaveTextContent(/previous \.eml files stay in place until the new import succeeds/i);
    expect(
      screen.getByRole("heading", { name: "Prepare Thunderbird Sent mail" }).closest("section"),
    ).toHaveTextContent(/Close Thunderbird/);
    expect(api.discoverThunderbirdProfiles).toHaveBeenCalledTimes(1);

    await user.click(screen.getByRole("button", { name: "Inspect Thunderbird mail" }));
    expect(await screen.findByTestId("source-error")).toHaveTextContent(
      "Enter or choose a fresh Thunderbird profile folder, mail folder, or mbox file.",
    );
    expect(api.previewSource).not.toHaveBeenCalled();
    expect(api.reimportSource).not.toHaveBeenCalled();
    expect(api.addSource).not.toHaveBeenCalled();

    await user.click(screen.getByRole("button", { name: "Choose profile or folder" }));
    await waitFor(() => expect(pathInput).toHaveValue(freshPath));
    const labelInput = screen.getByLabelText("Source name");
    await user.clear(labelInput);
    await user.type(labelInput, "Work Thunderbird Refreshed");
    await user.click(screen.getByRole("button", { name: "Inspect Thunderbird mail" }));
    await waitFor(() =>
      expect(api.previewSource).toHaveBeenCalledWith("thunderbird", {
        thunderbirdPath: freshPath,
      }),
    );
    await screen.findByRole("heading", { name: "Confirm Sent mbox files" });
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
        "src_thunderbird_0001",
        "Work Thunderbird Refreshed",
        { thunderbirdPath: freshPath },
        [SENT_ENTRY, SENT_ITEMS_ENTRY],
      ),
    );
    expect(api.addSource).not.toHaveBeenCalled();
    expect(api.importSource).not.toHaveBeenCalled();

    const result = await screen.findByTestId("import-result");
    expect(result).toHaveTextContent("src_thunderbird_0001");
    expect(screen.getByTestId("add-source")).toHaveTextContent(
      /Import again replaced the converted \.eml files/i,
    );
    expect(result).toHaveTextContent("1");
    expect(result).toHaveTextContent(
      "From address did not match your configured addresses: 1",
    );
    expect(result).toHaveTextContent(/previous converted mail was replaced only after/i);
    expect(result).toHaveTextContent("The original Thunderbird profile was not modified.");

    await user.click(screen.getByRole("button", { name: "Done" }));
    const list = await screen.findByTestId("source-list");
    expect(within(list).getAllByRole("listitem")).toHaveLength(1);
    expect(list).toHaveTextContent("Work Thunderbird Refreshed");
    expect(list).toHaveTextContent("src_thunderbird_0001");
    expect(list).toHaveTextContent("1 imported");
    expect(list).toHaveTextContent("1 skipped");
  });

  it("shows a safe zero-candidate error on Import again and keeps the existing Source", async () => {
    const user = userEvent.setup();
    const api = makeApi({
      getSources: vi.fn().mockResolvedValue({
        providers,
        sources: [thunderbirdSource()],
        problem: null,
      }),
      previewSource: vi.fn().mockResolvedValue({
        kind: "error",
        code: "no_sent_candidates",
        title: "No Thunderbird Sent mail candidates found",
        message:
          "No messages in the Sent-named Thunderbird mbox files matched your configured sending addresses.",
        hint: "Close Thunderbird, check that the Sent mbox files contain mail from your configured addresses, then try again.",
      }),
    });
    render(<MailSources api={api} picker={makePicker()} />);
    const card = await screen.findByTestId("source-src_thunderbird_0001");
    await user.click(within(card).getByRole("button", { name: "Import again" }));
    await screen.findByRole("heading", { name: "Import again" });
    await user.type(
      screen.getByLabelText("Thunderbird profile folder, mail folder, or mbox file"),
      "D:\\Fresh\\NoSent.default",
    );
    await user.click(screen.getByRole("button", { name: "Inspect Thunderbird mail" }));
    const alert = await screen.findByTestId("source-error");
    expect(alert).toHaveAttribute("data-error-code", "no_sent_candidates");
    expect(alert).toHaveTextContent("No Thunderbird Sent mail candidates found");
    expect(api.reimportSource).not.toHaveBeenCalled();
    expect(api.addSource).not.toHaveBeenCalled();

    await user.click(screen.getByRole("button", { name: "Back" }));
    const list = await screen.findByTestId("source-list");
    expect(list).toHaveTextContent("Work Thunderbird");
    expect(list).toHaveTextContent("src_thunderbird_0001");
  });
});
