import { useEffect, useState } from "react";

import type { DraftSuggestionSeam } from "./DraftScreen";
import { tauriSuggestionApi } from "./suggestionApi";
import type { SuggestionApi } from "./suggestionApi";
import {
  MAX_PICKER_SUGGESTIONS,
  MAX_QUESTION_GROUPS,
  buildQuestionGroups,
} from "./suggestionPickerModel";
import type { PickerOption, PickerQuestionGroup } from "./suggestionPickerModel";
import type {
  DraftSuggestionsOutcome,
  SuggestionAnswersOutcome,
} from "./types";
import "./suggestionPicker.css";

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

export interface SuggestionPickerProps {
  seam: DraftSuggestionSeam;
  api?: SuggestionApi;
}

export default function SuggestionPicker({
  seam,
  api = tauriSuggestionApi,
}: SuggestionPickerProps) {
  const { language, recipient, context, acceptedSuggestions, setAcceptedSuggestions } =
    seam;
  const [loading, setLoading] = useState(false);
  const [outcome, setOutcome] = useState<DraftSuggestionsOutcome | null>(null);
  const [requestError, setRequestError] = useState<string | null>(null);
  const [selected, setSelected] = useState<Record<string, string[]>>({});
  const [customAnswers, setCustomAnswers] = useState<Record<string, string>>({});
  const [applying, setApplying] = useState(false);
  const [applyOutcome, setApplyOutcome] = useState<SuggestionAnswersOutcome | null>(
    null,
  );
  const [applyError, setApplyError] = useState<string | null>(null);

  useEffect(() => {
    setOutcome(null);
    setRequestError(null);
    setSelected({});
    setCustomAnswers({});
    setApplyOutcome(null);
    setApplyError(null);
  }, [language, recipient, context]);

  const view = outcome?.status === "suggested" ? outcome.view : null;
  const groups: PickerQuestionGroup[] = view
    ? buildQuestionGroups(
        view.suggestions,
        MAX_PICKER_SUGGESTIONS,
        MAX_QUESTION_GROUPS,
      )
    : [];

  const selectedOptions: PickerOption[] = groups.flatMap((group) =>
    (selected[group.id] ?? [])
      .map((optionId) => group.options.find((option) => option.id === optionId))
      .filter((option): option is PickerOption => Boolean(option)),
  );
  const customList = groups
    .map((group) => ({
      topic: group.topic,
      text: (customAnswers[group.id] ?? "").trim(),
    }))
    .filter((item) => item.text.length > 0);
  const canApply = selectedOptions.length > 0 || customList.length > 0;
  const canFind =
    !loading && language.trim().length > 0 && recipient.trim().length > 0 && context.trim().length > 0;

  async function handleFind() {
    setLoading(true);
    setRequestError(null);
    setApplyOutcome(null);
    setApplyError(null);
    try {
      const result = await api.getSuggestions(language, recipient, context);
      setOutcome(result);
      setSelected({});
      setCustomAnswers({});
    } catch (error: unknown) {
      setRequestError(errorMessage(error));
    } finally {
      setLoading(false);
    }
  }

  function handleSelect(group: PickerQuestionGroup, optionId: string) {
    setSelected((current) => {
      const existing = current[group.id] ?? [];
      if (group.multiSelect) {
        const next = existing.includes(optionId)
          ? existing.filter((item) => item !== optionId)
          : [...existing, optionId];
        return { ...current, [group.id]: next };
      }
      return { ...current, [group.id]: [optionId] };
    });
  }

  function handleCustomChange(groupId: string, value: string) {
    setCustomAnswers((current) => ({ ...current, [groupId]: value }));
  }

  async function handleApply() {
    if (!canApply) {
      return;
    }
    setApplying(true);
    setApplyOutcome(null);
    setApplyError(null);
    try {
      const result = await api.applyAnswers({
        language,
        recipient,
        selected: selectedOptions.map((option) => option.accepted),
        custom: customList,
      });
      setApplyOutcome(result);
      if (result.status === "applied") {
        setAcceptedSuggestions(result.acceptedSuggestions);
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
      className="suggestion-picker"
      data-testid="suggestion-picker"
      aria-labelledby="suggestion-picker-title"
    >
      <div className="suggestion-picker-head">
        <div>
          <p className="eyebrow">Suggested answers</p>
          <h3 id="suggestion-picker-title">Suggested answers for missing details</h3>
          <p className="suggestion-muted">
            Up to {MAX_PICKER_SUGGESTIONS} suggested answers for details the email
            does not include yet, shown in at most {MAX_QUESTION_GROUPS} questions.
            Visible answers show how often they were used; hidden answers stay as
            hidden details and are never reused for another relationship. Every
            question also accepts your own answer.
          </p>
        </div>
        <button
          type="button"
          className="secondary-button"
          data-testid="suggestion-find"
          onClick={() => void handleFind()}
          disabled={!canFind}
          aria-busy={loading}
        >
          {loading ? "Finding suggested answers…" : "Find suggested answers"}
        </button>
      </div>

      {!recipient.trim() || !context.trim() ? (
        <p className="suggestion-muted" data-testid="suggestion-find-hint">
          Enter a relationship and what the email should say to look up suggested
          answers.
        </p>
      ) : null}

      {requestError ? (
        <section
          className="card result-card result-failure"
          role="alert"
          data-testid="suggestion-request-error"
        >
          <h4>Suggested answers could not load</h4>
          <p className="failure-message">{requestError}</p>
        </section>
      ) : null}

      {outcome?.status === "invalid" ? (
        <p className="suggestion-invalid" role="alert" data-testid="suggestion-invalid">
          {outcome.field}: {outcome.message}
        </p>
      ) : null}

      {outcome?.status === "failure" ? (
        <section
          className="card result-card result-failure"
          role="alert"
          data-testid="suggestion-error"
          data-error-code={outcome.code}
        >
          <h4>{outcome.title}</h4>
          <p className="failure-message">{outcome.message}</p>
          <p className="action-note">{outcome.hint}</p>
        </section>
      ) : null}

      {view ? (
        <div className="suggestion-result" data-testid="suggestion-result">
          {view.historyLine ? (
            <p
              className="suggestion-history"
              data-testid="suggestion-history-line"
              dir="auto"
            >
              {view.historyLine}
            </p>
          ) : null}
          {view.note ? (
            <p className="suggestion-muted" data-testid="suggestion-note">
              {view.note}
            </p>
          ) : null}
          {groups.length === 0 ? (
            <p className="suggestion-muted" data-testid="suggestion-empty">
              No suggested answers for the missing details in this email.
            </p>
          ) : (
            <>
              <div className="suggestion-groups">
                {groups.map((group) => (
                  <fieldset
                    key={group.id}
                    className="suggestion-group"
                    data-testid={`suggestion-group-${group.topic}`}
                    data-multiselect={group.multiSelect ? "true" : "false"}
                  >
                    <legend>{group.topicLabel}</legend>
                    <p className="suggestion-muted">
                      {group.multiSelect
                        ? "Select all that apply"
                        : "Choose one option"}
                    </p>
                    {group.changeNotes.map((note, index) => (
                      <p
                        key={`${group.id}-change-${index}`}
                        className="suggestion-change-note"
                        data-testid={`suggestion-change-${group.topic}-${index}`}
                      >
                        {note}
                      </p>
                    ))}
                    <ul className="suggestion-options">
                      {group.options.map((option, optionIndex) => {
                        const checked = (selected[group.id] ?? []).includes(
                          option.id,
                        );
                        const inputId = `suggestion-${group.id}-${optionIndex}`;
                        return (
                          <li key={option.id}>
                            <label
                              className="suggestion-option"
                              htmlFor={inputId}
                              data-testid={`suggestion-option-${group.topic}-${optionIndex}`}
                            >
                              <input
                                id={inputId}
                                type={group.multiSelect ? "checkbox" : "radio"}
                                name={group.id}
                                value={option.id}
                                checked={checked}
                                onChange={() => handleSelect(group, option.id)}
                                disabled={applying}
                              />
                              <span className="suggestion-option-copy">
                                <span
                                  className="suggestion-option-value"
                                  dir="auto"
                                >
                                  {option.value}
                                </span>
                                <span
                                  className="suggestion-option-description"
                                  data-testid={`suggestion-option-description-${group.topic}-${optionIndex}`}
                                >
                                  {plainProvenance(option.description)}
                                </span>
                                <span className="suggestion-badges">
                                  <span
                                    className={`suggestion-badge ${
                                      option.sensitivity === "MASKED"
                                        ? "suggestion-badge-masked"
                                        : "suggestion-badge-low"
                                    }`}
                                  >
                                    {privacyHandlingLabel(option.sensitivity)}
                                  </span>
                                  {option.fromOtherRecipients ? (
                                    <span
                                      className="suggestion-badge suggestion-badge-other"
                                      data-testid={`suggestion-other-${group.topic}-${optionIndex}`}
                                    >
                                      Other relationships
                                    </span>
                                  ) : null}
                                  {option.outdated ? (
                                    <span
                                      className="suggestion-badge suggestion-badge-outdated"
                                      data-testid={`suggestion-outdated-${group.topic}-${optionIndex}`}
                                    >
                                      may be outdated
                                    </span>
                                  ) : null}
                                </span>
                              </span>
                            </label>
                          </li>
                        );
                      })}
                    </ul>
                    <label
                      className="suggestion-custom"
                      htmlFor={`suggestion-custom-${group.id}`}
                    >
                      <span>Custom answer</span>
                      <input
                        id={`suggestion-custom-${group.id}`}
                        data-testid={`suggestion-custom-${group.topic}`}
                        type="text"
                        value={customAnswers[group.id] ?? ""}
                        placeholder={`Type your own answer for ${group.topicLabel}`}
                        onChange={(event) =>
                          handleCustomChange(group.id, event.target.value)
                        }
                        disabled={applying}
                      />
                    </label>
                  </fieldset>
                ))}
              </div>
              <div className="suggestion-actions">
                <button
                  type="button"
                  className="primary-button"
                  data-testid="suggestion-apply"
                  onClick={() => void handleApply()}
                  disabled={applying || !canApply}
                  aria-busy={applying}
                >
                  {applying ? "Saving answers…" : "Apply answers"}
                </button>
                <span className="suggestion-muted">
                  Accepted and custom answers are sent with the email details for all 3
                  Options. Custom answers are hidden and checked on this PC before
                  saving; hidden real details stay on this PC.
                </span>
              </div>
            </>
          )}
        </div>
      ) : null}

      {applyError ? (
        <section
          className="card result-card result-failure"
          role="alert"
          data-testid="suggestion-apply-request-error"
        >
          <h4>Answers could not be applied</h4>
          <p className="failure-message">{applyError}</p>
        </section>
      ) : null}

      {applyOutcome?.status === "invalid" ? (
        <p
          className="suggestion-invalid"
          role="alert"
          data-testid="suggestion-apply-invalid"
        >
          {applyOutcome.field}: {applyOutcome.message}
        </p>
      ) : null}

      {applyOutcome?.status === "failure" ? (
        <section
          className="card result-card result-failure"
          role="alert"
          data-testid="suggestion-apply-error"
          data-error-code={applyOutcome.code}
        >
          <h4>{applyOutcome.title}</h4>
          <p className="failure-message">{applyOutcome.message}</p>
          <p className="action-note">{applyOutcome.hint}</p>
        </section>
      ) : null}

      {applyOutcome?.status === "applied" ? (
        <div
          className="suggestion-applied"
          role="status"
          data-testid="suggestion-applied"
        >
          <p>
            Applied {applyOutcome.acceptedSuggestions.length} answer(s). They will be
            used in all 3 Options.
          </p>
          {applyOutcome.rejected.length > 0 ? (
            <p data-testid="suggestion-rejected" className="suggestion-rejected">
              {applyOutcome.rejected.length} custom answer(s) were not saved:{" "}
              {applyOutcome.rejected
                .map((item) => `${item.topic} (${rejectionReasonLabel(item.reason)})`)
                .join(", ")}
              . Answers marked Never save (such as IBANs, card numbers, IDs, and
              passwords) are never saved.
            </p>
          ) : null}
          {acceptedSuggestions.length > 0 ? (
            <p className="suggestion-muted" data-testid="suggestion-accepted-count">
              {acceptedSuggestions.length} answer(s) attached to the email details.
            </p>
          ) : null}
        </div>
      ) : null}
    </section>
  );
}
