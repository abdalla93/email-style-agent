import { invoke } from "@tauri-apps/api/core";

import type { EmailTypesOutcome, EmailTypesSnapshot } from "./types";

/**
 * Small adapter around the Stage 4 Email types workflow (clustering, type
 * files, weights, avoid phrases, signatures, optional Composer labels).
 * Components take an EmailTypesApi object so Vitest tests can inject
 * snapshots/outcomes without Tauri.
 */
export interface EmailTypesApi {
  getSnapshot(): Promise<EmailTypesSnapshot>;
  analyze(useComposer: boolean): Promise<EmailTypesOutcome>;
}

export const tauriEmailTypesApi: EmailTypesApi = {
  getSnapshot: () => invoke<EmailTypesSnapshot>("get_email_types_snapshot"),
  analyze: (useComposer) =>
    invoke<EmailTypesOutcome>("run_email_types", { useComposer }),
};
