import { invoke } from "@tauri-apps/api/core";

import type {
  AddSourceOutcome,
  ForgetCredentialsOutcome,
  GraphSignInCancelOutcome,
  GraphSignInPollOutcome,
  GraphSignInStartOutcome,
  SourceCredentialsStatusOutcome,
  SourceImportOutcome,
  SourcePreviewOutcome,
  SourcesView,
  ThunderbirdDiscovery,
} from "./types";

/**
 * Adapter-specific Source options sent over the Tauri boundary. Source
 * Types extend this object (PST path, archive paths, IMAP connection fields,
 * etc.) without changing the shared workflow methods. Secrets in options
 * travel only over the in-memory Tauri boundary and are never logged.
 */
export interface SourceOptions {
  pstPath?: string;
  emlPath?: string;
  gmailPaths?: string[];
  gmailPath?: string;
  thunderbirdPath?: string;
  mboxPaths?: string[];
  mboxPath?: string;
  preset?: string;
  host?: string;
  port?: number;
  security?: "tls" | "starttls";
  username?: string;
  password?: string;
  sourceId?: string;
  clientId?: string;
  signInId?: string;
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
  /** Safe saved-credentials boolean for one Network Source (never the secret). */
  getSourceCredentialsStatus(
    sourceId: string,
  ): Promise<SourceCredentialsStatusOutcome>;
  /** Idempotently delete one Network Source's stored secret. */
  forgetSourceCredentials(sourceId: string): Promise<ForgetCredentialsOutcome>;
  /** Microsoft Graph device-code sign-in commands (optional for unrelated fakes). */
  startGraphSignIn?(clientId: string): Promise<GraphSignInStartOutcome>;
  startGraphReauth?(sourceId: string): Promise<GraphSignInStartOutcome>;
  pollGraphSignIn?(signInId: string): Promise<GraphSignInPollOutcome>;
  cancelGraphSignIn?(signInId: string): Promise<GraphSignInCancelOutcome>;
  /** Drop any in-memory refresh-token rotation from an unconfirmed preview. */
  cancelGraphPreview?(sourceId: string): Promise<void>;
  /** Open a Microsoft verification page in the default browser. */
  openExternalUrl?(url: string): Promise<void>;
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
  getSourceCredentialsStatus: (sourceId) =>
    invoke<SourceCredentialsStatusOutcome>("get_source_credentials_status", {
      sourceId,
    }),
  forgetSourceCredentials: (sourceId) =>
    invoke<ForgetCredentialsOutcome>("forget_source_credentials", { sourceId }),
  startGraphSignIn: (clientId) =>
    invoke<GraphSignInStartOutcome>("start_graph_sign_in", { clientId }),
  startGraphReauth: (sourceId) =>
    invoke<GraphSignInStartOutcome>("start_graph_reauth", { sourceId }),
  pollGraphSignIn: (signInId) =>
    invoke<GraphSignInPollOutcome>("poll_graph_sign_in", { signInId }),
  cancelGraphSignIn: (signInId) =>
    invoke<GraphSignInCancelOutcome>("cancel_graph_sign_in", { signInId }),
  cancelGraphPreview: (sourceId) =>
    invoke<void>("cancel_graph_preview", { sourceId }),
  openExternalUrl: async (url) => {
    await invoke("open_external_url", { url });
  },
};
