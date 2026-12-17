import { useEffect, useState } from "react";

import { tauriPromptApi } from "./promptApi";
import type { PromptApi } from "./promptApi";
import type { PromptKey, PromptOutcome, PromptWorkspaceView } from "./types";
import "./prompts.css";

function errorMessage(error: unknown): string {
  if (typeof error === "string") {
    return error;
  }
  if (error instanceof Error) {
    return error.message;
  }
  return String(error);
}

export interface PromptEditorProps {
  api?: PromptApi;
}

export default function PromptEditor({ api = tauriPromptApi }: PromptEditorProps) {
  const [view, setView] = useState<PromptWorkspaceView | null>(null);
  const [drafts, setDrafts] = useState<Record<string, string>>({});
  const [loading, setLoading] = useState(true);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState<{ key: PromptKey; action: "save" | "reset" } | null>(null);

  function adoptView(next: PromptWorkspaceView, onlyKey?: PromptKey) {
    setView(next);
    setDrafts((current) => {
      const updatedDrafts: Record<string, string> = {};
      for (const prompt of next.prompts) {
        updatedDrafts[prompt.key] =
          onlyKey === undefined || prompt.key === onlyKey
            ? prompt.resolvedTemplate
            : (current[prompt.key] ?? prompt.resolvedTemplate);
      }
      return updatedDrafts;
    });
  }

  useEffect(() => {
    let active = true;
    setLoading(true);
    setLoadError(null);
    api
      .getWorkspace()
      .then((outcome) => {
        if (!active) {
          return;
        }
        if (outcome.kind === "updated") {
          adoptView(outcome.view);
          setError(null);
        } else {
          setLoadError(outcome.message);
        }
      })
      .catch((loadFailure: unknown) => {
        if (active) {
          setLoadError(errorMessage(loadFailure));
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
    // The injected api object is stable for a mounted editor.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [api]);

  function applyOutcome(outcome: PromptOutcome, key: PromptKey) {
    if (outcome.kind === "updated") {
      adoptView(outcome.view, key);
      setError(null);
      return;
    }
    setError(outcome.message);
  }

  async function handleSave(key: PromptKey) {
    if (busy) {
      return;
    }
    const template = drafts[key] ?? "";
    setBusy({ key, action: "save" });
    setError(null);
    try {
      const outcome = await api.saveOverride(key, template);
      applyOutcome(outcome, key);
    } catch (saveFailure: unknown) {
      setError(errorMessage(saveFailure));
    } finally {
      setBusy(null);
    }
  }

  async function handleReset(key: PromptKey) {
    if (busy) {
      return;
    }
    setBusy({ key, action: "reset" });
    setError(null);
    try {
      const outcome = await api.resetOverride(key);
      applyOutcome(outcome, key);
    } catch (resetFailure: unknown) {
      setError(errorMessage(resetFailure));
    } finally {
      setBusy(null);
    }
  }

  return (
    <section
      className="prompt-editor"
      aria-labelledby="prompt-editor-title"
      data-testid="prompt-editor"
    >
      <header className="page-header prompt-editor-head">
        <p className="eyebrow">Advanced</p>
        <h1 id="prompt-editor-title">AI instructions</h1>
        <p className="page-lede prompt-editor-lede">
          These templates tell the AI how to help at each step. App defaults are built into Email
          Style Agent. Save an override to customize a template for this folder; Reset returns to
          the App default. The same resolved sources generate <code>AGENTS.md</code>,{" "}
          <code>opencode.json</code>, and <code>.opencode/commands/</code>.
        </p>
      </header>

      {loading ? (
        <p className="prompt-loading" role="status" data-testid="prompt-editor-loading">
          Loading AI instructions…
        </p>
      ) : null}

      {loadError ? (
        <section
          className="card result-card result-failure"
          role="alert"
          data-testid="prompt-load-error"
        >
          <div className="result-heading">
            <span className="status-mark status-mark-failure" aria-hidden="true" />
            <div>
              <p className="eyebrow">AI instructions unavailable</p>
              <h3>Could not load AI instructions</h3>
            </div>
          </div>
          <p className="failure-message">{loadError}</p>
        </section>
      ) : null}

      {view ? (
        <>
          {view.problem ? (
            <p className="prompt-problem" role="status" data-testid="prompt-problem">
              {view.problem}
            </p>
          ) : null}
          {error ? (
            <p className="prompt-error" role="alert" data-testid="prompt-error">
              {error}
            </p>
          ) : null}

          <div className="prompt-cards">
            {view.prompts.map((prompt) => {
              const isOverride = prompt.provenance === "workspace_override";
              const value = drafts[prompt.key] ?? prompt.resolvedTemplate;
              const isBusy = busy?.key === prompt.key;
              return (
                <article
                  key={prompt.key}
                  className="card prompt-card"
                  data-testid={`prompt-card-${prompt.key}`}
                >
                  <div className="prompt-card-head">
                    <div>
                      <p className="eyebrow">{prompt.flow} flow</p>
                      <h3>{prompt.title}</h3>
                    </div>
                    <span
                      className={`badge ${
                        isOverride ? "badge-override" : "badge-default"
                      } prompt-provenance-badge`}
                      data-testid={`prompt-provenance-${prompt.key}`}
                    >
                      {isOverride ? "Workspace override" : "App default"}
                    </span>
                  </div>
                  <p className="prompt-description">{prompt.description}</p>
                  <p className="prompt-source" data-testid={`prompt-source-${prompt.key}`}>
                    Provenance:{" "}
                    {isOverride
                      ? `Workspace override (${view.overridesPath})`
                      : prompt.defaultSource}
                  </p>
                  {prompt.variables.length > 0 ? (
                    <p className="prompt-variables">
                      <span className="prompt-variables-label">Variables</span>
                      {prompt.variables.map((variable) => (
                        <code key={variable}>{`{{${variable}}}`}</code>
                      ))}
                    </p>
                  ) : null}

                  <div className="prompt-field">
                    <label htmlFor={`prompt-template-${prompt.key}`}>
                      Template for {prompt.title}
                    </label>
                    <textarea
                      id={`prompt-template-${prompt.key}`}
                      className="prompt-textarea"
                      dir="auto"
                      spellCheck={false}
                      rows={12}
                      value={value}
                      onChange={(event) => {
                        const nextValue = event.target.value;
                        setDrafts((current) => ({
                          ...current,
                          [prompt.key]: nextValue,
                        }));
                      }}
                      disabled={isBusy}
                    />
                  </div>

                  <div className="prompt-actions">
                    <button
                      type="button"
                      className="primary-button"
                      aria-label={`Save ${prompt.title} override`}
                      onClick={() => void handleSave(prompt.key)}
                      disabled={isBusy || value.trim().length === 0}
                      aria-busy={isBusy && busy?.action === "save"}
                    >
                      {isBusy && busy?.action === "save" ? "Saving…" : "Save override"}
                    </button>
                    <button
                      type="button"
                      className="secondary-button"
                      aria-label={`Reset ${prompt.title} to App default`}
                      onClick={() => void handleReset(prompt.key)}
                      disabled={isBusy || !isOverride}
                      aria-busy={isBusy && busy?.action === "reset"}
                    >
                      {isBusy && busy?.action === "reset" ? "Resetting…" : "Reset to App default"}
                    </button>
                  </div>
                </article>
              );
            })}
          </div>

          <section
            className="card prompt-artifacts"
            aria-labelledby="prompt-artifacts-title"
            data-testid="prompt-artifacts"
          >
            <div className="prompt-artifacts-head">
              <div>
                <p className="eyebrow">Your folder files</p>
                <h3 id="prompt-artifacts-title">Compatibility files</h3>
              </div>
            </div>
            <p className="prompt-artifacts-lede">
              Generated from the same prompt sources whenever prompts change or your folder opens.
              The TUI entry is a compatibility escape hatch, not a supported parity path; the App
              is the supported path.
            </p>
            {view.artifacts.conflicts.length > 0 ? (
              <div className="prompt-conflicts" role="alert" data-testid="prompt-conflicts">
                <p className="field-label">Files left untouched</p>
                <ul>
                  {view.artifacts.conflicts.map((conflict) => (
                    <li key={conflict}>{conflict}</li>
                  ))}
                </ul>
              </div>
            ) : null}
            <ul className="prompt-artifact-list">
              {view.artifacts.files.map((file) => (
                <li key={file.path} data-testid={`prompt-artifact-${file.path}`}>
                  <code>{file.path}</code>
                  <span
                    className={`prompt-artifact-status prompt-artifact-status-${file.status}`}
                  >
                    {file.status}
                  </span>
                </li>
              ))}
            </ul>
          </section>
        </>
      ) : null}
    </section>
  );
}
