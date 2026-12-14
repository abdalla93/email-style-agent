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

export interface DetectedOs {
  id: string;
  label: string;
}

export interface DisplayNames {
  latin: string;
  arabic: string;
}

export type SetupStage = "location" | "names" | "addresses" | "review" | "complete";

export type SetupStatus = "in_progress" | "completed";

export interface SetupState {
  stage: SetupStage;
  status: SetupStatus;
  timestamp: string;
  workspacePath: string;
  displayNames: DisplayNames;
  addresses: string[];
  syncOverride: boolean;
  syncRoot: string | null;
}

export interface SetupSnapshot {
  os: DetectedOs;
  workspacePath: string | null;
  workspaceExists: boolean;
  state: SetupState | null;
  setupComplete: boolean;
  problem: string | null;
}

export type SetupOutcome =
  | { kind: "updated"; snapshot: SetupSnapshot }
  | {
      kind: "blocked_sync_root";
      path: string;
      root: string;
      message: string;
      overridePhrase: string;
      overrideRejected: boolean;
    }
  | { kind: "invalid"; field: string; message: string }
  | { kind: "failed"; message: string };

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

export interface PipelineBundleInfo {
  pipelineRoot: string;
  pythonExe: string;
  pythonVersion: string;
  requiredImports: string[];
  installedPackages: string[];
}

export type PipelineBundleView =
  | { status: "ready"; bundle: PipelineBundleInfo }
  | { status: "missing"; missing: string[]; message: string; hint: string };

export type PipelineTestStatus = "passed" | "failed";

export interface PipelineTestReport {
  status: PipelineTestStatus;
  passed: number;
  failed: number;
  skipped: number;
  total: number;
  exitCode: number | null;
  failedIds: string[];
}

export type PipelineSmokeStatus = "passed" | "failed";

export interface PipelineSmokeReport {
  status: PipelineSmokeStatus;
  pythonVersion: string | null;
  sqliteVersion: string | null;
  fts5: boolean;
  workspaceRoundtrip: boolean;
  nonceVerified: boolean;
  exitCode: number | null;
  error: string | null;
}

export type PipelineFailureCode =
  | "missing_bundle"
  | "workspace_missing"
  | "invocation_failed"
  | "timeout"
  | "malformed_output";

export type PipelineDiagnosticsOutcome =
  | {
      status: "ran";
      bundle: PipelineBundleInfo;
      tests: PipelineTestReport;
      smoke: PipelineSmokeReport;
    }
  | {
      status: "failure";
      code: PipelineFailureCode;
      title: string;
      message: string;
      hint: string;
      missing: string[];
    };

export type PromptKey = "setup" | "analysis" | "draft" | "reply";

export type PromptProvenance = "app_default" | "workspace_override";

export interface PromptTemplateView {
  key: PromptKey;
  title: string;
  flow: string;
  description: string;
  defaultSource: string;
  defaultTemplate: string;
  resolvedTemplate: string;
  overrideTemplate: string | null;
  provenance: PromptProvenance;
  variables: string[];
}

export type ArtifactWriteStatus = "written" | "unchanged" | "conflict";

export interface ArtifactFileStatus {
  path: string;
  status: ArtifactWriteStatus;
  message: string | null;
}

export interface CompatArtifactsView {
  files: ArtifactFileStatus[];
  conflicts: string[];
}

export interface PromptWorkspaceView {
  workspacePath: string;
  overridesPath: string;
  prompts: PromptTemplateView[];
  artifacts: CompatArtifactsView;
  problem: string | null;
}

export type PromptOutcome =
  | { kind: "updated"; view: PromptWorkspaceView }
  | { kind: "invalid"; field: string; message: string }
  | { kind: "failed"; message: string };
