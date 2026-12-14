import { invoke } from "@tauri-apps/api/core";

import type {
  FreeModelProfile,
  FreeModelTestOutcome,
  NimKeyStatus,
  NimTestOutcome,
  ProviderProfilesView,
} from "./types";

/** Settings → default free OpenCode profile (owned by the Rust core). */
export function getFreeModelProfile(): Promise<FreeModelProfile> {
  return invoke<FreeModelProfile>("get_free_model_profile");
}

/** Settings → "Test free model": runs the writer-only OpenCode CLI test. */
export function testFreeModel(): Promise<FreeModelTestOutcome> {
  return invoke<FreeModelTestOutcome>("test_free_model");
}

export const FREE_MODEL_TEST_PROMPT = "Reply with exactly: OK";

/** Settings → Provider profile list, active profile, and NIM key-saved status. */
export function getProviderProfiles(): Promise<ProviderProfilesView> {
  return invoke<ProviderProfilesView>("get_provider_profiles");
}

/** Settings → explicit Provider profile switch (persisted in app settings). */
export function setActiveProfile(profileId: string): Promise<ProviderProfilesView> {
  return invoke<ProviderProfilesView>("set_active_profile", { profileId });
}

/** Settings → store an nvapi- key in Windows Credential Manager (never echoed). */
export function saveNimApiKey(apiKey: string): Promise<NimKeyStatus> {
  return invoke<NimKeyStatus>("save_nim_api_key", { apiKey });
}

/** Settings → remove the saved NVIDIA NIM key from Windows Credential Manager. */
export function clearNimApiKey(): Promise<NimKeyStatus> {
  return invoke<NimKeyStatus>("clear_nim_api_key");
}

/** Settings → "Test NIM fallback": direct HTTPS writer-only test call. */
export function testNimModel(): Promise<NimTestOutcome> {
  return invoke<NimTestOutcome>("test_nim_model");
}
