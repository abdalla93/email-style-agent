# 01: Native file/folder picker for Add source

**What to build:** Choosing a classic Outlook `.pst` in the Add source flow uses a native Windows file picker, with the editable/pasteable path field kept as fallback. The picker is a reusable, injectable UI dependency for every later file/folder Source flow and a thin Tauri dialog-plugin wrapper in production. No preview/import behavior changes.

**Blocked by:** None (can start immediately)

**Decision refs:** Q29, Q30, Q35

**Status:** done

- [ ] The classic Outlook Add source step shows a native **Choose file** action beside the path input; choosing a file fills a visible, editable, pasteable path input; cancelling leaves it unchanged; manual path entry still previews/imports exactly as before.
- [ ] The production picker is a thin wrapper over the Tauri dialog plugin with narrowly scoped capability permissions (file open only); the UI receives the picker as an injectable dependency so Vitest uses a fake and never opens a native dialog.
- [ ] The picker dependency exposes reusable pick-file and pick-folder operations for later file/folder Source flows without duplicating picker code.
- [ ] Existing classic Outlook preview/import tests remain green; new Vitest tests cover picker fill, cancel/no-change, manual path fallback, and that paths are not written to console/logs.
- [ ] `scripts/check.ps1` passes on the ticket branch (Rust fmt/clippy/tests, frontend tests/build, ticket/vocabulary/release-contract lints); lockfiles are updated if a dependency is added.
- [ ] New UI copy uses Source / Source Type vocabulary (no "provider" for Outlook).

## Comments

Closed 2026-12-16. Merged `ticket/01-native-file-folder-picker` (2acf22f) into `feat/mail-source-expansion` at 9f2214b; verified full check gate green and 181 frontend tests passed. Added reusable `SourcePicker` seam + `SourcePathField`, Tauri dialog plugin with `dialog:allow-open`, lockfile updates.
