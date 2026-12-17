import { useEffect, useState } from "react";

import type { ReplyApi } from "./replyApi";
import type { SuggestionApi } from "./suggestionApi";
import {
  MAX_PICKER_SUGGESTIONS,
  MAX_QUESTION_GROUPS,
  buildQuestionGroups,
} from "./suggestionPickerModel";
import type { PickerOption, PickerQuestionGroup } from "./suggestionPickerModel";
import type {
  AcceptedSuggestion,
  CustomSuggestionAnswer,
  ReplyQuestionSuggestionsOutcome,
  ReplyQuestionSuggestionsView,
  SuggestionAnswersOutcome,
} from "./types";

function errorMessage(error: unknown): string {
  if (typeof error === "string") {
    return error;
  }
  if (error instanceof Error) {
    return error.message;
  }
  return String(error);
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

function plainProvenance(description: string): string {
  return description
    .split(" · ")
    .filter((part) => part !== "LOW")
    .map((part) => {
      switch (part) {
        case "MASKED placeholder only":
          return "Hidden detail only";
        case "same recipient":
          return "Used for this relationship";
        case "from other recipients":
          return "Used with other relationships";
        default:
          return part;
      }
    })
    .join(" · ");
}

function rejectionReasonLabel(reason: string): string {
  return reason === "never_store" ? "never save" : reason;
}

function dedupeAccepted(items: AcceptedSuggestion[]): AcceptedSuggestion[] {
  const result: AcceptedSuggestion[] = [];
  for (const item of items) {
    if (
      !result.some(
        (existing) =>
          (existing.entryId ?? "") === (item.entryId ?? "") &&
          (existing.topic ?? "") === (item.topic ?? "") &&
          existing.value === item.value,
      )
    ) {
      result.push(item);
    }
  }
  return result;
}

export interface ReplyQuestionSuggestionsProps {
  api: ReplyApi;
  suggestionApi: SuggestionApi;
  languageOverride: string;
  effectiveLanguage: string;
  recipient: string;
  acceptedSuggestions: AcceptedSuggestion[];
  onAcceptedChange: (items: AcceptedSuggestion[]) => void;
}

export default function ReplyQuestionSuggestions({
  api,
  suggestionApi,
  languageOverride,
  effectiveLanguage,
  recipient,
  acceptedSuggestions,
  onAcceptedChange,
}: ReplyQuestionSuggestionsProps) {
  const [loading, setLoading] = useState(false);
  const [outcome, setOutcome] = useState<ReplyQuestionSuggestionsOutcome | null>(null);
  const [requestError, setRequestError] = useState<string | null>(null);
  const [selected, setSelected] = useState<Record<string, string[]>>({});
  const [customAnswers, setCustomAnswers] = useState<Record<string, string>>({});
  const [applying, setApplying] = useState(false);
  const [applyOutcome, setApplyOutcome] = useState<SuggestionAnswersOutcome | null>(null);
  const [applyError, setApplyError] = useState<string | null>(null);

  useEffect(() => {
    setOutcome(null);
    setRequestError(null);
    setSelected({});
    setCustomAnswers({});
    setApplyOutcome(null);
    setApplyError(null);
  }, [languageOverride, effectiveLanguage, recipient]);

  const view: ReplyQuestionSuggestionsView | null =
    outcome?.status === "suggested" ? outcome.view : null;

  const questionGroups: Array<{
    questionIndex: number;
    groups: PickerQuestionGroup[];
  }> = view
    ? view.questions.map((question) => ({
        questionIndex: question.index,
        groups: buildQuestionGroups(
          question.suggestions,
          MAX_PICKER_SUGGESTIONS,
          MAX_QUESTION_GROUPS,
        ),
      }))
    : [];

  const selectedOptions: PickerOption[] = [];
  const customList: CustomSuggestionAnswer[] = [];
  for (const entry of questionGroups) {
    for (const group of entry.groups) {
      const key = `${entry.questionIndex}:${group.id}`;
      for (const optionId of selected[key] ?? []) {
        const found = group.options.find((option) => option.id === optionId);
        if (found) {
          selectedOptions.push(found);
        }
      }
      const text = (customAnswers[key] ?? "").trim();
      if (text.length > 0) {
        customList.push({ topic: group.topic, text });
      }
    }
    const question = view?.questions.find((item) => item.index === entry.questionIndex);
    if (question && entry.groups.length === 0 && question.needsFact) {
      const key = `${entry.questionIndex}:custom`;
      const text = (customAnswers[key] ?? "").trim();
      if (text.length > 0) {
        customList.push({ topic: `question_${entry.questionIndex}`, text });
      }
    }
  }
  const canApply = selectedOptions.length > 0 || customList.length > 0;

  async function handleFind() {
    setLoading(true);
    setRequestError(null);
    setApplyOutcome(null);
    setApplyError(null);
    try {
      const result = await api.previewQuestionSuggestions(languageOverride || null);
      setOutcome(result);
      setSelected({});
      setCustomAnswers({});
    } catch (error: unknown) {
      setRequestError(errorMessage(error));
    } finally {
      setLoading(false);
    }
  }

  function toggleOption(questionIndex: number, group: PickerQuestionGroup, optionId: string) {
    const key = `${questionIndex}:${group.id}`;
    setSelected((current) => {
      const existing = current[key] ?? [];
      if (group.multiSelect) {
        return {
          ...current,
          [key]: existing.includes(optionId)
            ? existing.filter((item) => item !== optionId)
            : [...existing, optionId],
        };
      }
      return { ...current, [key]: [optionId] };
    });
  }

  function setCustom(key: string, value: string) {
    setCustomAnswers((current) => ({ ...current, [key]: value }));
  }

  async function handleApply() {
    if (!canApply) {
      return;
    }
    setApplying(true);
    setApplyOutcome(null);
    setApplyError(null);
    try {
      const result = await suggestionApi.applyAnswers({
        language: effectiveLanguage,
        recipient,
        selected: selectedOptions.map((option) => option.accepted),
        custom: customList,
      });
      setApplyOutcome(result);
      if (result.status === "applied") {
        onAcceptedChange(
          dedupeAccepted([...acceptedSuggestions, ...result.acceptedSuggestions]),
        );
        setSelected({});
        setCustomAnswers({});
      }
    } catch (error: unknown) {
      setApplyError(errorMessage(error));
    } finally {
      setApplying(false);
    }
  }

  return (
    <section
      className="reply-question-suggestions"
      data-testid="reply-question-suggestions"
      aria-labelledby="reply-question-suggestions-title"
    >
      <div className="reply-draft-section-head">
        <div>
          <p className="eyebrow">Suggested answers</p>
          <h3 id="reply-question-suggestions-title">Suggested answers for each question or request</h3>
          <p className="reply-draft-muted">
            Some questions need a real detail from you. Suggested answers come from your saved
            answers: visible answers show how often they were used before, and hidden answers stay
            as hidden details and are only reused for the same relationship. You can always type
            your own answer. Accepted answers are used in all 3 reply Options and checked for
            facts.
          </p>
        </div>
        <button
          type="button"
          className="secondary-button"
          data-testid="reply-suggestions-find"
          onClick={() => void handleFind()}
          disabled={loading}
          aria-busy={loading}
        >
          {loading ? "Finding suggested answers…" : "Find suggested answers"}
        </button>
      </div>

      {loading ? (
        <p className="reply-draft-muted" role="status" data-testid="reply-suggestions-loading">
          Looking up saved answers for each question…
        </p>
      ) : null}

      {requestError ? (
        <section
          className="card result-card result-failure"
          role="alert"
          data-testid="reply-suggestions-request-error"
        >
          <h4>Suggested answers could not load</h4>
          <p className="failure-message">{requestError}</p>
        </section>
      ) : null}
      {outcome?.status === "invalid" ? (
        <p className="reply-draft-invalid" role="alert" data-testid="reply-suggestions-invalid">
          {outcome.field}: {outcome.message}
        </p>
      ) : null}
      {outcome?.status === "failure" ? (
        <section
          className="card result-card result-failure"
          role="alert"
          data-testid="reply-suggestions-error"
          data-error-code={outcome.code}
        >
          <h4>{outcome.title}</h4>
          <p className="failure-message">{outcome.message}</p>
          <p className="action-note">{outcome.hint}</p>
        </section>
      ) : null}

      {view ? (
        <div className="reply-question-suggestions-view" data-testid="reply-suggestions-view">
          {view.note ? (
            <p className="reply-draft-muted" data-testid="reply-suggestions-note">
              {view.note}
            </p>
          ) : null}
          {view.questions.length === 0 ? (
            <p className="reply-draft-muted" data-testid="reply-suggestions-empty">
              No questions or requests were found in the incoming email.
            </p>
          ) : (
            <div className="reply-question-list">
              {view.questions.map((question) => {
                const entry = questionGroups.find(
                  (item) => item.questionIndex === question.index,
                );
                const groups = entry?.groups ?? [];
                return (
                  <fieldset
                    key={question.index}
                    className="reply-question-card"
                    data-testid={`reply-question-${question.index}`}
                    data-needs-fact={question.needsFact ? "true" : "false"}
                  >
                    <legend>Question {question.index}</legend>
                    <p
                      className="reply-question-text"
                      dir="auto"
                      data-testid={`reply-question-text-${question.index}`}
                    >
                      {question.text}
                    </p>
                    <span
                      className={`reply-draft-badge ${
                        question.needsFact ? "reply-draft-badge-warn" : "reply-draft-badge-ok"
                      }`}
                      data-testid={`reply-question-needs-fact-${question.index}`}
                    >
                      {question.needsFact
                        ? "Needs a real detail from you"
                        : "No real detail needed"}
                    </span>
                    {question.historyLine ? (
                      <p
                        className="reply-question-history"
                        dir="auto"
                        data-testid={`reply-question-history-${question.index}`}
                      >
                        {question.historyLine}
                      </p>
                    ) : null}
                    {question.note ? (
                      <p
                        className="reply-draft-muted"
                        data-testid={`reply-question-note-${question.index}`}
                      >
                        {question.note}
                      </p>
                    ) : null}
                    {groups.map((group) => {
                      const stateKey = `${question.index}:${group.id}`;
                      return (
                        <div
                          key={group.id}
                          className="reply-question-group"
                          data-testid={`reply-group-${question.index}-${group.topic}`}
                        >
                          <p className="reply-draft-field-label">{group.topicLabel}</p>
                          {group.changeNotes.map((note, noteIndex) => (
                            <p
                              key={`${stateKey}-change-${noteIndex}`}
                              className="reply-question-change-note"
                              data-testid={`reply-change-${question.index}-${group.topic}-${noteIndex}`}
                            >
                              {note}
                            </p>
                          ))}
                          <ul className="reply-question-options">
                            {group.options.map((option, optionIndex) => {
                              const inputId = `reply-suggestion-${question.index}-${group.id}-${optionIndex}`;
                              const checked = (selected[stateKey] ?? []).includes(option.id);
                              return (
                                <li key={option.id}>
                                  <label
                                    className="reply-question-option"
                                    htmlFor={inputId}
                                    data-testid={`reply-suggestion-option-${question.index}-${group.topic}-${optionIndex}`}
                                  >
                                    <input
                                      id={inputId}
                                      type={group.multiSelect ? "checkbox" : "radio"}
                                      name={`reply-group-${question.index}-${group.id}`}
                                      value={option.id}
                                      checked={checked}
                                      onChange={() =>
                                        toggleOption(question.index, group, option.id)
                                      }
                                      disabled={applying}
                                    />
                                    <span className="reply-question-option-copy">
                                      <span
                                        className="reply-question-option-value"
                                        dir="auto"
                                      >
                                        {option.value}
                                      </span>
                                      <span
                                        className="reply-question-option-description"
                                        data-testid={`reply-suggestion-description-${question.index}-${group.topic}-${optionIndex}`}
                                      >
                                        {plainProvenance(option.description)}
                                      </span>
                                      <span className="reply-draft-badges">
                                        <span
                                          className={`reply-draft-badge ${
                                            option.sensitivity === "MASKED"
                                              ? "reply-draft-badge-warn"
                                              : "reply-draft-badge-ok"
                                          }`}
                                        >
                                          {privacyHandlingLabel(option.sensitivity)}
                                        </span>
                                        {option.fromOtherRecipients ? (
                                          <span className="reply-draft-badge">
                                            Other relationships
                                          </span>
                                        ) : null}
                                        {option.outdated ? (
                                          <span className="reply-draft-badge reply-draft-badge-warn">
                                            may be outdated
                                          </span>
                                        ) : null}
                                        {option.changed ? (
                                          <span className="reply-draft-badge">changed</span>
                                        ) : null}
                                      </span>
                                    </span>
                                  </label>
                                </li>
                              );
                            })}
                          </ul>
                          <label
                            className="reply-question-custom"
                            htmlFor={`reply-custom-${question.index}-${group.id}`}
                          >
                            <span>Custom answer</span>
                            <input
                              id={`reply-custom-${question.index}-${group.id}`}
                              data-testid={`reply-custom-${question.index}-${group.topic}`}
                              type="text"
                              value={customAnswers[stateKey] ?? ""}
                              placeholder={`Type your own answer for ${group.topicLabel}`}
                              onChange={(event) => setCustom(stateKey, event.target.value)}
                              disabled={applying}
                            />
                          </label>
                        </div>
                      );
                    })}
                    {question.needsFact && groups.length === 0 ? (
                      <label
                        className="reply-question-custom"
                        htmlFor={`reply-custom-question-${question.index}`}
                      >
                        <span>Custom answer for this question</span>
                        <input
                          id={`reply-custom-question-${question.index}`}
                          data-testid={`reply-custom-question-${question.index}`}
                          type="text"
                          value={customAnswers[`${question.index}:custom`] ?? ""}
                          placeholder="Type the real detail for this question"
                          onChange={(event) =>
                            setCustom(`${question.index}:custom`, event.target.value)
                          }
                          disabled={applying}
                        />
                      </label>
                    ) : null}
                  </fieldset>
                );
              })}
            </div>
          )}

          <div className="reply-question-actions">
            <button
              type="button"
              className="primary-button"
              data-testid="reply-suggestions-apply"
              onClick={() => void handleApply()}
              disabled={applying || !canApply}
              aria-busy={applying}
            >
              {applying ? "Saving answers…" : "Apply answers"}
            </button>
            <span className="reply-draft-muted">
              {acceptedSuggestions.length} accepted answer(s) will be used in all 3 reply Options
              and checked for facts. Custom answers are hidden and checked on this PC; answers
              marked Never save (such as IBANs, card numbers, IDs, and passwords) are not saved.
            </span>
          </div>

          {applyError ? (
            <section
              className="card result-card result-failure"
              role="alert"
              data-testid="reply-suggestions-apply-request-error"
            >
              <h4>Answers could not be applied</h4>
              <p className="failure-message">{applyError}</p>
            </section>
          ) : null}
          {applyOutcome?.status === "invalid" ? (
            <p
              className="reply-draft-invalid"
              role="alert"
              data-testid="reply-suggestions-apply-invalid"
            >
              {applyOutcome.field}: {applyOutcome.message}
            </p>
          ) : null}
          {applyOutcome?.status === "failure" ? (
            <section
              className="card result-card result-failure"
              role="alert"
              data-testid="reply-suggestions-apply-error"
              data-error-code={applyOutcome.code}
            >
              <h4>{applyOutcome.title}</h4>
              <p className="failure-message">{applyOutcome.message}</p>
              <p className="action-note">{applyOutcome.hint}</p>
            </section>
          ) : null}
          {applyOutcome?.status === "applied" ? (
            <div
              className="reply-suggestions-applied"
              role="status"
              data-testid="reply-suggestions-applied"
            >
              <p>
                Applied {applyOutcome.acceptedSuggestions.length} answer(s). They will be used in all
                3 reply Options and checked for facts.
              </p>
              {applyOutcome.rejected.length > 0 ? (
                <p
                  className="reply-draft-invalid"
                  data-testid="reply-suggestions-rejected"
                >
                  {applyOutcome.rejected.length} custom answer(s) were not saved:{" "}
                  {applyOutcome.rejected
                    .map((item) => `${item.topic} (${rejectionReasonLabel(item.reason)})`)
                    .join(", ")}
                  . Answers marked Never save are never saved.
                </p>
              ) : null}
              {acceptedSuggestions.length > 0 ? (
                <p className="reply-draft-muted" data-testid="reply-suggestions-accepted-count">
                  {acceptedSuggestions.length} answer(s) attached to this reply.
                </p>
              ) : null}
            </div>
          ) : null}
        </div>
      ) : null}
    </section>
  );
}
