import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import PromptEditor from "./PromptEditor";
import type { PromptApi } from "./promptApi";
import type {
  PromptKey,
  PromptOutcome,
  PromptTemplateView,
  PromptWorkspaceView,
} from "./types";

const APP_DEFAULT_SOURCE = "App default — built into Email Style Agent";

const DEFAULT_TEMPLATES: Record<PromptKey, string> = {
  setup: "## Setup\nAsk one question at a time.\n{{language}} {{setup_stage}} {{safe_zone_context}} {{request}}",
  analysis:
    "## Analysis\nAnalyze one language at a time.\n{{language}} {{analysis_task}} {{safe_zone_context}} {{request}}",
  draft:
    "## Draft\nProduce EXACTLY 3 Options.\n{{email_type}} {{language}} {{recipient_category}} {{safe_zone_context}} {{accepted_suggestions}} {{request}}",
  reply:
    "## Reply\nAnswer every question.\n{{language}} {{incoming_safe_email}} {{safe_zone_context}} {{accepted_suggestions}} {{request}}",
};

const VARIABLES: Record<PromptKey, string[]> = {
  setup: ["language", "setup_stage", "safe_zone_context", "request"],
  analysis: ["language", "analysis_task", "safe_zone_context", "request"],
  draft: [
    "email_type",
    "language",
    "recipient_category",
    "safe_zone_context",
    "accepted_suggestions",
    "request",
  ],
  reply: [
    "language",
    "incoming_safe_email",
    "safe_zone_context",
    "accepted_suggestions",
    "request",
  ],
};

const TITLES: Record<PromptKey, string> = {
  setup: "Setup",
  analysis: "Analysis",
  draft: "Draft",
  reply: "Reply",
};

const DESCRIPTIONS: Record<PromptKey, string> = {
  setup: "Guides the first-run Setup stages and Checkpoint questions.",
  analysis: "Qualitative analysis from Safe Zone material.",
  draft: "Composer template for a Draft.",
  reply: "Composer template for a Reply.",
};

interface ViewOptions {
  overrideKey?: PromptKey;
  overrideTemplate?: string;
  problem?: string | null;
  conflicts?: string[];
  artifactStatus?: "written" | "unchanged" | "conflict";
}

function makePrompt(key: PromptKey, options: ViewOptions): PromptTemplateView {
  const isOverride = options.overrideKey === key;
  const override = isOverride ? (options.overrideTemplate ?? "") : null;
  return {
    key,
    title: TITLES[key],
    flow: TITLES[key],
    description: DESCRIPTIONS[key],
    defaultSource: APP_DEFAULT_SOURCE,
    defaultTemplate: DEFAULT_TEMPLATES[key],
    resolvedTemplate: override ?? DEFAULT_TEMPLATES[key],
    overrideTemplate: override,
    provenance: isOverride ? "workspace_override" : "app_default",
    variables: VARIABLES[key],
  };
}

function makeView(options: ViewOptions = {}): PromptWorkspaceView {
  const status = options.artifactStatus ?? "written";
  return {
    workspacePath: "D:\\EmailWorkspace",
    overridesPath: "prompts/overrides.json",
    prompts: (["setup", "analysis", "draft", "reply"] as PromptKey[]).map((key) =>
      makePrompt(key, options),
    ),
    artifacts: {
      files: [
        { path: "AGENTS.md", status, message: null },
        { path: "opencode.json", status, message: null },
        { path: ".opencode/commands/draft.md", status, message: null },
      ],
      conflicts: options.conflicts ?? [],
    },
    problem: options.problem ?? null,
  };
}

function updated(view: PromptWorkspaceView): PromptOutcome {
  return { kind: "updated", view };
}

function makeApi(
  getWorkspaceResult: PromptOutcome | Promise<PromptOutcome>,
  overrides: Partial<PromptApi> = {},
): PromptApi {
  return {
    getWorkspace: vi.fn().mockResolvedValue(getWorkspaceResult),
    saveOverride: vi.fn(),
    resetOverride: vi.fn(),
    ...overrides,
  };
}

describe("PromptEditor", () => {
  it("lists each App default with provenance, variables, and generated compatibility files", async () => {
    const api = makeApi(updated(makeView()));
    render(<PromptEditor api={api} />);

    expect(
      screen.getByRole("heading", { level: 1, name: "AI instructions" }),
    ).toBeInTheDocument();
    expect(screen.getByText("Advanced")).toBeInTheDocument();
    expect(screen.queryByText("Prompt templates")).toBeNull();

    expect(await screen.findByTestId("prompt-card-setup")).toBeInTheDocument();
    expect(api.getWorkspace).toHaveBeenCalledTimes(1);

    for (const key of ["setup", "analysis", "draft", "reply"] as PromptKey[]) {
      const card = screen.getByTestId(`prompt-card-${key}`);
      expect(within(card).getByTestId(`prompt-provenance-${key}`)).toHaveTextContent(
        "App default",
      );
      expect(within(card).getByTestId(`prompt-source-${key}`)).toHaveTextContent(
        APP_DEFAULT_SOURCE,
      );
      expect(within(card).getByLabelText(`Template for ${TITLES[key]}`)).toHaveValue(
        DEFAULT_TEMPLATES[key],
      );
      for (const variable of VARIABLES[key]) {
        expect(within(card).getByText(`{{${variable}}}`)).toBeInTheDocument();
      }
      expect(
        within(card).getByRole("button", { name: `Reset ${TITLES[key]} to App default` }),
      ).toBeDisabled();
      expect(
        within(card).getByRole("button", { name: `Save ${TITLES[key]} override` }),
      ).toBeEnabled();
    }

    const artifacts = screen.getByTestId("prompt-artifacts");
    expect(artifacts).toHaveTextContent("AGENTS.md");
    expect(artifacts).toHaveTextContent("opencode.json");
    expect(artifacts).toHaveTextContent(".opencode/commands/draft.md");
    expect(artifacts).toHaveTextContent(/compatibility escape hatch/i);
    expect(artifacts).toHaveTextContent(/not a supported parity path/i);
    expect(screen.queryByTestId("prompt-error")).toBeNull();
    expect(screen.queryByTestId("prompt-load-error")).toBeNull();
  });

  it("saves a per-Workspace override and shows the updated provenance", async () => {
    const user = userEvent.setup();
    const overrideText =
      "## My draft override\nWrite {{email_type}} for {{request}} using {{safe_zone_context}}.";
    const initial = makeView();
    const saved = makeView({ overrideKey: "draft", overrideTemplate: overrideText });
    let resolveSave: (outcome: PromptOutcome) => void = () => {};
    const savePromise = new Promise<PromptOutcome>((resolve) => {
      resolveSave = resolve;
    });
    const saveOverride = vi.fn().mockReturnValue(savePromise);
    const api = makeApi(updated(initial), { saveOverride });

    render(<PromptEditor api={api} />);
    const card = await screen.findByTestId("prompt-card-draft");
    const textarea = within(card).getByLabelText("Template for Draft");
    fireEvent.change(textarea, { target: { value: overrideText } });
    await user.click(within(card).getByRole("button", { name: "Save Draft override" }));

    expect(saveOverride).toHaveBeenCalledWith("draft", overrideText);
    expect(within(card).getByRole("button", { name: "Save Draft override" })).toBeDisabled();

    resolveSave(updated(saved));
    await waitFor(() =>
      expect(within(card).getByTestId("prompt-provenance-draft")).toHaveTextContent(
        "Workspace override",
      ),
    );
    expect(within(card).getByTestId("prompt-source-draft")).toHaveTextContent(
      "Workspace override (prompts/overrides.json)",
    );
    expect(within(card).getByLabelText("Template for Draft")).toHaveValue(overrideText);
    expect(
      within(card).getByRole("button", { name: "Reset Draft to App default" }),
    ).toBeEnabled();
    expect(within(card).getByRole("button", { name: "Save Draft override" })).toBeEnabled();

    // Other prompts keep their App-default provenance.
    expect(screen.getByTestId("prompt-provenance-setup")).toHaveTextContent("App default");
    expect(screen.getByTestId("prompt-provenance-reply")).toHaveTextContent("App default");
    expect(screen.queryByTestId("prompt-error")).toBeNull();
  });

  it("resets an override back to the App default", async () => {
    const user = userEvent.setup();
    const overrideText = "## Custom draft\n{{request}} {{safe_zone_context}}";
    const initial = makeView({ overrideKey: "draft", overrideTemplate: overrideText });
    const reset = makeView();
    const resetOverride = vi.fn().mockResolvedValue(updated(reset));
    const api = makeApi(updated(initial), { resetOverride });

    render(<PromptEditor api={api} />);
    const card = await screen.findByTestId("prompt-card-draft");
    expect(within(card).getByTestId("prompt-provenance-draft")).toHaveTextContent(
      "Workspace override",
    );
    expect(within(card).getByLabelText("Template for Draft")).toHaveValue(overrideText);

    await user.click(within(card).getByRole("button", { name: "Reset Draft to App default" }));

    expect(resetOverride).toHaveBeenCalledWith("draft");
    await waitFor(() =>
      expect(within(card).getByTestId("prompt-provenance-draft")).toHaveTextContent(
        "App default",
      ),
    );
    expect(within(card).getByTestId("prompt-source-draft")).toHaveTextContent(
      APP_DEFAULT_SOURCE,
    );
    expect(within(card).getByLabelText("Template for Draft")).toHaveValue(
      DEFAULT_TEMPLATES.draft,
    );
    expect(
      within(card).getByRole("button", { name: "Reset Draft to App default" }),
    ).toBeDisabled();
    expect(screen.queryByTestId("prompt-error")).toBeNull();
  });

  it("shows a load error when the Workspace prompt command fails or rejects", async () => {
    const failedApi = makeApi({ kind: "failed", message: "Complete Workspace setup first." });
    const { unmount } = render(<PromptEditor api={failedApi} />);
    const failed = await screen.findByTestId("prompt-load-error");
    expect(failed).toHaveTextContent("Could not load AI instructions");
    expect(failed).toHaveTextContent("Complete Workspace setup first.");
    expect(screen.queryByTestId("prompt-card-setup")).toBeNull();
    unmount();

    const rejectingApi = makeApi(Promise.reject(new Error("prompt backend unavailable")));
    render(<PromptEditor api={rejectingApi} />);
    const rejected = await screen.findByTestId("prompt-load-error");
    expect(rejected).toHaveTextContent("Could not load AI instructions");
    expect(rejected).toHaveTextContent("prompt backend unavailable");
    expect(screen.queryByTestId("prompt-editor-loading")).toBeNull();
  });

  it("shows validation errors from save without discarding the edited template", async () => {
    const user = userEvent.setup();
    const initial = makeView();
    const saveOverride = vi.fn().mockResolvedValue({
      kind: "invalid",
      field: "template",
      message: "Prompt template cannot be empty.",
    } satisfies PromptOutcome);
    const api = makeApi(updated(initial), { saveOverride });

    render(<PromptEditor api={api} />);
    const card = await screen.findByTestId("prompt-card-draft");
    const textarea = within(card).getByLabelText("Template for Draft");
    fireEvent.change(textarea, { target: { value: "   " } });

    // Empty drafts cannot be submitted from the editor.
    expect(within(card).getByRole("button", { name: "Save Draft override" })).toBeDisabled();

    fireEvent.change(textarea, { target: { value: "## Edited draft {{request}}" } });
    await user.click(within(card).getByRole("button", { name: "Save Draft override" }));

    const error = await screen.findByTestId("prompt-error");
    expect(error).toHaveTextContent("Prompt template cannot be empty.");
    expect(within(card).getByTestId("prompt-provenance-draft")).toHaveTextContent(
      "App default",
    );
    expect(within(card).getByLabelText("Template for Draft")).toHaveValue(
      "## Edited draft {{request}}",
    );
  });

  it("shows failure errors from save and reset as alerts and keeps the current state", async () => {
    const user = userEvent.setup();
    const overrideText = "## Custom draft\n{{request}}";
    const initial = makeView({ overrideKey: "draft", overrideTemplate: overrideText });
    const saveOverride = vi
      .fn()
      .mockResolvedValue({ kind: "failed", message: "Could not write prompts/overrides.json." });
    const resetOverride = vi
      .fn()
      .mockResolvedValue({ kind: "failed", message: "Reset failed: disk is read-only." });
    const api = makeApi(updated(initial), { saveOverride, resetOverride });

    render(<PromptEditor api={api} />);
    const card = await screen.findByTestId("prompt-card-draft");

    await user.click(within(card).getByRole("button", { name: "Save Draft override" }));
    expect(await screen.findByTestId("prompt-error")).toHaveTextContent(
      "Could not write prompts/overrides.json.",
    );
    expect(within(card).getByTestId("prompt-provenance-draft")).toHaveTextContent(
      "Workspace override",
    );

    await user.click(within(card).getByRole("button", { name: "Reset Draft to App default" }));
    await waitFor(() =>
      expect(screen.getByTestId("prompt-error")).toHaveTextContent(
        "Reset failed: disk is read-only.",
      ),
    );
    expect(within(card).getByTestId("prompt-provenance-draft")).toHaveTextContent(
      "Workspace override",
    );
    expect(within(card).getByLabelText("Template for Draft")).toHaveValue(overrideText);
  });

  it("surfaces a rejected save request as an alert", async () => {
    const user = userEvent.setup();
    const saveOverride = vi
      .fn()
      .mockRejectedValue(new Error("invoke failed: save_prompt_override"));
    const api = makeApi(updated(makeView()), { saveOverride });

    render(<PromptEditor api={api} />);
    const card = await screen.findByTestId("prompt-card-reply");
    await user.click(within(card).getByRole("button", { name: "Save Reply override" }));
    expect(await screen.findByTestId("prompt-error")).toHaveTextContent(
      "invoke failed: save_prompt_override",
    );
  });

  it("shows a non-blocking problem and conflict notices while keeping the editor usable", async () => {
    const view = makeView({
      problem: "Workspace prompt overrides are invalid: Unknown prompt key: ghost.",
      conflicts: ["Unrelated existing file was left untouched: AGENTS.md"],
      artifactStatus: "conflict",
    });
    const api = makeApi(updated(view));
    render(<PromptEditor api={api} />);

    expect(await screen.findByTestId("prompt-problem")).toHaveTextContent(
      "Unknown prompt key: ghost",
    );
    expect(screen.getByTestId("prompt-conflicts")).toHaveTextContent(
      "Unrelated existing file was left untouched: AGENTS.md",
    );
    expect(screen.getByTestId("prompt-card-setup")).toBeInTheDocument();
    expect(screen.getByTestId("prompt-card-draft")).toBeInTheDocument();
    expect(screen.queryByTestId("prompt-error")).toBeNull();
  });
});
