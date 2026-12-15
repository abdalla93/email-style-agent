import type {
  CheckpointOutcome,
  PipelineTestReport,
  PilotDateRange,
  ReviewSnapshot,
} from "./types";

function formatDateRange(range: PilotDateRange): string {
  if (!range.from && !range.to) {
    return "No dated emails";
  }
  if (range.from && range.to && range.from !== range.to) {
    return `${range.from} to ${range.to}`;
  }
  return range.from ?? range.to ?? "No dated emails";
}

export interface CheckpointPanelProps {
  snapshot: ReviewSnapshot;
  tests: PipelineTestReport | null;
  diagnosticsRunning: boolean;
  diagnosticsError: string | null;
  busy: boolean;
  passingCheckpoint: boolean;
  checkpointFailure: Extract<CheckpointOutcome, { status: "failure" }> | null;
  onRunDiagnostics: () => Promise<void>;
  onPassCheckpoint: () => Promise<void>;
}

export default function CheckpointPanel({
  snapshot,
  tests,
  diagnosticsRunning,
  diagnosticsError,
  busy,
  passingCheckpoint,
  checkpointFailure,
  onRunDiagnostics,
  onPassCheckpoint,
}: CheckpointPanelProps) {
  const pilot = snapshot.pilot;
  const audit = snapshot.audit;
  const redaction = snapshot.redaction;
  const auditHits = audit?.hits ?? null;
  const auditPassed = auditHits === 0;
  const testsGreen =
    tests !== null && tests.status === "passed" && tests.failed === 0 && tests.total > 0;
  const checkpointPassed = snapshot.checkpoint !== null;
  const hasPilot = pilot !== null;
  const canPassCheckpoint =
    hasPilot && auditPassed && testsGreen && !checkpointPassed && !busy && !passingCheckpoint;
  const dropEntries = pilot ? Object.entries(pilot.dropReasons) : [];

  const blockers: string[] = [];
  if (!hasPilot) {
    blockers.push("Run the pilot first to produce the Checkpoint 1 summary.");
  }
  if (auditHits === null) {
    blockers.push("No redaction audit result yet.");
  } else if (auditHits > 0) {
    blockers.push(
      `Audit found ${auditHits} residual hit(s). Add names and re-run redaction until the audit reports 0 hits.`,
    );
  }
  if (!testsGreen) {
    if (tests === null) {
      blockers.push("Pipeline tests are not green yet. Run diagnostics at this checkpoint.");
    } else {
      blockers.push(
        `Pipeline tests failed (${tests.failed} failed, ${tests.passed} passed). Fix the pipeline and re-run diagnostics.`,
      );
    }
  }

  return (
    <div className="checkpoint-stack" data-testid="checkpoint-panel">
      <section className="card review-section" aria-labelledby="checkpoint-summary-title">
        <div className="review-section-head">
          <div>
            <p className="eyebrow">Stage 2 · Checkpoint 1</p>
            <h2 id="checkpoint-summary-title">Pilot summary</h2>
          </div>
          <span
            className={`review-status-badge ${
              checkpointPassed ? "review-status-pass" : auditPassed && testsGreen ? "review-status-pass" : "review-status-warn"
            }`}
            data-testid="checkpoint-status-badge"
          >
            {checkpointPassed
              ? "Checkpoint 1 passed"
              : auditPassed && testsGreen
                ? "Ready for Checkpoint"
                : "Needs attention"}
          </span>
        </div>

        {pilot ? (
          <>
            <dl className="review-stat-grid">
              <div className="review-stat">
                <dt>Kept emails</dt>
                <dd data-testid="checkpoint-kept">{pilot.kept}</dd>
              </div>
              <div className="review-stat">
                <dt>Selected for pilot</dt>
                <dd data-testid="checkpoint-selected">{pilot.selected}</dd>
              </div>
              <div className="review-stat">
                <dt>Injection flagged</dt>
                <dd data-testid="checkpoint-injection-flagged">{pilot.injectionFlagged}</dd>
              </div>
              <div className="review-stat">
                <dt>Audit hits</dt>
                <dd data-testid="checkpoint-audit-hits">{auditHits ?? "—"}</dd>
              </div>
            </dl>

            <div className="review-detail-grid">
              <div>
                <p className="field-label">Counts per language</p>
                <dl className="review-stat-grid" data-testid="checkpoint-language-counts">
                  <div className="review-stat">
                    <dt>English (en)</dt>
                    <dd data-testid="checkpoint-lang-en">{pilot.languageCounts.en}</dd>
                  </div>
                  <div className="review-stat">
                    <dt>Arabic (ar)</dt>
                    <dd data-testid="checkpoint-lang-ar">{pilot.languageCounts.ar}</dd>
                  </div>
                  <div className="review-stat">
                    <dt>Mixed</dt>
                    <dd data-testid="checkpoint-lang-mixed">{pilot.languageCounts.mixed}</dd>
                  </div>
                </dl>
              </div>
              <div>
                <p className="field-label">Date range</p>
                <p className="review-inline-value" data-testid="checkpoint-date-range">
                  {formatDateRange(pilot.dateRange)}
                </p>
                <p className="field-label">Placeholders / candidates</p>
                <p className="review-inline-value" data-testid="checkpoint-redaction">
                  {redaction
                    ? `${Object.values(redaction.placeholders).reduce((sum, value) => sum + value, 0)} placeholders · ${redaction.candidates} candidates`
                    : "—"}
                </p>
              </div>
            </div>

            <div>
              <p className="field-label">Drop reasons</p>
              <div data-testid="checkpoint-drop-reasons">
                {dropEntries.length === 0 ? (
                  <p className="action-note">No emails were dropped.</p>
                ) : (
                  <table className="review-table">
                    <thead>
                      <tr>
                        <th scope="col">Reason</th>
                        <th scope="col">Count</th>
                      </tr>
                    </thead>
                    <tbody>
                      {dropEntries.map(([reason, count]) => (
                        <tr key={reason} data-testid={`checkpoint-drop-${reason}`}>
                          <td>
                            <code>{reason}</code>
                          </td>
                          <td>{count}</td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                )}
              </div>
            </div>
          </>
        ) : (
          <p className="action-note" data-testid="checkpoint-pilot-empty">
            No pilot report yet. Open Pilot and run a pilot batch first.
          </p>
        )}
      </section>

      <section className="card review-section" aria-labelledby="checkpoint-tests-title">
        <div className="review-section-head">
          <div>
            <p className="eyebrow">Diagnostics test check</p>
            <h2 id="checkpoint-tests-title">Pipeline tests</h2>
          </div>
          <span
            className={`review-status-badge ${
              testsGreen ? "review-status-pass" : "review-status-fail"
            }`}
            data-testid="checkpoint-tests-status"
          >
            {tests === null ? "Not run" : testsGreen ? "Passed" : "Failed"}
          </span>
        </div>
        <div className="checkpoint-tests-line" data-testid="checkpoint-tests">
          {tests ? (
            <dl className="review-stat-grid">
              <div className="review-stat">
                <dt>Passed</dt>
                <dd data-testid="checkpoint-tests-passed">{tests.passed}</dd>
              </div>
              <div className="review-stat">
                <dt>Failed</dt>
                <dd data-testid="checkpoint-tests-failed">{tests.failed}</dd>
              </div>
              <div className="review-stat">
                <dt>Skipped</dt>
                <dd data-testid="checkpoint-tests-skipped">{tests.skipped}</dd>
              </div>
              <div className="review-stat">
                <dt>Total</dt>
                <dd data-testid="checkpoint-tests-total">{tests.total}</dd>
              </div>
            </dl>
          ) : (
            <p className="action-note" data-testid="checkpoint-tests-empty">
              No test result at this checkpoint yet. Run diagnostics to check the pipeline test
              suite.
            </p>
          )}
          {tests && tests.failedIds.length > 0 ? (
            <div className="review-failed-ids" data-testid="checkpoint-tests-failed-ids">
              <p className="field-label">Failed tests</p>
              <ul>
                {tests.failedIds.map((id) => (
                  <li key={id}>
                    <code>{id}</code>
                  </li>
                ))}
              </ul>
            </div>
          ) : null}
        </div>
        {diagnosticsError ? (
          <p className="failure-message" role="alert" data-testid="checkpoint-diagnostics-error">
            {diagnosticsError}
          </p>
        ) : null}
        <div className="profile-actions">
          <button
            type="button"
            className="secondary-button"
            onClick={() => void onRunDiagnostics()}
            disabled={diagnosticsRunning}
            aria-busy={diagnosticsRunning}
            data-testid="checkpoint-run-diagnostics"
          >
            {diagnosticsRunning ? "Running tests…" : "Run diagnostics"}
          </button>
          <p className="action-note">
            Runs the bundled pipeline test suite. The Checkpoint can pass only when tests are green
            and the audit reports 0 hits.
          </p>
        </div>
      </section>

      <section className="card review-section" aria-labelledby="checkpoint-pass-title">
        <div className="review-section-head">
          <div>
            <p className="eyebrow">Mandatory human review Checkpoint</p>
            <h2 id="checkpoint-pass-title">Checkpoint 1</h2>
          </div>
          {checkpointPassed ? (
            <span className="review-status-badge review-status-pass" data-testid="checkpoint-passed-badge">
              Passed
            </span>
          ) : null}
        </div>

        <div className="review-audit-line" data-testid="checkpoint-audit">
          <strong data-testid="checkpoint-audit-result">
            {auditHits === null
              ? "Audit not run yet"
              : auditPassed
                ? "Audit passed with 0 hits"
                : `Audit found ${auditHits} residual hits`}
          </strong>
          {audit ? (
            <span className="action-note">
              Scanned {audit.scannedFiles} Safe Zone {audit.scannedFiles === 1 ? "file" : "files"}.
            </span>
          ) : null}
        </div>

        {checkpointPassed && snapshot.checkpoint ? (
          <p className="action-note" data-testid="checkpoint-passed-note">
            Checkpoint 1 passed and recorded at {snapshot.checkpoint.approvedAt} with seed{" "}
            {snapshot.checkpoint.seed}.
          </p>
        ) : blockers.length > 0 ? (
          <div className="hint-box" data-testid="checkpoint-blockers">
            <p className="field-label">Before passing Checkpoint 1</p>
            <ul>
              {blockers.map((blocker) => (
                <li key={blocker}>{blocker}</li>
              ))}
            </ul>
          </div>
        ) : (
          <p className="action-note" data-testid="checkpoint-ready-note">
            Tests are green and the audit reports 0 hits. Passing Checkpoint 1 runs parse +
            redaction over all imported mail, holds out ~10% of threads with a recorded seed, and
            writes both Safe Zone datasets.
          </p>
        )}

        {checkpointFailure ? (
          <section
            className="card result-card result-failure"
            role="alert"
            data-testid="checkpoint-failure"
            data-error-code={checkpointFailure.code}
          >
            <h3>{checkpointFailure.title}</h3>
            <p className="failure-message">{checkpointFailure.message}</p>
            <div className="hint-box" data-testid="checkpoint-failure-hint">
              <p className="field-label">What to do next</p>
              <p>{checkpointFailure.hint}</p>
            </div>
          </section>
        ) : null}

        <div className="profile-actions">
          <button
            type="button"
            className="primary-button"
            onClick={() => void onPassCheckpoint()}
            disabled={!canPassCheckpoint}
            aria-busy={passingCheckpoint}
            data-testid="pass-checkpoint-button"
          >
            {passingCheckpoint
              ? "Running full redaction…"
              : checkpointPassed
                ? "Checkpoint 1 passed"
                : "Pass Checkpoint 1 and run full pipeline"}
          </button>
          <p className="action-note" data-testid="checkpoint-pass-note">
            {checkpointPassed
              ? "The full run is complete and the Checkpoint 1 outcome is recorded."
              : canPassCheckpoint
                ? "Passing Checkpoint 1 triggers the full run across all imported Sources."
                : "The Checkpoint cannot pass until tests are green and audit hits are 0."}
          </p>
        </div>
      </section>

      {snapshot.fullRun ? (
        <section
          className="card review-section"
          aria-labelledby="checkpoint-full-run-title"
          data-testid="full-run-result"
        >
          <div className="review-section-head">
            <div>
              <p className="eyebrow">Stage 2 · full run complete</p>
              <h2 id="checkpoint-full-run-title">Full run result</h2>
            </div>
            <span className="review-status-badge review-status-pass" data-testid="full-run-status">
              Audit 0 hits
            </span>
          </div>
          <dl className="review-stat-grid">
            <div className="review-stat">
              <dt>Total kept</dt>
              <dd data-testid="full-run-total-emails">{snapshot.fullRun.kept}</dd>
            </div>
            <div className="review-stat">
              <dt>Learning emails</dt>
              <dd data-testid="full-run-learning-emails">{snapshot.fullRun.learningEmails}</dd>
            </div>
            <div className="review-stat">
              <dt>Holdout emails</dt>
              <dd data-testid="full-run-holdout-emails">{snapshot.fullRun.holdoutEmails}</dd>
            </div>
            <div className="review-stat">
              <dt>Holdout threads</dt>
              <dd data-testid="full-run-holdout-threads">{snapshot.fullRun.holdoutThreads}</dd>
            </div>
          </dl>
          <dl className="review-stat-grid">
            <div className="review-stat">
              <dt>Total threads</dt>
              <dd data-testid="full-run-total-threads">{snapshot.fullRun.totalThreads}</dd>
            </div>
            <div className="review-stat">
              <dt>Learning threads</dt>
              <dd data-testid="full-run-learning-threads">{snapshot.fullRun.learningThreads}</dd>
            </div>
            <div className="review-stat">
              <dt>Holdout target</dt>
              <dd data-testid="full-run-holdout-fraction">
                {Math.round(snapshot.fullRun.holdoutFraction * 100)}%
              </dd>
            </div>
            <div className="review-stat">
              <dt>Recorded seed</dt>
              <dd data-testid="full-run-seed">{snapshot.fullRun.seed}</dd>
            </div>
          </dl>
          <p className="action-note">
            Learning dataset: <code>{snapshot.fullRun.paths.emailsRedacted}</code> · Holdout
            dataset: <code>{snapshot.fullRun.paths.holdoutRedacted}</code> · Stats:{" "}
            <code>{snapshot.fullRun.paths.report}</code>
          </p>
        </section>
      ) : null}
    </div>
  );
}
