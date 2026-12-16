import type { FormEvent } from "react";

import {
  IMAP_PRESETS,
  getImapPreset,
  isImapCustomPreset,
} from "./imapPresets";
import MaskedSecretInput from "./MaskedSecretInput";
import SourceErrorAlert from "./SourceErrorAlert";
import type { SourceFormStepProps } from "./sourceTypeFlowTypes";

export interface ImapSourceFormProps extends SourceFormStepProps {
  variant: "add" | "reimport";
}

export default function ImapSourceForm({
  variant,
  existingSource,
  label,
  onLabelChange,
  values,
  onValueChange,
  busy,
  error,
  onBack,
  onSubmit,
}: ImapSourceFormProps) {
  const reimporting = variant === "reimport";
  const preset = getImapPreset(values.preset);
  const custom = isImapCustomPreset(preset.id);
  const headingId = reimporting ? "imap-reimport-steps" : "imap-add-steps";

  function handleSubmit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    onSubmit();
  }

  return (
    <div
      className="add-source"
      data-testid={reimporting ? "imap-reimport-form" : "imap-add-form"}
    >
      <header className="add-source-head">
        <p className="eyebrow">IMAP (read-only)</p>
        <h2>{reimporting ? "Import again" : "Add IMAP (read-only) source"}</h2>
        {reimporting ? (
          <>
            <p>
              Import again reuses the saved connection profile in the Private
              Zone and the app password in Windows Credential Manager, then
              checks your Sent folders read-only. Enter a new app password only
              if the saved one is missing or was rejected.
            </p>
            {existingSource ? (
              <p className="setup-hint">
                Existing source id <code>{existingSource.sourceId}</code> ·{" "}
                {existingSource.typeLabel}
              </p>
            ) : null}
          </>
        ) : (
          <p>
            Connect read-only to the Sent folders your mail server reports with
            the <code>\Sent</code> special-use flag. Your app password is stored
            only in Windows Credential Manager; your non-secret connection
            profile stays in the Private Zone. No message flags, folders, or
            mail are changed.
          </p>
        )}
      </header>

      {reimporting ? (
        <section
          className="card outlook-steps"
          aria-labelledby={headingId}
          data-testid="imap-reimport-instructions"
        >
          <h3 id={headingId}>Stored connection profile</h3>
          <p data-testid="imap-reimport-saved-status">
            {existingSource?.credentialsSaved === false
              ? "No saved app password was found for this source. Enter a new app password below to reconnect."
              : "The saved connection profile (server, port, TLS mode, and username) and app password are reused. A new app password is saved before the import runs."}
          </p>
          <p className="setup-hint">
            The mailbox is read with <code>EXAMINE</code> and{" "}
            <code>BODY.PEEK[]</code> only; messages, flags, folders, and labels
            are never changed.
          </p>
        </section>
      ) : (
        <section
          className="card outlook-steps"
          aria-labelledby={headingId}
          data-testid="imap-instructions"
        >
          <h3 id={headingId}>Choose a preset and app password</h3>
          <p data-testid="imap-preset-server-line">
            {preset.id === "custom"
              ? "Custom server: enter the host, port, and TLS mode below."
              : `${preset.label}: ${preset.serverLine} · certificate verification always on`}
          </p>
          <ul>
            {preset.steps.map((step, index) => (
              <li key={index}>{step}</li>
            ))}
          </ul>
          <p className="setup-hint">
            Read-only connection: Sent folders are selected with EXAMINE and
            messages are fetched with BODY.PEEK; flags, folders, and messages
            are never changed.
          </p>
        </section>
      )}

      <form
        className="card outlook-form"
        onSubmit={handleSubmit}
        noValidate
        autoComplete="off"
      >
        <div className="setup-field">
          <label htmlFor="source-label">Source name</label>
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

        {reimporting ? null : (
          <>
            <div className="setup-field">
              <label htmlFor="imap-preset">IMAP preset</label>
              <select
                id="imap-preset"
                className="text-input"
                value={preset.id}
                onChange={(event) => onValueChange("preset", event.target.value)}
                disabled={busy !== null}
              >
                {IMAP_PRESETS.map((item) => (
                  <option key={item.id} value={item.id}>
                    {item.label}
                  </option>
                ))}
              </select>
            </div>

            <div className="setup-field">
              <label htmlFor="imap-host">IMAP server</label>
              <input
                id="imap-host"
                className="text-input"
                type="text"
                value={custom ? (values.host ?? "") : preset.host}
                onChange={(event) => onValueChange("host", event.target.value)}
                placeholder="imap.example.com"
                autoComplete="off"
                readOnly={!custom}
                disabled={busy !== null || !custom}
              />
            </div>

            <div className="setup-field">
              <label htmlFor="imap-port">Port</label>
              <input
                id="imap-port"
                className="text-input"
                type="text"
                inputMode="numeric"
                value={custom ? (values.port ?? "993") : String(preset.port)}
                onChange={(event) => onValueChange("port", event.target.value)}
                autoComplete="off"
                readOnly={!custom}
                disabled={busy !== null || !custom}
              />
            </div>

            <div className="setup-field">
              <label htmlFor="imap-security">Connection security</label>
              <select
                id="imap-security"
                className="text-input"
                value={
                  custom ? (values.security === "starttls" ? "starttls" : "tls") : preset.security
                }
                onChange={(event) =>
                  onValueChange("security", event.target.value)
                }
                disabled={busy !== null || !custom}
              >
                <option value="tls">Implicit TLS</option>
                <option value="starttls">STARTTLS</option>
              </select>
            </div>

            <p className="setup-hint" data-testid="imap-tls-note">
              TLS certificate verification is always on. There is no option to
              skip certificate checks.
            </p>

            <div className="setup-field">
              <label htmlFor="imap-username">IMAP username</label>
              <input
                id="imap-username"
                className="text-input"
                type="text"
                value={values.username ?? ""}
                onChange={(event) =>
                  onValueChange("username", event.target.value)
                }
                placeholder="you@example.com"
                autoComplete="username"
                disabled={busy !== null}
              />
              <p className="setup-hint">
                Usually your full email address for this mailbox.
              </p>
            </div>

            <div className="setup-field">
              <label htmlFor="imap-password">App password</label>
              <MaskedSecretInput
                id="imap-password"
                className="text-input"
                value={values.password ?? ""}
                onChange={(event) =>
                  onValueChange("password", event.target.value)
                }
                placeholder="App password"
                autoComplete="new-password"
                spellCheck={false}
                disabled={busy !== null}
              />
              <p className="setup-hint">
                Masked and stored only in Windows Credential Manager. It is
                never shown again or written to the Workspace.
              </p>
            </div>
          </>
        )}

        {reimporting ? (
          <div className="setup-field">
            <label htmlFor="imap-new-password">
              New app password (optional)
            </label>
            <MaskedSecretInput
              id="imap-new-password"
              className="text-input"
              value={values.password ?? ""}
              onChange={(event) =>
                onValueChange("password", event.target.value)
              }
              placeholder="Leave blank to reuse saved credentials"
              autoComplete="new-password"
              spellCheck={false}
              disabled={busy !== null}
            />
            <p className="setup-hint">
              Leave blank to reuse the saved app password. A new password is
              saved to Windows Credential Manager before the import runs.
            </p>
          </div>
        ) : null}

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
                Checking Sent folders…
              </>
            ) : (
              "Check Sent folders"
            )}
          </button>
        </div>
      </form>
    </div>
  );
}
