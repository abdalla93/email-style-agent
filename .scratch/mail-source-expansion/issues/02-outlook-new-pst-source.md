# 02: Outlook (new for Windows) PST Source via generalized Source workflow

**What to build:** Add the **Outlook (new for Windows)** Source Type (`outlook_new_pst`) with its own export instructions (Settings â†’ Files â†’ Export â†’ Get started; mail-only `.pst`) while reusing the verified PST preview/confirmation/conversion path. Generalize the PST-specific Source workflow into a Source-Type-driven workflow (catalog descriptors, per-type adapters/step slots, prefix selection, shared preview/import dispatch and Source views) that later tickets extend additively. Classic Outlook behavior stays unchanged; remaining Source Types stay listed as coming later until their tickets land.

**Blocked by:** 01

**Decision refs:** Q27, Q29, Q35, Q36 Â· ADR 0004

**Status:** done

- [x] The Add source catalog shows **Outlook (classic desktop)** and **Outlook (new for Windows)** enabled, in that order, with accurate descriptions; the new tile explains new Outlook's mail-only `.pst` export via Settings â†’ Files â†’ Export â†’ Get started and notes calendar/contacts are not in that export.
- [x] Adding an Outlook (new for Windows) Source records type `outlook_new_pst` and a stable `src_outlook_new_0001`-style id; classic keeps `src_outlook_0001`; `sources.json` stays schema version 1 with friendly per-type labels in Views.
- [x] The new Outlook flow uses the native file picker plus editable path fallback, previews Sent-folder candidates with total + From-match counts, requires explicit confirmation, converts only From-matching mail to `.eml` files under the Source directory with a manifest carrying `source_id`, and leaves the original `.pst` untouched.
- [x] Preview/import errors reuse the safe PST error presentations (missing/invalid/empty PST, setup problems, no folders/no match, timeout, malformed output) with no raw mail or paths in logs.
- [x] The Source workflow seam is Source-Type-driven for all later adapters: catalog/provider options, add-source validation, adapter dispatch, preview/import workflow and frontend Source-Type step slots/components are pluggable without editing shared screen composition or duplicating registry/confirmation/manifest logic; Tauri commands remain thin wrappers.
- [x] Tests: existing Python PST adapter tests stay green; Rust workflow-seam contract tests cover catalog order/availability, both Outlook types' add/preview/confirmation/import/error and source-id prefixes; Vitest tests cover the new tile, instructions, picker/path, preview, confirm, result, error, and updated catalog expectations.
- [x] `scripts/check.ps1` passes on the ticket branch.

## Comments

Closed 2026-12-16. Merged `ticket/02-outlook-new-pst-source` (b3db268) into `feat/mail-source-expansion` at 6794bf8; verified full check gate green (186 frontend tests, new Rust outlook_new_pst_contract covering real embedded Python + synthetic PST fixture). Generalized Source Type catalog/workflow/registry and pluggable frontend form slots; added Outlook (new for Windows) tile and instructions.
