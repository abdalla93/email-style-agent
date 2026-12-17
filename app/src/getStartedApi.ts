import { invoke } from "@tauri-apps/api/core";

import type {
  AnalysisSnapshot,
  DraftSnapshot,
  IndexSnapshot,
  ReviewOutcome,
  SourcesView,
} from "./types";

/** Read-only status checks for the Get started checklist (existing commands only). */
export interface GetStartedApi {
  getSources: () => Promise<SourcesView>;
  getReview: () => Promise<ReviewOutcome>;
  getIndex: () => Promise<IndexSnapshot>;
  getAnalysis: () => Promise<AnalysisSnapshot>;
  getDraft: () => Promise<DraftSnapshot>;
}

export const tauriGetStartedApi: GetStartedApi = {
  getSources: () => invoke<SourcesView>("get_sources"),
  getReview: () => invoke<ReviewOutcome>("get_redaction_review"),
  getIndex: () => invoke<IndexSnapshot>("get_index_snapshot"),
  getAnalysis: () => invoke<AnalysisSnapshot>("get_analysis_snapshot"),
  getDraft: () => invoke<DraftSnapshot>("get_draft_snapshot"),
};
