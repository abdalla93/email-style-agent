# 02: Product README, development guide, and screenshots

**What to build:** A readable product README at the repository root for someone who wants to use the App: what it does, a prominent Download for Windows link to the stable release zip, real screenshots with synthetic-demo captions, requirements, quick start, privacy model, manual-update notes, honest limitations, licensing/unaffiliated disclaimers, and deeper-doc links. Existing developer/status/build/check content moves into a dedicated development guide under `docs/`, and three clean proof screenshots are committed under `docs/images/`.

**Blocked by:** 01 — Licensing, notices, and release-ready portable zip

**Decision refs:** Q4, Q5, Q8, Q19, Q22' · ADR 0002, ADR 0003

**Status:** done

- [x] The root README leads with the product pitch and a prominent "Download for Windows" link to `https://github.com/abdalla93/email-style-agent/releases/latest/download/email-style-agent-portable-win-x64.zip`, explains what the App does, requirements (Windows 10/11 x64, WebView2, OpenCode CLI signed-in free profile or NVIDIA NIM key, classic Outlook for PST export), and quick-start steps from unzip to first-run wizard, Workspace, and first Draft.
- [x] The root README describes the two-zone privacy model using GLOSSARY terms (Private Zone, Safe Zone, Redaction, Redaction Audit, Checkpoint, Composer), manual updates by re-download preserving the Workspace and app settings with no auto-updater, and honest v1 limitations (unsigned exe/SmartScreen, Outlook classic PST Source only, free tier limited-time/rate-limited, no installer, LGPL notice, v1.1 deferrals).
- [x] The root README includes license, no-warranty, third-party notices, and "built on OpenCode (MIT), not affiliated with the OpenCode team" pointers, and contains no local machine paths or internal ticket/status logs.
- [x] The three screenshots from the device proof are committed under `docs/images/` and embedded in the root README with captions noting synthetic demo data: first-run Workspace wizard, Redaction review, and Answer Bank (no fixture-labelled, local-path-revealing, or 429-error shots).
- [x] The previous developer/status quick-start, worktree bootstrap, vendored Python/wheels, checks, portable build, layout, model-probe, and docs-map content lives in a development guide under `docs/`, is accurate for a fresh contributor, and is linked from the root README; internal pointers to the moved content are updated while PLAN, GLOSSARY, ADRs, and App/pipeline READMEs remain the deeper references.

## Comments

Closed 2026-12-15. Implemented on `t3/product-readme-dev-guide` (merged `58abaa9`). Rewrote root README as the product page with stable Download for Windows link, features, all three synthetic-demo screenshots under `docs/images/` (`first-run-workspace-wizard.png`, `redaction-review.png`, `answer-bank.png`), requirements, quick start, privacy model, manual-update notes, limitations, license/notices/unaffiliated disclaimers, and docs links; moved developer content to `docs/DEVELOPMENT.md` and updated pointers/AGENTS.md. Full gate verified `CHECK_OK`; screenshots match the device-proof source hashes.
