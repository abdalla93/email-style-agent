# 11: Recipient categories + people notes

**What to build:** Infer Recipient Categories (manager, colleague, client, vendor, friend, official, â€¦) from counts, tone, and domain type â€” never names â€” and let the user confirm or rename them. Write `recipients.md` describing how style shifts per category, tag emails in the index, and produce per-Recipient-Alias style notes through `people.py` (which resolves names locally and returns only notes) in the app.

**Blocked by:** 10.

**Decision refs:** Q10 Â· ADR 0003

**Status:** done

- [x] Categories are inferred with a confidence/evidence summary and a confirm/rename UI; renames update `recipients.md` and index tags.
- [x] `people.py` returns only per-Recipient-Alias notes (language, register, usual greeting/sign-off pattern); no names or addresses leak to Safe Zone outputs.
- [x] The UI lists recipient aliases with notes and category, and the user can adjust category assignment.
- [x] Tests use synthetic addresses/aliases and assert category inference never reads display names and that outputs contain aliases only.
- [x] Emails without enough history are marked unknown/thin rather than guessed.

