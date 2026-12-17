import { useState } from "react";
import type { FormEvent } from "react";

import DetailsDisclosure from "./DetailsDisclosure";
import type { SetupOutcome, SetupSnapshot } from "./types";
import { tauriWorkspaceApi } from "./workspaceApi";
import type { WorkspaceApi } from "./workspaceApi";
import "./workspace.css";

type WizardStep = "location" | "names" | "addresses" | "review" | "complete";
type ResumableStage = "names" | "addresses" | "review";
type BlockedOutcome = Extract<SetupOutcome, { kind: "blocked_sync_root" }>;

const STEP_ORDER: WizardStep[] = ["location", "names", "addresses", "review"];

const STEP_LABELS: Record<Exclude<WizardStep, "complete">, string> = {
  location: "Your folder",
  names: "Your names",
  addresses: "Your addresses",
  review: "Review",
};

const STEP_HEADINGS: Record<WizardStep, string> = {
  location: "Choose your folder",
  names: "Your names",
  addresses: "Your addresses",
  review: "Review and create your folder",
  complete: "Your folder is ready",
};

const RESUME_LABELS: Record<ResumableStage, string> = {
  names: "Your names",
  addresses: "Your addresses",
  review: "Review and create your folder",
};

const FOLDER_GROUPS: Array<{
  title: string;
  description: string;
  folders: Array<{ path: string; note: string }>;
}> = [
  {
    title: "Stays on this PC",
    description: "Your mail, real details, and review files. The AI never sees these files.",
    folders: [
      { path: "data/private/raw", note: "raw mail exports" },
      { path: "data/private/eml", note: "sent mail copies" },
      { path: "data/private/maps", note: "hidden detail maps" },
      { path: "data/private/facts.json", note: "real details, kept here only" },
      { path: "data/private/inbox", note: "incoming mail for replies" },
      { path: "data/private/restored", note: "restored drafts" },
      { path: "data/private/review", note: "review material" },
      { path: "data/private/edits", note: "raw edit copies" },
    ],
  },
  {
    title: "Safe to share with the AI",
    description: "Mail with personal details hidden, plus search and learning files.",
    folders: [{ path: "data/safe", note: "hidden-detail mail, search index, stats" }],
  },
  {
    title: "Your writing and settings",
    description: "Writing style, drafts, feedback, checks, and AI instructions.",
    folders: [
      { path: "profile", note: "setup info and learned writing style" },
      { path: "drafts", note: "saved drafts" },
      { path: "feedback", note: "hidden-detail feedback pairs" },
      { path: "tests", note: "test emails" },
      { path: "prompts", note: "optional AI instruction overrides" },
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
              <p className="setup-brand-tagline">Set up your folder</p>
            </div>
          </div>
          <div className="setup-os-chip" data-testid="os-chip">
            <span className="field-label">This PC</span>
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
                Choose a folder on this PC for your mail data. Avoid OneDrive, Dropbox, Google
                Drive, and network shares so everything stays on this PC.
              </p>
              <div className="setup-field">
                <label htmlFor="workspace-location">Your folder</label>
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
                  Enter or paste a folder path. Setup creates the folders it needs inside it and
                  reads no mail yet.
                </p>
              </div>

              {blocked ? (
                <div className="sync-block" role="alert" data-testid="sync-block">
                  <div className="sync-block-heading">
                    <span className="status-mark status-mark-failure" aria-hidden="true" />
                    <div>
                      <p className="eyebrow">Cloud-synced folder</p>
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
            <DetailsDisclosure summary="Show details" testId="setup-folder-details">
              <p className="setup-workspace-line">
                Your folder: <code>{workspacePath}</code>
              </p>
            </DetailsDisclosure>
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
            <DetailsDisclosure summary="Show details" testId="setup-folder-details">
              <p className="setup-workspace-line">
                Your folder: <code>{workspacePath}</code>
              </p>
            </DetailsDisclosure>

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
              Confirm the details below. Creating your folder only sets up empty folders and
              settings. It does not read or import any mail.
            </p>

            <dl className="setup-summary">
              <div>
                <dt>Your folder</dt>
                <dd>
                  <code data-testid="review-path">{workspacePath}</code>
                </dd>
              </div>
              <div>
                <dt>This PC</dt>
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
                  <dt>Sync folder override</dt>
                  <dd>
                    Override recorded ({snapshot.state.syncRoot ?? "sync root"})
                  </dd>
                </div>
              ) : null}
            </dl>

            <DetailsDisclosure summary="What gets created" testId="what-gets-created">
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
            </DetailsDisclosure>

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
                    Creating your folder…
                  </>
                ) : (
                  "Create folder"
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
                <h2>Your folder is ready</h2>
              </div>
            </div>
            <dl className="setup-summary">
              <div>
                <dt>Your folder</dt>
                <dd>
                  <code data-testid="complete-path">{workspacePath}</code>
                </dd>
              </div>
              <div>
                <dt>This PC</dt>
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
                  <dt>Sync folder override</dt>
                  <dd>Override recorded ({snapshot.state.syncRoot ?? "sync root"})</dd>
                </div>
              ) : null}
            </dl>
            <p className="complete-areas">
              Your folder is ready with places for mail that stays on this PC, mail that is safe to
              share with the AI, your writing style, drafts, feedback, and settings.
            </p>
            <p className="complete-note">
              No mail has been read during setup. Next, add mail to bring in your sent email.
            </p>
            <div className="setup-actions">
              <button
                type="button"
                className="primary-button"
                onClick={() => onOpenWorkspace?.(snapshot)}
              >
                Open your folder
              </button>
            </div>
          </div>
        ) : null}
      </div>
    </div>
  );
}
