import { invoke } from "@tauri-apps/api/core";

import type { ReplyOutcome } from "./types";

/**
 * Small adapter around the Stage 7 reply intake workflow. Components take a
 * ReplyApi object so Vitest tests can inject outcomes without Tauri.
 */
export interface ReplyApi {
  getIntake(): Promise<ReplyOutcome>;
  submitIncoming(text: string): Promise<ReplyOutcome>;
}

export const tauriReplyApi: ReplyApi = {
  getIntake: () => invoke<ReplyOutcome>("get_reply_intake"),
  submitIncoming: (text) => invoke<ReplyOutcome>("submit_reply", { text }),
};
