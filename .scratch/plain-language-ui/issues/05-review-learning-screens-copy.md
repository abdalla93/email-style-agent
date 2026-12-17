# 05: Review and learning screens copy — Search, Writing style, Email types, People you email, Saved answers, What I've learned

**What to build:** Rewrite the learning/review screens and shared learning-loop components for a non-technical reader using the approved UI labels and plain privacy sentences, hiding technical artifacts behind details toggles. Covers Search (download choice with size/license; model IDs/checksums/source info behind details; "Try a search" results as past email examples with ranks/scores behind details; approve/refuse/keyword-only/build/retrieval behavior unchanged), Writing style (stats and style profiles plain; paths hidden), Email types (Patterns, weights plain description, phrases to avoid, signature templates, reply type alignment; actions unchanged), People you email (Relationship categories), Saved answers (privacy handling: Show normally / Show as hidden detail / Never save; provenance/times/ids under details; Review step 2: Saved answers; extract/class edit/suggestion preview unchanged), What I've learned (Learned preferences, pending preference prompt, history; confirm/decline unchanged), and the shared LearningPanel/RememberPreferencePrompt/SuggestionFeedbackPanel wording. Remove "Stage N"/zone headline jargon. Update all related Vitest tests.

**Blocked by:** 01 — App shell, grouped navigation, Get started home, and detail-disclosure pattern

**Decision refs:** Q42, Q44, Q47, Q48

**Status:** ready-for-agent

- [ ] Search screen uses plain title/copy for search setup and download approval (plain size/license visible; model identifiers/checksums/source links behind details), with approved/refused/keyword-only/busy states, retry, and "Try a search" behavior unchanged; test results show past email examples plainly with scores/ranks under "Technical details".
- [ ] Writing style screen presents stats and style profiles in plain language with file paths behind details; stats/profile runs and warnings behave identically.
- [ ] Email types screen uses "Patterns" and plain descriptions for weights/avoid phrases/signature templates/reply alignment; run/optional Composer behavior unchanged.
- [ ] People you email screen uses "Relationship" labels and plain descriptions; inference/confirm/rename/assign behavior unchanged.
- [ ] Saved answers screen uses "Saved answers"/"Saved answer"/"Privacy handling" with Show normally / Show as hidden detail / Never save, Review step 2: Saved answers, and provenance behind details; extract/sensitivity edit/suggestion preview behavior unchanged.
- [ ] What I've learned screen plus shared LearningPanel, RememberPreferencePrompt, and SuggestionFeedbackPanel use "Learned preferences"/"Chosen option"/"Your changes"/"Final text"/"Restore point" wording where user-facing; logging/pick/edit/finalize/confirm/decline behavior unchanged.
- [ ] No main-screen "Stage N"/zone headline jargon remains in this group; RTL content rendering preserved; Vitest suites updated/added and fast gate passes.
