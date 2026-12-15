import { invoke } from "@tauri-apps/api/core";

import type { DraftOutcome, DraftRequestInput, DraftSnapshot } from "./types";

/**
 * Small adapter around the Stage 6 Draft workflow (snapshot/open + generate).
 * Components take a DraftApi object so Vitest tests can inject snapshots and
 * outcomes without Tauri.
 */
export interface DraftApi {
  getSnapshot(): Promise<DraftSnapshot>;
  generate(input: DraftRequestInput): Promise<DraftOutcome>;
}

export const tauriDraftApi: DraftApi = {
  getSnapshot: () => invoke<DraftSnapshot>("get_draft_snapshot"),
  generate: (input) => invoke<DraftOutcome>("generate_draft", { input }),
};
