import { invoke } from "@tauri-apps/api/core";

import type {
  DraftSnapshot,
  ReplyDraftInput,
  ReplyDraftOutcome,
  ReplyOutcome,
  ReplyQuestionSuggestionsOutcome,
} from "./types";

/**
 * Small adapter around the Stage 7 reply workflow (intake analysis, persisted
 * reply drafts, Draft reply generation, and per-question Suggestion preview).
 * Components take a ReplyApi object so Vitest tests can inject outcomes
 * without Tauri.
 */
export interface ReplyApi {
  getIntake(): Promise<ReplyOutcome>;
  submitIncoming(text: string): Promise<ReplyOutcome>;
  getDraftSnapshot(): Promise<DraftSnapshot>;
  generateReplyDraft(input: ReplyDraftInput): Promise<ReplyDraftOutcome>;
  previewQuestionSuggestions(
    language: string | null,
  ): Promise<ReplyQuestionSuggestionsOutcome>;
}

export const tauriReplyApi: ReplyApi = {
  getIntake: () => invoke<ReplyOutcome>("get_reply_intake"),
  submitIncoming: (text) => invoke<ReplyOutcome>("submit_reply", { text }),
  getDraftSnapshot: () => invoke<DraftSnapshot>("get_draft_snapshot"),
  generateReplyDraft: (input) =>
    invoke<ReplyDraftOutcome>("generate_reply_draft", { input }),
  previewQuestionSuggestions: (language) =>
    invoke<ReplyQuestionSuggestionsOutcome>("preview_reply_question_suggestions", {
      language,
    }),
};
