import { invoke } from "@tauri-apps/api/core";

import type { CheckpointOutcome, ReviewOutcome } from "./types";

/**
 * Small adapter around the Rust native redaction review + Checkpoint 1
 * workflow. Components take a ReviewApi object so Vitest tests can inject
 * outcomes without Tauri.
 */
export interface ReviewApi {
  getSnapshot(): Promise<ReviewOutcome>;
  addName(name: string): Promise<ReviewOutcome>;
  rerunRedaction(): Promise<ReviewOutcome>;
  approve(seed?: number | null): Promise<CheckpointOutcome>;
}

export const tauriReviewApi: ReviewApi = {
  getSnapshot: () => invoke<ReviewOutcome>("get_redaction_review"),
  addName: (name) => invoke<ReviewOutcome>("add_private_name", { name }),
  rerunRedaction: () => invoke<ReviewOutcome>("rerun_redaction"),
  approve: (seed) =>
    invoke<CheckpointOutcome>("approve_checkpoint1", {
      seed: seed === undefined ? null : seed,
    }),
};

export interface ReviewDiagnosticsApi {
  runDiagnostics(): Promise<import("./types").PipelineDiagnosticsOutcome>;
}
