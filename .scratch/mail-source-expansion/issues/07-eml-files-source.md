# 07: EML files folder/zip Source

**What to build:** Enable the **EML files** Source Type: choose a folder (recursively) or `.zip` archive of `.eml` files with the picker or editable path, preview total `.eml` and From-match counts, require explicit confirmation, import From-matching `.eml` messages into the Private Zone `.eml` set + manifest preserving attachments/headers/Unicode, report dropped/skipped reasons, and support Import again.

**Blocked by:** 02, 03

**Decision refs:** Q28, Q29, Q34, Q35, Q36 Â· ADR 0004

**Status:** done

- [x] The catalog enables **EML files** in order with instructions (Windows Mail/People export or any `.eml` folder/zip); adding a Source uses type `eml_files` and `src_eml_0001`-style ids.
- [x] Input accepts a folder (recursively scanning `.eml` files) or `.zip` via picker/path; missing/empty/corrupt inputs show safe errors; non-`.eml` entries are ignored or reported safely; originals are untouched.
- [x] Preview shows total `.eml` files and From-match counts; import is disabled until explicit confirmation; confirmed import writes only From-matching messages as `.eml` + manifest with `source_id`, preserving headers/attachments/Unicode; unreadable/bodyless messages are dropped with reasons; skipped/dropped summaries shown.
- [x] Import again supports fresh folder/zip selection, preview/confirmation, atomic replacement under the same `source_id`, and failure preservation of the previous import.
- [x] Tests: Python fixture tests (nested EML folder, zip, attachments, non-EML entries, malformed/bodyless EML, no From matches); Rust workflow-seam contract tests cover catalog, preview/confirmation/import/re-import/failure; Vitest covers tile/picker/fallback/preview/confirm/result/error/import-again.
- [x] `scripts/check.ps1` passes on the ticket branch.

## Comments

Closed 2026-12-16. Merged `t3/eml-files-source` (b3dc3e7) into `feat/mail-source-expansion`; verified full check gate green plus targeted 7 Vitest and 4 Rust `eml_files_contract` tests. Added stdlib `eml_adapter.py`, `eml_files` catalog entry/prefix, file-based preview support, EML folder/zip form + Import again slots, synthetic fixtures, and bundle checks for the new script.
