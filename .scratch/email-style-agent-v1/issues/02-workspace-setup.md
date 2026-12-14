# 02: Workspace creation + first-run setup

**What to build:** First-run setup that creates a Workspace in a user-chosen local folder, guiding the user through their names and sending addresses (Latin and Arabic) and auto-detecting the OS. The wizard refuses known cloud-sync roots unless the user confirms with a typed override, creates the two-zone folder structure, records progress in `setup_state.json`, and resumes where it left off.

**Blocked by:** 01.

**Decision refs:** Q4, Q8, Q9, Q23 · ADR 0003

**Status:** ready-for-agent

- [ ] Wizard collects Workspace location, display names, and all sending addresses (Latin and Arabic); OS is auto-detected and shown.
- [ ] Creating a Workspace inside a known sync root (OneDrive, Dropbox, Google Drive, network path) is blocked unless the user types an explicit override.
- [ ] Workspace contains the Private Zone areas (raw mail, maps, facts, inbox, restored, review, raw edits), Safe Zone, profile, drafts, feedback, tests, and prompts areas.
- [ ] `setup_state.json` records stage, status, and timestamp; closing and reopening resumes at the saved step.
- [ ] Workflow-seam tests cover fresh creation, resume, sync-root block, and override; no mail is read.
