# 11: Recipient categories + people notes

**What to build:** Infer Recipient Categories (manager, colleague, client, vendor, friend, official, …) from counts, tone, and domain type — never names — and let the user confirm or rename them. Write `recipients.md` describing how style shifts per category, tag emails in the index, and produce per-Recipient-Alias style notes through `people.py` (which resolves names locally and returns only notes) in the app.

**Blocked by:** 10.

**Decision refs:** Q10 · ADR 0003

**Status:** ready-for-agent

- [ ] Categories are inferred with a confidence/evidence summary and a confirm/rename UI; renames update `recipients.md` and index tags.
- [ ] `people.py` returns only per-Recipient-Alias notes (language, register, usual greeting/sign-off pattern); no names or addresses leak to Safe Zone outputs.
- [ ] The UI lists recipient aliases with notes and category, and the user can adjust category assignment.
- [ ] Tests use synthetic addresses/aliases and assert category inference never reads display names and that outputs contain aliases only.
- [ ] Emails without enough history are marked unknown/thin rather than guessed.
