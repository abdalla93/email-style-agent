import { useEffect, useRef, useState } from "react";
import type { FormEvent } from "react";

import { GRAPH_CLIENT_ID_ERROR, normalizeGraphClientId } from "./graphClientId";
import SourceErrorAlert, {
  errorMessage,
  type SourceFlowError,
} from "./SourceErrorAlert";
import type { SourceFormStepProps } from "./sourceTypeFlowTypes";
import type { GraphDeviceCodeInfo } from "./types";

export interface GraphSourceFormProps extends SourceFormStepProps {
  variant: "add" | "reimport";
}

const SIGN_IN_UNAVAILABLE =
  "Microsoft sign-in is not available in this build. Restart the App and try again.";

function expiryNote(expiresInSeconds: number): string {
  const seconds = Number.isFinite(expiresInSeconds) ? Math.max(1, expiresInSeconds) : 900;
  if (seconds < 120) {
    return `Code expires in ${seconds} seconds.`;
  }
  const minutes = Math.max(1, Math.round(seconds / 60));
  return `Code expires in ${minutes} ${minutes === 1 ? "minute" : "minutes"}.`;
}

export default function GraphSourceForm({
  variant,
  api,
  existingSource,
  label,
  onLabelChange,
  values,
  onValueChange,
  busy,
  error,
  onError,
  onBack,
  onSubmit,
}: GraphSourceFormProps) {
  const reimporting = variant === "reimport";
  const [device, setDevice] = useState<GraphDeviceCodeInfo | null>(null);
  const [signing, setSigning] = useState(false);
  const [approvedSignInId, setApprovedSignInIdState] = useState<string>(() =>
    (values.signInId ?? "").trim(),
  );
  const [signInError, setSignInError] = useState<SourceFlowError | null>(null);
  const [copyStatus, setCopyStatus] = useState<string | null>(null);
  const [openStatus, setOpenStatus] = useState<string | null>(null);
  const [cancelStatus, setCancelStatus] = useState<string | null>(null);

  const runRef = useRef(0);
  const timerRef = useRef<number | null>(null);
  const pendingIdRef = useRef<string | null>(null);
  const approvedIdRef = useRef<string | null>(
    (values.signInId ?? "").trim() || null,
  );
  const handoffIdRef = useRef<string | null>(null);
  const headingId = reimporting ? "graph-reimport-steps" : "graph-add-steps";

  function setApprovedSignInId(value: string) {
    const normalized = value.trim();
    approvedIdRef.current = normalized || null;
    setApprovedSignInIdState(normalized);
  }

  function clearTimer() {
    if (timerRef.current !== null) {
      window.clearTimeout(timerRef.current);
      timerRef.current = null;
    }
  }

  useEffect(() => {
    if (error) {
      // A preview/submit error means the form stayed mounted and the approved
      // sign-in was not handed off; re-arm cancellation on unmount.
      handoffIdRef.current = null;
    }
  }, [error]);

  useEffect(() => {
    const apiRef = api;
    return () => {
      runRef.current += 1;
      if (timerRef.current !== null) {
        window.clearTimeout(timerRef.current);
        timerRef.current = null;
      }
      const pending = pendingIdRef.current;
      const approved = approvedIdRef.current;
      const handoff = handoffIdRef.current;
      pendingIdRef.current = null;
      approvedIdRef.current = null;
      handoffIdRef.current = null;
      if (pending && apiRef.cancelGraphSignIn) {
        void apiRef.cancelGraphSignIn(pending).catch(() => undefined);
      } else if (approved && approved !== handoff && apiRef.cancelGraphSignIn) {
        void apiRef.cancelGraphSignIn(approved).catch(() => undefined);
      }
    };
  }, [api]);

  function clearDeviceState() {
    clearTimer();
    pendingIdRef.current = null;
    handoffIdRef.current = null;
    setDevice(null);
    setSigning(false);
    setApprovedSignInId("");
    setCopyStatus(null);
    setOpenStatus(null);
    onValueChange("signInId", "");
  }

  async function pollSignIn(
    signInId: string,
    intervalSeconds: number,
    runId: number,
  ) {
    if (runRef.current !== runId) {
      return;
    }
    if (!api.pollGraphSignIn) {
      clearDeviceState();
      setSignInError({ code: "form", message: SIGN_IN_UNAVAILABLE });
      return;
    }
    try {
      const outcome = await api.pollGraphSignIn(signInId);
      if (runRef.current !== runId) {
        return;
      }
      if (outcome.kind === "approved") {
        pendingIdRef.current = null;
        handoffIdRef.current = null;
        clearTimer();
        setDevice(null);
        setSigning(false);
        setSignInError(null);
        setCopyStatus(null);
        setOpenStatus(null);
        setCancelStatus(null);
        setApprovedSignInId(signInId);
        onValueChange("signInId", signInId);
        return;
      }
      if (outcome.kind === "pending") {
        const seconds = Number.isFinite(outcome.intervalSeconds)
          ? Math.max(0, outcome.intervalSeconds)
          : Math.max(0, intervalSeconds);
        clearTimer();
        timerRef.current = window.setTimeout(() => {
          timerRef.current = null;
          void pollSignIn(signInId, seconds, runId);
        }, seconds * 1000);
        return;
      }
      clearDeviceState();
      setSignInError({
        code: outcome.code,
        title: outcome.title,
        message: outcome.message,
        hint: outcome.hint,
      });
    } catch (pollFailure: unknown) {
      if (runRef.current !== runId) {
        return;
      }
      clearDeviceState();
      setSignInError({ code: "form", message: errorMessage(pollFailure) });
    }
  }

  async function handleSignIn() {
    if (signing || busy !== null) {
      return;
    }
    const previousSession = pendingIdRef.current ?? approvedIdRef.current;
    if (previousSession && api.cancelGraphSignIn) {
      void api.cancelGraphSignIn(previousSession).catch(() => undefined);
    }
    pendingIdRef.current = null;
    approvedIdRef.current = null;
    handoffIdRef.current = null;
    setSignInError(null);
    setCopyStatus(null);
    setOpenStatus(null);
    setCancelStatus(null);
    setApprovedSignInId("");
    onValueChange("signInId", "");

    let clientId: string | null = null;
    if (reimporting) {
      if (!existingSource?.sourceId?.trim()) {
        onError("The source is missing its id. Close this flow and try again.");
        return;
      }
      if (!api.startGraphReauth) {
        onError(SIGN_IN_UNAVAILABLE);
        return;
      }
    } else {
      clientId = normalizeGraphClientId(values.clientId);
      if (!clientId) {
        onError(GRAPH_CLIENT_ID_ERROR);
        return;
      }
      if (!api.startGraphSignIn) {
        onError(SIGN_IN_UNAVAILABLE);
        return;
      }
    }

    const runId = runRef.current + 1;
    runRef.current = runId;
    clearTimer();
    setDevice(null);
    setSigning(true);
    try {
      const outcome = reimporting
        ? await api.startGraphReauth!(existingSource!.sourceId)
        : await api.startGraphSignIn!(clientId!);
      if (runRef.current !== runId) {
        return;
      }
      if (outcome.kind === "error") {
        setSigning(false);
        setSignInError({
          code: outcome.code,
          title: outcome.title,
          message: outcome.message,
          hint: outcome.hint,
        });
        return;
      }
      const info = outcome.signIn;
      pendingIdRef.current = info.signInId;
      setDevice(info);
      onValueChange("signInId", "");
      void pollSignIn(info.signInId, info.intervalSeconds, runId);
    } catch (startFailure: unknown) {
      if (runRef.current !== runId) {
        return;
      }
      setSigning(false);
      setSignInError({ code: "form", message: errorMessage(startFailure) });
    }
  }

  async function handleCancel() {
    const id = pendingIdRef.current ?? approvedIdRef.current ?? device?.signInId ?? null;
    runRef.current += 1;
    clearDeviceState();
    setSignInError(null);
    setCancelStatus("Sign-in cancelled.");
    if (id && api.cancelGraphSignIn) {
      try {
        await api.cancelGraphSignIn(id);
      } catch (cancelFailure: unknown) {
        setCancelStatus(null);
        setSignInError({ code: "form", message: errorMessage(cancelFailure) });
      }
    }
  }

  async function handleCopy() {
    const code = device?.userCode;
    if (!code) {
      return;
    }
    try {
      if (!navigator.clipboard?.writeText) {
        throw new Error("Clipboard unavailable");
      }
      await navigator.clipboard.writeText(code);
      setCopyStatus("Code copied to clipboard.");
    } catch {
      setCopyStatus(
        "Could not copy automatically. Select the code and copy it manually.",
      );
    }
  }

  async function handleOpenVerification() {
    const url = device?.verificationUrl;
    if (!url) {
      return;
    }
    setOpenStatus(null);
    try {
      if (api.openExternalUrl) {
        await api.openExternalUrl(url);
      } else {
        window.open(url, "_blank", "noopener,noreferrer");
      }
      setOpenStatus("Opened the Microsoft verification page in your browser.");
    } catch (openFailure: unknown) {
      setOpenStatus(
        `Could not open the browser automatically. ${errorMessage(openFailure)} Copy the verification URL manually.`,
      );
    }
  }

  function handleClientIdChange(value: string) {
    const approved = approvedIdRef.current ?? (approvedSignInId || null);
    if (approved && api.cancelGraphSignIn) {
      void api.cancelGraphSignIn(approved).catch(() => undefined);
    }
    setSignInError(null);
    setCancelStatus(null);
    handoffIdRef.current = null;
    setApprovedSignInId("");
    onValueChange("signInId", "");
    onValueChange("clientId", value);
  }

  function handleBack() {
    runRef.current += 1;
    clearTimer();
    const active = pendingIdRef.current ?? approvedIdRef.current;
    pendingIdRef.current = null;
    approvedIdRef.current = null;
    handoffIdRef.current = null;
    if (active && api.cancelGraphSignIn) {
      void api.cancelGraphSignIn(active).catch(() => undefined);
    }
    setDevice(null);
    setSigning(false);
    setApprovedSignInId("");
    setSignInError(null);
    onValueChange("signInId", "");
    onBack();
  }

  function handleSubmit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (busy !== null || signing) {
      return;
    }
    setSignInError(null);
    if (approvedIdRef.current) {
      // The approved session is needed for the preview and any confirmed
      // import that follows, so hand it off instead of cancelling on unmount.
      handoffIdRef.current = approvedIdRef.current;
    }
    onSubmit();
  }

  const shownError = signInError ?? error;
  const submitDisabled = busy !== null || signing;

  return (
    <div
      className="add-source"
      data-testid={reimporting ? "graph-reimport-form" : "graph-add-form"}
    >
      <header className="add-source-head">
        <p className="eyebrow">Microsoft 365 / Outlook.com (read-only)</p>
        <h2>{reimporting ? "Import again" : "Add Microsoft 365 / Outlook.com source"}</h2>
        {reimporting ? (
          <>
            <p>
              Import again reuses the saved client ID and account profile in the
              Private Zone and the refresh token in Windows Credential Manager,
              then previews Sent Items read-only with GET requests. Sign in with
              Microsoft again only if the saved sign-in is missing or expired.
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
            Read your Microsoft 365 or Outlook.com Sent Items through Microsoft
            Graph using your own free Microsoft Entra app registration client
            ID. No project-owned client ID is assumed or built in. Sign-in uses
            the device-code flow and only read-only GET requests under{" "}
            <code>Mail.Read</code>.
          </p>
        )}
      </header>

      {reimporting ? (
        <section
          className="card outlook-steps"
          aria-labelledby={headingId}
          data-testid="graph-reimport-instructions"
        >
          <h3 id={headingId}>Stored Microsoft Graph sign-in</h3>
          <p data-testid="graph-reimport-saved-status">
            {existingSource?.credentialsSaved === false
              ? "No saved refresh token was found for this source. Sign in with Microsoft again below to reconnect; existing converted mail stays in place."
              : "The saved client ID and account profile (Private Zone) and refresh token (Windows Credential Manager) are reused. Sign in with Microsoft again only if the saved sign-in is missing or expired."}
          </p>
          <p className="setup-hint">
            Graph requests are GET-only under <code>Mail.Read</code>:
            preview reads the well-known <code>sentitems</code> folder
            metadata, and import fetches raw MIME from{" "}
            <code>/me/messages/&#123;id&#125;/$value</code>. Messages, folders,
            and flags are never changed.
          </p>
        </section>
      ) : (
        <section
          className="card outlook-steps"
          aria-labelledby={headingId}
          data-testid="graph-instructions"
        >
          <h3 id={headingId}>
            Register your own free Microsoft Entra app (one-time setup)
          </h3>
          <ol>
            <li>
              Sign in to the Microsoft Entra admin center and open{" "}
              <strong>App registrations → New registration</strong>. You create
              and own this app; no project-owned client ID is assumed or shipped.
            </li>
            <li>
              Under <strong>Supported account types</strong>, choose{" "}
              <em>
                Accounts in any organizational directory (Any Microsoft Entra
                ID tenant - Multitenant) and personal Microsoft accounts (e.g.
                Skype, Xbox)
              </em>{" "}
              so personal Outlook.com/Hotmail accounts and work or school
              Microsoft 365 accounts are supported.
            </li>
            <li>
              Open <strong>Authentication → Advanced settings</strong> and set{" "}
              <strong>Allow public client flows</strong> to <strong>Yes</strong>{" "}
              for the device-code flow. No client secret and no redirect URI
              are needed; never create a client secret for this desktop app.
            </li>
            <li>
              Open <strong>API permissions → Add a permission → Microsoft
              Graph → Delegated permissions</strong> and add{" "}
              <code>Mail.Read</code> and <code>User.Read</code>. The app
              requests <code>offline_access Mail.Read User.Read</code> against
              the Microsoft <code>common</code> authority at sign-in; do not add
              application permissions.
            </li>
            <li>
              Copy the <strong>Application (client) ID</strong> (a GUID) from
              the app registration overview into the field below, then select{" "}
              <strong>Sign in with Microsoft</strong>.
            </li>
            <li>
              <strong>Work or school accounts:</strong> your organization may
              require an administrator to approve or grant admin consent for
              this app registration. If Microsoft reports admin consent
              required, contact your administrator or use a local export Source
              Type. Personal accounts do not need admin consent.
            </li>
            <li>
              <strong>Read-only and private:</strong> access tokens stay in App
              memory only, refresh tokens go only to Windows Credential
              Manager, and the client ID/account profile stays in the Private
              Zone. Nothing is saved until you confirm an import.
            </li>
          </ol>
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
            onChange={(event) => {
              setSignInError(null);
              setCancelStatus(null);
              onLabelChange(event.target.value);
            }}
            placeholder="e.g. Work Microsoft 365"
            autoComplete="off"
            disabled={busy !== null}
          />
        </div>

        {reimporting ? null : (
          <div className="setup-field">
            <label htmlFor="graph-client-id">
              Client ID (Entra application ID)
            </label>
            <input
              id="graph-client-id"
              className="text-input"
              type="text"
              value={values.clientId ?? ""}
              onChange={(event) =>
                handleClientIdChange(event.target.value)
              }
              placeholder="00000000-0000-0000-0000-000000000000"
              autoComplete="off"
              spellCheck={false}
              disabled={busy !== null || signing}
              aria-invalid={
                Boolean((values.clientId ?? "").trim()) &&
                normalizeGraphClientId(values.clientId) === null
              }
            />
            <p className="setup-hint">
              The Application (client) ID GUID from your own free Entra app
              registration. It is stored only in the Private Zone after a
              confirmed import; no client secret is ever requested.
            </p>
            {(values.clientId ?? "").trim() &&
            normalizeGraphClientId(values.clientId) === null ? (
              <p className="field-error" data-testid="graph-client-id-error">
                {GRAPH_CLIENT_ID_ERROR}
              </p>
            ) : null}
          </div>
        )}

        <div className="graph-sign-in">
          <div className="graph-sign-in-head">
            <button
              type="button"
              className="secondary-button"
              onClick={() => void handleSignIn()}
              disabled={busy !== null || signing}
              aria-busy={signing && device !== null}
              data-testid="graph-sign-in-button"
            >
              {reimporting
                ? "Sign in with Microsoft again"
                : "Sign in with Microsoft"}
            </button>
            {device ? (
              <span className="setup-hint" data-testid="graph-polling-status">
                <span className="spinner" aria-hidden="true" /> Waiting for you
                to approve the sign-in in your browser…
              </span>
            ) : null}
          </div>

          {device ? (
            <section
              className="card graph-device-panel"
              aria-label="Microsoft device-code sign-in"
              data-testid="graph-device-panel"
            >
              <h3>Finish sign-in with Microsoft</h3>
              <p>
                Open the Microsoft verification page in your browser and enter
                this single-use code, then approve the read-only{" "}
                <code>Mail.Read</code> permission:
              </p>
              <dl className="graph-device-codes">
                <div>
                  <dt>Verification URL</dt>
                  <dd>
                    <code data-testid="graph-verification-url">
                      {device.verificationUrl}
                    </code>
                  </dd>
                </div>
                <div>
                  <dt>User code</dt>
                  <dd>
                    <code
                      className="graph-user-code"
                      data-testid="graph-user-code"
                    >
                      {device.userCode}
                    </code>
                  </dd>
                </div>
              </dl>
              <p className="setup-hint" data-testid="graph-expiry-note">
                {expiryNote(device.expiresInSeconds)} Do not share this code.
                Polling waits for approval and stops when the code expires.
              </p>
              <div className="graph-device-actions">
                <button
                  type="button"
                  className="secondary-button"
                  onClick={() => void handleCopy()}
                  disabled={busy !== null}
                >
                  Copy code
                </button>
                <button
                  type="button"
                  className="secondary-button"
                  onClick={() => void handleOpenVerification()}
                  disabled={busy !== null}
                >
                  Open in browser
                </button>
                <button
                  type="button"
                  className="secondary-button"
                  onClick={() => void handleCancel()}
                  disabled={busy !== null}
                >
                  Cancel sign-in
                </button>
              </div>
              {copyStatus ? (
                <p
                  className="setup-hint"
                  role="status"
                  data-testid="graph-copy-status"
                >
                  {copyStatus}
                </p>
              ) : null}
              {openStatus ? (
                <p
                  className="setup-hint"
                  role="status"
                  data-testid="graph-open-status"
                >
                  {openStatus}
                </p>
              ) : null}
            </section>
          ) : null}

          {!device && approvedSignInId ? (
            <p
              className="setup-hint"
              role="status"
              data-testid="graph-signed-in-status"
            >
              Signed in with Microsoft. Check Sent items to preview your Sent
              Items folder read-only.
            </p>
          ) : null}

          {!device && cancelStatus ? (
            <p
              className="setup-hint"
              role="status"
              data-testid="graph-cancel-status"
            >
              {cancelStatus}
            </p>
          ) : null}

          {reimporting && !device && !approvedSignInId ? (
            <p className="setup-hint" data-testid="graph-reimport-sign-in-note">
              To reconnect, select <strong>Sign in with Microsoft again</strong>
              . The saved client ID from the Private Zone is used for the
              device-code flow; refreshes only save a new refresh token after
              you confirm the import.
            </p>
          ) : null}
        </div>

        <SourceErrorAlert error={shownError} />

        <div className="add-source-actions">
          <button
            type="button"
            className="secondary-button"
            onClick={handleBack}
            disabled={busy !== null}
          >
            Back
          </button>
          <button
            type="submit"
            className="primary-button"
            disabled={submitDisabled}
            aria-busy={busy === "preview"}
          >
            {busy === "preview" ? (
              <>
                <span className="spinner" aria-hidden="true" />
                Checking Sent items…
              </>
            ) : (
              "Check Sent items"
            )}
          </button>
        </div>
      </form>
    </div>
  );
}
