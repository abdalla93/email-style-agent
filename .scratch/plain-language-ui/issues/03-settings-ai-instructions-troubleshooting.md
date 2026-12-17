# 03: Settings AI service, AI instructions, and Troubleshooting screens

**What to build:** Rewrite the Settings screen, AI instructions (prompt editor), and Troubleshooting (diagnostics) screens for a non-technical reader. Settings presents a plain "AI service" choice (built-in free service and NVIDIA NIM fallback), connection tests, masked key entry/replacement/clearing, and explicit switching exactly as today, with model/runtime/agent/price/context facts and endpoint details behind a "Show details" toggle. AI instructions is an Advanced screen that may keep technical/canonical detail (templates, overrides, generated artifacts) with updated UI-label wording where user-facing. Troubleshooting is an Advanced screen that keeps full technical detail (pipeline tests, bundle versions, smoke checks, paths) under its plain title with a plain description. All existing commands, key handling, and error behavior stay identical.

**Blocked by:** 01 — App shell, grouped navigation, Get started home, and detail-disclosure pattern

**Decision refs:** Q42, Q44, Q47, Q48

**Status:** done

- [x] Settings screen title/copy use plain wording ("AI service", free/NIM choices explained plainly) with no retired pipeline jargon on the main view.
- [x] Technical facts (provider/model/runtime/agent/price/context, endpoint details, usage token lists) are hidden behind "Show details" and reveal on toggle; technical detail remains available.
- [x] Free/NIM connection tests, masked API key entry/replace/clear, explicit switching, one-click fallback, saved-key status, and all error states behave identically; no secret is rendered.
- [x] AI instructions screen keeps prompt templates, override save/reset, generated-files summary, and conflict/error behavior with updated user-facing wording where glossary UI labels apply; canonical technical terms are permitted on this Advanced screen.
- [x] Troubleshooting screen keeps full pipeline test/bundle/smoke detail and behavior under plain title/description; zone names are permitted here.
- [x] Vitest tests cover Settings plain copy + disclosure reveal, AI instructions screen, Troubleshooting copy, and unchanged behaviors; fast gate passes.

## Comments

Closed 2026-12-17. Implemented in 456008a with review fixes in 9ea3e79: Settings presents plain AI service cards/tests/switching with provider/model/runtime/agent/price/context, endpoint notes, and test reply/cost facts behind shared DetailsDisclosure; failure technical detail uses the shared disclosure; AI instructions and Troubleshooting live under Advanced and keep full technical canonical detail/templates/controls. Masked key entry/clearing, secret non-disclosure, connection tests, and switching behavior unchanged. Tests, build, lint, final gate and real proof (Settings details toggle + Advanced screens) green.
