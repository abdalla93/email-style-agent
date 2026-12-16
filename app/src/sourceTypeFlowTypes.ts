import type { ComponentType } from "react";

import type { SourceApi, SourceOptions } from "./sourceApi";
import type { SourcePicker } from "./sourcePicker";
import type { SourceFlowError } from "./SourceErrorAlert";
import type { SourceProviderOption, SourceView } from "./types";

/** Per-Source-Type form state; keys are adapter option fields (for example `pstPath`). */
export type SourceFormValues = Record<string, string>;

export type SourceBusyState = "preview" | "import" | null;

/**
 * Source flow mode. `add` registers a new Source; `reimport` replaces the
 * converted mail for an existing Source under the same source_id/Source record.
 */
export type SourceFlowMode = "add" | "reimport";

export interface SourceFormStepProps {
  api: SourceApi;
  sourceType: SourceProviderOption;
  mode: SourceFlowMode;
  existingSource: SourceView | null;
  label: string;
  onLabelChange: (value: string) => void;
  values: SourceFormValues;
  onValueChange: (field: string, value: string) => void;
  picker: SourcePicker;
  busy: SourceBusyState;
  error: SourceFlowError | null;
  onError: (message: string) => void;
  onBack: () => void;
  onSubmit: () => void;
}

/**
 * Pluggable Source-Type step slots. Later Source Types add their own FormStep
 * component and registry entry without editing the shared AddSource composition.
 * Import again reuses the same preview/confirm/result workflow and calls
 * `reimportSource` with the same `buildOptions` slot; types that need different
 * re-import inputs (for example a Network Source reusing its stored connection
 * profile) supply `ReimportStep` and branch on `mode` in `buildOptions`.
 */
export interface SourceTypeFlowDefinition {
  id: string;
  addActionLabel: string;
  missingInputMessage: string;
  reimportMissingInputMessage?: string;
  buildOptions: (
    values: SourceFormValues,
    mode: SourceFlowMode,
    existingSource?: SourceView | null,
  ) => SourceOptions | null;
  FormStep: ComponentType<SourceFormStepProps>;
  ReimportStep?: ComponentType<SourceFormStepProps>;
  previewHeading?: string;
  originalNote?: string;
  /** Optional cleanup when the user leaves a preview without confirming. */
  cancelPreview?: (api: SourceApi, source: SourceView) => void;
  /** Label for the selected entries in the import result facts (default Entries/Files/Folders). */
  selectionLabel?: string;
  /**
   * Preview candidate presentation: folder candidates (PST), entry candidates
   * (Gmail/EML), Sent-named .mbox file candidates (MBOX file), or Sent mbox
   * file candidates in the folders array (Thunderbird).
   */
  previewKind?: "folders" | "files" | "mbox" | "thunderbird";
}
