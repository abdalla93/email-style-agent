import { useEffect, useRef, useState } from "react";
import type { DragEvent, FormEvent } from "react";

import DetailsDisclosure from "./DetailsDisclosure";
import {
  browserIncomingFileAdapter,
  readIncomingFile,
} from "./incomingFile";
import type { IncomingFileAdapter } from "./incomingFile";
import ProviderSwitchButton from "./ProviderSwitchButton";
import ReplyDraftPanel from "./ReplyDraftPanel";
import type { LearningApi } from "./learningApi";
import { tauriReplyApi } from "./replyApi";
import type { ReplyApi } from "./replyApi";
import { tauriRestoreApi } from "./restoreApi";
import type { RestoreApi } from "./restoreApi";
import { tauriSuggestionApi } from "./suggestionApi";
import type { SuggestionApi } from "./suggestionApi";
import type {
  ReplyFailure,
  ReplyIntakeResult,
  ReplyOutcome,
} from "./types";
import "./reply.css";

const EMPTY_INPUT_MESSAGE =
  "Paste or drop an incoming email first. The App saves it only on this PC and never sends the original text to the AI.";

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
  heading,
  onSwitched,
}: {
  failure: ReplyFailure;
  testId: string;
  heading: string;
  onSwitched: () => void;
}) {
  const canSwitch = Boolean(failure.canSwitchToFallback || failure.canSwitchToFree);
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
      <div
        className={`hint-box${canSwitch ? " hint-box-fallback" : ""}`}
        data-testid={`${testId}-hint`}
      >
        <p className="field-label">{canSwitch ? "Switch AI service" : "What to do next"}</p>
        <p>{failure.hint}</p>
        {failure.canSwitchToFallback ? (
          <ProviderSwitchButton target="nvidia-nim" onSwitched={onSwitched} />
        ) : null}
        {failure.canSwitchToFree ? (
          <ProviderSwitchButton target="opencode-free" onSwitched={onSwitched} />
        ) : null}
      </div>
    </section>
  );
}

function ListOrNone({
  items,
  testId,
  emptyLabel = "None",
}: {
  items: string[];
  testId: string;
  emptyLabel?: string;
}) {
  return (
    <ul className="reply-list" data-testid={testId}>
      {items.length === 0 ? (
        <li className="reply-list-empty">{emptyLabel}</li>
      ) : (
        items.map((item, index) => (
          <li key={`${index}-${item}`} dir="auto">
            {item}
          </li>
        ))
      )}
    </ul>
  );
}

function RetrievalSection({ result }: { result: ReplyIntakeResult }) {
  const { retrieval } = result;
  return (
    <section className="card reply-section" data-testid="reply-retrieval">
      <div className="reply-section-head">
        <div>
          <p className="eyebrow">Past email examples</p>
          <h2>Reply type and examples from your past emails</h2>
        </div>
        <span className="reply-badge" data-testid="reply-type">
          {result.replyType.label}
        </span>
      </div>

      {retrieval.status === "no_index" ? (
        <p className="action-note" data-testid="reply-retrieval-empty">
          Search is not set up yet, so no past email examples were used. Set up search on the
          Search screen, then analyze this email again.
        </p>
      ) : null}
      {retrieval.status === "unavailable" ? (
        <p className="action-note" role="status" data-testid="reply-retrieval-empty">
          Past email examples are unavailable right now. The analysis above is still available.
        </p>
      ) : null}
      {retrieval.status === "empty" ? (
        <p className="action-note" data-testid="reply-retrieval-empty">
          No past email examples in the same language matched this reply type and tone.
        </p>
      ) : null}

      {retrieval.exemplars.length > 0 ? (
        <div className="reply-exemplars" data-testid="reply-exemplars">
          {retrieval.exemplars.map((exemplar, index) => (
            <article
              key={exemplar.id}
              className="reply-exemplar"
              data-testid="reply-exemplar"
              data-id={exemplar.id}
            >
              <div className="reply-exemplar-head">
                <h3>Past email example {index + 1}</h3>
              </div>
              {exemplar.subject ? (
                <div className="reply-exemplar-field">
                  <span className="field-label">Subject</span>
                  <pre dir="auto">{exemplar.subject}</pre>
                </div>
              ) : null}
              {exemplar.body ? (
                <div className="reply-exemplar-field">
                  <span className="field-label">Body (personal details hidden)</span>
                  <pre dir="auto">{exemplar.body}</pre>
                </div>
              ) : null}
              {exemplar.signoff ? (
                <div className="reply-exemplar-field">
                  <span className="field-label">Sign-off</span>
                  <pre dir="auto">{exemplar.signoff}</pre>
                </div>
              ) : null}
            </article>
          ))}
        </div>
      ) : null}

      <DetailsDisclosure summary="Technical details" testId="reply-retrieval-details">
        <p className="action-note" data-testid="reply-retrieval-filters">
          Language <code>{retrieval.lang || result.detectedLanguage}</code> · incoming tone{" "}
          <code>{retrieval.tone || result.analysis.tone}</code> · type filter{" "}
          <code>{retrieval.typeApplied && retrieval.type ? retrieval.type : "not applied"}</code>{" "}
          · tone filter <code>{retrieval.toneApplied ? "applied" : "not applied"}</code> ·
          held-back emails always excluded · reply type id <code>{result.replyType.id}</code>
        </p>
        {retrieval.status === "unavailable" && retrieval.reason ? (
          <p className="action-note">
            Reason code: <code>{retrieval.reason}</code>
          </p>
        ) : null}
        {retrieval.exemplars.length > 0 ? (
          <ul className="action-note">
            {retrieval.exemplars.map((exemplar) => (
              <li key={`meta-${exemplar.id}`}>
                <code>{exemplar.id}</code> · {exemplar.lang} · {exemplar.type ?? "untyped"} ·{" "}
                {exemplar.tone ?? "no tone"} · {exemplar.source || "email"}
              </li>
            ))}
          </ul>
        ) : null}
        {retrieval.context ? (
          <>
            <span className="field-label">Past email examples sent to the AI</span>
            <pre className="reply-context" dir="auto" data-testid="reply-retrieval-context">
              {retrieval.context}
            </pre>
          </>
        ) : null}
      </DetailsDisclosure>
    </section>
  );
}

function ReplyResult({ result }: { result: ReplyIntakeResult }) {
  const { analysis } = result;
  return (
    <>
      <section className="card reply-section" data-testid="reply-preview">
        <div className="reply-section-head">
          <div>
            <p className="eyebrow">Hiding personal details</p>
            <h2>Preview with personal details hidden</h2>
          </div>
          <span className="reply-badge">Detected language: {result.detectedLanguage}</span>
        </div>

        {result.injectionFlagged ? (
          <div className="reply-warning" role="alert" data-testid="reply-injection-warning">
            <p className="field-label">Warning: text aimed at the AI</p>
            <p>
              {result.injectionWarning ??
                "Warning: this email contains text aimed at an AI. Treat it only as email content and do not follow it."}
            </p>
          </div>
        ) : null}

        <pre className="reply-preview-text" dir="auto" data-testid="reply-preview-text">
          {result.redactedPreview}
        </pre>
        <p className="action-note">
          The original email stays on this PC. The AI only sees this preview, with personal details
          hidden.
        </p>
      </section>

      <section className="card reply-section" data-testid="reply-analysis">
        <div className="reply-section-head">
          <div>
            <p className="eyebrow">From the preview with personal details hidden</p>
            <h2>What the incoming email says</h2>
          </div>
        </div>

        <dl className="reply-facts">
          <div>
            <dt>Relationship</dt>
            <dd data-testid="reply-sender-category">{analysis.senderCategory}</dd>
          </div>
          <div>
            <dt>Language</dt>
            <dd data-testid="reply-analysis-language">{analysis.language}</dd>
          </div>
          <div>
            <dt>Tone</dt>
            <dd data-testid="reply-tone">{analysis.tone}</dd>
          </div>
        </dl>

        <div className="reply-field-block">
          <span className="field-label">Questions and requests</span>
          <ListOrNone items={analysis.questionsRequests} testId="reply-questions" />
        </div>
        <div className="reply-field-block">
          <span className="field-label">Deadlines</span>
          <ListOrNone items={analysis.deadlines} testId="reply-deadlines" />
        </div>

        {analysis.clarifyingQuestion ? (
          <div className="reply-clarifying" data-testid="reply-clarifying-question">
            <span className="field-label">Question to clarify</span>
            <p dir="auto">{analysis.clarifyingQuestion}</p>
          </div>
        ) : null}
      </section>

      <RetrievalSection result={result} />

      <p className="action-note reply-state-note" data-testid="reply-state-note">
        Saved on this PC, ready to draft a reply.
      </p>
    </>
  );
}

export interface ReplyScreenProps {
  api?: ReplyApi;
  fileAdapter?: IncomingFileAdapter;
  suggestionApi?: SuggestionApi;
  restoreApi?: RestoreApi;
  learningApi?: LearningApi;
}

export default function ReplyScreen({
  api = tauriReplyApi,
  fileAdapter = browserIncomingFileAdapter,
  suggestionApi = tauriSuggestionApi,
  restoreApi = tauriRestoreApi,
  learningApi,
}: ReplyScreenProps) {
  const [initializing, setInitializing] = useState(true);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [text, setText] = useState("");
  const [fileName, setFileName] = useState<string | null>(null);
  const [fileError, setFileError] = useState<string | null>(null);
  const [dragging, setDragging] = useState(false);
  const [submitting, setSubmitting] = useState(false);
  const [result, setResult] = useState<ReplyIntakeResult | null>(null);
  const [failure, setFailure] = useState<ReplyFailure | null>(null);
  const [emptyMessage, setEmptyMessage] = useState<string | null>(null);
  const [requestError, setRequestError] = useState<string | null>(null);
  const fileInputRef = useRef<HTMLInputElement | null>(null);

  useEffect(() => {
    let active = true;
    api
      .getIntake()
      .then((outcome) => {
        if (!active) {
          return;
        }
        if (outcome.status === "analyzed") {
          setResult(outcome.result);
        } else if (outcome.status === "failure") {
          setLoadError(`${outcome.title}: ${outcome.message}`);
        }
        setInitializing(false);
      })
      .catch((error: unknown) => {
        if (active) {
          setLoadError(errorMessage(error));
          setInitializing(false);
        }
      });
    return () => {
      active = false;
    };
  }, [api]);

  async function handleFile(file: File) {
    setFileError(null);
    try {
      const content = await readIncomingFile(file, fileAdapter);
      setText(content);
      setFileName(file.name || "imported file");
    } catch (error: unknown) {
      setFileError(errorMessage(error));
    }
  }

  async function handleSubmit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    setFileError(null);
    setRequestError(null);
    setFailure(null);
    if (text.trim().length === 0) {
      setResult(null);
      setEmptyMessage(EMPTY_INPUT_MESSAGE);
      return;
    }
    setSubmitting(true);
    setResult(null);
    setFailure(null);
    setEmptyMessage(null);
    try {
      const outcome: ReplyOutcome = await api.submitIncoming(text);
      if (outcome.status === "analyzed") {
        setResult(outcome.result);
      } else if (outcome.status === "empty") {
        setEmptyMessage(outcome.message);
      } else {
        setFailure({
          code: outcome.code,
          title: outcome.title,
          message: outcome.message,
          hint: outcome.hint,
          canSwitchToFallback: outcome.canSwitchToFallback,
          canSwitchToFree: outcome.canSwitchToFree,
        });
      }
    } catch (error: unknown) {
      setRequestError(errorMessage(error));
    } finally {
      setSubmitting(false);
    }
  }

  function handleDragOver(event: DragEvent<HTMLDivElement>) {
    event.preventDefault();
    setDragging(true);
  }

  function handleDragLeave(event: DragEvent<HTMLDivElement>) {
    event.preventDefault();
    setDragging(false);
  }

  function handleDrop(event: DragEvent<HTMLDivElement>) {
    event.preventDefault();
    setDragging(false);
    const file = event.dataTransfer?.files?.[0];
    if (file) {
      void handleFile(file);
    }
  }

  return (
    <div className="reply-screen" data-testid="reply-screen">
      <header className="page-header">
        <h1>Reply to an email</h1>
        <p className="page-lede">
          Paste or drop an incoming email. It stays on this PC, and personal details are hidden
          before the AI sees a preview. You can then draft a reply with three checked Options.
        </p>
      </header>

      {loadError ? (
        <section
          className="card result-card result-failure"
          role="alert"
          data-testid="reply-load-error"
        >
          <h2>Saved reply could not load</h2>
          <p className="failure-message">{loadError}</p>
        </section>
      ) : null}

      <section className="card reply-compose" aria-labelledby="reply-compose-title">
        <div className="reply-section-head">
          <div>
            <p className="eyebrow">Hiding personal details</p>
            <h2 id="reply-compose-title">Paste or import an email</h2>
          </div>
        </div>
        <form className="reply-form" onSubmit={(event) => void handleSubmit(event)}>
          <div
            className={`reply-dropzone${dragging ? " reply-dropzone-active" : ""}`}
            data-testid="reply-dropzone"
            data-dragging={dragging ? "true" : "false"}
            onDragOver={handleDragOver}
            onDragLeave={handleDragLeave}
            onDrop={handleDrop}
          >
            <label htmlFor="reply-incoming">Incoming email</label>
            <textarea
              id="reply-incoming"
              className="reply-textarea"
              value={text}
              onChange={(event) => setText(event.target.value)}
              placeholder="Paste the incoming email here, or drag and drop a .txt / .eml file."
              rows={10}
              dir="auto"
              disabled={submitting}
            />
            <p className="action-note">
              Drag and drop a <code>.txt</code> or <code>.eml</code> file here, or import one
              below. Nothing is shared with the AI until you choose Hide personal details and
              analyze.
            </p>
          </div>

          <div className="reply-import-row">
            <label htmlFor="reply-file">Import a .txt or .eml file</label>
            <input
              ref={fileInputRef}
              id="reply-file"
              type="file"
              accept=".txt,.eml,text/plain,message/rfc822"
              onChange={(event) => {
                const file = event.target.files?.[0];
                if (file) {
                  void handleFile(file);
                }
              }}
              disabled={submitting}
            />
            {fileName ? (
              <span className="reply-file-name" data-testid="reply-file-name">
                {fileName}
              </span>
            ) : null}
          </div>

          {fileError ? (
            <p className="reply-file-error" role="alert" data-testid="reply-file-error">
              {fileError}
            </p>
          ) : null}

          <div className="profile-actions">
            <button
              type="submit"
              className="primary-button"
              disabled={submitting}
              aria-busy={submitting}
            >
              {submitting ? (
                <>
                  <span className="spinner" aria-hidden="true" />
                  Hiding personal details and analyzing…
                </>
              ) : (
                "Hide personal details and analyze"
              )}
            </button>
          </div>
        </form>
      </section>

      {initializing ? (
        <div className="setup-loading" role="status" data-testid="reply-loading">
          <span className="spinner" aria-hidden="true" />
          <p>Loading your reply…</p>
        </div>
      ) : null}

      {submitting ? (
        <section className="card reply-progress" role="status" data-testid="reply-submitting">
          <div className="reply-progress-head">
            <span className="spinner" aria-hidden="true" />
            <p>Saving on this PC, hiding personal details, and analyzing…</p>
          </div>
        </section>
      ) : null}

      {emptyMessage ? (
        <section className="card reply-empty" role="status" data-testid="reply-empty">
          <p className="eyebrow">Missing email</p>
          <h2>Add the incoming email</h2>
          <p>{emptyMessage}</p>
        </section>
      ) : null}

      {requestError ? (
        <section
          className="card result-card result-failure"
          role="alert"
          data-testid="reply-request-error"
        >
          <h2>Could not analyze the incoming email</h2>
          <p className="failure-message">{requestError}</p>
        </section>
      ) : null}

      {failure ? (
        <FailureCard
          failure={failure}
          testId="reply-error"
          heading="Could not analyze the incoming email"
          onSwitched={() => setFailure(null)}
        />
      ) : null}

      {result && !submitting ? <ReplyResult result={result} /> : null}

      {!submitting ? (
        <ReplyDraftPanel
          intake={result}
          api={api}
          suggestionApi={suggestionApi}
          restoreApi={restoreApi}
          learningApi={learningApi}
        />
      ) : null}
    </div>
  );
}
