import { invoke } from "@tauri-apps/api/core";

import type { PipelineBundleView, PipelineDiagnosticsOutcome } from "./types";

/** Diagnostics → bundled interpreter, wheels, manifest, and script status. */
export function getPipelineBundle(): Promise<PipelineBundleView> {
  return invoke<PipelineBundleView>("get_pipeline_bundle");
}

/** Diagnostics → run the bundled pipeline test suite and smoke roundtrip. */
export function runPipelineDiagnostics(): Promise<PipelineDiagnosticsOutcome> {
  return invoke<PipelineDiagnosticsOutcome>("run_pipeline_diagnostics");
}
