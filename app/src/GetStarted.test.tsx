import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import DetailsDisclosure from "./DetailsDisclosure";
import GetStarted from "./GetStarted";
import type { GetStartedApi } from "./getStartedApi";
import {
  buildRequiredSteps,
  INITIAL_CHECKLIST_STATUS,
  isChecklistReady,
} from "./getStartedModel";
import type {
  AnalysisSnapshot,
  DraftSnapshot,
  IndexSnapshot,
  ReviewOutcome,
  ReviewSnapshot,
  SourcesView,
} from "./types";

function sources(done: boolean): SourcesView {
  return {
    providers: [],
    problem: null,
    sources: done
      ? [
          {
            sourceId: "src_outlook_0001",
            type: "outlook_pst",
            label: "Outlook",
            typeLabel: "Outlook (classic desktop)",
            createdAt: "2026-12-17T09:00:00Z",
          } as SourcesView["sources"][number],
        ]
      : [],
  };
}

function review(opts: { pilot?: boolean; checkpoint?: boolean }): ReviewOutcome {
  const snapshot: ReviewSnapshot = {
    pilot: opts.pilot ? ({ kept: 1 } as ReviewSnapshot["pilot"]) : null,
    redaction: null,
    audit: null,
    tests: null,
    review: {} as ReviewSnapshot["review"],
    fullRun: null,
    checkpoint: opts.checkpoint ? ({ status: "passed" } as ReviewSnapshot["checkpoint"]) : null,
  };
  return { status: "ready", snapshot };
}

function indexSnapshot(exists: boolean): IndexSnapshot {
  return {
    models: {} as IndexSnapshot["models"],
    approval: {} as IndexSnapshot["approval"],
    cacheDir: "",
    workspacePath: "D:\\Workspace",
    index: {
      exists,
      path: "data/safe/index.sqlite",
      builtAt: exists ? "2026-12-17T09:00:00Z" : null,
      totalEmails: 0,
      learningEmails: 0,
      holdoutEmails: 0,
      embeddingRows: 0,
      keywordOnly: true,
      embedderModelId: null,
      embedderModelName: null,
      dimensions: 0,
      problem: null,
    },
  };
}

function analysisSnapshot(hasStats: boolean): AnalysisSnapshot {
  return {
    workspacePath: "D:\\Workspace",
    hasStats,
    statsPath: "data/safe/stats/stats.json",
    stats: null,
    generatedAt: null,
    mode: null,
    seed: null,
    problem: null,
    languages: {},
  };
}

function draftSnapshot(hasDraft: boolean): DraftSnapshot {
  return {
    workspacePath: "D:\\Workspace",
    drafts: hasDraft ? ([{ id: "draft_1" } as DraftSnapshot["drafts"][number]]) : [],
    pendingDraftId: null,
    types: [],
    languages: [],
    recipientCategories: [],
    recipientAliases: [],
    paths: {
      draftsDir: "drafts",
      pending: "feedback/pending.json",
      privateDraftsDir: "data/private/drafts",
    },
    problem: null,
  };
}

function makeApi(overrides: Partial<GetStartedApi> = {}): GetStartedApi {
  return {
    getSources: vi.fn().mockResolvedValue(sources(false)),
    getReview: vi.fn().mockResolvedValue(review({})),
    getIndex: vi.fn().mockResolvedValue(indexSnapshot(false)),
    getAnalysis: vi.fn().mockResolvedValue(analysisSnapshot(false)),
    getDraft: vi.fn().mockResolvedValue(draftSnapshot(false)),
    ...overrides,
  };
}

describe("GetStarted checklist model", () => {
  it("marks the first unfinished required step as next and reports ready only when all five are done", () => {
    const steps = buildRequiredSteps({
      ...INITIAL_CHECKLIST_STATUS,
      mail: { state: "ready", done: true },
      hidden: { state: "ready", done: false, pilotDone: false },
    });
    expect(steps.map((step) => step.id)).toEqual([
      "mail",
      "hidden",
      "search",
      "style",
      "firstEmail",
    ]);
    expect(steps.find((step) => step.id === "mail")?.state).toBe("done");
    expect(steps.find((step) => step.isNext)?.id).toBe("hidden");
    expect(steps.find((step) => step.id === "hidden")?.target).toBe("pilot");
    expect(isChecklistReady(INITIAL_CHECKLIST_STATUS)).toBe(false);

    const pointsToReview = buildRequiredSteps({
      ...INITIAL_CHECKLIST_STATUS,
      hidden: { state: "ready", done: false, pilotDone: true },
    });
    expect(pointsToReview.find((step) => step.id === "hidden")?.target).toBe("review");

    const allDone = {
      mail: { state: "ready", done: true },
      hidden: { state: "ready", done: true, pilotDone: true },
      search: { state: "ready", done: true },
      style: { state: "ready", done: true },
      firstEmail: { state: "ready", done: true },
    } as const;
    expect(isChecklistReady(allDone)).toBe(true);
  });
});

describe("GetStarted screen", () => {
  it("shows the five required steps, points at Try a few emails first, and links optional cards", async () => {
    const user = userEvent.setup();
    const onNavigate = vi.fn();
    render(<GetStarted api={makeApi()} onNavigate={onNavigate} />);

    expect(screen.getByRole("heading", { name: "Get started" })).toBeInTheDocument();
    expect(await screen.findByRole("button", { name: "Run a test" })).toBeInTheDocument();
    expect(
      within(screen.getByTestId("get-started-step-mail")).getByText("Next step"),
    ).toBeInTheDocument();
    expect(
      within(screen.getByTestId("get-started-step-hidden")).getByText("Not done yet"),
    ).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Run a test" }));
    expect(onNavigate).toHaveBeenCalledWith("pilot");

    const optional = screen.getByRole("heading", { name: "Make it better" });
    expect(optional).toBeInTheDocument();
    expect(screen.getAllByRole("heading", { level: 3 }).map((h) => h.textContent)).toEqual(
      expect.arrayContaining(["Email types", "People you email", "Saved answers"]),
    );

    await user.click(screen.getByRole("button", { name: "Open saved answers" }));
    expect(onNavigate).toHaveBeenCalledWith("answerbank");
  });

  it("shows You're ready with quick actions and collapsed checklist when all steps are done", async () => {
    const user = userEvent.setup();
    const onNavigate = vi.fn();
    const api = makeApi({
      getSources: vi.fn().mockResolvedValue(sources(true)),
      getReview: vi.fn().mockResolvedValue(review({ pilot: true, checkpoint: true })),
      getIndex: vi.fn().mockResolvedValue(indexSnapshot(true)),
      getAnalysis: vi.fn().mockResolvedValue(analysisSnapshot(true)),
      getDraft: vi.fn().mockResolvedValue(draftSnapshot(true)),
    });
    render(<GetStarted api={api} onNavigate={onNavigate} />);

    expect(await screen.findByRole("heading", { name: "You're ready" })).toBeInTheDocument();
    expect(screen.getByText("Setup complete")).toBeInTheDocument();
    const readyActions = screen.getByTestId("get-started-complete");
    expect(readyActions).not.toHaveAttribute("open");
    const ready = screen.getByTestId("get-started-ready-actions");
    await user.click(within(ready).getByRole("button", { name: "Reply to an email" }));
    expect(onNavigate).toHaveBeenCalledWith("reply");
    await user.click(within(ready).getByRole("button", { name: "Write an email" }));
    expect(onNavigate).toHaveBeenCalledWith("draft");
  });

  it("handles per-step failures without blocking other steps", async () => {
    const api = makeApi({
      getSources: vi.fn().mockResolvedValue(sources(true)),
      getIndex: vi.fn().mockRejectedValue(new Error("index unavailable")),
    });
    render(<GetStarted api={api} onNavigate={vi.fn()} />);

    const search = screen.getByTestId("get-started-step-search");
    expect(await within(search).findByText("We couldn't check this step right now.")).toBeInTheDocument();
    expect(within(search).getByRole("button", { name: "Set up search" })).toBeEnabled();
    expect(
      within(screen.getByTestId("get-started-step-mail")).getByText("Done"),
    ).toBeInTheDocument();
  });

  it("shows a plain note and a test-run action when the review check fails", async () => {
    const user = userEvent.setup();
    const onNavigate = vi.fn();
    const api = makeApi({
      getReview: vi.fn().mockResolvedValue({
        status: "failure",
        code: "workspace_missing",
        title: "Folder not found",
        message: "Your folder could not be read.",
        hint: "Try again.",
      } satisfies ReviewOutcome),
    });
    render(<GetStarted api={api} onNavigate={onNavigate} />);

    const hidden = screen.getByTestId("get-started-step-hidden");
    expect(
      await within(hidden).findByText("We couldn't check this step right now."),
    ).toBeInTheDocument();
    await user.click(within(hidden).getByRole("button", { name: "Run a test" }));
    expect(onNavigate).toHaveBeenCalledWith("pilot");
  });
});

describe("DetailsDisclosure", () => {
  it("renders an accessible collapsed disclosure that reveals content when opened", async () => {
    const user = userEvent.setup();
    render(
      <DetailsDisclosure summary="Show details" testId="details">
        <p>Model: test-model</p>
      </DetailsDisclosure>,
    );
    const details = screen.getByTestId("details");
    expect(details).not.toHaveAttribute("open");
    await user.click(screen.getByText("Show details"));
    expect(details).toHaveAttribute("open");
    expect(screen.getByText("Model: test-model")).toBeInTheDocument();
  });
});
