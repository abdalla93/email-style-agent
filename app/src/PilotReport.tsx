import { useState } from "react";

import { tauriPilotApi } from "./pilotApi";
import type { PilotApi } from "./pilotApi";
import type {
  PilotDateRange,
  PilotLanguageCounts,
  PilotOutcome,
  PilotRedactedSample,
  PilotReport,
} from "./types";
import "./pilot.css";

function errorMessage(error: unknown): string {
  if (typeof error === "string") {
    return error;
  }
  if (error instanceof Error) {
    return error.message;
  }
  return String(error);
}

function formatDateRange(range: PilotDateRange): string {
  if (!range.from && !range.to) {
    return "No dated emails";
  }
  if (range.from && range.to && range.from !== range.to) {
    return `${range.from} to ${range.to}`;
  }
  return range.from ?? range.to ?? "No dated emails";
}

function LanguageCounts({ counts }: { counts: PilotLanguageCounts }) {
  return (
    <dl
      className="pilot-language-grid"
      aria-label="Counts per language"
      data-testid="pilot-language-counts"
    >
      <div className="pilot-stat">
        <dt>English (en)</dt>
        <dd data-testid="pilot-lang-en">{counts.en}</dd>
      </div>
      <div className="pilot-stat">
        <dt>Arabic (ar)</dt>
        <dd data-testid="pilot-lang-ar">{counts.ar}</dd>
      </div>
      <div className="pilot-stat">
        <dt>Mixed (ar + en)</dt>
        <dd data-testid="pilot-lang-mixed">{counts.mixed}</dd>
      </div>
    </dl>
  );
}

function SampleCard({ sample }: { sample: PilotRedactedSample }) {
  return (
    <article className="pilot-sample" data-testid="pilot-sample">
      <div className="pilot-sample-head">
        <h3>Redacted sample</h3>
        <span className="pilot-sample-meta">
          <span>{sample.id}</span>
          <span aria-hidden="true"> · </span>
          <span>{sample.language}</span>
        </span>
      </div>
      {sample.subject ? (
        <div className="pilot-sample-field">
          <span className="field-label">Subject</span>
          <pre dir="auto">{sample.subject}</pre>
        </div>
      ) : null}
      {sample.greeting ? (
        <div className="pilot-sample-field">
          <span className="field-label">Greeting</span>
          <pre dir="auto">{sample.greeting}</pre>
        </div>
      ) : null}
      <div className="pilot-sample-field">
        <span className="field-label">Body</span>
        <pre dir="auto">{sample.body}</pre>
      </div>
      {sample.signoff ? (
        <div className="pilot-sample-field">
          <span className="field-label">Sign-off</span>
          <pre dir="auto">{sample.signoff}</pre>
        </div>
      ) : null}
      {sample.incomingText ? (
        <div className="pilot-sample-field">
          <span className="field-label">Incoming text (redacted)</span>
          <pre dir="auto">{sample.incomingText}</pre>
        </div>
      ) : null}
    </article>
  );
}

function ReportView({ report }: { report: PilotReport }) {
  const dropEntries = Object.entries(report.dropReasons);
  const auditPassed = report.audit.hits === 0;
  const testsPassed = report.tests.status === "passed" && report.tests.failed === 0;
  const auditCategories = Object.entries(report.audit.categories);

  return (
    <div className="pilot-report" data-testid="pilot-report">
      <section className="card pilot-section" aria-labelledby="pilot-summary-title">
        <div className="pilot-section-head">
          <div>
            <p className="eyebrow">Stage 2 pilot</p>
            <h2 id="pilot-summary-title">Pilot report</h2>
          </div>
          <span
            className={`pilot-status-badge ${
              testsPassed && auditPassed ? "pilot-status-pass" : "pilot-status-fail"
            }`}
            data-testid="pilot-overall-status"
          >
            {testsPassed && auditPassed ? "Ready for review" : "Needs attention"}
          </span>
        </div>

        <dl className="pilot-summary-grid metrics-grid">
          <div className="pilot-stat">
            <dt>Kept emails</dt>
            <dd data-testid="pilot-kept">{report.kept}</dd>
          </div>
          <div className="pilot-stat">
            <dt>Selected for pilot</dt>
            <dd data-testid="pilot-selected">{report.selected}</dd>
          </div>
          <div className="pilot-stat">
            <dt>Injection flagged</dt>
            <dd data-testid="pilot-injection-flagged">{report.injectionFlagged}</dd>
          </div>
          <div className="pilot-stat">
            <dt>Audit hits</dt>
            <dd data-testid="pilot-audit-hits">{report.audit.hits}</dd>
          </div>
        </dl>

        <div className="pilot-detail-grid">
          <div>
            <p className="field-label">Counts per language</p>
            <LanguageCounts counts={report.languageCounts} />
          </div>
        </div>

        <dl className="pilot-summary-grid">
          <div className="pilot-stat">
            <dt>Date range</dt>
            <dd data-testid="pilot-date-range" style={{ fontSize: 16 }}>
              {formatDateRange(report.dateRange)}
            </dd>
          </div>
          <div className="pilot-stat">
            <dt>Pilot sample</dt>
            <dd data-testid="pilot-sample-spec" style={{ fontSize: 16 }}>
              {report.selected} of limit {report.limit ?? "all"} · seed {report.seed}
            </dd>
          </div>
        </dl>
      </section>

      <section className="card pilot-section" aria-labelledby="pilot-tests-title">
        <div className="pilot-section-head">
          <div>
            <p className="eyebrow">Pipeline test gate</p>
            <h2 id="pilot-tests-title">Pipeline tests</h2>
          </div>
          <span
            className={`pilot-status-badge ${
              testsPassed ? "pilot-status-pass" : "pilot-status-fail"
            }`}
            data-testid="pilot-tests-status"
          >
            {testsPassed ? "Passed" : "Failed"}
          </span>
        </div>
        <dl className="pilot-summary-grid" data-testid="pilot-tests">
          <div className="pilot-stat">
            <dt>Passed</dt>
            <dd data-testid="pilot-tests-passed">{report.tests.passed}</dd>
          </div>
          <div className="pilot-stat">
            <dt>Failed</dt>
            <dd data-testid="pilot-tests-failed">{report.tests.failed}</dd>
          </div>
          <div className="pilot-stat">
            <dt>Skipped</dt>
            <dd data-testid="pilot-tests-skipped">{report.tests.skipped}</dd>
          </div>
          <div className="pilot-stat">
            <dt>Total</dt>
            <dd data-testid="pilot-tests-total">{report.tests.total}</dd>
          </div>
        </dl>
        <p className="action-note">
          The pipeline test suite passed before the pilot ran: {report.tests.passed} passed,{" "}
          {report.tests.failed} failed, {report.tests.skipped} skipped.
        </p>
      </section>

      <section className="card pilot-section" aria-labelledby="pilot-drop-title">
        <div className="pilot-section-head">
          <div>
            <p className="eyebrow">Filtered out</p>
            <h2 id="pilot-drop-title">Drop reasons</h2>
          </div>
        </div>
        <div data-testid="pilot-drop-reasons">
          {dropEntries.length === 0 ? (
            <p className="action-note">No emails were dropped.</p>
          ) : (
            <table className="pilot-table">
              <thead>
                <tr>
                  <th scope="col">Reason</th>
                  <th scope="col">Count</th>
                </tr>
              </thead>
              <tbody>
                {dropEntries.map(([reason, count]) => (
                  <tr key={reason} data-testid={`pilot-drop-${reason}`}>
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
      </section>

      <section className="card pilot-section" aria-labelledby="pilot-audit-title">
        <div className="pilot-section-head">
          <div>
            <p className="eyebrow">Safe Zone check</p>
            <h2 id="pilot-audit-title">Redaction audit</h2>
          </div>
          <span
            className={`pilot-status-badge ${
              auditPassed ? "pilot-status-pass" : "pilot-status-fail"
            }`}
            data-testid="pilot-audit-status"
          >
            {auditPassed ? "0 hits" : `${report.audit.hits} hits`}
          </span>
        </div>
        <div className="pilot-audit-line" data-testid="pilot-audit">
          <strong data-testid="pilot-audit-result">
            {auditPassed
              ? "Audit passed with 0 hits"
              : `Audit found ${report.audit.hits} residual hits`}
          </strong>
          <span className="action-note">
            Scanned {report.audit.scannedFiles}{" "}
            {report.audit.scannedFiles === 1 ? "file" : "files"} in the Safe Zone for residual
            emails, phones/IDs, currency amounts, absolute dates, and names.
          </span>
        </div>
        {auditCategories.length > 0 ? (
          <ul className="pilot-audit-categories" data-testid="pilot-audit-categories">
            {auditCategories.map(([category, count]) => (
              <li key={category}>
                {category}: {count}
              </li>
            ))}
          </ul>
        ) : null}
      </section>

      <section className="card pilot-section" aria-labelledby="pilot-samples-title">
        <div className="pilot-section-head">
          <div>
            <p className="eyebrow">Safe Zone only</p>
            <h2 id="pilot-samples-title">Random redacted samples</h2>
          </div>
          <span className="pilot-sample-meta" data-testid="pilot-sample-count">
            {report.samples.length} {report.samples.length === 1 ? "sample" : "samples"}
          </span>
        </div>
        <p className="pilot-private-note">
          These are redacted copies from the Safe Zone. Raw mail is never shown here or sent to
          the model. Review <code>{report.paths.sideBySide}</code> and{" "}
          <code>{report.paths.candidates}</code> locally in your Private Zone.
        </p>
        {report.samples.length === 0 ? (
          <p className="action-note" data-testid="pilot-samples-empty">
            No redacted samples were available.
          </p>
        ) : (
          <div className="pilot-samples" data-testid="pilot-samples">
            {report.samples.map((sample, index) => (
              <SampleCard key={`${sample.id}-${index}`} sample={sample} />
            ))}
          </div>
        )}
        <div>
          <p className="field-label">Private Zone review files written</p>
          <ul className="pilot-paths">
            <li>
              Side-by-side: <code>{report.paths.sideBySide}</code>
            </li>
            <li>
              Unknown-name candidates: <code>{report.paths.candidates}</code>
            </li>
            <li>
              Names map: <code>{report.paths.names}</code>
            </li>
            <li>
              Redacted dataset: <code>{report.paths.emailsRedacted}</code>
            </li>
          </ul>
        </div>
      </section>
    </div>
  );
}

export interface PilotReportProps {
  api?: PilotApi;
}

export default function PilotReport({ api = tauriPilotApi }: PilotReportProps) {
  const [running, setRunning] = useState(false);
  const [outcome, setOutcome] = useState<PilotOutcome | null>(null);
  const [requestError, setRequestError] = useState<string | null>(null);

  async function handleRunPilot() {
    setRunning(true);
    setRequestError(null);
    try {
      const result = await api.runPilot();
      setOutcome(result);
    } catch (error: unknown) {
      setOutcome(null);
      setRequestError(errorMessage(error));
    } finally {
      setRunning(false);
    }
  }

  return (
    <div className="pilot" data-testid="pilot-screen">
      <header className="page-header">
        <p className="eyebrow">Stage 2 · Private Zone stays local</p>
        <h1>Pilot redaction</h1>
        <p className="page-lede">
          Run the deterministic pipeline over up to 50 random imported emails: parse and sanitize,
          strip quoted history and signatures, flag injection attempts, redact identifiers, names,
          amounts, and dates into placeholders, then audit the Safe Zone. Raw mail is never
          displayed here or sent to the model.
        </p>
      </header>

      <section className="card pilot-action-card" aria-labelledby="pilot-action-title">
        <div className="title-row">
          <h2 id="pilot-action-title">Run a pilot batch</h2>
        </div>
        <p className="action-note">
          Runs the pipeline test suite first, then processes up to 50 random imported emails
          locally and writes the redacted dataset, private review files, and pilot report.
        </p>
        <div className="profile-actions">
          <button
            type="button"
            className="primary-button"
            onClick={() => void handleRunPilot()}
            disabled={running}
            aria-busy={running}
          >
            {running ? (
              <>
                <span className="spinner" aria-hidden="true" />
                Running pilot…
              </>
            ) : (
              "Run pilot"
            )}
          </button>
          <p className="action-note">
            Side-by-side review and unknown-name candidates are written to your Private Zone for
            your eyes only.
          </p>
        </div>
      </section>

      {requestError ? (
        <section
          className="card result-card result-failure"
          role="alert"
          data-testid="pilot-request-error"
          data-error-code="invocation_failed"
        >
          <h2>Pilot could not run</h2>
          <p className="failure-message">{requestError}</p>
        </section>
      ) : null}

      {outcome?.status === "failure" ? (
        <section
          className="card result-card result-failure"
          role="alert"
          data-testid="pilot-failure"
          data-error-code={outcome.code}
        >
          <div className="result-heading">
            <span className="status-mark status-mark-failure" aria-hidden="true" />
            <div>
              <p className="eyebrow">Pilot failed</p>
              <h2>{outcome.title}</h2>
            </div>
          </div>
          <p className="failure-message">{outcome.message}</p>
          <div className="hint-box" data-testid="pilot-failure-hint">
            <p className="field-label">What to do next</p>
            <p>{outcome.hint}</p>
          </div>
        </section>
      ) : null}

      {outcome?.status === "ran" ? <ReportView report={outcome.report} /> : null}
    </div>
  );
}
