import { useEffect, useState } from "react";
import type { FormEvent } from "react";

import DetailsDisclosure from "./DetailsDisclosure";
import SourceErrorAlert from "./SourceErrorAlert";
import type { SourceFormStepProps } from "./sourceTypeFlowTypes";
import type { ThunderbirdDiscovery } from "./types";

const PICK_ERROR_MESSAGE =
  "The file picker could not be opened. Enter the path manually.";

const DISCOVERY_ERROR_MESSAGE =
  "Default Thunderbird profiles could not be checked. Browse to a profile folder or mbox below, or type its path.";

/**
 * Form slot for the Thunderbird Source Type: discovers default local
 * Thunderbird profiles (through the injectable Source API seam) and allows
 * browsing to another profile folder/mail folder/mbox or entering a path.
 * Import again reuses this step for a fresh profile or mbox selection.
 */
export default function ThunderbirdForm({
  api,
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
  const [discovering, setDiscovering] = useState(true);
  const [discovery, setDiscovery] = useState<ThunderbirdDiscovery | null>(null);
  const [discoveryError, setDiscoveryError] = useState<string | null>(null);
  const reimporting = mode === "reimport";
  const locked = busy !== null || picking !== null;

  useEffect(() => {
    let active = true;
    setDiscovering(true);
    setDiscovery(null);
    setDiscoveryError(null);
    const discover = api.discoverThunderbirdProfiles;
    if (!discover) {
      setDiscovering(false);
      return;
    }
    discover
      .call(api)
      .then((outcome) => {
        if (active) {
          setDiscovery(outcome);
        }
      })
      .catch(() => {
        if (active) {
          setDiscoveryError(DISCOVERY_ERROR_MESSAGE);
        }
      })
      .finally(() => {
        if (active) {
          setDiscovering(false);
        }
      });
    return () => {
      active = false;
    };
    // Discovery runs once when the step mounts; the injected api object is stable.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [api]);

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
          ? await picker.pickFolder({
              title: "Choose Thunderbird profile or mail folder",
            })
          : await picker.pickFile({ title: "Choose Thunderbird mbox file" });
      if (picked !== null && picked !== "") {
        onValueChange("thunderbirdPath", picked);
      }
    } catch {
      onError(PICK_ERROR_MESSAGE);
    } finally {
      setPicking(null);
    }
  }

  const profiles = discovery?.profiles ?? [];

  return (
    <div className="add-source" data-testid="add-source">
      <header className="add-source-head">
        <p className="eyebrow">File export</p>
        <h2>{reimporting ? "Import again" : "Add Thunderbird"}</h2>
        <p>
          {reimporting ? (
            <>
              Choose a fresh Thunderbird profile folder, mail folder, or plain mbox file for
              this mail import. Close Thunderbird first; your previous imported mail stays in
              place until the new import succeeds, and the original profile is not modified.
            </>
          ) : (
            <>
              Import Sent mail from a local Thunderbird profile folder or plain mbox file.
              Close Thunderbird before importing; the App only reads plain local mbox files
              and never changes your Thunderbird profile.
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

      <section className="card outlook-steps" aria-labelledby="thunderbird-steps">
        <h3 id="thunderbird-steps">Prepare Thunderbird Sent mail</h3>
        <ol>
          <li>
            Close Thunderbird before importing so its mailbox files are not being written
            while the App reads them.
          </li>
          <li>
            The App checks the default local Thunderbird profile locations on this PC
            (Profiles.ini and the Profiles folder) and lists Sent-named mbox files such as
            Sent and Sent Items.
          </li>
          <li>
            To use another Thunderbird profile, choose a profile folder, mail folder, or a
            plain local mbox file below, or type or paste its path. Only plain local mbox
            files are read; profile passwords and password stores are not opened or
            decrypted.
          </li>
        </ol>
      </section>

      <section
        className="card outlook-steps"
        aria-labelledby="thunderbird-discovery-title"
        data-testid="thunderbird-discovery"
      >
        <h3 id="thunderbird-discovery-title">Detected Thunderbird profiles</h3>
        {discovering ? (
          <p role="status">Checking default Thunderbird profiles…</p>
        ) : null}
        {discoveryError ? (
          <p role="alert" data-testid="thunderbird-discovery-error">
            {discoveryError}
          </p>
        ) : null}
        {discovery?.problem ? (
          <p role="alert" data-testid="thunderbird-discovery-problem">
            {discovery.problem}
          </p>
        ) : null}
        {!discovering && profiles.length > 0 ? (
          <ul className="preview-folders">
            {profiles.map((profile, index) => (
              <li
                key={profile.profilePath}
                className="preview-folder"
                data-testid={`thunderbird-profile-${index}`}
              >
                <span className="folder-name">{profile.name}</span>
                {profile.isDefault ? (
                  <span className="badge badge-sent">Default profile</span>
                ) : null}
                <DetailsDisclosure
                  summary="Show details"
                  testId={`thunderbird-profile-details-${index}`}
                >
                  <span className="folder-counts">
                    <code>{profile.profilePath}</code>
                  </span>
                </DetailsDisclosure>
                <button
                  type="button"
                  className="secondary-button"
                  onClick={() => onValueChange("thunderbirdPath", profile.profilePath)}
                  disabled={locked}
                >
                  Use this profile
                </button>
              </li>
            ))}
          </ul>
        ) : null}
        {!discovering &&
        !discoveryError &&
        !discovery?.problem &&
        profiles.length === 0 ? (
          <p data-testid="thunderbird-no-profiles">
            No default Thunderbird profiles were found. Browse to a profile folder or mbox
            below, or type its path.
          </p>
        ) : null}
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
            placeholder="e.g. Work Thunderbird"
            autoComplete="off"
            disabled={busy !== null}
          />
        </div>
        <div className="setup-field">
          <label htmlFor="thunderbird-path">
            Thunderbird profile folder, mail folder, or mbox file
          </label>
          <input
            id="thunderbird-path"
            className="text-input"
            type="text"
            dir="auto"
            value={values.thunderbirdPath ?? ""}
            onChange={(event) => onValueChange("thunderbirdPath", event.target.value)}
            placeholder="C:\\Users\\you\\AppData\\Roaming\\Thunderbird\\Profiles\\xxxx.default-release or C:\\Mail\\Sent"
            autoComplete="off"
            spellCheck={false}
            disabled={locked}
          />
          <div className="path-input-row thunderbird-path-actions">
            <button
              type="button"
              className="secondary-button"
              onClick={() => void handlePick("folder")}
              disabled={locked}
            >
              {picking === "folder" ? "Choosing…" : "Choose profile or folder"}
            </button>
            <button
              type="button"
              className="secondary-button"
              onClick={() => void handlePick("file")}
              disabled={locked}
            >
              {picking === "file" ? "Choosing…" : "Choose mbox file"}
            </button>
          </div>
          <p className="setup-hint">
            {reimporting
              ? "Choose a fresh profile folder or mbox file to fill this field, or type or paste its path. The previous imported mail is replaced only after you confirm and the import succeeds."
              : "Choose a profile folder or mbox file to fill this field, or type or paste its path. Close Thunderbird first; the original profile is not modified."}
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
                Inspecting Thunderbird mail…
              </>
            ) : (
              "Inspect Thunderbird mail"
            )}
          </button>
        </div>
      </form>
    </div>
  );
}
