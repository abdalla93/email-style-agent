import type { SourceOptions } from "./sourceApi";
import type { SourceFlowMode, SourceFormValues } from "./sourceTypeFlowTypes";
import type { SourceView } from "./types";

export const MICROSOFT_GRAPH_SOURCE_TYPE = "microsoft_graph";

const GUID_PATTERN =
  /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;

export const GRAPH_CLIENT_ID_ERROR =
  "Enter a valid Entra application client ID (GUID, for example 00000000-0000-0000-0000-000000000000).";

/** Validate and trim a user-supplied Entra application (client) ID GUID. */
export function normalizeGraphClientId(value: string | undefined): string | null {
  const trimmed = (value ?? "").trim();
  return GUID_PATTERN.test(trimmed) ? trimmed : null;
}

export function isValidGraphClientId(value: string | undefined): boolean {
  return normalizeGraphClientId(value) !== null;
}

function trimmed(value: string | undefined): string {
  return (value ?? "").trim();
}

/**
 * Build options for Microsoft Graph add (client ID + approved device-code
 * sign-in id) or Import again (existing source id + optional fresh sign-in id;
 * no refresh token ever travels through the frontend).
 */
export function buildGraphOptions(
  values: SourceFormValues,
  mode: SourceFlowMode,
  existingSource?: SourceView | null,
): SourceOptions | null {
  if (mode === "reimport") {
    const sourceId = existingSource?.sourceId?.trim();
    if (!sourceId) {
      return null;
    }
    const options: SourceOptions = { sourceId };
    const signInId = trimmed(values.signInId);
    if (signInId) {
      options.signInId = signInId;
    }
    return options;
  }
  const clientId = normalizeGraphClientId(values.clientId);
  const signInId = trimmed(values.signInId);
  if (!clientId || !signInId) {
    return null;
  }
  return { clientId, signInId };
}
