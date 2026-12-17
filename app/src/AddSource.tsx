import { useState } from "react";

import { sourceTypeFlow } from "./sourceTypeFlows";
import type { SourceFlowMode, SourceFormValues } from "./sourceTypeFlowTypes";
import DetailsDisclosure from "./DetailsDisclosure";
import SourceErrorAlert, { errorMessage } from "./SourceErrorAlert";
import type { SourceFlowError } from "./SourceErrorAlert";
import type { SourceApi } from "./sourceApi";
import type { SourcePicker } from "./sourcePicker";
import type {
  SourceFolderInfo,
  SourceImportOutcome,
  SourceImportResult,
  SourcePreview,
  SourceProviderOption,
  SourceView,
  SourcesView,
} from "./types";

type Step = "catalog" | "form" | "folders" | "result";

const SKIP_REASON_LABELS: Record<string, string> = {
  from_mismatch: "From address did not match your configured addresses",
  sent_label_mismatch: "Gmail Sent label missing",
  sent_fallback_unavailable: "Labels header missing and export is not Sent-named",
  duplicate_message: "Duplicate message across export files",
  not_sent_named: "Not a Sent-named .mbox file",
};

const DROP_REASON_LABELS: Record<string, string> = {
  no_body: "No plain, HTML, or attachment content",
  conversion_failed: "Conversion failed",
  message_unreadable: "Message could not be read",
};

const PLAIN_SOURCE_DESCRIPTIONS: Record<string, string> = {
  outlook_pst:
    "Export Sent Items to a .pst file, then import your Sent mail from an Outlook export. The original .pst file is not modified.",
  outlook_new_pst:
    "Export Sent mail from new Outlook to a mail-only .pst file (Settings → Files → Export → Get started); calendar and contacts are not included.",
  gmail_takeout:
    "Export Gmail or Google Workspace mail with Google Takeout: Takeout → Mail, Sent label or all mail, download/unzip, then choose the .mbox, .zip, or .tgz archive.",
  mbox_file:
    "Generic .mbox export from Apple Mail, Thunderbird export, or another mail tool; choose one or more .mbox files or a folder of .mbox files.",
  eml_files:
    "A folder of .eml files (subfolders are included) or a .zip archive of .eml files, such as a Windows Mail/People export or any .eml collection.",
  thunderbird:
    "Import sent mail from a local Thunderbird profile folder or plain mbox file. Close Thunderbird before importing; the profile is never modified and password stores are not read.",
  imap: "Read-only IMAP Sent folder using a mailbox password.",
  microsoft_graph:
    "Read-only Microsoft 365 or Outlook.com Sent Items through Microsoft Graph.",
};

function messageCount(count: number): string {
  return `${count.toLocaleString("en-US")} ${count === 1 ? "message" : "messages"}`;
}

function folderSelectableCount(
  folder: SourceFolderInfo,
  previewKind: "folders" | "files" | "mbox" | "thunderbird" | undefined,
): number {
  return previewKind === "files" ||
    previewKind === "mbox" ||
    previewKind === "thunderbird"
    ? (folder.candidateMessages ?? 0)
    : folder.totalMessages;
}

function providerForSource(
  source: SourceView,
  providers: SourceProviderOption[],
): SourceProviderOption {
  const known = providers.find((provider) => provider.id === source.type);
  if (known) {
    return { ...known, available: true };
  }
  return {
    id: source.type,
    label: source.typeLabel,
    description: "",
    available: true,
    availabilityNote: null,
    network: false,
  };
}

export interface AddSourceProps {
  api: SourceApi;
  picker: SourcePicker;
  providers: SourceProviderOption[];
  reimportSource?: SourceView | null;
  onViewChange: (view: SourcesView) => void;
  onClose: () => void;
}

export default function AddSource({
  api,
  picker,
  providers,
  reimportSource = null,
  onViewChange,
  onClose,
}: AddSourceProps) {
  const reimporting = reimportSource !== null;
  const mode: SourceFlowMode = reimporting ? "reimport" : "add";
  const [step, setStep] = useState<Step>(reimporting ? "form" : "catalog");
  const [selectedType, setSelectedType] = useState<SourceProviderOption | null>(() =>
    reimportSource ? providerForSource(reimportSource, providers) : null,
  );
  const [label, setLabel] = useState(reimportSource?.label ?? "");
  const [formValues, setFormValues] = useState<SourceFormValues>({});
  const [preview, setPreview] = useState<SourcePreview | null>(null);
  const [selected, setSelected] = useState<Record<string, boolean>>({});
  const [confirmed, setConfirmed] = useState(false);
  const [pendingSource, setPendingSource] = useState<SourceView | null>(null);
  const [busy, setBusy] = useState<"preview" | "import" | null>(null);
  const [error, setError] = useState<SourceFlowError | null>(null);
  const [result, setResult] = useState<{
    result: SourceImportResult;
    label: string;
  } | null>(null);

  function resetFlow() {
    setStep("catalog");
    setSelectedType(null);
    setLabel("");
    setFormValues({});
    setPreview(null);
    setSelected({});
    setConfirmed(false);
    setPendingSource(null);
    setBusy(null);
    setError(null);
    setResult(null);
  }

  async function handlePreview() {
    if (busy || !selectedType) {
      return;
    }
    const flow = sourceTypeFlow(selectedType.id);
    if (!flow) {
      setError({ code: "form", message: "This kind of mail import is not available yet." });
      return;
    }
    const trimmedLabel = label.trim();
    if (!trimmedLabel) {
      setError({ code: "form", message: "Enter a name for this mail import." });
      return;
    }
    const options = flow.buildOptions(formValues, mode, reimportSource);
    if (!options) {
      setError({
        code: "form",
        message:
          mode === "reimport"
            ? (flow.reimportMissingInputMessage ?? flow.missingInputMessage)
            : flow.missingInputMessage,
      });
      return;
    }
    setBusy("preview");
    setError(null);
    try {
      const outcome = await api.previewSource(selectedType.id, options);
      if (outcome.kind === "ready") {
        const nextSelected: Record<string, boolean> = {};
        for (const folder of outcome.preview.folders) {
          if (folder.candidate && folderSelectableCount(folder, flow.previewKind) > 0) {
            nextSelected[folder.folder] = true;
          }
        }
        for (const file of outcome.preview.files ?? []) {
          if (file.candidate && file.totalMessages > 0) {
            nextSelected[`file:${file.file}`] = true;
          }
        }
        setPreview(outcome.preview);
        setSelected(nextSelected);
        setConfirmed(false);
        setStep("folders");
      } else {
        setError({
          code: outcome.code,
          title: outcome.title,
          message: outcome.message,
          hint: outcome.hint,
        });
      }
    } catch (previewFailure: unknown) {
      setError({ code: "form", message: errorMessage(previewFailure) });
    } finally {
      setBusy(null);
    }
  }

  async function handleImport() {
    if (busy || !preview || !selectedType) {
      return;
    }
    const flow = sourceTypeFlow(selectedType.id);
    if (!flow) {
      setError({ code: "form", message: "This kind of mail import is not available yet." });
      return;
    }
    const trimmedLabel = label.trim();
    if (!trimmedLabel) {
      setError({ code: "form", message: "Enter a name for this mail import." });
      return;
    }
    const options = flow.buildOptions(formValues, mode, reimportSource);
    if (!options) {
      setError({
        code: "form",
        message:
          mode === "reimport"
            ? (flow.reimportMissingInputMessage ?? flow.missingInputMessage)
            : flow.missingInputMessage,
      });
      return;
    }
    const previewFiles = preview.files ?? [];
    const isFilePreview = previewFiles.length > 0;
    const selectedFolders = preview.folders
      .filter(
        (folder) =>
          folder.candidate &&
          selected[folder.folder] &&
          folderSelectableCount(folder, flow.previewKind) > 0,
      )
      .map((folder) => folder.folder);
    const selectedFiles = previewFiles
      .filter(
        (file) =>
          file.candidate && selected[`file:${file.file}`] && file.totalMessages > 0,
      )
      .map((file) => file.file);
    const selection = isFilePreview ? selectedFiles : selectedFolders;
    if (selection.length === 0) {
      setError({
        code: "form",
        message: isFilePreview
          ? "Select at least one EML file to import."
          : flow.previewKind === "files" || flow.previewKind === "mbox"
            ? "Select at least one Sent mail file to import."
            : flow.previewKind === "thunderbird"
              ? "Select at least one Sent mbox file to import."
              : "Select at least one Sent folder to import.",
      });
      return;
    }
    setBusy("import");
    setError(null);
    try {
      let outcome: SourceImportOutcome;
      if (reimportSource) {
        outcome = await api.reimportSource(
          reimportSource.sourceId,
          trimmedLabel,
          options,
          selection,
        );
      } else {
        let source =
          pendingSource && pendingSource.type === selectedType.id
            ? pendingSource
            : null;
        if (!source) {
          const addOutcome = await api.addSource(selectedType.id, trimmedLabel);
          if (addOutcome.kind === "invalid") {
            setError({ code: "form", message: addOutcome.message });
            return;
          }
          if (addOutcome.kind === "unsupported_provider") {
            setError({ code: "form", message: addOutcome.message });
            return;
          }
          if (addOutcome.kind === "failed") {
            setError({ code: "form", message: addOutcome.message });
            return;
          }
          source = addOutcome.source;
          setPendingSource(source);
          onViewChange(addOutcome.view);
        }
        outcome = await api.importSource(source.sourceId, options, selection);
      }
      if (outcome.kind === "error") {
        setError({
          code: outcome.code,
          title: outcome.title,
          message: outcome.message,
          hint: outcome.hint,
        });
        return;
      }
      onViewChange(outcome.view);
      setResult({ result: outcome.result, label: trimmedLabel });
      setStep("result");
    } catch (importFailure: unknown) {
      setError({ code: "form", message: errorMessage(importFailure) });
    } finally {
      setBusy(null);
    }
  }

  if (step === "catalog") {
    return (
      <div className="add-source" data-testid="add-source">
        <header className="add-source-head">
          <h2>Add mail</h2>
          <p>
            Choose where your sent mail comes from. Each kind of mail import
            shows its own setup steps, a preview of your sent mail, and a
            confirmation before anything is imported. File exports stay on this
            PC; a connected mailbox (read-only) connects only when you add one.
          </p>
        </header>
        <ul className="provider-list">
          {providers.map((provider) => {
            const flow = provider.available ? sourceTypeFlow(provider.id) : undefined;
            const available = provider.available && flow !== undefined;
            const plainDescription =
              PLAIN_SOURCE_DESCRIPTIONS[provider.id] ?? provider.description;
            return (
              <li
                key={provider.id}
                className={`card provider-card${available ? "" : " provider-card-soon"}`}
                data-testid={`provider-${provider.id}`}
              >
                <div className="provider-copy">
                  <h3>{provider.label}</h3>
                  <p>{plainDescription}</p>
                </div>
                {available && flow ? (
                  <button
                    type="button"
                    className="primary-button"
                    onClick={() => {
                      setError(null);
                      if (pendingSource && pendingSource.type !== provider.id) {
                        setPendingSource(null);
                      }
                      setSelectedType(provider);
                      setStep("form");
                    }}
                  >
                    {flow.addActionLabel}
                  </button>
                ) : (
                  <div className="provider-coming">
                    <span className="badge badge-soon">
                      {provider.availabilityNote ?? "Coming later"}
                    </span>
                    <button
                      type="button"
                      className="secondary-button"
                      data-testid={`provider-coming-${provider.id}`}
                      disabled
                    >
                      Coming later
                    </button>
                  </div>
                )}
              </li>
            );
          })}
        </ul>
        <div className="add-source-actions">
          <button type="button" className="secondary-button" onClick={onClose}>
            Back to your mail
          </button>
        </div>
      </div>
    );
  }

  if (step === "form" && selectedType) {
    const flow = sourceTypeFlow(selectedType.id);
    if (!flow) {
      return null;
    }
    const FormStep = (mode === "reimport" && flow.ReimportStep) || flow.FormStep;
    return (
      <FormStep
        api={api}
        sourceType={selectedType}
        mode={mode}
        existingSource={reimportSource}
        label={label}
        onLabelChange={(value) => {
          setLabel(value);
          setError(null);
        }}
        values={formValues}
        onValueChange={(field, value) => {
          setFormValues((current) => ({ ...current, [field]: value }));
          setError(null);
        }}
        picker={picker}
        busy={busy}
        error={error}
        onError={(message) => setError({ code: "form", message })}
        onBack={() => {
          setError(null);
          if (reimporting) {
            if (reimportSource) {
              sourceTypeFlow(reimportSource.type)?.cancelPreview?.(
                api,
                reimportSource,
              );
            }
            onClose();
          } else {
            setStep("catalog");
          }
        }}
        onSubmit={() => void handlePreview()}
      />
    );
  }

  if (step === "folders" && preview) {
    const previewFlow = selectedType ? sourceTypeFlow(selectedType.id) : undefined;
    const previewFiles = preview.files ?? [];
    const isFilePreview = previewFiles.length > 0;
    const filesMode = previewFlow?.previewKind === "files";
    const mboxMode = previewFlow?.previewKind === "mbox";
    const thunderbirdMode = previewFlow?.previewKind === "thunderbird";
    const entriesMode = filesMode || mboxMode || thunderbirdMode;
    const totalFileMessages = previewFiles.reduce(
      (sum, file) => sum + file.totalMessages,
      0,
    );
    const candidateFolders = preview.folders.filter((folder) => folder.candidate);
    const otherFolders = preview.folders.filter((folder) => !folder.candidate);
    const selectedFolders = candidateFolders
      .filter(
        (folder) =>
          selected[folder.folder] &&
          folderSelectableCount(folder, previewFlow?.previewKind) > 0,
      )
      .map((folder) => folder.folder);
    const selectedFiles = previewFiles
      .filter(
        (file) =>
          file.candidate && selected[`file:${file.file}`] && file.totalMessages > 0,
      )
      .map((file) => file.file);
    const selectedCount = isFilePreview ? selectedFiles.length : selectedFolders.length;
    const canConfirm = busy === null && confirmed && selectedCount > 0;
    const previewHeading = isFilePreview
      ? (previewFlow?.previewHeading ?? "Confirm EML files")
      : entriesMode
        ? (previewFlow?.previewHeading ?? "Confirm Sent mail files")
        : "Confirm Sent mail folders";

    return (
      <div className="add-source" data-testid="add-source">
        <header className="add-source-head">
          <p className="eyebrow">Preview your sent mail</p>
          <h2>{previewHeading}</h2>
          <p>
            {isFilePreview
              ? reimporting
                ? "Review the EML folder or .zip archive and how many .eml files come from your sending addresses. Nothing is replaced until you confirm, and your previous imported mail stays in place if the import again fails."
                : "Review the EML folder or .zip archive and how many .eml files come from your sending addresses. Nothing is imported until you confirm."
              : thunderbirdMode
                ? reimporting
                  ? "Review the Sent-named mbox files found in your Thunderbird profile or folder and how many messages come from your sending addresses. Nothing is replaced until you confirm, and your previous imported mail stays in place if the import again fails."
                  : "Review the Sent-named mbox files found in your Thunderbird profile or folder and how many messages come from your sending addresses. Nothing is imported until you confirm."
                : mboxMode
                  ? reimporting
                    ? "Review which Sent-named .mbox files hold your Sent mail and how many messages match your sending addresses. Nothing is replaced until you confirm, and your previous imported mail stays in place if the import again fails."
                    : "Review which Sent-named .mbox files hold your Sent mail and how many messages match your sending addresses. Nothing is imported until you confirm."
                  : filesMode
                    ? reimporting
                      ? "Review which Takeout mail entries hold your Sent mail and how many messages match your sending addresses and the Gmail Sent label. Nothing is replaced until you confirm, and your previous imported mail stays in place if the import again fails."
                      : "Review which Takeout mail entries hold your Sent mail and how many messages match your sending addresses and the Gmail Sent label. Nothing is imported until you confirm."
                    : reimporting
                      ? "Review which folders hold your Sent mail and how many messages come from your sending addresses. Nothing is replaced until you confirm, and your previous imported mail stays in place if the import again fails."
                      : "Review which folders hold your Sent mail and how many messages come from your sending addresses. Nothing is imported until you confirm."}
          </p>
        </header>

        <section className="card preview-summary" data-testid="preview-summary">
          {isFilePreview ? (
            <p>
              <strong>
                {previewFiles.length === 1
                  ? previewFiles[0].file
                  : `${previewFiles.length} EML inputs`}
              </strong>{" "}
              · {preview.configuredAddressCount} sending{" "}
              {preview.configuredAddressCount === 1 ? "address" : "addresses"} ·{" "}
              {totalFileMessages} .eml {totalFileMessages === 1 ? "file" : "files"} ·{" "}
              {preview.candidateMessageCount}{" "}
              {preview.candidateMessageCount === 1
                ? "message matches"
                : "messages match"}{" "}
              your addresses.
            </p>
          ) : thunderbirdMode ? (
            <p>
              <strong>{preview.pstFileName}</strong> · {preview.configuredAddressCount} sending{" "}
              {preview.configuredAddressCount === 1 ? "address" : "addresses"} ·{" "}
              {preview.totalMessageCount ?? 0} total messages ·{" "}
              {preview.fromMatchMessageCount ?? 0} from your addresses ·{" "}
              {preview.candidateFolderCount} candidate mbox{" "}
              {preview.candidateFolderCount === 1 ? "file" : "files"} ·{" "}
              {preview.candidateMessageCount} matching{" "}
              {preview.candidateMessageCount === 1 ? "message" : "messages"}.
            </p>
          ) : mboxMode ? (
            <p>
              <strong>{preview.pstFileName}</strong> · {preview.configuredAddressCount} sending{" "}
              {preview.configuredAddressCount === 1 ? "address" : "addresses"} ·{" "}
              {preview.totalMessageCount ?? 0} total messages ·{" "}
              {preview.fromMatchMessageCount ?? 0} from your addresses ·{" "}
              {preview.candidateFolderCount} Sent-named{" "}
              {preview.candidateFolderCount === 1 ? "file" : "files"} ·{" "}
              {preview.candidateMessageCount} Sent{" "}
              {preview.candidateMessageCount === 1 ? "candidate" : "candidates"}.
            </p>
          ) : filesMode ? (
            <p>
              <strong>{preview.pstFileName}</strong> · {preview.configuredAddressCount} sending{" "}
              {preview.configuredAddressCount === 1 ? "address" : "addresses"} ·{" "}
              {preview.totalMessageCount ?? 0} total messages ·{" "}
              {preview.sentLabelMessageCount ?? 0} with the Gmail Sent label ·{" "}
              {preview.fromMatchMessageCount ?? 0} from your addresses ·{" "}
              {preview.candidateFolderCount} candidate{" "}
              {preview.candidateFolderCount === 1 ? "file" : "files"} ·{" "}
              {preview.candidateMessageCount} Sent{" "}
              {preview.candidateMessageCount === 1 ? "candidate" : "candidates"}.
            </p>
          ) : (
            <p>
              <strong>{preview.pstFileName}</strong> · {preview.configuredAddressCount} sending{" "}
              {preview.configuredAddressCount === 1 ? "address" : "addresses"} ·{" "}
              {preview.candidateFolderCount} Sent folder{" "}
              {preview.candidateFolderCount === 1 ? "candidate" : "candidates"} ·{" "}
              {preview.candidateMessageCount} messages match your addresses.
            </p>
          )}
        </section>

        {isFilePreview ? (
          <section
            className="card preview-folders-card"
            aria-labelledby="eml-files-candidates-title"
          >
            <h3 id="eml-files-candidates-title">EML file candidates</h3>
            <ul className="preview-folders">
              {previewFiles.map((file) => (
                <li
                  key={file.file}
                  className="preview-folder"
                  data-testid={`file-row-${file.file}`}
                >
                  <label className="folder-check">
                    <input
                      type="checkbox"
                      checked={Boolean(selected[`file:${file.file}`])}
                      disabled={busy !== null || file.totalMessages === 0}
                      onChange={(event) => {
                        const checked = event.target.checked;
                        setSelected((current) => ({
                          ...current,
                          [`file:${file.file}`]: checked,
                        }));
                        setError(null);
                      }}
                    />
                    <span className="folder-name">{file.file}</span>
                  </label>
                  <span className="badge badge-sent">
                    {file.candidate ? "EML candidate" : "Not selected"}
                  </span>
                  <span className="folder-counts">
                    {file.totalMessages} .eml{" "}
                    {file.totalMessages === 1 ? "file" : "files"} ·{" "}
                    {file.fromMatchMessages} from your addresses
                  </span>
                </li>
              ))}
            </ul>
          </section>
        ) : (
          <section className="card preview-folders-card" aria-labelledby="sent-folders-title">
            <h3 id="sent-folders-title">
              {filesMode
                ? "Sent mail file candidates"
                : thunderbirdMode
                  ? "Sent mbox candidates"
                  : mboxMode
                    ? "Sent-named MBOX file candidates"
                    : "Sent folder candidates"}
            </h3>
            {candidateFolders.length === 0 ? (
              <p className="preview-empty">
                {filesMode
                  ? "No Sent mail candidates were detected in this Takeout export. Go back and check the export, or export the Sent label or all mail again."
                  : thunderbirdMode
                    ? "No Sent-named mbox files were detected for this Thunderbird profile or folder. Go back, close Thunderbird, and check the profile folder or choose a Sent mbox file."
                    : mboxMode
                      ? "No Sent-named .mbox files with messages from your addresses were detected. Go back and check the export, or choose Sent-named .mbox files."
                      : "No Sent folder candidate was detected for this mail import. Go back and check the export or connection, or choose another kind of mail import."}
              </p>
            ) : (
              <ul className="preview-folders">
                {candidateFolders.map((folder) => (
                  <li
                    key={folder.folder}
                    className="preview-folder"
                    data-testid={`folder-row-${folder.folder}`}
                  >
                    <label className="folder-check">
                      <input
                        type="checkbox"
                        checked={Boolean(selected[folder.folder])}
                        disabled={
                          busy !== null ||
                          folderSelectableCount(folder, previewFlow?.previewKind) === 0
                        }
                        onChange={(event) => {
                          const checked = event.target.checked;
                          setSelected((current) => ({
                            ...current,
                            [folder.folder]: checked,
                          }));
                          setError(null);
                        }}
                      />
                      <span className="folder-name">{folder.folder}</span>
                    </label>
                    <span className="badge badge-sent">
                      {filesMode
                        ? "Sent mail candidate"
                        : thunderbirdMode
                          ? "Sent mbox candidate"
                          : mboxMode
                            ? "Sent-named .mbox candidate"
                            : "Sent folder candidate"}
                    </span>
                    {filesMode ? (
                      <span className="folder-counts">
                        {messageCount(folder.totalMessages)} ·{" "}
                        {folder.sentLabelMessages ?? 0} Sent label ·{" "}
                        {folder.fromMatchMessages} from your addresses ·{" "}
                        {folder.candidateMessages ?? 0} Sent{" "}
                        {(folder.candidateMessages ?? 0) === 1 ? "candidate" : "candidates"}
                      </span>
                    ) : mboxMode || thunderbirdMode ? (
                      <span className="folder-counts">
                        {messageCount(folder.totalMessages)} ·{" "}
                        {folder.fromMatchMessages} from your addresses ·{" "}
                        {folder.candidateMessages ?? 0} Sent{" "}
                        {(folder.candidateMessages ?? 0) === 1 ? "candidate" : "candidates"}
                      </span>
                    ) : (
                      <span className="folder-counts">
                        {messageCount(folder.totalMessages)} ·{" "}
                        {folder.fromMatchMessages} from your addresses
                      </span>
                    )}
                  </li>
                ))}
              </ul>
            )}

            {otherFolders.length > 0 ? (
              <div className="preview-other" data-testid="other-folders">
                <h4>
                  {filesMode
                    ? "Other mail files (not imported)"
                    : thunderbirdMode
                      ? "Other mail folders (not imported)"
                      : mboxMode
                        ? "Other .mbox files (not imported)"
                        : "Other folders (not imported)"}
                </h4>
                <ul>
                  {otherFolders.map((folder) => (
                    <li key={folder.folder} data-testid={`other-folder-${folder.folder}`}>
                      <span className="folder-name">{folder.folder}</span>
                      <span className="folder-counts">
                        {messageCount(folder.totalMessages)} ·{" "}
                        {filesMode ? (
                          <>
                            {folder.sentLabelMessages ?? 0} Sent label ·{" "}
                          </>
                        ) : null}
                        {folder.fromMatchMessages} from your addresses
                      </span>
                      <span className="badge badge-muted">
                        {filesMode || mboxMode
                          ? "No Sent candidates"
                          : thunderbirdMode
                            ? "Not a Sent mbox"
                            : "Not a Sent folder"}
                      </span>
                    </li>
                  ))}
                </ul>
              </div>
            ) : null}
          </section>
        )}

        <label className="confirm-check card">
          <input
            type="checkbox"
            checked={confirmed}
            disabled={busy !== null}
            onChange={(event) => {
              setConfirmed(event.target.checked);
              setError(null);
            }}
          />
          <span>
            I confirm these messages are my Sent mail from my configured addresses.
          </span>
        </label>

        <SourceErrorAlert error={error} />

        <div className="add-source-actions">
          <button
            type="button"
            className="secondary-button"
            onClick={() => {
              setError(null);
              if (reimportSource) {
                const flow = sourceTypeFlow(reimportSource.type);
                flow?.cancelPreview?.(api, reimportSource);
              }
              setPreview(null);
              setSelected({});
              setConfirmed(false);
              setStep("form");
            }}
            disabled={busy !== null}
          >
            Back
          </button>
          <button
            type="button"
            className="primary-button"
            onClick={() => void handleImport()}
            disabled={!canConfirm}
            aria-busy={busy === "import"}
          >
            {busy === "import" ? (
              <>
                <span className="spinner" aria-hidden="true" />
                Importing…
              </>
            ) : (
              "Confirm and import"
            )}
          </button>
        </div>
      </div>
    );
  }

  if (step === "result" && result) {
    const skipEntries = Object.entries(result.result.skipReasons).filter(
      ([, count]) => count > 0,
    );
    const dropEntries = Object.entries(result.result.dropReasons).filter(
      ([, count]) => count > 0,
    );
    const originalNote =
      (selectedType ? sourceTypeFlow(selectedType.id)?.originalNote : undefined) ??
      "The original export was not modified.";
    return (
      <div className="add-source" data-testid="add-source">
        <header className="add-source-head">
          <p className="eyebrow">Sent mail import</p>
          <h2>Import complete</h2>
          <p>
            {reimporting ? (
              <>
                Import again replaced the imported sent mail for this mail import. Your previous
                imported mail was replaced only after this import succeeded.
              </>
            ) : (
              <>Your sent mail is imported and stays on this PC.</>
            )}
          </p>
        </header>

        <section className="card import-result" data-testid="import-result">
          <div className="result-heading">
            <span className="status-mark status-mark-success" aria-hidden="true" />
            <div>
              <p className="eyebrow">Import complete</p>
              <h3>{result.label}</h3>
            </div>
          </div>

          <dl className="metrics-grid">
            <div className="metric">
              <dt>Imported</dt>
              <dd data-testid="result-imported">{result.result.imported}</dd>
            </div>
            <div className="metric">
              <dt>Skipped</dt>
              <dd data-testid="result-skipped">{result.result.skipped}</dd>
            </div>
            <div className="metric">
              <dt>Dropped</dt>
              <dd data-testid="result-dropped">{result.result.dropped}</dd>
            </div>
          </dl>

          {skipEntries.length > 0 ? (
            <div className="result-reasons" data-testid="skip-reasons">
              <p className="field-label">Skipped</p>
              <ul>
                {skipEntries.map(([reason, count]) => (
                  <li key={reason}>
                    {SKIP_REASON_LABELS[reason] ?? reason}: {count}
                  </li>
                ))}
              </ul>
            </div>
          ) : null}

          {dropEntries.length > 0 ? (
            <div className="result-reasons" data-testid="drop-reasons">
              <p className="field-label">Dropped</p>
              <ul>
                {dropEntries.map(([reason, count]) => (
                  <li key={reason}>
                    {DROP_REASON_LABELS[reason] ?? reason}: {count}
                  </li>
                ))}
              </ul>
            </div>
          ) : null}

          <dl className="source-facts">
            <div>
              <dt>
                {selectedType && sourceTypeFlow(selectedType.id)?.selectionLabel
                  ? sourceTypeFlow(selectedType.id)?.selectionLabel
                  : selectedType &&
                      sourceTypeFlow(selectedType.id)?.previewKind === "mbox"
                    ? "Files"
                    : selectedType &&
                        sourceTypeFlow(selectedType.id)?.previewKind === "files"
                      ? "Entries"
                      : "Folders"}
              </dt>
              <dd>{result.result.folders.join(", ")}</dd>
            </div>
          </dl>

          <DetailsDisclosure summary="Technical details" testId="import-result-details">
            <dl className="source-facts">
              <div>
                <dt>Mail import ID</dt>
                <dd>
                  <code>{result.result.sourceId}</code>
                </dd>
              </div>
              <div>
                <dt>Imported mail folder</dt>
                <dd>
                  <code>{result.result.emlDirectory}</code>
                </dd>
              </div>
              <div>
                <dt>Import log file</dt>
                <dd>
                  <code>{result.result.manifestPath}</code>
                </dd>
              </div>
            </dl>
          </DetailsDisclosure>

          <p className="result-meta">
            {originalNote}
            {reimporting
              ? " The previous imported mail was replaced only after this import succeeded."
              : ""}
          </p>
        </section>

        <div className="add-source-actions">
          {reimporting ? null : (
            <button type="button" className="secondary-button" onClick={resetFlow}>
              Add another mail import
            </button>
          )}
          <button type="button" className="primary-button" onClick={onClose}>
            Done
          </button>
        </div>
      </div>
    );
  }

  return null;
}
