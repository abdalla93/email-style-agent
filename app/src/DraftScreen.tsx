import { useEffect, useState } from "react";
import type { FormEvent, ReactNode } from "react";

import DetailsDisclosure from "./DetailsDisclosure";
import { tauriDraftApi } from "./draftApi";
import type { DraftApi } from "./draftApi";
import LearningPanel from "./LearningPanel";
import ProviderSwitchButton from "./ProviderSwitchButton";
import { tauriLearningApi } from "./learningApi";
import type { LearningApi } from "./learningApi";
import RestoreDialog from "./RestoreDialog";
import { tauriRestoreApi } from "./restoreApi";
import type { RestoreApi } from "./restoreApi";
import type {
  AcceptedSuggestion,
  DraftFailure,
  DraftOptionView,
  DraftOutcome,
  DraftSnapshot,
  DraftView,
} from "./types";
import "./draft.css";

const FALLBACK_TYPES = [
  { id: "payment", label: "Payment / invoice", languages: [], thinLanguages: [] },
  { id: "scheduling", label: "Scheduling / meeting", languages: [], thinLanguages: [] },
  { id: "follow_up", label: "Follow-up / status", languages: [], thinLanguages: [] },
  { id: "request", label: "Request / information", languages: [], thinLanguages: [] },
  { id: "acknowledgement", label: "Acknowledgement / thanks", languages: [], thinLanguages: [] },
  { id: "general", label: "General", languages: [], thinLanguages: [] },
];

const PLACEHOLDER_PATTERN =
  /<[A-Z][A-Z0-9_]*(?:_\d+)?>|\[[A-Z][A-Z0-9_]*(?:_\d+)?\]/g;

function errorMessage(error: unknown): string {
  if (typeof error === "string") {
    return error;
  }
  if (error instanceof Error) {
    return error.message;
  }
  return String(error);
}

function languageName(language: string): string {
  switch (language) {
    case "en":
      return "English";
    case "ar":
      return "Arabic";
    case "mixed":
      return "Mixed";
    default:
      return language;
  }
}

function formatTimestamp(value: string): string {
  if (!value) {
    return "—";
  }
  return value.replace("T", " ").replace("Z", " UTC");
}

export function highlightPlaceholders(text: string): ReactNode[] {
  const nodes: ReactNode[] = [];
  let lastIndex = 0;
  let match: RegExpExecArray | null;
  const pattern = new RegExp(PLACEHOLDER_PATTERN.source, "g");
  let key = 0;
  while ((match = pattern.exec(text)) !== null) {
    if (match.index > lastIndex) {
      nodes.push(text.slice(lastIndex, match.index));
    }
    nodes.push(
      <mark
        key={`placeholder-${key++}`}
        className="draft-placeholder"
        data-testid="draft-placeholder"
      >
        {match[0]}
      </mark>,
    );
    lastIndex = match.index + match[0].length;
  }
  if (lastIndex < text.length) {
    nodes.push(text.slice(lastIndex));
  }
  return nodes;
}

function FailureCard({
  failure,
  onSwitched,
}: {
  failure: DraftFailure;
  onSwitched: () => void;
}) {
  const canSwitch = Boolean(failure.canSwitchToFallback || failure.canSwitchToFree);
  return (
    <section
      className="card result-card result-failure"
      role="alert"
      data-testid="draft-error"
      data-error-code={failure.code}
    >
      <div className="result-heading">
        <span className="status-mark status-mark-failure" aria-hidden="true" />
        <div>
          <p className="eyebrow">Draft failed</p>
          <h2>{failure.title}</h2>
        </div>
      </div>
      <p className="failure-message">{failure.message}</p>
      <div
        className={`hint-box${canSwitch ? " hint-box-fallback" : ""}`}
        data-testid="draft-error-hint"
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

function OptionCard({
  option,
  onRestore,
}: {
  option: DraftOptionView;
  onRestore: (optionIndex: number) => void;
}) {
  const { checks } = option;
  return (
    <article
      className="draft-option"
      data-testid={`draft-option-${option.index}`}
      data-passed={checks.passed ? "true" : "false"}
    >
      <div className="draft-option-head">
        <h3>Option {option.index}</h3>
        {option.isExtrapolation ? (
          <span className="draft-badge draft-badge-warn" data-testid={`extrapolation-${option.index}`}>
            Extrapolation
          </span>
        ) : null}
      </div>
      <p className="draft-option-label" dir="auto" data-testid={`option-label-${option.index}`}>
        {option.variationLabel}
      </p>
      <p className="draft-option-description" dir="auto" data-testid={`option-description-${option.index}`}>
        {option.description}
      </p>
      <div className="draft-badges" data-testid={`option-badges-${option.index}`}>
        <span
          className={`draft-badge ${checks.voicePassed ? "draft-badge-ok" : "draft-badge-fail"}`}
          data-testid={`voice-badge-${option.index}`}
        >
          Style match {checks.voicePassed ? "passed" : "failed"}
        </span>
        <span
          className={`draft-badge ${checks.factPassed ? "draft-badge-ok" : "draft-badge-fail"}`}
          data-testid={`fact-badge-${option.index}`}
        >
          Facts check {checks.factPassed ? "passed" : "failed"}
        </span>
      </div>
      {checks.voiceIssues.length > 0 ? (
        <ul className="draft-issue-list" data-testid={`voice-issues-${option.index}`}>
          {checks.voiceIssues.map((issue, index) => (
            <li key={`voice-${issue.code}-${index}`}>{issue.message}</li>
          ))}
        </ul>
      ) : null}
      {checks.factIssues.length > 0 ? (
        <ul className="draft-issue-list" data-testid={`fact-issues-${option.index}`}>
          {checks.factIssues.map((issue, index) => (
            <li key={`fact-${issue.code}-${index}`}>{issue.message}</li>
          ))}
        </ul>
      ) : null}
      <div className="draft-field-block">
        <span className="draft-field-label">Subject</span>
        <p className="draft-subject" dir="auto" data-testid={`option-subject-${option.index}`}>
          {option.subject}
        </p>
      </div>
      <div className="draft-field-block">
        <span className="draft-field-label">Body</span>
        <div className="draft-body" dir="auto" data-testid={`option-body-${option.index}`}>
          {highlightPlaceholders(option.body)}
        </div>
      </div>
      <div className="draft-field-block">
        <span className="draft-field-label">Hidden details</span>
        <ul className="draft-placeholder-list" data-testid={`option-placeholders-${option.index}`}>
          {option.placeholders.length === 0 ? (
            <li className="draft-muted">No hidden details.</li>
          ) : (
            option.placeholders.map((placeholder) => (
              <li key={placeholder} dir="auto">
                <code>{placeholder}</code>
              </li>
            ))
          )}
        </ul>
      </div>
      <div className="profile-actions">
        <button
          type="button"
          className="secondary-button"
          data-testid={`restore-open-${option.index}`}
          onClick={() => onRestore(option.index)}
        >
          Show real details
        </button>
      </div>
    </article>
  );
}

function DraftDetail({
  draft,
  onRestore,
}: {
  draft: DraftView;
  onRestore: (optionIndex: number) => void;
}) {
  const { request, checks, options } = draft;
  return (
    <div className="draft-detail" data-testid="draft-detail">
      <section className="card draft-card" data-testid="draft-summary">
        <div className="draft-section-head">
          <div>
            <p className="eyebrow">Saved Draft</p>
            <h2>Saved draft</h2>
          </div>
          <span className="draft-badge">Created {formatTimestamp(draft.createdAt)}</span>
        </div>
        <dl className="draft-meta-grid">
          <div>
            <dt>Email type</dt>
            <dd data-testid="draft-meta-type">
              {draft.type}
              {draft.typeUnknown ? (
                <>
                  {" "}
                  · requested <code>{draft.requestedType}</code>
                  {draft.proposedType ? <> · proposed <code>{draft.proposedType}</code></> : null}
                </>
              ) : null}
            </dd>
          </div>
          <div>
            <dt>Language</dt>
            <dd data-testid="draft-meta-language">{languageName(request.language)}</dd>
          </div>
          <div>
            <dt>Relationship</dt>
            <dd data-testid="draft-meta-recipient">
              {request.recipient}
              {request.recipientCategory &&
              request.recipientCategory.toLowerCase() !== request.recipient.toLowerCase()
                ? ` (${request.recipientCategory})`
                : ""}
            </dd>
          </div>
          <div>
            <dt>Context handling</dt>
            <dd data-testid="draft-meta-context-mode">
              {request.contextRedacted ? "Personal details hidden on this PC" : "Sent exactly as typed"}
            </dd>
          </div>
        </dl>
        <DetailsDisclosure summary="Show details" testId="draft-summary-details">
          <p>
            Draft ID: <code data-testid="draft-id">{draft.id}</code>
          </p>
        </DetailsDisclosure>
        <div className="draft-field-block">
          <span className="draft-field-label">Email details shared with the AI</span>
          <pre className="draft-context-box" dir="auto" data-testid="draft-request-context">
            {request.context}
          </pre>
          <p className="draft-muted">
            {request.contextRedacted
              ? "Personal details were hidden on this PC before the AI saw this context. Real details stay on this PC."
              : "This context was sent and saved exactly as typed because Send context as typed was on."}
          </p>
        </div>
        {draft.notes.length > 0 ? (
          <div className="draft-field-block">
            <span className="draft-field-label">Notes</span>
            <ul className="draft-note-list" data-testid="draft-notes">
              {draft.notes.map((note, index) => (
                <li key={`note-${index}`} dir="auto">
                  {note}
                </li>
              ))}
            </ul>
          </div>
        ) : null}
      </section>

      <section className="card draft-card" data-testid="draft-checks">
        <div className="draft-section-head">
          <div>
            <p className="eyebrow">Checks</p>
            <h2>Style match and facts check</h2>
          </div>
          <div className="draft-badges">
            <span
              className={`draft-badge ${checks.voicePassed ? "draft-badge-ok" : "draft-badge-fail"}`}
              data-testid="draft-voice-summary-badge"
            >
              Style match {checks.voicePassed ? "passed" : "failed"}
            </span>
            <span
              className={`draft-badge ${checks.factPassed ? "draft-badge-ok" : "draft-badge-fail"}`}
              data-testid="draft-fact-summary-badge"
            >
              Facts check {checks.factPassed ? "passed" : "failed"}
            </span>
            {checks.allPassed ? (
              <span className="draft-badge draft-badge-ok" data-testid="draft-all-checks">
                All checks passed
              </span>
            ) : null}
          </div>
        </div>
        {checks.unresolvedLine ? (
          <p className="draft-unresolved" role="status" data-testid="draft-unresolved-line">
            {checks.unresolvedLine}
          </p>
        ) : null}
        {checks.factReplacements.length > 0 ? (
          <ul className="draft-issue-list" data-testid="draft-fact-replacements">
            {checks.factReplacements.map((item, index) => (
              <li key={`replacement-${index}`}>{item}</li>
            ))}
          </ul>
        ) : null}
        <DetailsDisclosure summary="Technical details" testId="draft-check-details">
          <p className="draft-muted" data-testid="draft-check-summary">
            {checks.voiceSummary} {checks.factSummary} Fix-and-recheck rounds: {checks.fixRounds} · AI
            writing runs: {checks.composerCalls}
          </p>
          <p className="draft-muted" data-testid="draft-exemplar-ids">
            Past email example ids: {draft.exemplarIds.join(", ") || "none used"}
          </p>
        </DetailsDisclosure>
      </section>

      <div className="draft-options-grid" data-testid="draft-options">
        {options.map((option) => (
          <OptionCard key={option.index} option={option} onRestore={onRestore} />
        ))}
      </div>
    </div>
  );
}

export interface DraftSuggestionSeam {
  language: string;
  recipient: string;
  context: string;
  acceptedSuggestions: AcceptedSuggestion[];
  setAcceptedSuggestions: (items: AcceptedSuggestion[]) => void;
}

export interface DraftScreenProps {
  api?: DraftApi;
  /**
   * Clean seam for ticket 15's suggestions picker: the Draft screen passes the
   * current request fields and accepted-suggestions list, and renders the
   * picker above the Generate button. No picker is built in ticket 14.
   */
  renderSuggestions?: (seam: DraftSuggestionSeam) => ReactNode;
  /** Restore dialog adapter (injectable for Vitest headless tests). */
  restoreApi?: RestoreApi;
  /** Learning adapter (Pick / Edit / Final; injectable for tests). */
  learningApi?: LearningApi;
}

export default function DraftScreen({
  api = tauriDraftApi,
  renderSuggestions,
  restoreApi = tauriRestoreApi,
  learningApi = tauriLearningApi,
}: DraftScreenProps) {
  const [snapshot, setSnapshot] = useState<DraftSnapshot | null>(null);
  const [initializing, setInitializing] = useState(true);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [reloadToken, setReloadToken] = useState(0);
  const [activeDraft, setActiveDraft] = useState<DraftView | null>(null);
  const [type, setType] = useState("payment");
  const [language, setLanguage] = useState("en");
  const [recipient, setRecipient] = useState("");
  const [context, setContext] = useState("");
  const [sendAsTyped, setSendAsTyped] = useState(false);
  const [acceptedSuggestions, setAcceptedSuggestions] = useState<AcceptedSuggestion[]>([]);
  const [generating, setGenerating] = useState(false);
  const [failure, setFailure] = useState<DraftFailure | null>(null);
  const [invalid, setInvalid] = useState<{ field: string; message: string } | null>(null);
  const [requestError, setRequestError] = useState<string | null>(null);
  const [restoreOptionIndex, setRestoreOptionIndex] = useState<number | null>(null);

  function applyDraftToForm(draft: DraftView) {
    setType(draft.request.type);
    setLanguage(draft.request.language);
    setRecipient(draft.request.recipient);
    setContext(draft.request.context);
    setSendAsTyped(draft.request.contextSendAsTyped);
    setAcceptedSuggestions(draft.acceptedSuggestions);
  }

  useEffect(() => {
    let active = true;
    setInitializing(true);
    setLoadError(null);
    api
      .getSnapshot()
      .then((loaded) => {
        if (!active) {
          return;
        }
        setSnapshot(loaded);
        const pending =
          loaded.drafts.find((draft) => draft.id === loaded.pendingDraftId) ??
          loaded.drafts[0] ??
          null;
        setActiveDraft(pending);
        if (pending) {
          applyDraftToForm(pending);
        }
        if (loaded.types.length > 0) {
          setType((current) =>
            loaded.types.some((item) => item.id === current) ? current : loaded.types[0].id,
          );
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
  }, [api, reloadToken]);

  function handleOpenDraft(draft: DraftView) {
    setActiveDraft(draft);
    applyDraftToForm(draft);
    setFailure(null);
    setInvalid(null);
    setRequestError(null);
    setRestoreOptionIndex(null);
  }

  async function handleGenerate(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    setFailure(null);
    setInvalid(null);
    setRequestError(null);
    setGenerating(true);
    try {
      const outcome: DraftOutcome = await api.generate({
        type,
        language,
        recipient,
        context,
        contextSendAsTyped: sendAsTyped,
        acceptedSuggestions,
      });
      if (outcome.status === "generated") {
        setSnapshot(outcome.snapshot);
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

  const typeOptions = snapshot && snapshot.types.length > 0 ? snapshot.types : FALLBACK_TYPES;
  const drafts = snapshot?.drafts ?? [];
  const categoryOptions = snapshot?.recipientCategories ?? [];
  const aliasOptions = snapshot?.recipientAliases ?? [];

  return (
    <div className="draft-screen" data-testid="draft-screen">
      <header className="page-header">
        <h1>Write an email</h1>
        <p className="page-lede">
          Pick the email type, language, relationship, and what the email should say. Personal
          details are hidden on this PC before the AI sees anything, and you get three Options
          checked for style and facts.
        </p>
      </header>

      {loadError ? (
        <section
          className="card result-card result-failure"
          role="alert"
          data-testid="draft-load-error"
        >
          <h2>Drafts could not load</h2>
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

      {snapshot?.problem ? (
        <section className="card draft-card" role="status" data-testid="draft-problem">
          <p className="draft-unresolved">{snapshot.problem}</p>
        </section>
      ) : null}

      <div className="draft-layout">
        <aside className="card draft-card" aria-labelledby="draft-list-title">
          <div className="draft-section-head">
            <div>
              <p className="eyebrow">Drafts</p>
              <h2 id="draft-list-title">Saved drafts</h2>
            </div>
            <span className="draft-badge">{drafts.length}</span>
          </div>
          {drafts.length === 0 ? (
            <p className="draft-muted" data-testid="draft-list-empty">
              No saved Drafts yet. Generate one to save it here.
            </p>
          ) : (
            <ul className="draft-list" data-testid="draft-saved-list">
              {drafts.map((draft) => (
                <li key={draft.id}>
                  <button
                    type="button"
                    className={`draft-list-item${
                      activeDraft?.id === draft.id ? " draft-list-item-active" : ""
                    }`}
                    data-testid={`draft-list-item-${draft.id}`}
                    aria-current={activeDraft?.id === draft.id ? "true" : undefined}
                    onClick={() => handleOpenDraft(draft)}
                  >
                    <span className="draft-list-id">{draft.id}</span>
                    <span>
                      {draft.type} · {languageName(draft.request.language)} · {draft.request.recipient}
                    </span>
                    <span>{formatTimestamp(draft.createdAt)}</span>
                    <span className="draft-badges">
                      <span
                        className={`draft-badge ${
                          draft.checks.allPassed ? "draft-badge-ok" : "draft-badge-warn"
                        }`}
                      >
                        {draft.checks.allPassed ? "Checks passed" : "Needs review"}
                      </span>
                    </span>
                  </button>
                </li>
              ))}
            </ul>
          )}
        </aside>

        <div className="draft-main">
          <section className="card draft-card" aria-labelledby="draft-form-title">
            <div className="draft-section-head">
              <div>
                <p className="eyebrow">New Draft</p>
                <h2 id="draft-form-title">Email details</h2>
              </div>
            </div>
            <form className="draft-form" onSubmit={(event) => void handleGenerate(event)}>
              <div className="draft-form-row">
                <label className="draft-field" htmlFor="draft-type">
                  <span>Email type</span>
                  <select
                    id="draft-type"
                    value={type}
                    aria-invalid={invalid?.field === "type" ? true : undefined}
                    onChange={(event) => setType(event.target.value)}
                    disabled={generating}
                  >
                    {typeOptions.map((option) => (
                      <option key={option.id} value={option.id}>
                        {option.label}
                        {option.languages.length > 0 && !option.languages.includes(language)
                          ? " — no past emails in this language"
                          : ""}
                      </option>
                    ))}
                  </select>
                </label>
                <label className="draft-field" htmlFor="draft-language">
                  <span>Language</span>
                  <select
                    id="draft-language"
                    value={language}
                    aria-invalid={invalid?.field === "language" ? true : undefined}
                    onChange={(event) => setLanguage(event.target.value)}
                    disabled={generating}
                  >
                    <option value="en">English</option>
                    <option value="ar">Arabic</option>
                    <option value="mixed">Mixed</option>
                  </select>
                </label>
                <label className="draft-field" htmlFor="draft-recipient">
                  <span>Relationship</span>
                  <input
                    id="draft-recipient"
                    type="text"
                    list="draft-recipient-list"
                    value={recipient}
                    placeholder="client, manager, or vendor"
                    aria-invalid={invalid?.field === "recipient" ? true : undefined}
                    onChange={(event) => setRecipient(event.target.value)}
                    disabled={generating}
                  />
                  <datalist id="draft-recipient-list">
                    {categoryOptions.map((category) => (
                      <option key={`cat-${category}`} value={category} />
                    ))}
                    {aliasOptions.map((alias) => (
                      <option
                        key={`alias-${alias.alias}`}
                        value={alias.alias}
                        label={`${alias.alias} (${alias.category})`}
                      />
                    ))}
                  </datalist>
                </label>
              </div>

              <label className="draft-field" htmlFor="draft-context">
                <span>What should the email say?</span>
                <textarea
                  id="draft-context"
                  value={context}
                  placeholder="Include the facts, dates, amounts, and commitments you want in it."
                  dir="auto"
                  aria-invalid={invalid?.field === "context" ? true : undefined}
                  onChange={(event) => setContext(event.target.value)}
                  disabled={generating}
                />
              </label>

              <label className="draft-toggle" htmlFor="draft-send-as-typed">
                <input
                  id="draft-send-as-typed"
                  type="checkbox"
                  checked={sendAsTyped}
                  onChange={(event) => setSendAsTyped(event.target.checked)}
                  disabled={generating}
                />
                <span className="draft-toggle-copy">
                  <strong>Send context as typed</strong>
                  <span className="draft-muted">
                    Off by default: personal details in what you type are hidden on this PC before
                    the AI sees anything, and real details stay on this PC. Turn on only when you
                    want the exact text you type sent to the AI and saved with the Draft.
                  </span>
                </span>
              </label>

              {renderSuggestions ? (
                <div data-testid="draft-suggestions-slot">
                  {renderSuggestions({
                    language,
                    recipient,
                    context,
                    acceptedSuggestions,
                    setAcceptedSuggestions,
                  })}
                </div>
              ) : null}

              {invalid ? (
                <p className="draft-invalid" role="alert" data-testid="draft-invalid">
                  {invalid.field}: {invalid.message}
                </p>
              ) : null}

              <div className="profile-actions">
                <button
                  type="submit"
                  className="primary-button"
                  disabled={generating || initializing}
                  aria-busy={generating}
                >
                  {generating ? (
                    <>
                      <span className="spinner" aria-hidden="true" />
                      Generating 3 Options and running checks…
                    </>
                  ) : (
                    "Generate 3 Options"
                  )}
                </button>
              </div>
            </form>
          </section>

          {initializing ? (
            <div className="setup-loading" role="status" data-testid="draft-loading">
              <span className="spinner" aria-hidden="true" />
              <p>Loading saved Drafts…</p>
            </div>
          ) : null}

          {generating ? (
            <section className="card draft-progress" role="status" data-testid="draft-generating">
              <span className="spinner" aria-hidden="true" />
              <p>
                Preparing your email details, writing 3 Options, and checking each one for style
                match and facts…
              </p>
            </section>
          ) : null}

          {requestError ? (
            <section
              className="card result-card result-failure"
              role="alert"
              data-testid="draft-request-error"
            >
              <h2>Draft could not run</h2>
              <p className="failure-message">{requestError}</p>
            </section>
          ) : null}

          {failure ? (
            <FailureCard failure={failure} onSwitched={() => setFailure(null)} />
          ) : null}

          {!initializing && !generating && !activeDraft && !failure ? (
            <section className="card draft-empty" data-testid="draft-empty">
              <p className="eyebrow">Start here</p>
              <h2>No Drafts yet</h2>
              <p className="draft-muted">
                Fill in the Email details above and generate three Options. Each Option is checked
                for style match and facts before it appears here.
              </p>
            </section>
          ) : null}

          {activeDraft && !generating ? (
            <>
              <DraftDetail draft={activeDraft} onRestore={setRestoreOptionIndex} />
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
