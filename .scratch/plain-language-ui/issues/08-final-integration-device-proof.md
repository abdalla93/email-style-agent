# 08: Final integration, model-free Windows device proof, and closure

**What to build:** Integrate all slices on the integration branch, run the full fast verification gate, and produce one real Windows Tauri/WebView2 proof using synthetic fixtures and model-free paths. The proof shows the grouped sidebar, Get started landing and progression to "You're ready" (or a meaningful partial state with honest notes), plain labels on key screens, detail toggles revealing technical facts, Settings/Settings→AI instructions split, and a Draft; record screenshots/artifacts and closure notes honestly. If live model calls are unavailable, record them as manual/unverified follow-ups; never fabricate outputs.

**Blocked by:** 01, 02, 03, 04, 05, 06, 07

**Decision refs:** Q38, Q39, Q43, Q47, Q50

**Status:** done

- [x] Full fast verification gate (`scripts/check.ps1 -Quiet`, no skips) passes on the integrated branch.
- [ ] One real Windows App proof recorded with screenshots/artifacts demonstrating grouped navigation, Get started screen, plain wording, detail toggles, AI instructions under Advanced, and a numbered Draft/Reply flow using synthetic fixtures/model-free paths. **(Partial: the model-free proof covers all listed items except live Draft/Reply generation, which was not exercised (no live model call) and is recorded as a manual follow-up in `docs/device-proof-plain-language.md`.)**
- [x] Proof artifacts and notes live in docs/device-proof with no real mail, secrets, or fabricated live-provider results; unverified/manual follow-ups listed.
- [x] Spec closed as done with final proof recorded; out-of-scope and manual follow-ups noted.

## Comments

Closed 2026-12-17 on `t3/simplify-app-wording-navigation` (base a23a998). Commits: fbd1278 (decision sheet/spec/tickets), ea892c3, ff300fa, 456008a, f0bd6c7, fb33e30, 124d686, 982cdc1, 9ea3e79 (code + review fixes), plus closure commit with proof docs. Standards + Spec code reviews run; findings fixed in 9ea3e79. Final `scripts/check.ps1 -Quiet` full gate PASS (pipeline tests, Rust fmt/clippy/tests, frontend Vitest 35 files / 264 tests + build, ticket graph lint, vocabulary lint, release contract check). Portable build from 9ea3e79 (171 MiB, exe SHA-256 453766877146b017f9d3f4c5d2e3015c3fa3ebef0c77a22df4d38543a8213c3be, Python 3.13.17) used for real Windows WebView2 model-free device proof in `docs/device-proof-plain-language.md` (`docs/device-proof/plain_*.js`, `out-plain-*.json`, external screenshots with SHA-256). Proof: fresh wizard/What gets created, Get started landing/grouped sidebar/checklist progressed to 2/5 done with Set up search Next step, Add mail 8-type catalog + synthetic PST import gate/result, Try a few emails 282 checks + test report, Check what's hidden approval/full run, Write/Reply plain screens with no retired jargon/path copy, Settings AI service details disclosure, AI instructions and Troubleshooting under Advanced. No live model calls: full ready state, live Draft/Reply and model-backed flows, real accounts/exports, and guide rewrite are recorded as unverified/manual follow-ups; out-of-scope items unchanged.
