import DetailsDisclosure from "./DetailsDisclosure";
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

function privacyHandlingLabel(sensitivity: string): string {
  switch (sensitivity) {
    case "LOW":
      return "Show normally";
    case "MASKED":
      return "Show as hidden detail";
    case "NEVER STORE":
      return "Never save";
    default:
      return sensitivity;
  }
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
          Style match {checks.voicePassed ? "passed" : "failed"}
        </span>
        <span
          className={`reply-draft-badge ${
            checks.factPassed ? "reply-draft-badge-ok" : "reply-draft-badge-fail"
          }`}
          data-testid={`reply-fact-badge-${option.index}`}
        >
          Facts check {checks.factPassed ? "passed" : "failed"}
        </span>
        {optionCov ? (
          <span
            className={`reply-draft-badge ${
              optionCov.passed ? "reply-draft-badge-ok" : "reply-draft-badge-fail"
            }`}
            data-testid={`reply-coverage-badge-${option.index}`}
            data-passed={optionCov.passed ? "true" : "false"}
          >
            Answers {optionCov.answered}/{optionCov.total} questions
          </span>
        ) : null}
      </div>
      {optionCov && !optionCov.passed && optionCov.unanswered.length > 0 ? (
        <div
          className="reply-draft-unanswered"
          role="status"
          data-testid={`reply-option-unanswered-${option.index}`}
        >
          <p className="reply-draft-field-label">Questions not answered</p>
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
        <span className="reply-draft-field-label">Hidden details</span>
        <ul
          className="reply-draft-placeholder-list"
          data-testid={`reply-option-placeholders-${option.index}`}
        >
          {option.placeholders.length === 0 ? (
            <li className="reply-draft-muted">No hidden details.</li>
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
          Show real details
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
            <p className="eyebrow">Saved reply Draft</p>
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
              {languageLabel(info?.effectiveLanguage ?? draft.request.language)}
              {info?.languageOverridden ? (
                <span
                  className="reply-draft-badge reply-draft-badge-warn"
                  data-testid="reply-draft-language-override"
                >
                  Language changed · incoming {languageLabel(info.incomingLanguage)}
                </span>
              ) : (
                <span className="reply-draft-muted"> · same as incoming email</span>
              )}
            </dd>
          </div>
          <div>
            <dt>Reply type</dt>
            <dd data-testid="reply-draft-type">
              {info ? info.replyType.label : draft.type}
            </dd>
          </div>
          <div>
            <dt>What is saved</dt>
            <dd className="reply-draft-muted">
              A short summary only — the incoming email text is not saved with this Draft.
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
            <p className="eyebrow">Checks</p>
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
                  : `Some questions unanswered (${coverage.answeredQuestions}/${coverage.totalQuestions} answered)`
                : "Question coverage unavailable"}
            </span>
          </div>
        </div>
        {coverage ? (
          <>
            <p className="reply-draft-muted" data-testid="reply-coverage-summary">
              {coverage.passed
                ? `Every Option answers all ${coverage.totalQuestions} questions and requests.`
                : `${coverage.answeredQuestions} of ${coverage.totalQuestions} questions and requests are answered across the Options.`}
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
                    ? `answers every question and request (${item.total})`
                    : `does not answer question${item.unanswered.length === 1 ? "" : "s"} ${item.unanswered.join(", ")}`}
                  {!item.passed
                    ? ` — ${item.unanswered
                        .map(
                          (questionIndex) =>
                            `Question ${questionIndex}: ${questionLabel(intake, questionIndex)}`,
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
            Every Option is checked against each question and request in the preview. If an answer
            is missing, the App tries up to 2 fix-and-recheck rounds before showing it.
          </p>
        )}
      </section>

      <section className="card reply-draft-card" data-testid="reply-draft-checks">
        <div className="reply-draft-section-head">
          <div>
            <p className="eyebrow">Checks</p>
            <h2>Style match, facts check, and question coverage</h2>
          </div>
          <div className="reply-draft-badges">
            <span
              className={`reply-draft-badge ${
                draft.checks.voicePassed ? "reply-draft-badge-ok" : "reply-draft-badge-fail"
              }`}
              data-testid="reply-draft-voice-summary-badge"
            >
              Style match {draft.checks.voicePassed ? "passed" : "failed"}
            </span>
            <span
              className={`reply-draft-badge ${
                draft.checks.factPassed ? "reply-draft-badge-ok" : "reply-draft-badge-fail"
              }`}
              data-testid="reply-draft-fact-summary-badge"
            >
              Facts check {draft.checks.factPassed ? "passed" : "failed"}
            </span>
            {allPassed ? (
              <span className="reply-draft-badge reply-draft-badge-ok" data-testid="reply-draft-all-checks">
                All checks passed
              </span>
            ) : null}
          </div>
        </div>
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
        <DetailsDisclosure summary="Technical details" testId="reply-draft-check-details">
          <p className="reply-draft-muted" data-testid="reply-draft-check-summary">
            {draft.checks.voiceSummary} {draft.checks.factSummary} Fix-and-recheck rounds:{" "}
            {draft.checks.fixRounds} · AI writing runs: {processCalls}
          </p>
          <p className="reply-draft-muted" data-testid="reply-draft-exemplar-ids">
            Past email example ids: {draft.exemplarIds.join(", ") || "none used"}
          </p>
        </DetailsDisclosure>
      </section>

      {draft.acceptedSuggestions.length > 0 ? (
        <section className="card reply-draft-card" data-testid="reply-accepted-suggestions">
          <div className="reply-draft-section-head">
            <div>
              <p className="eyebrow">Used in all 3 Options</p>
              <h2>Accepted suggested answers</h2>
            </div>
            <span className="reply-draft-badge">{draft.acceptedSuggestions.length}</span>
          </div>
          <ul className="reply-draft-accepted-list">
            {draft.acceptedSuggestions.map((item, index) => (
              <li key={`accepted-${index}`} dir="auto">
                <span className="reply-draft-muted">
                  {item.topic || "answer"}
                  {item.sensitivity ? ` · ${privacyHandlingLabel(item.sensitivity)}` : ""}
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
        Saved on this PC. Hidden details stay hidden until you choose Show real details.
      </p>
    </div>
  );
}
