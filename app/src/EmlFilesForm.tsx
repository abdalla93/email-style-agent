import { useState } from "react";
import type { FormEvent } from "react";

import DetailsDisclosure from "./DetailsDisclosure";
import SourceErrorAlert from "./SourceErrorAlert";
import type { SourceFormStepProps } from "./sourceTypeFlowTypes";

const ZIP_FILE_FILTERS = [{ name: "ZIP archive", extensions: ["zip"] }];

const PICK_ERROR_MESSAGE =
  "The file picker could not be opened. Enter the path manually.";

/**
 * Form slot for the EML files Source Type: accepts a folder (scanned
 * recursively for .eml files) or a .zip archive, with either native picker
 * actions or an editable/pasteable path fallback. Import again reuses this
 * same step for a fresh folder/zip selection.
 */
export default function EmlFilesForm({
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
  const [picking, setPicking] = useState<"folder" | "file" | null>(null);
  const reimporting = mode === "reimport";
  const locked = busy !== null || picking !== null;

  function handleSubmit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    onSubmit();
  }

  async function handlePick(kind: "folder" | "file") {
    if (locked) {
      return;
    }
    setPicking(kind);
    try {
      const picked =
        kind === "folder"
          ? await picker.pickFolder({ title: "Choose EML files folder" })
          : await picker.pickFile({
              title: "Choose EML .zip archive",
              filters: ZIP_FILE_FILTERS,
            });
      if (picked !== null && picked !== "") {
        onValueChange("emlPath", picked);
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
        <h2>{reimporting ? "Import again" : "Add EML files"}</h2>
        <p>
          {reimporting ? (
            <>
              Choose a fresh .eml folder or .zip archive for this mail import. Your previous
              imported mail stays in place until the new import succeeds; the original files
              are not modified.
            </>
          ) : (
            <>
              Choose a folder of .eml files or a .zip archive exported from Windows
              Mail/People or another mail tool. The App finds .eml files in subfolders and
              imports messages from your addresses; the original files are not modified.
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

      <section className="card outlook-steps" aria-labelledby="eml-export-steps">
        <h3 id="eml-export-steps">Export EML files as a folder or .zip archive</h3>
        <ol>
          <li>
            Collect your sent messages as individual .eml files (for example from Windows
            Mail/People or another mail tool), or use a folder that already contains .eml
            files.
          </li>
          <li>
            Keep the .eml files in a folder (subfolders are scanned recursively) or
            compress that folder into a .zip archive. Non-.eml entries are ignored safely.
          </li>
          <li>
            Enter a source name and choose the folder or .zip archive below. The original
            files are not modified.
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
            placeholder="e.g. Windows Mail export"
            autoComplete="off"
            disabled={busy !== null}
          />
        </div>
        <div className="setup-field">
          <label htmlFor="eml-path">EML folder or .zip archive</label>
          <div className="path-input-row">
            <input
              id="eml-path"
              className="text-input"
              type="text"
              dir="auto"
              value={values.emlPath ?? ""}
              onChange={(event) => onValueChange("emlPath", event.target.value)}
              placeholder="C:\\Users\\you\\Documents\\EML Export or C:\\Users\\you\\Documents\\sent-eml.zip"
              autoComplete="off"
              spellCheck={false}
              disabled={locked}
            />
            <button
              type="button"
              className="secondary-button"
              onClick={() => void handlePick("folder")}
              disabled={locked}
            >
              {picking === "folder" ? "Choosing…" : "Choose folder"}
            </button>
            <button
              type="button"
              className="secondary-button"
              onClick={() => void handlePick("file")}
              disabled={locked}
            >
              {picking === "file" ? "Choosing…" : "Choose .zip file"}
            </button>
          </div>
          <p className="setup-hint">
            {reimporting
              ? "Choose a fresh folder or .zip archive to fill this field, or type or paste its path. The previous imported mail is replaced only after you confirm and the import succeeds."
              : "Choose a folder or .zip archive to fill this field, or type or paste its path. The original files are left untouched."}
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
                Inspecting EML files…
              </>
            ) : (
              "Inspect EML files"
            )}
          </button>
        </div>
      </form>
    </div>
  );
}
