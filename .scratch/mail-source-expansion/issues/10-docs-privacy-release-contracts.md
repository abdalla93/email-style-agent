# 10: Documentation, privacy wording, and release-contract updates

**What to build:** Update product and developer documentation for the eight Source Types, native picker, Import again, optional read-only Network Sources, credential handling/Forget credentials, and the revised privacy statement; extend the offline release/docs contract check; keep deferred items and manual follow-ups honestly stated.

**Blocked by:** 02, 03, 04, 05, 06, 07, 08, 09

**Decision refs:** Q25, Q29, Q32, Q35, Q37 Â· ADR 0005

**Status:** done

- [x] Root product README and portable user guide list and explain all eight Source Types with export/setup steps, the native picker and editable path fallback, Import again with atomic replacement, optional read-only Network Sources, credential storage in Windows Credential Manager, Forget credentials, and the revised privacy wording ("local exports stay offline; Network Sources connect read-only only when you add one").
- [x] Limitations and deferred items are accurate and prominent: Gmail OAuth, Outlook for Mac `.olm`, `/refresh` reconciliation/KPIs/unlearn, no auto-sync, users supply their own Entra client ID, Graph work tenants may need admin consent, real new-Outlook `.pst` and live account sign-in/fetch are manual validation follow-ups.
- [x] PLAN.md reflects the expanded scope (eight Source Types, network Sources and credential posture, deferred items), and app/pipeline READMEs document the generalized Source workflow, network transport seam, new fixtures/tests, stdlib-only adapters, and no new wheels/notices.
- [x] The offline release/docs contract check validates the updated README/privacy wording, required Source Type coverage/links, portable guide accuracy, and no local machine paths or tracked binaries; ticket/vocabulary/release-contract lints remain green.
- [x] `scripts/check.ps1` passes on the ticket branch.

## Comments

Closed 2026-12-16. Merged `ticket/10-docs-privacy-release-contracts` (64ec67f) into `feat/mail-source-expansion`; verified full check gate green (280 pipeline tests, 250 frontend tests / 32 files, 26 unit + 185 contract Rust tests, release contract 43 checks). Updated README, portable user guide, PLAN, app/pipeline READMEs, DEVELOPMENT pointers, and `check-release-contract.mjs` for all eight Source Types, picker, Import again, optional read-only Network Sources, credential handling, revised privacy wording, and honest deferred/manual follow-ups.
