import type { FormEvent, ReactNode } from "react";

import DetailsDisclosure from "./DetailsDisclosure";
import SourceErrorAlert from "./SourceErrorAlert";
import SourcePathField from "./SourcePathField";
import type { SourceFormStepProps } from "./sourceTypeFlowTypes";

const PST_FILE_FILTERS = [{ name: "Outlook Data File", extensions: ["pst"] }];

export type OutlookPstVariant = "classic" | "new";

interface OutlookPstCopy {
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

const OUTLOOK_PST_COPY: Record<OutlookPstVariant, OutlookPstCopy> = {
  classic: {
    eyebrow: "File export",
    heading: "Add Outlook (classic desktop)",
    reimportHeading: "Import again",
    intro: (
      <>
        Export Sent Items from classic Outlook first. The App reads your exported file and
        keeps your mail on this PC. The original .pst file is not modified.
      </>
    ),
    reimportIntro: (
      <>
        Choose a fresh classic Outlook export for this mail import. Your previous imported mail
        stays in place until the new import succeeds; the original .pst file is not modified.
      </>
    ),
    stepsTitle: "Export Sent Items to a .pst file",
    steps: [
      "In Outlook classic, open File > Open & Export > Import/Export.",
      "Choose Export to a file, then Outlook Data File (.pst).",
      "Select the Sent Items folder (include subfolders if you use them).",
      "Finish the export, then enter the name and exported .pst path below.",
    ],
    pathHint:
      "Choose a .pst file to fill this field, or type or paste its path. The original export is left untouched.",
    reimportPathHint:
      "Choose a fresh .pst file to fill this field, or type or paste its path. The previous imported mail is replaced only after you confirm and the import succeeds.",
  },
  new: {
    eyebrow: "File export",
    heading: "Add Outlook (new for Windows)",
    reimportHeading: "Import again",
    intro: (
      <>
        Export Sent mail from new Outlook first. The App reads your mail-only exported file
        and keeps your mail on this PC. The original .pst file is not modified.
      </>
    ),
    reimportIntro: (
      <>
        Choose a fresh new Outlook export for this mail import. Your previous imported mail
        stays in place until the new import succeeds; the original .pst file is not modified.
      </>
    ),
    stepsTitle: "Export mail to a .pst file in new Outlook",
    steps: [
      "In Outlook (new for Windows), open Settings → Files → Export → Get started.",
      "Choose the mail-only .pst export. Calendar and contacts are not included in this export.",
      "Wait for the export to finish, then enter the name and exported .pst path below.",
    ],
    pathHint:
      "Choose a .pst file to fill this field, or type or paste its path. The original export is left untouched.",
    reimportPathHint:
      "Choose a fresh .pst file to fill this field, or type or paste its path. The previous imported mail is replaced only after you confirm and the import succeeds.",
  },
};

export interface OutlookPstFormProps extends SourceFormStepProps {
  variant: OutlookPstVariant;
}

export default function OutlookPstForm({
  variant,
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
}: OutlookPstFormProps) {
  const copy = OUTLOOK_PST_COPY[variant];
  const headingId = `outlook-export-steps-${variant}`;
  const reimporting = mode === "reimport";

  function handleSubmit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    onSubmit();
  }

  return (
    <div className="add-source" data-testid="add-source">
      <header className="add-source-head">
        <p className="eyebrow">{copy.eyebrow}</p>
        <h2>{reimporting ? copy.reimportHeading : copy.heading}</h2>
        <p>{reimporting ? copy.reimportIntro : copy.intro}</p>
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
        <h3 id={headingId}>{copy.stepsTitle}</h3>
        <ol>
          {copy.steps.map((step, index) => (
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
            placeholder="e.g. Work Outlook"
            autoComplete="off"
            disabled={busy !== null}
          />
        </div>
        <SourcePathField
          id="pst-path"
          label="Exported PST file"
          value={values.pstPath ?? ""}
          onChange={(value) => onValueChange("pstPath", value)}
          picker={picker}
          placeholder="C:\\Users\\you\\Documents\\Outlook Files\\Sent Items.pst"
          pickerTitle="Choose exported PST file"
          filters={PST_FILE_FILTERS}
          disabled={busy !== null}
          onPickError={onError}
          hint={reimporting ? copy.reimportPathHint : copy.pathHint}
        />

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
