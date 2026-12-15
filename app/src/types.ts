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

export interface SourceProviderOption {
  id: string;
  label: string;
  description: string;
  available: boolean;
  availabilityNote: string | null;
}

export interface SourceImportCounts {
  imported: number;
  skipped: number;
  dropped: number;
}

export type SourceStatus = "registered" | "imported";

export interface SourceView {
  sourceId: string;
  type: string;
  typeLabel: string;
  label: string;
  createdAt: string;
  status: SourceStatus;
  importCounts: SourceImportCounts | null;
  lastImportedAt: string | null;
  emlDirectory: string | null;
  manifestPath: string | null;
}

export interface SourcesView {
  providers: SourceProviderOption[];
  sources: SourceView[];
  problem: string | null;
}

export type AddSourceOutcome =
  | { kind: "added"; source: SourceView; view: SourcesView }
  | { kind: "invalid"; field: string; message: string }
  | { kind: "unsupported_provider"; provider: string; message: string }
  | { kind: "failed"; message: string };

export interface PstFolderInfo {
  folder: string;
  totalMessages: number;
  fromMatchMessages: number;
  candidate: boolean;
}

export interface PstPreview {
  pstFileName: string;
  configuredAddressCount: number;
  folders: PstFolderInfo[];
  candidateFolderCount: number;
  candidateMessageCount: number;
}

export type SourceErrorCode =
  | "pst_not_found"
  | "invalid_pst"
  | "empty_pst"
  | "setup_missing"
  | "setup_invalid"
  | "no_configured_addresses"
  | "no_folders_selected"
  | "unknown_folder"
  | "not_sent_folder"
  | "invalid_source_id"
  | "unknown_source"
  | "unsupported_source_type"
  | "adapter_unavailable"
  | "adapter_missing"
  | "adapter_failed"
  | "timeout"
  | "malformed_output"
  | "store_failed"
  | "sources_store_corrupt";

export type PstPreviewOutcome =
  | { kind: "ready"; preview: PstPreview }
  | {
      kind: "error";
      code: SourceErrorCode;
      title: string;
      message: string;
      hint: string;
    };

export interface PstImportResult {
  sourceId: string;
  imported: number;
  skipped: number;
  dropped: number;
  skipReasons: Record<string, number>;
  dropReasons: Record<string, number>;
  folders: string[];
  emlDirectory: string;
  manifestPath: string;
}

export type PstImportOutcome =
  | { kind: "imported"; result: PstImportResult; view: SourcesView }
  | {
      kind: "error";
      code: SourceErrorCode;
      title: string;
      message: string;
      hint: string;
    };

export interface PilotLanguageCounts {
  en: number;
  ar: number;
  mixed: number;
}

export interface PilotDateRange {
  from: string | null;
  to: string | null;
}

export interface PilotAuditReport {
  hits: number;
  categories: Record<string, number>;
  scannedFiles: number;
}

export interface PilotRedactedSample {
  id: string;
  language: string;
  subject: string;
  greeting: string;
  body: string;
  signoff: string;
  incomingText: string;
}

export interface PilotRedactionSummary {
  placeholders: Record<string, number>;
  candidates: number;
}

export interface PilotPaths {
  parsedRaw: string;
  emailsRedacted: string;
  report: string;
  sideBySide: string;
  candidates: string;
  names: string;
  placeholderMap: string;
}

export interface PilotReport {
  seed: number;
  limit: number | null;
  selected: number;
  kept: number;
  languageCounts: PilotLanguageCounts;
  dateRange: PilotDateRange;
  dropReasons: Record<string, number>;
  injectionFlagged: number;
  audit: PilotAuditReport;
  redaction: PilotRedactionSummary;
  samples: PilotRedactedSample[];
  paths: PilotPaths;
  tests: PipelineTestReport;
}

export type PilotErrorCode =
  | "missing_bundle"
  | "workspace_missing"
  | "no_emails"
  | "setup_missing"
  | "setup_invalid"
  | "tests_failed"
  | "audit_hits"
  | "timeout"
  | "malformed_output"
  | "invocation_failed";

export type PilotOutcome =
  | { status: "ran"; report: PilotReport }
  | {
      status: "failure";
      code: PilotErrorCode;
      title: string;
      message: string;
      hint: string;
    };

export interface PilotSnapshot {
  seed: number;
  limit: number | null;
  selected: number;
  kept: number;
  languageCounts: PilotLanguageCounts;
  dateRange: PilotDateRange;
  dropReasons: Record<string, number>;
  injectionFlagged: number;
  audit: PilotAuditReport;
  redaction: PilotRedactionSummary;
  samples: PilotRedactedSample[];
  paths: PilotPaths;
  tests: PipelineTestReport | null;
}

export interface ReviewFields {
  subject: string;
  greeting: string;
  body: string;
  signoff: string;
  incomingText: string;
}

export interface ReviewEmail {
  id: string;
  threadId: string;
  language: string;
  date: string | null;
  raw: ReviewFields;
  redacted: ReviewFields;
  isHoldout: boolean;
}

export interface ReviewContent {
  emails: ReviewEmail[];
  candidates: string[];
  names: string[];
}

export interface FullRunPaths {
  parsedRaw: string;
  holdoutRaw: string;
  emailsRedacted: string;
  holdoutRedacted: string;
  report: string;
  sideBySide: string;
  candidates: string;
  names: string;
  placeholderMap: string;
  auditResult: string;
}

export interface FullRunReport {
  seed: number;
  holdoutFraction: number;
  selected: number;
  kept: number;
  totalThreads: number;
  learningThreads: number;
  holdoutThreads: number;
  learningEmails: number;
  holdoutEmails: number;
  languageCounts: PilotLanguageCounts;
  dateRange: PilotDateRange;
  dropReasons: Record<string, number>;
  injectionFlagged: number;
  audit: PilotAuditReport;
  redaction: PilotRedactionSummary;
  paths: FullRunPaths;
}

export interface CheckpointRecord {
  schema: number;
  checkpoint: number;
  status: string;
  approvedAt: string;
  seed: number;
  holdoutFraction: number;
  tests: PipelineTestReport;
  audit: PilotAuditReport;
  totalEmails: number;
  learningEmails: number;
  holdoutEmails: number;
  learningThreads: number;
  holdoutThreads: number;
}

export interface ReviewSnapshot {
  pilot: PilotSnapshot | null;
  redaction: PilotRedactionSummary | null;
  audit: PilotAuditReport | null;
  tests: PipelineTestReport | null;
  review: ReviewContent;
  fullRun: FullRunReport | null;
  checkpoint: CheckpointRecord | null;
}

export type ReviewErrorCode =
  | "missing_bundle"
  | "workspace_missing"
  | "no_emails"
  | "setup_missing"
  | "setup_invalid"
  | "pilot_required"
  | "already_approved"
  | "invalid_name"
  | "tests_failed"
  | "audit_hits"
  | "timeout"
  | "malformed_output"
  | "invocation_failed"
  | "redaction_failed"
  | "audit_failed"
  | "store_failed";

export type ReviewOutcome =
  | { status: "ready"; snapshot: ReviewSnapshot }
  | {
      status: "failure";
      code: ReviewErrorCode;
      title: string;
      message: string;
      hint: string;
    };

export type CheckpointOutcome =
  | {
      status: "approved";
      report: FullRunReport;
      tests: PipelineTestReport;
      checkpoint: CheckpointRecord;
    }
  | {
      status: "failure";
      code: ReviewErrorCode;
      title: string;
      message: string;
      hint: string;
    };
