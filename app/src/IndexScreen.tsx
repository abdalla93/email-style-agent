import { useEffect, useState } from "react";
import type { FormEvent } from "react";

import DetailsDisclosure from "./DetailsDisclosure";
import { tauriIndexApi } from "./indexApi";
import type { IndexApi } from "./indexApi";
import type {
  BuildIndexOutcome,
  EmbeddingModelInfo,
  IndexFailure,
  IndexProgress,
  IndexSnapshot,
  RetrievedExemplar,
  RetrieveOutcome,
  RetrieveRequest,
  RetrieveResult,
} from "./types";
import "./index.css";

function errorMessage(error: unknown): string {
  if (typeof error === "string") {
    return error;
  }
  if (error instanceof Error) {
    return error.message;
  }
  return String(error);
}

function formatMiB(bytes: number): string {
  return `${(bytes / (1024 * 1024)).toFixed(1)} MiB`;
}

function formatExactBytes(bytes: number): string {
  return `${bytes.toLocaleString("en-US")} bytes`;
}

function progressLabel(progress: IndexProgress): string {
  switch (progress.stage) {
    case "checking":
      return "Checking the search add-on…";
    case "downloading": {
      const percent =
        progress.doneBytes != null && progress.totalBytes
          ? ` ${Math.min(100, Math.round((progress.doneBytes / progress.totalBytes) * 100))}%`
          : "";
      return `Downloading the search add-on${percent}`;
    }
    case "loading":
      return "Loading the search add-on…";
    case "embedding":
      return progress.done != null && progress.total != null
        ? `Preparing past email examples ${progress.done} / ${progress.total}`
        : "Preparing past email examples…";
    case "writing":
      return progress.done != null && progress.total != null
        ? `Building search ${progress.done} / ${progress.total}`
        : "Building search…";
    default:
      return progress.stage;
  }
}

function ModelFacts({
  model,
  testIdPrefix,
}: {
  model: EmbeddingModelInfo;
  testIdPrefix: string;
}) {
  return (
    <>
      <dl className="index-facts">
        <div>
          <dt>Download size</dt>
          <dd data-testid={`${testIdPrefix}-size`}>
            {formatMiB(model.sizeBytes)} model · {formatMiB(model.downloadSizeBytes)} total
          </dd>
        </div>
        <div>
          <dt>License</dt>
          <dd data-testid={`${testIdPrefix}-license`}>{model.license}</dd>
        </div>
      </dl>
      <DetailsDisclosure summary="Show details" testId={`${testIdPrefix}-details`}>
        <dl className="index-facts">
          <div>
            <dt>Model name</dt>
            <dd data-testid={`${testIdPrefix}-name`}>{model.name}</dd>
          </div>
          <div>
            <dt>Exact download size</dt>
            <dd data-testid={`${testIdPrefix}-bytes`}>
              {formatExactBytes(model.sizeBytes)} weights ·{" "}
              {formatExactBytes(model.downloadSizeBytes)} total
            </dd>
          </div>
          {model.licenseNote ? (
            <div>
              <dt>License note</dt>
              <dd>{model.licenseNote}</dd>
            </div>
          ) : null}
          <div>
            <dt>Checksum (SHA-256)</dt>
            <dd>
              <code className="index-checksum" data-testid={`${testIdPrefix}-checksum`}>
                {model.checksumSha256}
              </code>
            </dd>
          </div>
          <div>
            <dt>Dimensions / source</dt>
            <dd>
              {model.dimensions} dims · <code>{model.repo}</code> @{" "}
              <code>{model.revision.slice(0, 12)}</code> · <code>{model.modelFile}</code> ·{" "}
              <a href={model.sourceUrl} target="_blank" rel="noreferrer">
                {model.sourceUrl}
              </a>
            </dd>
          </div>
        </dl>
      </DetailsDisclosure>
    </>
  );
}

function FailureCard({
  failure,
  testId,
  heading,
}: {
  failure: IndexFailure;
  testId: string;
  heading: string;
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
          <p className="eyebrow">{heading}</p>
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

function ExemplarCard({ exemplar }: { exemplar: RetrievedExemplar }) {
  return (
    <article
      className="index-exemplar"
      data-testid="retrieval-exemplar"
      data-id={exemplar.id}
    >
      <div className="index-exemplar-head">
        <h3>Past email example</h3>
        {exemplar.source === "approved_draft" ? (
          <span className="index-badge index-badge-approved" data-testid="approved-draft-badge">
            From a saved final text
          </span>
        ) : null}
      </div>
      {exemplar.subject ? (
        <div className="index-exemplar-field">
          <span className="field-label">Subject</span>
          <pre dir="auto">{exemplar.subject}</pre>
        </div>
      ) : null}
      {exemplar.greeting ? (
        <div className="index-exemplar-field">
          <span className="field-label">Greeting</span>
          <pre dir="auto">{exemplar.greeting}</pre>
        </div>
      ) : null}
      <div className="index-exemplar-field">
        <span className="field-label">Body</span>
        <pre dir="auto">{exemplar.body}</pre>
      </div>
      {exemplar.signoff ? (
        <div className="index-exemplar-field">
          <span className="field-label">Sign-off</span>
          <pre dir="auto">{exemplar.signoff}</pre>
        </div>
      ) : null}
      <DetailsDisclosure summary="Technical details" testId={`exemplar-details-${exemplar.id}`}>
        <p className="index-exemplar-meta">
          <span>{exemplar.id}</span>
          <span aria-hidden="true"> · </span>
          <span>{exemplar.lang}</span>
          <span aria-hidden="true"> · </span>
          <span>{exemplar.type ?? "untyped"}</span>
          <span aria-hidden="true"> · </span>
          <span>{exemplar.source}</span>
          {exemplar.recipientAlias ? (
            <>
              <span aria-hidden="true"> · </span>
              <span>{exemplar.recipientAlias}</span>
            </>
          ) : null}
        </p>
        <dl className="index-score-row">
          <div>
            <dt>BM25 rank</dt>
            <dd>{exemplar.bm25Rank ?? "—"}</dd>
          </div>
          <div>
            <dt>Vector rank</dt>
            <dd>{exemplar.vectorRank ?? "—"}</dd>
          </div>
          <div>
            <dt>RRF score</dt>
            <dd data-testid="exemplar-rrf">{exemplar.rrfScore.toFixed(5)}</dd>
          </div>
          <div>
            <dt>Recency weight</dt>
            <dd>{exemplar.recencyWeight.toFixed(3)}</dd>
          </div>
          <div>
            <dt>Source weight</dt>
            <dd>{exemplar.sourceWeight.toFixed(2)}</dd>
          </div>
          <div>
            <dt>Final score</dt>
            <dd data-testid="exemplar-final">{exemplar.finalScore.toFixed(5)}</dd>
          </div>
        </dl>
      </DetailsDisclosure>
    </article>
  );
}

function RetrievalResultView({ result }: { result: RetrieveResult }) {
  return (
    <section className="card index-section" data-testid="retrieval-result">
      <div className="index-section-head">
        <div>
          <p className="eyebrow">Search result</p>
          <h2>Past email examples</h2>
        </div>
        <span
          className={`index-badge ${result.vectorUsed ? "index-badge-on" : "index-badge-off"}`}
          data-testid="retrieval-vector-status"
        >
          {result.vectorUsed ? "Keywords + meaning" : "Keywords only"}
        </span>
      </div>

      {result.results.length === 0 ? (
        <p className="action-note" data-testid="retrieval-empty">
          No past email examples matched these filters.
        </p>
      ) : (
        <div className="index-exemplars" data-testid="retrieval-exemplars">
          {result.results.map((exemplar) => (
            <ExemplarCard key={exemplar.id} exemplar={exemplar} />
          ))}
        </div>
      )}

      <DetailsDisclosure summary="Technical details" testId="retrieval-technical">
        <dl className="index-summary-grid" data-testid="retrieval-summary">
          <div>
            <dt>Candidates</dt>
            <dd data-testid="retrieval-candidates">{result.counts.candidates}</dd>
          </div>
          <div>
            <dt>BM25 hits</dt>
            <dd data-testid="retrieval-bm25">{result.counts.bm25}</dd>
          </div>
          <div>
            <dt>Vector hits</dt>
            <dd data-testid="retrieval-vector">{result.counts.vector}</dd>
          </div>
          <div>
            <dt>Selected</dt>
            <dd data-testid="retrieval-selected">{result.counts.selected}</dd>
          </div>
          <div>
            <dt>Context tokens</dt>
            <dd data-testid="retrieval-tokens">
              {result.estimatedTokens} / {result.tokenBudget}
            </dd>
          </div>
          <div>
            <dt>RRF k</dt>
            <dd>{result.rrfK}</dd>
          </div>
        </dl>

        <p className="action-note" data-testid="retrieval-meta">
          Embedder <code>{result.embedder.modelId}</code> · filters: lang{" "}
          <code>{result.filters.lang}</code>, type{" "}
          <code>{result.filters.type ?? "any"}</code>, recipient{" "}
          <code>{result.filters.recipient ?? "any"}</code> · holdout excluded · token budget ~
          {result.tokenBudget}
          {!result.vectorUsed && result.vectorSkipped ? (
            <>
              {" "}
              · semantic search skipped (<code>{result.vectorSkipped}</code>)
            </>
          ) : null}
        </p>

        <div className="index-context-block">
          <p className="field-label">
            Assembled context (each example wrapped in &lt;untrusted_email id="..."&gt;)
          </p>
          <pre className="index-context" dir="auto" data-testid="retrieval-context">
            {result.context}
          </pre>
        </div>
      </DetailsDisclosure>
    </section>
  );
}

export interface IndexScreenProps {
  api?: IndexApi;
}

export default function IndexScreen({ api = tauriIndexApi }: IndexScreenProps) {
  const [snapshot, setSnapshot] = useState<IndexSnapshot | null>(null);
  const [loading, setLoading] = useState(true);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [reloadToken, setReloadToken] = useState(0);

  const [busy, setBusy] = useState<"approve" | "refuse" | "build" | null>(null);
  const [progress, setProgress] = useState<IndexProgress | null>(null);
  const [embeddingError, setEmbeddingError] = useState<IndexFailure | null>(null);
  const [buildOutcome, setBuildOutcome] = useState<BuildIndexOutcome | null>(null);
  const [buildRequestError, setBuildRequestError] = useState<string | null>(null);

  const [lang, setLang] = useState("en");
  const [typeFilter, setTypeFilter] = useState("");
  const [recipientFilter, setRecipientFilter] = useState("");
  const [query, setQuery] = useState("");
  const [k, setK] = useState("8");
  const [retrieving, setRetrieving] = useState(false);
  const [retrieveOutcome, setRetrieveOutcome] = useState<RetrieveOutcome | null>(null);
  const [retrieveRequestError, setRetrieveRequestError] = useState<string | null>(null);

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

  async function refreshSnapshot() {
    try {
      const refreshed = await api.getSnapshot();
      setSnapshot(refreshed);
    } catch {
      // Keep the previous snapshot; the visible error already explains the failure.
    }
  }

  async function handleApprove() {
    setBusy("approve");
    setProgress(null);
    setEmbeddingError(null);
    setBuildOutcome(null);
    setBuildRequestError(null);
    try {
      const outcome = await api.approveModel((next) => setProgress(next));
      if (outcome.status === "failure") {
        setEmbeddingError({
          code: outcome.code,
          title: outcome.title,
          message: outcome.message,
          hint: outcome.hint,
        });
        await refreshSnapshot();
      } else {
        setSnapshot(outcome.snapshot);
      }
    } catch (error: unknown) {
      setEmbeddingError({
        code: "invocation_failed",
        title: "The search add-on download could not start",
        message: errorMessage(error),
        hint: "Check your folder and try again.",
      });
    } finally {
      setBusy(null);
      setProgress(null);
    }
  }

  async function handleRefuse() {
    setBusy("refuse");
    setProgress(null);
    setEmbeddingError(null);
    setBuildOutcome(null);
    setBuildRequestError(null);
    try {
      const outcome = await api.refuseModel();
      if (outcome.status === "failure") {
        setEmbeddingError({
          code: outcome.code,
          title: outcome.title,
          message: outcome.message,
          hint: outcome.hint,
        });
        await refreshSnapshot();
      } else {
        setSnapshot(outcome.snapshot);
      }
    } catch (error: unknown) {
      setEmbeddingError({
        code: "invocation_failed",
        title: "Your search choice could not be saved",
        message: errorMessage(error),
        hint: "Check your folder and try again.",
      });
    } finally {
      setBusy(null);
    }
  }

  async function handleBuild() {
    setBusy("build");
    setProgress(null);
    setBuildOutcome(null);
    setBuildRequestError(null);
    try {
      const outcome = await api.buildIndex((next) => setProgress(next));
      setBuildOutcome(outcome);
      if (outcome.status === "built") {
        setSnapshot(outcome.snapshot);
      }
    } catch (error: unknown) {
      setBuildRequestError(errorMessage(error));
    } finally {
      setBusy(null);
      setProgress(null);
    }
  }

  async function handleRetrieve(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    setRetrieving(true);
    setRetrieveOutcome(null);
    setRetrieveRequestError(null);
    const parsedK = Number.parseInt(k, 10);
    const request: RetrieveRequest = {
      lang,
      query,
      type: typeFilter.trim() ? typeFilter.trim() : null,
      recipient: recipientFilter.trim() ? recipientFilter.trim() : null,
      k: Number.isFinite(parsedK) ? parsedK : 8,
    };
    try {
      const outcome = await api.retrieve(request);
      setRetrieveOutcome(outcome);
    } catch (error: unknown) {
      setRetrieveRequestError(errorMessage(error));
    } finally {
      setRetrieving(false);
    }
  }

  if (loading) {
    return (
      <div className="index-screen" data-testid="index-screen">
        <div className="setup-loading" role="status" data-testid="index-loading">
          <span className="spinner" aria-hidden="true" />
          <p>Loading search settings…</p>
        </div>
      </div>
    );
  }

  if (loadError || !snapshot) {
    return (
      <div className="index-screen" data-testid="index-screen">
        <section
          className="card result-card result-failure"
          role="alert"
          data-testid="index-load-error"
        >
          <h2>Search screen could not load</h2>
          <p className="failure-message">
            {loadError ?? "Search settings are unavailable right now."}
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

  const { approval, models, index } = snapshot;
  const embedsEnabled = approval.choice === "approved" && approval.modelReady;
  const buildModeNote = embedsEnabled
    ? "Keywords and meaning search are on: past emails are matched by words and by meaning."
    : approval.choice === "refused"
      ? "Keyword search only: the download was declined, and search still works without the add-on."
      : approval.choice === "approved"
        ? "Keyword search only: the search add-on is not ready yet. Download it again or keep keyword search."
        : "Keyword search only: the optional search add-on has not been downloaded.";

  const approveButton = (
    <button
      type="button"
      className="primary-button"
      onClick={() => void handleApprove()}
      disabled={busy !== null}
      aria-busy={busy === "approve"}
    >
      {busy === "approve" ? (
        <>
          <span className="spinner" aria-hidden="true" />
          Downloading…
        </>
      ) : (
        "Download search add-on"
      )}
    </button>
  );

  const refuseButton = (
    <button
      type="button"
      className="secondary-button"
      onClick={() => void handleRefuse()}
      disabled={busy !== null}
      aria-busy={busy === "refuse"}
    >
      {busy === "refuse" ? "Saving choice…" : "Use keyword search only"}
    </button>
  );

  return (
    <div className="index-screen" data-testid="index-screen">
      <header className="page-header">
        <p className="eyebrow">Get started</p>
        <h1>Search</h1>
        <p className="page-lede">
          Set up search so drafts can find past emails that match what you are writing. Search
          looks only at text with personal details hidden, and held-back emails are never shown.
        </p>
      </header>

      {embeddingError ? (
        <FailureCard
          failure={embeddingError}
          testId="embedding-error"
          heading="Search add-on step failed"
        />
      ) : null}

      {approval.choice === "undecided" ? (
        <section
          className="card index-approval"
          role="dialog"
          aria-labelledby="embedding-approval-title"
          data-testid="embedding-approval-dialog"
        >
          <div>
            <p className="eyebrow">Optional download</p>
            <h2 id="embedding-approval-title">Download the search add-on?</h2>
          </div>
          <p className="index-policy">
            Search can match past emails by meaning as well as by keyword with an optional add-on.
            It is downloaded once to a folder outside your saved data, and nothing is downloaded
            until you choose. If you decline, search uses keywords only.
          </p>
          <DetailsDisclosure summary="Show details" testId="embedding-cache-details">
            <p className="index-policy">
              Add-on folder (model cache):{" "}
              <code data-testid="embedding-cache-dir">{approval.cacheDir}</code>
            </p>
          </DetailsDisclosure>
          <div className="index-model-card" data-testid="embedding-model-primary">
            <h3>Preferred search add-on</h3>
            <ModelFacts model={models.primary} testIdPrefix="primary-model" />
          </div>
          <div className="index-model-card index-model-fallback" data-testid="embedding-model-fallback">
            <h3>Automatic fallback search add-on</h3>
            <ModelFacts model={models.fallback} testIdPrefix="fallback-model" />
          </div>
          <p className="action-note">
            If the preferred add-on fails to download or load, the app automatically uses the
            built-in fallback. Declining keeps search usable with keywords only and records your
            choice.
          </p>
          <DetailsDisclosure summary="Show details" testId="embedding-choice-details">
            <p className="action-note">
              Choice is recorded in <code>profile/embeddings.json</code>. The preferred model is{" "}
              {models.primary.displayName}; the fallback is {models.fallback.displayName}.
            </p>
          </DetailsDisclosure>
          <div className="profile-actions">
            {approveButton}
            {refuseButton}
          </div>
        </section>
      ) : null}

      {approval.choice === "approved" && approval.modelReady ? (
        <section className="card index-approval" data-testid="embedding-approved">
          <div className="index-section-head">
            <div>
              <p className="eyebrow">Download approved</p>
              <h2>Search add-on ready</h2>
            </div>
            <span className="index-badge index-badge-on">Ready</span>
          </div>
          <p className="action-note" data-testid="approved-model-selection">
            {approval.fallbackUsed
              ? "Using the built-in fallback add-on because the preferred one could not be used."
              : "Using the preferred search add-on."}
          </p>
          <DetailsDisclosure summary="Show details" testId="approved-model-details">
            <dl className="index-facts">
              <div>
                <dt>Selected model</dt>
                <dd data-testid="approved-model-id">
                  <code>{approval.selectedModelId}</code> · {approval.selectedModelName}
                </dd>
              </div>
              <div>
                <dt>Decided at</dt>
                <dd>{approval.decidedAt ?? "—"}</dd>
              </div>
              <div>
                <dt>Add-on folder (model cache)</dt>
                <dd>
                  <code>{approval.cacheDir}</code>
                </dd>
              </div>
            </dl>
          </DetailsDisclosure>
          <div className="profile-actions">
            <button
              type="button"
              className="secondary-button"
              onClick={() => void handleApprove()}
              disabled={busy !== null}
            >
              Download again
            </button>
          </div>
        </section>
      ) : null}

      {approval.choice === "approved" && !approval.modelReady ? (
        <section
          className="card index-approval index-not-ready"
          role="alert"
          data-testid="embedding-not-ready"
        >
          <p className="eyebrow">Download approved</p>
          <h2>Search add-on is not ready</h2>
          <p className="failure-message">
            {approval.status === "prepare_failed"
              ? "The last download or load failed, so meaning search is not available."
              : "The search add-on files are not in the add-on folder yet."}
          </p>
          <p className="action-note">
            Download the add-on again, or choose keyword search only. Building search never
            downloads anything.
          </p>
          {approval.errorCode ? (
            <DetailsDisclosure summary="Technical details" testId="embedding-not-ready-details">
              <p className="action-note">
                Error code: <code>{approval.errorCode}</code>.
              </p>
            </DetailsDisclosure>
          ) : null}
          <div className="profile-actions">
            {approveButton}
            {refuseButton}
          </div>
        </section>
      ) : null}

      {approval.choice === "refused" ? (
        <section className="card index-approval" data-testid="embedding-refused">
          <div className="index-section-head">
            <div>
              <p className="eyebrow">Optional download declined</p>
              <h2>Keyword search only</h2>
            </div>
            <span className="index-badge index-badge-off">Choice saved</span>
          </div>
          <p>
            You chose not to download the search add-on. Search still works with keywords only, and
            you can change your mind later.
          </p>
          <DetailsDisclosure summary="Show details" testId="embedding-refused-details">
            <p>
              Choice recorded in <code>profile/embeddings.json</code> (
              {approval.decidedAt ?? "recorded"}).
            </p>
          </DetailsDisclosure>
          <div className="profile-actions">
            <button
              type="button"
              className="secondary-button"
              onClick={() => void handleApprove()}
              disabled={busy !== null}
            >
              Download the add-on later
            </button>
          </div>
        </section>
      ) : null}

      {busy === "approve" || busy === "build" ? (
        <section className="card index-progress-card" role="status" data-testid="index-progress">
          <div className="index-progress-head">
            <span className="spinner" aria-hidden="true" />
            <p>
              {progress
                ? progressLabel(progress)
                : busy === "approve"
                  ? "Downloading the search add-on…"
                  : "Building search…"}
            </p>
          </div>
          {progress?.done != null && progress?.total ? (
            <progress
              className="index-progress-bar"
              max={progress.total}
              value={progress.done}
              aria-label="Search build progress"
            />
          ) : null}
        </section>
      ) : null}

      <section className="card index-section" aria-labelledby="index-build-title">
        <div className="index-section-head">
          <div>
            <p className="eyebrow">Uses hidden-detail text only</p>
            <h2 id="index-build-title">Build search</h2>
          </div>
          {index.exists ? (
            <span className="index-badge index-badge-on" data-testid="index-built-badge">
              Search ready
            </span>
          ) : (
            <span className="index-badge index-badge-off" data-testid="index-missing-badge">
              Not built yet
            </span>
          )}
        </div>
        <p className="action-note" data-testid="index-mode-note">
          {buildModeNote}
        </p>
        {index.exists ? (
          <>
            <dl className="index-summary-grid" data-testid="index-state">
              <div>
                <dt>Emails</dt>
                <dd data-testid="index-total">{index.totalEmails}</dd>
              </div>
              <div>
                <dt>Included in search</dt>
                <dd data-testid="index-learning">{index.learningEmails}</dd>
              </div>
              <div>
                <dt>Held back</dt>
                <dd data-testid="index-holdout">{index.holdoutEmails}</dd>
              </div>
            </dl>
            <DetailsDisclosure summary="Technical details" testId="index-state-details">
              <dl className="index-summary-grid">
                <div>
                  <dt>Embedding rows</dt>
                  <dd data-testid="index-embeddings">{index.embeddingRows}</dd>
                </div>
                <div>
                  <dt>Built at</dt>
                  <dd data-testid="index-built-at">{index.builtAt ?? "—"}</dd>
                </div>
                <div>
                  <dt>Embedder</dt>
                  <dd data-testid="index-embedder">
                    <code>{index.embedderModelId ?? "—"}</code>
                    {index.keywordOnly ? " · keyword-only" : ` · ${index.dimensions} dims`}
                  </dd>
                </div>
              </dl>
            </DetailsDisclosure>
          </>
        ) : (
          <p className="action-note" data-testid="index-empty">
            No search has been built yet. Build search to collect your past email examples.
          </p>
        )}
        {index.problem ? (
          <p className="index-inline-problem" role="alert" data-testid="index-state-problem">
            {index.problem}
          </p>
        ) : null}
        <div className="profile-actions">
          <button
            type="button"
            className="primary-button"
            onClick={() => void handleBuild()}
            disabled={busy !== null}
            aria-busy={busy === "build"}
          >
            {busy === "build" ? (
              <>
                <span className="spinner" aria-hidden="true" />
                Building search…
              </>
            ) : (
              "Build search"
            )}
          </button>
        </div>
        <DetailsDisclosure summary="Show details" testId="index-build-details">
          <p className="action-note">
            Search file: <code>data/safe/index.sqlite</code>
            {index.exists ? (
              <>
                {" "}
                · built {index.builtAt ?? "—"}
                {index.keywordOnly
                  ? " · keyword-only (no embeddings)"
                  : ` · ${index.dimensions} dims`}
              </>
            ) : (
              <>
                {" "}
                · source files: <code>data/safe/emails_redacted.jsonl</code> and{" "}
                <code>data/safe/holdout_redacted.jsonl</code>
              </>
            )}
          </p>
        </DetailsDisclosure>

        {buildRequestError ? (
          <section
            className="card result-card result-failure"
            role="alert"
            data-testid="index-build-request-error"
          >
            <h2>Search could not be built</h2>
            <p className="failure-message">{buildRequestError}</p>
          </section>
        ) : null}

        {buildOutcome?.status === "failure" ? (
          <FailureCard
            failure={buildOutcome}
            testId="index-build-error"
            heading="Build search failed"
          />
        ) : null}

        {buildOutcome?.status === "built" ? (
          <section className="index-build-result" data-testid="index-build-result">
            <h3>Search built</h3>
            <dl className="index-summary-grid">
              <div>
                <dt>Emails</dt>
                <dd data-testid="build-result-total">{buildOutcome.result.totalEmails}</dd>
              </div>
              <div>
                <dt>Included</dt>
                <dd data-testid="build-result-learning">{buildOutcome.result.learningEmails}</dd>
              </div>
              <div>
                <dt>Held back</dt>
                <dd data-testid="build-result-holdout">{buildOutcome.result.holdoutEmails}</dd>
              </div>
            </dl>
            <p className="action-note">Past email examples are ready to search.</p>
            <DetailsDisclosure summary="Technical details" testId="build-result-details">
              <dl className="index-summary-grid">
                <div>
                  <dt>FTS rows</dt>
                  <dd>{buildOutcome.result.ftsRows}</dd>
                </div>
                <div>
                  <dt>Embedding rows</dt>
                  <dd data-testid="build-result-embeddings">{buildOutcome.result.embeddingRows}</dd>
                </div>
                <div>
                  <dt>Built at</dt>
                  <dd>{buildOutcome.result.builtAt}</dd>
                </div>
              </dl>
              <p className="action-note" data-testid="build-result-embedder">
                Embedder <code>{buildOutcome.result.embedder.modelId}</code> ·{" "}
                {buildOutcome.result.embedder.modelName} ·{" "}
                {buildOutcome.result.embedder.keywordOnly
                  ? "keyword-only (no embeddings)"
                  : `${buildOutcome.result.embedder.dimensions} dims`}{" "}
                · <code>{buildOutcome.result.index}</code>
              </p>
            </DetailsDisclosure>
          </section>
        ) : null}
      </section>

      <section className="card index-section" aria-labelledby="retrieval-title">
        <div className="index-section-head">
          <div>
            <p className="eyebrow">See it in action</p>
            <h2 id="retrieval-title">Try a search</h2>
          </div>
          <span className="index-badge index-badge-off">Held-back emails never shown</span>
        </div>
        <p className="action-note">
          Find past email examples that match a description. You can narrow results by language,
          type, or person. Only text with personal details hidden is shown.
        </p>
        <DetailsDisclosure summary="Technical details" testId="retrieval-intro-details">
          <p className="action-note">
            Language is always filtered; type and recipient are optional. Results are blended with
            RRF(k=60) plus recency and source weights, capped at 40% saved final texts, and fit to a
            token budget with each example wrapped in &lt;untrusted_email&gt; tags.
          </p>
        </DetailsDisclosure>
        <form className="index-retrieval-form" onSubmit={(event) => void handleRetrieve(event)}>
          <div className="index-field">
            <label htmlFor="retrieval-lang">Language</label>
            <select
              id="retrieval-lang"
              value={lang}
              onChange={(event) => setLang(event.target.value)}
            >
              <option value="en">English (en)</option>
              <option value="ar">Arabic (ar)</option>
              <option value="mixed">Mixed (mixed)</option>
            </select>
          </div>
          <div className="index-field">
            <label htmlFor="retrieval-type">Type</label>
            <input
              id="retrieval-type"
              type="text"
              value={typeFilter}
              onChange={(event) => setTypeFilter(event.target.value)}
              placeholder="Any type (e.g. reply)"
            />
          </div>
          <div className="index-field">
            <label htmlFor="retrieval-recipient">Recipient</label>
            <input
              id="retrieval-recipient"
              type="text"
              value={recipientFilter}
              onChange={(event) => setRecipientFilter(event.target.value)}
              placeholder="Alias or relationship"
            />
          </div>
          <div className="index-field index-field-k">
            <label htmlFor="retrieval-k">Max results</label>
            <input
              id="retrieval-k"
              type="number"
              min={1}
              max={100}
              value={k}
              onChange={(event) => setK(event.target.value)}
            />
          </div>
          <div className="index-field index-field-wide">
            <label htmlFor="retrieval-query">Query</label>
            <textarea
              id="retrieval-query"
              rows={2}
              value={query}
              onChange={(event) => setQuery(event.target.value)}
              placeholder="Describe the email you want to find"
            />
          </div>
          <div className="profile-actions index-form-actions">
            <button
              type="submit"
              className="primary-button"
              disabled={retrieving}
              aria-busy={retrieving}
            >
              {retrieving ? (
                <>
                  <span className="spinner" aria-hidden="true" />
                  Searching…
                </>
              ) : (
                "Try a search"
              )}
            </button>
          </div>
        </form>

        {retrieveRequestError ? (
          <section
            className="card result-card result-failure"
            role="alert"
            data-testid="retrieval-request-error"
          >
            <h2>Search could not run</h2>
            <p className="failure-message">{retrieveRequestError}</p>
          </section>
        ) : null}

        {retrieveOutcome?.status === "failure" ? (
          <FailureCard
            failure={retrieveOutcome}
            testId="retrieval-error"
            heading="Search failed"
          />
        ) : null}

        {retrieveOutcome?.status === "ok" ? (
          <RetrievalResultView result={retrieveOutcome.result} />
        ) : null}
      </section>
    </div>
  );
}
