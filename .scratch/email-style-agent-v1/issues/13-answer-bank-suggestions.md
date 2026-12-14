# 13: Answer Bank + history + suggestion engine

**What to build:** Extract candidate answers/commitments (durations, policies, availability, payment terms, prices, reasons, standard commitments) from redacted emails into the Answer Bank with outgoing counts, provenance, recipient categories/aliases, and sensitivity classes: LOW values in the Safe Zone, MASKED only as placeholders with real values in the private Facts keyed by (entry id, recipient_alias), NEVER STORE excluded (IBAN/card/ID/password). Provide history summaries per alias and a suggestion query returning up to 5 plausible entries with provenance and rules (same-alias required for MASKED, cross-recipient LOW labelled "from other recipients", >12 months "may be outdated", most recent first with change noted). The UI has an Answer Bank table with counts/provenance and a sensitivity-class editor, plus the Checkpoint 2 summary.

**Blocked by:** 12.

**Decision refs:** Q5, Q6, Q10 · ADR 0003

**Status:** ready-for-agent

- [ ] Extraction writes Answer Entries with all fields and assigns classes by policy; MASKED real values go only to private Facts; NEVER STORE values are never persisted.
- [ ] `history.py` returns a redacted summary of the last ~5 exchanges for an alias (date, topic, answer pattern).
- [ ] `suggest.py` returns up to 5 entries with provenance and enforces the MASKED/same-alias, LOW cross-recipient, outdated, and newest-first rules; tests cover each rule and reject cross-alias leakage.
- [ ] The class editor lets the user move topics between LOW and MASKED and persists the change with the required fact migration/removal.
- [ ] The Checkpoint 2 summary UI shows topic, count, and sensitivity class; pipeline tests cover extraction counts and classification on synthetic Safe Zone fixtures.
