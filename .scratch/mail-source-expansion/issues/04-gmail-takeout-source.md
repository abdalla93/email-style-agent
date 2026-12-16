# 04: Gmail / Google Workspace Takeout Source

**What to build:** Enable the **Gmail / Google Workspace** Source Type: accept a Google Takeout mail export as an extracted `.mbox` or `.zip`/`.tgz` archive (including multiple split parts or a folder), extract archives into a temporary directory outside the Workspace (cleaned up afterward), preview Sent candidates using CSV-aware `X-Gmail-Labels` Sent label plus configured-address From matches with safe fallback, deduplicate split/label mboxes by `Message-ID`, confirm explicitly, convert to `.eml` + manifest under the Source id, and support Import again under the same rules. Establish the shared Python standard-library mbox reader/converter reused by later Thunderbird and MBOX tickets.

**Blocked by:** 03

**Decision refs:** Q25, Q28, Q29, Q34, Q35, Q36, Q37 Â· ADR 0004

**Status:** done

- [x] The catalog enables **Gmail / Google Workspace** in order with Takeout instructions (Takeout â†’ Mail, Sent label / all mail, export/download/unzip or choose archive); adding a Source uses type `gmail_takeout` and `src_gmail_0001`-style ids.
- [x] Input accepts an extracted `.mbox`, a `.zip`, or a `.tgz` Takeout archive through the picker/path and supports multiple files or a folder for split/label exports; archives extract to a temporary directory outside the Workspace and are cleaned up on success and failure; originals are never modified; missing/empty/corrupt archives produce safe errors.
- [x] Sent candidates: `X-Gmail-Labels` is parsed as a CSV-aware list (quoted commas and Unicode labels handled); a message qualifies only when its From address matches a configured sending address and its labels include `Sent`; only when the labels header is absent does a Sent-named export/From match fallback apply; messages repeated across split parts/label mboxes are deduplicated by `Message-ID` with a stable fallback key for missing ids.
- [x] Preview lists candidate file/source entries with total, Sent-label, and From-match counts; zero usable candidates or setup problems show clear safe errors; nothing is written until explicit confirmation.
- [x] Confirmed import writes `.eml` files plus manifest rows carrying `source_id`, `eml_file`, folder/entry, status, and reason; preserves headers, attachments, Unicode/Arabic content, and HTML/plain bodies; reports imported/skipped/dropped with reason breakdowns; malformed messages are skipped/dropped with reasons instead of failing the run.
- [x] Import again accepts a fresh export/archive/parts, re-runs preview and confirmation, and atomically replaces the same Source's `.eml` set and manifest while preserving the previous import on failure.
- [x] The mbox parsing/conversion logic lives in a reusable standard-library Python module used by this adapter (and later Thunderbird/MBOX tickets); no new wheels or third-party notices.
- [x] Tests: Python fixture tests cover CSV-quoted labels, Sent + From matching, fallback without header, split archives/parts, Message-ID dedupe, mbox `From ` escaping, attachments, Unicode, malformed messages, and archive errors; Rust workflow-seam contract tests cover catalog, add, preview counts, confirmation gating, import artifacts/manifest, re-import atomic replace/failure preservation, and safe errors on synthetic fixtures; Vitest covers the tile/steps/picker/preview/confirm/result/error/import-again flow.
- [x] `scripts/check.ps1` passes on the ticket branch.

## Comments

Closed 2026-12-16. Merged `t3/gmail-takeout-source` (08d444e) into `feat/mail-source-expansion` at 57dcbe4 after resolving the EML merge base; verified full check gate green (225 pipeline tests, 207 frontend tests, new `gmail_takeout_contract` Rust tests). Added `gmail_takeout` Source Type, stdlib `mbox_common.py` + `gmail_takeout_adapter.py` (CSV-aware labels, Sent+From rule, fallback, Message-ID dedupe, safe zip/tgz extraction outside Workspace, staging output), multi-file picker support, Gmail form/flow/UI tests, and portable required-script entries.
