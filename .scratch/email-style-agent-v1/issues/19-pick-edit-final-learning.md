# 19: Pick / Edit / Final + weights + promotion

**What to build:** The learning actions after a Draft or Reply: Pick 1/2/3 logs the choice, raises the chosen Variation's weight and lowers others (Laplace-smoothed, never below ~10% share), and records a recipient-category preference when a category consistently picks one Variation. Edit applies the user's change, shows the new version, and logs a draft→final diff (length, removed/added phrases, greeting/sign-off changes) with the raw pair in the Private Zone and only redacted copies in `feedback/`. Criticized/rejected phrases feed `avoid_phrases.txt`. Final runs local redaction on the final text and promotes it into the index as `approved_draft` (40% cap). Every profile change is snapshotted and appended to `CHANGELOG.md`; the UI reports one line of what was learned.

**Blocked by:** 18.

**Decision refs:** Q7, Q10 · ADR 0003

**Status:** ready-for-agent

- [ ] Pick persists in `feedback/choices.jsonl`, shifts weights with the floor, and records category preference on consistent picks; tests cover update math and floor.
- [ ] The Edit diff is computed and displayed; raw edits live only in the Private Zone; `feedback/edits.jsonl` stores redacted pairs only (capture tests).
- [ ] Final redacts the final text and promotes it with `source=approved_draft`, respecting the retrieval cap.
- [ ] Criticized/rejected option phrases feed the avoid list; Voice Check behavior reflects it.
- [ ] A snapshot is taken before each change and `CHANGELOG.md` notes it; a one-line learning summary is shown.
