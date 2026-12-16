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
  canSwitchToFree?: boolean;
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
  /** True for Network Sources (credentials in Windows Credential Manager). */
  network: boolean;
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
  /** Network Sources only: whether Source Credentials are saved; never the secret. */
  credentialsSaved?: boolean | null;
}

export interface SourceCredentialsStatus {
  sourceId: string;
  saved: boolean;
}

export type SourceCredentialsStatusOutcome =
  | { kind: "status"; status: SourceCredentialsStatus }
  | {
      kind: "error";
      code: SourceErrorCode;
      title: string;
      message: string;
      hint: string;
    };

export type ForgetCredentialsOutcome =
  | { kind: "forgotten"; sourceId: string; view: SourcesView }
  | {
      kind: "error";
      code: SourceErrorCode;
      title: string;
      message: string;
      hint: string;
    };

export interface SourcesView {
  providers: SourceProviderOption[];
  sources: SourceView[];
  problem: string | null;
}

export interface ThunderbirdProfileOption {
  name: string;
  profilePath: string;
  isDefault: boolean;
}

export interface ThunderbirdDiscovery {
  profiles: ThunderbirdProfileOption[];
  problem: string | null;
}

export type AddSourceOutcome =
  | { kind: "added"; source: SourceView; view: SourcesView }
  | { kind: "invalid"; field: string; message: string }
  | { kind: "unsupported_provider"; provider: string; message: string }
  | { kind: "failed"; message: string };

export interface SourceFolderInfo {
  folder: string;
  totalMessages: number;
  fromMatchMessages: number;
  candidate: boolean;
  sentLabelMessages?: number;
  candidateMessages?: number;
}

export type PstFolderInfo = SourceFolderInfo;

export interface SourceFileInfo {
  file: string;
  totalMessages: number;
  fromMatchMessages: number;
  candidate: boolean;
}

export interface SourcePreview {
  pstFileName: string;
  configuredAddressCount: number;
  folders: SourceFolderInfo[];
  candidateFolderCount: number;
  candidateMessageCount: number;
  /** File-based candidates (EML files and later local file Sources). */
  files?: SourceFileInfo[];
  totalMessageCount?: number;
  sentLabelMessageCount?: number;
  fromMatchMessageCount?: number;
}

export type PstPreview = SourcePreview;

export type SourceErrorCode =
  | "pst_not_found"
  | "invalid_pst"
  | "empty_pst"
  | "eml_not_found"
  | "empty_eml"
  | "invalid_eml_archive"
  | "export_not_found"
  | "empty_export"
  | "invalid_archive"
  | "invalid_export"
  | "no_sent_candidates"
  | "unknown_entry"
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
  | "replace_failed"
  | "invalid_label"
  | "sources_store_corrupt"
  | "auth_failed"
  | "imap_access_disabled"
  | "missing_credentials"
  | "invalid_settings"
  | "network_failed"
  | "network_timeout"
  | "tls_failed"
  | "no_sent_candidates"
  | "credential_store_failed"
  | "profile_missing"
  | "profile_invalid"
  | "profile_write_failed"
  | "not_network_source"
  | "admin_consent_required"
  | "sign_in_expired"
  | "sign_in_declined"
  | "sign_in_cancelled"
  | "invalid_client"
  | "credential_expired"
  | "rate_limited";

export interface GraphDeviceCodeInfo {
  signInId: string;
  verificationUrl: string;
  userCode: string;
  expiresInSeconds: number;
  intervalSeconds: number;
}

export type GraphSignInStartOutcome =
  | { kind: "started"; signIn: GraphDeviceCodeInfo }
  | {
      kind: "error";
      code: SourceErrorCode;
      title: string;
      message: string;
      hint: string;
    };

export type GraphSignInPollOutcome =
  | { kind: "pending"; signInId: string; intervalSeconds: number }
  | { kind: "approved"; signInId: string }
  | {
      kind: "error";
      code: SourceErrorCode;
      title: string;
      message: string;
      hint: string;
    };

export type GraphSignInCancelOutcome = { kind: "cancelled"; signInId: string };

export type SourcePreviewOutcome =
  | { kind: "ready"; preview: SourcePreview }
  | {
      kind: "error";
      code: SourceErrorCode;
      title: string;
      message: string;
      hint: string;
    };

export type PstPreviewOutcome = SourcePreviewOutcome;

export interface SourceImportResult {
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

export type PstImportResult = SourceImportResult;

export type SourceImportOutcome =
  | { kind: "imported"; result: SourceImportResult; view: SourcesView }
  | {
      kind: "error";
      code: SourceErrorCode;
      title: string;
      message: string;
      hint: string;
    };

export type PstImportOutcome = SourceImportOutcome;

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

export interface EmbeddingFileInfo {
  path: string;
  size: number;
  sha256: string;
}

export interface EmbeddingModelInfo {
  key: string;
  id: string;
  name: string;
  displayName: string;
  fastembedName: string;
  dimensions: number;
  license: string;
  licenseNote: string;
  sizeBytes: number;
  downloadSizeBytes: number;
  checksumSha256: string;
  repo: string;
  revision: string;
  modelFile: string;
  queryPrefix: string;
  passagePrefix: string;
  sourceUrl: string;
  files: EmbeddingFileInfo[];
}

export interface IndexModelsView {
  primary: EmbeddingModelInfo;
  fallback: EmbeddingModelInfo;
}

export type EmbeddingChoice = "undecided" | "approved" | "refused";

export interface EmbeddingApprovalView {
  choice: EmbeddingChoice;
  decidedAt: string | null;
  selectedModelId: string | null;
  selectedModelName: string | null;
  selectedModelKey: string | null;
  fallbackUsed: boolean;
  status: string | null;
  errorCode: string | null;
  modelReady: boolean;
  cacheDir: string;
}

export interface IndexStateView {
  exists: boolean;
  path: string;
  builtAt: string | null;
  totalEmails: number;
  learningEmails: number;
  holdoutEmails: number;
  embeddingRows: number;
  keywordOnly: boolean;
  embedderModelId: string | null;
  embedderModelName: string | null;
  dimensions: number;
  problem: string | null;
}

export interface IndexSnapshot {
  models: IndexModelsView;
  approval: EmbeddingApprovalView;
  cacheDir: string;
  index: IndexStateView;
  workspacePath: string;
}

export type IndexErrorCode =
  | "missing_bundle"
  | "workspace_missing"
  | "no_emails"
  | "invalid_model"
  | "model_not_downloaded"
  | "model_prepare_failed"
  | "embedding_failed"
  | "index_missing"
  | "index_corrupt"
  | "invalid_language"
  | "invalid_query"
  | "cache_dir_invalid"
  | "timeout"
  | "malformed_output"
  | "invocation_failed"
  | "store_failed";

export interface IndexFailure {
  code: IndexErrorCode;
  title: string;
  message: string;
  hint: string;
}

export type EmbeddingDecisionOutcome =
  | { status: "approved"; snapshot: IndexSnapshot }
  | { status: "refused"; snapshot: IndexSnapshot }
  | ({ status: "failure" } & IndexFailure);

export interface IndexEmbedderInfo {
  modelId: string;
  modelName: string;
  dimensions: number;
  keywordOnly: boolean;
}

export interface IndexBuildReport {
  schema: number;
  index: string;
  indexMeta: string;
  builtAt: string;
  totalEmails: number;
  learningEmails: number;
  holdoutEmails: number;
  ftsRows: number;
  embeddingRows: number;
  skipped: number;
  languageCounts: Record<string, number>;
  sourceCounts: Record<string, number>;
  embedder: IndexEmbedderInfo;
}

export type BuildIndexOutcome =
  | { status: "built"; result: IndexBuildReport; snapshot: IndexSnapshot }
  | ({ status: "failure" } & IndexFailure);

export interface RetrieveRequest {
  lang: string;
  query: string;
  type?: string | null;
  recipient?: string | null;
  k?: number | null;
}

export interface RetrievedExemplar {
  id: string;
  lang: string;
  type: string | null;
  recipientCategory: string | null;
  recipientAlias: string | null;
  tone: string | null;
  date: string | null;
  source: string;
  weight: number;
  threadId: string | null;
  sourceId: string | null;
  isHoldout: boolean;
  bm25Rank: number | null;
  vectorRank: number | null;
  rrfScore: number;
  recencyWeight: number;
  sourceWeight: number;
  finalScore: number;
  subject: string;
  greeting: string;
  body: string;
  signoff: string;
  wrapped: string;
}

export interface RetrieveResult {
  query: string;
  filters: { lang: string; type: string | null; recipient: string | null };
  k: number;
  excludeHoldout: boolean;
  rrfK: number;
  tokenBudget: number;
  halfLifeDays: number;
  vectorUsed: boolean;
  embedder: IndexEmbedderInfo;
  counts: { candidates: number; bm25: number; vector: number; selected: number };
  results: RetrievedExemplar[];
  context: string;
  estimatedTokens: number;
  vectorSkipped?: string;
}

export type RetrieveOutcome =
  | { status: "ok"; result: RetrieveResult }
  | ({ status: "failure" } & IndexFailure);

export interface IndexProgress {
  stage: string;
  done?: number | null;
  total?: number | null;
  doneBytes?: number | null;
  totalBytes?: number | null;
  model?: string | null;
  file?: string | null;
  fileIndex?: number | null;
  fileCount?: number | null;
  holdout?: number | null;
}


export type StatsThinState = "ok" | "thin" | "too_thin";

export interface StatsPercentiles {
  min: number;
  p10: number;
  p25: number;
  p50: number;
  p75: number;
  p90: number;
  max: number;
  mean: number;
}

export interface StatsNoise {
  shortEmailThresholdWords: number;
  shortEmails: number;
  shortShare: number;
  noisy: boolean;
  notes: string[];
}

export interface StatsLength {
  wordCount: StatsPercentiles;
  paragraphCount: StatsPercentiles;
}

export interface StatsFrequencyEntry {
  text: string;
  count: number;
  share: number;
}

export interface StatsGreetings {
  withGreeting: number;
  share: number;
  top: StatsFrequencyEntry[];
}

export interface StatsSignoffs {
  withSignoff: number;
  share: number;
  top: StatsFrequencyEntry[];
}

export interface StatsQuestions {
  emailsWithQuestion: number;
  rate: number;
  questionMarks: number;
  marksPerEmail: number;
}

export interface StatsPunctuationEntry {
  count: number;
  perEmail: number;
}

export interface StatsPunctuation {
  exclamation: StatsPunctuationEntry;
  comma: StatsPunctuationEntry;
  arabicComma: StatsPunctuationEntry;
  question: StatsPunctuationEntry;
  arabicQuestion: StatsPunctuationEntry;
  period: StatsPunctuationEntry;
  ellipsis: StatsPunctuationEntry;
  semicolon: StatsPunctuationEntry;
  colon: StatsPunctuationEntry;
}

export interface StatsEmoji {
  count: number;
  emails: number;
  share: number;
  perEmail: number;
  top: { emoji: string; count: number }[];
}

export interface StatsRecencyWeighted {
  halfLifeDays: number;
  now: string;
  totalWeight: number;
  recent12MonthsShare: number;
  questionRate: number;
  meanWords: number;
  meanParagraphs: number;
  exclamationPerEmail: number;
  topGreeting: string | null;
  topSignoff: string | null;
}

export interface StatsDigits {
  arabicIndic: number;
  persian: number;
  ascii: number;
  dominant: string;
  emailsWithArabicIndic: number;
  emailsWithAsciiDigits: number;
  shareEmailsWithDigits: number;
}

export interface StatsArabicPunctuation {
  arabicComma: number;
  asciiComma: number;
  arabicQuestion: number;
  asciiQuestion: number;
  arabicSemicolon: number;
  asciiSemicolon: number;
  commaStyle: string;
  questionStyle: string;
}

export interface StatsHonorifics {
  count: number;
  emails: number;
  share: number;
  tokens: { text: string; count: number }[];
}

export interface StatsTashkeel {
  marks: number;
  emails: number;
  share: number;
}

export interface StatsArabizi {
  tokens: number;
  emails: number;
  share: number;
  topTokens: { token: string; count: number }[];
}

export interface StatsCodeSwitching {
  emailsWithLatin: number;
  share: number;
  latinTokens: number;
  avgPerEmail: number;
  byKind: {
    business: number;
    technical: number;
    abbreviations: number;
    general: number;
  };
  topTerms: { term: string; kind: string; count: number }[];
  latinScript: { tokens: number; emails: number };
  transliterated: {
    tokens: number;
    emails: number;
    share: number;
    topTerms: { term: string; english: string; count: number }[];
  };
}

export interface StatsArabicHabits {
  digits: StatsDigits;
  punctuation: StatsArabicPunctuation;
  honorifics: StatsHonorifics;
  tashkeel: StatsTashkeel;
  tatweel: StatsTashkeel;
  arabizi: StatsArabizi;
  codeSwitching: StatsCodeSwitching;
}

export interface StatsLanguageBucket {
  language: string;
  emailCount: number;
  dateRange: { from: string | null; to: string | null };
  thin: boolean;
  tooThin: boolean;
  thinState: StatsThinState;
  notes: string[];
  noise: StatsNoise;
  length: StatsLength;
  greetings: StatsGreetings;
  signoffs: StatsSignoffs;
  questions: StatsQuestions;
  punctuation: StatsPunctuation;
  emoji: StatsEmoji;
  recencyWeighted: StatsRecencyWeighted;
  arabicHabits?: StatsArabicHabits;
}

export interface StatsThresholds {
  thinBelowEmails: number;
  tooThinBelowEmails: number;
  shortEmailWords: number;
  sampleTargetFull: number;
  sampleTargetQuick: number;
  recencyHalfLifeDays: number;
}

export interface StatsSampleMeta {
  language: string;
  mode: string;
  target: number;
  provisional: boolean;
  count: number;
  seed: number;
  path: string;
}

export interface StatsReport {
  status: string;
  schema: number;
  generatedAt: string;
  seed: number;
  mode: string;
  source: string;
  holdoutExcluded: boolean;
  thresholds: StatsThresholds;
  languages: Record<string, StatsLanguageBucket>;
  samples: Record<string, StatsSampleMeta>;
  paths: {
    stats: string;
    samples: Record<string, string>;
  };
}

export interface AnalysisLanguageView {
  language: string;
  label: string;
  emailCount: number;
  thin: boolean;
  tooThin: boolean;
  thinState: StatsThinState;
  thinMessage: string | null;
  needsMoreSamples: boolean;
  provisional: boolean;
  profileBuilt: boolean;
  profilePath: string;
  profileMarkdown: string | null;
  generatedAt: string | null;
  sampleCount: number | null;
  sampleTarget: number;
  mode: string | null;
  defaultsNote: string | null;
  feedbackPath: string | null;
  problem: string | null;
}

export interface AnalysisSnapshot {
  workspacePath: string;
  hasStats: boolean;
  statsPath: string;
  stats: StatsReport | null;
  generatedAt: string | null;
  mode: string | null;
  seed: number | null;
  problem: string | null;
  languages: Record<string, AnalysisLanguageView>;
}

export interface AnalysisResult {
  mode: string;
  seed: number;
  generatedAt: string;
  statsPath: string;
  composerCalls: number;
  profilesWritten: string[];
  languages: Record<string, AnalysisLanguageView>;
}

export type AnalysisErrorCode =
  | "missing_bundle"
  | "workspace_missing"
  | "no_emails"
  | "invalid_request"
  | "composer_unavailable"
  | "composer_not_signed_in"
  | "composer_limit"
  | "composer_key_missing"
  | "composer_auth_failed"
  | "composer_credits_exhausted"
  | "composer_rate_limited"
  | "composer_timeout"
  | "composer_network"
  | "empty_output"
  | "prompt_invalid"
  | "invalid_profile"
  | "timeout"
  | "malformed_output"
  | "invocation_failed"
  | "store_failed";

export interface AnalysisFailure {
  code: AnalysisErrorCode;
  title: string;
  message: string;
  hint: string;
  canSwitchToFallback?: boolean;
  canSwitchToFree?: boolean;
}

export type AnalysisOutcome =
  | { status: "analyzed"; result: AnalysisResult; snapshot: AnalysisSnapshot }
  | ({ status: "failure" } & AnalysisFailure);


export type ReplyLanguage = "en" | "ar" | "mixed";

export type ReplyTone = "friendly" | "neutral" | "angry" | "urgent";

export interface ReplyAnalysis {
  text: string;
  senderCategory: string;
  language: ReplyLanguage;
  tone: ReplyTone;
  questionsRequests: string[];
  deadlines: string[];
  clarifyingQuestion: string | null;
}

export interface ReplyTypeInfo {
  id: string;
  label: string;
  emailType?: string;
}

export interface ReplyExemplar {
  id: string;
  lang: string;
  type: string | null;
  tone: string | null;
  recipientCategory: string | null;
  recipientAlias: string | null;
  date: string | null;
  source: string;
  subject: string;
  greeting: string;
  body: string;
  signoff: string;
  wrapped: string;
}

export type ReplyRetrievalStatus = "ok" | "empty" | "no_index" | "unavailable";

export interface ReplyRetrieval {
  status: ReplyRetrievalStatus;
  reason: string | null;
  lang: string;
  tone: string;
  type: string | null;
  typeApplied: boolean;
  toneApplied: boolean;
  context: string;
  exemplars: ReplyExemplar[];
}

export interface ReplyPaths {
  inbox: string;
  intakeState: string;
  placeholderMap: string;
}

export interface ReplyIntakeResult {
  schema: number;
  savedAt: string;
  redactedPreview: string;
  injectionFlagged: boolean;
  injectionWarning: string | null;
  detectedLanguage: ReplyLanguage;
  recipientAlias?: string | null;
  analysis: ReplyAnalysis;
  replyType: ReplyTypeInfo;
  retrieval: ReplyRetrieval;
  paths: ReplyPaths;
}

export type ReplyErrorCode =
  | "missing_bundle"
  | "workspace_missing"
  | "incoming_too_large"
  | "redaction_failed"
  | "audit_hits"
  | "composer_failed"
  | "composer_limit"
  | "composer_key_missing"
  | "composer_auth_failed"
  | "composer_credits_exhausted"
  | "composer_rate_limited"
  | "composer_timeout"
  | "composer_network"
  | "analysis_unreadable"
  | "timeout"
  | "malformed_output"
  | "invocation_failed"
  | "store_failed";

export interface ReplyFailure {
  code: ReplyErrorCode;
  title: string;
  message: string;
  hint: string;
  canSwitchToFallback?: boolean;
  canSwitchToFree?: boolean;
}

export type ReplyOutcome =
  | { status: "analyzed"; result: ReplyIntakeResult }
  | { status: "empty"; message: string }
  | ({ status: "failure" } & ReplyFailure);

export interface RecipientNotesView {
  language: string;
  languages: Record<string, number>;
  register: string;
  greetingPattern: string;
  signoffPattern: string;
  status: string;
  identityResolved: boolean;
  notes: string[];
}

export interface RecipientAliasView {
  alias: string;
  category: string;
  inferredCategory: string;
  confirmed: boolean;
  source: string;
  confidence: string;
  status: string;
  emailCount: number;
  domainType: string;
  languages: Record<string, number>;
  evidence: string[];
  notes: RecipientNotesView | null;
}

export interface RecipientCategoryView {
  label: string;
  aliases: string[];
  aliasCount: number;
  emailCount: number;
  confidence: string;
  status: string;
  confirmed: boolean;
  evidence: string[];
}

export interface RecipientsSnapshot {
  workspacePath: string;
  hasState: boolean;
  hasPeople: boolean;
  statePath: string;
  markdownPath: string;
  peoplePath: string;
  markdown: string | null;
  generatedAt: string | null;
  updatedAt: string | null;
  peopleGeneratedAt: string | null;
  peopleNoData: boolean;
  problem: string | null;
  standardCategories: string[];
  categories: RecipientCategoryView[];
  aliases: RecipientAliasView[];
  totalAliases: number;
  totalEmails: number;
}

export type RecipientsErrorCode =
  | "missing_bundle"
  | "workspace_missing"
  | "no_emails"
  | "no_recipients"
  | "state_missing"
  | "state_invalid"
  | "unknown_alias"
  | "unknown_category"
  | "category_exists"
  | "invalid_category"
  | "timeout"
  | "malformed_output"
  | "invocation_failed"
  | "store_failed";

export interface RecipientsFailure {
  code: RecipientsErrorCode;
  title: string;
  message: string;
  hint: string;
}

export type RecipientsOutcome =
  | { status: "updated"; snapshot: RecipientsSnapshot }
  | ({ status: "failure" } & RecipientsFailure);

export interface EmailTypeVariationView {
  id: string;
  name: string;
  description: string;
  share: number;
  count: number;
  skeleton: string;
  lengthP10: number;
  lengthP90: number;
  exampleIds: string[];
}

export interface EmailTypeLanguageView {
  language: string;
  count: number;
  share: number;
  thin: boolean;
  whenUsed: string;
  markdownPath: string;
  variations: EmailTypeVariationView[];
}

export interface EmailTypeView {
  id: string;
  label: string;
  languages: Record<string, EmailTypeLanguageView>;
}

export interface WeightEntryView {
  typeId: string;
  language: string;
  variationId: string;
  name: string;
  weight: number;
  observedShare: number;
  count: number;
  picks: number;
}

export interface WeightsSummaryView {
  path: string;
  hasFile: boolean;
  schema: number;
  updatedAt: string | null;
  minShare: number;
  smoothing: string;
  entries: WeightEntryView[];
  problem: string | null;
}

export interface AvoidPhrasesView {
  path: string;
  phrases: string[];
  removed: string[];
  count: number;
}

export interface SignatureView {
  language: string;
  path: string;
  found: boolean;
  template: string;
  count: number;
  source: string;
}

export interface ComposerLabelsView {
  status: string;
  calls: number;
  note: string | null;
}

export interface EmailTypesSnapshot {
  workspacePath: string;
  hasState: boolean;
  statePath: string;
  weightsPath: string;
  avoidPhrasesPath: string;
  generatedAt: string | null;
  updatedAt: string | null;
  problem: string | null;
  thinBelowEmails: number;
  totalEmails: number;
  languages: Record<string, number>;
  types: EmailTypeView[];
  typeFiles: string[];
  weights: WeightsSummaryView;
  avoidPhrases: AvoidPhrasesView;
  signatures: Record<string, SignatureView>;
  replyTypeMap: Record<string, string>;
  composerLabels: ComposerLabelsView;
}

export interface EmailTypesResult {
  generatedAt: string;
  updatedAt: string;
  composerCalls: number;
  labelsStatus: string;
  typesCount: number;
  typeFiles: string[];
  indexUpdated: number;
  composerNote: string | null;
}

export type EmailTypesErrorCode =
  | "missing_bundle"
  | "workspace_missing"
  | "no_emails"
  | "state_missing"
  | "state_invalid"
  | "invalid_labels"
  | "prompt_invalid"
  | "composer_unavailable"
  | "composer_not_signed_in"
  | "composer_limit"
  | "composer_key_missing"
  | "composer_auth_failed"
  | "composer_credits_exhausted"
  | "composer_rate_limited"
  | "composer_timeout"
  | "composer_network"
  | "timeout"
  | "malformed_output"
  | "invocation_failed"
  | "store_failed";

export interface EmailTypesFailure {
  code: EmailTypesErrorCode;
  title: string;
  message: string;
  hint: string;
  canSwitchToFallback?: boolean;
  canSwitchToFree?: boolean;
}

export type EmailTypesOutcome =
  | { status: "analyzed"; result: EmailTypesResult; snapshot: EmailTypesSnapshot }
  | ({ status: "failure" } & EmailTypesFailure);

export interface AnswerBankValueView {
  value: string;
  count: number;
  firstUsed: string;
  lastUsed: string;
  recipientAliases: string[];
  recipientCategories: string[];
  sourceIds: string[];
}

export interface SensitivityChangeView {
  from: string;
  to: string;
  at: string;
}

export interface AnswerBankEntryView {
  id: string;
  topic: string;
  topicLabel: string;
  lang: string;
  answerPattern: string;
  valuesSeen: AnswerBankValueView[];
  lastUsed: string;
  firstUsed: string;
  recipientCategories: string[];
  recipientAliases: string[];
  sourceIds: string[];
  sensitivity: "LOW" | "MASKED" | string;
  count: number;
  classSource: string;
  sensitivityHistory: SensitivityChangeView[];
}

export interface Checkpoint2RowView {
  entryId: string;
  topic: string;
  topicLabel: string;
  lang: string;
  count: number;
  sensitivity: string;
}

export interface AnswerBankCounts {
  entries: number;
  low: number;
  masked: number;
  values: number;
}

export interface AnswerBankSnapshot {
  workspacePath: string;
  hasBank: boolean;
  bankPath: string;
  statePath: string;
  generatedAt: string | null;
  updatedAt: string | null;
  problem: string | null;
  entries: AnswerBankEntryView[];
  summary: Checkpoint2RowView[];
  counts: AnswerBankCounts;
  neverStoreSkipped: number;
  languages: Record<string, number>;
  policy: Record<string, string[]>;
}

export interface AnswerBankResult {
  action: string;
  generatedAt: string;
  updatedAt: string;
  counts: AnswerBankCounts;
  neverStoreSkipped: number;
  languages: Record<string, number>;
  entryId: string | null;
  sensitivity: string | null;
  factsMigrated: number | null;
  factsRemoved: number | null;
}

export type AnswerBankErrorCode =
  | "missing_bundle"
  | "workspace_missing"
  | "no_emails"
  | "state_missing"
  | "state_invalid"
  | "unknown_entry"
  | "invalid_sensitivity"
  | "invalid_language"
  | "invalid_query"
  | "invalid_recipient"
  | "invalid_k"
  | "timeout"
  | "malformed_output"
  | "invocation_failed"
  | "store_failed";

export interface AnswerBankFailure {
  code: AnswerBankErrorCode;
  title: string;
  message: string;
  hint: string;
}

export type AnswerBankOutcome =
  | { status: "extracted"; result: AnswerBankResult; snapshot: AnswerBankSnapshot }
  | { status: "updated"; result: AnswerBankResult; snapshot: AnswerBankSnapshot }
  | ({ status: "failure" } & AnswerBankFailure);

export interface SuggestionValueView {
  value: string;
  count: number;
  firstUsed: string;
  lastUsed: string;
  recipientAliases: string[];
  recipientCategories: string[];
  sourceIds: string[];
  usedWithRecipient: boolean;
  fromOtherRecipients: boolean;
  outdated: boolean;
  outdatedNote: string | null;
  mostRecent: boolean;
}

export interface SuggestionChangeView {
  from: string;
  to: string;
  date: string;
}

export interface AnswerSuggestionView {
  entryId: string;
  topic: string;
  topicLabel: string;
  lang: string;
  sensitivity: string;
  answerPattern: string;
  source: string;
  label: string;
  fromOtherRecipients: boolean;
  patternLevel: boolean;
  timesUsed: number;
  firstUsed: string;
  lastUsed: string;
  recipientCategories: string[];
  recipientAliases: string[];
  sourceIds: string[];
  outdated: boolean;
  outdatedNote: string | null;
  changed: boolean;
  change: SuggestionChangeView | null;
  changeNote: string | null;
  values: SuggestionValueView[];
  score: number;
  rankPenalty?: number;
  rankLowered?: boolean;
  rejectionCount?: number;
}

export interface SuggestionResult {
  status: string;
  lang: string;
  query: string;
  recipient: string;
  k: number;
  count: number;
  candidates: number;
  suggestions: AnswerSuggestionView[];
}

export type SuggestionOutcome =
  | { status: "suggested"; result: SuggestionResult }
  | ({ status: "failure" } & AnswerBankFailure);

export interface AcceptedSuggestion {
  entryId?: string;
  topic?: string;
  value: string;
  source?: string | null;
  sensitivity?: string | null;
}

export interface DraftRequestInput {
  type: string;
  language: string;
  recipient: string;
  context: string;
  contextSendAsTyped: boolean;
  acceptedSuggestions?: AcceptedSuggestion[];
}

export interface DraftRequestSaved {
  type: string;
  language: string;
  recipient: string;
  recipientCategory: string | null;
  recipientAlias: string | null;
  context: string;
  contextSendAsTyped: boolean;
  contextRedacted: boolean;
  contextPlaceholders: string[];
  rawContextInPrivateZone: boolean;
  privateRequestPath: string | null;
}

export interface VariationSlotView {
  index: number;
  variationId: string | null;
  label: string;
  description: string;
  skeleton: string | null;
  lengthP10: number | null;
  lengthP90: number | null;
  extrapolation: boolean;
  weight: number | null;
}

export interface CheckIssueView {
  code: string;
  message: string;
}

export interface DraftOptionChecksView {
  voicePassed: boolean;
  voiceIssues: CheckIssueView[];
  factPassed: boolean;
  factIssues: CheckIssueView[];
  placeholders: string[];
  passed: boolean;
}

export interface DraftOptionView {
  index: number;
  variationId: string | null;
  variationLabel: string;
  description: string;
  subject: string;
  body: string;
  signature: string;
  isExtrapolation: boolean;
  placeholders: string[];
  checks: DraftOptionChecksView;
}

export interface DraftChecksSummaryView {
  voicePassed: boolean;
  factPassed: boolean;
  allPassed: boolean;
  fixRounds: number;
  composerCalls: number;
  unresolvedLine: string | null;
  voiceSummary: string;
  factSummary: string;
  factReplacements: string[];
}

export interface DraftExemplarView {
  id: string;
  lang: string | null;
  type: string | null;
  recipientCategory: string | null;
  subject: string;
  greeting: string;
  body: string;
  signoff: string;
  wrapped: string;
}

export interface DraftRetrievalView {
  status: string;
  reason: string | null;
  lang: string;
  type: string | null;
  recipientFilter: string | null;
  context: string;
  exemplars: DraftExemplarView[];
  exemplarIds: string[];
}

export interface DraftPathsView {
  draftsDir: string;
  draftFile: string;
  pending: string;
  privateRequest: string | null;
}

export interface DraftView {
  schema: number;
  id: string;
  createdAt: string;
  mode: string;
  request: DraftRequestSaved;
  acceptedSuggestions: AcceptedSuggestion[];
  options: DraftOptionView[];
  checks: DraftChecksSummaryView;
  exemplarIds: string[];
  retrieval: DraftRetrievalView;
  variationPlan: VariationSlotView[];
  type: string;
  requestedType: string;
  typeUnknown: boolean;
  proposedType: string | null;
  notes: string[];
  paths: DraftPathsView;
  /** Present only on `mode: "reply"` Drafts (ticket 18). */
  reply?: ReplyDraftInfoView | null;
}

export interface DraftTypeOptionView {
  id: string;
  label: string;
  languages: string[];
  thinLanguages: string[];
}

export interface DraftRecipientAliasView {
  alias: string;
  category: string;
}

export interface DraftSnapshotPathsView {
  draftsDir: string;
  pending: string;
  privateDraftsDir: string;
}

export interface DraftSnapshot {
  workspacePath: string;
  drafts: DraftView[];
  pendingDraftId: string | null;
  types: DraftTypeOptionView[];
  languages: string[];
  recipientCategories: string[];
  recipientAliases: DraftRecipientAliasView[];
  paths: DraftSnapshotPathsView;
  problem: string | null;
}

export type DraftErrorCode =
  | "missing_bundle"
  | "workspace_missing"
  | "invalid_request"
  | "prompt_invalid"
  | "redaction_failed"
  | "audit_hits"
  | "composer_unavailable"
  | "composer_not_signed_in"
  | "composer_limit"
  | "composer_key_missing"
  | "composer_auth_failed"
  | "composer_credits_exhausted"
  | "composer_rate_limited"
  | "composer_timeout"
  | "composer_network"
  | "empty_output"
  | "malformed_output"
  | "invalid_options"
  | "timeout"
  | "invocation_failed"
  | "checks_failed"
  | "store_failed";

export interface DraftFailure {
  code: DraftErrorCode;
  title: string;
  message: string;
  hint: string;
  canSwitchToFallback?: boolean;
  canSwitchToFree?: boolean;
}

export type DraftOutcome =
  | { status: "generated"; draft: DraftView; snapshot: DraftSnapshot }
  | { status: "invalid"; field: string; message: string }
  | ({ status: "failure" } & DraftFailure);

export interface RestoreSelectionView {
  placeholder: string;
  value: string;
}

export interface RestoreCandidateView {
  value: string;
  kind: string;
  count: number;
  firstUsed: string;
  lastUsed: string;
  source: string;
  entryId: string | null;
  topic: string | null;
  provenance: string;
}

export interface RestorePlaceholderView {
  placeholder: string;
  kind: string;
  candidates: RestoreCandidateView[];
  manualFill: boolean;
}

export interface RestoreOptionView {
  index: number;
  variationLabel: string;
  subject: string;
  body: string;
  placeholders: RestorePlaceholderView[];
}

export interface RestoreSnapshotPathsView {
  restoredDir: string;
  facts: string;
  placeholderMap: string;
}

export interface RestoreSnapshot {
  draftId: string;
  draftMode: string;
  recipientAlias: string | null;
  recipientCategory: string | null;
  recipientLabel: string;
  options: RestoreOptionView[];
  paths: RestoreSnapshotPathsView;
  notes: string[];
  problem: string | null;
}

export interface RestorePreviewView {
  draftId: string;
  optionIndex: number;
  subject: string;
  body: string;
  text: string;
  applied: RestoreSelectionView[];
  remainingPlaceholders: string[];
  manualFill: string[];
}

export type RestoreErrorCode =
  | "workspace_missing"
  | "invalid_draft_id"
  | "draft_not_found"
  | "draft_invalid"
  | "invalid_option"
  | "invalid_selection"
  | "private_data_invalid"
  | "clipboard_failed"
  | "save_failed";

export interface RestoreFailure {
  code: RestoreErrorCode;
  title: string;
  message: string;
  hint: string;
}

export type RestoreSnapshotOutcome =
  | { status: "snapshot"; snapshot: RestoreSnapshot }
  | ({ status: "failure" } & RestoreFailure);

export type RestorePreviewOutcome =
  | { status: "previewed"; preview: RestorePreviewView }
  | ({ status: "failure" } & RestoreFailure);

export type RestoreCopyOutcome =
  | { status: "copied"; preview: RestorePreviewView; clipboard: string }
  | ({ status: "failure" } & RestoreFailure);

export type RestoreSaveOutcome =
  | { status: "saved"; preview: RestorePreviewView; path: string; savedAt: string }
  | ({ status: "failure" } & RestoreFailure);

export interface ReplyIncomingSummary {
  type: string;
  tone: string;
  senderCategory: string;
}

export interface ReplyOptionCoverageView {
  index: number;
  passed: boolean;
  answered: number;
  total: number;
  unanswered: number[];
  issues: CheckIssueView[];
}

export interface ReplyCoverageSummaryView {
  passed: boolean;
  totalQuestions: number;
  answeredQuestions: number;
  options: ReplyOptionCoverageView[];
  summary: string;
}

export interface ReplyDraftInfoView {
  incomingSummary: ReplyIncomingSummary;
  replyType: ReplyTypeInfo;
  incomingLanguage: string;
  effectiveLanguage: string;
  languageOverridden: boolean;
  coverage: ReplyCoverageSummaryView;
}

export interface ReplyDraftInput {
  language?: string | null;
  acceptedSuggestions?: AcceptedSuggestion[];
}

export type ReplyDraftErrorCode =
  | "missing_bundle"
  | "workspace_missing"
  | "intake_missing"
  | "intake_invalid"
  | "invalid_request"
  | "prompt_invalid"
  | "composer_unavailable"
  | "composer_not_signed_in"
  | "composer_limit"
  | "composer_key_missing"
  | "composer_auth_failed"
  | "composer_credits_exhausted"
  | "composer_rate_limited"
  | "composer_timeout"
  | "composer_network"
  | "empty_output"
  | "malformed_output"
  | "invalid_options"
  | "timeout"
  | "invocation_failed"
  | "checks_failed"
  | "store_failed";

export interface ReplyDraftFailure {
  code: ReplyDraftErrorCode;
  title: string;
  message: string;
  hint: string;
  canSwitchToFallback?: boolean;
  canSwitchToFree?: boolean;
}

export type ReplyDraftOutcome =
  | { status: "generated"; draft: DraftView; snapshot: DraftSnapshot }
  | { status: "invalid"; field: string; message: string }
  | ({ status: "failure" } & ReplyDraftFailure);

export interface ReplyQuestionSuggestionView {
  index: number;
  text: string;
  needsFact: boolean;
  suggestions: AnswerSuggestionView[];
  historyLine: string | null;
  note: string | null;
}

export interface ReplyQuestionSuggestionsView {
  language: string;
  recipient: string;
  questions: ReplyQuestionSuggestionView[];
  note: string | null;
}

export type ReplyQuestionSuggestionsOutcome =
  | { status: "suggested"; view: ReplyQuestionSuggestionsView }
  | { status: "invalid"; field: string; message: string }
  | ({ status: "failure" } & ReplyDraftFailure);

export interface DraftHistoryExchangeView {
  date: string;
  topic: string;
  answerPattern: string;
  emailId: string;
  sourceId: string;
  sensitivity: string;
}

export interface DraftSuggestionsView {
  language: string;
  recipient: string;
  suggestions: AnswerSuggestionView[];
  historyLine: string | null;
  history: DraftHistoryExchangeView[];
  note: string | null;
}

export type DraftSuggestionsOutcome =
  | { status: "suggested"; view: DraftSuggestionsView }
  | { status: "invalid"; field: string; message: string }
  | {
      status: "failure";
      code: string;
      title: string;
      message: string;
      hint: string;
    };

export interface CustomSuggestionAnswer {
  topic: string;
  text: string;
}

export interface SuggestionAnswersInput {
  language: string;
  recipient: string;
  selected: AcceptedSuggestion[];
  custom: CustomSuggestionAnswer[];
}

export interface RejectedSuggestionAnswer {
  topic: string;
  reason: string;
}

export interface SuggestionLearningEvent {
  kind: string;
  entryId: string;
  topic: string;
  sensitivity: string;
  value: string | null;
  source: string;
  recipient: string;
}

export type SuggestionAnswersOutcome =
  | {
      status: "applied";
      acceptedSuggestions: AcceptedSuggestion[];
      customAnswers: AcceptedSuggestion[];
      rejected: RejectedSuggestionAnswer[];
      events: SuggestionLearningEvent[];
      pendingPath: string;
    }
  | { status: "invalid"; field: string; message: string }
  | {
      status: "failure";
      code: string;
      title: string;
      message: string;
      hint: string;
    };

export interface LearningPickInput {
  draftId: string;
  optionIndex: number;
  critique?: string | null;
}

export interface LearningEditInput {
  draftId: string;
  optionIndex: number;
  subject: string;
  body: string;
  critique?: string | null;
}

export interface LearningFinalInput {
  draftId: string;
  optionIndex: number;
  subject: string;
  body: string;
}

export interface LearningTextPairView {
  subject: string;
  body: string;
}

export interface LearningDiffView {
  originalWords: number;
  finalWords: number;
  wordDelta: number;
  removedPhrases: string[];
  addedPhrases: string[];
  greetingBefore: string;
  greetingAfter: string;
  greetingChanged: boolean;
  signoffBefore: string;
  signoffAfter: string;
  signoffChanged: boolean;
  subjectChanged: boolean;
}

export interface LearningWeightChangeView {
  variationId: string;
  label: string;
  before: number;
  after: number;
  picks: number;
}

export interface LearningCategoryPreferenceView {
  category: string;
  variationId: string;
  label: string;
  streak: number;
  weights: Record<string, number>;
}

export interface LearningWeightsView {
  updated: boolean;
  minShare: number;
  changes: LearningWeightChangeView[];
  categoryPreference: LearningCategoryPreferenceView | null;
}

export interface LearningEditResultView {
  editId: string;
  privatePath: string;
  feedbackPath: string;
  original: LearningTextPairView;
  final: LearningTextPairView;
  diff: LearningDiffView;
  critiqueProvided: boolean;
  critique: string | null;
}

export interface LearningFinalResultView {
  finalId: string;
  indexId: string;
  privatePath: string;
  feedbackPath: string;
  approvedDraftsPath: string;
  indexPath: string;
  promoted: boolean;
  source: string;
  subject: string;
  body: string;
  greeting: string;
  signoff: string;
  capFraction: number;
}

export interface LearningResultView {
  action: string;
  summary: string;
  draftId: string;
  mode: string;
  type: string;
  language: string;
  recipientCategory: string;
  chosenOption: number;
  chosenVariationId: string | null;
  chosenVariationLabel: string;
  snapshotPath: string;
  changelogPath: string;
  choicesPath: string | null;
  editsPath: string | null;
  finalsPath: string | null;
  avoidedPhrasesAdded: string[];
  weights: LearningWeightsView;
  lesson?: LearningLessonView | null;
  edit: LearningEditResultView | null;
  final: LearningFinalResultView | null;
}

export type LearningErrorCode =
  | "missing_bundle"
  | "workspace_missing"
  | "invalid_request"
  | "draft_not_found"
  | "draft_invalid"
  | "weights_missing"
  | "weights_invalid"
  | "audit_hits"
  | "index_invalid"
  | "timeout"
  | "malformed_output"
  | "invocation_failed"
  | "store_failed";

export interface LearningFailureView {
  code: LearningErrorCode | string;
  title: string;
  message: string;
  hint: string;
}

export type LearningOutcome =
  | { status: "completed"; result: LearningResultView }
  | { status: "invalid"; field: string; message: string }
  | ({ status: "failure" } & LearningFailureView);

// ---------------------------------------------------------------------------
// Ticket 20: suggestion feedback + Lessons
// ---------------------------------------------------------------------------

export interface SuggestionRejectionInput {
  entryId: string;
  topic: string;
  lang?: string | null;
}

export interface SuggestionChangeInput {
  entryId: string;
  topic: string;
  from: string;
  toText: string;
}

export interface SuggestionFeedbackInput {
  language: string;
  recipient: string;
  recipientCategory?: string | null;
  events?: SuggestionLearningEvent[];
  selected?: AcceptedSuggestion[];
  custom?: CustomSuggestionAnswer[];
  rejected?: SuggestionRejectionInput[];
  changes?: SuggestionChangeInput[];
}

export interface SuggestionFeedbackCountsView {
  accepted: number;
  custom: number;
  changes: number;
  totalAccepted: number;
  rejections: number;
  neverStoreRejected: number;
  rejectedCustom: number;
  entriesUpdated: number;
}

export interface SuggestionFeedbackValueView {
  entryId: string;
  topic: string;
  lang: string;
  kind: string;
  sensitivity: string;
  value: string;
  count: number;
  lastUsed: string;
}

export interface SuggestionFeedbackChangeView {
  entryId: string;
  topic: string;
  from: string;
  to: string;
  date: string;
}

export interface SuggestionFeedbackRejectionView {
  topic: string;
  lang: string;
  count: number;
  lastRejectedAt: string;
  rankPenalty: number;
  rankLowered: boolean;
}

export interface SuggestionFeedbackRejectedCustomView {
  topic: string;
  reason: string;
  source: string;
}

export interface SuggestionFeedbackResultView {
  action: string;
  summary: string;
  snapshotPath: string;
  changelogPath: string;
  feedbackPath: string;
  language: string;
  recipient: string;
  counts: SuggestionFeedbackCountsView;
  acceptedValues: SuggestionFeedbackValueView[];
  changes: SuggestionFeedbackChangeView[];
  rejections: SuggestionFeedbackRejectionView[];
  rejectedCustom: SuggestionFeedbackRejectedCustomView[];
}

export type SuggestionFeedbackOutcome =
  | {
      status: "applied";
      result: SuggestionFeedbackResultView;
      snapshot: AnswerBankSnapshot;
    }
  | { status: "invalid"; field: string; message: string }
  | {
      status: "failure";
      code: string;
      title: string;
      message: string;
      hint: string;
    };

export interface LessonProvenanceView {
  source: string;
  editId: string;
  mode: string;
  reason: string;
  occurrences: number;
  firstSeenAt: string;
  lastSeenAt: string;
  explicitMarker: boolean;
  editIds: string[];
}

export interface LessonRuleView {
  id: string;
  text: string;
  kind: string;
  lang: string;
  topicKey: string;
  patternKey: string;
  active: boolean;
  createdAt: string;
  updatedAt: string;
  provenance: LessonProvenanceView;
  supersedes: string[];
  supersededBy: string | null;
  supersededAt: string | null;
}

export interface LessonPendingQuestionView {
  id: string;
  question: string;
  proposedRule: string;
  kind: string;
  lang: string;
  topicKey: string;
  patternKey: string;
  editId: string;
  mode: string;
  createdAt: string;
  occurrences: number;
  status: string;
}

export interface LessonLogEntryView {
  at: string;
  editId: string;
  mode: string;
  outcome: string;
  reason?: string | null;
  patternKey?: string | null;
  proposedRule?: string | null;
  ruleId?: string | null;
  questionId?: string | null;
  conflicts?: string[];
  summary: string;
}

export interface LessonConflictSupersededView {
  id: string;
  text: string;
}

export interface LessonConflictView {
  superseded: LessonConflictSupersededView[];
  newerWins: boolean;
}

export interface LearningLessonView {
  action: string;
  outcome: string;
  summary: string;
  rule: LessonRuleView | null;
  pendingQuestion: LessonPendingQuestionView | null;
  conflict: LessonConflictView | null;
  loggedOnly: boolean;
  snapshotPath: string;
  logPath: string;
  lessonsPath: string;
  stateError?: boolean;
}

export interface LessonsSnapshot {
  workspacePath: string;
  hasState: boolean;
  updatedAt: string;
  rules: LessonRuleView[];
  inactiveRules: LessonRuleView[];
  pending: LessonPendingQuestionView[];
  log: LessonLogEntryView[];
  markdown: string;
  questionText: string;
  counts: { activeRules: number; pending: number; logged: number };
  paths: { lessons: string; state: string; changelog: string };
  problem: string | null;
}

export type LessonsSnapshotOutcome =
  | { status: "snapshot"; snapshot: LessonsSnapshot }
  | {
      status: "failure";
      code: string;
      title: string;
      message: string;
      hint: string;
    };

export interface LessonConfirmInput {
  questionId: string;
  decision: "accept" | "decline";
}

export interface LessonConfirmResultView {
  action: string;
  decision: string;
  outcome: string;
  summary: string;
  rule: LessonRuleView | null;
  pendingQuestion: LessonPendingQuestionView | null;
  conflict: LessonConflictView | null;
  snapshotPath: string;
  changelogPath: string;
  lessonsPath: string;
  logPath: string;
}

export type LessonConfirmOutcome =
  | {
      status: "completed";
      result: LessonConfirmResultView;
      snapshot: LessonsSnapshot;
    }
  | { status: "invalid"; field: string; message: string }
  | {
      status: "failure";
      code: string;
      title: string;
      message: string;
      hint: string;
    };
