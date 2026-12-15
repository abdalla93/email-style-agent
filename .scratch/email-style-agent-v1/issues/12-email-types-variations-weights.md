# 12: Email types Ã— variations + weights + avoid/signatures

**What to build:** Cluster emails into types and, per type Ã— language, write a type file with when it is used, count/share, top-3 Variations (name, one-line description, share, skeleton, p10â€“p90 length range, 2â€“3 example ids), and a "thin" flag at <8 emails; initialize `weights.json` from observed shares; tag index emails with type, recipient category, and tone; seed `avoid_phrases.txt` with generic AI-sounding openers/closers minus ones the user demonstrably uses; create signature templates from real signatures. The UI shows types Ã— language Ã— count Ã— variations.

**Blocked by:** 11.

**Decision refs:** Q10 Â· ADR 0003

**Status:** done

- [x] Types and variations are produced per language without mixing profiles; each type file contains all listed fields and flags <8-email types.
- [x] `weights.json` initializes from observed shares and is valid for later learning updates.
- [x] Index rows are tagged with type, recipient category, and tone; tags survive rebuilds.
- [x] `avoid_phrases.txt` starts from the seeded list with user-used phrases removed; signature templates are extracted verbatim, never generated.
- [x] The UI displays the types Ã— language Ã— count Ã— variations table; pipeline tests cover clustering, tagging, and thin flags on fixtures.

