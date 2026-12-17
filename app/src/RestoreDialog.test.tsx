import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import DraftScreen from "./DraftScreen";
import RestoreDialog from "./RestoreDialog";
import type { DraftApi } from "./draftApi";
import type { RestoreApi } from "./restoreApi";
import type {
  DraftOptionView,
  DraftOutcome,
  DraftSnapshot,
  DraftView,
  RestoreCopyOutcome,
  RestoreOptionView,
  RestorePlaceholderView,
  RestorePreviewOutcome,
  RestorePreviewView,
  RestoreSaveOutcome,
  RestoreSelectionView,
  RestoreSnapshot,
  RestoreSnapshotOutcome,
  RestoreFailure,
} from "./types";

const DRAFT_ID = "draft_restore_1";
const SIG = "Best,\n<ME>";

function placeholder(
  token: string,
  candidates: RestorePlaceholderView["candidates"],
): RestorePlaceholderView {
  const kind = token.includes("DATE")
    ? "date"
    : token.includes("AMOUNT")
      ? "amount"
      : "person";
  return {
    placeholder: token,
    kind,
    candidates,
    manualFill: candidates.length === 0,
  };
}

function makeRestoreOptionOne(): RestoreOptionView {
  return {
    index: 1,
    variationLabel: "Short casual note",
    subject: "Quote for <PERSON_1>",
    body: `Hi <PERSON_1>,\n\nKeep <PERSON_2> and [DATE_9] in mind.\n\n${SIG}`,
    placeholders: [
      placeholder("<PERSON_1>", [
        {
          value: "Zayd Alpha",
          kind: "person",
          count: 2,
          firstUsed: "2026-09-10T09:30:00+00:00",
          lastUsed: "2026-11-20T09:30:00+00:00",
          source: "facts",
          entryId: "ans_person_1",
          topic: "contacts",
          provenance:
            "Answer Bank contacts (ans_person_1) — used 2× with this recipient, last used 2026-11-20",
        },
      ]),
      placeholder("<PERSON_2>", []),
      placeholder("[DATE_9]", []),
      placeholder("<ME>", [
        {
          value: "Mira Hanna",
          kind: "person",
          count: 1,
          firstUsed: "",
          lastUsed: "",
          source: "own_name",
          entryId: null,
          topic: null,
          provenance: "Your own name from the Private Zone placeholder mapping",
        },
      ]),
    ],
  };
}

function makeRestoreOptionTwo(): RestoreOptionView {
  return {
    index: 2,
    variationLabel: "Standard formal note",
    subject: "Invoice follow-up",
    body: `Hi <PERSON_1>,\n\nThe amount is <AMOUNT_1>.\n\n${SIG}`,
    placeholders: [
      placeholder("<PERSON_1>", [
        {
          value: "Zayd Alpha",
          kind: "person",
          count: 2,
          firstUsed: "2026-09-10T09:30:00+00:00",
          lastUsed: "2026-11-20T09:30:00+00:00",
          source: "facts",
          entryId: "ans_person_1",
          topic: "contacts",
          provenance: "Answer Bank contacts (ans_person_1) — used 2× with this recipient",
        },
      ]),
      placeholder("<AMOUNT_1>", [
        {
          value: "4,501 EGP",
          kind: "amount",
          count: 2,
          firstUsed: "2026-09-10T09:30:00+00:00",
          lastUsed: "2026-11-20T09:30:00+00:00",
          source: "facts",
          entryId: "ans_amount_1",
          topic: "quotes_prices",
          provenance:
            "Answer Bank quotes_prices (ans_amount_1) — used 2× with this recipient, last used 2026-11-20",
        },
      ]),
      placeholder("<ME>", [
        {
          value: "Mira Hanna",
          kind: "person",
          count: 1,
          firstUsed: "",
          lastUsed: "",
          source: "own_name",
          entryId: null,
          topic: null,
          provenance: "Your own name from the Private Zone placeholder mapping",
        },
      ]),
    ],
  };
}

function makeRestoreSnapshot(overrides: Partial<RestoreSnapshot> = {}): RestoreSnapshot {
  return {
    draftId: DRAFT_ID,
    draftMode: "draft",
    recipientAlias: "rcpt_alpha",
    recipientCategory: "client",
    recipientLabel: "rcpt_alpha",
    options: [makeRestoreOptionOne(), makeRestoreOptionTwo()],
    paths: {
      restoredDir: "data/private/restored",
      facts: "data/private/facts.json",
      placeholderMap: "data/private/maps/placeholder_map.json",
    },
    notes: [
      "Placeholders marked Manual fill have no value previously used with this recipient.",
    ],
    problem: null,
    ...overrides,
  };
}

const TOKEN_PATTERN = /<[A-Z][A-Z0-9_]*(?:_\d+)?>|\[[A-Z][A-Z0-9_]*(?:_\d+)?\]/g;

function makePreview(
  snapshot: RestoreSnapshot,
  optionIndex: number,
  selections: RestoreSelectionView[],
): RestorePreviewView {
  const option = snapshot.options.find((item) => item.index === optionIndex);
  if (!option) {
    throw new Error(`missing option ${optionIndex}`);
  }
  const selected = new Map(selections.map((item) => [item.placeholder, item.value]));
  const replace = (text: string) =>
    text.replace(TOKEN_PATTERN, (token) => selected.get(token) ?? token);
  const subject = replace(option.subject);
  const body = replace(option.body);
  const remaining: string[] = [];
  for (const token of `${subject}\n${body}`.match(TOKEN_PATTERN) ?? []) {
    if (!remaining.includes(token)) {
      remaining.push(token);
    }
  }
  const manualTokens = option.placeholders
    .filter((item) => item.manualFill)
    .map((item) => item.placeholder);
  const manualFill = remaining.filter((token) => manualTokens.includes(token));
  const text = subject
    ? body
      ? `Subject: ${subject}\n\n${body}`
      : `Subject: ${subject}`
    : body;
  return {
    draftId: snapshot.draftId,
    optionIndex,
    subject,
    body,
    text,
    applied: selections,
    remainingPlaceholders: remaining,
    manualFill,
  };
}

function makeFailure(overrides: Partial<RestoreFailure> = {}): RestoreFailure {
  return {
    code: "draft_not_found",
    title: "Draft not found",
    message: "That Draft is not saved in drafts/ anymore.",
    hint: "Reload the Draft screen and open a saved Draft before restoring.",
    ...overrides,
  };
}

function makeRestoreApi(
  snapshot: RestoreSnapshot = makeRestoreSnapshot(),
  overrides: Partial<RestoreApi> = {},
): RestoreApi {
  const api: RestoreApi = {
    getSnapshot: vi.fn().mockResolvedValue({
      status: "snapshot",
      snapshot,
    } satisfies RestoreSnapshotOutcome),
    preview: vi
      .fn()
      .mockImplementation(
        (
          _draftId: string,
          optionIndex: number,
          selections: RestoreSelectionView[],
        ): Promise<RestorePreviewOutcome> =>
          Promise.resolve({
            status: "previewed",
            preview: makePreview(snapshot, optionIndex, selections),
          }),
      ),
    copy: vi
      .fn()
      .mockImplementation(
        (
          _draftId: string,
          optionIndex: number,
          selections: RestoreSelectionView[],
        ): Promise<RestoreCopyOutcome> =>
          Promise.resolve({
            status: "copied",
            preview: makePreview(snapshot, optionIndex, selections),
            clipboard: "Windows clipboard",
          }),
      ),
    save: vi
      .fn()
      .mockImplementation(
        (
          draftId: string,
          optionIndex: number,
          selections: RestoreSelectionView[],
        ): Promise<RestoreSaveOutcome> =>
          Promise.resolve({
            status: "saved",
            preview: makePreview(snapshot, optionIndex, selections),
            path: `data/private/restored/${draftId}_option_${optionIndex}.txt`,
            savedAt: "2026-12-15T12:00:00Z",
          }),
      ),
    ...overrides,
  };
  return api;
}

function makeDraftOption(index: number): DraftOptionView {
  return {
    index,
    variationId: `payment__en__v${index}`,
    variationLabel: index === 1 ? "Short casual note" : "Standard formal note",
    description: "Option description.",
    subject: index === 1 ? "Quote for <PERSON_1>" : "Invoice follow-up",
    body:
      index === 1
        ? `Hi <PERSON_1>,\n\nKeep <PERSON_2> and [DATE_9] in mind.\n\n${SIG}`
        : `Hi <PERSON_1>,\n\nThe amount is <AMOUNT_1>.\n\n${SIG}`,
    signature: SIG,
    isExtrapolation: false,
    placeholders: ["<PERSON_1>", "<PERSON_2>", "[DATE_9]", "<ME>"],
    checks: {
      voicePassed: true,
      voiceIssues: [],
      factPassed: true,
      factIssues: [],
      placeholders: ["<PERSON_1>", "<PERSON_2>", "[DATE_9]", "<ME>"],
      passed: true,
    },
  };
}

function makeDraft(): DraftView {
  return {
    schema: 1,
    id: DRAFT_ID,
    createdAt: "2026-12-15T12:00:00Z",
    mode: "draft",
    request: {
      type: "payment",
      language: "en",
      recipient: "rcpt_alpha",
      recipientCategory: "client",
      recipientAlias: "rcpt_alpha",
      context: "tell the client the quote for the project is <AMOUNT_1>.",
      contextSendAsTyped: false,
      contextRedacted: true,
      contextPlaceholders: ["<AMOUNT_1>"],
      rawContextInPrivateZone: true,
      privateRequestPath: `data/private/drafts/${DRAFT_ID}.json`,
    },
    acceptedSuggestions: [],
    options: [makeDraftOption(1), makeDraftOption(2), makeDraftOption(3)],
    checks: {
      voicePassed: true,
      factPassed: true,
      allPassed: true,
      fixRounds: 0,
      composerCalls: 1,
      unresolvedLine: null,
      voiceSummary: "Voice Check passed for all 3 Options.",
      factSummary: "Fact Check passed for all 3 Options.",
      factReplacements: [],
    },
    exemplarIds: [],
    retrieval: {
      status: "no_index",
      reason: "index_missing",
      lang: "en",
      type: "payment",
      recipientFilter: "rcpt_alpha",
      context: "",
      exemplars: [],
      exemplarIds: [],
    },
    variationPlan: [],
    type: "payment",
    requestedType: "payment",
    typeUnknown: false,
    proposedType: null,
    notes: [],
    paths: {
      draftsDir: "drafts",
      draftFile: `drafts/${DRAFT_ID}.json`,
      pending: "feedback/pending.json",
      privateRequest: `data/private/drafts/${DRAFT_ID}.json`,
    },
  };
}

function makeDraftSnapshot(draft: DraftView): DraftSnapshot {
  return {
    workspacePath: "D:\\EmailWorkspace",
    drafts: [draft],
    pendingDraftId: draft.id,
    types: [{ id: "payment", label: "Payment / invoice", languages: ["en"], thinLanguages: [] }],
    languages: ["en", "ar", "mixed"],
    recipientCategories: ["manager", "client", "vendor"],
    recipientAliases: [{ alias: "rcpt_alpha", category: "client" }],
    paths: {
      draftsDir: "drafts",
      pending: "feedback/pending.json",
      privateDraftsDir: "data/private/drafts",
    },
    problem: null,
  };
}

function makeDraftApi(draft: DraftView): DraftApi {
  return {
    getSnapshot: vi.fn().mockResolvedValue(makeDraftSnapshot(draft)),
    generate: vi.fn().mockResolvedValue({
      status: "generated",
      draft,
      snapshot: makeDraftSnapshot(draft),
    } satisfies DraftOutcome),
  };
}

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason?: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

beforeEach(() => {
  vi.clearAllMocks();
});

describe("RestoreDialog", () => {
  it("opens from a Draft only on request, lists same-alias candidates with provenance and manual-fill markers, and keeps real values out of the main Draft view", async () => {
    const draft = makeDraft();
    const draftApi = makeDraftApi(draft);
    const restoreApi = makeRestoreApi();
    const user = userEvent.setup();
    render(<DraftScreen api={draftApi} restoreApi={restoreApi} />);

    expect(await screen.findByTestId("draft-options")).toBeInTheDocument();
    // Main Draft view stays redacted; Restore is not loaded until opened.
    const mainDraft = screen.getByTestId("draft-detail");
    expect(mainDraft).toHaveTextContent("<PERSON_1>");
    expect(mainDraft).not.toHaveTextContent("Zayd Alpha");
    expect(mainDraft).not.toHaveTextContent("Mira Hanna");
    expect(restoreApi.getSnapshot).not.toHaveBeenCalled();

    await user.click(screen.getByTestId("restore-open-1"));
    const dialog = await screen.findByTestId("restore-dialog");
    expect(restoreApi.getSnapshot).toHaveBeenCalledWith(DRAFT_ID);
    expect(within(dialog).getByRole("heading", { name: "Show real details" })).toBeInTheDocument();
    expect(dialog).toHaveTextContent("Stays on this PC");
    expect(dialog).toHaveTextContent("Nothing here is sent to the AI");
    expect(dialog).not.toHaveTextContent("Stage ");
    expect(within(dialog).getByTestId("restore-summary")).toHaveTextContent(DRAFT_ID);
    expect(within(dialog).getByTestId("restore-recipient")).toHaveTextContent("rcpt_alpha");
    expect(within(dialog).getByTestId("restore-recipient")).toHaveTextContent("client");
    expect(within(dialog).getByTestId("restore-notes")).toHaveTextContent("Manual fill");

    const personAlpha = within(dialog).getByTestId("restore-placeholder-0");
    expect(personAlpha).toHaveAttribute("data-placeholder", "<PERSON_1>");
    expect(personAlpha).toHaveAttribute("data-manual-fill", "false");
    expect(within(personAlpha).getByTestId("restore-candidate-0-0")).toBeInTheDocument();
    expect(personAlpha).toHaveTextContent("Zayd Alpha");
    expect(within(personAlpha).getByTestId("restore-provenance-0-0")).toHaveTextContent(
      "Answer Bank contacts (ans_person_1)",
    );
    expect(within(personAlpha).getByTestId("restore-provenance-0-0")).toHaveTextContent(
      "used 2× with this recipient",
    );

    const personBeta = within(dialog).getByTestId("restore-placeholder-1");
    expect(personBeta).toHaveAttribute("data-placeholder", "<PERSON_2>");
    expect(personBeta).toHaveAttribute("data-manual-fill", "true");
    expect(within(personBeta).getByTestId("restore-manual-fill-1")).toHaveTextContent("Manual fill");
    expect(within(personBeta).getByTestId("restore-manual-hint-1")).toHaveTextContent(
      "No real detail was used",
    );
    expect(within(dialog).getByText("Hidden details in this Option")).toBeInTheDocument();
    expect(within(personBeta).queryByRole("radio")).not.toBeInTheDocument();
    expect(within(dialog).getByTestId("restore-placeholder-2")).toHaveAttribute(
      "data-manual-fill",
      "true",
    );

    const ownName = within(dialog).getByTestId("restore-placeholder-3");
    expect(ownName).toHaveTextContent("Mira Hanna");
    expect(ownName).toHaveTextContent("Your own name from the Private Zone placeholder mapping");

    // Preview loads for Option 1 with placeholders intact by default.
    await waitFor(() => {
      expect(within(dialog).getByTestId("restore-preview-body")).toHaveTextContent("<PERSON_1>");
    });
    expect(within(dialog).getByTestId("restore-remaining")).toHaveTextContent("<PERSON_2>");
    expect(within(dialog).getByTestId("restore-preview-manual")).toHaveTextContent(
      "Fill in yourself",
    );
    expect(within(dialog).getByTestId("restore-copy")).toHaveTextContent(
      "Copy text with real details",
    );
    expect(within(dialog).getByTestId("restore-save")).toHaveTextContent("Save on this PC");
    expect(within(dialog).getByText(/Copy puts the subject/)).not.toHaveTextContent(
      "data/private",
    );

    // Main Draft view still shows only placeholders while the dialog is open.
    expect(screen.getByTestId("draft-detail")).not.toHaveTextContent("Zayd Alpha");

    await user.click(within(dialog).getByTestId("restore-close"));
    expect(screen.queryByTestId("restore-dialog")).not.toBeInTheDocument();
  });

  it("choosing values updates the local preview only and switching Options resets the preview", async () => {
    const snapshot = makeRestoreSnapshot();
    const restoreApi = makeRestoreApi(snapshot);
    const user = userEvent.setup();
    render(<RestoreDialog draftId={DRAFT_ID} api={restoreApi} onClose={vi.fn()} />);

    const dialog = await screen.findByTestId("restore-dialog");
    await waitFor(() => {
      expect(within(dialog).getByTestId("restore-preview-body")).toHaveTextContent("<PERSON_1>");
    });
    await waitFor(() => {
      expect(restoreApi.preview).toHaveBeenCalledWith(DRAFT_ID, 1, []);
    });

    await user.click(within(dialog).getByTestId("restore-candidate-0-0"));
    await waitFor(() => {
      expect(within(dialog).getByTestId("restore-preview-body")).toHaveTextContent("Zayd Alpha");
    });
    expect(within(dialog).getByTestId("restore-preview-subject")).toHaveTextContent("Zayd Alpha");
    expect(within(dialog).getByTestId("restore-preview-body")).not.toHaveTextContent("<PERSON_1>");
    expect(within(dialog).getByTestId("restore-preview-body")).toHaveTextContent("<PERSON_2>");
    expect(within(dialog).getByTestId("restore-preview-body")).toHaveTextContent("<ME>");
    expect(within(dialog).getByTestId("restore-remaining")).toHaveTextContent("<ME>");
    expect(within(dialog).getByTestId("restore-preview-manual")).toHaveTextContent("<PERSON_2>");
    await waitFor(() => {
      expect(restoreApi.preview).toHaveBeenLastCalledWith(DRAFT_ID, 1, [
        { placeholder: "<PERSON_1>", value: "Zayd Alpha" },
      ]);
    });
    expect(restoreApi.copy).not.toHaveBeenCalled();
    expect(restoreApi.save).not.toHaveBeenCalled();

    // Own-name placeholder (<ME>) has a candidate from the Private Zone map.
    await user.click(within(dialog).getByTestId("restore-candidate-3-0"));
    await waitFor(() => {
      expect(within(dialog).getByTestId("restore-preview-body")).toHaveTextContent("Mira Hanna");
    });
    expect(within(dialog).getByTestId("restore-remaining")).not.toHaveTextContent("<ME>");
    await waitFor(() => {
      expect(restoreApi.preview).toHaveBeenLastCalledWith(DRAFT_ID, 1, [
        { placeholder: "<PERSON_1>", value: "Zayd Alpha" },
        { placeholder: "<ME>", value: "Mira Hanna" },
      ]);
    });

    // Keeping the placeholder intact removes the selection again.
    await user.click(within(dialog).getByTestId("restore-keep-0"));
    await waitFor(() => {
      expect(within(dialog).getByTestId("restore-preview-body")).toHaveTextContent("<PERSON_1>");
    });
    expect(within(dialog).getByTestId("restore-preview-body")).toHaveTextContent("Mira Hanna");
    await waitFor(() => {
      expect(restoreApi.preview).toHaveBeenLastCalledWith(DRAFT_ID, 1, [
        { placeholder: "<ME>", value: "Mira Hanna" },
      ]);
    });

    // Option 2 has its own placeholders and no stale selections.
    await user.click(within(dialog).getByTestId("restore-option-tab-2"));
    await waitFor(() => {
      expect(within(dialog).getByTestId("restore-preview-body")).toHaveTextContent("<AMOUNT_1>");
    });
    expect(within(dialog).getByTestId("restore-placeholder-0")).toHaveAttribute(
      "data-placeholder",
      "<PERSON_1>",
    );
    expect(within(dialog).getByTestId("restore-placeholder-1")).toHaveTextContent("4,501 EGP");
    await waitFor(() => {
      expect(restoreApi.preview).toHaveBeenLastCalledWith(DRAFT_ID, 2, []);
    });
    expect(within(dialog).getByTestId("restore-option-tab-2")).toHaveAttribute(
      "aria-selected",
      "true",
    );
  });

  it("copies the restored text (including with placeholders intact) and shows busy, success, and failure states", async () => {
    const snapshot = makeRestoreSnapshot();
    const restoreApi = makeRestoreApi(snapshot);
    const user = userEvent.setup();
    render(<RestoreDialog draftId={DRAFT_ID} api={restoreApi} onClose={vi.fn()} />);

    const dialog = await screen.findByTestId("restore-dialog");
    await waitFor(() => {
      expect(within(dialog).getByTestId("restore-preview-body")).toBeInTheDocument();
    });

    // Copy with placeholders intact.
    await user.click(within(dialog).getByTestId("restore-copy"));
    await waitFor(() => {
      expect(within(dialog).getByTestId("restore-copy-status")).toHaveTextContent(
        "Copied text with real details to the Windows clipboard.",
      );
    });
    expect(restoreApi.copy).toHaveBeenLastCalledWith(DRAFT_ID, 1, []);
    expect(within(dialog).queryByTestId("restore-save-status")).not.toBeInTheDocument();

    // Select a candidate, then exercise the busy state and exact selections.
    await user.click(within(dialog).getByTestId("restore-candidate-0-0"));
    await waitFor(() => {
      expect(within(dialog).getByTestId("restore-preview-body")).toHaveTextContent("Zayd Alpha");
    });
    await waitFor(() => {
      expect(within(dialog).getByTestId("restore-copy")).toBeEnabled();
    });
    const pending = deferred<RestoreCopyOutcome>();
    vi.mocked(restoreApi.copy).mockReturnValueOnce(pending.promise);
    await user.click(within(dialog).getByTestId("restore-copy"));
    expect(restoreApi.copy).toHaveBeenLastCalledWith(DRAFT_ID, 1, [
      { placeholder: "<PERSON_1>", value: "Zayd Alpha" },
    ]);
    expect(within(dialog).getByTestId("restore-copy")).toBeDisabled();
    expect(within(dialog).getByTestId("restore-copy")).toHaveTextContent("Copying…");
    expect(within(dialog).getByTestId("restore-save")).toBeDisabled();
    pending.resolve({
      status: "copied",
      preview: makePreview(snapshot, 1, [{ placeholder: "<PERSON_1>", value: "Zayd Alpha" }]),
      clipboard: "Windows clipboard",
    });
    await waitFor(() => {
      expect(within(dialog).getByTestId("restore-copy-status")).toHaveTextContent(
        "Copied text with real details to the Windows clipboard.",
      );
    });
    expect(within(dialog).getByTestId("restore-copy")).toBeEnabled();

    // Clipboard failure outcome.
    vi.mocked(restoreApi.copy).mockResolvedValueOnce({
      status: "failure",
      ...makeFailure({
        code: "clipboard_failed",
        title: "Clipboard copy failed",
        message: "Windows did not accept the restored text on the clipboard.",
        hint: "Try again, or Save the restored text to the Private Zone.",
      }),
    });
    await user.click(within(dialog).getByTestId("restore-copy"));
    const failure = await within(dialog).findByTestId("restore-action-failure");
    expect(failure).toHaveAttribute("data-error-code", "clipboard_failed");
    expect(failure).toHaveTextContent("Clipboard copy failed");
    expect(within(dialog).getByTestId("restore-action-failure-hint")).toHaveTextContent(
      "Save the restored text",
    );
    // Preview and selections remain usable after a failure.
    expect(within(dialog).getByTestId("restore-preview-body")).toHaveTextContent("Zayd Alpha");

    // IPC rejection.
    vi.mocked(restoreApi.copy).mockRejectedValueOnce(new Error("restore ipc offline"));
    await user.click(within(dialog).getByTestId("restore-copy"));
    expect(await within(dialog).findByTestId("restore-action-error")).toHaveTextContent(
      "restore ipc offline",
    );
  });

  it("saves a copy on this PC and shows busy failure and request-error states", async () => {
    const snapshot = makeRestoreSnapshot();
    const restoreApi = makeRestoreApi(snapshot);
    const user = userEvent.setup();
    render(<RestoreDialog draftId={DRAFT_ID} api={restoreApi} onClose={vi.fn()} />);

    const dialog = await screen.findByTestId("restore-dialog");
    await waitFor(() => {
      expect(within(dialog).getByTestId("restore-preview-body")).toBeInTheDocument();
    });

    await user.click(within(dialog).getByTestId("restore-candidate-0-0"));
    await waitFor(() => {
      expect(within(dialog).getByTestId("restore-preview-body")).toHaveTextContent("Zayd Alpha");
    });
    await waitFor(() => {
      expect(within(dialog).getByTestId("restore-save")).toBeEnabled();
    });

    const pending = deferred<RestoreSaveOutcome>();
    vi.mocked(restoreApi.save).mockReturnValueOnce(pending.promise);
    await user.click(within(dialog).getByTestId("restore-save"));
    expect(restoreApi.save).toHaveBeenLastCalledWith(DRAFT_ID, 1, [
      { placeholder: "<PERSON_1>", value: "Zayd Alpha" },
    ]);
    expect(within(dialog).getByTestId("restore-save")).toBeDisabled();
    expect(within(dialog).getByTestId("restore-save")).toHaveTextContent("Saving…");
    pending.resolve({
      status: "saved",
      preview: makePreview(snapshot, 1, [{ placeholder: "<PERSON_1>", value: "Zayd Alpha" }]),
      path: `data/private/restored/${DRAFT_ID}_option_1.txt`,
      savedAt: "2026-12-15T12:00:00Z",
    });
    await waitFor(() => {
      expect(within(dialog).getByTestId("restore-save-status")).toHaveTextContent(
        "Saved a copy on this PC.",
      );
    });
    expect(within(dialog).getByTestId("restore-save-status")).not.toHaveTextContent(
      "data/private/restored",
    );
    expect(within(dialog).queryByTestId("restore-copy-status")).not.toBeInTheDocument();

    vi.mocked(restoreApi.save).mockResolvedValueOnce({
      status: "failure",
      ...makeFailure({
        code: "save_failed",
        title: "Restored text could not be saved",
        message: "The restored text could not be written to data/private/restored/.",
        hint: "Check that the Workspace folder is writable, then try Save again.",
      }),
    });
    await user.click(within(dialog).getByTestId("restore-save"));
    const failure = await within(dialog).findByTestId("restore-action-failure");
    expect(failure).toHaveAttribute("data-error-code", "save_failed");
    expect(failure).toHaveTextContent("Restored text could not be saved");

    vi.mocked(restoreApi.save).mockRejectedValueOnce(new Error("save ipc offline"));
    await user.click(within(dialog).getByTestId("restore-save"));
    expect(await within(dialog).findByTestId("restore-action-error")).toHaveTextContent(
      "save ipc offline",
    );
  });

  it("handles snapshot load errors, snapshot failures, retries, notes/problem, and empty placeholders", async () => {
    const snapshot = makeRestoreSnapshot({
      problem: "One private fact line could not be used.",
      notes: ["This Draft has no unresolved Placeholders."],
      options: [
        {
          ...makeRestoreOptionOne(),
          placeholders: [],
        },
      ],
    });
    const getSnapshot = vi
      .fn()
      .mockRejectedValueOnce(new Error("restore snapshot offline"))
      .mockResolvedValueOnce({
        status: "failure",
        ...makeFailure(),
      } satisfies RestoreSnapshotOutcome)
      .mockResolvedValueOnce({
        status: "snapshot",
        snapshot,
      } satisfies RestoreSnapshotOutcome);
    const restoreApi = makeRestoreApi(snapshot, { getSnapshot });
    const user = userEvent.setup();
    render(<RestoreDialog draftId={DRAFT_ID} api={restoreApi} onClose={vi.fn()} />);

    expect(await screen.findByTestId("restore-load-error")).toHaveTextContent(
      "restore snapshot offline",
    );
    await user.click(screen.getByRole("button", { name: "Try again" }));
    expect(await screen.findByTestId("restore-load-failure")).toHaveAttribute(
      "data-error-code",
      "draft_not_found",
    );
    expect(screen.getByTestId("restore-load-failure")).toHaveTextContent("Draft not found");
    await user.click(screen.getByRole("button", { name: "Try again" }));
    expect(await screen.findByTestId("restore-problem")).toHaveTextContent(
      "One private fact line could not be used.",
    );
    expect(screen.getByTestId("restore-notes")).toHaveTextContent("no unresolved Placeholders");
    expect(await screen.findByTestId("restore-no-placeholders")).toHaveTextContent(
      "no hidden details",
    );
    expect(getSnapshot).toHaveBeenCalledTimes(3);
    await waitFor(() => {
      expect(screen.getByTestId("restore-preview-body")).toHaveTextContent("<PERSON_1>");
    });
  });

  it("shows preview failures and closes on Escape", async () => {
    const snapshot = makeRestoreSnapshot();
    const restoreApi = makeRestoreApi(snapshot, {
      preview: vi.fn().mockResolvedValueOnce({
        status: "failure",
        ...makeFailure({
          code: "private_data_invalid",
          title: "Private Restore data could not be read",
          message: "facts.json is not valid JSON. Nothing was changed.",
          hint: "Fix the Private Zone files, then try Restore again.",
        }),
      } satisfies RestorePreviewOutcome),
    });
    const onClose = vi.fn();
    const user = userEvent.setup();
    render(<RestoreDialog draftId={DRAFT_ID} api={restoreApi} onClose={onClose} />);

    const failure = await screen.findByTestId("restore-preview-failure");
    expect(failure).toHaveAttribute("data-error-code", "private_data_invalid");
    expect(failure).toHaveTextContent("Private Restore data could not be read");
    expect(screen.getByTestId("restore-copy")).toBeDisabled();
    expect(screen.getByTestId("restore-save")).toBeDisabled();

    await user.keyboard("{Escape}");
    expect(onClose).toHaveBeenCalledTimes(1);
  });
});
