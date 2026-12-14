# 14: Draft screen: 3 Options + Voice/Fact checks

**What to build:** The Draft screen: the user picks type, language, recipient/relationship, and context; the app loads only that language's Style Profile/type/recipient files, weights, lessons, people notes (when known), and retrieval exemplars, sends a prepared Draft Request to the Composer, and produces exactly 3 Options tied to the top-3 Variations weighted for the recipient category. Each Option carries a variation label, description, subject, body, signature template, and notes (extrapolation, unknown type, close type). Every Option passes deterministic Voice Check (length range, greeting/sign-off, avoid phrases, signature-phrase overuse, 8-word copy rejection, language/script habits, options differ meaningfully, unresolved placeholders) and Fact Check (every number/duration/date/commitment traces to the request or an accepted Suggestion) before display, with fix/recheck up to 2 times. Options are saved as a Draft with `feedback/pending.json`.

**Blocked by:** 13, 05.

**Decision refs:** Q1, Q5, Q6, Q7, Q13 · ADR 0001, ADR 0003

**Status:** ready-for-agent

- [ ] The Draft Request validates required fields; the prompt contains only the chosen language's profile files, redacted exemplars, and the typed context (auto-redacted by default with a per-field "send as typed" toggle).
- [ ] The Composer returns 3 Options; each is checked by Voice Check and Fact Check before the UI shows it; failures trigger up to 2 fix/recheck rounds and then surface a clear unresolved message.
- [ ] Placeholders are highlighted and listed; no fact absent from the request or accepted Suggestions survives Fact Check.
- [ ] The Draft and `feedback/pending.json` persist the request, Options, checks, and exemplar ids; re-opening restores them.
- [ ] Tests cover <3 variations and unknown-type messages, 8-word copy rejection, option-difference check, and both checks on synthetic fixtures.
