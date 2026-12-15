import { highlightPlaceholders } from "./DraftScreen";
import type {
  DraftOptionView,
  DraftView,
  ReplyCoverageSummaryView,
  ReplyIntakeResult,
  ReplyOptionCoverageView,
} from "./types";

function formatTimestamp(value: string): string {
  if (!value) {
    return "—";
  }
  return value.replace("T", " ").replace("Z", " UTC");
}

export function languageLabel(language: string): string {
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

export function questionLabel(intake: ReplyIntakeResult | null, index: number): string {
  const text = intake?.analysis.questionsRequests?.[index - 1];
  if (text && text.trim().length > 0) {
    return text;
  }
  return `Question ${index}`;
}

function optionCoverage(
  coverage: ReplyCoverageSummaryView | null | undefined,
  index: number,
): ReplyOptionCoverageView | null {
  if (!coverage) {
    return null;
  }
  return coverage.options.find((item) => item.index === index) ?? null;
}

function OptionCard({
  option,
  coverage,
  intake,
  onRestore,
}: {
  option: DraftOptionView;
  coverage: ReplyCoverageSummaryView | null | undefined;
  intake: ReplyIntakeResult | null;
  onRestore: (optionIndex: number) => void;
}) {
  const { checks } = option;
  const optionCov = optionCoverage(coverage, option.index);
  return (
    <article
      className="reply-draft-option"
      data-testid={`reply-option-${option.index}`}
      data-passed={checks.passed ? "true" : "false"}
    >
      <div className="reply-draft-option-head">
        <h3>Option {option.index}</h3>
        {option.isExtrapolation ? (
          <span
            className="reply-draft-badge reply-draft-badge-warn"
            data-testid={`reply-extrapolation-${option.index}`}
          >
            Extrapolation
          </span>
        ) : null}
      </div>
      <p
        className="reply-draft-option-label"
        dir="auto"
        data-testid={`reply-option-label-${option.index}`}
      >
        {option.variationLabel}
      </p>
      <p
        className="reply-draft-option-description"
        dir="auto"
        data-testid={`reply-option-description-${option.index}`}
      >
        {option.description}
      </p>
      <div className="reply-draft-badges" data-testid={`reply-option-badges-${option.index}`}>
        <span
          className={`reply-draft-badge ${
            checks.voicePassed ? "reply-draft-badge-ok" : "reply-draft-badge-fail"
          }`}
          data-testid={`reply-voice-badge-${option.index}`}
        >
          Voice Check {checks.voicePassed ? "passed" : "failed"}
        </span>
        <span
          className={`reply-draft-badge ${
            checks.factPassed ? "reply-draft-badge-ok" : "reply-draft-badge-fail"
          }`}
          data-testid={`reply-fact-badge-${option.index}`}
        >
          Fact Check {checks.factPassed ? "passed" : "failed"}
        </span>
        {optionCov ? (
          <span
            className={`reply-draft-badge ${
              optionCov.passed ? "reply-draft-badge-ok" : "reply-draft-badge-fail"
            }`}
            data-testid={`reply-coverage-badge-${option.index}`}
            data-passed={optionCov.passed ? "true" : "false"}
          >
            Coverage {optionCov.answered}/{optionCov.total} questions
          </span>
        ) : null}
      </div>
      {optionCov && !optionCov.passed && optionCov.unanswered.length > 0 ? (
        <div
          className="reply-draft-unanswered"
          role="status"
          data-testid={`reply-option-unanswered-${option.index}`}
        >
          <p className="reply-draft-field-label">Unanswered questions/requests</p>
          <ul>
            {optionCov.unanswered.map((questionIndex) => (
              <li key={`unanswered-${option.index}-${questionIndex}`} dir="auto">
                Question {questionIndex}: {questionLabel(intake, questionIndex)}
              </li>
            ))}
          </ul>
        </div>
      ) : null}
      {checks.voiceIssues.length > 0 ? (
        <ul className="reply-draft-issue-list" data-testid={`reply-voice-issues-${option.index}`}>
          {checks.voiceIssues.map((issue, index) => (
            <li key={`voice-${issue.code}-${index}`}>{issue.message}</li>
          ))}
        </ul>
      ) : null}
      {checks.factIssues.length > 0 ? (
        <ul className="reply-draft-issue-list" data-testid={`reply-fact-issues-${option.index}`}>
          {checks.factIssues.map((issue, index) => (
            <li key={`fact-${issue.code}-${index}`}>{issue.message}</li>
          ))}
        </ul>
      ) : null}
      <div className="reply-draft-field-block">
        <span className="reply-draft-field-label">Subject</span>
        <p
          className="reply-draft-subject"
          dir="auto"
          data-testid={`reply-option-subject-${option.index}`}
        >
          {option.subject}
        </p>
      </div>
      <div className="reply-draft-field-block">
        <span className="reply-draft-field-label">Body</span>
        <div
          className="reply-draft-body"
          dir="auto"
          data-testid={`reply-option-body-${option.index}`}
        >
          {highlightPlaceholders(option.body)}
        </div>
      </div>
      <div className="reply-draft-field-block">
        <span className="reply-draft-field-label">Unresolved placeholders</span>
        <ul
          className="reply-draft-placeholder-list"
          data-testid={`reply-option-placeholders-${option.index}`}
        >
          {option.placeholders.length === 0 ? (
            <li className="reply-draft-muted">No unresolved placeholders.</li>
          ) : (
            option.placeholders.map((placeholder) => (
              <li key={placeholder} dir="auto">
                <code className="reply-draft-placeholder-token">{placeholder}</code>
              </li>
            ))
          )}
        </ul>
      </div>
      <div className="profile-actions">
        <button
          type="button"
          className="secondary-button"
          data-testid={`reply-restore-open-${option.index}`}
          onClick={() => onRestore(option.index)}
        >
          Restore real values…
        </button>
      </div>
    </article>
  );
}

export interface ReplyDraftViewProps {
  draft: DraftView;
  intake: ReplyIntakeResult | null;
  onRestore: (optionIndex: number) => void;
}

export default function ReplyDraftView({
  draft,
  intake,
  onRestore,
}: ReplyDraftViewProps) {
  const info = draft.reply ?? null;
  const summary = info?.incomingSummary ?? {
    type: draft.type,
    tone: "unknown",
    senderCategory: draft.request.recipient,
  };
  const coverage = info?.coverage ?? null;
  const processCalls = draft.checks.composerCalls;
  const allPassed = draft.checks.allPassed && (coverage ? coverage.passed : true);
  return (
    <div className="reply-draft-detail" data-testid="reply-draft-detail">
      <section className="card reply-draft-card" data-testid="reply-draft-summary">
        <div className="reply-draft-section-head">
          <div>
            <p className="eyebrow">
              Saved reply Draft · persisted to drafts/ and feedback/pending.json (mode=reply)
            </p>
            <h2 data-testid="reply-draft-id">{draft.id}</h2>
          </div>
          <span className="reply-draft-badge">
            Created {formatTimestamp(draft.createdAt)}
          </span>
        </div>
        <dl className="reply-draft-meta-grid">
          <div>
            <dt>Incoming summary</dt>
            <dd data-testid="reply-draft-summary-meta">
              {summary.type} · {summary.tone} · {summary.senderCategory}
            </dd>
          </div>
          <div>
            <dt>Reply language</dt>
            <dd data-testid="reply-draft-language">
              {languageLabel(info?.effectiveLanguage ?? draft.request.language)} (
              {info?.effectiveLanguage ?? draft.request.language})
              {info?.languageOverridden ? (
                <span
                  className="reply-draft-badge reply-draft-badge-warn"
                  data-testid="reply-draft-language-override"
                >
                  Override · incoming {info.incomingLanguage}
                </span>
              ) : (
                <span className="reply-draft-muted"> · incoming language</span>
              )}
            </dd>
          </div>
          <div>
            <dt>Reply type</dt>
            <dd data-testid="reply-draft-type">
              {info ? `${info.replyType.label} · ${info.replyType.id}` : draft.type}
            </dd>
          </div>
          <div>
            <dt>Pending summary only</dt>
            <dd className="reply-draft-muted">
              feedback/pending.json stores only the incoming summary, accepted Suggestions, Options,
              checks, and exemplar ids — never raw or redacted incoming text.
            </dd>
          </div>
        </dl>
        {draft.notes.length > 0 ? (
          <div className="reply-draft-field-block">
            <span className="reply-draft-field-label">Notes</span>
            <ul className="reply-draft-note-list" data-testid="reply-draft-notes">
              {draft.notes.map((note, index) => (
                <li key={`note-${index}`} dir="auto">
                  {note}
                </li>
              ))}
            </ul>
          </div>
        ) : null}
      </section>

      <section className="card reply-draft-card" data-testid="reply-draft-coverage">
        <div className="reply-draft-section-head">
          <div>
            <p className="eyebrow">Deterministic every-question verification</p>
            <h2>Question coverage</h2>
          </div>
          <div className="reply-draft-badges">
            <span
              className={`reply-draft-badge ${
                coverage?.passed ? "reply-draft-badge-ok" : "reply-draft-badge-fail"
              }`}
              data-testid="reply-coverage-indicator"
              data-passed={coverage?.passed ? "true" : "false"}
            >
              {coverage
                ? coverage.passed
                  ? `Every question answered (${coverage.answeredQuestions}/${coverage.totalQuestions})`
                  : `Missed questions (${coverage.answeredQuestions}/${coverage.totalQuestions} answered)`
                : "Coverage unavailable"}
            </span>
          </div>
        </div>
        {coverage ? (
          <>
            <p className="reply-draft-muted" data-testid="reply-coverage-summary">
              {coverage.summary}
            </p>
            <ul className="reply-draft-coverage-list" data-testid="reply-coverage-list">
              {coverage.options.map((item) => (
                <li
                  key={`coverage-option-${item.index}`}
                  data-testid={`reply-coverage-option-${item.index}`}
                  data-passed={item.passed ? "true" : "false"}
                >
                  <strong>Option {item.index}:</strong>{" "}
                  {item.passed
                    ? `answers all ${item.total} question(s)/request(s)`
                    : `misses question(s) ${item.unanswered
                        .map((questionIndex) => `${questionIndex}`)
                        .join(", ")}`}
                  {!item.passed
                    ? ` — ${item.unanswered
                        .map(
                          (questionIndex) =>
                            `Q${questionIndex}: ${questionLabel(intake, questionIndex)}`,
                        )
                        .join(" · ")}`
                    : ""}
                </li>
              ))}
            </ul>
          </>
        ) : null}
        {draft.notes.length > 0 ? null : (
          <p className="reply-draft-muted">
            Every Option is checked against each redacted question/request; missing answers trigger
            up to 2 fix/recheck rounds before display.
          </p>
        )}
      </section>

      <section className="card reply-draft-card" data-testid="reply-draft-checks">
        <div className="reply-draft-section-head">
          <div>
            <p className="eyebrow">Deterministic checks before display</p>
            <h2>Voice Check + Fact Check + Coverage</h2>
          </div>
          <div className="reply-draft-badges">
            <span
              className={`reply-draft-badge ${
                draft.checks.voicePassed ? "reply-draft-badge-ok" : "reply-draft-badge-fail"
              }`}
              data-testid="reply-draft-voice-summary-badge"
            >
              Voice Check {draft.checks.voicePassed ? "passed" : "failed"}
            </span>
            <span
              className={`reply-draft-badge ${
                draft.checks.factPassed ? "reply-draft-badge-ok" : "reply-draft-badge-fail"
              }`}
              data-testid="reply-draft-fact-summary-badge"
            >
              Fact Check {draft.checks.factPassed ? "passed" : "failed"}
            </span>
            {allPassed ? (
              <span className="reply-draft-badge reply-draft-badge-ok" data-testid="reply-draft-all-checks">
                All checks passed
              </span>
            ) : null}
          </div>
        </div>
        <p className="reply-draft-muted" data-testid="reply-draft-check-summary">
          {draft.checks.voiceSummary} {draft.checks.factSummary} Fix rounds:{" "}
          {draft.checks.fixRounds} · Composer calls: {processCalls}
        </p>
        {draft.checks.unresolvedLine ? (
          <p
            className="reply-draft-unresolved"
            role="status"
            data-testid="reply-draft-unresolved-line"
          >
            {draft.checks.unresolvedLine}
          </p>
        ) : null}
        {draft.checks.factReplacements.length > 0 ? (
          <ul className="reply-draft-issue-list" data-testid="reply-draft-fact-replacements">
            {draft.checks.factReplacements.map((item, index) => (
              <li key={`replacement-${index}`}>{item}</li>
            ))}
          </ul>
        ) : null}
        <p className="reply-draft-muted" data-testid="reply-draft-exemplar-ids">
          Exemplar ids: {draft.exemplarIds.join(", ") || "none retrieved"}
        </p>
      </section>

      {draft.acceptedSuggestions.length > 0 ? (
        <section className="card reply-draft-card" data-testid="reply-accepted-suggestions">
          <div className="reply-draft-section-head">
            <div>
              <p className="eyebrow">Accepted Suggestions feeding all 3 Options and Fact Check</p>
              <h2>Accepted answers</h2>
            </div>
            <span className="reply-draft-badge">{draft.acceptedSuggestions.length}</span>
          </div>
          <ul className="reply-draft-accepted-list">
            {draft.acceptedSuggestions.map((item, index) => (
              <li key={`accepted-${index}`} dir="auto">
                <span className="reply-draft-muted">
                  {item.topic || "answer"}
                  {item.sensitivity ? ` · ${item.sensitivity}` : ""}
                </span>{" "}
                <strong>{item.value}</strong>
              </li>
            ))}
          </ul>
        </section>
      ) : null}

      <div className="reply-draft-options-grid" data-testid="reply-draft-options">
        {draft.options.map((option) => (
          <OptionCard
            key={option.index}
            option={option}
            coverage={coverage}
            intake={intake}
            onRestore={onRestore}
          />
        ))}
      </div>
      <p className="action-note" data-testid="reply-draft-paths">
        Draft file: <code>{draft.paths.draftFile}</code> · Pending:{" "}
        <code>{draft.paths.pending}</code>
      </p>
    </div>
  );
}
