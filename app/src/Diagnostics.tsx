import { usePipelineDiagnostics } from "./usePipelineDiagnostics";
import type {
  PipelineDiagnosticsOutcome,
  PipelineSmokeReport,
  PipelineTestReport,
} from "./types";
import "./diagnostics.css";

function TestsResult({ tests }: { tests: PipelineTestReport }) {
  const passed = tests.status === "passed";
  return (
    <section
      className={`card result-card ${passed ? "result-success" : "result-failure"}`}
      aria-labelledby="pipeline-tests-title"
      data-testid="pipeline-tests"
      data-status={tests.status}
    >
      <div className="result-heading">
        <span
          className={`status-mark ${
            passed ? "status-mark-success" : "status-mark-failure"
          }`}
          aria-hidden="true"
        />
        <div>
          <p className="eyebrow">Pipeline test suite</p>
          <h2 id="pipeline-tests-title">
            {passed ? "Pipeline tests passed" : "Pipeline tests failed"}
          </h2>
        </div>
      </div>

      <dl className="metrics-grid diagnostics-metrics">
        <div className="metric">
          <dt>Passed</dt>
          <dd data-testid="tests-passed">{tests.passed}</dd>
        </div>
        <div className="metric">
          <dt>Failed</dt>
          <dd data-testid="tests-failed">{tests.failed}</dd>
        </div>
        <div className="metric">
          <dt>Skipped</dt>
          <dd data-testid="tests-skipped">{tests.skipped}</dd>
        </div>
        <div className="metric">
          <dt>Total</dt>
          <dd data-testid="tests-total">{tests.total}</dd>
        </div>
        <div className="metric">
          <dt>Exit status</dt>
          <dd data-testid="tests-exit-code">
            {tests.exitCode === null ? "terminated" : tests.exitCode}
          </dd>
        </div>
      </dl>

      {tests.failedIds.length > 0 ? (
        <div className="diagnostics-list" data-testid="tests-failed-ids">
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
    </section>
  );
}

function SmokeResult({ smoke }: { smoke: PipelineSmokeReport }) {
  const passed = smoke.status === "passed";
  return (
    <section
      className={`card result-card ${passed ? "result-success" : "result-failure"}`}
      aria-labelledby="pipeline-smoke-title"
      data-testid="pipeline-smoke"
      data-status={smoke.status}
      role={passed ? undefined : "alert"}
    >
      <div className="result-heading">
        <span
          className={`status-mark ${
            passed ? "status-mark-success" : "status-mark-failure"
          }`}
          aria-hidden="true"
        />
        <div>
          <p className="eyebrow">Bundled interpreter smoke</p>
          <h2 id="pipeline-smoke-title">
            {passed ? "Smoke roundtrip passed" : "Smoke roundtrip failed"}
          </h2>
        </div>
      </div>

      <dl className="metrics-grid diagnostics-metrics">
        <div className="metric">
          <dt>Python</dt>
          <dd data-testid="smoke-python">{smoke.pythonVersion ?? "—"}</dd>
        </div>
        <div className="metric">
          <dt>SQLite</dt>
          <dd data-testid="smoke-sqlite">{smoke.sqliteVersion ?? "—"}</dd>
        </div>
        <div className="metric">
          <dt>FTS5</dt>
          <dd data-testid="smoke-fts5">{smoke.fts5 ? "OK" : "Failed"}</dd>
        </div>
        <div className="metric">
          <dt>Workspace roundtrip</dt>
          <dd data-testid="smoke-workspace">
            {smoke.workspaceRoundtrip ? "OK" : "Failed"}
          </dd>
        </div>
        <div className="metric">
          <dt>Nonce roundtrip</dt>
          <dd data-testid="smoke-nonce">{smoke.nonceVerified ? "OK" : "Failed"}</dd>
        </div>
        <div className="metric">
          <dt>Exit status</dt>
          <dd data-testid="smoke-exit-code">
            {smoke.exitCode === null ? "terminated" : smoke.exitCode}
          </dd>
        </div>
      </dl>

      {smoke.error ? (
        <p className="failure-message" data-testid="smoke-error">
          {smoke.error}
        </p>
      ) : null}
    </section>
  );
}

function DiagnosticsFailure({
  outcome,
}: {
  outcome: Extract<PipelineDiagnosticsOutcome, { status: "failure" }>;
}) {
  return (
    <section
      className="card result-card result-failure"
      role="alert"
      data-testid="diagnostics-failure"
      data-error-code={outcome.code}
    >
      <div className="result-heading">
        <span className="status-mark status-mark-failure" aria-hidden="true" />
        <div>
          <p className="eyebrow">Diagnostics failed</p>
          <h2>{outcome.title}</h2>
        </div>
      </div>
      <p className="failure-message">{outcome.message}</p>
      <div className="hint-box" data-testid="diagnostics-failure-hint">
        <p className="field-label">What to do next</p>
        <p>{outcome.hint}</p>
      </div>
      {outcome.missing.length > 0 ? (
        <div className="diagnostics-list" data-testid="diagnostics-missing">
          <p className="field-label">Missing from the bundle</p>
          <ul>
            {outcome.missing.map((item) => (
              <li key={item}>
                <code>{item}</code>
              </li>
            ))}
          </ul>
        </div>
      ) : null}
    </section>
  );
}

export default function Diagnostics() {
  const {
    bundle,
    bundleLoading,
    bundleError,
    running,
    outcome,
    requestError,
    runDiagnostics,
  } = usePipelineDiagnostics();

  return (
    <div className="diagnostics" data-testid="diagnostics-screen">
      <header className="page-header">
        <p className="eyebrow">Advanced</p>
        <h1>Troubleshooting</h1>
        <p className="page-lede">
          Checks that the app's bundled helpers are complete and working: it runs the bundled
          Python test suite and a smoke roundtrip through the embedded interpreter against your
          folder. No system Python, runtime pip, or network access is used.
        </p>
      </header>

      {bundleLoading ? (
        <div className="card diagnostics-card" role="status" data-testid="bundle-loading">
          <span className="spinner" aria-hidden="true" />
          <p>Checking bundled Python…</p>
        </div>
      ) : null}

      {bundleError ? (
        <section
          className="card result-card result-failure"
          role="alert"
          data-testid="bundle-error"
          data-error-code="invocation_failed"
        >
          <h2>Could not check the bundled Python pipeline</h2>
          <p className="failure-message">{bundleError}</p>
        </section>
      ) : null}

      {bundle?.status === "missing" ? (
        <section
          className="card result-card result-failure"
          role="alert"
          data-testid="bundle-missing"
          data-error-code="missing_bundle"
        >
          <div className="result-heading">
            <span className="status-mark status-mark-failure" aria-hidden="true" />
            <div>
              <p className="eyebrow">Bundled pipeline unavailable</p>
              <h2>Bundled Python pipeline is missing</h2>
            </div>
          </div>
          <p className="failure-message">{bundle.message}</p>
          <div className="hint-box" data-testid="bundle-missing-hint">
            <p className="field-label">What to do next</p>
            <p>{bundle.hint}</p>
          </div>
          {bundle.missing.length > 0 ? (
            <div className="diagnostics-list" data-testid="bundle-missing-items">
              <p className="field-label">Missing from the bundle</p>
              <ul>
                {bundle.missing.map((item) => (
                  <li key={item}>
                    <code>{item}</code>
                  </li>
                ))}
              </ul>
            </div>
          ) : null}
        </section>
      ) : null}

      {bundle?.status === "ready" ? (
        <section className="card diagnostics-card" data-testid="bundle-ready">
          <div className="title-row">
            <h2>Bundled Python {bundle.bundle.pythonVersion}</h2>
            <span className="badge badge-free">Ready</span>
          </div>
          <p className="diagnostics-path" data-testid="bundle-python-path">
            <code>{bundle.bundle.pythonExe}</code>
          </p>
          <p className="action-note">
            Required imports:{" "}
            {bundle.bundle.requiredImports.length === 0
              ? "stdlib only"
              : bundle.bundle.requiredImports.join(", ")}
          </p>
          <div className="profile-actions">
            <button
              type="button"
              className="primary-button"
              onClick={() => void runDiagnostics()}
              disabled={running}
              aria-busy={running}
            >
              {running ? (
                <>
                  <span className="spinner" aria-hidden="true" />
                  Running diagnostics…
                </>
              ) : (
                "Run diagnostics"
              )}
            </button>
            <p className="action-note">
              Runs the pipeline test suite and a smoke roundtrip through the embedded
              interpreter.
            </p>
          </div>
        </section>
      ) : null}

      {requestError ? (
        <section
          className="card result-card result-failure"
          role="alert"
          data-testid="diagnostics-request-error"
          data-error-code="invocation_failed"
        >
          <h2>Diagnostics could not run</h2>
          <p className="failure-message">{requestError}</p>
        </section>
      ) : null}

      {outcome?.status === "failure" ? <DiagnosticsFailure outcome={outcome} /> : null}

      {outcome?.status === "ran" ? (
        <>
          <TestsResult tests={outcome.tests} />
          <SmokeResult smoke={outcome.smoke} />
        </>
      ) : null}
    </div>
  );
}
