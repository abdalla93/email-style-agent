import { invoke } from "@tauri-apps/api/core";

import type {
  DraftSuggestionsOutcome,
  SuggestionFeedbackInput,
  SuggestionFeedbackOutcome,
} from "./types";

/**
 * Adapter around the Stage 8 suggestion feedback workflow: previews Safe Zone
 * suggestions (reusing the ticket 15 flow) and records accept/reject/change
 * feedback against the Answer Bank.
 */
export interface SuggestionFeedbackApi {
  preview(
    language: string,
    recipient: string,
    context: string,
  ): Promise<DraftSuggestionsOutcome>;
  record(input: SuggestionFeedbackInput): Promise<SuggestionFeedbackOutcome>;
}

export const tauriSuggestionFeedbackApi: SuggestionFeedbackApi = {
  preview: (language, recipient, context) =>
    invoke<DraftSuggestionsOutcome>("preview_draft_suggestions", {
      language,
      recipient,
      context,
    }),
  record: (input) =>
    invoke<SuggestionFeedbackOutcome>("record_suggestion_feedback", { input }),
};
