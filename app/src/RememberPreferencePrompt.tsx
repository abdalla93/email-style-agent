import { useState } from "react";

import DetailsDisclosure from "./DetailsDisclosure";
import { tauriLessonsApi } from "./lessonsApi";
import type { LessonsApi } from "./lessonsApi";
import type {
  LessonConfirmOutcome,
  LessonConfirmResultView,
  LessonPendingQuestionView,
  LessonsSnapshot,
} from "./types";

function errorMessage(error: unknown): string {
  if (typeof error === "string") {
    return error;
  }
  if (error instanceof Error) {
    return error.message;
  }
  return String(error);
}

export interface RememberPreferencePromptProps {
  question: LessonPendingQuestionView;
  api?: LessonsApi;
  testIdPrefix?: string;
  showResult?: boolean;
  onResolved?: (
    result: LessonConfirmResultView,
    snapshot: LessonsSnapshot | null,
  ) => void;
}

/**
 * The "Should I remember this as a general preference?" confirmation flow.
 * Accept turns the proposed pattern into a learned preference in profile/lessons.md;
 * decline/Don't save as a preference is the explicit log-only path (lessons.md unchanged).
 */
export default function RememberPreferencePrompt({
  question,
  api = tauriLessonsApi,
  testIdPrefix = "lesson-prompt",
  showResult = true,
  onResolved,
}: RememberPreferencePromptProps) {
  const [busy, setBusy] = useState<"accept" | "decline" | null>(null);
  const [result, setResult] = useState<LessonConfirmResultView | null>(null);
  const [failure, setFailure] = useState<{
    code?: string;
    title: string;
    message: string;
    hint?: string;
  } | null>(null);
  const [invalid, setInvalid] = useState<string | null>(null);
  const [requestError, setRequestError] = useState<string | null>(null);
  const [resolved, setResolved] = useState(false);

  async function handleDecision(decision: "accept" | "decline") {
    setBusy(decision);
    setFailure(null);
    setInvalid(null);
    setRequestError(null);
    try {
      const outcome: LessonConfirmOutcome = await api.confirm({
        questionId: question.id,
        decision,
      });
      if (outcome.status === "completed") {
        setResult(outcome.result);
        setResolved(true);
        onResolved?.(outcome.result, outcome.snapshot);
      } else if (outcome.status === "invalid") {
        setInvalid(`${outcome.field}: ${outcome.message}`);
      } else {
        setFailure({
          code: outcome.code,
          title: outcome.title,
          message: outcome.message,
          hint: outcome.hint,
        });
      }
    } catch (error: unknown) {
      setRequestError(errorMessage(error));
    } finally {
      setBusy(null);
    }
  }

  return (
    <section
      className="lesson-prompt"
      data-testid={`${testIdPrefix}`}
      aria-label="General preference confirmation"
    >
      <p className="eyebrow">Learned preference</p>
      <h3 className="lesson-question" data-testid={`${testIdPrefix}-question`}>
        {question.question || "Should I remember this as a general preference?"}
      </h3>
      <p className="lesson-proposed" dir="auto" data-testid={`${testIdPrefix}-proposed`}>
        Proposed learned preference: <strong>{question.proposedRule}</strong>
      </p>
      <DetailsDisclosure summary="Technical details" testId={`${testIdPrefix}-details`}>
        <p className="lesson-muted">
          {question.kind} · {question.lang} · {question.mode} · {question.occurrences}{" "}
          occurrence(s) · source change <code>{question.editId}</code>
        </p>
      </DetailsDisclosure>
      {!resolved ? (
        <div className="profile-actions lesson-prompt-actions">
          <button
            type="button"
            className="primary-button"
            data-testid={`${testIdPrefix}-accept`}
            disabled={busy !== null}
            aria-busy={busy === "accept"}
            onClick={() => void handleDecision("accept")}
          >
            {busy === "accept" ? "Remembering…" : "Remember as a general preference"}
          </button>
          <button
            type="button"
            className="secondary-button"
            data-testid={`${testIdPrefix}-decline`}
            disabled={busy !== null}
            aria-busy={busy === "decline"}
            onClick={() => void handleDecision("decline")}
          >
            {busy === "decline" ? "Saving…" : "Don't save as a preference"}
          </button>
        </div>
      ) : null}
      {showResult && result ? (
        <p
          className="lesson-result-line"
          role="status"
          data-testid={`${testIdPrefix}-result`}
          data-outcome={result.outcome}
        >
          {result.summary}
        </p>
      ) : null}
      {invalid ? (
        <p className="lesson-invalid" role="alert" data-testid={`${testIdPrefix}-invalid`}>
          {invalid}
        </p>
      ) : null}
      {requestError ? (
        <p
          className="lesson-invalid"
          role="alert"
          data-testid={`${testIdPrefix}-request-error`}
        >
          {requestError}
        </p>
      ) : null}
      {failure ? (
        <section
          className="card result-card result-failure"
          role="alert"
          data-testid={`${testIdPrefix}-error`}
          data-error-code={failure.code}
        >
          <h4>{failure.title}</h4>
          <p className="failure-message">{failure.message}</p>
          {failure.hint ? <p className="action-note">{failure.hint}</p> : null}
        </section>
      ) : null}
    </section>
  );
}
