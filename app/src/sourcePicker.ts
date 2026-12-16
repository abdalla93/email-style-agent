import { open } from "@tauri-apps/plugin-dialog";

export interface PickerFileFilter {
  name: string;
  extensions: string[];
}

export interface PickFileOptions {
  title?: string;
  filters?: PickerFileFilter[];
  multiple?: boolean;
}

export interface PickFolderOptions {
  title?: string;
}

/**
 * Injectable native file/folder picker dependency for file-based Source flows.
 * Each method resolves to the selected path, or null when the user cancels.
 * Paths are returned to the caller and never logged here.
 */
export interface SourcePicker {
  pickFile(options?: PickFileOptions): Promise<string | null>;
  pickFiles?(options?: PickFileOptions): Promise<string[]>;
  pickFolder(options?: PickFolderOptions): Promise<string | null>;
}

function singlePath(selection: string | string[] | null): string | null {
  if (typeof selection === "string") {
    return selection;
  }
  if (Array.isArray(selection)) {
    return selection.length > 0 && typeof selection[0] === "string"
      ? selection[0]
      : null;
  }
  return null;
}

function manyPaths(selection: string | string[] | null): string[] {
  if (typeof selection === "string") {
    return selection ? [selection] : [];
  }
  if (Array.isArray(selection)) {
    return selection.filter((value): value is string => typeof value === "string" && value !== "");
  }
  return [];
}

/** Thin production wrapper over the Tauri dialog plugin's file-open command. */
export const tauriSourcePicker: SourcePicker = {
  async pickFile(options = {}) {
    const selection = await open({
      multiple: false,
      directory: false,
      title: options.title,
      filters: options.filters,
    });
    return singlePath(selection);
  },
  async pickFiles(options = {}) {
    const selection = await open({
      multiple: true,
      directory: false,
      title: options.title,
      filters: options.filters,
    });
    return manyPaths(selection);
  },
  async pickFolder(options = {}) {
    const selection = await open({
      multiple: false,
      directory: true,
      title: options.title,
    });
    return singlePath(selection);
  },
};
