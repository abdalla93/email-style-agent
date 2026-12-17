# Ticket runner brief

Common rules for anyone implementing, reviewing, or resuming a ticket in this repo. Per-ticket scope and acceptance
criteria live in the ticket file; product decisions live in `PLAN.md`, `GLOSSARY.md`, `docs/design-review-*.md`,
and `docs/adr/`. Don't restate those in prompts or reports — point at them.

Before writing a spec or ticket breakdown, or dispatching parallel tickets, apply
[`docs/agents/spec-checklist.md`](spec-checklist.md): contract checks vs guide prose, sequencing shared screen
composition, automated checks vs the single final device-proof ticket, and per-worktree Cargo/log defaults.

## Worktree, branch, bootstrap
- Orchestrator supplies or creates the isolated worktree; implementer works only there and never edits ticket status files.
- Branch from the current integration branch: `ticket/NN-slug` (or `fix/<slug>`). Commit all work on that branch; before
  reporting done, merge the latest integration branch (`feat/v1`) into it and resolve conflicts. Keep new UI in new
  component files and make shared-file edits additive unless the ticket owns a refactor.
- Bootstrap once per fresh worktree: `powershell -NoProfile -ExecutionPolicy Bypass -File scripts\setup-worktree.ps1`
  (vendors CPython 3.13.17 + pinned wheels into gitignored `pipeline/vendor`, runs `npm ci` when `app/node_modules` is
  missing). `.cargo/config.toml` pins the shared Cargo build root to `H:\work\email-target\cargo`; the verification and
  packaging scripts default each worktree to its own `H:\work\email-target\cargo\<worktree-leaf>` subdirectory unless
  `CARGO_TARGET_DIR` is explicitly set. `scripts/check.ps1 -Quiet` uses a unique per-worktree/run temp log by default.
  Keep model caches, portable builds, and proof outputs on `H:`. Never commit `pipeline/vendor`, `node_modules`,
  model caches, or build outputs.
- Cleanup: use `scripts/remove-worktree.ps1 -Path <path> -Force [-DeleteBranch]`, then `scripts/cleanup-worktrees.ps1`.
  Do not relocate worktree roots with filesystem moves.

## Verification and TDD
- `scripts/check.ps1` is the single fast verification gate; its steps, switches, and the separate portable package
  verification (`scripts/verify-portable.ps1`, run directly or with `-WithPortable` when packaging/release files change)
  are documented in `docs/DEVELOPMENT.md` → Verification gate. Use `-Quiet` for local/background/hook runs (full log
  saved; failure tail prints). It auto-bootstraps if needed. A git pre-commit hook runs it (enable once with
  `git config core.hooksPath .githooks`; bypass WIP commits only with `SKIP_CHECK=1`).
- Review-time judgement calls live in `CODING_STANDARDS.md`.
- Load the `tdd` skill and write tests first where the harness allows. Tests use the workflow contract seam
  (`FakeComposer`, fake embedder mode, temp Workspace, real embedded Python); never download models, call live network
  providers, or touch real mail in tests. Add tests for new behavior and keep existing suites green — do not weaken or
  skip failing tests to pass.
- Model-backed or UI proofs: run `scripts/model-probe.ps1` before live phases. On `MODEL_PROBE blocked` (free-tier
  429/limit) or a missing provider key, record the phase as BLOCKED honestly and use labelled synthetic fixtures; never
  fabricate outputs. Reuse `docs/device-proof/ui.mjs` (WebView2 CDP port 9223) and commit new phase scripts under
  `docs/device-proof/`. Do not kill shared processes or overwrite another agent's proof workspace.

## Decisions and vocabulary
- Decision refs use design-review Q-numbers (`Q1`–`Q24`) plus ADR numbers (`ADR 0001`–`0004`); there is no D-number
  registry. New tickets cite the Q/ADR refs they implement.
- Before writing UI copy or identifiers, check `GLOSSARY.md` `_UI label_` and `_Avoid_` lines. Canonical terms govern
  identifiers, tests, and docs; user-facing UI copy uses each term's `_UI label_` where present, and `_Avoid_` words may
  appear inside UI labels only (design review 2026-12-17 Q38–Q50). Stable wire/storage names may keep legacy terms when
  renaming them would break contracts. The narrow check in `scripts/lint-vocabulary.mjs` enforces the UI-label
  conventions; extend its explicit patterns when a new mechanical convention appears rather than adding prose rules.

## Reporting
- Report only: branch, worktree path, commit SHA, tests/checks run with results, anything unverified or blocked (with the
  captured error), decisions/open questions, and manual follow-ups for the user. Keep it short; point to files/docs
  instead of pasting them.
- Done means: ticket acceptance criteria met (or explicitly marked blocked/unverified with evidence), `scripts/check.ps1`
  passes on the branch (plus `scripts/verify-portable.ps1` when packaging/release files changed), and the integration
  branch has been merged in.
