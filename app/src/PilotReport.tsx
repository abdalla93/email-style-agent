import { useState } from "react";

import DetailsDisclosure from "./DetailsDisclosure";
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

const LANGUAGE_LABELS: Record<string, string> = {
  en: "English",
  ar: "Arabic",
  mixed: "Mixed",
};

function languageLabel(code: string): string {
  return LANGUAGE_LABELS[code] ?? code;
}

function LanguageCounts({ counts }: { counts: PilotLanguageCounts }) {
  return (
    <dl
      className="pilot-language-grid"
      aria-label="Counts by language"
      data-testid="pilot-language-counts"
    >
      <div className="pilot-stat">
        <dt>English</dt>
        <dd data-testid="pilot-lang-en">{counts.en}</dd>
      </div>
      <div className="pilot-stat">
        <dt>Arabic</dt>
        <dd data-testid="pilot-lang-ar">{counts.ar}</dd>
      </div>
      <div className="pilot-stat">
        <dt>Mixed</dt>
        <dd data-testid="pilot-lang-mixed">{counts.mixed}</dd>
      </div>
    </dl>
  );
}

function SampleCard({ sample }: { sample: PilotRedactedSample }) {
  return (
    <article className="pilot-sample" data-testid="pilot-sample" data-sample-id={sample.id}>
      <div className="pilot-sample-head">
        <h3>Hidden email</h3>
        <span className="pilot-sample-meta">
          <span>{languageLabel(sample.language)}</span>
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
          <span className="field-label">Incoming text (hidden details)</span>
          <pre dir="auto">{sample.incomingText}</pre>
        </div>
      ) : null}
    </article>
  );
}

function ReportView({ report }: { report: PilotReport }) {
  const dropEntries = Object.entries(report.dropReasons);
  const leftOutCount = dropEntries.reduce((sum, [, count]) => sum + count, 0);
  const auditPassed = report.audit.hits === 0;
  const testsPassed = report.tests.status === "passed" && report.tests.failed === 0;
  const auditCategories = Object.entries(report.audit.categories);

  return (
    <div className="pilot-report" data-testid="pilot-report">
      <section className="card pilot-section" aria-labelledby="pilot-summary-title">
        <div className="pilot-section-head">
          <div>
            <p className="eyebrow">Test run</p>
            <h2 id="pilot-summary-title">Test run summary</h2>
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
            <dt>Emails kept</dt>
            <dd data-testid="pilot-kept">{report.kept}</dd>
          </div>
          <div className="pilot-stat">
            <dt>Emails tested</dt>
            <dd data-testid="pilot-selected">{report.selected}</dd>
          </div>
          <div className="pilot-stat">
            <dt>Flagged as suspicious</dt>
            <dd data-testid="pilot-injection-flagged">{report.injectionFlagged}</dd>
          </div>
          <div className="pilot-stat">
            <dt>Privacy check hits</dt>
            <dd data-testid="pilot-audit-hits">{report.audit.hits}</dd>
          </div>
        </dl>

        <div className="pilot-detail-grid">
          <div>
            <p className="field-label">Languages</p>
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
            <dt>Emails in test run</dt>
            <dd data-testid="pilot-sample-spec" style={{ fontSize: 16 }}>
              {report.selected}
              {report.limit ? ` of up to ${report.limit}` : ""}
            </dd>
          </div>
        </dl>
        <DetailsDisclosure summary="Technical details" testId="pilot-summary-details">
          <p>
            Random seed: <code data-testid="pilot-seed">{report.seed}</code> · Limit:{" "}
            {report.limit ?? "all"}
          </p>
        </DetailsDisclosure>
      </section>

      <section className="card pilot-section" aria-labelledby="pilot-tests-title">
        <div className="pilot-section-head">
          <div>
            <p className="eyebrow">Built-in checks</p>
            <h2 id="pilot-tests-title">App checks</h2>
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
          Checks before the test run: {report.tests.passed} passed, {report.tests.failed} failed,{" "}
          {report.tests.skipped} skipped.
        </p>
      </section>

      <section className="card pilot-section" aria-labelledby="pilot-drop-title">
        <div className="pilot-section-head">
          <div>
            <p className="eyebrow">Filtered out</p>
            <h2 id="pilot-drop-title">Emails left out</h2>
          </div>
        </div>
        <div data-testid="pilot-drop-reasons">
          {dropEntries.length === 0 ? (
            <p className="action-note">No emails were left out.</p>
          ) : (
            <>
              <p className="action-note">
                {leftOutCount} {leftOutCount === 1 ? "email was" : "emails were"} left out
                because they were not usable sent mail.
              </p>
              <DetailsDisclosure summary="Technical details" testId="pilot-drop-details">
                <table className="pilot-table">
                  <thead>
                    <tr>
                      <th scope="col">Reason code</th>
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
              </DetailsDisclosure>
            </>
          )}
        </div>
      </section>

      <section className="card pilot-section" aria-labelledby="pilot-audit-title">
        <div className="pilot-section-head">
          <div>
            <p className="eyebrow">Hiding personal details</p>
            <h2 id="pilot-audit-title">Privacy check</h2>
          </div>
          <span
            className={`pilot-status-badge ${
              auditPassed ? "pilot-status-pass" : "pilot-status-fail"
            }`}
            data-testid="pilot-audit-status"
          >
            {auditPassed ? "Clean" : `${report.audit.hits} matches`}
          </span>
        </div>
        <div className="pilot-audit-line" data-testid="pilot-audit">
          <strong data-testid="pilot-audit-result">
            {auditPassed
              ? "Privacy check passed with 0 matches"
              : `Privacy check found ${report.audit.hits} possible matches`}
          </strong>
          <span className="action-note">
            Checked {report.audit.scannedFiles}{" "}
            {report.audit.scannedFiles === 1 ? "hidden file" : "hidden files"} for left-behind
            email addresses, phone numbers and IDs, amounts, dates, and names.
          </span>
        </div>
        {auditCategories.length > 0 ? (
          <DetailsDisclosure summary="Technical details" testId="pilot-audit-details">
            <ul className="pilot-audit-categories" data-testid="pilot-audit-categories">
              {auditCategories.map(([category, count]) => (
                <li key={category}>
                  {category}: {count}
                </li>
              ))}
            </ul>
          </DetailsDisclosure>
        ) : null}
      </section>

      <section className="card pilot-section" aria-labelledby="pilot-samples-title">
        <div className="pilot-section-head">
          <div>
            <p className="eyebrow">Hidden copies</p>
            <h2 id="pilot-samples-title">Hidden emails to review</h2>
          </div>
          <span className="pilot-sample-meta" data-testid="pilot-sample-count">
            {report.samples.length} {report.samples.length === 1 ? "email" : "emails"}
          </span>
        </div>
        <p className="pilot-private-note">
          These are copies with personal details hidden. Original mail stays on this PC and is
          never shown here or sent to the AI.
        </p>
        {report.samples.length === 0 ? (
          <p className="action-note" data-testid="pilot-samples-empty">
            No hidden emails were available.
          </p>
        ) : (
          <div className="pilot-samples" data-testid="pilot-samples">
            {report.samples.map((sample, index) => (
              <SampleCard key={`${sample.id}-${index}`} sample={sample} />
            ))}
          </div>
        )}
        <DetailsDisclosure summary="Technical details" testId="pilot-samples-details">
          <p>Review files saved on this PC:</p>
          <ul className="pilot-paths" data-testid="pilot-paths">
            <li>
              Side-by-side review: <code>{report.paths.sideBySide}</code>
            </li>
            <li>
              Names to check: <code>{report.paths.candidates}</code>
            </li>
            <li>
              Names list: <code>{report.paths.names}</code>
            </li>
            <li>
              Hidden email copies: <code>{report.paths.emailsRedacted}</code>
            </li>
          </ul>
          <p>Email IDs in this test run:</p>
          <ul className="pilot-paths" data-testid="pilot-sample-ids">
            {report.samples.map((sample, index) => (
              <li key={`${sample.id}-${index}`}>
                <code>{sample.id}</code>
              </li>
            ))}
          </ul>
        </DetailsDisclosure>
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
        <p className="eyebrow">Test run</p>
        <h1>Try a few emails</h1>
        <p className="page-lede">
          Try the App on up to 50 random sent emails first. It removes quoted history and
          signatures, hides personal details like names, amounts, and dates, checks for anything
          left behind, and saves a few hidden copies for you to review. Original mail stays on
          this PC and is never shown here or sent to the AI.
        </p>
      </header>

      <section className="card pilot-action-card" aria-labelledby="pilot-action-title">
        <div className="title-row">
          <h2 id="pilot-action-title">Run on a few emails</h2>
        </div>
        <p className="action-note">
          Runs the built-in checks first, then processes up to 50 random imported emails on this
          PC and saves hidden copies for you to review.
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
                Running…
              </>
            ) : (
              "Run on a few emails"
            )}
          </button>
          <p className="action-note">
            A side-by-side review and names to check are saved on this PC for your eyes only.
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
          <h2>The test could not run</h2>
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
              <p className="eyebrow">Test run failed</p>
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
