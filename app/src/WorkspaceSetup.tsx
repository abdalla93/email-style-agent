import { useState } from "react";
import type { FormEvent } from "react";

import type { SetupOutcome, SetupSnapshot } from "./types";
import { tauriWorkspaceApi } from "./workspaceApi";
import type { WorkspaceApi } from "./workspaceApi";
import "./workspace.css";

type WizardStep = "location" | "names" | "addresses" | "review" | "complete";
type ResumableStage = "names" | "addresses" | "review";
type BlockedOutcome = Extract<SetupOutcome, { kind: "blocked_sync_root" }>;

const STEP_ORDER: WizardStep[] = ["location", "names", "addresses", "review"];

const STEP_LABELS: Record<Exclude<WizardStep, "complete">, string> = {
  location: "Location",
  names: "Names",
  addresses: "Addresses",
  review: "Review",
};

const STEP_HEADINGS: Record<WizardStep, string> = {
  location: "Choose a Workspace folder",
  names: "Your display names",
  addresses: "Sending addresses",
  review: "Review and create your Workspace",
  complete: "Workspace ready",
};

const RESUME_LABELS: Record<ResumableStage, string> = {
  names: "Your display names",
  addresses: "Sending addresses",
  review: "Review and create your Workspace",
};

const FOLDER_GROUPS: Array<{
  title: string;
  description: string;
  folders: Array<{ path: string; note: string }>;
}> = [
  {
    title: "Private Zone",
    description: "Stays on this PC. The model never sees these files.",
    folders: [
      { path: "data/private/raw", note: "raw mail exports" },
      { path: "data/private/eml", note: "sent mail as .eml" },
      { path: "data/private/maps", note: "placeholder mappings" },
      { path: "data/private/facts.json", note: "real values, local only" },
      { path: "data/private/inbox", note: "incoming mail for replies" },
      { path: "data/private/restored", note: "restored drafts" },
      { path: "data/private/review", note: "review material" },
      { path: "data/private/edits", note: "raw edit copies" },
    ],
  },
  {
    title: "Safe Zone",
    description: "Redacted and derived text that the App may send to the model.",
    folders: [{ path: "data/safe", note: "redacted mail, index, stats" }],
  },
  {
    title: "Workspace",
    description: "Learned style, drafts, feedback, checks, and prompt overrides.",
    folders: [
      { path: "profile", note: "setup state and learned profile" },
      { path: "drafts", note: "saved drafts" },
      { path: "feedback", note: "redacted feedback pairs" },
      { path: "tests", note: "synthetic fixtures" },
      { path: "prompts", note: "optional prompt overrides" },
    ],
  },
];

function stepFromSnapshot(snapshot: SetupSnapshot): WizardStep {
  if (snapshot.setupComplete || snapshot.state?.stage === "complete") {
    return "complete";
  }
  const stage = snapshot.state?.stage;
  if (
    snapshot.state?.status === "in_progress" &&
    (stage === "names" || stage === "addresses" || stage === "review")
  ) {
    return stage;
  }
  return "location";
}

function resumableStage(snapshot: SetupSnapshot): ResumableStage | null {
  const stage = snapshot.state?.stage;
  if (
    snapshot.state?.status === "in_progress" &&
    (stage === "names" || stage === "addresses" || stage === "review")
  ) {
    return stage;
  }
  return null;
}

function errorMessage(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

function stepNumber(stage: ResumableStage): number {
  return STEP_ORDER.indexOf(stage) + 1;
}

export interface WorkspaceSetupProps {
  initialSnapshot: SetupSnapshot;
  api?: WorkspaceApi;
  onOpenWorkspace?: (snapshot: SetupSnapshot) => void;
}

export default function WorkspaceSetup({
  initialSnapshot,
  api = tauriWorkspaceApi,
  onOpenWorkspace,
}: WorkspaceSetupProps) {
  const initialStep = stepFromSnapshot(initialSnapshot);
  const initialState = initialSnapshot.state;

  const [snapshot, setSnapshot] = useState<SetupSnapshot>(initialSnapshot);
  const [step, setStep] = useState<WizardStep>(initialStep);
  const [resumedFrom, setResumedFrom] = useState<ResumableStage | null>(() =>
    resumableStage(initialSnapshot),
  );
  const [location, setLocation] = useState(
    initialSnapshot.workspacePath ?? initialState?.workspacePath ?? "",
  );
  const [blocked, setBlocked] = useState<BlockedOutcome | null>(null);
  const [overridePhrase, setOverridePhrase] = useState("");
  const [latin, setLatin] = useState(initialState?.displayNames.latin ?? "");
  const [arabic, setArabic] = useState(initialState?.displayNames.arabic ?? "");
  const [addresses, setAddresses] = useState<string[]>(() =>
    initialState && initialState.addresses.length > 0 ? [...initialState.addresses] : [""],
  );
  const [formError, setFormError] = useState<string | null>(null);
  const [submitError, setSubmitError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  function clearErrors() {
    setFormError(null);
    setSubmitError(null);
  }

  function applyOutcome(outcome: SetupOutcome, fromStep: WizardStep): boolean {
    switch (outcome.kind) {
      case "updated": {
        const next = outcome.snapshot;
        setSnapshot(next);
        setBlocked(null);
        setOverridePhrase("");
        clearErrors();
        if (next.workspacePath) {
          setLocation(next.workspacePath);
        }
        if (next.state) {
          setLatin(next.state.displayNames.latin);
          setArabic(next.state.displayNames.arabic);
          setAddresses(next.state.addresses.length > 0 ? [...next.state.addresses] : [""]);
        }
        const nextStep = stepFromSnapshot(next);
        if (
          fromStep === "location" &&
          next.state &&
          (next.state.stage === "addresses" || next.state.stage === "review")
        ) {
          setResumedFrom(next.state.stage);
        } else {
          setResumedFrom(null);
        }
        if (nextStep === "complete") {
          setStep("complete");
        } else if (nextStep === "location") {
          setStep(fromStep);
        } else {
          setStep(nextStep);
        }
        return true;
      }
      case "blocked_sync_root":
        setBlocked(outcome);
        clearErrors();
        return false;
      case "invalid":
        setFormError(outcome.message);
        return false;
      case "failed":
        setSubmitError(outcome.message);
        return false;
      default:
        return false;
    }
  }

  async function runAction(
    fromStep: WizardStep,
    action: () => Promise<SetupOutcome>,
  ): Promise<boolean> {
    if (busy) {
      return false;
    }
    setBusy(true);
    clearErrors();
    try {
      const outcome = await action();
      return applyOutcome(outcome, fromStep);
    } catch (error: unknown) {
      setSubmitError(errorMessage(error));
      return false;
    } finally {
      setBusy(false);
    }
  }

  function handleLocationSubmit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    void runAction("location", () =>
      api.submitLocation(location, blocked ? overridePhrase : null),
    );
  }

  function handleNamesSubmit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    void runAction("names", () => api.submitNames({ latin, arabic }));
  }

  function handleAddressesSubmit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    void runAction("addresses", () => api.submitAddresses(addresses));
  }

  function handleComplete() {
    void runAction("review", () => api.completeSetup());
  }

  function updateAddress(index: number, value: string) {
    setAddresses((current) => current.map((item, i) => (i === index ? value : item)));
  }

  function addAddress() {
    setAddresses((current) => [...current, ""]);
  }

  function removeAddress(index: number) {
    setAddresses((current) => {
      if (current.length <= 1) {
        return [""];
      }
      return current.filter((_, i) => i !== index);
    });
  }

  const workspacePath =
    snapshot.workspacePath ?? snapshot.state?.workspacePath ?? location.trim();
  const isComplete = step === "complete";
  const currentStepIndex = STEP_ORDER.indexOf(step);

  return (
    <div className="setup-shell" data-testid="workspace-setup">
      <div className="setup-panel card">
        <header className="setup-header">
          <div className="brand setup-brand">
            <div className="brand-mark" aria-hidden="true">
              E
            </div>
            <div>
              <p className="brand-name setup-brand-name">Email Style Agent</p>
              <p className="setup-brand-tagline">Workspace setup</p>
            </div>
          </div>
          <div className="setup-os-chip" data-testid="os-chip">
            <span className="field-label">Detected OS</span>
            <strong data-testid="detected-os">{snapshot.os.label}</strong>
            <span className="setup-os-note">auto-detected</span>
          </div>
        </header>

        <div className="setup-heading">
          <p className="eyebrow">
            {resumedFrom ? "Resume setup" : isComplete ? "Setup complete" : "First-run setup"}
          </p>
          <h1>{STEP_HEADINGS[step]}</h1>
        </div>

        {resumedFrom ? (
          <div className="setup-resume" role="status" data-testid="resume-banner">
            Resume setup: saved progress found at step {stepNumber(resumedFrom)} of 4 —{" "}
            {RESUME_LABELS[resumedFrom]}.
          </div>
        ) : null}

        <ol className="setup-stepper" aria-label="Setup steps">
          {STEP_ORDER.map((item, index) => {
            const label = STEP_LABELS[item as Exclude<WizardStep, "complete">];
            const current = !isComplete && item === step;
            const done = isComplete || currentStepIndex > index;
            return (
              <li
                key={item}
                className={`setup-step${current ? " setup-step-current" : ""}${
                  done ? " setup-step-done" : ""
                }`}
                aria-current={current ? "step" : undefined}
              >
                <span className="setup-step-index" aria-hidden="true">
                  {done ? "✓" : index + 1}
                </span>
                <span className="setup-step-label">{label}</span>
              </li>
            );
          })}
        </ol>

        {step === "location" ? (
          <>
            {snapshot.problem ? (
              <div className="setup-problem" role="status" data-testid="setup-problem">
                {snapshot.problem}
              </div>
            ) : null}

            <form className="setup-form" onSubmit={handleLocationSubmit} noValidate>
              <p className="setup-lede">
                Choose a local folder for your Workspace. Avoid OneDrive, Dropbox, Google Drive,
                and network shares so mail data stays on this PC.
              </p>
              <div className="setup-field">
                <label htmlFor="workspace-location">Workspace folder</label>
                <input
                  id="workspace-location"
                  className="text-input"
                  type="text"
                  value={location}
                  onChange={(event) => {
                    setLocation(event.target.value);
                    if (blocked) {
                      setBlocked(null);
                      setOverridePhrase("");
                    }
                    clearErrors();
                  }}
                  placeholder={"C:\\Users\\you\\EmailWorkspace"}
                  autoComplete="off"
                  spellCheck={false}
                  disabled={busy}
                />
                <p className="setup-hint">
                  Path input is active here; the App uses this folder for setup_state.json and the
                  two-zone layout. No mail is read.
                </p>
              </div>

              {blocked ? (
                <div className="sync-block" role="alert" data-testid="sync-block">
                  <div className="sync-block-heading">
                    <span className="status-mark status-mark-failure" aria-hidden="true" />
                    <div>
                      <p className="eyebrow">Sync location blocked</p>
                      <h2>{blocked.root}</h2>
                    </div>
                  </div>
                  <p className="sync-block-message">{blocked.message}</p>
                  <div className="setup-field">
                    <label htmlFor="sync-override">
                      Type {blocked.overridePhrase} to override
                    </label>
                    <input
                      id="sync-override"
                      className="text-input"
                      type="text"
                      value={overridePhrase}
                      onChange={(event) => setOverridePhrase(event.target.value)}
                      autoComplete="off"
                      spellCheck={false}
                      disabled={busy}
                    />
                  </div>
                </div>
              ) : null}

              {formError || submitError ? (
                <p className="setup-error" role="alert" data-testid="setup-error">
                  {formError ?? submitError}
                </p>
              ) : null}

              <div className="setup-actions">
                <button type="submit" className="primary-button" disabled={busy} aria-busy={busy}>
                  {busy ? (
                    <>
                      <span className="spinner" aria-hidden="true" />
                      Checking folder…
                    </>
                  ) : blocked ? (
                    "Allow this location"
                  ) : (
                    "Continue"
                  )}
                </button>
              </div>
            </form>
          </>
        ) : null}

        {step === "names" ? (
          <form className="setup-form" onSubmit={handleNamesSubmit} noValidate>
            <p className="setup-lede">
              Tell the App how you sign your emails. Enter whichever spellings you use — at least
              one.
            </p>
            <p className="setup-workspace-line">
              Workspace: <code>{workspacePath}</code>
            </p>
            <div className="setup-field">
              <label htmlFor="display-name-latin">Latin display name</label>
              <input
                id="display-name-latin"
                className="text-input"
                type="text"
                value={latin}
                onChange={(event) => {
                  setLatin(event.target.value);
                  clearErrors();
                }}
                placeholder="e.g. Mira Hanna"
                autoComplete="name"
                disabled={busy}
              />
            </div>
            <div className="setup-field">
              <label htmlFor="display-name-arabic">Arabic display name</label>
              <input
                id="display-name-arabic"
                className="text-input"
                type="text"
                dir="rtl"
                lang="ar"
                value={arabic}
                onChange={(event) => {
                  setArabic(event.target.value);
                  clearErrors();
                }}
                placeholder="مثال: ميرا حنا"
                autoComplete="off"
                disabled={busy}
              />
            </div>

            {formError || submitError ? (
              <p className="setup-error" role="alert" data-testid="setup-error">
                {formError ?? submitError}
              </p>
            ) : null}

            <div className="setup-actions">
              <button type="submit" className="primary-button" disabled={busy} aria-busy={busy}>
                {busy ? (
                  <>
                    <span className="spinner" aria-hidden="true" />
                    Saving…
                  </>
                ) : (
                  "Continue"
                )}
              </button>
            </div>
          </form>
        ) : null}

        {step === "addresses" ? (
          <form className="setup-form" onSubmit={handleAddressesSubmit} noValidate>
            <p className="setup-lede">
              Add every address you send email from, in Latin or Arabic script.
            </p>
            <p className="setup-workspace-line">
              Workspace: <code>{workspacePath}</code>
            </p>

            <div className="address-list">
              {addresses.map((address, index) => (
                <div className="address-row" key={index}>
                  <div className="setup-field">
                    <label htmlFor={`sending-address-${index}`}>
                      {`Sending address ${index + 1}`}
                    </label>
                    <input
                      id={`sending-address-${index}`}
                      className="text-input"
                      type="text"
                      inputMode="email"
                      dir="auto"
                      value={address}
                      onChange={(event) => {
                        updateAddress(index, event.target.value);
                        clearErrors();
                      }}
                      placeholder="name@example.com"
                      autoComplete="off"
                      spellCheck={false}
                      disabled={busy}
                    />
                  </div>
                  {addresses.length > 1 ? (
                    <button
                      type="button"
                      className="secondary-button address-remove"
                      onClick={() => {
                        removeAddress(index);
                        clearErrors();
                      }}
                      aria-label={`Remove address ${index + 1}`}
                      disabled={busy}
                    >
                      Remove
                    </button>
                  ) : null}
                </div>
              ))}
            </div>

            <div>
              <button
                type="button"
                className="secondary-button"
                onClick={() => {
                  addAddress();
                  clearErrors();
                }}
                disabled={busy}
              >
                Add another address
              </button>
            </div>

            {formError || submitError ? (
              <p className="setup-error" role="alert" data-testid="setup-error">
                {formError ?? submitError}
              </p>
            ) : null}

            <div className="setup-actions">
              <button
                type="button"
                className="secondary-button"
                onClick={() => {
                  setStep("names");
                  clearErrors();
                }}
                disabled={busy}
              >
                Back
              </button>
              <button type="submit" className="primary-button" disabled={busy} aria-busy={busy}>
                {busy ? (
                  <>
                    <span className="spinner" aria-hidden="true" />
                    Saving…
                  </>
                ) : (
                  "Continue"
                )}
              </button>
            </div>
          </form>
        ) : null}

        {step === "review" ? (
          <div className="setup-form">
            <p className="setup-lede">
              Confirm the details below. Creating the Workspace only writes folders and state
              files. It does not read or import any mail.
            </p>

            <dl className="setup-summary">
              <div>
                <dt>Workspace folder</dt>
                <dd>
                  <code data-testid="review-path">{workspacePath}</code>
                </dd>
              </div>
              <div>
                <dt>Operating system</dt>
                <dd>{snapshot.os.label} (auto-detected)</dd>
              </div>
              <div>
                <dt>Latin display name</dt>
                <dd>{latin || "—"}</dd>
              </div>
              <div>
                <dt>Arabic display name</dt>
                <dd dir="rtl" lang="ar">
                  {arabic || "—"}
                </dd>
              </div>
              <div>
                <dt>Sending addresses</dt>
                <dd data-testid="review-addresses">
                  <ul className="review-address-list">
                    {addresses
                      .map((address) => address.trim())
                      .filter((address) => address.length > 0)
                      .map((address) => (
                        <li key={address} dir="auto">
                          <code>{address}</code>
                        </li>
                      ))}
                  </ul>
                </dd>
              </div>
              {snapshot.state?.syncOverride ? (
                <div>
                  <dt>Sync override</dt>
                  <dd>
                    Override recorded ({snapshot.state.syncRoot ?? "sync root"})
                  </dd>
                </div>
              ) : null}
            </dl>

            <div className="folder-groups">
              {FOLDER_GROUPS.map((group) => (
                <section className="folder-group" key={group.title}>
                  <h2>{group.title}</h2>
                  <p className="folder-group-description">{group.description}</p>
                  <ul>
                    {group.folders.map((folder) => (
                      <li key={folder.path}>
                        <code>{folder.path}</code>
                        <span>{folder.note}</span>
                      </li>
                    ))}
                  </ul>
                </section>
              ))}
            </div>

            {formError || submitError ? (
              <p className="setup-error" role="alert" data-testid="setup-error">
                {formError ?? submitError}
              </p>
            ) : null}

            <div className="setup-actions">
              <button
                type="button"
                className="secondary-button"
                onClick={() => {
                  setStep("addresses");
                  clearErrors();
                }}
                disabled={busy}
              >
                Back
              </button>
              <button
                type="button"
                className="primary-button"
                onClick={handleComplete}
                disabled={busy}
                aria-busy={busy}
              >
                {busy ? (
                  <>
                    <span className="spinner" aria-hidden="true" />
                    Creating Workspace…
                  </>
                ) : (
                  "Create Workspace"
                )}
              </button>
            </div>
          </div>
        ) : null}

        {step === "complete" ? (
          <div className="setup-complete" data-testid="setup-complete">
            <div className="result-heading">
              <span className="status-mark status-mark-success" aria-hidden="true" />
              <div>
                <p className="eyebrow">Setup complete</p>
                <h2>Workspace ready</h2>
              </div>
            </div>
            <dl className="setup-summary">
              <div>
                <dt>Workspace folder</dt>
                <dd>
                  <code data-testid="complete-path">{workspacePath}</code>
                </dd>
              </div>
              <div>
                <dt>Operating system</dt>
                <dd>{snapshot.os.label}</dd>
              </div>
              <div>
                <dt>Display names</dt>
                <dd>
                  <span>{latin || "—"}</span>
                  <span dir="rtl" lang="ar">
                    {arabic ? ` · ${arabic}` : ""}
                  </span>
                </dd>
              </div>
              <div>
                <dt>Sending addresses</dt>
                <dd>
                  {addresses
                    .map((address) => address.trim())
                    .filter((address) => address.length > 0)
                    .join(", ")}
                </dd>
              </div>
              {snapshot.state?.syncOverride ? (
                <div>
                  <dt>Sync override</dt>
                  <dd>Override recorded ({snapshot.state.syncRoot ?? "sync root"})</dd>
                </div>
              ) : null}
            </dl>
            <p className="complete-areas">
              Private Zone, Safe Zone, profile, drafts, feedback, tests, and prompts are ready.
            </p>
            <p className="complete-note">
              No mail has been read during setup. Next, add a mail source to import your sent mail.
            </p>
            <div className="setup-actions">
              <button
                type="button"
                className="primary-button"
                onClick={() => onOpenWorkspace?.(snapshot)}
              >
                Open Workspace
              </button>
            </div>
          </div>
        ) : null}
      </div>
    </div>
  );
}
