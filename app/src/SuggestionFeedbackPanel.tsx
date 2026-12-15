import { FormEvent, useState } from "react";

import { tauriSuggestionFeedbackApi } from "./suggestionFeedbackApi";
import type { SuggestionFeedbackApi } from "./suggestionFeedbackApi";
import type {
  AnswerSuggestionView,
  DraftSuggestionsOutcome,
  SuggestionFeedbackInput,
  SuggestionFeedbackOutcome,
  SuggestionValueView,
} from "./types";
import "./suggestionFeedback.css";

function errorMessage(error: unknown): string {
  if (typeof error === "string") {
    return error;
  }
  if (error instanceof Error) {
    return error.message;
  }
  return String(error);
}

interface ChangeDraft {
  from: string;
  toText: string;
}

export interface SuggestionFeedbackPanelProps {
  api?: SuggestionFeedbackApi;
  defaultLanguage?: string;
  defaultRecipient?: string;
}

/**
 * Suggestion feedback review panel: previews Safe Zone Suggestions for a
 * language/recipient/context and offers accept / reject-topic / change
 * affordances that update the Answer Bank through the ticket 20 workflow.
 */
export default function SuggestionFeedbackPanel({
  api = tauriSuggestionFeedbackApi,
  defaultLanguage = "en",
  defaultRecipient = "",
}: SuggestionFeedbackPanelProps) {
  const [language, setLanguage] = useState(defaultLanguage);
  const [recipient, setRecipient] = useState(defaultRecipient);
  const [context, setContext] = useState("");
  const [loading, setLoading] = useState(false);
  const [preview, setPreview] = useState<DraftSuggestionsOutcome | null>(null);
  const [previewError, setPreviewError] = useState<string | null>(null);
  const [accepted, setAccepted] = useState<Record<string, boolean>>({});
  const [rejected, setRejected] = useState<Record<string, boolean>>({});
  const [changeDrafts, setChangeDrafts] = useState<Record<string, ChangeDraft>>({});
  const [submitting, setSubmitting] = useState(false);
  const [outcome, setOutcome] = useState<SuggestionFeedbackOutcome | null>(null);
  const [recordError, setRecordError] = useState<string | null>(null);

  const view = preview?.status === "suggested" ? preview.view : null;
  const suggestions = view?.suggestions ?? [];

  const selectedItems: Array<{ suggestion: AnswerSuggestionView; value: SuggestionValueView }> =
    [];
  for (const suggestion of suggestions) {
    for (const value of suggestion.values) {
      if (accepted[`${suggestion.entryId}|${value.value}`]) {
        selectedItems.push({ suggestion, value });
      }
    }
  }
  const rejectedItems = suggestions.filter((suggestion) => rejected[suggestion.entryId]);
  const changeItems = suggestions
    .map((suggestion) => ({
      suggestion,
      draft: changeDrafts[suggestion.entryId],
    }))
    .filter(
      (item): item is { suggestion: AnswerSuggestionView; draft: ChangeDraft } =>
        Boolean(item.draft && item.draft.toText.trim()),
    );
  const canSubmit =
    !submitting &&
    (selectedItems.length > 0 || rejectedItems.length > 0 || changeItems.length > 0);

  function resetFeedback() {
    setAccepted({});
    setRejected({});
    setChangeDrafts({});
  }

  async function handlePreview(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    setLoading(true);
    setPreviewError(null);
    setOutcome(null);
    setRecordError(null);
    resetFeedback();
    try {
      const result = await api.preview(language, recipient, context);
      setPreview(result);
    } catch (error: unknown) {
      setPreviewError(errorMessage(error));
    } finally {
      setLoading(false);
    }
  }

  function toggleAccepted(entryId: string, value: string) {
    const key = `${entryId}|${value}`;
    setAccepted((current) => ({ ...current, [key]: !current[key] }));
  }

  function toggleRejected(suggestion: AnswerSuggestionView) {
    setRejected((current) => {
      const next = { ...current };
      if (next[suggestion.entryId]) {
        delete next[suggestion.entryId];
      } else {
        next[suggestion.entryId] = true;
      }
      return next;
    });
  }

  function updateChange(entryId: string, field: keyof ChangeDraft, value: string) {
    setChangeDrafts((current) => {
      const existing = current[entryId] ?? { from: "", toText: "" };
      return { ...current, [entryId]: { ...existing, [field]: value } };
    });
  }

  async function handleSubmit() {
    if (!canSubmit) {
      return;
    }
    setSubmitting(true);
    setOutcome(null);
    setRecordError(null);
    const input: SuggestionFeedbackInput = {
      language,
      recipient,
      selected: selectedItems.map(({ suggestion, value }) => ({
        entryId: suggestion.entryId,
        topic: suggestion.topic,
        value: value.value,
        source: suggestion.source,
        sensitivity: suggestion.sensitivity,
      })),
      rejected: rejectedItems.map((suggestion) => ({
        entryId: suggestion.entryId,
        topic: suggestion.topic,
        lang: suggestion.lang,
      })),
      changes: changeItems.map(({ suggestion, draft }) => ({
        entryId: suggestion.entryId,
        topic: suggestion.topic,
        from: draft.from || suggestion.values[0]?.value || "",
        toText: draft.toText.trim(),
      })),
    };
    try {
      const result = await api.record(input);
      setOutcome(result);
      if (result.status === "applied") {
        resetFeedback();
      }
    } catch (error: unknown) {
      setRecordError(errorMessage(error));
    } finally {
      setSubmitting(false);
    }
  }

  return (
    <section
      className="card suggestion-feedback-panel"
      aria-labelledby="suggestion-feedback-title"
      data-testid="suggestion-feedback-panel"
    >
      <div className="suggestion-feedback-head">
        <div>
          <p className="eyebrow">Stage 8 · Suggestion feedback</p>
          <h2 id="suggestion-feedback-title">Suggestion feedback review</h2>
          <p className="suggestion-feedback-muted">
            Accept a Suggestion to raise that value&apos;s count and recency; reject a topic 3+
            times to lower its rank; change a value to record the newer value and change date.
            Every feedback step snapshots <code>profile/history/</code> first and appends{" "}
            <code>profile/CHANGELOG.md</code>. Lessons derive only from redacted feedback. MASKED
            values stay placeholders only.
          </p>
        </div>
      </div>

      <form className="suggestion-feedback-form" onSubmit={handlePreview}>
        <label className="suggestion-feedback-field" htmlFor="feedback-language">
          <span>Language</span>
          <select
            id="feedback-language"
            data-testid="feedback-language"
            value={language}
            onChange={(event) => setLanguage(event.target.value)}
            disabled={loading || submitting}
          >
            <option value="en">English (en)</option>
            <option value="ar">Arabic (ar)</option>
            <option value="mixed">Mixed (mixed)</option>
          </select>
        </label>
        <label className="suggestion-feedback-field" htmlFor="feedback-recipient">
          <span>Recipient Alias</span>
          <input
            id="feedback-recipient"
            data-testid="feedback-recipient"
            type="text"
            value={recipient}
            placeholder="rcpt_client_a"
            onChange={(event) => setRecipient(event.target.value)}
            disabled={loading || submitting}
          />
        </label>
        <label
          className="suggestion-feedback-field suggestion-feedback-field-wide"
          htmlFor="feedback-context"
        >
          <span>Context</span>
          <input
            id="feedback-context"
            data-testid="feedback-context"
            type="text"
            value={context}
            placeholder="e.g. delivery report timeline and project quote"
            onChange={(event) => setContext(event.target.value)}
            disabled={loading || submitting}
          />
        </label>
        <button
          type="submit"
          className="secondary-button"
          data-testid="feedback-load"
          disabled={loading || !language || !recipient.trim() || !context.trim()}
          aria-busy={loading}
        >
          {loading ? "Loading suggestions…" : "Load suggestions"}
        </button>
      </form>

      {loading ? (
        <p className="suggestion-feedback-status" role="status" data-testid="feedback-loading">
          <span className="spinner" aria-hidden="true" /> Loading Safe Zone suggestions…
        </p>
      ) : null}

      {previewError ? (
        <section
          className="card result-card result-failure"
          role="alert"
          data-testid="feedback-request-error"
        >
          <h4>Suggestions could not load</h4>
          <p className="failure-message">{previewError}</p>
        </section>
      ) : null}

      {preview?.status === "invalid" ? (
        <p className="suggestion-feedback-invalid" role="alert" data-testid="feedback-preview-invalid">
          {preview.field}: {preview.message}
        </p>
      ) : null}

      {preview?.status === "failure" ? (
        <section
          className="card result-card result-failure"
          role="alert"
          data-testid="feedback-preview-error"
          data-error-code={preview.code}
        >
          <h4>{preview.title}</h4>
          <p className="failure-message">{preview.message}</p>
          <p className="action-note">{preview.hint}</p>
        </section>
      ) : null}

      {view ? (
        <div className="suggestion-feedback-result" data-testid="feedback-preview">
          {view.note ? (
            <p className="suggestion-feedback-muted" data-testid="feedback-note">
              {view.note}
            </p>
          ) : null}
          {suggestions.length === 0 ? (
            <p className="suggestion-feedback-muted" data-testid="feedback-empty">
              No suggestions to review for this language, recipient, and context.
            </p>
          ) : (
            <>
              <div className="suggestion-feedback-list">
                {suggestions.map((suggestion) => {
                  const draft = changeDrafts[suggestion.entryId];
                  const changeFrom =
                    draft?.from ?? suggestion.values[0]?.value ?? "";
                  return (
                    <article
                      key={suggestion.entryId}
                      className="suggestion-feedback-card"
                      data-testid={`feedback-suggestion-${suggestion.entryId}`}
                    >
                      <div className="suggestion-feedback-card-head">
                        <strong dir="auto">{suggestion.topicLabel}</strong>
                        <span
                          className={`suggestion-feedback-badge${
                            suggestion.sensitivity === "MASKED"
                              ? " suggestion-feedback-badge-masked"
                              : ""
                          }`}
                        >
                          {suggestion.sensitivity}
                        </span>
                        <span className="suggestion-feedback-badge">
                          {suggestion.fromOtherRecipients
                            ? "from other recipients"
                            : "same recipient"}
                        </span>
                        {suggestion.rankLowered ? (
                          <span
                            className="suggestion-feedback-badge suggestion-feedback-badge-lowered"
                            data-testid={`feedback-lowered-${suggestion.entryId}`}
                          >
                            rank lowered after {suggestion.rejectionCount} rejections
                          </span>
                        ) : null}
                        <button
                          type="button"
                          className={`secondary-button suggestion-feedback-reject${
                            rejected[suggestion.entryId]
                              ? " suggestion-feedback-reject-active"
                              : ""
                          }`}
                          data-testid={`feedback-reject-${suggestion.entryId}`}
                          aria-pressed={Boolean(rejected[suggestion.entryId])}
                          disabled={submitting}
                          onClick={() => toggleRejected(suggestion)}
                        >
                          {rejected[suggestion.entryId] ? "Rejected topic" : "Reject topic"}
                        </button>
                      </div>
                      <p className="suggestion-feedback-pattern" dir="auto">
                        {suggestion.answerPattern}
                      </p>
                      {suggestion.changeNote ? (
                        <p
                          className="suggestion-feedback-change-note"
                          data-testid={`feedback-change-note-${suggestion.entryId}`}
                        >
                          {suggestion.changeNote}
                        </p>
                      ) : null}
                      <ul className="suggestion-feedback-values">
                        {suggestion.values.map((value, index) => {
                          const key = `${suggestion.entryId}|${value.value}`;
                          const isAccepted = Boolean(accepted[key]);
                          return (
                            <li key={key} className="suggestion-feedback-value-row">
                              <div className="suggestion-feedback-value-copy" dir="auto">
                                <code>{value.value}</code> · {value.count}× used
                                {value.mostRecent ? " · most recent" : ""}
                                {value.outdated ? " · may be outdated" : ""}
                              </div>
                              <button
                                type="button"
                                className={`secondary-button suggestion-feedback-accept${
                                  isAccepted ? " suggestion-feedback-accept-active" : ""
                                }`}
                                data-testid={`feedback-accept-${suggestion.entryId}-${index}`}
                                aria-pressed={isAccepted}
                                disabled={submitting}
                                onClick={() => toggleAccepted(suggestion.entryId, value.value)}
                              >
                                {isAccepted ? "Accepted" : "Accept"}
                              </button>
                            </li>
                          );
                        })}
                      </ul>
                      <div className="suggestion-feedback-change-row">
                        <label
                          className="suggestion-feedback-field"
                          htmlFor={`feedback-change-from-${suggestion.entryId}`}
                        >
                          <span>Change value (replaces)</span>
                          <select
                            id={`feedback-change-from-${suggestion.entryId}`}
                            data-testid={`feedback-change-from-${suggestion.entryId}`}
                            value={changeFrom}
                            disabled={submitting}
                            onChange={(event) =>
                              updateChange(suggestion.entryId, "from", event.target.value)
                            }
                          >
                            {suggestion.values.map((value) => (
                              <option key={value.value} value={value.value}>
                                {value.value}
                              </option>
                            ))}
                          </select>
                        </label>
                        <label
                          className="suggestion-feedback-field"
                          htmlFor={`feedback-change-to-${suggestion.entryId}`}
                        >
                          <span>New value</span>
                          <input
                            id={`feedback-change-to-${suggestion.entryId}`}
                            data-testid={`feedback-change-to-${suggestion.entryId}`}
                            type="text"
                            dir="auto"
                            value={draft?.toText ?? ""}
                            placeholder="e.g. within 2 weeks"
                            disabled={submitting}
                            onChange={(event) =>
                              updateChange(suggestion.entryId, "toText", event.target.value)
                            }
                          />
                        </label>
                      </div>
                    </article>
                  );
                })}
              </div>
              <div className="suggestion-feedback-actions">
                <button
                  type="button"
                  className="primary-button"
                  data-testid="feedback-submit"
                  disabled={!canSubmit}
                  aria-busy={submitting}
                  onClick={() => void handleSubmit()}
                >
                  {submitting ? "Recording feedback…" : "Record feedback"}
                </button>
                <span className="suggestion-feedback-muted">
                  {selectedItems.length} accepted · {rejectedItems.length} rejected topic(s) ·{" "}
                  {changeItems.length} change(s)
                </span>
              </div>
            </>
          )}
        </div>
      ) : null}

      {recordError ? (
        <section
          className="card result-card result-failure"
          role="alert"
          data-testid="feedback-request-error"
        >
          <h4>Feedback could not be recorded</h4>
          <p className="failure-message">{recordError}</p>
        </section>
      ) : null}

      {outcome?.status === "invalid" ? (
        <p className="suggestion-feedback-invalid" role="alert" data-testid="feedback-invalid">
          {outcome.field}: {outcome.message}
        </p>
      ) : null}

      {outcome?.status === "failure" ? (
        <section
          className="card result-card result-failure"
          role="alert"
          data-testid="feedback-error"
          data-error-code={outcome.code}
        >
          <h4>{outcome.title}</h4>
          <p className="failure-message">{outcome.message}</p>
          <p className="action-note">{outcome.hint}</p>
        </section>
      ) : null}

      {outcome?.status === "applied" ? (
        <section className="suggestion-feedback-applied" role="status" data-testid="feedback-applied">
          <p className="suggestion-feedback-summary" data-testid="feedback-summary">
            {outcome.result.summary}
          </p>
          <p className="suggestion-feedback-muted">
            Counts: {outcome.result.counts.accepted} accepted · {outcome.result.counts.custom}{" "}
            custom · {outcome.result.counts.changes} change(s) ·{" "}
            {outcome.result.counts.rejections} rejection(s) ·{" "}
            {outcome.result.counts.neverStoreRejected} NEVER STORE dropped · snapshot{" "}
            <code>{outcome.result.snapshotPath}</code> · changelog{" "}
            <code>{outcome.result.changelogPath}</code>
          </p>
          {outcome.result.changes.length > 0 ? (
            <ul className="suggestion-feedback-applied-list" data-testid="feedback-changes">
              {outcome.result.changes.map((change, index) => (
                <li key={`${change.entryId}-${index}`} dir="auto">
                  Changed <code>{change.from}</code> → <code>{change.to}</code> on{" "}
                  {change.date}
                </li>
              ))}
            </ul>
          ) : null}
          {outcome.result.rejections.length > 0 ? (
            <ul
              className="suggestion-feedback-applied-list"
              data-testid="feedback-rejections"
            >
              {outcome.result.rejections.map((rejection, index) => (
                <li key={`${rejection.topic}-${index}`}>
                  Topic <strong>{rejection.topic}</strong> rejected ({rejection.count}×)
                  {rejection.rankLowered
                    ? ` · rank lowered (penalty ${rejection.rankPenalty})`
                    : " · below the 3-rejection threshold"}
                </li>
              ))}
            </ul>
          ) : null}
          <details className="suggestion-feedback-details">
            <summary>Updated Answer Bank snapshot</summary>
            <p className="suggestion-feedback-muted">
              {outcome.snapshot.counts.entries} entries · {outcome.snapshot.counts.low} LOW ·{" "}
              {outcome.snapshot.counts.masked} MASKED · updated {outcome.snapshot.updatedAt}
            </p>
          </details>
        </section>
      ) : null}
    </section>
  );
}
