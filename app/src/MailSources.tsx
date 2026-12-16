import { useEffect, useState } from "react";

import AddSource from "./AddSource";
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
        <p className="eyebrow">Mail sources</p>
        <h1 id="sources-title">Mail sources</h1>
        <p className="sources-lede">
          One source is one mail account or export. Local-file Source Types
          convert exported Sent mail into plain <code>.eml</code> files in your
          Private Zone; an optional Network Source reads Sent mail read-only
          only when you add one. Source Credentials stay in Windows Credential
          Manager, every email records which source it came from, and original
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
              Loading mail sources…
            </p>
          ) : null}

          {loadError ? (
            <section
              className="card result-card result-failure"
              role="alert"
              data-testid="sources-load-error"
            >
              <h2>Mail sources could not load</h2>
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
                <h2>No mail sources yet</h2>
                <p>
                  Add a Source Type to convert your Sent mail into <code>.eml</code>{" "}
                  files in the Private Zone. Local exports stay offline; a
                  Network Source connects read-only only when you add one.
                </p>
              </div>
              <button
                type="button"
                className="primary-button"
                onClick={openAddFlow}
              >
                Add source
              </button>
            </section>
          ) : null}

          {view && view.sources.length > 0 ? (
            <>
              <div className="sources-toolbar">
                <p>
                  {view.sources.length} {view.sources.length === 1 ? "source" : "sources"} in
                  this Workspace. Metadata lives in <code>data/safe/sources.json</code>.
                </p>
                <button
                  type="button"
                  className="primary-button"
                  onClick={openAddFlow}
                >
                  Add source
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
                          {source.status === "imported" ? "Imported" : "Not imported"}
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
                            {forgetting ? "Forgetting…" : "Forget credentials"}
                          </button>
                        ) : null}
                      </div>
                    </div>
                    <dl className="source-facts">
                      <div>
                        <dt>Source id</dt>
                        <dd>
                          <code>{source.sourceId}</code>
                        </dd>
                      </div>
                      {isNetwork ? (
                        <div>
                          <dt>Credentials</dt>
                          <dd
                            className="source-credentials"
                            data-testid={`credentials-status-${source.sourceId}`}
                          >
                            <span
                              className={`badge ${
                                credentialsSaved ? "badge-imported" : "badge-muted"
                              }`}
                            >
                              {credentialsSaved
                                ? "Credentials saved"
                                : "Credentials not saved"}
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
                      {source.emlDirectory ? (
                        <div>
                          <dt>Converted mail</dt>
                          <dd>
                            <code>{source.emlDirectory}</code>
                          </dd>
                        </div>
                      ) : null}
                      {source.manifestPath ? (
                        <div>
                          <dt>Manifest</dt>
                          <dd>
                            <code>{source.manifestPath}</code>
                          </dd>
                        </div>
                      ) : null}
                    </dl>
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
