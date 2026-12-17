import { useState } from "react";
import type { FormEvent } from "react";

import DetailsDisclosure from "./DetailsDisclosure";
import SourceErrorAlert from "./SourceErrorAlert";
import type { SourceFormStepProps } from "./sourceTypeFlowTypes";

export const MBOX_FILE_FILTERS = [
  { name: "MBOX export", extensions: ["mbox"] },
];

const PICK_ERROR_MESSAGE =
  "The file picker could not be opened. Enter the path manually.";

/**
 * Form slot for the generic MBOX file Source Type: accepts one or more .mbox
 * files or a folder of .mbox files, with native picker actions or an
 * editable/pasteable path fallback (one path per line). Import again reuses
 * this same step for a fresh selection.
 */
export default function MboxFileForm({
  mode,
  existingSource,
  label,
  onLabelChange,
  values,
  onValueChange,
  picker,
  busy,
  error,
  onError,
  onBack,
  onSubmit,
}: SourceFormStepProps) {
  const [picking, setPicking] = useState<"file" | "files" | "folder" | null>(null);
  const reimporting = mode === "reimport";
  const locked = busy !== null || picking !== null;

  function handleSubmit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    onSubmit();
  }

  async function handlePick(kind: "file" | "files" | "folder") {
    if (locked) {
      return;
    }
    setPicking(kind);
    try {
      if (kind === "folder") {
        const picked = await picker.pickFolder({ title: "Choose MBOX folder" });
        if (picked !== null && picked !== "") {
          onValueChange("mboxPaths", picked);
        }
      } else if (kind === "files" && picker.pickFiles) {
        const picked = await picker.pickFiles({
          title: "Choose MBOX files",
          filters: MBOX_FILE_FILTERS,
          multiple: true,
        });
        if (picked.length > 0) {
          onValueChange("mboxPaths", picked.join("\n"));
        }
      } else {
        const picked = await picker.pickFile({
          title: "Choose MBOX file",
          filters: MBOX_FILE_FILTERS,
        });
        if (picked !== null && picked !== "") {
          onValueChange("mboxPaths", picked);
        }
      }
    } catch {
      onError(PICK_ERROR_MESSAGE);
    } finally {
      setPicking(null);
    }
  }

  return (
    <div className="add-source" data-testid="add-source">
      <header className="add-source-head">
        <p className="eyebrow">File export</p>
        <h2>{reimporting ? "Import again" : "Add MBOX file"}</h2>
        <p>
          {reimporting ? (
            <>
              Choose fresh <code>.mbox</code> files or a folder for this mail import. Your
              previous imported mail stays in place until the new import succeeds; original{" "}
              <code>.mbox</code> files are not modified.
            </>
          ) : (
            <>
              Export Sent mail as standard <code>.mbox</code> files from Apple Mail,
              Thunderbird, or another mail tool. The App reads the export and imports messages
              from your addresses; original <code>.mbox</code> files are not modified.
            </>
          )}
        </p>
        {reimporting && existingSource ? (
          <>
            <p className="setup-hint">
              Updating {existingSource.label} · <span>{existingSource.typeLabel}</span>
            </p>
            <DetailsDisclosure summary="Show details" testId="existing-source-details">
              <p>
                Mail import ID: <code>{existingSource.sourceId}</code>
              </p>
            </DetailsDisclosure>
          </>
        ) : null}
      </header>

      <section className="card outlook-steps" aria-labelledby="mbox-export-steps">
        <h3 id="mbox-export-steps">Export Sent mail as .mbox files</h3>
        <ol>
          <li>
            In Apple Mail, Thunderbird, or another mail tool, select the Sent mailbox and
            export it as a standard .mbox file (Thunderbird mbox exports and generic
            .mbox tools work too).
          </li>
          <li>
            If the export is split into multiple parts, select all .mbox files together or
            choose the folder that contains them; folders are scanned for .mbox files.
          </li>
          <li>
            Enter a source name and choose one or more .mbox files or a folder below. Only
            Sent-named .mbox files become candidates, and the original files are not
            modified.
          </li>
        </ol>
      </section>

      <form className="card outlook-form" onSubmit={handleSubmit} noValidate>
        <div className="setup-field">
          <label htmlFor="source-label">Mail import name</label>
          <input
            id="source-label"
            className="text-input"
            type="text"
            value={label}
            onChange={(event) => onLabelChange(event.target.value)}
            placeholder="e.g. Apple Mail export"
            autoComplete="off"
            disabled={busy !== null}
          />
        </div>
        <div className="setup-field">
          <label htmlFor="mbox-paths">MBOX files or folder</label>
          <textarea
            id="mbox-paths"
            className="text-input path-textarea"
            rows={2}
            dir="auto"
            value={values.mboxPaths ?? ""}
            onChange={(event) => onValueChange("mboxPaths", event.target.value)}
            placeholder="C:\\Users\\you\\Documents\\Sent.mbox"
            autoComplete="off"
            spellCheck={false}
            disabled={locked}
          />
          <div className="path-input-row gmail-path-actions">
            <button
              type="button"
              className="secondary-button"
              onClick={() => void handlePick("file")}
              disabled={locked}
            >
              {picking === "file" ? "Choosing…" : "Choose file"}
            </button>
            <button
              type="button"
              className="secondary-button"
              onClick={() => void handlePick("files")}
              disabled={locked}
            >
              {picking === "files" ? "Choosing…" : "Choose files"}
            </button>
            <button
              type="button"
              className="secondary-button"
              onClick={() => void handlePick("folder")}
              disabled={locked}
            >
              {picking === "folder" ? "Choosing…" : "Choose folder"}
            </button>
          </div>
          <p className="setup-hint">
            {reimporting
              ? "Choose fresh .mbox files or a folder to fill this field, or type or paste paths (one per line). The previous imported mail is replaced only after you confirm and the import succeeds."
              : "Choose one or more .mbox files or a folder to fill this field, or type or paste paths (one per line). Only Sent-named .mbox files are previewed; the original export is left untouched."}
          </p>
        </div>

        <SourceErrorAlert error={error} />

        <div className="add-source-actions">
          <button
            type="button"
            className="secondary-button"
            onClick={onBack}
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
                Inspecting MBOX export…
              </>
            ) : (
              "Inspect MBOX files"
            )}
          </button>
        </div>
      </form>
    </div>
  );
}
