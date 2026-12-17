import type { AppSection } from "./navigation";

export type RequiredStepId = "mail" | "hidden" | "search" | "style" | "firstEmail";

export type ProbeState =
  | { state: "loading" }
  | { state: "ready"; done: boolean; pilotDone?: boolean }
  | { state: "error" };

export interface ChecklistStatus {
  mail: ProbeState;
  hidden: ProbeState;
  search: ProbeState;
  style: ProbeState;
  firstEmail: ProbeState;
}

export interface RequiredStep {
  id: RequiredStepId;
  title: string;
  description: string;
  actionLabel: string;
  target: AppSection;
  state: "loading" | "done" | "todo" | "error";
  isNext: boolean;
}

export interface OptionalCard {
  id: string;
  title: string;
  description: string;
  actionLabel: string;
  target: AppSection;
}

export const INITIAL_CHECKLIST_STATUS: ChecklistStatus = {
  mail: { state: "loading" },
  hidden: { state: "loading" },
  search: { state: "loading" },
  style: { state: "loading" },
  firstEmail: { state: "loading" },
};

const REQUIRED_ORDER: RequiredStepId[] = ["mail", "hidden", "search", "style", "firstEmail"];

function isProbeDone(probe: ProbeState): boolean {
  return probe.state === "ready" && probe.done;
}

export function isChecklistReady(status: ChecklistStatus): boolean {
  return REQUIRED_ORDER.every((id) => isProbeDone(status[id]));
}

function hiddenCopy(probe: ProbeState): {
  description: string;
  actionLabel: string;
  target: AppSection;
} {
  if (probe.state === "ready" && probe.done) {
    return {
      description: "Hidden details are checked and all your mail is approved for drafting.",
      actionLabel: "Review hidden details",
      target: "review",
    };
  }
  if (probe.state === "ready" && probe.pilotDone === false) {
    return {
      description:
        "Run a test on a few emails first, then check what gets hidden and approve processing all your mail.",
      actionLabel: "Run a test",
      target: "pilot",
    };
  }
  if (probe.state === "ready" && probe.pilotDone === true) {
    return {
      description: "Check what gets hidden, then approve processing all your mail.",
      actionLabel: "Review hidden details",
      target: "review",
    };
  }
  return {
    description:
      "Run a test on a few emails, check what gets hidden, and approve processing all your mail.",
    actionLabel: "Review hidden details",
    target: "review",
  };
}

export function buildRequiredSteps(status: ChecklistStatus): RequiredStep[] {
  const probes: Record<RequiredStepId, ProbeState> = {
    mail: status.mail,
    hidden: status.hidden,
    search: status.search,
    style: status.style,
    firstEmail: status.firstEmail,
  };
  const firstUnfinished = REQUIRED_ORDER.find((id) => !isProbeDone(probes[id])) ?? null;

  return [
    {
      id: "mail",
      title: "Add your sent mail",
      description: "Import your sent mail from Outlook, Gmail, or another export.",
      actionLabel: "Add mail",
      target: "sources",
    },
    {
      id: "hidden",
      title: "Check what's hidden",
      ...hiddenCopy(probes.hidden),
    },
    {
      id: "search",
      title: "Set up search",
      description: "Let the App find your past emails to use as writing examples.",
      actionLabel: "Set up search",
      target: "index",
    },
    {
      id: "style",
      title: "Learn your writing style",
      description: "Look at how you write so new drafts sound like you.",
      actionLabel: "Learn your style",
      target: "analysis",
    },
    {
      id: "firstEmail",
      title: "Write your first email",
      description: "Try a draft and see how it sounds in your voice.",
      actionLabel: "Start a draft",
      target: "draft",
    },
  ].map((step) => {
    const probe = probes[step.id as RequiredStepId];
    const state: RequiredStep["state"] =
      probe.state === "loading"
        ? "loading"
        : probe.state === "error"
          ? "error"
          : probe.done
            ? "done"
            : "todo";
    return {
      ...step,
      state,
      isNext: firstUnfinished === step.id,
    };
  }) as RequiredStep[];
}

export const OPTIONAL_CARDS: OptionalCard[] = [
  {
    id: "types",
    title: "Email types",
    description: "Sort your sent mail into types like requests, updates, and follow-ups.",
    actionLabel: "Open email types",
    target: "types",
  },
  {
    id: "recipients",
    title: "People you email",
    description: "Tell the App who your contacts are — manager, client, vendor — so drafts fit them.",
    actionLabel: "Open people you email",
    target: "recipients",
  },
  {
    id: "answers",
    title: "Saved answers",
    description: "Review answers and details the App can reuse when you write.",
    actionLabel: "Open saved answers",
    target: "answerbank",
  },
];
