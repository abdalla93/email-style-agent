# 05: Thunderbird Source

**What to build:** Enable the **Thunderbird** Source Type: detect default local Thunderbird profiles (with browse to another profile/folder/mbox), list Sent-named mbox candidates with total and From-match counts, require explicit confirmation, import From-matching messages through the shared mbox converter into `.eml` + manifest, and support Import again. Never modify the Thunderbird profile or read encrypted password stores.

**Blocked by:** 02, 03, 04

**Decision refs:** Q27, Q28, Q29, Q34, Q35, Q36 Â· ADR 0004

**Status:** done

- [x] The catalog enables **Thunderbird** in order with instructions (close Thunderbird/use local profile or export mbox); adding a Source uses type `thunderbird` and `src_thunderbird_0001`-style ids.
- [x] The flow discovers default local Thunderbird profiles and lists Sent-named mbox candidates; users can browse to another profile/folder/mbox via the picker or editable path; missing/unreadable profiles show safe errors; only plain local mbox files are read (no password-store decryption).
- [x] Preview shows each candidate's total and From-match counts and blocks import until explicit confirmation; confirmed import writes only From-matching messages as `.eml` + manifest with `source_id`, preserving headers/attachments/Unicode using the shared mbox converter; skipped/dropped counts and reasons are reported; the profile is untouched.
- [x] Import again supports a fresh profile/mbox selection with preview, confirmation, and atomic replacement under the same `source_id`; failure leaves the prior import intact.
- [x] Tests: Python fixture profile-tree tests (Inbox/Unsent/Sent-named mboxes, missing profile, malformed mbox) and conversion fidelity; Rust workflow-seam contract tests cover catalog, profile discovery, preview/confirmation/import/re-import/failure with synthetic fixtures and temp profiles; Vitest covers tile/steps/discovery/picker/preview/confirm/result/error/import-again.
- [x] `scripts/check.ps1` passes on the ticket branch.

## Comments

Closed 2026-12-16. Merged `t3/thunderbird-source-adapter` (93577d2) into `feat/mail-source-expansion`; verified full check gate green (235 frontend tests, new `thunderbird_source_contract` Rust tests, Python adapter fixture tests). Enabled `thunderbird` Source Type/prefix, added stdlib `thunderbird_adapter.py` reusing `mbox_common.py`, injectable Rust `ThunderbirdProfileDiscovery` + Tauri discovery command, Thunderbird form/flow with profile selection and picker/path fallback, synthetic fixtures, and portable required-script entries.
