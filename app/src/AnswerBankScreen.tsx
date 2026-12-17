import { FormEvent, useEffect, useState } from "react";

import DetailsDisclosure from "./DetailsDisclosure";
import { tauriAnswerBankApi } from "./answerBankApi";
import type { AnswerBankApi } from "./answerBankApi";
import SuggestionFeedbackPanel from "./SuggestionFeedbackPanel";
import type {
  AnswerBankEntryView,
  AnswerBankOutcome,
  AnswerBankSnapshot,
  AnswerSuggestionView,
  SuggestionOutcome,
} from "./types";
import "./answerBank.css";

function errorMessage(error: unknown): string {
  if (typeof error === "string") {
    return error;
  }
  if (error instanceof Error) {
    return error.message;
  }
  return String(error);
}

function languageName(language: string): string {
  switch (language) {
    case "en":
      return "English";
    case "ar":
      return "Arabic";
    case "mixed":
      return "Mixed";
    default:
      return language;
  }
}

function sensitivityClass(sensitivity: string): string {
  return sensitivity === "MASKED"
    ? "answer-bank-badge answer-bank-badge-masked"
    : "answer-bank-badge answer-bank-badge-low";
}

function privacyHandlingLabel(sensitivity: string): string {
  if (sensitivity === "LOW") {
    return "Show normally";
  }
  if (sensitivity === "MASKED") {
    return "Show as hidden detail";
  }
  if (sensitivity === "NEVER STORE") {
    return "Never save";
  }
  return sensitivity;
}

function formatDate(value: string): string {
  if (!value) {
    return "—";
  }
  return value.replace("T", " ").replace("+00:00", " UTC");
}

function EntryRow({
  entry,
  busy,
  onSetSensitivity,
}: {
  entry: AnswerBankEntryView;
  busy: boolean;
  onSetSensitivity: (entryId: string, sensitivity: "LOW" | "MASKED") => void;
}) {
  const isMasked = entry.sensitivity === "MASKED";
  return (
    <tr data-testid={`answer-bank-row-${entry.id}`}>
      <td>
        <strong dir="auto">{entry.topicLabel}</strong>
        <DetailsDisclosure summary="Technical details" testId={`entry-details-${entry.id}`}>
          <div className="answer-bank-code">Topic: {entry.topic}</div>
          <div className="answer-bank-code">Entry id: {entry.id}</div>
        </DetailsDisclosure>
      </td>
      <td>{languageName(entry.lang)}</td>
      <td>
        <span className={sensitivityClass(entry.sensitivity)}>
          {privacyHandlingLabel(entry.sensitivity)}
        </span>
        {isMasked ? (
          <p className="answer-bank-muted">
            Shown as hidden detail — real values stay on this PC.
          </p>
        ) : (
          <p className="answer-bank-muted">Shown normally.</p>
        )}
      </td>
      <td>
        <p className="answer-bank-pattern" dir="auto">
          {entry.answerPattern}
        </p>
        <ul className="answer-bank-values">
          {entry.valuesSeen.map((value) => (
            <li key={value.value} dir="auto">
              <code>{value.value}</code> · {value.count}×
              {isMasked ? (
                <span className="answer-bank-muted"> (hidden detail)</span>
              ) : null}
            </li>
          ))}
        </ul>
      </td>
      <td>
        <DetailsDisclosure summary="Show details" testId={`entry-provenance-${entry.id}`}>
          <div>{entry.count} use(s)</div>
          <div className="answer-bank-muted">First: {formatDate(entry.firstUsed)}</div>
          <div className="answer-bank-muted">Last: {formatDate(entry.lastUsed)}</div>
          <div className="answer-bank-muted">
            Relationships: {entry.recipientCategories.join(", ") || "uncategorized"}
          </div>
          <div className="answer-bank-muted">
            Aliases: {entry.recipientAliases.join(", ") || "—"}
          </div>
          <div className="answer-bank-muted">
            Sources: {entry.sourceIds.join(", ") || "—"}
          </div>
        </DetailsDisclosure>
      </td>
      <td>
        <label
          className="answer-bank-field"
          htmlFor={`sensitivity-${entry.id}`}
        >
          <span>Privacy handling</span>
          <select
            id={`sensitivity-${entry.id}`}
            data-testid={`sensitivity-select-${entry.id}`}
            className="answer-bank-select"
            aria-label={`Privacy handling for ${entry.topicLabel}`}
            value={entry.sensitivity}
            disabled={busy}
            onChange={(event) =>
              onSetSensitivity(
                entry.id,
                event.target.value === "MASKED" ? "MASKED" : "LOW",
              )
            }
          >
            <option value="LOW">Show normally</option>
            <option value="MASKED">Show as hidden detail</option>
          </select>
        </label>
        {entry.classSource === "user" ? (
          <p className="answer-bank-muted">Changed by you</p>
        ) : null}
      </td>
    </tr>
  );
}

function SuggestionCard({ suggestion }: { suggestion: AnswerSuggestionView }) {
  return (
    <article
      className="answer-bank-suggestion"
      data-testid={`suggestion-${suggestion.entryId}`}
    >
      <div className="answer-bank-suggestion-head">
        <strong dir="auto">{suggestion.topicLabel}</strong>
        <span className={sensitivityClass(suggestion.sensitivity)}>
          {privacyHandlingLabel(suggestion.sensitivity)}
        </span>
        <span
          className={`answer-bank-badge${
            suggestion.fromOtherRecipients ? " answer-bank-badge-other" : ""
          }`}
          data-testid={`suggestion-source-${suggestion.entryId}`}
        >
          {suggestion.fromOtherRecipients
            ? "from other recipients"
            : "same recipient"}
        </span>
        {suggestion.outdated ? (
          <span className="answer-bank-badge answer-bank-badge-outdated">may be outdated</span>
        ) : null}
      </div>
      <p className="answer-bank-suggestion-pattern" dir="auto">
        {suggestion.answerPattern}
      </p>
      <ul className="answer-bank-suggestion-values">
        {suggestion.values.map((value) => (
          <li key={value.value} dir="auto">
            <code>{value.value}</code> · {value.count}×
            {value.mostRecent ? " · most recent" : ""}
            {value.outdated ? " · may be outdated" : ""}
            {value.fromOtherRecipients ? " · from other recipients" : ""}
          </li>
        ))}
      </ul>
      {suggestion.changeNote ? (
        <p className="answer-bank-suggestion-note" data-testid={`suggestion-change-${suggestion.entryId}`}>
          {suggestion.changeNote}
        </p>
      ) : null}
      <DetailsDisclosure summary="Show details" testId={`suggestion-details-${suggestion.entryId}`}>
        <p className="answer-bank-muted">
          Used {suggestion.timesUsed}× · last used {formatDate(suggestion.lastUsed)} ·
          relationships {suggestion.recipientCategories.join(", ") || "uncategorized"} ·
          aliases {suggestion.recipientAliases.join(", ") || "hidden for other recipients"}
        </p>
      </DetailsDisclosure>
    </article>
  );
}

export interface AnswerBankScreenProps {
  api?: AnswerBankApi;
}

export default function AnswerBankScreen({
  api = tauriAnswerBankApi,
}: AnswerBankScreenProps) {
  const [snapshot, setSnapshot] = useState<AnswerBankSnapshot | null>(null);
  const [loading, setLoading] = useState(true);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [reloadToken, setReloadToken] = useState(0);
  const [busy, setBusy] = useState(false);
  const [outcome, setOutcome] = useState<AnswerBankOutcome | null>(null);
  const [requestError, setRequestError] = useState<string | null>(null);
  const [suggestionLang, setSuggestionLang] = useState("en");
  const [suggestionQuery, setSuggestionQuery] = useState("");
  const [suggestionRecipient, setSuggestionRecipient] = useState("");
  const [suggestionBusy, setSuggestionBusy] = useState(false);
  const [suggestionOutcome, setSuggestionOutcome] = useState<SuggestionOutcome | null>(null);
  const [suggestionError, setSuggestionError] = useState<string | null>(null);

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

  async function handleExtract() {
    setBusy(true);
    setOutcome(null);
    setRequestError(null);
    try {
      const result = await api.extract();
      setOutcome(result);
      if (result.status !== "failure") {
        setSnapshot(result.snapshot);
      }
    } catch (error: unknown) {
      setRequestError(errorMessage(error));
    } finally {
      setBusy(false);
    }
  }

  async function handleSetSensitivity(
    entryId: string,
    sensitivity: "LOW" | "MASKED",
  ) {
    setBusy(true);
    setOutcome(null);
    setRequestError(null);
    try {
      const result = await api.setSensitivity(entryId, sensitivity);
      setOutcome(result);
      if (result.status !== "failure") {
        setSnapshot(result.snapshot);
      }
    } catch (error: unknown) {
      setRequestError(errorMessage(error));
    } finally {
      setBusy(false);
    }
  }

  async function handlePreviewSuggestions(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    setSuggestionBusy(true);
    setSuggestionOutcome(null);
    setSuggestionError(null);
    try {
      const result = await api.previewSuggestions(
        suggestionLang,
        suggestionQuery,
        suggestionRecipient,
      );
      setSuggestionOutcome(result);
    } catch (error: unknown) {
      setSuggestionError(errorMessage(error));
    } finally {
      setSuggestionBusy(false);
    }
  }

  if (loading) {
    return (
      <div className="answer-bank-screen" data-testid="answer-bank-screen">
        <div className="setup-loading" role="status" data-testid="answer-bank-loading">
          <span className="spinner" aria-hidden="true" />
          <p>Loading saved answers…</p>
        </div>
      </div>
    );
  }

  if (loadError || !snapshot) {
    return (
      <div className="answer-bank-screen" data-testid="answer-bank-screen">
        <section
          className="card result-card result-failure"
          role="alert"
          data-testid="answer-bank-load-error"
        >
          <h2>Saved answers screen could not load</h2>
          <p className="failure-message">
            {loadError ?? "Saved answers are unavailable right now."}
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

  const hasData = snapshot.hasBank && snapshot.entries.length > 0;
  const suggestionResult =
    suggestionOutcome?.status === "suggested" ? suggestionOutcome.result : null;
  const policyEntries = Object.entries(snapshot.policy);

  return (
    <div className="answer-bank-screen" data-testid="answer-bank-screen">
      <header className="page-header">
        <p className="eyebrow">Your writing</p>
        <h1>Saved answers</h1>
        <p className="page-lede">
          Reusable answers and commitments from your past emails, ready to suggest while you
          write. Each saved answer has a privacy handling choice: Show normally, Show as hidden
          detail, or Never save.
        </p>
      </header>

      {snapshot.problem ? (
        <section
          className="answer-bank-warning"
          role="alert"
          data-testid="answer-bank-problem"
        >
          <p>{snapshot.problem}</p>
        </section>
      ) : null}

      <section className="answer-bank-section answer-bank-card-head" data-testid="answer-bank-run">
        <div>
          <p className="eyebrow">Find · Sort · Count</p>
          <h2>{snapshot.hasBank ? "Find saved answers again" : "Find saved answers"}</h2>
          <p className="action-note">
            Look through your past emails with personal details hidden and save reusable answers.
            Hidden-detail answers keep real values on this PC only.
          </p>
          {snapshot.updatedAt ? (
            <p className="answer-bank-muted" data-testid="answer-bank-updated">
              Updated {snapshot.updatedAt}
            </p>
          ) : null}
        </div>
        <div className="profile-actions">
          <button
            type="button"
            className="primary-button"
            onClick={() => void handleExtract()}
            disabled={busy}
            aria-busy={busy}
          >
            {busy ? (
              <>
                <span className="spinner" aria-hidden="true" />
                Working…
              </>
            ) : snapshot.hasBank ? (
              "Find saved answers again"
            ) : (
              "Find saved answers"
            )}
          </button>
        </div>
        <DetailsDisclosure summary="Show details" testId="answer-bank-run-details">
          <p className="action-note">
            Reads past emails with hidden details only and writes{" "}
            <code>{snapshot.bankPath}</code> and <code>{snapshot.statePath}</code>. Hidden-detail
            real values go only to values stored on this PC.
            {snapshot.generatedAt ? ` Generated ${snapshot.generatedAt}.` : ""}
          </p>
        </DetailsDisclosure>
      </section>

      {requestError ? (
        <section
          className="card result-card result-failure"
          role="alert"
          data-testid="answer-bank-request-error"
        >
          <h2>Saved answers could not be updated</h2>
          <p className="failure-message">{requestError}</p>
        </section>
      ) : null}

      {outcome?.status === "failure" ? (
        <section
          className="card result-card result-failure"
          role="alert"
          data-testid="answer-bank-error"
          data-error-code={outcome.code}
        >
          <div className="result-heading">
            <span className="status-mark status-mark-failure" aria-hidden="true" />
            <div>
              <p className="eyebrow">Saved answers step failed</p>
              <h2>{outcome.title}</h2>
            </div>
          </div>
          <p className="failure-message">{outcome.message}</p>
          <div className="hint-box" data-testid="answer-bank-error-hint">
            <p className="field-label">What to do next</p>
            <p>{outcome.hint}</p>
          </div>
        </section>
      ) : null}

      {outcome && outcome.status !== "failure" ? (
        <section className="answer-bank-result" data-testid="answer-bank-result">
          <p>
            {outcome.status === "extracted"
              ? `Saved ${outcome.result.counts.entries} answers (${outcome.result.counts.low} shown normally, ${outcome.result.counts.masked} shown as hidden detail; ${outcome.result.neverStoreSkipped} never-save clause(s) skipped).`
              : `Privacy handling changed to ${privacyHandlingLabel(outcome.result.sensitivity ?? "")}${outcome.result.factsMigrated ? ` · ${outcome.result.factsMigrated} real detail(s) saved on this PC` : ""}${outcome.result.factsRemoved ? ` · ${outcome.result.factsRemoved} real detail(s) removed` : ""}.`}
          </p>
        </section>
      ) : null}

      <section
        className="answer-bank-section answer-bank-section-stack"
        aria-labelledby="answer-bank-policy-title"
        data-testid="answer-bank-policy"
      >
        <div className="answer-bank-section-heading">
          <p className="eyebrow">What each choice means</p>
          <h2 id="answer-bank-policy-title">Privacy handling</h2>
          <p className="action-note">
            {snapshot.counts.entries} saved answers · {snapshot.counts.low} shown normally ·{" "}
            {snapshot.counts.masked} shown as hidden detail · {snapshot.neverStoreSkipped}{" "}
            never-save clause(s) skipped
          </p>
        </div>
        <div className="answer-bank-policy-grid">
          {policyEntries.map(([label, items]) => (
            <div className="answer-bank-policy-card" key={label}>
              <h3>{privacyHandlingLabel(label)}</h3>
              <ul>
                {items.map((item) => (
                  <li key={item}>{item}</li>
                ))}
              </ul>
            </div>
          ))}
        </div>
      </section>

      {!hasData ? (
        <section
          className="answer-bank-section answer-bank-empty"
          data-testid="answer-bank-empty"
        >
          <h2>No saved answers yet</h2>
          <p>
            Choose Find saved answers to collect reusable answers and commitments from your past
            emails and choose how each one is shown.
          </p>
        </section>
      ) : (
        <>
          <section
            className="answer-bank-section answer-bank-section-stack"
            aria-labelledby="checkpoint2-title"
            data-testid="checkpoint2-summary"
          >
            <div className="answer-bank-section-heading">
              <p className="eyebrow">Human review</p>
              <h2 id="checkpoint2-title">Review step 2: Saved answers</h2>
              <p className="action-note">
                Topic, count, and privacy handling — review and switch answers between Show
                normally and Show as hidden detail below. Never-save material is always excluded.
              </p>
            </div>
            <div className="answer-bank-table-wrap">
              <table className="answer-bank-table">
                <thead>
                  <tr>
                    <th scope="col">Topic</th>
                    <th scope="col">Language</th>
                    <th scope="col">Count</th>
                    <th scope="col">Privacy handling</th>
                  </tr>
                </thead>
                <tbody>
                  {snapshot.summary.map((row) => (
                    <tr
                      key={row.entryId}
                      data-testid={`checkpoint2-row-${row.entryId}`}
                    >
                      <td>
                        <strong>{row.topicLabel}</strong>
                        <DetailsDisclosure
                          summary="Show details"
                          testId={`checkpoint2-details-${row.entryId}`}
                        >
                          <div className="answer-bank-code">Topic: {row.topic}</div>
                          <div className="answer-bank-code">Entry id: {row.entryId}</div>
                        </DetailsDisclosure>
                      </td>
                      <td>{languageName(row.lang)}</td>
                      <td>{row.count}</td>
                      <td>
                        <span className={sensitivityClass(row.sensitivity)}>
                          {privacyHandlingLabel(row.sensitivity)}
                        </span>
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          </section>

          <section
            className="answer-bank-section answer-bank-section-stack"
            aria-labelledby="answer-bank-table-title"
            data-testid="answer-bank-table"
          >
            <div className="answer-bank-section-heading">
              <p className="eyebrow">Topics · values · history · privacy</p>
              <h2 id="answer-bank-table-title">All saved answers</h2>
            </div>
            <div className="answer-bank-table-wrap">
              <table className="answer-bank-table">
                <thead>
                  <tr>
                    <th scope="col">Topic</th>
                    <th scope="col">Language</th>
                    <th scope="col">Privacy handling</th>
                    <th scope="col">Values &amp; pattern</th>
                    <th scope="col">History</th>
                    <th scope="col">Change privacy</th>
                  </tr>
                </thead>
                <tbody>
                  {snapshot.entries.map((entry) => (
                    <EntryRow
                      key={entry.id}
                      entry={entry}
                      busy={busy}
                      onSetSensitivity={(entryId, sensitivity) =>
                        void handleSetSensitivity(entryId, sensitivity)
                      }
                    />
                  ))}
                </tbody>
              </table>
            </div>
          </section>
        </>
      )}

      <section
        className="answer-bank-section answer-bank-section-stack"
        aria-labelledby="suggestion-preview-title"
        data-testid="suggestion-preview"
      >
        <div className="answer-bank-section-heading">
          <p className="eyebrow">Optional · try a preview</p>
          <h2 id="suggestion-preview-title">Suggested answer preview</h2>
          <p className="action-note">
            Shows up to 5 saved answers in the same language. Hidden-detail answers only appear
            for the same person and show hidden details, not real values. Answers from other
            people are labeled &ldquo;from other recipients&rdquo;; answers older than 12 months
            are flagged &ldquo;may be outdated&rdquo;; the most recent value is shown first.
          </p>
        </div>
        <form className="answer-bank-suggestion-form" onSubmit={handlePreviewSuggestions}>
          <label className="answer-bank-field" htmlFor="suggestion-lang">
            <span>Language</span>
            <select
              id="suggestion-lang"
              data-testid="suggestion-lang"
              value={suggestionLang}
              onChange={(event) => setSuggestionLang(event.target.value)}
              disabled={suggestionBusy}
            >
              <option value="en">English (en)</option>
              <option value="ar">Arabic (ar)</option>
              <option value="mixed">Mixed (mixed)</option>
            </select>
          </label>
          <label className="answer-bank-field" htmlFor="suggestion-query">
            <span>Context</span>
            <input
              id="suggestion-query"
              data-testid="suggestion-query"
              type="text"
              value={suggestionQuery}
              placeholder="e.g. project quote price"
              onChange={(event) => setSuggestionQuery(event.target.value)}
              disabled={suggestionBusy}
            />
          </label>
          <label className="answer-bank-field" htmlFor="suggestion-recipient">
            <span>Recipient alias</span>
            <input
              id="suggestion-recipient"
              data-testid="suggestion-recipient"
              type="text"
              value={suggestionRecipient}
              placeholder="rcpt_client_a"
              onChange={(event) => setSuggestionRecipient(event.target.value)}
              disabled={suggestionBusy}
            />
          </label>
          <button
            type="submit"
            className="secondary-button"
            data-testid="suggestion-preview-button"
            disabled={suggestionBusy}
            aria-busy={suggestionBusy}
          >
            {suggestionBusy ? "Previewing…" : "Preview suggested answers"}
          </button>
        </form>

        {suggestionError ? (
          <section
            className="card result-card result-failure"
            role="alert"
            data-testid="suggestion-request-error"
          >
            <h3>Suggested answer preview could not run</h3>
            <p className="failure-message">{suggestionError}</p>
          </section>
        ) : null}

        {suggestionOutcome?.status === "failure" ? (
          <section
            className="card result-card result-failure"
            role="alert"
            data-testid="suggestion-error"
            data-error-code={suggestionOutcome.code}
          >
            <h3>{suggestionOutcome.title}</h3>
            <p className="failure-message">{suggestionOutcome.message}</p>
            <p className="action-note">{suggestionOutcome.hint}</p>
          </section>
        ) : null}

        {suggestionResult ? (
          <div data-testid="suggestion-result">
            <p className="answer-bank-muted">
              {suggestionResult.count} suggested answer(s) in{" "}
              {languageName(suggestionResult.lang)}
            </p>
            <DetailsDisclosure summary="Technical details" testId="suggestion-result-details">
              <p className="answer-bank-muted">
                For recipient <code>{suggestionResult.recipient}</code> ·{" "}
                {suggestionResult.candidates} candidate(s) · language{" "}
                <code>{suggestionResult.lang}</code>
              </p>
            </DetailsDisclosure>
            {suggestionResult.suggestions.length === 0 ? (
              <p className="answer-bank-muted" data-testid="suggestion-empty">
                No matching saved answers for this language, context, and recipient.
              </p>
            ) : (
              <div className="answer-bank-suggestions">
                {suggestionResult.suggestions.map((suggestion) => (
                  <SuggestionCard key={suggestion.entryId} suggestion={suggestion} />
                ))}
              </div>
            )}
          </div>
        ) : null}
      </section>

      <SuggestionFeedbackPanel />
    </div>
  );
}
