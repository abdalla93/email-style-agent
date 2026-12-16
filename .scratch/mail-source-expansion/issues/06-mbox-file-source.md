# 06: Generic MBOX file Source

**What to build:** Enable the **MBOX file** Source Type: select one or multiple `.mbox` files or a folder (including split parts) with the picker or editable path, preview Sent-named mbox candidates with total and From-match counts, require confirmation, import only From-matching messages via the shared mbox converter into `.eml` + manifest, and support Import again.

**Blocked by:** 02, 03, 04

**Decision refs:** Q28, Q29, Q34, Q35, Q36 Â· ADR 0004

**Status:** done

- [x] The catalog enables **MBOX file** in order with instructions covering generic `.mbox` exports (Apple Mail, Thunderbird export, other tools); adding a Source uses type `mbox_file` and `src_mbox_0001`-style ids.
- [x] Input accepts a single or multiple `.mbox` files or a folder via picker/path; missing/empty/invalid inputs show safe errors; originals are untouched.
- [x] Preview lists Sent-named mbox candidates with total and From-match counts; import is blocked until explicit confirmation; confirmed import writes only From-matching messages as `.eml` + manifest rows with `source_id`, preserving attachments/Unicode via the shared mbox converter, and reports skipped/dropped reasons.
- [x] Import again works with fresh mbox selection, preview/confirmation, atomic replacement under the same `source_id`, and prior-import preservation on failure.
- [x] Tests: Python fixture tests (single/split mboxes, `From ` escaping, attachments, malformed messages, no matches); Rust workflow-seam contract tests cover catalog, preview/confirmation/import/re-import/failure; Vitest covers tile/picker/fallback/preview/confirm/result/error/import-again.
- [x] `scripts/check.ps1` passes on the ticket branch.

## Comments

Closed 2026-12-16. Merged `t3/generic-mbox-file-source` (1903f44) into `feat/mail-source-expansion` at 2b2d147; verified full check gate green (226 frontend tests, new `mbox_file_contract` Rust tests, Python fixture tests). Enabled `mbox_file` Source Type/prefix, added stdlib `mbox_file_adapter.py` using shared `mbox_common.py` (shared Sent-name/scan/id/manifest helpers extracted), Rust adapter/errors, MBOX form/flow, synthetic fixtures, and portable required-script entries.
