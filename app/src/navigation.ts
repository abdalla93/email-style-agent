export type AppSection =
  | "getstarted"
  | "draft"
  | "reply"
  | "analysis"
  | "types"
  | "recipients"
  | "answerbank"
  | "lessons"
  | "sources"
  | "pilot"
  | "review"
  | "index"
  | "diagnostics"
  | "aiinstructions"
  | "settings";

export interface NavItem {
  section: AppSection;
  label: string;
}

export interface NavGroup {
  id: string;
  label: string | null;
  items: NavItem[];
}

/** Task-first sidebar structure (design review 2026-12-17 Q44). */
export const NAV_GROUPS: NavGroup[] = [
  {
    id: "start",
    label: null,
    items: [{ section: "getstarted", label: "Get started" }],
  },
  {
    id: "write",
    label: "Write",
    items: [
      { section: "draft", label: "Write an email" },
      { section: "reply", label: "Reply to an email" },
    ],
  },
  {
    id: "writing",
    label: "Your writing",
    items: [
      { section: "analysis", label: "Writing style" },
      { section: "types", label: "Email types" },
      { section: "recipients", label: "People you email" },
      { section: "answerbank", label: "Saved answers" },
      { section: "lessons", label: "What I've learned" },
    ],
  },
  {
    id: "setup",
    label: "Set up",
    items: [
      { section: "sources", label: "Your mail" },
      { section: "pilot", label: "Try a few emails" },
      { section: "review", label: "Check what's hidden" },
      { section: "index", label: "Search" },
    ],
  },
  {
    id: "advanced",
    label: "Advanced",
    items: [
      { section: "diagnostics", label: "Troubleshooting" },
      { section: "aiinstructions", label: "AI instructions" },
    ],
  },
  {
    id: "settings",
    label: null,
    items: [{ section: "settings", label: "Settings" }],
  },
];

export const DEFAULT_SECTION: AppSection = "getstarted";
