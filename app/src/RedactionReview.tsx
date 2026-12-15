import { useEffect, useState } from "react";

import CandidateReview from "./CandidateReview";
import CheckpointPanel from "./CheckpointPanel";
import SideBySideReview from "./SideBySideReview";
import { runPipelineDiagnostics } from "./pipelineApi";
import { tauriReviewApi } from "./reviewApi";
import type { ReviewApi, ReviewDiagnosticsApi } from "./reviewApi";
import type {
  CheckpointOutcome,
  PipelineTestReport,
  ReviewOutcome,
  ReviewSnapshot,
} from "./types";
import "./review.css";

type ReviewFailure = Extract<ReviewOutcome, { status: "failure" }>;
type CheckpointFailure = Extract<CheckpointOutcome, { status: "failure" }>;

function errorMessage(error: unknown): string {
  if (typeof error === "string") {
    return error;
  }
  if (error instanceof Error) {
    return error.message;
  }
  return String(error);
}

function FailureCard({
  failure,
  testId,
}: {
  failure: ReviewFailure;
  testId: string;
}) {
  return (
    <section
      className="card result-card result-failure"
      role="alert"
      data-testid={testId}
      data-error-code={failure.code}
    >
      <div className="result-heading">
        <span className="status-mark status-mark-failure" aria-hidden="true" />
        <div>
          <p className="eyebrow">Review step blocked</p>
          <h2>{failure.title}</h2>
        </div>
      </div>
      <p className="failure-message">{failure.message}</p>
      <div className="hint-box" data-testid={`${testId}-hint`}>
        <p className="field-label">What to do next</p>
        <p>{failure.hint}</p>
      </div>
    </section>
  );
}

const defaultDiagnosticsApi: ReviewDiagnosticsApi = {
  runDiagnostics: () => runPipelineDiagnostics(),
};

export interface RedactionReviewProps {
  api?: ReviewApi;
  diagnosticsApi?: ReviewDiagnosticsApi;
}

export default function RedactionReview({
  api = tauriReviewApi,
  diagnosticsApi = defaultDiagnosticsApi,
}: RedactionReviewProps) {
  const [snapshot, setSnapshot] = useState<ReviewSnapshot | null>(null);
  const [loading, setLoading] = useState(true);
  const [loadFailure, setLoadFailure] = useState<ReviewFailure | null>(null);
  const [requestError, setRequestError] = useState<string | null>(null);
  const [busy, setBusy] = useState<"add" | "rerun" | null>(null);
  const [actionFailure, setActionFailure] = useState<ReviewFailure | null>(null);
  const [passingCheckpoint, setPassingCheckpoint] = useState(false);
  const [checkpointFailure, setCheckpointFailure] = useState<CheckpointFailure | null>(null);
  const [checkpointTests, setCheckpointTests] = useState<PipelineTestReport | null>(null);
  const [diagnosticsRunning, setDiagnosticsRunning] = useState(false);
  const [diagnosticsError, setDiagnosticsError] = useState<string | null>(null);

  useEffect(() => {
    let active = true;
    setLoading(true);
    setLoadFailure(null);
    setRequestError(null);
    api
      .getSnapshot()
      .then((outcome) => {
        if (!active) {
          return;
        }
        if (outcome.status === "ready") {
          setSnapshot(outcome.snapshot);
          setCheckpointTests(outcome.snapshot.tests ?? null);
        } else {
          setLoadFailure(outcome);
        }
      })
      .catch((error: unknown) => {
        if (active) {
          setRequestError(errorMessage(error));
        }
      })
      .finally(() => {
        if (active) {
          setLoading(false);
        }
      });
    return () => {
      active = false;
    };
    // The injected api object is stable for a mounted screen.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [api]);

  function applySnapshot(next: ReviewSnapshot) {
    setSnapshot(next);
    setCheckpointTests((current) => next.tests ?? current);
  }

  async function handleAddName(name: string) {
    setBusy("add");
    setActionFailure(null);
    setRequestError(null);
    try {
      const outcome = await api.addName(name);
      if (outcome.status === "ready") {
        applySnapshot(outcome.snapshot);
      } else {
        setActionFailure(outcome);
      }
    } catch (error: unknown) {
      setRequestError(errorMessage(error));
    } finally {
      setBusy(null);
    }
  }

  async function handleRerun() {
    setBusy("rerun");
    setActionFailure(null);
    setRequestError(null);
    try {
      const outcome = await api.rerunRedaction();
      if (outcome.status === "ready") {
        applySnapshot(outcome.snapshot);
      } else {
        setActionFailure(outcome);
      }
    } catch (error: unknown) {
      setRequestError(errorMessage(error));
    } finally {
      setBusy(null);
    }
  }

  async function handleRunDiagnostics() {
    setDiagnosticsRunning(true);
    setDiagnosticsError(null);
    try {
      const outcome = await diagnosticsApi.runDiagnostics();
      if (outcome.status === "ran") {
        setCheckpointTests(outcome.tests);
      } else {
        setCheckpointTests(null);
        setDiagnosticsError(`${outcome.title}: ${outcome.message}`);
      }
    } catch (error: unknown) {
      setCheckpointTests(null);
      setDiagnosticsError(errorMessage(error));
    } finally {
      setDiagnosticsRunning(false);
    }
  }

  async function handlePassCheckpoint() {
    setPassingCheckpoint(true);
    setCheckpointFailure(null);
    setRequestError(null);
    try {
      const outcome = await api.approve();
      if (outcome.status === "approved") {
        setCheckpointTests(outcome.tests);
        setSnapshot((current) =>
          current
            ? {
                ...current,
                fullRun: outcome.report,
                checkpoint: outcome.checkpoint,
                tests: outcome.tests,
                audit: outcome.report.audit,
                redaction: outcome.report.redaction,
              }
            : current,
        );
      } else {
        setCheckpointFailure(outcome);
      }
    } catch (error: unknown) {
      setRequestError(errorMessage(error));
    } finally {
      setPassingCheckpoint(false);
    }
  }

  return (
    <div className="review" data-testid="review-screen">
      <header className="page-header">
        <p className="eyebrow">Stage 2 · Checkpoint 1</p>
        <h1>Redaction review</h1>
        <p className="page-lede">
          Review the pilot side-by-side, resolve unknown-name candidates, and pass the Checkpoint
          only when the pipeline tests are green and the redaction audit reports 0 hits. Raw mail
          is shown in-app only and never written to the Safe Zone or sent to the model.
        </p>
      </header>

      {loading ? (
        <p className="review-loading" role="status" data-testid="review-loading">
          Loading redaction review…
        </p>
      ) : null}

      {requestError ? (
        <section
          className="card result-card result-failure"
          role="alert"
          data-testid="review-request-error"
          data-error-code="invocation_failed"
        >
          <h2>Review request could not run</h2>
          <p className="failure-message">{requestError}</p>
        </section>
      ) : null}

      {loadFailure ? <FailureCard failure={loadFailure} testId="review-load-failure" /> : null}

      {actionFailure ? (
        <FailureCard failure={actionFailure} testId="review-action-failure" />
      ) : null}

      {snapshot ? (
        <>
          <SideBySideReview emails={snapshot.review.emails} />
          <CandidateReview
            candidates={snapshot.review.candidates}
            names={snapshot.review.names}
            auditHits={snapshot.audit?.hits ?? null}
            busy={busy !== null}
            onAddName={handleAddName}
            onRerun={handleRerun}
          />
          <CheckpointPanel
            snapshot={snapshot}
            tests={checkpointTests}
            diagnosticsRunning={diagnosticsRunning}
            diagnosticsError={diagnosticsError}
            busy={busy !== null}
            passingCheckpoint={passingCheckpoint}
            checkpointFailure={checkpointFailure}
            onRunDiagnostics={handleRunDiagnostics}
            onPassCheckpoint={handlePassCheckpoint}
          />
        </>
      ) : null}
    </div>
  );
}
