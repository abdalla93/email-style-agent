import DetailsDisclosure from "./DetailsDisclosure";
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
  const leftOutCount = dropEntries.reduce((sum, [, count]) => sum + count, 0);

  const blockers: string[] = [];
  if (!hasPilot) {
    blockers.push("Run the test on a few emails first to produce the test run summary.");
  }
  if (auditHits === null) {
    blockers.push("The privacy check has not run yet.");
  } else if (auditHits > 0) {
    blockers.push(
      `The privacy check found ${auditHits} possible match(es). Add names and re-run hiding until it finds 0 matches.`,
    );
  }
  if (!testsGreen) {
    if (tests === null) {
      blockers.push("The built-in checks have not passed yet. Run the checks below.");
    } else {
      blockers.push(
        `The built-in checks failed (${tests.failed} failed, ${tests.passed} passed). Fix the problem and run the checks again.`,
      );
    }
  }

  return (
    <div className="checkpoint-stack" data-testid="checkpoint-panel">
      <section className="card review-section" aria-labelledby="checkpoint-summary-title">
        <div className="review-section-head">
          <div>
            <p className="eyebrow">Your test run</p>
            <h2 id="checkpoint-summary-title">Test run summary</h2>
          </div>
          <span
            className={`review-status-badge ${
              checkpointPassed ? "review-status-pass" : auditPassed && testsGreen ? "review-status-pass" : "review-status-warn"
            }`}
            data-testid="checkpoint-status-badge"
          >
            {checkpointPassed
              ? "Review step 1 passed"
              : auditPassed && testsGreen
                ? "Ready for review step 1"
                : "Needs attention"}
          </span>
        </div>

        {pilot ? (
          <>
            <dl className="review-stat-grid">
              <div className="review-stat">
                <dt>Emails kept</dt>
                <dd data-testid="checkpoint-kept">{pilot.kept}</dd>
              </div>
              <div className="review-stat">
                <dt>Emails tested</dt>
                <dd data-testid="checkpoint-selected">{pilot.selected}</dd>
              </div>
              <div className="review-stat">
                <dt>Flagged as suspicious</dt>
                <dd data-testid="checkpoint-injection-flagged">{pilot.injectionFlagged}</dd>
              </div>
              <div className="review-stat">
                <dt>Privacy check hits</dt>
                <dd data-testid="checkpoint-audit-hits">{auditHits ?? "—"}</dd>
              </div>
            </dl>

            <div className="review-detail-grid">
              <div>
                <p className="field-label">Languages</p>
                <dl className="review-stat-grid" data-testid="checkpoint-language-counts">
                  <div className="review-stat">
                    <dt>English</dt>
                    <dd data-testid="checkpoint-lang-en">{pilot.languageCounts.en}</dd>
                  </div>
                  <div className="review-stat">
                    <dt>Arabic</dt>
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
                <p className="field-label">Hidden details / names to check</p>
                <p className="review-inline-value" data-testid="checkpoint-redaction">
                  {redaction
                    ? `${Object.values(redaction.placeholders).reduce((sum, value) => sum + value, 0)} hidden details · ${redaction.candidates} names to check`
                    : "—"}
                </p>
              </div>
            </div>

            <div>
              <p className="field-label">Emails left out</p>
              {dropEntries.length === 0 ? (
                <p className="action-note">No emails were left out.</p>
              ) : (
                <>
                  <p className="action-note">
                    {leftOutCount} {leftOutCount === 1 ? "email was" : "emails were"} left out
                    because they were not usable sent mail.
                  </p>
                  <DetailsDisclosure summary="Technical details" testId="checkpoint-drop-details">
                    <div data-testid="checkpoint-drop-reasons">
                      <table className="review-table">
                        <thead>
                          <tr>
                            <th scope="col">Reason code</th>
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
                    </div>
                  </DetailsDisclosure>
                </>
              )}
            </div>
          </>
        ) : (
          <p className="action-note" data-testid="checkpoint-pilot-empty">
            No test run yet. Open Try a few emails and run it first.
          </p>
        )}
      </section>

      <section className="card review-section" aria-labelledby="checkpoint-tests-title">
        <div className="review-section-head">
          <div>
            <p className="eyebrow">Built-in checks</p>
            <h2 id="checkpoint-tests-title">App checks</h2>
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
              No check result yet. Run the checks below.
            </p>
          )}
          {tests && tests.failedIds.length > 0 ? (
            <DetailsDisclosure summary="Technical details" testId="checkpoint-tests-details">
              <div className="review-failed-ids" data-testid="checkpoint-tests-failed-ids">
                <p className="field-label">Failed check IDs</p>
                <ul>
                  {tests.failedIds.map((id) => (
                    <li key={id}>
                      <code>{id}</code>
                    </li>
                  ))}
                </ul>
              </div>
            </DetailsDisclosure>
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
            {diagnosticsRunning ? "Running checks…" : "Run checks"}
          </button>
          <p className="action-note">
            Runs the built-in checks. Review step 1 can pass only when checks pass and the
            privacy check finds 0 matches.
          </p>
        </div>
      </section>

      <section className="card review-section" aria-labelledby="checkpoint-pass-title">
        <div className="review-section-head">
          <div>
            <p className="eyebrow">Human review</p>
            <h2 id="checkpoint-pass-title">Review step 1: Check hidden details</h2>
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
              ? "Privacy check not run yet"
              : auditPassed
                ? "Privacy check passed with 0 matches"
                : `Privacy check found ${auditHits} possible matches`}
          </strong>
          {audit ? (
            <span className="action-note">
              Checked {audit.scannedFiles} hidden {audit.scannedFiles === 1 ? "file" : "files"}.
            </span>
          ) : null}
        </div>

        {checkpointPassed && snapshot.checkpoint ? (
          <div data-testid="checkpoint-passed-note">
            <p className="action-note">
              Review step 1 passed and recorded at {snapshot.checkpoint.approvedAt}.
            </p>
            <DetailsDisclosure summary="Technical details" testId="checkpoint-passed-details">
              <p>
                Random seed: <code>{snapshot.checkpoint.seed}</code>
              </p>
            </DetailsDisclosure>
          </div>
        ) : blockers.length > 0 ? (
          <div className="hint-box" data-testid="checkpoint-blockers">
            <p className="field-label">Before you approve</p>
            <ul>
              {blockers.map((blocker) => (
                <li key={blocker}>{blocker}</li>
              ))}
            </ul>
          </div>
        ) : (
          <p className="action-note" data-testid="checkpoint-ready-note">
            The checks passed and the privacy check found 0 matches. Approving Review step 1
            processes all imported mail: it hides personal details across every email, sets aside
            about 10% of conversations to check later, and marks your mail safe to share with the
            AI.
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
              ? "Processing all mail…"
              : checkpointPassed
                ? "Review step 1 passed"
                : "Approve and process all mail"}
          </button>
          <p className="action-note" data-testid="checkpoint-pass-note">
            {checkpointPassed
              ? "All imported mail has been processed and Review step 1 is recorded."
              : canPassCheckpoint
                ? "Approving starts hiding personal details across all your imported mail."
                : "Review step 1 can pass only when checks pass and the privacy check finds 0 matches."}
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
              <p className="eyebrow">Review step 1 complete</p>
              <h2 id="checkpoint-full-run-title">All mail processed</h2>
            </div>
            <span className="review-status-badge review-status-pass" data-testid="full-run-status">
              Privacy check clean
            </span>
          </div>
          <dl className="review-stat-grid">
            <div className="review-stat">
              <dt>Emails kept</dt>
              <dd data-testid="full-run-total-emails">{snapshot.fullRun.kept}</dd>
            </div>
            <div className="review-stat">
              <dt>Emails for learning</dt>
              <dd data-testid="full-run-learning-emails">{snapshot.fullRun.learningEmails}</dd>
            </div>
            <div className="review-stat">
              <dt>Held-back emails</dt>
              <dd data-testid="full-run-holdout-emails">{snapshot.fullRun.holdoutEmails}</dd>
            </div>
            <div className="review-stat">
              <dt>Held-back threads</dt>
              <dd data-testid="full-run-holdout-threads">{snapshot.fullRun.holdoutThreads}</dd>
            </div>
          </dl>
          <dl className="review-stat-grid">
            <div className="review-stat">
              <dt>Total threads</dt>
              <dd data-testid="full-run-total-threads">{snapshot.fullRun.totalThreads}</dd>
            </div>
            <div className="review-stat">
              <dt>Threads for learning</dt>
              <dd data-testid="full-run-learning-threads">{snapshot.fullRun.learningThreads}</dd>
            </div>
            <div className="review-stat">
              <dt>Held-back share</dt>
              <dd data-testid="full-run-holdout-fraction">
                {Math.round(snapshot.fullRun.holdoutFraction * 100)}%
              </dd>
            </div>
          </dl>
          <DetailsDisclosure summary="Technical details" testId="full-run-details">
            <dl className="review-paths">
              <div>
                <dt>Random seed</dt>
                <dd data-testid="full-run-seed">{snapshot.fullRun.seed}</dd>
              </div>
              <div>
                <dt>Learning data</dt>
                <dd>
                  <code>{snapshot.fullRun.paths.emailsRedacted}</code>
                </dd>
              </div>
              <div>
                <dt>Held-back data</dt>
                <dd>
                  <code>{snapshot.fullRun.paths.holdoutRedacted}</code>
                </dd>
              </div>
              <div>
                <dt>Stats file</dt>
                <dd>
                  <code>{snapshot.fullRun.paths.report}</code>
                </dd>
              </div>
            </dl>
          </DetailsDisclosure>
        </section>
      ) : null}
    </div>
  );
}
