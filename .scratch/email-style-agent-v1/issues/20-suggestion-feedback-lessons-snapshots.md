# 20: Suggestion feedback + Lessons + snapshots

**What to build:** Complete the basic learning loop: accepting a Suggestion raises that value's count/recency in the Answer Bank; a custom answer is redacted and added as a new value (LOW in Safe Zone, MASKED with real values only in private Facts); three or more rejections of a topic lower its rank; a newer value replacing an older one records the change date. Edit pairs derive Lessons into `lessons.md`: a lasting rule is generalized only when the user says always/never/from now on, or the same pattern appears 2+ times; otherwise it is logged only, with a "Should I remember this as a general preference?" prompt when unsure. Newer rules win and are noted in `CHANGELOG.md`. A Lessons view shows the current rules and provenance. All changes snapshot first; regression gating is deferred to v1.1.

**Blocked by:** 19.

**Decision refs:** Q3, Q7, Q10 · ADR 0003

**Status:** ready-for-agent

- [ ] Accept/custom/reject/change flows update the Answer Bank per the rules; tests cover count/recency, rank drop after 3 rejections, value-change dates, and sensitivity classification.
- [ ] Lesson derivation applies the generalization rules; ambiguous cases ask the confirmation question; log-only edits do not alter `lessons.md`.
- [ ] Newer conflicting Lessons win and the change is recorded in `CHANGELOG.md`; the Lessons view shows provenance and active rules.
- [ ] Every change is preceded by a snapshot; raw values stay private and Safe Zone lessons contain only redacted/pattern content.
- [ ] A one-line learning summary appears after each learning step.
