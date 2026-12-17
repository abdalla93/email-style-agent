# 07: Vocabulary lint updated to the new UI-label conventions

**What to build:** Update the narrow mechanical vocabulary lint so it enforces the new UI-label conventions instead of the retired Checkpoint/Lesson copy rules. It should catch the known mechanical drift: retired main-screen stage/zone headline wording and old review-step/learned-preference labels in user-facing screen copy, while permitting canonical/zone terminology on Advanced screens and identifiers/tests/docs. Keep it narrow and pattern-based (no prose policing), and ensure the check runs within the fast verification gate.

**Blocked by:** 02, 03, 04, 05, 06

**Decision refs:** Q40, Q48

**Status:** done

- [x] Vocabulary lint no longer depends on retired Checkpoint/Lesson copy phrases and successfully scans current source without false failures on Advanced screens.
- [x] It catches representative violations of the new main-screen copy conventions (for example retired "Stage N ·" / zone-headline / old review-step wording) and existing critical checks (password input masking, mail-route provider misuse) still work.
- [x] Lint passes on the integrated tree and is executed via the fast gate; check gate passes.

## Comments

Closed 2026-12-17. Implemented in 982cdc1 and extended in 9ea3e79: `scripts/lint-vocabulary.mjs` now enforces main-screen UI-label conventions (no retired Stage N / zone headlines / Checkpoint / Answer Bank / Style Profile / Lesson / Pick-Edit-Final copy; PromptEditor and Diagnostics exempt as Advanced) alongside existing mail-route provider misuse and password-input masking checks. Probe confirmed violations (`Stage 2 · Checkpoint 1 Answer Bank`) fail the lint. Runs in the fast gate; final `scripts/check.ps1 -Quiet` green.
