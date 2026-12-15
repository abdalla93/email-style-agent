# Email Style Agent — agent pointers

Read these before changing anything:
- Product plan, v1 scope and v1.1 deferrals — `PLAN.md`
- Vocabulary — `GLOSSARY.md`; use its terms in UI copy, identifiers, and tests, and check the `_Avoid_` lines before naming a concept.
- Decisions — `docs/design-review-2026-12-14.md` (Q1–Q24, decision refs use these Q-numbers) and `docs/adr/` (0001–0004).
- Active spec and tickets — `.scratch/email-style-agent-v1/spec.md` and `.scratch/email-style-agent-v1/issues/`; tracker conventions in `docs/agents/issue-tracker.md`, `docs/agents/triage-labels.md`, `docs/agents/domain.md`.
- Implementing, reviewing, or resuming a ticket — read `docs/agents/ticket-runner-brief.md` first: branch/worktree setup, bootstrap and cleanup scripts, check command, model probe, decision-ref conventions, and report format.
- Running checks — `powershell -NoProfile -ExecutionPolicy Bypass -File scripts\check.ps1` (single source of truth: pipeline tests, Rust fmt/clippy/tests, frontend tests/build, ticket + vocabulary lints, release/docs contract check).
- Bootstrapping a worktree — `scripts/setup-worktree.ps1` (vendors the Python bundle, installs npm deps); cleanup — `scripts/remove-worktree.ps1`, `scripts/cleanup-worktrees.ps1`. Cargo artifacts go to `H:\work\email-target\cargo` via `.cargo/config.toml`.
- Live Windows UI proof — probe the free model with `scripts/model-probe.ps1`, then reuse `docs/device-proof/ui.mjs` (WebView2 CDP port 9223) instead of writing a new driver.
- Deep docs — `README.md` (product page), `docs/DEVELOPMENT.md` (developer quick start, build, checks, packaging), `app/README.md`, `pipeline/README.md`, `docs/device-proof-v1.md`.
