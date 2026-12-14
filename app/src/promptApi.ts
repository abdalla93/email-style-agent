import { invoke } from "@tauri-apps/api/core";

import type { PromptOutcome } from "./types";

/**
 * Small adapter around the Rust prompt workflow. The Prompt editor takes an
 * api object so headless tests can inject outcomes without Tauri.
 */
export interface PromptApi {
  getWorkspace(): Promise<PromptOutcome>;
  saveOverride(key: string, template: string): Promise<PromptOutcome>;
  resetOverride(key: string): Promise<PromptOutcome>;
}

export const tauriPromptApi: PromptApi = {
  getWorkspace: () => invoke<PromptOutcome>("get_prompt_workspace"),
  saveOverride: (key, template) =>
    invoke<PromptOutcome>("save_prompt_override", { key, template }),
  resetOverride: (key) => invoke<PromptOutcome>("reset_prompt_override", { key }),
};
