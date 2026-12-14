import { invoke } from "@tauri-apps/api/core";

import type { DisplayNames, SetupOutcome, SetupSnapshot } from "./types";

/**
 * Small adapter around the Rust Workspace setup workflow. The wizard takes a
 * path input (so headless tests can inject paths); this seam keeps the Tauri
 * invoke calls out of the UI component.
 */
export interface WorkspaceApi {
  getSnapshot(): Promise<SetupSnapshot>;
  submitLocation(path: string, overridePhrase: string | null): Promise<SetupOutcome>;
  submitNames(names: DisplayNames): Promise<SetupOutcome>;
  submitAddresses(addresses: string[]): Promise<SetupOutcome>;
  completeSetup(): Promise<SetupOutcome>;
}

export const tauriWorkspaceApi: WorkspaceApi = {
  getSnapshot: () => invoke<SetupSnapshot>("get_setup_snapshot"),
  submitLocation: (path, overridePhrase) =>
    invoke<SetupOutcome>("submit_workspace_location", { path, overridePhrase }),
  submitNames: (names) => invoke<SetupOutcome>("submit_setup_names", { names }),
  submitAddresses: (addresses) =>
    invoke<SetupOutcome>("submit_setup_addresses", { addresses }),
  completeSetup: () => invoke<SetupOutcome>("complete_workspace_setup"),
};
