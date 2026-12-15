import { invoke } from "@tauri-apps/api/core";

import type { RecipientsOutcome, RecipientsSnapshot } from "./types";

/**
 * Small adapter around the Stage 4 Recipients workflow (category inference,
 * confirm/rename, alias category selector, and people notes). Components take
 * a RecipientsApi object so Vitest tests can inject snapshots/outcomes without
 * Tauri.
 */
export interface RecipientsApi {
  getSnapshot(): Promise<RecipientsSnapshot>;
  infer(): Promise<RecipientsOutcome>;
  confirmCategory(category: string): Promise<RecipientsOutcome>;
  renameCategory(from: string, to: string): Promise<RecipientsOutcome>;
  assignCategory(alias: string, category: string): Promise<RecipientsOutcome>;
}

export const tauriRecipientsApi: RecipientsApi = {
  getSnapshot: () => invoke<RecipientsSnapshot>("get_recipients_snapshot"),
  infer: () => invoke<RecipientsOutcome>("run_recipients_inference"),
  confirmCategory: (category) =>
    invoke<RecipientsOutcome>("confirm_recipient_category", { category }),
  renameCategory: (from, to) =>
    invoke<RecipientsOutcome>("rename_recipient_category", { from, to }),
  assignCategory: (alias, category) =>
    invoke<RecipientsOutcome>("assign_recipient_category", { alias, category }),
};
