# 10: Stats dashboard + Style Profiles (en/ar)

**What to build:** An Analyze action that computes deterministic stats aggregates (length percentiles, greeting/sign-off frequencies, question rate, punctuation/emoji, paragraphs, recency weighting, and Arabic script habits: digit system, punctuation, honorifics, tashkeel/tatweel, Arabizi, code-switching) and writes only aggregates to the Safe Zone; flags languages as thin (<150 emails) or too thin (<40); builds a stratified sample (~150/language, or ~40 "quick" marked provisional) and has the Composer write separate `style_en.md` and `style_ar.md` with short redacted examples. The UI shows the dashboard and per-language profiles; languages are never mixed.

**Blocked by:** 09, 05.

**Decision refs:** Q1, Q8, Q13 · ADR 0001

**Status:** ready-for-agent

- [ ] The stats script computes the listed aggregates, marks small-sample noise, and writes only aggregates to the Safe Zone; pipeline tests cover known fixtures including Arabic habits.
- [ ] Thin-data thresholds change the UI/result state (thin message at <150; no full profile at <40, with defaults and feedback path).
- [ ] Stratified sampling is reproducible by seed and respects language separation; the sample sent to the Composer is redacted Safe Zone text only.
- [ ] Style Profiles include tone/formality/directness/greetings/sign-offs/openers/closers/politeness/hedging/phrases used and avoided with 1–2 short redacted examples; Arabic register includes a confidence label and never claims dialect certainty.
- [ ] Workflow tests use the fake Composer; prompts contain no other-language files and no Private Zone values.
