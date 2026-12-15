import { useEffect, useState } from "react";
import type { FormEvent } from "react";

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
      return `Checking embedding model ${progress.model ?? ""}…`;
    case "downloading": {
      const percent =
        progress.doneBytes != null && progress.totalBytes
          ? ` ${Math.min(100, Math.round((progress.doneBytes / progress.totalBytes) * 100))}%`
          : "";
      const file = progress.file ? ` (${progress.file})` : "";
      return `Downloading ${progress.model ?? "embedding model"}${file}${percent}`;
    }
    case "loading":
      return `Loading embedding model ${progress.model ?? ""}…`;
    case "embedding":
      return progress.done != null && progress.total != null
        ? `Embedding Safe Zone emails ${progress.done} / ${progress.total}`
        : "Embedding Safe Zone emails…";
    case "writing":
      return progress.done != null && progress.total != null
        ? `Writing index ${progress.done} / ${progress.total}`
        : "Writing index…";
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
    <dl className="index-facts">
      <div>
        <dt>Model name</dt>
        <dd data-testid={`${testIdPrefix}-name`}>{model.name}</dd>
      </div>
      <div>
        <dt>Download size</dt>
        <dd data-testid={`${testIdPrefix}-size`}>
          {formatMiB(model.sizeBytes)} weights · {formatMiB(model.downloadSizeBytes)} total (
          {formatExactBytes(model.sizeBytes)} weights)
        </dd>
      </div>
      <div>
        <dt>License</dt>
        <dd data-testid={`${testIdPrefix}-license`}>
          {model.license}
          {model.licenseNote ? <span className="index-note"> · {model.licenseNote}</span> : null}
        </dd>
      </div>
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
          <code>{model.revision.slice(0, 12)}</code> · <code>{model.modelFile}</code>
        </dd>
      </div>
    </dl>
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
        <h3>{exemplar.id}</h3>
        <span className="index-exemplar-meta">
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
        </span>
      </div>
      {exemplar.source === "approved_draft" ? (
        <span className="index-badge index-badge-approved" data-testid="approved-draft-badge">
          Approved draft
        </span>
      ) : null}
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
        <span className="field-label">Body (redacted)</span>
        <pre dir="auto">{exemplar.body}</pre>
      </div>
      {exemplar.signoff ? (
        <div className="index-exemplar-field">
          <span className="field-label">Sign-off</span>
          <pre dir="auto">{exemplar.signoff}</pre>
        </div>
      ) : null}
    </article>
  );
}

function RetrievalResultView({ result }: { result: RetrieveResult }) {
  return (
    <section className="card index-section" data-testid="retrieval-result">
      <div className="index-section-head">
        <div>
          <p className="eyebrow">Retrieval test result</p>
          <h2>Redacted exemplars</h2>
        </div>
        <span
          className={`index-badge ${result.vectorUsed ? "index-badge-on" : "index-badge-off"}`}
          data-testid="retrieval-vector-status"
        >
          {result.vectorUsed ? "Vector search on" : "Keyword-only (BM25)"}
        </span>
      </div>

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

      {result.results.length === 0 ? (
        <p className="action-note" data-testid="retrieval-empty">
          No redacted exemplars matched these filters.
        </p>
      ) : (
        <div className="index-exemplars" data-testid="retrieval-exemplars">
          {result.results.map((exemplar) => (
            <ExemplarCard key={exemplar.id} exemplar={exemplar} />
          ))}
        </div>
      )}

      <div className="index-context-block">
        <p className="field-label">
          Assembled context (each exemplar wrapped in &lt;untrusted_email id="..."&gt;)
        </p>
        <pre className="index-context" dir="auto" data-testid="retrieval-context">
          {result.context}
        </pre>
      </div>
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
        title: "Embedding approval could not run",
        message: errorMessage(error),
        hint: "Check the Workspace and try again.",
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
        title: "Embedding refusal could not be saved",
        message: errorMessage(error),
        hint: "Check the Workspace and try again.",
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
          <p>Loading index status…</p>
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
          <h2>Index screen could not load</h2>
          <p className="failure-message">{loadError ?? "The index snapshot is unavailable."}</p>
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
    ? `Hybrid index: FTS5 BM25 + local embeddings (${approval.selectedModelName ?? approval.selectedModelId})`
    : approval.choice === "refused"
      ? "Keyword-only index (BM25): embeddings were declined. Build and retrieval stay usable without embeddings."
      : approval.choice === "approved"
        ? "Keyword-only mode: the approved embedding model is not ready yet. Download it again, or refuse embeddings."
        : "Keyword-only index (BM25): embeddings are not approved yet and no model will be downloaded.";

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
          Approving and downloading…
        </>
      ) : (
        "Approve and download model"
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
      {busy === "refuse" ? "Recording refusal…" : "Refuse embeddings"}
    </button>
  );

  return (
    <div className="index-screen" data-testid="index-screen">
      <header className="page-header">
        <p className="eyebrow">Stage 3 · Safe Zone only</p>
        <h1>Hybrid index</h1>
        <p className="page-lede">
          Build a local SQLite index over redacted Safe Zone emails: FTS5/BM25 keyword search with
          Arabic normalization plus local ONNX embeddings fused with RRF. Holdout threads are stored
          but never retrieved, and every exemplar is wrapped in &lt;untrusted_email&gt; tags.
        </p>
      </header>

      {embeddingError ? (
        <FailureCard
          failure={embeddingError}
          testId="embedding-error"
          heading="Embedding model step failed"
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
            <p className="eyebrow">Explicit approval required</p>
            <h2 id="embedding-approval-title">Download the embedding model?</h2>
          </div>
          <p className="index-policy">
            Hybrid retrieval uses a local embedding model downloaded once into a cache outside the
            repository and Workspace. Nothing is downloaded until you approve. Model cache:{" "}
            <code data-testid="embedding-cache-dir">{approval.cacheDir}</code>
          </p>
          <div className="index-model-card" data-testid="embedding-model-primary">
            <h3>Preferred: {models.primary.displayName}</h3>
            <ModelFacts model={models.primary} testIdPrefix="primary-model" />
          </div>
          <div className="index-model-card index-model-fallback" data-testid="embedding-model-fallback">
            <h3>Automatic fallback: {models.fallback.displayName}</h3>
            <ModelFacts model={models.fallback} testIdPrefix="fallback-model" />
          </div>
          <p className="action-note">
            If the preferred e5-small int8 model fails to download or load, the app falls back to the
            built-in MiniLM model and records which model was selected. Refusing keeps the app usable
            with a keyword-only index and records your choice in profile/embeddings.json.
          </p>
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
              <p className="eyebrow">Embedding model approved</p>
              <h2>Embedding model ready</h2>
            </div>
            <span className="index-badge index-badge-on">Model ready</span>
          </div>
          <dl className="index-facts">
            <div>
              <dt>Selected model</dt>
              <dd data-testid="approved-model-id">
                <code>{approval.selectedModelId}</code> · {approval.selectedModelName}
              </dd>
            </div>
            <div>
              <dt>Selection</dt>
              <dd data-testid="approved-model-selection">
                {approval.fallbackUsed
                  ? "Fallback MiniLM selected after the preferred e5-small model failed."
                  : "Preferred custom e5-small int8 model selected."}
              </dd>
            </div>
            <div>
              <dt>Decided at</dt>
              <dd>{approval.decidedAt ?? "—"}</dd>
            </div>
            <div>
              <dt>Model cache</dt>
              <dd>
                <code>{approval.cacheDir}</code>
              </dd>
            </div>
          </dl>
          <div className="profile-actions">
            <button
              type="button"
              className="secondary-button"
              onClick={() => void handleApprove()}
              disabled={busy !== null}
            >
              Re-verify / download again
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
          <p className="eyebrow">Embedding model approved</p>
          <h2>Embedding model is not ready</h2>
          <p className="failure-message">
            {approval.status === "prepare_failed"
              ? "The last download or load failed, so embeddings are not available."
              : "The approved model files are not present in the model cache yet."}
            {approval.errorCode ? (
              <>
                {" "}
                Error code: <code>{approval.errorCode}</code>.
              </>
            ) : null}
          </p>
          <p className="action-note">
            Approve and download the model again, or refuse embeddings to build a keyword-only
            index. Building the index never downloads models.
          </p>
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
              <p className="eyebrow">Embedding model refused</p>
              <h2>Embeddings declined</h2>
            </div>
            <span className="index-badge index-badge-off">Choice recorded</span>
          </div>
          <p>
            You refused the embedding model download. Your choice is recorded in{" "}
            <code>profile/embeddings.json</code> ({approval.decidedAt ?? "recorded"}). The app stays
            usable without embeddings: the index is keyword-only (BM25) and semantic search is off.
          </p>
          <div className="profile-actions">
            <button
              type="button"
              className="secondary-button"
              onClick={() => void handleApprove()}
              disabled={busy !== null}
            >
              Allow embeddings later
            </button>
          </div>
        </section>
      ) : null}

      {busy === "approve" || busy === "build" ? (
        <section className="card index-progress-card" role="status" data-testid="index-progress">
          <div className="index-progress-head">
            <span className="spinner" aria-hidden="true" />
            <p>{progress ? progressLabel(progress) : busy === "approve" ? "Approving embedding model…" : "Building index…"}</p>
          </div>
          {progress?.done != null && progress?.total ? (
            <progress
              className="index-progress-bar"
              max={progress.total}
              value={progress.done}
              aria-label="Index build progress"
            />
          ) : null}
        </section>
      ) : null}

      <section className="card index-section" aria-labelledby="index-build-title">
        <div className="index-section-head">
          <div>
            <p className="eyebrow">Safe Zone text only</p>
            <h2 id="index-build-title">Build index</h2>
          </div>
          {index.exists ? (
            <span className="index-badge index-badge-on" data-testid="index-built-badge">
              Index built
            </span>
          ) : (
            <span className="index-badge index-badge-off" data-testid="index-missing-badge">
              Not built
            </span>
          )}
        </div>
        <p className="action-note" data-testid="index-mode-note">
          {buildModeNote}
        </p>
        {index.exists ? (
          <dl className="index-summary-grid" data-testid="index-state">
            <div>
              <dt>Total emails</dt>
              <dd data-testid="index-total">{index.totalEmails}</dd>
            </div>
            <div>
              <dt>Learning emails</dt>
              <dd data-testid="index-learning">{index.learningEmails}</dd>
            </div>
            <div>
              <dt>Holdout stored (excluded)</dt>
              <dd data-testid="index-holdout">{index.holdoutEmails}</dd>
            </div>
            <div>
              <dt>Embeddings</dt>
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
        ) : (
          <p className="action-note" data-testid="index-empty">
            No index built yet. Build the index over the redacted Safe Zone datasets
            (data/safe/emails_redacted.jsonl and holdout_redacted.jsonl).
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
                Building index…
              </>
            ) : (
              "Build index"
            )}
          </button>
          <p className="action-note">Index path: <code>data/safe/index.sqlite</code></p>
        </div>

        {buildRequestError ? (
          <section
            className="card result-card result-failure"
            role="alert"
            data-testid="index-build-request-error"
          >
            <h2>Index build could not run</h2>
            <p className="failure-message">{buildRequestError}</p>
          </section>
        ) : null}

        {buildOutcome?.status === "failure" ? (
          <FailureCard
            failure={buildOutcome}
            testId="index-build-error"
            heading="Index build failed"
          />
        ) : null}

        {buildOutcome?.status === "built" ? (
          <section className="index-build-result" data-testid="index-build-result">
            <h3>Index built</h3>
            <dl className="index-summary-grid">
              <div>
                <dt>Total emails</dt>
                <dd data-testid="build-result-total">{buildOutcome.result.totalEmails}</dd>
              </div>
              <div>
                <dt>Learning</dt>
                <dd data-testid="build-result-learning">{buildOutcome.result.learningEmails}</dd>
              </div>
              <div>
                <dt>Holdout flagged</dt>
                <dd data-testid="build-result-holdout">{buildOutcome.result.holdoutEmails}</dd>
              </div>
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
          </section>
        ) : null}
      </section>

      <section className="card index-section" aria-labelledby="retrieval-title">
        <div className="index-section-head">
          <div>
            <p className="eyebrow">Retrieval test</p>
            <h2 id="retrieval-title">Test retrieval</h2>
          </div>
          <span className="index-badge index-badge-off">Holdout always excluded</span>
        </div>
        <p className="action-note">
          Hard language filter, optional type/recipient filters, RRF(k=60) fusion, recency and
          source weights, 40% approved_draft cap, ~2,000-token budget, and &lt;untrusted_email&gt;
          wrapping. Only redacted Safe Zone text is shown.
        </p>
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
              placeholder="Alias or category"
            />
          </div>
          <div className="index-field index-field-k">
            <label htmlFor="retrieval-k">K</label>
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
                  Testing retrieval…
                </>
              ) : (
                "Test retrieval"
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
            <h2>Retrieval test could not run</h2>
            <p className="failure-message">{retrieveRequestError}</p>
          </section>
        ) : null}

        {retrieveOutcome?.status === "failure" ? (
          <FailureCard
            failure={retrieveOutcome}
            testId="retrieval-error"
            heading="Retrieval test failed"
          />
        ) : null}

        {retrieveOutcome?.status === "ok" ? (
          <RetrievalResultView result={retrieveOutcome.result} />
        ) : null}
      </section>
    </div>
  );
}
