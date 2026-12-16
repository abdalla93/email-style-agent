import { useState } from "react";
import type { FormEvent } from "react";

import type { SourceApi } from "./sourceApi";
import type { SourcePicker } from "./sourcePicker";
import type {
  PstImportResult,
  PstPreview,
  SourceErrorCode,
  SourceProviderOption,
  SourceView,
  SourcesView,
} from "./types";
import SourcePathField from "./SourcePathField";

type Step = "providers" | "outlook" | "folders" | "result";

const PST_FILE_FILTERS = [{ name: "Outlook Data File", extensions: ["pst"] }];

interface FlowError {
  code?: SourceErrorCode | "form";
  title?: string;
  message: string;
  hint?: string;
}

const SKIP_REASON_LABELS: Record<string, string> = {
  from_mismatch: "From address did not match your configured addresses",
};

const DROP_REASON_LABELS: Record<string, string> = {
  no_body: "No plain, HTML, or attachment content",
  conversion_failed: "Conversion failed",
  message_unreadable: "Message could not be read",
};

function errorMessage(error: unknown): string {
  if (typeof error === "string") {
    return error;
  }
  if (error instanceof Error) {
    return error.message;
  }
  return String(error);
}

function messageCount(count: number): string {
  return `${count.toLocaleString("en-US")} ${count === 1 ? "message" : "messages"}`;
}

export interface AddSourceProps {
  api: SourceApi;
  picker: SourcePicker;
  providers: SourceProviderOption[];
  onViewChange: (view: SourcesView) => void;
  onClose: () => void;
}

export default function AddSource({
  api,
  picker,
  providers,
  onViewChange,
  onClose,
}: AddSourceProps) {
  const [step, setStep] = useState<Step>("providers");
  const [label, setLabel] = useState("");
  const [pstPath, setPstPath] = useState("");
  const [preview, setPreview] = useState<PstPreview | null>(null);
  const [selected, setSelected] = useState<Record<string, boolean>>({});
  const [confirmed, setConfirmed] = useState(false);
  const [pendingSource, setPendingSource] = useState<SourceView | null>(null);
  const [busy, setBusy] = useState<"preview" | "import" | null>(null);
  const [error, setError] = useState<FlowError | null>(null);
  const [result, setResult] = useState<{ result: PstImportResult; label: string } | null>(
    null,
  );

  function resetFlow() {
    setStep("providers");
    setLabel("");
    setPstPath("");
    setPreview(null);
    setSelected({});
    setConfirmed(false);
    setPendingSource(null);
    setBusy(null);
    setError(null);
    setResult(null);
  }

  async function handlePreview(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (busy) {
      return;
    }
    const trimmedLabel = label.trim();
    const trimmedPath = pstPath.trim();
    if (!trimmedLabel) {
      setError({ code: "form", message: "Enter a name for this source." });
      return;
    }
    if (!trimmedPath) {
      setError({ code: "form", message: "Enter the path to your exported .pst file." });
      return;
    }
    setBusy("preview");
    setError(null);
    try {
      const outcome = await api.previewPst(trimmedPath);
      if (outcome.kind === "ready") {
        const nextSelected: Record<string, boolean> = {};
        for (const folder of outcome.preview.folders) {
          if (folder.candidate && folder.totalMessages > 0) {
            nextSelected[folder.folder] = true;
          }
        }
        setPreview(outcome.preview);
        setSelected(nextSelected);
        setConfirmed(false);
        setPendingSource(null);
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
    if (busy || !preview) {
      return;
    }
    const selectedFolders = preview.folders
      .filter(
        (folder) => folder.candidate && selected[folder.folder] && folder.totalMessages > 0,
      )
      .map((folder) => folder.folder);
    if (selectedFolders.length === 0) {
      setError({ code: "form", message: "Select at least one Sent folder to import." });
      return;
    }
    setBusy("import");
    setError(null);
    try {
      let source = pendingSource;
      if (!source) {
        const addOutcome = await api.addSource("outlook_pst", label.trim());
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
      const outcome = await api.importPst(source.sourceId, pstPath.trim(), selectedFolders);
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
      setResult({ result: outcome.result, label: label.trim() });
      setStep("result");
    } catch (importFailure: unknown) {
      setError({ code: "form", message: errorMessage(importFailure) });
    } finally {
      setBusy(null);
    }
  }

  function renderError() {
    if (!error) {
      return null;
    }
    return (
      <div
        className="card source-error"
        role="alert"
        data-testid="source-error"
        data-error-code={error.code ?? "form"}
      >
        {error.title ? <h3>{error.title}</h3> : null}
        <p>{error.message}</p>
        {error.hint ? <p className="source-error-hint">{error.hint}</p> : null}
      </div>
    );
  }

  if (step === "providers") {
    return (
      <div className="add-source" data-testid="add-source">
        <header className="add-source-head">
          <h2>Add a source</h2>
          <p>
            Choose where your sent mail comes from. Outlook (classic desktop) is available now;
            other Source Types are coming later.
          </p>
        </header>
        <ul className="provider-list">
          {providers.map((provider) => (
            <li
              key={provider.id}
              className={`card provider-card${provider.available ? "" : " provider-card-soon"}`}
              data-testid={`provider-${provider.id}`}
            >
              <div className="provider-copy">
                <h3>{provider.label}</h3>
                <p>{provider.description}</p>
              </div>
              {provider.available ? (
                <button
                  type="button"
                  className="primary-button"
                  onClick={() => {
                    setError(null);
                    setStep("outlook");
                  }}
                >
                  Add Outlook source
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
          ))}
        </ul>
        <div className="add-source-actions">
          <button type="button" className="secondary-button" onClick={onClose}>
            Back to sources
          </button>
        </div>
      </div>
    );
  }

  if (step === "outlook") {
    return (
      <div className="add-source" data-testid="add-source">
        <header className="add-source-head">
          <p className="eyebrow">Outlook (classic desktop)</p>
          <h2>Add Outlook source</h2>
          <p>
            Export Sent Items from classic Outlook first. The App reads your exported file and
            writes <code>.eml</code> copies into the Private Zone. The original .pst file is not
            modified.
          </p>
        </header>

        <section className="card outlook-steps" aria-labelledby="outlook-export-steps">
          <h3 id="outlook-export-steps">Export Sent Items to a .pst file</h3>
          <ol>
            <li>In Outlook classic, open File &gt; Open &amp; Export &gt; Import/Export.</li>
            <li>Choose Export to a file, then Outlook Data File (.pst).</li>
            <li>Select the Sent Items folder (include subfolders if you use them).</li>
            <li>Finish the export, then enter the name and exported .pst path below.</li>
          </ol>
        </section>

        <form className="card outlook-form" onSubmit={handlePreview} noValidate>
          <div className="setup-field">
            <label htmlFor="source-label">Source name</label>
            <input
              id="source-label"
              className="text-input"
              type="text"
              value={label}
              onChange={(event) => {
                setLabel(event.target.value);
                setError(null);
              }}
              placeholder="e.g. Work Outlook"
              autoComplete="off"
              disabled={busy !== null}
            />
          </div>
          <SourcePathField
            id="pst-path"
            label="Exported PST file"
            value={pstPath}
            onChange={(value) => {
              setPstPath(value);
              setError(null);
            }}
            picker={picker}
            placeholder="C:\\Users\\you\\Documents\\Outlook Files\\Sent Items.pst"
            pickerTitle="Choose exported PST file"
            filters={PST_FILE_FILTERS}
            disabled={busy !== null}
            onPickError={(message) => setError({ code: "form", message })}
            hint="Choose a .pst file to fill this field, or type or paste its path. The original export is left untouched."
          />

          {renderError()}

          <div className="add-source-actions">
            <button
              type="button"
              className="secondary-button"
              onClick={() => {
                setError(null);
                setStep("providers");
              }}
              disabled={busy !== null}
            >
              Back
            </button>
            <button
              type="submit"
              className="primary-button"
              disabled={busy !== null}
              aria-busy={busy === "preview"}
            >
              {busy === "preview" ? (
                <>
                  <span className="spinner" aria-hidden="true" />
                  Inspecting PST…
                </>
              ) : (
                "Inspect PST"
              )}
            </button>
          </div>
        </form>
      </div>
    );
  }

  if (step === "folders" && preview) {
    const candidateFolders = preview.folders.filter((folder) => folder.candidate);
    const otherFolders = preview.folders.filter((folder) => !folder.candidate);
    const selectedFolders = candidateFolders
      .filter((folder) => selected[folder.folder] && folder.totalMessages > 0)
      .map((folder) => folder.folder);
    const canConfirm =
      busy === null && confirmed && selectedFolders.length > 0;

    return (
      <div className="add-source" data-testid="add-source">
        <header className="add-source-head">
          <p className="eyebrow">Sent verification</p>
          <h2>Confirm Sent mail folders</h2>
          <p>
            Review which folders hold your Sent mail and how many messages come from your
            configured addresses. Nothing is imported until you confirm.
          </p>
        </header>

        <section className="card preview-summary" data-testid="preview-summary">
          <p>
            <strong>{preview.pstFileName}</strong> · {preview.configuredAddressCount} configured
            sending addresses · {preview.candidateFolderCount} Sent folder{" "}
            {preview.candidateFolderCount === 1 ? "candidate" : "candidates"} ·{" "}
            {preview.candidateMessageCount} messages match your addresses.
          </p>
        </section>

        <section className="card preview-folders-card" aria-labelledby="sent-folders-title">
          <h3 id="sent-folders-title">Sent folder candidates</h3>
          {candidateFolders.length === 0 ? (
            <p className="preview-empty">
              No folder named like Sent Items was detected in this PST. Go back and check the
              export, or export Sent Items again.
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
                      disabled={busy !== null || folder.totalMessages === 0}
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
                  <span className="badge badge-sent">Sent folder candidate</span>
                  <span className="folder-counts">
                    {messageCount(folder.totalMessages)} · {folder.fromMatchMessages} from
                    your addresses
                  </span>
                </li>
              ))}
            </ul>
          )}

          {otherFolders.length > 0 ? (
            <div className="preview-other" data-testid="other-folders">
              <h4>Other folders (not imported)</h4>
              <ul>
                {otherFolders.map((folder) => (
                  <li key={folder.folder} data-testid={`other-folder-${folder.folder}`}>
                    <span className="folder-name">{folder.folder}</span>
                    <span className="folder-counts">
                      {messageCount(folder.totalMessages)} · {folder.fromMatchMessages} from
                      your addresses
                    </span>
                    <span className="badge badge-muted">Not a Sent folder</span>
                  </li>
                ))}
              </ul>
            </div>
          ) : null}
        </section>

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

        {renderError()}

        <div className="add-source-actions">
          <button
            type="button"
            className="secondary-button"
            onClick={() => {
              setError(null);
              setPreview(null);
              setSelected({});
              setConfirmed(false);
              setPendingSource(null);
              setStep("outlook");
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
    return (
      <div className="add-source" data-testid="add-source">
        <header className="add-source-head">
          <p className="eyebrow">Sent mail import</p>
          <h2>Import complete</h2>
          <p>
            Sent mail was converted into <code>.eml</code> files in the Private Zone with source
            id <code>{result.result.sourceId}</code>.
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
              <dt>Folders</dt>
              <dd>{result.result.folders.join(", ")}</dd>
            </div>
            <div>
              <dt>Converted mail</dt>
              <dd>
                <code>{result.result.emlDirectory}</code>
              </dd>
            </div>
            <div>
              <dt>Import manifest</dt>
              <dd>
                <code>{result.result.manifestPath}</code>
              </dd>
            </div>
            <div>
              <dt>Source id</dt>
              <dd>
                <code>{result.result.sourceId}</code>
              </dd>
            </div>
          </dl>

          <p className="result-meta">The original .pst file was not modified.</p>
        </section>

        <div className="add-source-actions">
          <button type="button" className="secondary-button" onClick={resetFlow}>
            Add another source
          </button>
          <button type="button" className="primary-button" onClick={onClose}>
            Done
          </button>
        </div>
      </div>
    );
  }

  return null;
}
