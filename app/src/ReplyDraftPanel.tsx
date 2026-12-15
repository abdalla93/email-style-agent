import { useEffect, useState } from "react";

import LearningPanel from "./LearningPanel";
import ProviderSwitchButton from "./ProviderSwitchButton";
import { tauriLearningApi } from "./learningApi";
import type { LearningApi } from "./learningApi";
import ReplyDraftView from "./ReplyDraftView";
import ReplyQuestionSuggestions from "./ReplyQuestionSuggestions";
import RestoreDialog from "./RestoreDialog";
import type { ReplyApi } from "./replyApi";
import { tauriRestoreApi } from "./restoreApi";
import type { RestoreApi } from "./restoreApi";
import { tauriSuggestionApi } from "./suggestionApi";
import type { SuggestionApi } from "./suggestionApi";
import type {
  AcceptedSuggestion,
  DraftSnapshot,
  DraftView,
  ReplyDraftFailure,
  ReplyDraftInfoView,
  ReplyDraftOutcome,
  ReplyIntakeResult,
} from "./types";
import "./replyDraft.css";

function errorMessage(error: unknown): string {
  if (typeof error === "string") {
    return error;
  }
  if (error instanceof Error) {
    return error.message;
  }
  return String(error);
}

function formatTimestamp(value: string): string {
  if (!value) {
    return "—";
  }
  return value.replace("T", " ").replace("Z", " UTC");
}

function replyDraftsFrom(snapshot: DraftSnapshot): DraftView[] {
  return snapshot.drafts.filter((draft) => draft.mode === "reply");
}

function draftReplyInfo(draft: DraftView): ReplyDraftInfoView | null {
  return draft.reply ?? null;
}

export interface ReplyDraftPanelProps {
  intake: ReplyIntakeResult | null;
  api: ReplyApi;
  suggestionApi?: SuggestionApi;
  restoreApi?: RestoreApi;
  learningApi?: LearningApi;
}

export default function ReplyDraftPanel({
  intake,
  api,
  suggestionApi = tauriSuggestionApi,
  restoreApi = tauriRestoreApi,
  learningApi = tauriLearningApi,
}: ReplyDraftPanelProps) {
  const [initializing, setInitializing] = useState(true);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [reloadToken, setReloadToken] = useState(0);
  const [problem, setProblem] = useState<string | null>(null);
  const [replyDrafts, setReplyDrafts] = useState<DraftView[]>([]);
  const [activeDraft, setActiveDraft] = useState<DraftView | null>(null);
  const [restoreOptionIndex, setRestoreOptionIndex] = useState<number | null>(null);
  const [languageOverride, setLanguageOverride] = useState("");
  const [acceptedSuggestions, setAcceptedSuggestions] = useState<AcceptedSuggestion[]>([]);
  const [generating, setGenerating] = useState(false);
  const [failure, setFailure] = useState<ReplyDraftFailure | null>(null);
  const [invalid, setInvalid] = useState<{ field: string; message: string } | null>(null);
  const [requestError, setRequestError] = useState<string | null>(null);

  const incomingLanguage = intake?.analysis.language ?? "en";
  const effectiveLanguage = languageOverride || incomingLanguage;
  const recipient =
    intake?.recipientAlias?.trim() ||
    intake?.analysis.senderCategory?.trim() ||
    "unknown";

  useEffect(() => {
    let active = true;
    setInitializing(true);
    setLoadError(null);
    api
      .getDraftSnapshot()
      .then((snapshot) => {
        if (!active) {
          return;
        }
        const drafts = replyDraftsFrom(snapshot);
        setReplyDrafts(drafts);
        setProblem(snapshot.problem);
        const pending =
          drafts.find((draft) => draft.id === snapshot.pendingDraftId) ?? null;
        setActiveDraft((current) => current ?? pending);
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
  }, [api, reloadToken]);

  function handleOpenDraft(draft: DraftView) {
    setActiveDraft(draft);
    setFailure(null);
    setInvalid(null);
    setRequestError(null);
    setRestoreOptionIndex(null);
  }

  function handleLanguageChange(value: string) {
    setLanguageOverride(value);
    setAcceptedSuggestions([]);
    setInvalid(null);
    setFailure(null);
    setRequestError(null);
  }

  async function handleDraftReply() {
    setFailure(null);
    setInvalid(null);
    setRequestError(null);
    setGenerating(true);
    try {
      const outcome: ReplyDraftOutcome = await api.generateReplyDraft({
        language: languageOverride || null,
        acceptedSuggestions,
      });
      if (outcome.status === "generated") {
        const drafts = replyDraftsFrom(outcome.snapshot);
        setReplyDrafts(drafts);
        setProblem(outcome.snapshot.problem);
        setActiveDraft(outcome.draft);
        setRestoreOptionIndex(null);
      } else if (outcome.status === "invalid") {
        setInvalid({ field: outcome.field, message: outcome.message });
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
      setGenerating(false);
    }
  }

  return (
    <div className="reply-draft-panel" data-testid="reply-draft-panel">
      {loadError ? (
        <section
          className="card result-card result-failure"
          role="alert"
          data-testid="reply-draft-load-error"
        >
          <h2>Saved reply Drafts could not load</h2>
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

      {problem ? (
        <section className="card reply-draft-card" role="status" data-testid="reply-draft-problem">
          <p className="reply-draft-unresolved">{problem}</p>
        </section>
      ) : null}

      <div className="reply-draft-layout">
        <aside className="card reply-draft-card" aria-labelledby="reply-draft-list-title">
          <div className="reply-draft-section-head">
            <div>
              <p className="eyebrow">Persisted reply Drafts</p>
              <h2 id="reply-draft-list-title">Saved reply drafts</h2>
            </div>
            <span className="reply-draft-badge">{replyDrafts.length}</span>
          </div>
          {initializing ? (
            <p className="reply-draft-muted" role="status" data-testid="reply-draft-list-loading">
              Loading saved reply Drafts…
            </p>
          ) : replyDrafts.length === 0 ? (
            <p className="reply-draft-muted" data-testid="reply-draft-list-empty">
              No saved reply Drafts yet. Analyze an incoming email and choose Draft reply to
              persist one in drafts/ and feedback/pending.json.
            </p>
          ) : (
            <ul className="reply-draft-list" data-testid="reply-draft-list">
              {replyDrafts.map((draft) => {
                const info = draftReplyInfo(draft);
                return (
                  <li key={draft.id}>
                    <button
                      type="button"
                      className={`reply-draft-list-item${
                        activeDraft?.id === draft.id ? " reply-draft-list-item-active" : ""
                      }`}
                      data-testid={`reply-draft-item-${draft.id}`}
                      aria-current={activeDraft?.id === draft.id ? "true" : undefined}
                      onClick={() => handleOpenDraft(draft)}
                    >
                      <span className="reply-draft-list-id">{draft.id}</span>
                      <span>
                        {info
                          ? `${info.incomingSummary.type} · ${info.incomingSummary.tone} · ${info.incomingSummary.senderCategory}`
                          : draft.type}{" "}
                        · {info?.effectiveLanguage ?? draft.request.language}
                      </span>
                      <span>{formatTimestamp(draft.createdAt)}</span>
                      <span className="reply-draft-badges">
                        <span className="reply-draft-badge">reply mode</span>
                        <span
                          className={`reply-draft-badge ${
                            draft.checks.allPassed
                              ? "reply-draft-badge-ok"
                              : "reply-draft-badge-warn"
                          }`}
                        >
                          {draft.checks.allPassed ? "Checks passed" : "Needs review"}
                        </span>
                      </span>
                    </button>
                  </li>
                );
              })}
            </ul>
          )}
        </aside>

        <div className="reply-draft-main">
          <section className="card reply-draft-card" data-testid="reply-draft-form">
            <div className="reply-draft-section-head">
              <div>
                <p className="eyebrow">Stage 7 · Reply drafting</p>
                <h2>Draft 3 reply Options</h2>
              </div>
            </div>
            {!intake ? (
              <p className="reply-draft-muted" data-testid="reply-draft-empty">
                Redact and analyze an incoming email first, then choose Draft reply. Three Options
                are generated in the incoming language by default and checked by Voice Check, Fact
                Check, and every-question Coverage Check before display.
              </p>
            ) : (
              <>
                <p className="reply-draft-muted">
                  Default reply language is the incoming language (
                  <code>{incomingLanguage}</code>). An explicit override is honored and only that
                  language&apos;s Style Profile, type file, weights, signature, and exemplars are
                  loaded — profiles never mix.
                </p>
                <label className="reply-draft-field" htmlFor="reply-language">
                  <span>Reply language</span>
                  <select
                    id="reply-language"
                    data-testid="reply-language-select"
                    value={languageOverride}
                    onChange={(event) => handleLanguageChange(event.target.value)}
                    disabled={generating}
                  >
                    <option value="">
                      Incoming language (default — {incomingLanguage})
                    </option>
                    <option value="en">English (en)</option>
                    <option value="ar">Arabic (ar)</option>
                    <option value="mixed">Mixed (mixed)</option>
                  </select>
                </label>
                {languageOverride && languageOverride !== incomingLanguage ? (
                  <p
                    className="reply-draft-override-note"
                    role="status"
                    data-testid="reply-language-override-note"
                  >
                    Language override active: reply in <code>{languageOverride}</code> instead of
                    incoming <code>{incomingLanguage}</code>. Suggestions and Drafting use only the
                    chosen language profile.
                  </p>
                ) : null}

                <ReplyQuestionSuggestions
                  api={api}
                  suggestionApi={suggestionApi}
                  languageOverride={languageOverride}
                  effectiveLanguage={effectiveLanguage}
                  recipient={recipient}
                  acceptedSuggestions={acceptedSuggestions}
                  onAcceptedChange={setAcceptedSuggestions}
                />

                {invalid ? (
                  <p
                    className="reply-draft-invalid"
                    role="alert"
                    data-testid="reply-draft-invalid"
                  >
                    {invalid.field}: {invalid.message}
                  </p>
                ) : null}

                <div className="profile-actions">
                  <button
                    type="button"
                    className="primary-button"
                    data-testid="reply-draft-button"
                    onClick={() => void handleDraftReply()}
                    disabled={generating}
                    aria-busy={generating}
                  >
                    {generating ? (
                      <>
                        <span className="spinner" aria-hidden="true" />
                        Drafting 3 Options and running checks…
                      </>
                    ) : (
                      "Draft reply"
                    )}
                  </button>
                </div>
              </>
            )}
          </section>

          {generating ? (
            <section
              className="card reply-draft-progress"
              role="status"
              data-testid="reply-draft-generating"
            >
              <span className="spinner" aria-hidden="true" />
              <p>
                Loading the chosen language Safe Zone profile, retrieving tone-matched exemplars,
                running the Composer, and checking every Option with Voice Check, Fact Check, and
                Coverage Check (up to 2 fix rounds)…
              </p>
            </section>
          ) : null}

          {requestError ? (
            <section
              className="card result-card result-failure"
              role="alert"
              data-testid="reply-draft-request-error"
            >
              <h2>Reply drafting could not run</h2>
              <p className="failure-message">{requestError}</p>
            </section>
          ) : null}

          {failure ? (
            <section
              className="card result-card result-failure"
              role="alert"
              data-testid="reply-draft-error"
              data-error-code={failure.code}
            >
              <div className="result-heading">
                <span className="status-mark status-mark-failure" aria-hidden="true" />
                <div>
                  <p className="eyebrow">Reply drafting failed</p>
                  <h2>{failure.title}</h2>
                </div>
              </div>
              <p className="failure-message">{failure.message}</p>
              <div
                className={`hint-box${
                  failure.canSwitchToFallback || failure.canSwitchToFree
                    ? " hint-box-fallback"
                    : ""
                }`}
                data-testid="reply-draft-error-hint"
              >
                <p className="field-label">
                  {failure.canSwitchToFallback || failure.canSwitchToFree
                    ? "Switch profile"
                    : "What to do next"}
                </p>
                <p>{failure.hint}</p>
                {failure.canSwitchToFallback ? (
                  <ProviderSwitchButton
                    target="nvidia-nim"
                    onSwitched={() => setFailure(null)}
                  />
                ) : null}
                {failure.canSwitchToFree ? (
                  <ProviderSwitchButton
                    target="opencode-free"
                    onSwitched={() => setFailure(null)}
                  />
                ) : null}
              </div>
            </section>
          ) : null}

          {!initializing && !generating && !activeDraft && !failure ? (
            <section className="card reply-draft-empty" data-testid="reply-draft-idle">
              <p className="eyebrow">Empty</p>
              <h2>No reply Draft yet</h2>
              <p className="reply-draft-muted">
                Choose Draft reply after analyzing the incoming email. Each Option answers every
                question/request; Voice Check, Fact Check, and Coverage Check run before display.
              </p>
            </section>
          ) : null}

          {activeDraft && !generating ? (
            <>
              <ReplyDraftView
                draft={activeDraft}
                intake={intake}
                onRestore={setRestoreOptionIndex}
              />
              <LearningPanel key={activeDraft.id} draft={activeDraft} api={learningApi} />
            </>
          ) : null}
        </div>
      </div>

      {activeDraft && restoreOptionIndex !== null ? (
        <RestoreDialog
          draftId={activeDraft.id}
          initialOptionIndex={restoreOptionIndex}
          api={restoreApi}
          onClose={() => setRestoreOptionIndex(null)}
        />
      ) : null}
    </div>
  );
}
