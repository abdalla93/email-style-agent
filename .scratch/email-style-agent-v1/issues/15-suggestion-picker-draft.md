# 15: Suggestions picker + history line in Draft

**What to build:** Before generation, the Draft flow offers Suggestions for facts the request leaves undetermined: up to 5 from the Answer Bank/history with provenance, LOW values with counts, MASKED values as placeholders only and only for the same Recipient Alias, cross-recipient LOW labeled "from other recipients", outdated values flagged, presented in at most 3 question groups per call with multi-select where sensible and always a custom answer, plus a "Previous with this recipient" line. Accepted or custom answers are stored in `feedback/pending.json`, used in all 3 Options, and recognized by Fact Check. Custom values are redacted and classified (LOW safe, MASKED real value only in private Facts).

**Blocked by:** 14.

**Decision refs:** Q5, Q6, Q10 · ADR 0003

**Status:** ready-for-agent

- [ ] Suggestions appear only for undetermined facts; values already in the request suppress suggestions for that fact.
- [ ] The picker enforces ≤5 suggestions, ≤3 question groups, multi-select where sensible, and a custom answer always available.
- [ ] MASKED suggestions never reveal real values and never cross Recipient Aliases; cross-recipient LOW suggestions are labeled; outdated values are marked; newer-vs-older changes are noted.
- [ ] Accepted/custom values persist in `feedback/pending.json` and appear in all Options; Fact Check accepts them as sources.
- [ ] Custom answers go through local redaction before storage; private real values for MASKED stay in the Private Zone.
