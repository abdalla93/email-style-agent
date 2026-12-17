import { useEffect, useState } from "react";

import DetailsDisclosure from "./DetailsDisclosure";
import { tauriRecipientsApi } from "./recipientsApi";
import type { RecipientsApi } from "./recipientsApi";
import type {
  RecipientAliasView,
  RecipientCategoryView,
  RecipientsOutcome,
  RecipientsSnapshot,
} from "./types";
import "./recipients.css";

function errorMessage(error: unknown): string {
  if (typeof error === "string") {
    return error;
  }
  if (error instanceof Error) {
    return error.message;
  }
  return String(error);
}

function categoryOptions(snapshot: RecipientsSnapshot, current: string): string[] {
  const options: string[] = [];
  for (const label of snapshot.standardCategories) {
    if (!options.includes(label)) {
      options.push(label);
    }
  }
  for (const category of snapshot.categories) {
    if (!options.includes(category.label)) {
      options.push(category.label);
    }
  }
  if (current && !options.includes(current)) {
    options.push(current);
  }
  return options;
}

function statusBadgeClass(status: string): string {
  if (status === "ok") {
    return "recipients-badge recipients-badge-ok";
  }
  if (status === "thin") {
    return "recipients-badge recipients-badge-thin";
  }
  return "recipients-badge recipients-badge-unknown";
}

function AliasRow({
  entry,
  snapshot,
  busy,
  onAssign,
}: {
  entry: RecipientAliasView;
  snapshot: RecipientsSnapshot;
  busy: boolean;
  onAssign: (alias: string, category: string) => void;
}) {
  const notes = entry.notes;
  const options = categoryOptions(snapshot, entry.category);
  return (
    <article
      className="recipients-alias"
      data-testid={`recipient-alias-${entry.alias}`}
    >
      <div className="recipients-card-head">
        <div>
          <code className="recipients-alias-id">{entry.alias}</code>
          <p className="recipients-meta">
            {entry.emailCount} email(s) · suggested relationship: {entry.inferredCategory}
          </p>
        </div>
        <div className="recipients-badges">
          <span className={statusBadgeClass(entry.status)}>{entry.status}</span>
          <span className="recipients-badge">confidence {entry.confidence}</span>
          {entry.confirmed ? (
            <span className="recipients-badge recipients-badge-ok">confirmed</span>
          ) : null}
        </div>
      </div>

      <div className="recipients-assign">
        <label htmlFor={`alias-category-${entry.alias}`}>Relationship for {entry.alias}</label>
        <select
          id={`alias-category-${entry.alias}`}
          aria-label={`Relationship for ${entry.alias}`}
          value={entry.category}
          disabled={busy}
          onChange={(event) => onAssign(entry.alias, event.target.value)}
        >
          {options.map((option) => (
            <option key={option} value={option}>
              {option}
            </option>
          ))}
        </select>
      </div>
      <DetailsDisclosure summary="Technical details" testId={`alias-details-${entry.alias}`}>
        <p className="recipients-muted">
          Source: {entry.source} · domain type: {entry.domainType}
        </p>
      </DetailsDisclosure>

      {entry.evidence.length > 0 ? (
        <ul className="recipients-evidence" data-testid={`alias-evidence-${entry.alias}`}>
          {entry.evidence.map((line) => (
            <li key={line}>{line}</li>
          ))}
        </ul>
      ) : null}

      <section
        className="recipients-notes"
        data-testid={`recipient-notes-${entry.alias}`}
        aria-label={`People notes for ${entry.alias}`}
      >
        <h4>People notes</h4>
        {notes ? (
          <>
            <dl className="recipients-notes-grid">
              <div>
                <dt>Language</dt>
                <dd>{notes.language}</dd>
              </div>
              <div>
                <dt>Register</dt>
                <dd>{notes.register}</dd>
              </div>
              <div>
                <dt>Usual greeting</dt>
                <dd dir="auto">{notes.greetingPattern}</dd>
              </div>
              <div>
                <dt>Usual sign-off</dt>
                <dd dir="auto">{notes.signoffPattern}</dd>
              </div>
            </dl>
            <ul className="recipients-note-list">
              {notes.notes.map((note) => (
                <li key={note}>{note}</li>
              ))}
            </ul>
          </>
        ) : (
          <p className="recipients-muted">
            No notes yet. Run Infer relationships to create notes from this person&apos;s email
            history.
          </p>
        )}
      </section>
    </article>
  );
}

function CategoryCard({
  category,
  busy,
  onConfirm,
  onRename,
}: {
  category: RecipientCategoryView;
  busy: boolean;
  onConfirm: (label: string) => void;
  onRename: (from: string, to: string) => void;
}) {
  const [renaming, setRenaming] = useState(false);
  const [value, setValue] = useState(category.label);
  const canRename = category.label !== "unknown";

  useEffect(() => {
    if (!renaming) {
      setValue(category.label);
    }
  }, [category.label, renaming]);

  function submitRename() {
    const trimmed = value.trim();
    if (!trimmed) {
      return;
    }
    onRename(category.label, trimmed);
    setRenaming(false);
  }

  return (
    <article
      className="recipients-category"
      data-testid={`recipient-category-${category.label}`}
      data-category={category.label}
    >
      <div className="recipients-card-head">
        <div>
          <p className="eyebrow">Relationship</p>
          <h2>{category.label}</h2>
        </div>
        <div className="recipients-badges">
          <span className={statusBadgeClass(category.status)}>{category.status}</span>
          <span className="recipients-badge">confidence {category.confidence}</span>
          <span
            className={`recipients-badge ${
              category.confirmed ? "recipients-badge-ok" : "recipients-badge-off"
            }`}
            data-testid={`category-confirmed-${category.label}`}
          >
            {category.confirmed ? "confirmed" : "not confirmed"}
          </span>
        </div>
      </div>

      <p className="recipients-meta">
        {category.aliasCount} person(s) · {category.emailCount} email(s)
      </p>

      <ul className="recipients-evidence" data-testid={`category-evidence-${category.label}`}>
        {category.evidence.map((line) => (
          <li key={line}>{line}</li>
        ))}
      </ul>

      <div className="recipients-category-actions">
        <button
          type="button"
          className="secondary-button"
          aria-label={`Confirm relationship ${category.label}`}
          disabled={busy || category.confirmed}
          onClick={() => onConfirm(category.label)}
        >
          {category.confirmed ? "Confirmed" : "Confirm"}
        </button>
        {canRename ? (
          renaming ? (
            <div className="recipients-rename-form">
              <input
                type="text"
                aria-label={`New name for ${category.label}`}
                value={value}
                maxLength={40}
                onChange={(event) => setValue(event.target.value)}
                disabled={busy}
              />
              <button
                type="button"
                className="primary-button"
                aria-label={`Save new name for ${category.label}`}
                disabled={busy || !value.trim()}
                onClick={submitRename}
              >
                Save name
              </button>
              <button
                type="button"
                className="secondary-button"
                onClick={() => {
                  setRenaming(false);
                  setValue(category.label);
                }}
                disabled={busy}
              >
                Cancel
              </button>
            </div>
          ) : (
            <button
              type="button"
              className="secondary-button"
              aria-label={`Rename relationship ${category.label}`}
              disabled={busy}
              onClick={() => {
                setValue(category.label);
                setRenaming(true);
              }}
            >
              Rename
            </button>
          )
        ) : null}
      </div>
    </article>
  );
}

export interface RecipientsScreenProps {
  api?: RecipientsApi;
}

export default function RecipientsScreen({ api = tauriRecipientsApi }: RecipientsScreenProps) {
  const [snapshot, setSnapshot] = useState<RecipientsSnapshot | null>(null);
  const [loading, setLoading] = useState(true);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [reloadToken, setReloadToken] = useState(0);
  const [busy, setBusy] = useState(false);
  const [outcome, setOutcome] = useState<RecipientsOutcome | null>(null);
  const [requestError, setRequestError] = useState<string | null>(null);

  useEffect(() => {
    let active = true;
    setLoading(true);
    setLoadError(null);
    api
      .getSnapshot()
      .then((loaded) => {
        if (active) {
          setSnapshot(loaded);
          setLoading(false);
        }
      })
      .catch((error: unknown) => {
        if (active) {
          setLoadError(errorMessage(error));
          setLoading(false);
        }
      });
    return () => {
      active = false;
    };
  }, [api, reloadToken]);

  async function runAction(action: () => Promise<RecipientsOutcome>) {
    setBusy(true);
    setOutcome(null);
    setRequestError(null);
    try {
      const result = await action();
      setOutcome(result);
      if (result.status === "updated") {
        setSnapshot(result.snapshot);
      }
    } catch (error: unknown) {
      setRequestError(errorMessage(error));
    } finally {
      setBusy(false);
    }
  }

  function handleInfer() {
    void runAction(() => api.infer());
  }

  function handleConfirm(label: string) {
    void runAction(() => api.confirmCategory(label));
  }

  function handleRename(from: string, to: string) {
    void runAction(() => api.renameCategory(from, to));
  }

  function handleAssign(alias: string, category: string) {
    void runAction(() => api.assignCategory(alias, category));
  }

  if (loading) {
    return (
      <div className="recipients-screen" data-testid="recipients-screen">
        <div className="setup-loading" role="status" data-testid="recipients-loading">
          <span className="spinner" aria-hidden="true" />
          <p>Loading people you email…</p>
        </div>
      </div>
    );
  }

  if (loadError || !snapshot) {
    return (
      <div className="recipients-screen" data-testid="recipients-screen">
        <section
          className="card result-card result-failure"
          role="alert"
          data-testid="recipients-load-error"
        >
          <h2>People you email screen could not load</h2>
          <p className="failure-message">
            {loadError ?? "Relationships are unavailable right now."}
          </p>
          <div className="profile-actions">
            <button
              type="button"
              className="secondary-button"
              onClick={() => setReloadToken((value) => value + 1)}
            >
              Try again
            </button>
          </div>
        </section>
      </div>
    );
  }

  const hasData = snapshot.hasState && snapshot.aliases.length > 0;

  return (
    <div className="recipients-screen" data-testid="recipients-screen">
      <header className="page-header">
        <p className="eyebrow">Your writing</p>
        <h1>People you email</h1>
        <p className="page-lede">
          Group the people you email by relationship — manager, client, vendor, and so on — so
          drafts can match how you write to each group. Names and email addresses stay on this PC;
          only aliases and short notes are shown here.
        </p>
      </header>

      {snapshot.problem ? (
        <section className="card recipients-warning" role="alert" data-testid="recipients-problem">
          <p>{snapshot.problem}</p>
        </section>
      ) : null}

      <section className="card recipients-section" aria-labelledby="recipients-run-title">
        <div className="recipients-card-head">
          <div>
            <p className="eyebrow">Relationships and notes</p>
            <h2 id="recipients-run-title">Infer relationships</h2>
          </div>
          {snapshot.updatedAt ? (
            <span className="recipients-badge recipients-badge-off" data-testid="recipients-last-run">
              Updated {snapshot.updatedAt}
            </span>
          ) : null}
        </div>
        <p className="action-note">
          Suggest a relationship for each person you email and write a short note about how you
          write to them. History under 3 emails is marked unknown rather than guessed. Running this
          again keeps your renames, confirmations, and assignments.
        </p>
        <div className="profile-actions">
          <button
            type="button"
            className="primary-button"
            onClick={handleInfer}
            disabled={busy}
            aria-busy={busy}
          >
            {busy ? (
              <>
                <span className="spinner" aria-hidden="true" />
                Inferring…
              </>
            ) : (
              "Infer relationships"
            )}
          </button>
        </div>
        <DetailsDisclosure summary="Show details" testId="recipients-run-details">
          <p className="action-note">
            State: <code>{snapshot.statePath}</code> · style notes:{" "}
            <code>{snapshot.markdownPath}</code> · people notes:{" "}
            <code>{snapshot.peoplePath}</code>. Rebuilds tag index rows with the relationship.
          </p>
        </DetailsDisclosure>

        {requestError ? (
          <section
            className="card result-card result-failure"
            role="alert"
            data-testid="recipients-request-error"
          >
            <h2>Could not update relationships</h2>
            <p className="failure-message">{requestError}</p>
          </section>
        ) : null}

        {outcome?.status === "failure" ? (
          <section
            className="card result-card result-failure"
            role="alert"
            data-testid="recipients-error"
            data-error-code={outcome.code}
          >
            <div className="result-heading">
              <span className="status-mark status-mark-failure" aria-hidden="true" />
              <div>
                <p className="eyebrow">Relationships failed</p>
                <h2>{outcome.title}</h2>
              </div>
            </div>
            <p className="failure-message">{outcome.message}</p>
            <div className="hint-box" data-testid="recipients-error-hint">
              <p className="field-label">What to do next</p>
              <p>{outcome.hint}</p>
            </div>
          </section>
        ) : null}
      </section>

      {!hasData ? (
        <section className="card recipients-empty" data-testid="recipients-empty">
          <h2>No relationships yet</h2>
          <p>
            Choose Infer relationships to group the people you email and write a short note for
            each one. Nothing is guessed when there are too few emails.
          </p>
        </section>
      ) : (
        <>
          <section
            className="recipients-section-stack"
            aria-labelledby="recipient-categories-title"
            data-testid="recipient-categories"
          >
            <div className="recipients-section-heading">
              <p className="eyebrow">Confirm or rename</p>
              <h2 id="recipient-categories-title">Relationships</h2>
              <p className="action-note">
                {snapshot.totalAliases} person(s) · {snapshot.totalEmails} email(s) · renaming a
                relationship applies to your notes and drafts.
              </p>
            </div>
            {snapshot.categories.map((category) => (
              <CategoryCard
                key={category.label}
                category={category}
                busy={busy}
                onConfirm={handleConfirm}
                onRename={handleRename}
              />
            ))}
          </section>

          <section
            className="recipients-section-stack"
            aria-labelledby="recipient-aliases-title"
            data-testid="recipient-aliases"
          >
            <div className="recipients-section-heading">
              <p className="eyebrow">Names and addresses stay on this PC</p>
              <h2 id="recipient-aliases-title">People and notes</h2>
            </div>
            {snapshot.aliases.map((entry) => (
              <AliasRow
                key={entry.alias}
                entry={entry}
                snapshot={snapshot}
                busy={busy}
                onAssign={handleAssign}
              />
            ))}
          </section>

          {snapshot.markdown ? (
            <section
              className="recipients-section-stack"
              aria-labelledby="recipients-markdown-title"
              data-testid="recipients-markdown-section"
            >
              <div className="recipients-section-heading">
                <p className="eyebrow">How your style changes by relationship</p>
                <h2 id="recipients-markdown-title">Style by relationship</h2>
              </div>
              <pre className="recipients-markdown" dir="auto" data-testid="recipients-markdown">
                {snapshot.markdown}
              </pre>
            </section>
          ) : null}
        </>
      )}
    </div>
  );
}
