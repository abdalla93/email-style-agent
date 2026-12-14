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
