# 16: Restore dialog + clipboard

**What to build:** A Restore dialog reachable from any Draft: for each unresolved Placeholder it lists real values previously used for the same Recipient Alias (from Facts/mappings), lets the user choose, restores locally, previews the real text in an app-only screen, copies it to the clipboard, and saves it under the Private Zone's restored area. Restore never calls the Composer.

**Blocked by:** 14.

**Decision refs:** Q5, Q6, Q7 · ADR 0003

**Status:** ready-for-agent

- [ ] Restore lists per-placeholder candidates scoped to the same Recipient Alias with provenance; no cross-alias values appear.
- [ ] Choosing values updates a local preview only; clipboard copy succeeds and restored text is saved in the Private Zone.
- [ ] Workflow tests assert no Composer invocation and no prompt/Safe Zone write happens during preview, copy, or save.
- [ ] Empty-candidate placeholders are clearly marked as manual-fill; the user can still copy with placeholders intact.
- [ ] Real values are never displayed in the main Draft view or written to `feedback/`.
