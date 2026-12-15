import { useState } from "react";

import { tauriLearningApi } from "./learningApi";
import type { LearningApi } from "./learningApi";
import type { LessonsApi } from "./lessonsApi";
import RememberPreferencePrompt from "./RememberPreferencePrompt";
import type {
  DraftOptionView,
  DraftView,
  LearningEditResultView,
  LearningFailureView,
  LearningFinalResultView,
  LearningOutcome,
  LearningResultView,
} from "./types";
import "./learning.css";

function errorMessage(error: unknown): string {
  if (typeof error === "string") {
    return error;
  }
  if (error instanceof Error) {
    return error.message;
  }
  return String(error);
}

function optionLabel(option: DraftOptionView): string {
  return option.variationLabel?.trim() ? option.variationLabel : `Option ${option.index}`;
}

function formatWeight(value: number): string {
  return value.toFixed(3);
}

function formatDelta(value: number): string {
  return value >= 0 ? `+${value}` : `${value}`;
}

export interface LearningPanelProps {
  draft: DraftView;
  api?: LearningApi;
  lessonsApi?: LessonsApi;
}

export default function LearningPanel({
  draft,
  api = tauriLearningApi,
  lessonsApi,
}: LearningPanelProps) {
  const options = [...draft.options].sort((left, right) => left.index - right.index);
  const initialOption = options[0] ?? null;
  const [pickedIndex, setPickedIndex] = useState<number | null>(
    initialOption ? initialOption.index : null,
  );
  const [editOptionIndex, setEditOptionIndex] = useState<number>(
    initialOption ? initialOption.index : 1,
  );
  const [editSubject, setEditSubject] = useState(initialOption?.subject ?? "");
  const [editBody, setEditBody] = useState(initialOption?.body ?? "");
  const [critique, setCritique] = useState("");
  const [currentFinal, setCurrentFinal] = useState<{
    optionIndex: number;
    subject: string;
    body: string;
    edited: boolean;
    editId: string | null;
  }>({
    optionIndex: initialOption ? initialOption.index : 1,
    subject: initialOption?.subject ?? "",
    body: initialOption?.body ?? "",
    edited: false,
    editId: null,
  });
  const [lastResult, setLastResult] = useState<LearningResultView | null>(null);
  const [editResult, setEditResult] = useState<LearningEditResultView | null>(null);
  const [finalResult, setFinalResult] = useState<LearningFinalResultView | null>(null);
  const [busyAction, setBusyAction] = useState<"pick" | "edit" | "final" | null>(null);
  const [failure, setFailure] = useState<LearningFailureView | null>(null);
  const [invalid, setInvalid] = useState<{ field: string; message: string } | null>(null);
  const [requestError, setRequestError] = useState<string | null>(null);

  const busy = busyAction !== null;

  function optionFor(index: number): DraftOptionView | null {
    return options.find((option) => option.index === index) ?? null;
  }

  function clearMessages() {
    setFailure(null);
    setInvalid(null);
    setRequestError(null);
  }

  function handleOutcomeError(outcome: Exclude<LearningOutcome, { status: "completed" }>) {
    if (outcome.status === "invalid") {
      setInvalid({ field: outcome.field, message: outcome.message });
    } else {
      setFailure({
        code: outcome.code,
        title: outcome.title,
        message: outcome.message,
        hint: outcome.hint,
      });
    }
  }

  function handleEditOptionChange(index: number) {
    setEditOptionIndex(index);
    const option = optionFor(index);
    if (!option) {
      return;
    }
    setEditSubject(option.subject);
    setEditBody(option.body);
    setEditResult(null);
    setCurrentFinal({
      optionIndex: index,
      subject: option.subject,
      body: option.body,
      edited: false,
      editId: null,
    });
    clearMessages();
  }

  async function handlePick(index: number) {
    clearMessages();
    setBusyAction("pick");
    try {
      const outcome = await api.pick({ draftId: draft.id, optionIndex: index });
      if (outcome.status === "completed") {
        const result = outcome.result;
        setLastResult(result);
        setFinalResult(null);
        setEditResult(null);
        setPickedIndex(index);
        const option = optionFor(index);
        if (option) {
          setEditOptionIndex(index);
          setEditSubject(option.subject);
          setEditBody(option.body);
          setCurrentFinal({
            optionIndex: index,
            subject: option.subject,
            body: option.body,
            edited: false,
            editId: null,
          });
        }
      } else {
        handleOutcomeError(outcome);
      }
    } catch (error: unknown) {
      setRequestError(errorMessage(error));
    } finally {
      setBusyAction(null);
    }
  }

  async function handleApplyEdit() {
    clearMessages();
    setBusyAction("edit");
    try {
      const trimmedCritique = critique.trim();
      const outcome = await api.edit({
        draftId: draft.id,
        optionIndex: editOptionIndex,
        subject: editSubject,
        body: editBody,
        critique: trimmedCritique.length > 0 ? trimmedCritique : null,
      });
      if (outcome.status === "completed") {
        const result = outcome.result;
        setLastResult(result);
        setEditResult(result.edit);
        setFinalResult(null);
        if (result.edit) {
          setCurrentFinal({
            optionIndex: editOptionIndex,
            subject: editSubject,
            body: editBody,
            edited: true,
            editId: result.edit.editId,
          });
        }
      } else {
        handleOutcomeError(outcome);
      }
    } catch (error: unknown) {
      setRequestError(errorMessage(error));
    } finally {
      setBusyAction(null);
    }
  }

  async function handleFinalize() {
    clearMessages();
    setBusyAction("final");
    try {
      const outcome = await api.finalize({
        draftId: draft.id,
        optionIndex: currentFinal.optionIndex,
        subject: currentFinal.subject,
        body: currentFinal.body,
      });
      if (outcome.status === "completed") {
        const result = outcome.result;
        setLastResult(result);
        setFinalResult(result.final);
      } else {
        handleOutcomeError(outcome);
      }
    } catch (error: unknown) {
      setRequestError(errorMessage(error));
    } finally {
      setBusyAction(null);
    }
  }

  const weights = lastResult?.weights;
  const avoidedAdded = lastResult?.avoidedPhrasesAdded ?? [];

  return (
    <section className="card learning-panel" data-testid="learning-panel">
      <div className="learning-head">
        <div>
          <p className="eyebrow">Stage 8 · Learning</p>
          <h2>Pick, Edit, and Final</h2>
        </div>
        <div className="learning-badges">
          <span className="learning-badge" data-testid="learning-mode">
            {draft.mode === "reply" ? "reply mode" : "draft mode"}
          </span>
          <span className="learning-badge">
            {draft.type} · {draft.request.language}
          </span>
        </div>
      </div>
      <p className="learning-muted">
        Pick logs the choice and updates Variation weights; Edit diffs your change and keeps the
        raw pair only in the Private Zone; Final redacts locally and promotes the redacted text as
        <code> approved_draft</code> (capped at 40% in retrieval). Every change snapshots
        <code> profile/history/</code> first and appends <code>profile/CHANGELOG.md</code>.
      </p>

      <div className="learning-section" data-testid="learning-pick-section">
        <h3>Pick 1/2/3</h3>
        <div className="learning-pick-row">
          {options.map((option) => (
            <button
              key={`pick-${option.index}`}
              type="button"
              className={`secondary-button learning-pick-button${
                pickedIndex === option.index ? " learning-pick-button-active" : ""
              }`}
              data-testid={`learning-pick-${option.index}`}
              aria-pressed={pickedIndex === option.index}
              disabled={busy}
              onClick={() => void handlePick(option.index)}
            >
              Pick {option.index} — {optionLabel(option)}
            </button>
          ))}
        </div>
        {pickedIndex !== null ? (
          <p className="learning-muted" data-testid="learning-picked">
            Picked Option {pickedIndex}
            {currentFinal.edited ? "" : " · Final currently uses this Option unless edited below."}
          </p>
        ) : null}
      </div>

      <div className="learning-section" data-testid="learning-edit-section">
        <h3>Edit</h3>
        <div className="learning-form-row">
          <label className="learning-field" htmlFor="learning-edit-option">
            <span>Edit Option</span>
            <select
              id="learning-edit-option"
              data-testid="learning-edit-option"
              value={editOptionIndex}
              disabled={busy}
              onChange={(event) => handleEditOptionChange(Number(event.target.value))}
            >
              {options.map((option) => (
                <option key={`edit-${option.index}`} value={option.index}>
                  Option {option.index} — {optionLabel(option)}
                </option>
              ))}
            </select>
          </label>
          <label className="learning-field" htmlFor="learning-edit-subject">
            <span>Edit subject</span>
            <input
              id="learning-edit-subject"
              data-testid="learning-edit-subject"
              type="text"
              dir="auto"
              value={editSubject}
              disabled={busy}
              onChange={(event) => setEditSubject(event.target.value)}
            />
          </label>
        </div>
        <label className="learning-field" htmlFor="learning-edit-body">
          <span>Edit body</span>
          <textarea
            id="learning-edit-body"
            data-testid="learning-edit-body"
            dir="auto"
            value={editBody}
            disabled={busy}
            rows={7}
            onChange={(event) => setEditBody(event.target.value)}
          />
        </label>
        <label className="learning-field" htmlFor="learning-critique">
          <span>Critique (optional)</span>
          <textarea
            id="learning-critique"
            data-testid="learning-critique"
            dir="auto"
            value={critique}
            disabled={busy}
            rows={2}
            placeholder='e.g. Avoid "I hope this email finds you well"'
            onChange={(event) => setCritique(event.target.value)}
          />
          <span className="learning-muted">
            Criticized or removed phrases feed <code>profile/avoid_phrases.txt</code>.
          </span>
        </label>
        <div className="profile-actions">
          <button
            type="button"
            className="secondary-button"
            data-testid="learning-edit-apply"
            disabled={busy}
            aria-busy={busyAction === "edit"}
            onClick={() => void handleApplyEdit()}
          >
            {busyAction === "edit" ? "Applying edit…" : "Apply edit"}
          </button>
        </div>

        {editResult ? (
          <div className="learning-edit-result" data-testid="learning-edit-result">
            <div className="learning-field-block">
              <span className="learning-field-label">New version (redacted)</span>
              <div className="learning-new-version" data-testid="learning-new-version">
                <p className="learning-subject" dir="auto" data-testid="learning-new-subject">
                  {editResult.final.subject}
                </p>
                <pre dir="auto" data-testid="learning-new-body">
                  {editResult.final.body}
                </pre>
              </div>
              <p className="learning-muted">
                Raw pair saved only in the Private Zone (
                <code data-testid="learning-private-path">{editResult.privatePath}</code>);
                redacted copy in <code>{editResult.feedbackPath}</code>.
              </p>
            </div>
            <div className="learning-diff" data-testid="learning-diff">
              <p className="learning-field-label">Draft → Final diff</p>
              <p data-testid="learning-diff-length">
                Length: {editResult.diff.originalWords} → {editResult.diff.finalWords} words (
                {formatDelta(editResult.diff.wordDelta)})
              </p>
              <p data-testid="learning-diff-greeting">
                Greeting {editResult.diff.greetingChanged ? "changed" : "unchanged"}:{" "}
                <code>{editResult.diff.greetingBefore || "(none)"}</code> →{" "}
                <code>{editResult.diff.greetingAfter || "(none)"}</code>
              </p>
              <p data-testid="learning-diff-signoff">
                Sign-off {editResult.diff.signoffChanged ? "changed" : "unchanged"}:{" "}
                <code>{editResult.diff.signoffBefore || "(none)"}</code> →{" "}
                <code>{editResult.diff.signoffAfter || "(none)"}</code>
              </p>
              <p data-testid="learning-diff-removed">
                Removed phrases:{" "}
                {editResult.diff.removedPhrases.length === 0
                  ? "none"
                  : editResult.diff.removedPhrases.join(" · ")}
              </p>
              <p data-testid="learning-diff-added">
                Added phrases:{" "}
                {editResult.diff.addedPhrases.length === 0
                  ? "none"
                  : editResult.diff.addedPhrases.join(" · ")}
              </p>
            </div>
          </div>
        ) : null}
        {avoidedAdded.length > 0 ? (
          <p className="learning-avoid" data-testid="learning-avoid-added">
            Added to avoid list: {avoidedAdded.join(" · ")}
          </p>
        ) : null}
        {lastResult?.lesson ? (
          <div className="learning-lesson" data-testid="learning-lesson">
            <p
              className="learning-lesson-summary"
              data-testid="learning-lesson-summary"
              data-outcome={lastResult.lesson.outcome}
            >
              {lastResult.lesson.summary}
            </p>
            {lastResult.lesson.rule ? (
              <p className="learning-lesson-rule" data-testid="learning-lesson-rule">
                Lesson: <strong>{lastResult.lesson.rule.text}</strong> · provenance: edit{" "}
                <code>{lastResult.lesson.rule.provenance.editId}</code> (
                {lastResult.lesson.rule.provenance.mode}) ·{" "}
                {lastResult.lesson.rule.provenance.reason}
              </p>
            ) : null}
            {lastResult.lesson.conflict && lastResult.lesson.conflict.superseded.length > 0 ? (
              <p className="learning-lesson-conflict" data-testid="learning-lesson-conflict">
                Newer Lesson wins over {lastResult.lesson.conflict.superseded.length} older
                conflicting Lesson(s); noted in profile/CHANGELOG.md.
              </p>
            ) : null}
            {lastResult.lesson.pendingQuestion ? (
              <RememberPreferencePrompt
                question={lastResult.lesson.pendingQuestion}
                api={lessonsApi}
                testIdPrefix="learning-lesson-prompt"
              />
            ) : null}
          </div>
        ) : null}
      </div>

      <div className="learning-section" data-testid="learning-final-section">
        <h3>Final</h3>
        <p className="learning-muted" data-testid="learning-final-source">
          Final source: Option {currentFinal.optionIndex}
          {currentFinal.edited ? " (edited version)" : " (as chosen)"}.
        </p>
        <div className="profile-actions">
          <button
            type="button"
            className="primary-button"
            data-testid="learning-final"
            disabled={busy}
            aria-busy={busyAction === "final"}
            onClick={() => void handleFinalize()}
          >
            {busyAction === "final" ? "Redacting and promoting Final…" : "Approve as Final"}
          </button>
        </div>
        {finalResult ? (
          <div className="learning-final-result" data-testid="learning-final-result">
            <p>
              Final <code data-testid="learning-final-id">{finalResult.finalId}</code>{" "}
              {finalResult.promoted ? "promoted" : "saved"} as{" "}
              <code data-testid="learning-final-source-badge">{finalResult.source}</code>
              {finalResult.promoted ? ` in index (${finalResult.indexId})` : ""}.
            </p>
            <div className="learning-new-version" data-testid="learning-final-version">
              <p className="learning-subject" dir="auto">
                {finalResult.subject}
              </p>
              <pre dir="auto">{finalResult.body}</pre>
            </div>
            <p className="learning-muted">
              Retrieval caps approved drafts at {Math.round(finalResult.capFraction * 100)}% · Raw
              final only in Private Zone (<code>{finalResult.privatePath}</code>).
            </p>
          </div>
        ) : null}
      </div>

      {busyAction ? (
        <p className="learning-busy" role="status" data-testid="learning-busy">
          <span className="spinner" aria-hidden="true" /> Saving {busyAction}…
        </p>
      ) : null}

      {failure ? (
        <section
          className="result-card result-failure learning-error"
          role="alert"
          data-testid="learning-error"
          data-error-code={failure.code}
        >
          <div className="result-heading">
            <span className="status-mark status-mark-failure" aria-hidden="true" />
            <div>
              <p className="eyebrow">Learning action failed</p>
              <h2>{failure.title}</h2>
            </div>
          </div>
          <p className="failure-message">{failure.message}</p>
          <div className="hint-box" data-testid="learning-error-hint">
            <p className="field-label">What to do next</p>
            <p>{failure.hint}</p>
          </div>
        </section>
      ) : null}

      {invalid ? (
        <p className="learning-invalid" role="alert" data-testid="learning-invalid">
          {invalid.field}: {invalid.message}
        </p>
      ) : null}

      {requestError ? (
        <p className="learning-invalid" role="alert" data-testid="learning-request-error">
          {requestError}
        </p>
      ) : null}

      {lastResult ? (
        <section className="learning-success" role="status" data-testid="learning-success">
          <p className="learning-summary" data-testid="learning-summary">
            {lastResult.summary}
          </p>
          {weights?.updated ? (
            <div className="learning-weights" data-testid="learning-weights">
              <p className="learning-field-label">
                Variation weights (min share {Math.round(weights.minShare * 100)}%)
              </p>
              <ul>
                {weights.changes.map((change) => (
                  <li key={change.variationId} data-testid={`learning-weight-${change.variationId}`}>
                    {change.label}: {formatWeight(change.before)} → {formatWeight(change.after)} ·{" "}
                    {change.picks} pick(s)
                  </li>
                ))}
              </ul>
            </div>
          ) : null}
          {weights?.categoryPreference ? (
            <p className="learning-preference" data-testid="learning-category-preference">
              Category preference: <strong>{weights.categoryPreference.category}</strong> prefers{" "}
              <strong>{weights.categoryPreference.label}</strong> (
              {weights.categoryPreference.streak} consistent picks).
            </p>
          ) : null}
          <p className="learning-muted" data-testid="learning-snapshot">
            Snapshot: <code>{lastResult.snapshotPath}</code> · Changelog:{" "}
            <code>{lastResult.changelogPath}</code>
          </p>
        </section>
      ) : null}
    </section>
  );
}
