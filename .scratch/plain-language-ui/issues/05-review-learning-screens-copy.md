# 05: Review and learning screens copy — Search, Writing style, Email types, People you email, Saved answers, What I've learned

**What to build:** Rewrite the learning/review screens and shared learning-loop components for a non-technical reader using the approved UI labels and plain privacy sentences, hiding technical artifacts behind details toggles. Covers Search (download choice with size/license; model IDs/checksums/source info behind details; "Try a search" results as past email examples with ranks/scores behind details; approve/refuse/keyword-only/build/retrieval behavior unchanged), Writing style (stats and style profiles plain; paths hidden), Email types (Patterns, weights plain description, phrases to avoid, signature templates, reply type alignment; actions unchanged), People you email (Relationship categories), Saved answers (privacy handling: Show normally / Show as hidden detail / Never save; provenance/times/ids under details; Review step 2: Saved answers; extract/class edit/suggestion preview unchanged), What I've learned (Learned preferences, pending preference prompt, history; confirm/decline unchanged), and the shared LearningPanel/RememberPreferencePrompt/SuggestionFeedbackPanel wording. Remove "Stage N"/zone headline jargon. Update all related Vitest tests.

**Blocked by:** 01 — App shell, grouped navigation, Get started home, and detail-disclosure pattern

**Decision refs:** Q42, Q44, Q47, Q48

**Status:** done

- [x] Search screen uses plain title/copy for search setup and download approval (plain size/license visible; model identifiers/checksums/source links behind details), with approved/refused/keyword-only/busy states, retry, and "Try a search" behavior unchanged; test results show past email examples plainly with scores/ranks under "Technical details".
- [x] Writing style screen presents stats and style profiles in plain language with file paths behind details; stats/profile runs and warnings behave identically.
- [x] Email types screen uses "Patterns" and plain descriptions for weights/avoid phrases/signature templates/reply alignment; run/optional Composer behavior unchanged.
- [x] People you email screen uses "Relationship" labels and plain descriptions; inference/confirm/rename/assign behavior unchanged.
- [x] Saved answers screen uses "Saved answers"/"Saved answer"/"Privacy handling" with Show normally / Show as hidden detail / Never save, Review step 2: Saved answers, and provenance behind details; extract/sensitivity edit/suggestion preview behavior unchanged.
- [x] What I've learned screen plus shared LearningPanel, RememberPreferencePrompt, and SuggestionFeedbackPanel use "Learned preferences"/"Chosen option"/"Your changes"/"Final text"/"Restore point" wording where user-facing; logging/pick/edit/finalize/confirm/decline behavior unchanged.
- [x] No main-screen "Stage N"/zone headline jargon remains in this group; RTL content rendering preserved; Vitest suites updated/added and fast gate passes.

## Comments

Closed 2026-12-17. Implemented in fb33e30 with review fixes in 9ea3e79: plain Search, Writing style, Email types (Patterns), People you email (Relationship), Saved answers (Privacy handling), and What I've learned plus shared LearningPanel/RememberPreferencePrompt/SuggestionFeedbackPanel copy, technical facts behind DetailsDisclosure, and shared `plainLabels.ts` helpers (privacy handling/language/provenance/rejection labels); behavior unchanged. Tests, build, lint, final gate and device proof (Your mail etc. shared surfaces) green.
