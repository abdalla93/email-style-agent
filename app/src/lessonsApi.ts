import { invoke } from "@tauri-apps/api/core";

import type {
  LessonConfirmInput,
  LessonConfirmOutcome,
  LessonsSnapshotOutcome,
} from "./types";

/**
 * Adapter around the Stage 8 Lessons workflow (view + confirmation questions).
 * Components take a LessonsApi object so Vitest tests can inject outcomes.
 */
export interface LessonsApi {
  getSnapshot(): Promise<LessonsSnapshotOutcome>;
  confirm(input: LessonConfirmInput): Promise<LessonConfirmOutcome>;
}

export const tauriLessonsApi: LessonsApi = {
  getSnapshot: () => invoke<LessonsSnapshotOutcome>("get_lessons_snapshot"),
  confirm: (input) => invoke<LessonConfirmOutcome>("confirm_lesson_question", { input }),
};
