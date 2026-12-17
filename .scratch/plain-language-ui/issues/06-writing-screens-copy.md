# 06: Writing screens copy — Write an email, Reply to an email, suggestion picker, restore dialog

**What to build:** Rewrite the writing surfaces for a non-technical reader: Write an email (Draft screen and saved drafts list), Reply to an email (reply intake, redacted preview, draft panel/view, question suggestions), the suggestion picker, and the restore dialog. Use approved UI labels and plain descriptions ("Email details", "Style match", "Facts check", "Hidden detail", "Show real details", "Suggested answer", Relationship wording, "Draft", "Final text", "Show real details"), remove "Stage N"/zone headline jargon and persistence-path copy from main views, and hide technical details where present. Keep the three options, checks, fix/recheck loop, suggestion flow, restore/clipboard/privacy invariants, reply coverage, feedback/learning hooks, and all error states unchanged; Arabic/RTL content rendering stays intact. Update all related Vitest tests.

**Blocked by:** 01 — App shell, grouped navigation, Get started home, and detail-disclosure pattern

**Decision refs:** Q42, Q44, Q47, Q48

**Status:** ready-for-agent

- [ ] Write an email screen uses plain title/lede/form copy and approved UI labels (Email details, Saved drafts, Style match, Facts check, Hidden detail, Suggested answers, Show real details); persistence/file-path copy is removed from the main view; generate/fix/check/saved-draft/error behavior unchanged.
- [ ] Reply to an email screen plus reply components use plain wording for incoming email, privacy preview, suggested answers, question coverage, checks, restore, and errors; intake/generation/suggestions/coverage/error behavior unchanged.
- [ ] Suggestion picker and restore dialog use approved UI labels and plain descriptions; privacy/secret/clipboard/no-leak invariants, provenance, and actions unchanged.
- [ ] Remove "Stage N"/zone headline jargon and retired labels from these screens; Arabic/RTL content rendering preserved.
- [ ] Vitest suites updated/added for these screens and shared dialogs; fast gate passes.
