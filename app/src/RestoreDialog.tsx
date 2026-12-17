import { useEffect, useMemo, useState } from "react";

import { tauriRestoreApi } from "./restoreApi";
import type { RestoreApi } from "./restoreApi";
import type {
  RestoreFailure,
  RestoreOptionView,
  RestorePlaceholderView,
  RestorePreviewView,
  RestoreSelectionView,
  RestoreSnapshot,
} from "./types";
import "./restore.css";

function errorMessage(error: unknown): string {
  if (typeof error === "string") {
    return error;
  }
  if (error instanceof Error) {
    return error.message;
  }
  return String(error);
}

function failureFromOutcome(outcome: RestoreFailure): RestoreFailure {
  return {
    code: outcome.code,
    title: outcome.title,
    message: outcome.message,
    hint: outcome.hint,
  };
}

function FailurePanel({
  failure,
  testId,
  onRetry,
}: {
  failure: RestoreFailure;
  testId: string;
  onRetry?: () => void;
}) {
  return (
    <section
      className="card result-card result-failure restore-failure"
      role="alert"
      data-testid={testId}
      data-error-code={failure.code}
    >
      <div className="result-heading">
        <span className="status-mark status-mark-failure" aria-hidden="true" />
        <div>
          <p className="eyebrow">Could not show real details</p>
          <h2>{failure.title}</h2>
        </div>
      </div>
      <p className="failure-message">{failure.message}</p>
      <div className="hint-box" data-testid={`${testId}-hint`}>
        <p className="field-label">What to do next</p>
        <p>{failure.hint}</p>
      </div>
      {onRetry ? (
        <div className="profile-actions">
          <button type="button" className="secondary-button" onClick={onRetry}>
            Try again
          </button>
        </div>
      ) : null}
    </section>
  );
}

function PlaceholderCard({
  option,
  item,
  index,
  selectedValue,
  onSelect,
  disabled,
}: {
  option: RestoreOptionView;
  item: RestorePlaceholderView;
  index: number;
  selectedValue: string | undefined;
  onSelect: (placeholder: string, value: string) => void;
  disabled: boolean;
}) {
  const groupName = `restore-${option.index}-${index}`;
  return (
    <li
      className={`restore-placeholder${item.manualFill ? " restore-placeholder-manual" : ""}`}
      data-testid={`restore-placeholder-${index}`}
      data-placeholder={item.placeholder}
      data-manual-fill={item.manualFill ? "true" : "false"}
    >
      <div className="restore-placeholder-head">
        <code className="restore-token">{item.placeholder}</code>
        <span className="restore-kind">{item.kind || "value"}</span>
        {item.manualFill ? (
          <span className="restore-badge restore-badge-manual" data-testid={`restore-manual-fill-${index}`}>
            Manual fill
          </span>
        ) : (
          <span className="restore-badge" data-testid={`restore-candidate-count-${index}`}>
            {item.candidates.length} real detail{item.candidates.length === 1 ? "" : "s"}
          </span>
        )}
      </div>

      {item.manualFill ? (
        <p className="restore-muted" data-testid={`restore-manual-hint-${index}`}>
          No real detail was used for this hidden detail with this relationship before. Leave it as
          a hidden detail, copy the text, and fill it in yourself.
        </p>
      ) : (
        <div className="restore-candidates" role="radiogroup" aria-label={`Real details for ${item.placeholder}`}>
          {item.candidates.map((candidate, candidateIndex) => {
            const inputId = `${groupName}-candidate-${candidateIndex}`;
            const checked = selectedValue === candidate.value;
            return (
              <label key={`${candidate.value}-${candidateIndex}`} className="restore-candidate" htmlFor={inputId}>
                <input
                  id={inputId}
                  type="radio"
                  name={groupName}
                  value={candidate.value}
                  checked={checked}
                  disabled={disabled}
                  data-testid={`restore-candidate-${index}-${candidateIndex}`}
                  data-source={candidate.source}
                  onChange={() => onSelect(item.placeholder, candidate.value)}
                />
                <span className="restore-candidate-copy">
                  <span className="restore-candidate-value" dir="auto">
                    {candidate.value}
                  </span>
                  <span className="restore-candidate-provenance" data-testid={`restore-provenance-${index}-${candidateIndex}`}>
                    {candidate.provenance}
                  </span>
                </span>
              </label>
            );
          })}
          <label className="restore-candidate restore-candidate-keep" htmlFor={`${groupName}-keep`}>
            <input
              id={`${groupName}-keep`}
              type="radio"
              name={groupName}
              value=""
              checked={!selectedValue}
              disabled={disabled}
              data-testid={`restore-keep-${index}`}
              onChange={() => onSelect(item.placeholder, "")}
            />
            <span className="restore-candidate-copy">
              <span className="restore-candidate-value">
                Keep {item.placeholder} as a hidden detail
              </span>
              <span className="restore-candidate-provenance">
                Leave the hidden detail in the preview and fill it in later.
              </span>
            </span>
          </label>
        </div>
      )}
    </li>
  );
}

export interface RestoreDialogProps {
  draftId: string;
  initialOptionIndex?: number;
  api?: RestoreApi;
  onClose: () => void;
}

export default function RestoreDialog({
  draftId,
  initialOptionIndex = 1,
  api = tauriRestoreApi,
  onClose,
}: RestoreDialogProps) {
  const [snapshot, setSnapshot] = useState<RestoreSnapshot | null>(null);
  const [loading, setLoading] = useState(true);
  const [loadFailure, setLoadFailure] = useState<RestoreFailure | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [reloadToken, setReloadToken] = useState(0);
  const [optionIndex, setOptionIndex] = useState<number>(initialOptionIndex);
  const [selections, setSelections] = useState<Record<string, string>>({});
  const [preview, setPreview] = useState<RestorePreviewView | null>(null);
  const [previewLoading, setPreviewLoading] = useState(false);
  const [previewFailure, setPreviewFailure] = useState<RestoreFailure | null>(null);
  const [previewRequestError, setPreviewRequestError] = useState<string | null>(null);
  const [busyAction, setBusyAction] = useState<"copy" | "save" | null>(null);
  const [copyStatus, setCopyStatus] = useState<string | null>(null);
  const [saveStatus, setSaveStatus] = useState<string | null>(null);
  const [actionFailure, setActionFailure] = useState<RestoreFailure | null>(null);
  const [actionRequestError, setActionRequestError] = useState<string | null>(null);

  useEffect(() => {
    function handleKeyDown(event: KeyboardEvent) {
      if (event.key === "Escape") {
        onClose();
      }
    }
    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, [onClose]);

  useEffect(() => {
    let active = true;
    setLoading(true);
    setLoadFailure(null);
    setLoadError(null);
    setPreview(null);
    setPreviewFailure(null);
    setPreviewRequestError(null);
    api
      .getSnapshot(draftId)
      .then((outcome) => {
        if (!active) {
          return;
        }
        if (outcome.status === "snapshot") {
          setSnapshot(outcome.snapshot);
          setOptionIndex((current) => {
            const options = outcome.snapshot.options;
            if (options.some((item) => item.index === current)) {
              return current;
            }
            if (options.some((item) => item.index === initialOptionIndex)) {
              return initialOptionIndex;
            }
            return options[0]?.index ?? current;
          });
          setSelections({});
        } else {
          setSnapshot(null);
          setLoadFailure(failureFromOutcome(outcome));
        }
        setLoading(false);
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
  }, [api, draftId, initialOptionIndex, reloadToken]);

  const option = useMemo(
    () => snapshot?.options.find((item) => item.index === optionIndex) ?? null,
    [snapshot, optionIndex],
  );

  const selectionList = useMemo<RestoreSelectionView[]>(() => {
    if (!option) {
      return [];
    }
    const list: RestoreSelectionView[] = [];
    for (const item of option.placeholders) {
      const value = selections[item.placeholder];
      if (value) {
        list.push({ placeholder: item.placeholder, value });
      }
    }
    return list;
  }, [option, selections]);

  useEffect(() => {
    if (!snapshot || !option) {
      return;
    }
    let active = true;
    setPreviewLoading(true);
    setPreviewFailure(null);
    setPreviewRequestError(null);
    api
      .preview(draftId, option.index, selectionList)
      .then((outcome) => {
        if (!active) {
          return;
        }
        if (outcome.status === "previewed") {
          setPreview(outcome.preview);
        } else {
          setPreview(null);
          setPreviewFailure(failureFromOutcome(outcome));
        }
        setPreviewLoading(false);
      })
      .catch((error: unknown) => {
        if (!active) {
          return;
        }
        setPreview(null);
        setPreviewRequestError(errorMessage(error));
        setPreviewLoading(false);
      });
    return () => {
      active = false;
    };
  }, [api, draftId, snapshot, option, selectionList]);

  function handleOptionChange(nextIndex: number) {
    if (nextIndex === optionIndex) {
      return;
    }
    setOptionIndex(nextIndex);
    setSelections({});
    setPreview(null);
    setPreviewFailure(null);
    setPreviewRequestError(null);
    setCopyStatus(null);
    setSaveStatus(null);
    setActionFailure(null);
    setActionRequestError(null);
  }

  function handleSelect(placeholder: string, value: string) {
    setSelections((current) => {
      const next = { ...current };
      if (!value) {
        delete next[placeholder];
      } else {
        next[placeholder] = value;
      }
      return next;
    });
    setCopyStatus(null);
    setSaveStatus(null);
    setActionFailure(null);
    setActionRequestError(null);
  }

  async function handleCopy() {
    if (!option) {
      return;
    }
    setBusyAction("copy");
    setCopyStatus(null);
    setSaveStatus(null);
    setActionFailure(null);
    setActionRequestError(null);
    try {
      const outcome = await api.copy(draftId, option.index, selectionList);
      if (outcome.status === "copied") {
        setPreview(outcome.preview);
        setCopyStatus(`Copied text with real details to the ${outcome.clipboard}.`);
      } else {
        setActionFailure(failureFromOutcome(outcome));
      }
    } catch (error: unknown) {
      setActionRequestError(errorMessage(error));
    } finally {
      setBusyAction(null);
    }
  }

  async function handleSave() {
    if (!option) {
      return;
    }
    setBusyAction("save");
    setCopyStatus(null);
    setSaveStatus(null);
    setActionFailure(null);
    setActionRequestError(null);
    try {
      const outcome = await api.save(draftId, option.index, selectionList);
      if (outcome.status === "saved") {
        setPreview(outcome.preview);
        setSaveStatus("Saved a copy on this PC.");
      } else {
        setActionFailure(failureFromOutcome(outcome));
      }
    } catch (error: unknown) {
      setActionRequestError(errorMessage(error));
    } finally {
      setBusyAction(null);
    }
  }

  return (
    <div className="restore-overlay" data-testid="restore-overlay">
      <section
        className="card restore-dialog"
        role="dialog"
        aria-modal="true"
        aria-labelledby="restore-title"
        data-testid="restore-dialog"
      >
        <header className="restore-header">
          <div>
            <p className="eyebrow">Stays on this PC</p>
            <h2 id="restore-title">Show real details</h2>
            <p className="restore-muted">
              Real details are shown only in this window, on this PC. Nothing here is sent to the
              AI or added to the Draft.
            </p>
          </div>
          <button
            type="button"
            className="secondary-button restore-close"
            data-testid="restore-close"
            onClick={onClose}
          >
            Close
          </button>
        </header>

        {loading ? (
          <div className="setup-loading" role="status" data-testid="restore-loading">
            <span className="spinner" aria-hidden="true" />
            <p>Loading real details for this Draft…</p>
          </div>
        ) : null}

        {loadError ? (
          <section
            className="card result-card result-failure"
            role="alert"
            data-testid="restore-load-error"
          >
            <h2>Real details could not load</h2>
            <p className="failure-message">{loadError}</p>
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
        ) : null}

        {loadFailure ? (
          <FailurePanel
            failure={loadFailure}
            testId="restore-load-failure"
            onRetry={() => setReloadToken((value) => value + 1)}
          />
        ) : null}

        {snapshot && !loading && !loadFailure && !loadError ? (
          <>
            <div className="restore-summary" data-testid="restore-summary">
              <span>
                Draft <code>{snapshot.draftId}</code>
              </span>
              <span data-testid="restore-recipient">
                Relationship <code>{snapshot.recipientLabel}</code>
                {snapshot.recipientCategory &&
                snapshot.recipientCategory !== snapshot.recipientLabel
                  ? ` (${snapshot.recipientCategory})`
                  : ""}
              </span>
              <span className="restore-badge restore-badge-private">Stays on this PC</span>
            </div>

            {snapshot.problem ? (
              <p className="draft-unresolved" role="status" data-testid="restore-problem">
                {snapshot.problem}
              </p>
            ) : null}

            {snapshot.notes.length > 0 ? (
              <ul className="restore-notes" data-testid="restore-notes">
                {snapshot.notes.map((note, index) => (
                  <li key={`restore-note-${index}`}>{note}</li>
                ))}
              </ul>
            ) : null}

            {snapshot.options.length === 0 ? (
              <p className="restore-muted" data-testid="restore-empty">
                This Draft has no Options to show real details for.
              </p>
            ) : (
              <>
                <div className="restore-tabs" role="tablist" aria-label="Draft Options">
                  {snapshot.options.map((item) => (
                    <button
                      key={item.index}
                      type="button"
                      role="tab"
                      aria-selected={item.index === optionIndex}
                      className={`restore-tab${item.index === optionIndex ? " restore-tab-active" : ""}`}
                      data-testid={`restore-option-tab-${item.index}`}
                      onClick={() => handleOptionChange(item.index)}
                      disabled={busyAction !== null}
                    >
                      <span>Option {item.index}</span>
                      <span className="restore-tab-label" dir="auto">
                        {item.variationLabel}
                      </span>
                    </button>
                  ))}
                </div>

                {option ? (
                  <div className="restore-body" data-testid="restore-body">
                    <section className="restore-section" aria-labelledby="restore-placeholders-title">
                      <div className="restore-section-head">
                        <div>
                          <p className="eyebrow">Option {option.index}</p>
                          <h3 id="restore-placeholders-title">Hidden details in this Option</h3>
                        </div>
                        <span className="restore-muted">
                          Only real details used before with this relationship
                        </span>
                      </div>
                      {option.placeholders.length === 0 ? (
                        <p className="restore-muted" data-testid="restore-no-placeholders">
                          This Option has no hidden details, so it is ready to copy as-is.
                        </p>
                      ) : (
                        <ul className="restore-placeholder-list" data-testid="restore-placeholders">
                          {option.placeholders.map((item, index) => (
                            <PlaceholderCard
                              key={item.placeholder}
                              option={option}
                              item={item}
                              index={index}
                              selectedValue={selections[item.placeholder]}
                              onSelect={handleSelect}
                              disabled={busyAction !== null}
                            />
                          ))}
                        </ul>
                      )}
                    </section>

                    <section
                      className="restore-section restore-preview-section"
                      aria-labelledby="restore-preview-title"
                    >
                      <div className="restore-section-head">
                        <div>
                          <p className="eyebrow">Stays on this PC</p>
                          <h3 id="restore-preview-title">Preview with real details</h3>
                        </div>
                        {previewLoading ? (
                          <span className="restore-preview-loading" role="status" data-testid="restore-preview-loading">
                            Updating preview…
                          </span>
                        ) : null}
                      </div>
                      <p className="restore-muted">
                        Real details are shown here only. They never appear in the main Draft view,
                        are not saved with your Draft, and are not sent to the AI.
                      </p>

                      {previewFailure ? (
                        <FailurePanel failure={previewFailure} testId="restore-preview-failure" />
                      ) : null}
                      {previewRequestError ? (
                        <p className="draft-invalid" role="alert" data-testid="restore-preview-error">
                          {previewRequestError}
                        </p>
                      ) : null}

                      {preview && !previewFailure && !previewRequestError ? (
                        <div className="restore-preview" data-testid="restore-preview">
                          <div className="draft-field-block">
                            <span className="draft-field-label">Subject</span>
                            <p
                              className="restore-preview-subject"
                              dir="auto"
                              data-testid="restore-preview-subject"
                            >
                              {preview.subject || "—"}
                            </p>
                          </div>
                          <div className="draft-field-block">
                            <span className="draft-field-label">Body</span>
                            <pre
                              className="restore-preview-body"
                              dir="auto"
                              data-testid="restore-preview-body"
                            >
                              {preview.body}
                            </pre>
                          </div>
                          {preview.remainingPlaceholders.length > 0 ? (
                            <p
                              className="draft-unresolved"
                              role="status"
                              data-testid="restore-remaining"
                            >
                              Still contains hidden details:{" "}
                              {preview.remainingPlaceholders.join(", ")}.
                            </p>
                          ) : (
                            <p className="restore-ready" role="status" data-testid="restore-all-restored">
                              All hidden details in this Option are replaced with real details.
                            </p>
                          )}
                          {preview.manualFill.length > 0 ? (
                            <p
                              className="restore-manual-note"
                              role="status"
                              data-testid="restore-preview-manual"
                            >
                              Fill in yourself: {preview.manualFill.join(", ")}. You can still copy
                              or save the text with these hidden details left in.
                            </p>
                          ) : null}
                        </div>
                      ) : null}

                      {!preview && !previewFailure && !previewRequestError && !previewLoading ? (
                        <p className="restore-muted" data-testid="restore-preview-empty">
                          No preview is available for this Option.
                        </p>
                      ) : null}
                    </section>

                    <section className="restore-section restore-actions" aria-labelledby="restore-actions-title">
                      <h3 id="restore-actions-title">Copy and save</h3>
                      <p className="restore-muted">
                        Copy puts the subject, a blank line, and the body on the Windows clipboard.
                        Save keeps a copy on this PC only.
                      </p>
                      <div className="profile-actions">
                        <button
                          type="button"
                          className="primary-button"
                          data-testid="restore-copy"
                          onClick={() => void handleCopy()}
                          disabled={busyAction !== null || previewLoading || !preview}
                          aria-busy={busyAction === "copy"}
                        >
                          {busyAction === "copy" ? "Copying…" : "Copy text with real details"}
                        </button>
                        <button
                          type="button"
                          className="secondary-button"
                          data-testid="restore-save"
                          onClick={() => void handleSave()}
                          disabled={busyAction !== null || previewLoading || !preview}
                          aria-busy={busyAction === "save"}
                        >
                          {busyAction === "save" ? "Saving…" : "Save on this PC"}
                        </button>
                      </div>

                      {copyStatus ? (
                        <p className="restore-success" role="status" data-testid="restore-copy-status">
                          {copyStatus}
                        </p>
                      ) : null}
                      {saveStatus ? (
                        <p className="restore-success" role="status" data-testid="restore-save-status">
                          {saveStatus}
                        </p>
                      ) : null}
                      {actionFailure ? (
                        <FailurePanel failure={actionFailure} testId="restore-action-failure" />
                      ) : null}
                      {actionRequestError ? (
                        <p className="draft-invalid" role="alert" data-testid="restore-action-error">
                          Could not show real details: {actionRequestError}
                        </p>
                      ) : null}
                    </section>
                  </div>
                ) : null}
              </>
            )}
          </>
        ) : null}
      </section>
    </div>
  );
}
