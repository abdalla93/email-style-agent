import { invoke } from "@tauri-apps/api/core";

import type { FreeModelProfile, FreeModelTestOutcome } from "./types";

/** Settings → default free OpenCode profile (owned by the Rust core). */
export function getFreeModelProfile(): Promise<FreeModelProfile> {
  return invoke<FreeModelProfile>("get_free_model_profile");
}

/** Settings → "Test free model": runs the writer-only OpenCode CLI test. */
export function testFreeModel(): Promise<FreeModelTestOutcome> {
  return invoke<FreeModelTestOutcome>("test_free_model");
}

export const FREE_MODEL_TEST_PROMPT = "Reply with exactly: OK";
