import { invoke } from "@tauri-apps/api/core";

import type { PilotOutcome } from "./types";

/**
 * Small adapter around the Stage 2 "Run pilot" Rust workflow. Components take
 * a PilotApi object so Vitest tests can inject outcomes without Tauri.
 */
export interface PilotApi {
  runPilot(): Promise<PilotOutcome>;
}

export const tauriPilotApi: PilotApi = {
  runPilot: () => invoke<PilotOutcome>("run_pilot"),
};
