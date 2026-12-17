import { useState } from "react";
import type { FormEvent, ReactNode } from "react";

import DetailsDisclosure from "./DetailsDisclosure";
import SourceErrorAlert from "./SourceErrorAlert";
import type { SourceFormStepProps } from "./sourceTypeFlowTypes";

export const GMAIL_TAKEOUT_FILE_FILTERS = [
  { name: "Takeout mail export", extensions: ["mbox", "zip", "tgz", "gz"] },
];

const PICK_ERROR_MESSAGE =
  "The file picker could not be opened. Enter the path manually.";

interface GmailTakeoutCopy {
  eyebrow: string;
  heading: string;
  reimportHeading: string;
  intro: ReactNode;
  reimportIntro: ReactNode;
  stepsTitle: string;
  steps: ReactNode[];
  pathHint: string;
  reimportPathHint: string;
}

const GMAIL_TAKEOUT_COPY: GmailTakeoutCopy = {
  eyebrow: "File export",
  heading: "Add Gmail / Google Workspace",
  reimportHeading: "Import again",
  intro: (
    <>
      Export your Gmail or Google Workspace mail with Google Takeout first. The App reads
      your Takeout export and keeps your mail on this PC. Original <code>.mbox</code> files
      and archives are not modified.
    </>
  ),
  reimportIntro: (
    <>
      Choose a fresh Google Takeout export for this mail import. Your previous imported mail
      stays in place until the new import succeeds; original <code>.mbox</code> files and
      archives are not modified.
    </>
  ),
  stepsTitle: "Export mail with Google Takeout",
  steps: [
    "Open Google Takeout (takeout.google.com), choose Takeout → Mail, and select the Sent label or all mail.",
    "Create the export and download the archive. Split exports may contain multiple .mbox parts or per-label .mbox files.",
    "Download and unzip/extract the archive, or keep the .zip or .tgz archive and choose it below. You can also choose a folder of .mbox files.",
  ],
  pathHint:
    "Choose a .mbox file, .zip/.tgz archive, or folder, or type or paste paths (one per line). The original export is left untouched.",
  reimportPathHint:
    "Choose a fresh .mbox file, .zip/.tgz archive, or folder, or type or paste paths (one per line). The previous imported mail is replaced only after you confirm and the import succeeds.",
};

export interface GmailTakeoutFormProps extends SourceFormStepProps {}

export default function GmailTakeoutForm({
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
}: GmailTakeoutFormProps) {
  const [picking, setPicking] = useState<"file" | "files" | "folder" | null>(null);
  const reimporting = mode === "reimport";
  const headingId = "gmail-takeout-steps";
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
        const picked = await picker.pickFolder({ title: "Choose Takeout mail folder" });
        if (picked !== null && picked !== "") {
          onValueChange("gmailPaths", picked);
        }
      } else if (kind === "files" && picker.pickFiles) {
        const picked = await picker.pickFiles({
          title: "Choose Takeout mail exports",
          filters: GMAIL_TAKEOUT_FILE_FILTERS,
          multiple: true,
        });
        if (picked.length > 0) {
          onValueChange("gmailPaths", picked.join("\n"));
        }
      } else {
        const picked = await picker.pickFile({
          title: "Choose Takeout mail export",
          filters: GMAIL_TAKEOUT_FILE_FILTERS,
        });
        if (picked !== null && picked !== "") {
          onValueChange("gmailPaths", picked);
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
        <p className="eyebrow">{GMAIL_TAKEOUT_COPY.eyebrow}</p>
        <h2>{reimporting ? GMAIL_TAKEOUT_COPY.reimportHeading : GMAIL_TAKEOUT_COPY.heading}</h2>
        <p>{reimporting ? GMAIL_TAKEOUT_COPY.reimportIntro : GMAIL_TAKEOUT_COPY.intro}</p>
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

      <section className="card outlook-steps" aria-labelledby={headingId}>
        <h3 id={headingId}>{GMAIL_TAKEOUT_COPY.stepsTitle}</h3>
        <ol>
          {GMAIL_TAKEOUT_COPY.steps.map((step, index) => (
            <li key={index}>{step}</li>
          ))}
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
            placeholder="e.g. Work Gmail"
            autoComplete="off"
            disabled={busy !== null}
          />
        </div>
        <div className="setup-field">
          <label htmlFor="gmail-paths">Takeout export, archive, or folder</label>
          <textarea
            id="gmail-paths"
            className="text-input path-textarea"
            rows={2}
            dir="auto"
            value={values.gmailPaths ?? ""}
            onChange={(event) => onValueChange("gmailPaths", event.target.value)}
            placeholder="C:\\Users\\you\\Downloads\\Takeout\\Mail\\Sent.mbox"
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
            {reimporting ? GMAIL_TAKEOUT_COPY.reimportPathHint : GMAIL_TAKEOUT_COPY.pathHint}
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
                Inspecting Takeout export…
              </>
            ) : (
              "Inspect Takeout export"
            )}
          </button>
        </div>
      </form>
    </div>
  );
}
