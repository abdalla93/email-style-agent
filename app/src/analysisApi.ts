import { invoke } from "@tauri-apps/api/core";

import type { AnalysisOutcome, AnalysisSnapshot } from "./types";

/**
 * Small adapter around the Stage 4 Analyze workflow (deterministic stats,
 * stratified Safe Zone sampling, and per-language Style Profiles). Components
 * take an AnalysisApi object so Vitest tests can inject snapshots/outcomes
 * without Tauri.
 */
export interface AnalysisApi {
  getSnapshot(): Promise<AnalysisSnapshot>;
  runAnalysis(mode: "full" | "quick", seed?: number | null): Promise<AnalysisOutcome>;
}

export const tauriAnalysisApi: AnalysisApi = {
  getSnapshot: () => invoke<AnalysisSnapshot>("get_analysis_snapshot"),
  runAnalysis: (mode, seed = null) =>
    invoke<AnalysisOutcome>("run_analysis", { mode, seed }),
};
