import type { ComponentType } from "react";

import type { SourceOptions } from "./sourceApi";
import type { SourcePicker } from "./sourcePicker";
import type { SourceFlowError } from "./SourceErrorAlert";
import type { SourceProviderOption } from "./types";

/** Per-Source-Type form state; keys are adapter option fields (for example `pstPath`). */
export type SourceFormValues = Record<string, string>;

export type SourceBusyState = "preview" | "import" | null;

export interface SourceFormStepProps {
  sourceType: SourceProviderOption;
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
 */
export interface SourceTypeFlowDefinition {
  id: string;
  addActionLabel: string;
  missingInputMessage: string;
  buildOptions: (values: SourceFormValues) => SourceOptions | null;
  FormStep: ComponentType<SourceFormStepProps>;
}
