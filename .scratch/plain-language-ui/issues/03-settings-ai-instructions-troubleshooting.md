# 03: Settings AI service, AI instructions, and Troubleshooting screens

**What to build:** Rewrite the Settings screen, AI instructions (prompt editor), and Troubleshooting (diagnostics) screens for a non-technical reader. Settings presents a plain "AI service" choice (built-in free service and NVIDIA NIM fallback), connection tests, masked key entry/replacement/clearing, and explicit switching exactly as today, with model/runtime/agent/price/context facts and endpoint details behind a "Show details" toggle. AI instructions is an Advanced screen that may keep technical/canonical detail (templates, overrides, generated artifacts) with updated UI-label wording where user-facing. Troubleshooting is an Advanced screen that keeps full technical detail (pipeline tests, bundle versions, smoke checks, paths) under its plain title with a plain description. All existing commands, key handling, and error behavior stay identical.

**Blocked by:** 01 — App shell, grouped navigation, Get started home, and detail-disclosure pattern

**Decision refs:** Q42, Q44, Q47, Q48

**Status:** ready-for-agent

- [ ] Settings screen title/copy use plain wording ("AI service", free/NIM choices explained plainly) with no retired pipeline jargon on the main view.
- [ ] Technical facts (provider/model/runtime/agent/price/context, endpoint details, usage token lists) are hidden behind "Show details" and reveal on toggle; technical detail remains available.
- [ ] Free/NIM connection tests, masked API key entry/replace/clear, explicit switching, one-click fallback, saved-key status, and all error states behave identically; no secret is rendered.
- [ ] AI instructions screen keeps prompt templates, override save/reset, generated-files summary, and conflict/error behavior with updated user-facing wording where glossary UI labels apply; canonical technical terms are permitted on this Advanced screen.
- [ ] Troubleshooting screen keeps full pipeline test/bundle/smoke detail and behavior under plain title/description; zone names are permitted here.
- [ ] Vitest tests cover Settings plain copy + disclosure reveal, AI instructions screen, Troubleshooting copy, and unchanged behaviors; fast gate passes.
