import { invoke } from "@tauri-apps/api/core";

import type {
  RestoreCopyOutcome,
  RestorePreviewOutcome,
  RestoreSaveOutcome,
  RestoreSelectionView,
  RestoreSnapshotOutcome,
} from "./types";

/**
 * Small adapter around the Stage 6/7 Restore workflow (snapshot, app-only
 * preview, clipboard copy, and Private Zone save). Components take a
 * RestoreApi object so Vitest tests can inject outcomes without Tauri.
 */
export interface RestoreApi {
  getSnapshot(draftId: string): Promise<RestoreSnapshotOutcome>;
  preview(
    draftId: string,
    optionIndex: number,
    selections: RestoreSelectionView[],
  ): Promise<RestorePreviewOutcome>;
  copy(
    draftId: string,
    optionIndex: number,
    selections: RestoreSelectionView[],
  ): Promise<RestoreCopyOutcome>;
  save(
    draftId: string,
    optionIndex: number,
    selections: RestoreSelectionView[],
  ): Promise<RestoreSaveOutcome>;
}

export const tauriRestoreApi: RestoreApi = {
  getSnapshot: (draftId) =>
    invoke<RestoreSnapshotOutcome>("get_restore_snapshot", { draftId }),
  preview: (draftId, optionIndex, selections) =>
    invoke<RestorePreviewOutcome>("preview_restore", {
      draftId,
      optionIndex,
      selections,
    }),
  copy: (draftId, optionIndex, selections) =>
    invoke<RestoreCopyOutcome>("copy_restore", {
      draftId,
      optionIndex,
      selections,
    }),
  save: (draftId, optionIndex, selections) =>
    invoke<RestoreSaveOutcome>("save_restore", {
      draftId,
      optionIndex,
      selections,
    }),
};
