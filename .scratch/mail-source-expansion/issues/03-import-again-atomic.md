# 03: Import again with atomic replacement for PST Sources

**What to build:** Every imported/registered classic or new Outlook Source gains an **Import again** action: choose a fresh `.pst` (picker or editable path), preview Sent-folder candidates and confirm again, then atomically replace that Source's `.eml` set and manifest under the same `source_id`, updating counts and last-imported time. A failed re-import leaves the previous `.eml` set, manifest, counts, and timestamp untouched. Establish the generic re-import workflow, staging-and-swap contract, and reusable UI action that every later Source Type supports.

**Blocked by:** 02

**Decision refs:** Q29, Q34, Q36 Â· ADR 0004

**Status:** done

- [x] Each imported/registered PST Source shows **Import again** in the Sources list; it opens the Source flow prefilled for that Source Type/label and never creates a duplicate Source or new id.
- [x] Re-import requires a fresh `.pst` choice plus the same preview, counts, explicit confirmation checkbox, and result summary as first import; no files are replaced before confirmation.
- [x] On success the same source_id and Source record are retained; label, type, counts, folders, paths, and last-imported time update; the Source's `.eml` files and manifest are replaced via a staging directory in the Private Zone swapped into place atomically, leaving no stale/partial `.eml` files; original exports stay untouched.
- [x] On conversion error, missing/invalid new export, or storage failure after confirmation, the previous `.eml` set, manifest, counts, and timestamp remain intact, staging is cleaned up, and a safe error is shown; a later retry succeeds.
- [x] The re-import workflow and UI action are generic for all Source Types (adapters describe their re-import inputs; type-specific step components plug in) so Tickets 04â€“09 only wire their adapter/preview/import behavior.
- [x] Tests: Rust workflow-seam contract tests cover successful re-import (changed counts and mail set), same source id, byte-for-byte prior preservation on failure, staging cleanup and retry; Vitest tests cover the Import again action, fresh preview/confirm, result update, and error/retry states; existing tests remain green.
- [x] `scripts/check.ps1` passes on the ticket branch.

## Comments

Closed 2026-12-16. Merged `ticket/03-import-again-atomic` (3e9c265) into `feat/mail-source-expansion` at 5b79b1e; verified full check gate green (191 frontend tests, 198 pipeline tests, new import_again_contract Rust tests). Added generic reimport workflow + Tauri command, Private Zone staging/backup swap, --output-dir adapter contract, Sources-list Import again action, and reusable ReimportStep/buildOptions slots.
