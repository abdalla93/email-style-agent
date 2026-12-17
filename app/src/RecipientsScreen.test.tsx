import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { invoke } from "@tauri-apps/api/core";
import App from "./App";
import RecipientsScreen from "./RecipientsScreen";
import type { RecipientsApi } from "./recipientsApi";
import type {
  FreeModelProfile,
  RecipientAliasView,
  RecipientCategoryView,
  RecipientsOutcome,
  RecipientsSnapshot,
  SetupSnapshot,
} from "./types";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

const invokeMock = vi.mocked(invoke);
const NOW = "2026-12-15T10:00:00Z";

function makeAlias(overrides: Partial<RecipientAliasView> = {}): RecipientAliasView {
  return {
    alias: "rcpt_b2gcsrquiz",
    category: "manager",
    inferredCategory: "manager",
    confirmed: false,
    source: "inferred",
    confidence: "high",
    status: "ok",
    emailCount: 6,
    domainType: "internal",
    languages: { en: 6 },
    evidence: [
      "Domain type: internal (same organization as the sender).",
      "History: 6 email(s) with this Recipient Alias.",
      "Internal domain plus formal tone suggests a manager.",
    ],
    notes: {
      language: "en",
      languages: { en: 6 },
      register: "formal",
      greetingPattern: "Dear <PERSON>,",
      signoffPattern: "Best regards, <ME>",
      status: "ok",
      identityResolved: true,
      notes: [
        "6 email(s) observed in en.",
        "Register: formal.",
        "Resolved locally to a known contact in the Private Zone; names and addresses are never stored here.",
      ],
    },
    ...overrides,
  };
}

function makeCategory(overrides: Partial<RecipientCategoryView> = {}): RecipientCategoryView {
  return {
    label: "manager",
    aliases: ["rcpt_b2gcsrquiz"],
    aliasCount: 1,
    emailCount: 6,
    confidence: "high",
    status: "ok",
    confirmed: false,
    evidence: [
      "1 Recipient Alias(es) · 6 email(s).",
      "Domain types: internal (1).",
      "Languages: en (1).",
      "Average formality: 0.85 (formal).",
    ],
    ...overrides,
  };
}

const MARKDOWN = `# Recipient Categories

## Overview
- Recipient Aliases: 3 · Emails: 12

## manager
### How your style shifts
- Formality: 0.85 (formal; overall 0.58).
`;

function makeSnapshot(overrides: Partial<RecipientsSnapshot> = {}): RecipientsSnapshot {
  const manager = makeAlias();
  const friend = makeAlias({
    alias: "rcpt_kvrxvmteqt",
    category: "friend",
    inferredCategory: "friend",
    confidence: "high",
    emailCount: 5,
    domainType: "free",
    evidence: [
      "Domain type: free-mail provider.",
      "History: 5 email(s) with this Recipient Alias.",
      "Free-mail domain with casual tone suggests a friend.",
    ],
    notes: {
      language: "en",
      languages: { en: 5 },
      register: "casual",
      greetingPattern: "Hey <PERSON>,",
      signoffPattern: "Cheers, <ME>",
      status: "ok",
      identityResolved: false,
      notes: ["5 email(s) observed in en.", "Register: casual."],
    },
  });
  const thin = makeAlias({
    alias: "rcpt_qcoqs36kir",
    category: "unknown",
    inferredCategory: "unknown",
    confidence: "low",
    status: "thin",
    emailCount: 1,
    domainType: "internal",
    evidence: [
      "Domain type: internal (same organization as the sender).",
      "Thin history: fewer than 3 emails; category marked unknown rather than guessed.",
    ],
    notes: {
      language: "en",
      languages: { en: 1 },
      register: "formal",
      greetingPattern: "Dear <PERSON>,",
      signoffPattern: "none observed",
      status: "thin",
      identityResolved: false,
      notes: ["Thin history: fewer than 3 emails; notes are provisional."],
    },
  });
  return {
    workspacePath: "D:\\EmailWorkspace",
    hasState: true,
    hasPeople: true,
    statePath: "profile/recipients_state.json",
    markdownPath: "profile/recipients.md",
    peoplePath: "profile/people.json",
    markdown: MARKDOWN,
    generatedAt: NOW,
    updatedAt: NOW,
    peopleGeneratedAt: NOW,
    peopleNoData: false,
    problem: null,
    standardCategories: [
      "manager",
      "colleague",
      "client",
      "vendor",
      "friend",
      "official",
      "unknown",
    ],
    categories: [
      makeCategory({ label: "manager", aliases: [manager.alias], aliasCount: 1, emailCount: 6 }),
      makeCategory({
        label: "friend",
        aliases: [friend.alias],
        aliasCount: 1,
        emailCount: 5,
        evidence: [
          "1 Recipient Alias(es) · 5 email(s).",
          "Domain types: free (1).",
          "Languages: en (1).",
          "Average formality: 0.00 (casual).",
        ],
      }),
      makeCategory({
        label: "unknown",
        aliases: [thin.alias],
        aliasCount: 1,
        emailCount: 1,
        confidence: "low",
        status: "thin",
        evidence: [
          "1 Recipient Alias(es) · 1 email(s).",
          "Thin/unknown history for 1 alias(es) — marked unknown/thin rather than guessed.",
        ],
      }),
    ],
    aliases: [manager, friend, thin],
    totalAliases: 3,
    totalEmails: 12,
    ...overrides,
  };
}

function emptySnapshot(): RecipientsSnapshot {
  return makeSnapshot({
    hasState: false,
    hasPeople: false,
    markdown: null,
    generatedAt: null,
    updatedAt: null,
    peopleGeneratedAt: null,
    peopleNoData: true,
    categories: [],
    aliases: [],
    totalAliases: 0,
    totalEmails: 0,
  });
}

const freeProfile: FreeModelProfile = {
  id: "opencode-free",
  displayName: "OpenCode Free — DeepSeek V4.1 Flash",
  provider: "OpenCode",
  model: "opencode/deepseek-v4.1-flash-free",
  runtime: "OpenCode CLI",
  agent: "email-writer",
  priceNote: "$0 while free (limited time)",
  contextNote: "200K context · zero-retention provider",
  summary: "Writer-only free model.",
  isDefault: true,
};

const completedWorkspace: SetupSnapshot = {
  os: { id: "windows", label: "Windows" },
  workspacePath: "D:\\EmailWorkspace",
  workspaceExists: true,
  setupComplete: true,
  problem: null,
  state: {
    stage: "complete",
    status: "completed",
    timestamp: "2026-12-15T09:05:00Z",
    workspacePath: "D:\\EmailWorkspace",
    displayNames: { latin: "Mira Hanna", arabic: "ميرا حنا" },
    addresses: ["mira@example.com"],
    syncOverride: false,
    syncRoot: null,
  },
};

beforeEach(() => {
  invokeMock.mockReset();
});

describe("RecipientsScreen", () => {
  it("lists inferred categories with evidence/confidence and aliases with notes", async () => {
    const api: RecipientsApi = {
      getSnapshot: vi.fn().mockResolvedValue(makeSnapshot()),
      infer: vi.fn(),
      confirmCategory: vi.fn(),
      renameCategory: vi.fn(),
      assignCategory: vi.fn(),
    };
    render(<RecipientsScreen api={api} />);

    expect(await screen.findByTestId("recipients-screen")).toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 1 })).toHaveTextContent("People you email");
    expect(screen.queryByText(/Stage \d|Safe Zone only/)).not.toBeInTheDocument();
    const managerCard = screen.getByTestId("recipient-category-manager");
    expect(within(managerCard).getByText("Relationship")).toBeInTheDocument();
    expect(within(managerCard).getByText("manager")).toBeInTheDocument();
    expect(within(managerCard).getByText("confidence high")).toBeInTheDocument();
    expect(within(managerCard).getByTestId("category-evidence-manager")).toHaveTextContent(
      /Domain types: internal/,
    );
    expect(within(managerCard).getByTestId("category-evidence-manager")).toHaveTextContent(
      /Average formality: 0.85/,
    );
    const unknownCard = screen.getByTestId("recipient-category-unknown");
    expect(within(unknownCard).getByText("thin")).toBeInTheDocument();
    expect(within(unknownCard).getByTestId("category-evidence-unknown")).toHaveTextContent(
      /marked unknown\/thin rather than guessed/,
    );

    const managerAlias = screen.getByTestId("recipient-alias-rcpt_b2gcsrquiz");
    expect(within(managerAlias).getByText("rcpt_b2gcsrquiz")).toBeInTheDocument();
    expect(managerAlias).toHaveTextContent(/6 email\(s\) · suggested relationship: manager/);
    expect(screen.getByTestId("alias-details-rcpt_b2gcsrquiz")).not.toHaveAttribute("open");
    const notes = within(managerAlias).getByTestId("recipient-notes-rcpt_b2gcsrquiz");
    expect(notes).toHaveTextContent(/Language/);
    expect(notes).toHaveTextContent(/Register/);
    expect(notes).toHaveTextContent(/formal/);
    expect(notes).toHaveTextContent(/Dear <PERSON>,/);
    expect(notes).toHaveTextContent(/Best regards, <ME>/);

    const thinAlias = screen.getByTestId("recipient-alias-rcpt_qcoqs36kir");
    expect(within(thinAlias).getByText("thin")).toBeInTheDocument();
    expect(within(thinAlias).getByTestId("recipient-notes-rcpt_qcoqs36kir")).toHaveTextContent(
      /provisional/,
    );
    expect(screen.getByTestId("recipients-markdown")).toHaveTextContent(
      /How your style shifts/,
    );
  });

  it("confirms a category and persists the confirmed state", async () => {
    const user = userEvent.setup();
    const snapshot = makeSnapshot();
    const confirmed = makeSnapshot({
      categories: snapshot.categories.map((category) =>
        category.label === "manager" ? { ...category, confirmed: true } : category,
      ),
      aliases: snapshot.aliases.map((entry) =>
        entry.alias === "rcpt_b2gcsrquiz"
          ? { ...entry, confirmed: true, source: "confirmed" }
          : entry,
      ),
    });
    const confirmCategory = vi.fn().mockResolvedValue({
      status: "updated",
      snapshot: confirmed,
    } satisfies RecipientsOutcome);
    const api: RecipientsApi = {
      getSnapshot: vi.fn().mockResolvedValue(snapshot),
      infer: vi.fn(),
      confirmCategory,
      renameCategory: vi.fn(),
      assignCategory: vi.fn(),
    };
    render(<RecipientsScreen api={api} />);
    await screen.findByTestId("recipient-category-manager");

    await user.click(
      screen.getByRole("button", { name: "Confirm relationship manager" }),
    );
    await waitFor(() => expect(confirmCategory).toHaveBeenCalledWith("manager"));
    expect(await screen.findByTestId("category-confirmed-manager")).toHaveTextContent(
      "confirmed",
    );
    expect(
      screen.getByRole("button", { name: "Confirm relationship manager" }),
    ).toBeDisabled();
  });

  it("renames a category and updates the snapshot/markdown", async () => {
    const user = userEvent.setup();
    const snapshot = makeSnapshot();
    const renamedSnapshot = makeSnapshot({
      categories: snapshot.categories.map((category) =>
        category.label === "manager" ? { ...category, label: "boss" } : category,
      ),
      aliases: snapshot.aliases.map((entry) =>
        entry.alias === "rcpt_b2gcsrquiz" ? { ...entry, category: "boss" } : entry,
      ),
      markdown: MARKDOWN.replace("## manager", "## boss"),
    });
    const renameCategory = vi.fn().mockResolvedValue({
      status: "updated",
      snapshot: renamedSnapshot,
    } satisfies RecipientsOutcome);
    const api: RecipientsApi = {
      getSnapshot: vi.fn().mockResolvedValue(snapshot),
      infer: vi.fn(),
      confirmCategory: vi.fn(),
      renameCategory,
      assignCategory: vi.fn(),
    };
    render(<RecipientsScreen api={api} />);
    await screen.findByTestId("recipient-category-manager");

    await user.click(screen.getByRole("button", { name: "Rename relationship manager" }));
    const input = screen.getByLabelText("New name for manager");
    await user.clear(input);
    await user.type(input, "boss");
    await user.click(screen.getByRole("button", { name: "Save new name for manager" }));

    await waitFor(() => expect(renameCategory).toHaveBeenCalledWith("manager", "boss"));
    expect(await screen.findByTestId("recipient-category-boss")).toBeInTheDocument();
    expect(screen.queryByTestId("recipient-category-manager")).not.toBeInTheDocument();
    expect(screen.getByTestId("recipients-markdown")).toHaveTextContent("## boss");
    const alias = screen.getByTestId("recipient-alias-rcpt_b2gcsrquiz");
    expect(within(alias).getByLabelText("Relationship for rcpt_b2gcsrquiz")).toHaveValue("boss");
    // The reserved unknown relationship cannot be renamed.
    const unknownCard = screen.getByTestId("recipient-category-unknown");
    expect(
      within(unknownCard).queryByRole("button", { name: "Rename relationship unknown" }),
    ).not.toBeInTheDocument();
  });

  it("adjusts one alias category with the selector and keeps its notes", async () => {
    const user = userEvent.setup();
    const snapshot = makeSnapshot();
    const assigned = makeSnapshot({
      aliases: snapshot.aliases.map((entry) =>
        entry.alias === "rcpt_kvrxvmteqt"
          ? { ...entry, category: "client", confirmed: true, source: "user" }
          : entry,
      ),
    });
    const assignCategory = vi.fn().mockResolvedValue({
      status: "updated",
      snapshot: assigned,
    } satisfies RecipientsOutcome);
    const api: RecipientsApi = {
      getSnapshot: vi.fn().mockResolvedValue(snapshot),
      infer: vi.fn(),
      confirmCategory: vi.fn(),
      renameCategory: vi.fn(),
      assignCategory,
    };
    render(<RecipientsScreen api={api} />);
    const select = await screen.findByLabelText("Relationship for rcpt_kvrxvmteqt");
    expect(select).toHaveValue("friend");

    await user.selectOptions(select, "client");
    await waitFor(() =>
      expect(assignCategory).toHaveBeenCalledWith("rcpt_kvrxvmteqt", "client"),
    );
    expect(select).toHaveValue("client");
    expect(
      within(screen.getByTestId("recipient-notes-rcpt_kvrxvmteqt")).getByText(/Hey <PERSON>,/),
    ).toBeInTheDocument();
  });

  it("shows the empty state and runs inference to populate categories", async () => {
    const user = userEvent.setup();
    const populated = makeSnapshot();
    const infer = vi.fn().mockResolvedValue({
      status: "updated",
      snapshot: populated,
    } satisfies RecipientsOutcome);
    const api: RecipientsApi = {
      getSnapshot: vi.fn().mockResolvedValue(emptySnapshot()),
      infer,
      confirmCategory: vi.fn(),
      renameCategory: vi.fn(),
      assignCategory: vi.fn(),
    };
    render(<RecipientsScreen api={api} />);

    expect(await screen.findByTestId("recipients-empty")).toHaveTextContent(
      /No relationships yet/,
    );
    await user.click(screen.getByRole("button", { name: "Infer relationships" }));
    await waitFor(() => expect(infer).toHaveBeenCalledTimes(1));
    expect(await screen.findByTestId("recipient-category-manager")).toBeInTheDocument();
    expect(screen.queryByTestId("recipients-empty")).not.toBeInTheDocument();
    expect(screen.getByTestId("recipient-notes-rcpt_b2gcsrquiz")).toHaveTextContent(
      /Register/,
    );
  });

  it("shows failure outcomes, request errors, and disables the action while busy", async () => {
    const user = userEvent.setup();
    const failure: RecipientsOutcome = {
      status: "failure",
      code: "category_exists",
      title: "Category name already in use",
      message: "Another category already has that name.",
      hint: "Choose a different name.",
    };
    let resolveInfer: ((outcome: RecipientsOutcome) => void) | undefined;
    const infer = vi.fn(
      () =>
        new Promise<RecipientsOutcome>((resolve) => {
          resolveInfer = resolve;
        }),
    );
    const api: RecipientsApi = {
      getSnapshot: vi.fn().mockResolvedValue(makeSnapshot()),
      infer,
      confirmCategory: vi.fn(),
      renameCategory: vi
        .fn()
        .mockRejectedValueOnce(new Error("Tauri command failed")),
      assignCategory: vi.fn(),
    };
    render(<RecipientsScreen api={api} />);
    await screen.findByTestId("recipient-category-manager");

    const inferButton = screen.getByRole("button", { name: "Infer relationships" });
    await user.click(inferButton);
    expect(screen.getByRole("button", { name: /Inferring/ })).toBeDisabled();
    resolveInfer?.(failure);
    const errorCard = await screen.findByTestId("recipients-error");
    expect(errorCard).toHaveAttribute("data-error-code", "category_exists");
    expect(errorCard).toHaveTextContent(/Category name already in use/);
    expect(screen.getByTestId("recipients-error-hint")).toHaveTextContent(
      /Choose a different name/,
    );

    await user.click(screen.getByRole("button", { name: "Rename relationship manager" }));
    await user.type(screen.getByLabelText("New name for manager"), "-x");
    await user.click(screen.getByRole("button", { name: "Save new name for manager" }));
    expect(await screen.findByTestId("recipients-request-error")).toHaveTextContent(
      /Tauri command failed/,
    );
    expect(screen.queryByTestId("recipients-error")).not.toBeInTheDocument();
  });

  it("shows a load error with retry recovery", async () => {
    const user = userEvent.setup();
    const getSnapshot = vi
      .fn()
      .mockRejectedValueOnce(new Error("snapshot unavailable"))
      .mockResolvedValueOnce(makeSnapshot());
    const api: RecipientsApi = {
      getSnapshot,
      infer: vi.fn(),
      confirmCategory: vi.fn(),
      renameCategory: vi.fn(),
      assignCategory: vi.fn(),
    };
    render(<RecipientsScreen api={api} />);

    expect(await screen.findByTestId("recipients-load-error")).toHaveTextContent(
      /snapshot unavailable/,
    );
    await user.click(screen.getByRole("button", { name: "Try again" }));
    expect(await screen.findByTestId("recipient-category-manager")).toBeInTheDocument();
    expect(getSnapshot).toHaveBeenCalledTimes(2);
  });

  it("shows a problem banner from the snapshot", async () => {
    const api: RecipientsApi = {
      getSnapshot: vi
        .fn()
        .mockResolvedValue(makeSnapshot({ problem: "State file could not be read." })),
      infer: vi.fn(),
      confirmCategory: vi.fn(),
      renameCategory: vi.fn(),
      assignCategory: vi.fn(),
    };
    render(<RecipientsScreen api={api} />);
    expect(await screen.findByTestId("recipients-problem")).toHaveTextContent(
      /State file could not be read/,
    );
  });
});

describe("App Recipients navigation", () => {
  it("opens the Recipients screen from the sidebar and loads the snapshot", async () => {
    invokeMock.mockImplementation(((command: string) => {
      if (command === "get_free_model_profile") {
        return Promise.resolve(freeProfile);
      }
      if (command === "get_setup_snapshot") {
        return Promise.resolve(completedWorkspace);
      }
      if (command === "get_recipients_snapshot") {
        return Promise.resolve(makeSnapshot());
      }
      return Promise.reject(new Error(`unexpected command: ${command}`));
    }) as typeof invoke);
    const user = userEvent.setup();

    render(<App />);
    await user.click(await screen.findByRole("button", { name: "People you email" }));

    expect(await screen.findByTestId("recipients-screen")).toBeInTheDocument();
    expect(await screen.findByTestId("recipient-category-manager")).toBeInTheDocument();
    expect(invokeMock).toHaveBeenCalledWith("get_recipients_snapshot");
  });
});
