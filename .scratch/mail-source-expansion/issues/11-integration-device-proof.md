# 11: Integrated verification and model-free Windows device proof

**What to build:** Final integration verification of the whole spec on the merged branch: full check gate, portable build/zip verification, and one real model-free Windows App device proof using synthetic fixtures covering the new Source flows, Import again, and safe error/credential states, with evidence committed and manual live-account follow-ups recorded honestly.

**Blocked by:** 01, 02, 03, 04, 05, 06, 07, 08, 09, 10

**Decision refs:** Q29, Q30, Q34, Q36 Â· ADR 0003, ADR 0004, ADR 0005

**Status:** done

- [x] `scripts/check.ps1` and `scripts/verify-portable.ps1` pass on the merged integration branch; the portable build/zip includes the new scripts/tests/fixtures, the embedded Python pipeline suite passes from the extracted zip, no new wheels/notices are needed, and no Workspace/mail/credentials/model weights are shipped.
- [x] One real Windows Tauri App model-free device proof (existing WebView2 CDP proof harness) with synthetic fixtures demonstrates: catalog order/labels for all eight Source Types; native file/folder picker plus editable path fallback; classic and new Outlook PST flows; Gmail Takeout flow (including archive/split handling); Thunderbird profile flow; generic MBOX flow; EML folder/zip flow; preview counts and confirmation gating; result and error states; Import again atomic replacement under the same source_id; and IMAP/Graph UI states (presets/custom form, device-code panel, client ID validation, sign-in errors, Forget credentials, masked secrets, saved-credentials indicator) without live accounts or fabricated output.
- [x] Proof scripts and JSON evidence are committed under the repo's device-proof area; no real mail, real tokens, passwords, or local machine paths appear in evidence; no leftover App/server processes remain.
- [x] Manual follow-ups are recorded honestly in proof notes/spec closure: real new-Outlook `.pst` export import, live IMAP/Graph sign-in/fetch, Entra admin consent, Gmail OAuth, `.olm`, and `/refresh`.
- [x] Final full check remains green after any integration or proof fixes.

## Comments

Closed 2026-12-16. Merged `ticket/11-integration-device-proof` (926555a app fix, 533c164 proof/docs) into `feat/mail-source-expansion` at a0bc0ce; verified full check gate green (282 pipeline tests, Rust fmt/clippy/tests, frontend tests/build, lints/contracts) and portable package verification (`verify-portable.ps1`) green with 282 embedded pipeline tests. Model-free real Windows WebView2 device proof recorded in `docs/device-proof-mail-expansion.md` with scripts/evidence under `docs/device-proof/mail_*.js`, `out-mail-*.json`; proof-discovered IMAP password DOM serialization fixed via `MaskedSecretInput` with tests. Live accounts/real Outlook PST exports/device-code panel/remaining native dialogs are recorded manual follow-ups.
