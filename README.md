# Email Style Agent

A local-first Windows desktop app that learns your email voice from your sent mail, drafts and replies in that voice,
suggests answers and values from your history, and learns from your picks and edits. Mail is processed on your machine;
only redacted Safe Zone text ever reaches the model.

Status: **v1 implemented** on `feat/v1` (tickets 01–21). Portable build + device proof: [docs/device-proof-v1.md](docs/device-proof-v1.md).

## Quick start

- **Portable build:** launch `H:\work\email-portable\v1\Start Email Style Agent.cmd` (built from the current source).
  Rebuild with `powershell -NoProfile -ExecutionPolicy Bypass -File app\scripts\build-portable.ps1 -Destination H:\work\email-portable\v1`.
- **Dev app:** `cd app; npm install; npm run tauri dev` (see [app/README.md](app/README.md) for prerequisites).
- **Checks:** `powershell -NoProfile -ExecutionPolicy Bypass -File scripts\check.ps1` runs pipeline tests, Rust
  fmt/clippy/tests, frontend tests/build, and the ticket + vocabulary lints. Fresh worktree: run `scripts\setup-worktree.ps1`.
- **Free-model probe:** `powershell -NoProfile -ExecutionPolicy Bypass -File scripts\model-probe.ps1` (one-line
  ok/blocked result; the OpenCode free tier is limited-time and rate-limited).

## Docs map

| Doc | What it covers |
|---|---|
| [PLAN.md](PLAN.md) | Scope, locked decisions, milestones, open items |
| [GLOSSARY.md](GLOSSARY.md) | Canonical domain vocabulary and avoided synonyms |
| [docs/design-review-2026-12-14.md](docs/design-review-2026-12-14.md) | Q1–Q24 decision sheet |
| [docs/adr/](docs/adr/) | Hard-to-reverse architecture decisions |
| [docs/ORIGINAL_SPEC.md](docs/ORIGINAL_SPEC.md) | Original functional spec (verbatim) |
| [docs/device-proof-v1.md](docs/device-proof-v1.md) | Final v1 device proof results and known limitations |
| [.scratch/email-style-agent-v1/spec.md](.scratch/email-style-agent-v1/spec.md) | v1 spec record + ticket links |
| [app/README.md](app/README.md) | App architecture, commands, and module notes |
| [pipeline/README.md](pipeline/README.md) | Python pipeline scripts, vendoring, and tests |
| [AGENTS.md](AGENTS.md) | Agent entry point (pointers) |
| [docs/agents/ticket-runner-brief.md](docs/agents/ticket-runner-brief.md) | Ticket workflow, bootstrap, verification, reporting rules |

## Known manual steps after v1

- Export a real classic-Outlook Sent-Items `.pst` and run import → pilot → review.
- Add a real `nvapi-` key in Settings and test the NVIDIA NIM fallback live.
- Retry model-backed Analyze/Draft/Reply when the free-tier quota clears.

v1.1 items (Stage 5 evaluation/regression, refresh, unlearn, KPI dashboard, export, installer/signing, more mail
adapters, OpenCode install button) are listed in [PLAN.md](PLAN.md).
