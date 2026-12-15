import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

import type {
  BuildIndexOutcome,
  EmbeddingDecisionOutcome,
  IndexProgress,
  IndexSnapshot,
  RetrieveOutcome,
  RetrieveRequest,
} from "./types";

/**
 * Small adapter around the Stage 3 hybrid index + retrieval + embedding
 * approval workflow. Components take an IndexApi object so Vitest tests can
 * inject outcomes/progress without Tauri.
 */
export interface IndexApi {
  getSnapshot(): Promise<IndexSnapshot>;
  approveModel(onProgress?: (progress: IndexProgress) => void): Promise<EmbeddingDecisionOutcome>;
  refuseModel(): Promise<EmbeddingDecisionOutcome>;
  buildIndex(onProgress?: (progress: IndexProgress) => void): Promise<BuildIndexOutcome>;
  retrieve(request: RetrieveRequest): Promise<RetrieveOutcome>;
}

async function withProgressListener<T>(
  onProgress: ((progress: IndexProgress) => void) | undefined,
  action: () => Promise<T>,
): Promise<T> {
  if (!onProgress) {
    return action();
  }
  let unlisten: (() => void) | null = null;
  try {
    unlisten = await listen<IndexProgress>("index-progress", (event) => {
      onProgress(event.payload);
    });
  } catch {
    unlisten = null;
  }
  try {
    return await action();
  } finally {
    unlisten?.();
  }
}

export const tauriIndexApi: IndexApi = {
  getSnapshot: () => invoke<IndexSnapshot>("get_index_snapshot"),
  approveModel: (onProgress) =>
    withProgressListener(onProgress, () =>
      invoke<EmbeddingDecisionOutcome>("approve_embedding_model"),
    ),
  refuseModel: () => invoke<EmbeddingDecisionOutcome>("refuse_embedding_model"),
  buildIndex: (onProgress) =>
    withProgressListener(onProgress, () => invoke<BuildIndexOutcome>("build_index")),
  retrieve: (request) => invoke<RetrieveOutcome>("retrieve_index", { request }),
};
