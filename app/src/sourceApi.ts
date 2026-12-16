import { invoke } from "@tauri-apps/api/core";

import type {
  AddSourceOutcome,
  SourceImportOutcome,
  SourcePreviewOutcome,
  SourcesView,
  ThunderbirdDiscovery,
} from "./types";

/**
 * Adapter-specific Source options sent over the Tauri boundary. Later Source
 * Types extend this object (for example archive paths, folder lists, or
 * connection settings) without changing the shared workflow methods.
 */
export interface SourceOptions {
  pstPath?: string;
  emlPath?: string;
  gmailPaths?: string[];
  gmailPath?: string;
  thunderbirdPath?: string;
  [key: string]: unknown;
}

/**
 * Small adapter around the Rust Source Adapter workflow. Components take a
 * SourceApi object so headless tests can inject outcomes without Tauri.
 */
export interface SourceApi {
  getSources(): Promise<SourcesView>;
  /** Discover default local Thunderbird profiles; injectable/faked in UI tests. */
  discoverThunderbirdProfiles?(): Promise<ThunderbirdDiscovery>;
  addSource(sourceType: string, label: string): Promise<AddSourceOutcome>;
  previewSource(
    sourceType: string,
    options: SourceOptions,
  ): Promise<SourcePreviewOutcome>;
  importSource(
    sourceId: string,
    options: SourceOptions,
    selection: string[],
  ): Promise<SourceImportOutcome>;
  /**
   * Import again for an existing Source. Reuses the same source_id/Source
   * record, takes a fresh Adapter options payload and selection, and updates
   * label/counts/folders/paths/time only after atomic replacement succeeds.
   */
  reimportSource(
    sourceId: string,
    label: string,
    options: SourceOptions,
    selection: string[],
  ): Promise<SourceImportOutcome>;
}

export const tauriSourceApi: SourceApi = {
  getSources: () => invoke<SourcesView>("get_sources"),
  discoverThunderbirdProfiles: () =>
    invoke<ThunderbirdDiscovery>("discover_thunderbird_profiles"),
  addSource: (sourceType, label) =>
    invoke<AddSourceOutcome>("add_source", { sourceType, label }),
  previewSource: (sourceType, options) =>
    invoke<SourcePreviewOutcome>("preview_source", { sourceType, options }),
  importSource: (sourceId, options, selection) =>
    invoke<SourceImportOutcome>("import_source", { sourceId, options, selection }),
  reimportSource: (sourceId, label, options, selection) =>
    invoke<SourceImportOutcome>("reimport_source", {
      sourceId,
      label,
      options,
      selection,
    }),
};
