import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Mock } from "vitest";

import { invoke } from "@tauri-apps/api/core";
import App from "./App";
import IndexScreen from "./IndexScreen";
import type { IndexApi } from "./indexApi";
import type {
  BuildIndexOutcome,
  EmbeddingDecisionOutcome,
  EmbeddingModelInfo,
  FreeModelProfile,
  IndexBuildReport,
  IndexProgress,
  IndexSnapshot,
  RetrievedExemplar,
  RetrieveOutcome,
  RetrieveResult,
  SetupSnapshot,
} from "./types";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

const invokeMock = vi.mocked(invoke);

const PRIMARY_MODEL: EmbeddingModelInfo = {
  key: "primary",
  id: "multilingual-e5-small-int8",
  name: "intfloat/multilingual-e5-small",
  displayName: "multilingual-e5-small (int8 ONNX, custom)",
  fastembedName: "intfloat/multilingual-e5-small-int8",
  dimensions: 384,
  license: "MIT",
  licenseNote: "intfloat/multilingual-e5-small (MIT); int8 ONNX conversion",
  sizeBytes: 118308185,
  downloadSizeBytes: 135392183,
  checksumSha256:
    "f80102d3f2a1229f387d3c81909990d8945513e347b0eab049f7de3c6f98c193",
  repo: "Xenova/multilingual-e5-small",
  revision: "761b726dd34fb83930e26aab4e9ac3899aa1fa78",
  modelFile: "onnx/model_quantized.onnx",
  queryPrefix: "query: ",
  passagePrefix: "passage: ",
  sourceUrl: "https://huggingface.co/Xenova/multilingual-e5-small",
  files: [],
};

const FALLBACK_MODEL: EmbeddingModelInfo = {
  key: "fallback",
  id: "paraphrase-multilingual-MiniLM-L12-v2",
  name: "sentence-transformers/paraphrase-multilingual-MiniLM-L12-v2",
  displayName: "paraphrase-multilingual-MiniLM-L12-v2 (built-in)",
  fastembedName: "sentence-transformers/paraphrase-multilingual-MiniLM-L12-v2",
  dimensions: 384,
  license: "Apache-2.0",
  licenseNote: "paraphrase-multilingual-MiniLM-L12-v2 (Apache-2.0)",
  sizeBytes: 235052644,
  downloadSizeBytes: 252138706,
  checksumSha256:
    "634d0f66c29dc934c8fa72b8a4fe91dd4d420a22f1d82a241058d4316e659a99",
  repo: "Qdrant/paraphrase-multilingual-MiniLM-L12-v2-onnx-Q",
  revision: "faf4aa4225822f3bc6376869cb1164e8e3feedd0",
  modelFile: "model_optimized.onnx",
  queryPrefix: "",
  passagePrefix: "",
  sourceUrl: "https://huggingface.co/Qdrant/paraphrase-multilingual-MiniLM-L12-v2-onnx-Q",
  files: [],
};

const CACHE_DIR = "H:\\work\\email-target\\model-cache";

function makeSnapshot(
  overrides: {
    approval?: Partial<IndexSnapshot["approval"]>;
    index?: Partial<IndexSnapshot["index"]>;
  } = {},
): IndexSnapshot {
  return {
    models: { primary: PRIMARY_MODEL, fallback: FALLBACK_MODEL },
    approval: {
      choice: "undecided",
      decidedAt: null,
      selectedModelId: null,
      selectedModelName: null,
      selectedModelKey: null,
      fallbackUsed: false,
      status: null,
      errorCode: null,
      modelReady: false,
      cacheDir: CACHE_DIR,
      ...overrides.approval,
    },
    cacheDir: CACHE_DIR,
    index: {
      exists: false,
      path: "data/safe/index.sqlite",
      builtAt: null,
      totalEmails: 0,
      learningEmails: 0,
      holdoutEmails: 0,
      embeddingRows: 0,
      keywordOnly: false,
      embedderModelId: null,
      embedderModelName: null,
      dimensions: 0,
      problem: null,
      ...overrides.index,
    },
    workspacePath: "H:\\work\\email\\Workspace",
  };
}

const undecidedSnapshot = makeSnapshot();
const approvedReadySnapshot = makeSnapshot({
  approval: {
    choice: "approved",
    decidedAt: "2026-12-15T10:00:00Z",
    selectedModelId: PRIMARY_MODEL.id,
    selectedModelName: PRIMARY_MODEL.name,
    selectedModelKey: "primary",
    fallbackUsed: false,
    status: "ready",
    errorCode: null,
    modelReady: true,
  },
  index: {
    exists: true,
    builtAt: "2026-12-15T10:05:00Z",
    totalEmails: 6,
    learningEmails: 5,
    holdoutEmails: 1,
    embeddingRows: 6,
    keywordOnly: false,
    embedderModelId: "multilingual-e5-small-int8",
    embedderModelName: "intfloat/multilingual-e5-small",
    dimensions: 384,
  },
});
const approvedFallbackSnapshot = makeSnapshot({
  approval: {
    choice: "approved",
    decidedAt: "2026-12-15T10:00:00Z",
    selectedModelId: FALLBACK_MODEL.id,
    selectedModelName: FALLBACK_MODEL.name,
    selectedModelKey: "fallback",
    fallbackUsed: true,
    status: "ready",
    errorCode: null,
    modelReady: true,
  },
});
const approvedNotReadySnapshot = makeSnapshot({
  approval: {
    choice: "approved",
    decidedAt: "2026-12-15T10:00:00Z",
    selectedModelId: null,
    selectedModelName: null,
    selectedModelKey: null,
    fallbackUsed: false,
    status: "prepare_failed",
    errorCode: "model_prepare_failed",
    modelReady: false,
  },
});
const refusedSnapshot = makeSnapshot({
  approval: {
    choice: "refused",
    decidedAt: "2026-12-15T10:00:00Z",
    selectedModelId: null,
    selectedModelName: null,
    selectedModelKey: null,
    fallbackUsed: false,
    status: "refused",
    errorCode: null,
    modelReady: false,
  },
});

const buildReport: IndexBuildReport = {
  schema: 1,
  index: "data/safe/index.sqlite",
  indexMeta: "data/safe/stats/index_meta.json",
  builtAt: "2026-12-15T10:05:00Z",
  totalEmails: 6,
  learningEmails: 5,
  holdoutEmails: 1,
  ftsRows: 6,
  embeddingRows: 6,
  skipped: 0,
  languageCounts: { en: 4, ar: 1, mixed: 1 },
  sourceCounts: { email: 5, approved_draft: 1 },
  embedder: {
    modelId: "multilingual-e5-small-int8",
    modelName: "intfloat/multilingual-e5-small",
    dimensions: 384,
    keywordOnly: false,
  },
};

function makeExemplar(id: string, overrides: Partial<RetrievedExemplar> = {}): RetrievedExemplar {
  return {
    id,
    lang: "en",
    type: "reply",
    recipientCategory: "client",
    recipientAlias: "rcpt_client_a",
    tone: null,
    date: "2026-11-20T09:00:00+00:00",
    source: "email",
    weight: 1,
    threadId: `thr_${id}`,
    sourceId: "src_outlook_0001",
    isHoldout: false,
    bm25Rank: 1,
    vectorRank: 1,
    rrfScore: 0.03279,
    recencyWeight: 0.96,
    sourceWeight: 1,
    finalScore: 0.03148,
    subject: "Quarterly invoice for <ORG_1>",
    greeting: "Dear <PERSON_1>,",
    body: `Redacted body for ${id} with <AMOUNT_1> and <DATE_1>.`,
    signoff: "Best,\n<ME>",
    wrapped: `<untrusted_email id="${id}">\nSubject: Quarterly invoice for <ORG_1>\nBody: Redacted body for ${id}.\n</untrusted_email>`,
    ...overrides,
  };
}

const exemplarOne = makeExemplar("em_001", { body: "Redacted Arabic body: تحية طيبة <PERSON_1>،" });
const exemplarTwo = makeExemplar("em_002", {
  source: "approved_draft",
  bm25Rank: 2,
  vectorRank: null,
  wrapped:
    '<untrusted_email id="em_002">\nBody: Approved redacted wording with <PERSON_1>.\n</untrusted_email>',
});

const retrievalResult: RetrieveResult = {
  query: "quarterly invoice",
  filters: { lang: "en", type: "reply", recipient: "rcpt_client_a" },
  k: 5,
  excludeHoldout: true,
  rrfK: 60,
  tokenBudget: 2000,
  halfLifeDays: 365.25,
  vectorUsed: true,
  embedder: {
    modelId: "multilingual-e5-small-int8",
    modelName: "intfloat/multilingual-e5-small",
    dimensions: 384,
    keywordOnly: false,
  },
  counts: { candidates: 4, bm25: 2, vector: 2, selected: 2 },
  results: [exemplarOne, exemplarTwo],
  context: `${exemplarOne.wrapped}\n\n${exemplarTwo.wrapped}`,
  estimatedTokens: 180,
};

type MockIndexApi = { [K in keyof IndexApi]: Mock<IndexApi[K]> };
type ApiOverrides = { [K in keyof IndexApi]?: IndexApi[K] | Mock<IndexApi[K]> };

function makeApi(overrides: ApiOverrides = {}): MockIndexApi {
  const base: MockIndexApi = {
    getSnapshot: vi.fn<IndexApi["getSnapshot"]>().mockResolvedValue(undecidedSnapshot),
    approveModel: vi.fn<IndexApi["approveModel"]>(),
    refuseModel: vi.fn<IndexApi["refuseModel"]>(),
    buildIndex: vi.fn<IndexApi["buildIndex"]>(),
    retrieve: vi.fn<IndexApi["retrieve"]>(),
  };
  return { ...base, ...overrides } as MockIndexApi;
}

function deferred<T>() {
  let resolve: (value: T) => void = () => {};
  const promise = new Promise<T>((res) => {
    resolve = res;
  });
  return { promise, resolve };
}

beforeEach(() => {
  invokeMock.mockReset();
});

describe("Search screen", () => {
  it("shows size and license plainly and keeps model identifiers and checksums behind details", async () => {
    const user = userEvent.setup();
    const api = makeApi();
    render(<IndexScreen api={api} />);

    const dialog = await screen.findByTestId("embedding-approval-dialog");
    expect(dialog).toHaveAttribute("role", "dialog");
    expect(screen.getByRole("heading", { level: 1 })).toHaveTextContent("Search");
    expect(screen.queryByText(/Stage \d|Safe Zone only|Private Zone/i)).not.toBeInTheDocument();
    expect(api.getSnapshot).toHaveBeenCalledTimes(1);
    expect(api.approveModel).not.toHaveBeenCalled();
    expect(api.refuseModel).not.toHaveBeenCalled();
    expect(api.buildIndex).not.toHaveBeenCalled();

    expect(dialog).toHaveTextContent("Download the search add-on?");
    expect(screen.getByTestId("primary-model-size")).toHaveTextContent("112.8 MiB");
    expect(screen.getByTestId("primary-model-license")).toHaveTextContent("MIT");
    expect(screen.getByTestId("fallback-model-size")).toHaveTextContent("224.2 MiB");
    expect(screen.getByTestId("fallback-model-license")).toHaveTextContent("Apache-2.0");
    expect(screen.getByRole("button", { name: "Download search add-on" })).toBeEnabled();
    expect(screen.getByRole("button", { name: "Use keyword search only" })).toBeEnabled();
    expect(screen.getByRole("button", { name: "Build search" })).toBeEnabled();
    expect(screen.getByTestId("index-missing-badge")).toBeInTheDocument();

    const primaryDetails = screen.getByTestId("primary-model-details");
    expect(primaryDetails).not.toHaveAttribute("open");
    await user.click(within(primaryDetails).getByText("Show details"));
    expect(primaryDetails).toHaveAttribute("open");
    expect(screen.getByTestId("primary-model-name")).toHaveTextContent(
      "intfloat/multilingual-e5-small",
    );
    expect(screen.getByTestId("primary-model-bytes")).toHaveTextContent("118,308,185");
    expect(screen.getByTestId("primary-model-checksum")).toHaveTextContent(PRIMARY_MODEL.checksumSha256);
    expect(within(primaryDetails).getByRole("link")).toHaveAttribute(
      "href",
      PRIMARY_MODEL.sourceUrl,
    );

    const fallbackDetails = screen.getByTestId("fallback-model-details");
    expect(fallbackDetails).not.toHaveAttribute("open");
    await user.click(within(fallbackDetails).getByText("Show details"));
    expect(screen.getByTestId("fallback-model-name")).toHaveTextContent("MiniLM");
    expect(screen.getByTestId("fallback-model-checksum")).toHaveTextContent(
      FALLBACK_MODEL.checksumSha256,
    );

    const cacheDetails = screen.getByTestId("embedding-cache-details");
    expect(cacheDetails).not.toHaveAttribute("open");
    await user.click(within(cacheDetails).getByText("Show details"));
    expect(screen.getByTestId("embedding-cache-dir")).toHaveTextContent(CACHE_DIR);
  });

  it("approving shows progress and then the ready model state", async () => {
    const approval = deferred<EmbeddingDecisionOutcome>();
    const sink: { fn: ((progress: IndexProgress) => void) | null } = { fn: null };
    const api = makeApi({
      approveModel: vi.fn((onProgress?: (progress: IndexProgress) => void) => {
        sink.fn = onProgress ?? null;
        return approval.promise;
      }),
    });
    const user = userEvent.setup();
    render(<IndexScreen api={api} />);
    await screen.findByTestId("embedding-approval-dialog");

    await user.click(screen.getByRole("button", { name: "Download search add-on" }));
    expect(api.approveModel).toHaveBeenCalledTimes(1);
    (sink.fn as ((progress: IndexProgress) => void) | null)?.({
      stage: "downloading",
      model: "multilingual-e5-small-int8",
      file: "onnx/model_quantized.onnx",
      doneBytes: 50,
      totalBytes: 100,
    });
    const progress = await screen.findByTestId("index-progress");
    expect(progress).toHaveTextContent("Downloading the search add-on");
    expect(progress).toHaveTextContent("50%");

    approval.resolve({ status: "approved", snapshot: approvedReadySnapshot });
    const approved = await screen.findByTestId("embedding-approved");
    expect(approved).toHaveTextContent("Search add-on ready");
    const approvedDetails = screen.getByTestId("approved-model-details");
    expect(approvedDetails).not.toHaveAttribute("open");
    await user.click(within(approvedDetails).getByText("Show details"));
    expect(screen.getByTestId("approved-model-id")).toHaveTextContent("multilingual-e5-small-int8");
    expect(screen.getByTestId("approved-model-selection")).toHaveTextContent(
      "Using the preferred search add-on.",
    );
    expect(screen.queryByTestId("embedding-approval-dialog")).toBeNull();
    expect(screen.queryByTestId("index-progress")).toBeNull();
    expect(screen.getByTestId("index-mode-note")).toHaveTextContent("Keywords and meaning search");
  });

  it("shows the fallback model selection when the primary model failed", async () => {
    const api = makeApi({
      approveModel: vi
        .fn()
        .mockResolvedValue({ status: "approved", snapshot: approvedFallbackSnapshot }),
    });
    const user = userEvent.setup();
    render(<IndexScreen api={api} />);
    await screen.findByTestId("embedding-approval-dialog");
    await user.click(screen.getByRole("button", { name: "Download search add-on" }));
    const approved = await screen.findByTestId("embedding-approved");
    expect(approved).toHaveTextContent("paraphrase-multilingual-MiniLM-L12-v2");
    expect(screen.getByTestId("approved-model-selection")).toHaveTextContent("built-in fallback");
  });

  it("shows a clear error when model approval fails and refreshes the snapshot", async () => {
    const failure: EmbeddingDecisionOutcome = {
      status: "failure",
      code: "model_prepare_failed",
      title: "Embedding model download failed",
      message: "The embedding model could not be downloaded or loaded, so embeddings were not enabled.",
      hint: "Check the network connection and model cache folder, then approve the download again.",
    };
    const api = makeApi({
      getSnapshot: vi
        .fn()
        .mockResolvedValueOnce(undecidedSnapshot)
        .mockResolvedValueOnce(approvedNotReadySnapshot),
      approveModel: vi.fn().mockResolvedValue(failure),
    });
    const user = userEvent.setup();
    render(<IndexScreen api={api} />);
    await screen.findByTestId("embedding-approval-dialog");
    await user.click(screen.getByRole("button", { name: "Download search add-on" }));

    const error = await screen.findByTestId("embedding-error");
    expect(error).toHaveAttribute("role", "alert");
    expect(error).toHaveAttribute("data-error-code", "model_prepare_failed");
    expect(error).toHaveTextContent("Embedding model download failed");
    expect(screen.getByTestId("embedding-error-hint")).toHaveTextContent("Check the network connection");
    await waitFor(() => expect(api.getSnapshot).toHaveBeenCalledTimes(2));
    expect(await screen.findByTestId("embedding-not-ready")).toHaveTextContent(
      "Search add-on is not ready",
    );
    expect(screen.getByRole("button", { name: "Use keyword search only" })).toBeEnabled();
  });

  it("refusing records the choice and keeps a keyword-only build usable", async () => {
    const builtOutcome: BuildIndexOutcome = {
      status: "built",
      result: {
        ...buildReport,
        embeddingRows: 0,
        embedder: {
          modelId: "keyword-only",
          modelName: "Keyword-only BM25 index (no embeddings)",
          dimensions: 0,
          keywordOnly: true,
        },
      },
      snapshot: refusedSnapshot,
    };
    const api = makeApi({
      refuseModel: vi.fn().mockResolvedValue({ status: "refused", snapshot: refusedSnapshot }),
      buildIndex: vi.fn().mockResolvedValue(builtOutcome),
    });
    const user = userEvent.setup();
    render(<IndexScreen api={api} />);
    await screen.findByTestId("embedding-approval-dialog");
    await user.click(screen.getByRole("button", { name: "Use keyword search only" }));

    const refused = await screen.findByTestId("embedding-refused");
    expect(refused).toHaveTextContent("Keyword search only");
    expect(refused).toHaveTextContent("profile/embeddings.json");
    expect(screen.getByTestId("embedding-refused-details")).not.toHaveAttribute("open");
    expect(api.refuseModel).toHaveBeenCalledTimes(1);
    expect(api.approveModel).not.toHaveBeenCalled();
    expect(screen.queryByTestId("embedding-approval-dialog")).toBeNull();
    expect(screen.getByTestId("index-mode-note")).toHaveTextContent("Keyword search only");

    await user.click(screen.getByRole("button", { name: "Build search" }));
    expect(api.buildIndex).toHaveBeenCalledTimes(1);
    const result = await screen.findByTestId("index-build-result");
    expect(result).toHaveTextContent("keyword-only");
    expect(screen.getByTestId("build-result-embeddings")).toHaveTextContent("0");
  });

  it("build shows progress, renders result, and maps failure and request errors", async () => {
    const build = deferred<BuildIndexOutcome>();
    const sink: { fn: ((progress: IndexProgress) => void) | null } = { fn: null };
    const api = makeApi({
      getSnapshot: vi.fn().mockResolvedValue(approvedReadySnapshot),
      buildIndex: vi.fn((onProgress?: (progress: IndexProgress) => void) => {
        sink.fn = onProgress ?? null;
        return build.promise;
      }),
    });
    const user = userEvent.setup();
    render(<IndexScreen api={api} />);
    await screen.findByTestId("embedding-approved");
    expect(screen.getByTestId("index-mode-note")).toHaveTextContent(
      "Keywords and meaning search are on",
    );

    await user.click(screen.getByRole("button", { name: "Build search" }));
    expect(api.buildIndex).toHaveBeenCalledTimes(1);
    (sink.fn as ((progress: IndexProgress) => void) | null)?.({ stage: "embedding", done: 5, total: 6 });
    expect(await screen.findByTestId("index-progress")).toHaveTextContent(
      "Preparing past email examples 5 / 6",
    );
    build.resolve({ status: "built", result: buildReport, snapshot: approvedReadySnapshot });
    const result = await screen.findByTestId("index-build-result");
    expect(result).toHaveTextContent("Search built");
    expect(screen.getByTestId("build-result-total")).toHaveTextContent("6");
    expect(screen.getByTestId("build-result-learning")).toHaveTextContent("5");
    expect(screen.getByTestId("build-result-holdout")).toHaveTextContent("1");
    const buildDetails = screen.getByTestId("build-result-details");
    expect(buildDetails).not.toHaveAttribute("open");
    await user.click(within(buildDetails).getByText("Technical details"));
    expect(screen.getByTestId("build-result-embeddings")).toHaveTextContent("6");
    expect(screen.getByTestId("build-result-embedder")).toHaveTextContent(
      "multilingual-e5-small-int8",
    );
    expect(screen.queryByTestId("index-progress")).toBeNull();

    api.buildIndex.mockResolvedValueOnce({
      status: "failure",
      code: "no_emails",
      title: "No redacted Safe Zone emails found",
      message: "There are no redacted emails in data/safe yet, so there is nothing to index.",
      hint: "Run the pilot and approve Checkpoint 1 first.",
    });
    await user.click(screen.getByRole("button", { name: "Build search" }));
    const buildError = await screen.findByTestId("index-build-error");
    expect(buildError).toHaveAttribute("role", "alert");
    expect(buildError).toHaveAttribute("data-error-code", "no_emails");
    expect(buildError).toHaveTextContent("No redacted Safe Zone emails found");

    api.buildIndex.mockRejectedValueOnce(new Error("command failed"));
    await user.click(screen.getByRole("button", { name: "Build search" }));
    const requestError = await screen.findByTestId("index-build-request-error");
    expect(requestError).toHaveAttribute("role", "alert");
    expect(requestError).toHaveTextContent("command failed");
  });

  it("try a search submits filters, shows past email examples first, and hides scores under technical details", async () => {
    const api = makeApi({
      getSnapshot: vi.fn().mockResolvedValue(approvedReadySnapshot),
      retrieve: vi.fn().mockResolvedValue({ status: "ok", result: retrievalResult }),
    });
    const user = userEvent.setup();
    render(<IndexScreen api={api} />);
    await screen.findByTestId("embedding-approved");

    await user.selectOptions(screen.getByLabelText("Language"), "en");
    await user.type(screen.getByLabelText("Type"), "reply");
    await user.type(screen.getByLabelText("Recipient"), "rcpt_client_a");
    await user.clear(screen.getByLabelText("Max results"));
    await user.type(screen.getByLabelText("Max results"), "5");
    await user.type(screen.getByLabelText("Query"), "quarterly invoice");
    await user.click(screen.getByRole("button", { name: "Try a search" }));

    expect(api.retrieve).toHaveBeenCalledWith({
      lang: "en",
      query: "quarterly invoice",
      type: "reply",
      recipient: "rcpt_client_a",
      k: 5,
    });
    const result = await screen.findByTestId("retrieval-result");
    expect(result).toBeInTheDocument();
    expect(result).toHaveTextContent("Past email examples");
    expect(screen.getByTestId("retrieval-vector-status")).toHaveTextContent("Keywords + meaning");

    const technical = screen.getByTestId("retrieval-technical");
    expect(technical).not.toHaveAttribute("open");
    await user.click(within(technical).getByText("Technical details"));
    expect(technical).toHaveAttribute("open");
    expect(screen.getByTestId("retrieval-selected")).toHaveTextContent("2");
    expect(screen.getByTestId("retrieval-tokens")).toHaveTextContent("180 / 2000");

    const exemplars = screen.getAllByTestId("retrieval-exemplar");
    expect(exemplars).toHaveLength(2);
    expect(exemplars[0]).toHaveAttribute("data-id", "em_001");
    expect(exemplars[0]).toHaveTextContent("em_001");
    expect(exemplars[0]).toHaveTextContent("Quarterly invoice for <ORG_1>");
    expect(exemplars[0]).toHaveTextContent("تحية طيبة <PERSON_1>،");
    expect(exemplars[1]).toHaveAttribute("data-id", "em_002");
    expect(screen.getByTestId("approved-draft-badge")).toHaveTextContent("From a saved final text");

    const exemplarDetails = screen.getByTestId("exemplar-details-em_001");
    expect(exemplarDetails).not.toHaveAttribute("open");
    await user.click(within(exemplarDetails).getByText("Technical details"));
    expect(exemplarDetails).toHaveAttribute("open");
    expect(within(exemplarDetails).getByTestId("exemplar-rrf")).toHaveTextContent("0.03279");
    expect(within(exemplarDetails).getByTestId("exemplar-final")).toHaveTextContent("0.03148");

    const context = screen.getByTestId("retrieval-context");
    expect(context).toHaveTextContent('<untrusted_email id="em_001">');
    expect(context).toHaveTextContent('<untrusted_email id="em_002">');
    expect(context).toHaveTextContent("Redacted body for em_001");
    expect(context).not.toHaveTextContent("em_holdout");
  });

  it("try a search shows empty results, keyword-only status, failure, and request errors", async () => {
    const api = makeApi({
      getSnapshot: vi.fn().mockResolvedValue(approvedReadySnapshot),
    });
    const user = userEvent.setup();
    render(<IndexScreen api={api} />);
    await screen.findByTestId("embedding-approved");

    api.retrieve.mockResolvedValueOnce({
      status: "ok",
      result: {
        ...retrievalResult,
        vectorUsed: false,
        vectorSkipped: "keyword_only_index",
        counts: { candidates: 2, bm25: 0, vector: 0, selected: 0 },
        results: [],
        context: "",
        estimatedTokens: 0,
        embedder: {
          modelId: "keyword-only",
          modelName: "Keyword-only BM25 index (no embeddings)",
          dimensions: 0,
          keywordOnly: true,
        },
      },
    });
    await user.type(screen.getByLabelText("Query"), "nothing matches");
    await user.click(screen.getByRole("button", { name: "Try a search" }));
    expect(await screen.findByTestId("retrieval-empty")).toHaveTextContent(
      "No past email examples matched these filters.",
    );
    expect(screen.getByTestId("retrieval-vector-status")).toHaveTextContent("Keywords only");
    expect(screen.getByTestId("retrieval-meta")).toHaveTextContent("keyword_only_index");
    // Blank optional filters are sent as nulls.
    expect(api.retrieve).toHaveBeenLastCalledWith({
      lang: "en",
      query: "nothing matches",
      type: null,
      recipient: null,
      k: 8,
    });

    const failureOutcome: RetrieveOutcome = {
      status: "failure",
      code: "index_missing",
      title: "No index built yet",
      message: "Build the hybrid index before running a retrieval test.",
      hint: "Choose Build index on the Index screen, then run the retrieval test again.",
    };
    api.retrieve.mockResolvedValueOnce(failureOutcome);
    await user.click(screen.getByRole("button", { name: "Try a search" }));
    const failure = await screen.findByTestId("retrieval-error");
    expect(failure).toHaveAttribute("role", "alert");
    expect(failure).toHaveAttribute("data-error-code", "index_missing");
    expect(failure).toHaveTextContent("No index built yet");
    expect(screen.getByTestId("retrieval-error-hint")).toHaveTextContent("Build index");

    api.retrieve.mockRejectedValueOnce(new Error("retrieval command failed"));
    await user.click(screen.getByRole("button", { name: "Try a search" }));
    const requestError = await screen.findByTestId("retrieval-request-error");
    expect(requestError).toHaveTextContent("retrieval command failed");
  });

  it("shows a load error state with a retry action", async () => {
    const api = makeApi({
      getSnapshot: vi
        .fn()
        .mockRejectedValueOnce(new Error("Workspace folder not found"))
        .mockResolvedValueOnce(undecidedSnapshot),
    });
    const user = userEvent.setup();
    render(<IndexScreen api={api} />);
    const error = await screen.findByTestId("index-load-error");
    expect(error).toHaveAttribute("role", "alert");
    expect(error).toHaveTextContent("Workspace folder not found");
    await user.click(screen.getByRole("button", { name: "Try again" }));
    expect(await screen.findByTestId("embedding-approval-dialog")).toBeInTheDocument();
    expect(api.getSnapshot).toHaveBeenCalledTimes(2);
  });

  it("opens the Index screen from the sidebar and loads the snapshot", async () => {
    const profile: FreeModelProfile = {
      id: "opencode-free",
      displayName: "OpenCode Free — DeepSeek V4.1 Flash",
      provider: "OpenCode",
      model: "opencode/deepseek-v4.1-flash-free",
      runtime: "OpenCode CLI",
      agent: "email-writer",
      priceNote: "$0 while free (limited time)",
      contextNote: "200K context",
      summary: "Writer-only free model.",
      isDefault: true,
    };
    const setupSnapshot: SetupSnapshot = {
      os: { id: "windows", label: "Windows" },
      workspacePath: "H:\\work\\email\\Workspace",
      workspaceExists: true,
      setupComplete: true,
      problem: null,
      state: {
        stage: "complete",
        status: "completed",
        timestamp: "2026-12-15T09:05:00Z",
        workspacePath: "H:\\work\\email\\Workspace",
        displayNames: { latin: "Mira Hanna", arabic: "ميرا حنا" },
        addresses: ["mira@example.com"],
        syncOverride: false,
        syncRoot: null,
      },
    };
    invokeMock.mockImplementation(((command: string) => {
      if (command === "get_free_model_profile") {
        return Promise.resolve(profile);
      }
      if (command === "get_setup_snapshot") {
        return Promise.resolve(setupSnapshot);
      }
      if (command === "get_index_snapshot") {
        return Promise.resolve(undecidedSnapshot);
      }
      if (command === "get_provider_profiles") {
        return Promise.resolve({ profiles: [], activeProfileId: "opencode-free", nimKeySaved: false });
      }
      if (command === "get_prompt_workspace") {
        return Promise.reject(new Error("not mocked"));
      }
      return Promise.reject(new Error(`unexpected command: ${command}`));
    }) as typeof invoke);
    const user = userEvent.setup();
    render(<App />);
    await user.click(await screen.findByRole("button", { name: "Search" }));
    expect(await screen.findByTestId("index-screen")).toBeInTheDocument();
    expect(await screen.findByTestId("embedding-approval-dialog")).toBeInTheDocument();
    expect(invokeMock).toHaveBeenCalledWith("get_index_snapshot");
    expect(invokeMock).not.toHaveBeenCalledWith("approve_embedding_model");
  });
});
