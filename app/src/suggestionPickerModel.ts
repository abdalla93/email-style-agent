import type { AcceptedSuggestion, AnswerSuggestionView } from "./types";

export const MAX_PICKER_SUGGESTIONS = 5;
export const MAX_QUESTION_GROUPS = 3;

// Scalar facts are mutually exclusive alternatives (radio). Pattern-level
// topics (policies, reasons, commitments, availability, payment terms) can
// legitimately include more than one accepted answer (multi-select).
const SCALAR_TOPICS = new Set([
  "durations",
  "relative_dates",
  "deadlines",
  "quotes_prices",
  "quantities",
  "contacts",
]);

export interface PickerOption {
  id: string;
  entryId: string;
  topic: string;
  topicLabel: string;
  value: string;
  sensitivity: string;
  description: string;
  accepted: AcceptedSuggestion;
  outdated: boolean;
  changed: boolean;
  changeNote: string | null;
  sourceLabel: string;
  fromOtherRecipients: boolean;
}

export interface PickerQuestionGroup {
  id: string;
  topic: string;
  topicLabel: string;
  multiSelect: boolean;
  options: PickerOption[];
  changeNotes: string[];
}

function formatDate(value: string): string {
  if (!value) {
    return "unknown date";
  }
  return value.replace("T", " ").replace("+00:00", " UTC").replace("Z", " UTC");
}

export function provenanceDescription(
  suggestion: AnswerSuggestionView,
  value: AnswerSuggestionView["values"][number],
): string {
  const parts: string[] = [];
  if (suggestion.sensitivity === "MASKED") {
    parts.push("MASKED placeholder only");
  } else {
    parts.push("LOW");
  }
  if (suggestion.sensitivity === "LOW") {
    parts.push(`Used ${value.count}×`);
  } else {
    parts.push(`Seen ${value.count}×`);
  }
  parts.push(`Last used ${formatDate(value.lastUsed)}`);
  parts.push(
    suggestion.fromOtherRecipients ? "from other recipients" : "same recipient",
  );
  if (suggestion.recipientCategories.length > 0) {
    parts.push(suggestion.recipientCategories.join(", "));
  }
  if (value.outdated || suggestion.outdated) {
    parts.push("may be outdated");
  }
  return parts.join(" · ");
}

/**
 * Turn up to 5 Suggestions into at most 3 question groups (one per topic) with
 * value-level options. Total options are capped at 5; LOW/MASKED rules come
 * from the engine and are rendered as-is (MASKED values are placeholders only).
 */
export function buildQuestionGroups(
  suggestions: AnswerSuggestionView[],
  maxSuggestions: number = MAX_PICKER_SUGGESTIONS,
  maxGroups: number = MAX_QUESTION_GROUPS,
): PickerQuestionGroup[] {
  const groups: PickerQuestionGroup[] = [];
  const byTopic = new Map<string, PickerQuestionGroup>();
  let optionCount = 0;

  for (const suggestion of suggestions) {
    if (optionCount >= maxSuggestions) {
      break;
    }
    if (!byTopic.has(suggestion.topic) && groups.length >= maxGroups) {
      continue;
    }
    for (const value of suggestion.values) {
      if (optionCount >= maxSuggestions) {
        break;
      }
      let group = byTopic.get(suggestion.topic);
      if (!group) {
        const multiSelect = !SCALAR_TOPICS.has(suggestion.topic);
        group = {
          id: `group-${suggestion.topic}`,
          topic: suggestion.topic,
          topicLabel: suggestion.topicLabel || suggestion.topic,
          multiSelect,
          options: [],
          changeNotes: [],
        };
        byTopic.set(suggestion.topic, group);
        groups.push(group);
      }
      if (
        suggestion.changeNote &&
        !group.changeNotes.includes(suggestion.changeNote)
      ) {
        group.changeNotes.push(suggestion.changeNote);
      }
      const optionId = `${suggestion.entryId}::${value.value}`;
      if (group.options.some((existing) => existing.id === optionId)) {
        continue;
      }
      group.options.push({
        id: optionId,
        entryId: suggestion.entryId,
        topic: suggestion.topic,
        topicLabel: group.topicLabel,
        value: value.value,
        sensitivity: suggestion.sensitivity,
        description: provenanceDescription(suggestion, value),
        accepted: {
          entryId: suggestion.entryId,
          topic: suggestion.topic,
          value: value.value,
          source: suggestion.source,
          sensitivity: suggestion.sensitivity,
        },
        outdated: value.outdated || suggestion.outdated,
        changed: suggestion.changed,
        changeNote: suggestion.changeNote,
        sourceLabel: suggestion.fromOtherRecipients
          ? "from other recipients"
          : "same recipient",
        fromOtherRecipients: suggestion.fromOtherRecipients,
      });
      optionCount += 1;
    }
  }
  return groups;
}
