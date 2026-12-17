# 01: App shell, grouped navigation, Get started home, and detail-disclosure pattern

**What to build:** Replace the flat 13-item sidebar with the grouped task-first navigation (Get started; Write: Write an email, Reply to an email; Your writing: Writing style, Email types, People you email, Saved answers, What I've learned; Set up: Your mail, Try a few emails, Check what's hidden, Search; Advanced: Troubleshooting, AI instructions; Settings), remove the dead "Dashboard — Soon" item, make Get started the default landing screen on every open, and show the Workspace block as a plain "Your folder" indicator. Build the new Get started screen using only existing read commands: the five required steps (Add your sent mail; Check what's hidden through Try a few emails and Review step 1; Set up search; Learn your writing style; Write your first email), ticked from existing saved state, with the first unfinished step marked next, independent per-step loading/failure notes, optional "Make it better" cards (Email types, People you email, Saved answers), and the "You're ready" state with Write an email / Reply to an email buttons and checklist collapsed under "Setup complete". Pull the prompt editor out of Settings into the Advanced → AI instructions screen without changing its behavior. Add one accessible reusable "Show details" / "Technical details" disclosure pattern. Keep every existing screen reachable and every existing behavior/gate/command intact.

**Blocked by:** None (can start immediately)

**Decision refs:** Q39, Q41, Q43, Q44, Q45, Q46, Q47, Q48

**Status:** done

- [x] Sidebar renders the approved grouped order and labels with plain group headings and accessible current-page state; "Dashboard — Soon" is gone; Settings stays standalone.
- [x] App opens on Get started by default, including for completed Workspaces, and every existing screen remains directly reachable with unchanged behavior.
- [x] Sidebar folder indicator uses "Your folder" plain wording and shows the folder name/path without zone jargon.
- [x] Get started shows the five required steps in order with done/not-done states derived from existing snapshots (sources, review snapshot with passed Review step 1, index existence, analysis stats, saved drafts), first unfinished step marked as next, and links into existing screens via a navigation callback.
- [x] Get started includes optional "Make it better" cards for Email types, People you email, and Saved answers without making them required.
- [x] Per-step reads fail independently with a plain note and usable link; no new Tauri command, schema, gate, or behavior is introduced.
- [x] When all five required steps are done, Get started becomes "You're ready" with Write an email and Reply to an email buttons and collapses the checklist under "Setup complete"; remount refreshes status.
- [x] Prompt editor renders as the Advanced → AI instructions screen instead of inside Settings; Settings keeps all existing AI service/key/switch/test behavior.
- [x] One reusable accessible disclosure pattern ("Show details"/"Technical details") is implemented and tested, with keyboard/ARIA support.
- [x] Existing screen tests that only navigate via sidebar labels are updated minimally; new Vitest tests cover grouped sidebar, default landing, checklist/ready/partial/failure states, optional cards, Settings/AI instructions split, and disclosure behavior; the fast gate passes.

## Comments

Closed 2026-12-17. Implemented in ea892c3 (grouped task-first sidebar, Get started landing/checklist from existing read commands, shared DetailsDisclosure, prompt editor moved to Advanced → AI instructions) and review fixes in 9ea3e79 (accessible group labelling, failure/test-run checklist handling, disclosure/test semantics). Frontend Vitest 35 files / 264 tests, build, lints, and final `scripts/check.ps1 -Quiet` gate green; real Windows proof in `docs/device-proof-plain-language.md`.
