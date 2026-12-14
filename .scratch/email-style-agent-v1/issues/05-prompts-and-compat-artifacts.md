# 05: Prompt defaults, overrides, generated compatibility files

**What to build:** App-owned prompt templates for setup, analysis, Draft, and Reply, with an optional per-Workspace override editor (edit, reset to default). From the same sources the app generates the Workspace's compatibility artifacts â€” `AGENTS.md`, the `opencode.json` lockdown permissions, and `.opencode/commands/*.md` â€” and regenerates them whenever prompts change. The TUI path is compatibility only and is not tested for parity.

**Blocked by:** 02.

**Decision refs:** Q1, Q2, Q13 Â· ADR 0001

**Status:** done

- [x] The prompt editor lists each App default with provenance, allows per-Workspace overrides, and resets overrides to the App default.
- [x] Generated `AGENTS.md`, `opencode.json`, and commands are derived from the same sources and regenerated on change; unknown override keys are rejected.
- [x] Generated `opencode.json` denies reads of the Private Zone and env files and denies the private-only helper scripts, while script edits and other shell actions stay on ask.
- [x] Workflow-seam tests cover default-vs-override resolution, regeneration, and that prompts sent to the Composer contain only Safe Zone and request text.
- [x] Generated files state that the TUI entry is a compatibility escape hatch, not a supported parity path.

