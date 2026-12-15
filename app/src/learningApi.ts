import { invoke } from "@tauri-apps/api/core";

import type {
  LearningEditInput,
  LearningFinalInput,
  LearningOutcome,
  LearningPickInput,
} from "./types";

/**
 * Adapter around the Stage 8 learning workflow (Pick / Edit / Final). Components
 * take a LearningApi object so Vitest tests can inject outcomes without Tauri.
 */
export interface LearningApi {
  pick(input: LearningPickInput): Promise<LearningOutcome>;
  edit(input: LearningEditInput): Promise<LearningOutcome>;
  finalize(input: LearningFinalInput): Promise<LearningOutcome>;
}

export const tauriLearningApi: LearningApi = {
  pick: (input) => invoke<LearningOutcome>("pick_draft_option", { input }),
  edit: (input) => invoke<LearningOutcome>("apply_draft_edit", { input }),
  finalize: (input) => invoke<LearningOutcome>("finalize_draft", { input }),
};
