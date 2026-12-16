# Spec and ticket checklist

Repo-specific rules for specs, ticket breakdowns, parallel dispatch, and verification. Read with
[`docs/agents/ticket-runner-brief.md`](ticket-runner-brief.md) and
[`CODING_STANDARDS.md`](../../CODING_STANDARDS.md); apply this checklist before writing or dispatching tickets.

## Contract checks and docs

- Contract checks assert observable contracts only: stable identifiers and links, required legal/disclaimer lines,
  file existence, layout/hashes, and absence of local paths or tracked binaries. Never assert guide prose, headings,
  paragraph wording, or copied test counts; those go stale on routine docs edits (see `CODING_STANDARDS.md`).
- Keep durable repo rules in `docs/`, `CODING_STANDARDS.md`, or this checklist instead of repeating them in every
  ticket prompt. Point at the file in the prompt.

## Parallel tickets and shared composition

- If two tickets would edit the same shared screen composition or module, sequence them with `Blocked by`, or add a
  prefactor ticket that introduces the pluggable slot/seam first. Do not dispatch both from the same frontier.
- Prefer additive registries/slots and new component files so each slice can merge green without rewriting shared
  composition. Merge the latest integration branch and re-run the full check before reporting done.
- Centralize cross-adapter fixtures/contract helpers when new Source Types or similar variants arrive; per-type tests
  should assert their own type/behaviour rather than freezing other types' transient states.

## Automated checks vs device proof

- Feature and child tickets use automated checks only: unit/contract tests, Python fixture tests, Vitest with fake
  dependencies, and the fast gate in `scripts/check.ps1`. Child tickets never run or claim the real Windows App proof.
- One final integration/device-proof ticket owns the real Windows Tauri/WebView2 proof using synthetic fixtures and
  model-free paths. It records unverified/live follow-ups honestly instead of fabricating them.
- Tests use synthetic fixtures, temporary Workspaces, fake/injected pickers, deterministic fake HTTP/IMAP transports,
  and in-memory credential stores. Never touch real mail, live accounts, network sockets, or real credentials in tests.

## Worktree environment

- Bootstrap once per worktree with `scripts/setup-worktree.ps1`.
- Cargo output defaults per worktree under the `.cargo/config.toml` base (`H:\work\email-target\cargo\<worktree-leaf>`).
  Keep that isolation; override `CARGO_TARGET_DIR` only when you intentionally need another target directory.
- `scripts/check.ps1 -Quiet` defaults its log to a unique per-worktree/run temp path. Pass `-LogPath` only when a
  specific file is needed; never assume a shared log path is yours while other worktrees may be running.
- Packaging or release-doc changes also require `scripts/verify-portable.ps1` before reporting done.

## Tool economy

- Do not dump full check logs or the `PIPELINE_RESULT` JSON line into context. Read the `-Quiet` summary or run
  `node scripts/summarize-check-log.mjs <log-path>` for a compact step/count summary. Use `-Skip*` switches only for
  targeted debugging; final handoff/merge runs use no skips.
