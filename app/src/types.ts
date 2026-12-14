export interface TokenUsage {
  input: number;
  output: number;
  reasoning: number;
  cacheRead: number;
  cacheWrite: number;
}

export interface FreeModelProfile {
  id: string;
  displayName: string;
  provider: string;
  model: string;
  runtime: string;
  agent: string;
  priceNote: string;
  contextNote: string;
  summary: string;
  isDefault: boolean;
}

export type FreeModelErrorCode =
  | "opencode_missing"
  | "not_signed_in"
  | "free_limit"
  | "malformed_output"
  | "empty_output"
  | "invocation_failed";

export interface FreeModelSuccess {
  status: "success";
  replyText: string;
  costUsd: number;
  tokens: TokenUsage;
  model: string;
  agent: string;
}

export interface FreeModelFailure {
  status: "failure";
  code: FreeModelErrorCode;
  title: string;
  message: string;
  hint: string | null;
  canSwitchToFallback: boolean;
  detail: string | null;
}

export type FreeModelTestOutcome = FreeModelSuccess | FreeModelFailure;

export interface ProviderProfile {
  id: string;
  displayName: string;
  provider: string;
  model: string;
  runtime: string;
  priceNote: string;
  contextNote: string;
  summary: string;
  isDefault: boolean;
  isFallback: boolean;
  requiresApiKey: boolean;
}

export interface ProviderProfilesView {
  profiles: ProviderProfile[];
  activeProfileId: string;
  nimKeySaved: boolean;
}

export interface NimKeyStatus {
  saved: boolean;
  storage: string;
}

export type NimErrorCode =
  | "missing_key"
  | "auth_failed"
  | "credits_exhausted"
  | "rate_limited"
  | "timeout"
  | "network"
  | "malformed_response"
  | "empty_output"
  | "credential_store_failed"
  | "http_error"
  | "invocation_failed";

export interface NimSuccess {
  status: "success";
  replyText: string;
  tokens: TokenUsage;
  costNote: string;
  model: string;
  endpoint: string;
}

export interface NimFailure {
  status: "failure";
  code: NimErrorCode;
  title: string;
  message: string;
  hint: string | null;
  canSwitchToFree: boolean;
  detail: string | null;
}

export type NimTestOutcome = NimSuccess | NimFailure;
