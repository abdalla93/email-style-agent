import { invoke } from "@tauri-apps/api/core";

import type {
  DraftSuggestionsOutcome,
  SuggestionAnswersInput,
  SuggestionAnswersOutcome,
} from "./types";

/**
 * Small adapter around the Stage 6 suggestion picker workflow. Components take
 * a SuggestionApi object so Vitest tests can inject outcomes without Tauri.
 */
export interface SuggestionApi {
  getSuggestions(
    language: string,
    recipient: string,
    context: string,
  ): Promise<DraftSuggestionsOutcome>;
  applyAnswers(input: SuggestionAnswersInput): Promise<SuggestionAnswersOutcome>;
}

export const tauriSuggestionApi: SuggestionApi = {
  getSuggestions: (language, recipient, context) =>
    invoke<DraftSuggestionsOutcome>("preview_draft_suggestions", {
      language,
      recipient,
      context,
    }),
  applyAnswers: (input) =>
    invoke<SuggestionAnswersOutcome>("apply_draft_suggestion_answers", { input }),
};
