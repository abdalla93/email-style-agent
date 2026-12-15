import { invoke } from "@tauri-apps/api/core";

import type {
  AddSourceOutcome,
  PstImportOutcome,
  PstPreviewOutcome,
  SourcesView,
} from "./types";

/**
 * Small adapter around the Rust Source Adapter workflow. Components take a
 * SourceApi object so headless tests can inject outcomes without Tauri.
 */
export interface SourceApi {
  getSources(): Promise<SourcesView>;
  addSource(sourceType: string, label: string): Promise<AddSourceOutcome>;
  previewPst(pstPath: string): Promise<PstPreviewOutcome>;
  importPst(
    sourceId: string,
    pstPath: string,
    folders: string[],
  ): Promise<PstImportOutcome>;
}

export const tauriSourceApi: SourceApi = {
  getSources: () => invoke<SourcesView>("get_sources"),
  addSource: (sourceType, label) =>
    invoke<AddSourceOutcome>("add_source", { sourceType, label }),
  previewPst: (pstPath) =>
    invoke<PstPreviewOutcome>("preview_pst_source", { pstPath }),
  importPst: (sourceId, pstPath, folders) =>
    invoke<PstImportOutcome>("import_pst_source", { sourceId, pstPath, folders }),
};
