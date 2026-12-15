import { invoke } from "@tauri-apps/api/core";

import type {
  AnswerBankOutcome,
  AnswerBankSnapshot,
  SuggestionOutcome,
} from "./types";

/**
 * Small adapter around the Stage 4 Answer Bank workflow (extraction, class
 * editor facts migration, and optional suggestion preview). Components take
 * an AnswerBankApi object so Vitest tests can inject snapshots/outcomes
 * without Tauri.
 */
export interface AnswerBankApi {
  getSnapshot(): Promise<AnswerBankSnapshot>;
  extract(): Promise<AnswerBankOutcome>;
  setSensitivity(entryId: string, sensitivity: "LOW" | "MASKED"): Promise<AnswerBankOutcome>;
  previewSuggestions(
    lang: string,
    query: string,
    recipient: string,
    k?: number,
  ): Promise<SuggestionOutcome>;
}

export const tauriAnswerBankApi: AnswerBankApi = {
  getSnapshot: () => invoke<AnswerBankSnapshot>("get_answer_bank_snapshot"),
  extract: () => invoke<AnswerBankOutcome>("run_answer_bank_extraction"),
  setSensitivity: (entryId, sensitivity) =>
    invoke<AnswerBankOutcome>("set_answer_bank_sensitivity", { entryId, sensitivity }),
  previewSuggestions: (lang, query, recipient, k = 5) =>
    invoke<SuggestionOutcome>("preview_answer_suggestions", { lang, query, recipient, k }),
};
