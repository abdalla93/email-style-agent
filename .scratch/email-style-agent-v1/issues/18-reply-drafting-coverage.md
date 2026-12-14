# 18: Reply drafting: 3 Options answering every question

**What to build:** From a redacted incoming email, the app produces exactly 3 reply Options in the incoming language (unless the user overrides), reusing the Draft pipeline, per-question Suggestion flow, Voice Check, and Fact Check, and adding verification that every question/request in the incoming email is answered. Options are saved as a Draft with `feedback/pending.json` mode=reply containing only the incoming summary (type, tone, sender category) and accepted Suggestions; Restore works on the reply Draft.

**Blocked by:** 17, 15, 16.

**Decision refs:** Q5, Q6, Q7, Q10 · ADR 0003

**Status:** ready-for-agent

- [ ] 3 Options generate in the incoming language by default; a language override is honored and profiles never mix.
- [ ] Each question/request that needs a user fact gets the Suggestion flow; unanswered questions are detected and the Option is fixed/rechecked up to 2 times before display.
- [ ] `feedback/pending.json` for reply mode stores only the incoming summary and accepted Suggestions, not the redacted or raw incoming text.
- [ ] Restore works on reply Drafts with the same no-Composer/no-leak invariants.
- [ ] Tests cover missed-question detection, language override, placeholder listing, and prompt capture with no Private Zone values.
