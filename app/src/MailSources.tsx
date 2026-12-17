import { useEffect, useState } from "react";

import AddSource from "./AddSource";
import DetailsDisclosure from "./DetailsDisclosure";
import SourceErrorAlert from "./SourceErrorAlert";
import type { SourceFlowError } from "./SourceErrorAlert";
import { tauriSourceApi } from "./sourceApi";
import type { SourceApi } from "./sourceApi";
import { tauriSourcePicker } from "./sourcePicker";
import type { SourcePicker } from "./sourcePicker";
import { sourceTypeFlow } from "./sourceTypeFlows";
import type { SourceView, SourcesView } from "./types";
import "./sources.css";

function errorMessage(error: unknown): string {
  if (typeof error === "string") {
    return error;
  }
  if (error instanceof Error) {
    return error.message;
  }
  return String(error);
}

export interface MailSourcesProps {
  api?: SourceApi;
  picker?: SourcePicker;
}

export default function MailSources({
  api = tauriSourceApi,
  picker = tauriSourcePicker,
}: MailSourcesProps) {
  const [view, setView] = useState<SourcesView | null>(null);
  const [loading, setLoading] = useState(true);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [adding, setAdding] = useState(false);
  const [reimportSource, setReimportSource] = useState<SourceView | null>(null);
  const [forgettingId, setForgettingId] = useState<string | null>(null);
  const [actionError, setActionError] = useState<{
    sourceId: string;
    error: SourceFlowError;
  } | null>(null);

  function openAddFlow() {
    setReimportSource(null);
    setActionError(null);
    setAdding(true);
  }

  function openReimportFlow(source: SourceView) {
    setReimportSource(source);
    setActionError(null);
    setAdding(true);
  }

  function closeFlow() {
    setAdding(false);
    setReimportSource(null);
  }

  async function handleForgetCredentials(source: SourceView) {
    if (forgettingId !== null) {
      return;
    }
    setForgettingId(source.sourceId);
    setActionError(null);
    try {
      const outcome = await api.forgetSourceCredentials(source.sourceId);
      if (outcome.kind === "forgotten") {
        setView(outcome.view);
      } else {
        setActionError({
          sourceId: source.sourceId,
          error: {
            code: outcome.code,
            title: outcome.title,
            message: outcome.message,
            hint: outcome.hint,
          },
        });
      }
    } catch (error: unknown) {
      setActionError({
        sourceId: source.sourceId,
        error: { code: "form", message: errorMessage(error) },
      });
    } finally {
      setForgettingId(null);
    }
  }

  useEffect(() => {
    let active = true;
    setLoading(true);
    setLoadError(null);
    api
      .getSources()
      .then((loaded) => {
        if (active) {
          setView(loaded);
        }
      })
      .catch((error: unknown) => {
        if (active) {
          setLoadError(errorMessage(error));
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

  return (
    <section
      className="sources-panel"
      aria-labelledby="sources-title"
      data-testid="mail-sources"
    >
      <header className="sources-head">
        <p className="eyebrow">Set up</p>
        <h1 id="sources-title">Your mail</h1>
        <p className="sources-lede">
          Add the sent mail you want the App to learn from. One mail import is
          one mail account or export. File exports stay on this PC; a connected
          mailbox (read-only) is only read when you add one. Your mailbox
          password or Microsoft sign-in stays in Windows Credential Manager,
          every email records which mail import it came from, and original
          exports are never modified.
        </p>
      </header>

      {adding ? (
        <AddSource
          key={reimportSource?.sourceId ?? "add"}
          api={api}
          picker={picker}
          providers={view?.providers ?? []}
          reimportSource={reimportSource}
          onViewChange={(next) => setView(next)}
          onClose={closeFlow}
        />
      ) : (
        <>
          {loading ? (
            <p className="sources-loading" role="status" data-testid="sources-loading">
              Loading your mail…
            </p>
          ) : null}

          {loadError ? (
            <section
              className="card result-card result-failure"
              role="alert"
              data-testid="sources-load-error"
            >
              <h2>Your mail could not load</h2>
              <p className="failure-message">{loadError}</p>
            </section>
          ) : null}

          {view?.problem ? (
            <div className="sources-problem" role="status" data-testid="sources-problem">
              {view.problem}
            </div>
          ) : null}

          {!loading && view && !view.problem && view.sources.length === 0 ? (
            <section className="card sources-empty" data-testid="sources-empty">
              <div className="sources-empty-copy">
                <h2>No mail imports yet</h2>
                <p>
                  Add mail to bring in your sent email. File exports stay on this
                  PC; a connected mailbox (read-only) only connects when you add
                  one.
                </p>
              </div>
              <button
                type="button"
                className="primary-button"
                onClick={openAddFlow}
              >
                Add mail
              </button>
            </section>
          ) : null}

          {view && view.sources.length > 0 ? (
            <>
              <div className="sources-toolbar">
                <div className="sources-toolbar-copy">
                  <p>
                    {view.sources.length}{" "}
                    {view.sources.length === 1 ? "mail import" : "mail imports"} in this folder.
                  </p>
                  <DetailsDisclosure summary="Technical details" testId="sources-technical-details">
                    <p>
                      Mail import list file: <code>data/safe/sources.json</code>
                    </p>
                  </DetailsDisclosure>
                </div>
                <button
                  type="button"
                  className="primary-button"
                  onClick={openAddFlow}
                >
                  Add mail
                </button>
              </div>
              <ul className="source-list" data-testid="source-list">
                {view.sources.map((source) => {
                  const canReimport = sourceTypeFlow(source.type) !== undefined;
                  const isNetwork =
                    view.providers.find((provider) => provider.id === source.type)
                      ?.network === true;
                  const credentialsSaved = source.credentialsSaved === true;
                  const forgetting = forgettingId === source.sourceId;
                  const isGraph = source.type === "microsoft_graph";
                  const credentialLabel = isGraph ? "Microsoft sign-in" : "Mailbox password";
                  const forgetLabel = isGraph
                    ? "Forget Microsoft sign-in"
                    : "Forget mailbox password";
                  return (
                  <li
                    key={source.sourceId}
                    className="card source-card"
                    data-testid={`source-${source.sourceId}`}
                  >
                    <div className="source-card-top">
                      <div>
                        <h2>{source.label}</h2>
                        <p className="source-type">{source.typeLabel}</p>
                      </div>
                      <div className="source-card-actions">
                        <span
                          className={`badge ${
                            source.status === "imported" ? "badge-imported" : "badge-registered"
                          }`}
                        >
                          {source.status === "imported" ? "Imported" : "Not imported yet"}
                        </span>
                        {canReimport ? (
                          <button
                            type="button"
                            className="secondary-button"
                            data-testid={`import-again-${source.sourceId}`}
                            onClick={() => openReimportFlow(source)}
                            disabled={forgettingId !== null}
                          >
                            Import again
                          </button>
                        ) : null}
                        {isNetwork && credentialsSaved ? (
                          <button
                            type="button"
                            className="secondary-button"
                            data-testid={`forget-credentials-${source.sourceId}`}
                            onClick={() => void handleForgetCredentials(source)}
                            disabled={forgettingId !== null}
                            aria-busy={forgetting}
                          >
                            {forgetting ? "Forgetting…" : forgetLabel}
                          </button>
                        ) : null}
                      </div>
                    </div>
                    <dl className="source-facts">
                      {isNetwork ? (
                        <div>
                          <dt>{credentialLabel}</dt>
                          <dd
                            className="source-credentials"
                            data-testid={`credentials-status-${source.sourceId}`}
                          >
                            <span
                              className={`badge ${
                                credentialsSaved ? "badge-imported" : "badge-muted"
                              }`}
                            >
                              {credentialsSaved ? "Saved" : "Not saved"}
                            </span>
                          </dd>
                        </div>
                      ) : null}
                      <div>
                        <dt>Added</dt>
                        <dd>{source.createdAt}</dd>
                      </div>
                      {source.importCounts ? (
                        <div>
                          <dt>Last import</dt>
                          <dd>
                            {source.importCounts.imported} imported ·{" "}
                            {source.importCounts.skipped} skipped ·{" "}
                            {source.importCounts.dropped} dropped
                          </dd>
                        </div>
                      ) : null}
                    </dl>
                    <DetailsDisclosure
                      summary="Show details"
                      testId={`source-details-${source.sourceId}`}
                    >
                      <dl className="source-facts">
                        <div>
                          <dt>Mail import ID</dt>
                          <dd>
                            <code>{source.sourceId}</code>
                          </dd>
                        </div>
                        {source.emlDirectory ? (
                          <div>
                            <dt>Imported mail folder</dt>
                            <dd>
                              <code>{source.emlDirectory}</code>
                            </dd>
                          </div>
                        ) : null}
                        {source.manifestPath ? (
                          <div>
                            <dt>Import log file</dt>
                            <dd>
                              <code>{source.manifestPath}</code>
                            </dd>
                          </div>
                        ) : null}
                      </dl>
                    </DetailsDisclosure>
                    {actionError?.sourceId === source.sourceId ? (
                      <SourceErrorAlert error={actionError.error} />
                    ) : null}
                  </li>
                  );
                })}
              </ul>
            </>
          ) : null}
        </>
      )}
    </section>
  );
}
