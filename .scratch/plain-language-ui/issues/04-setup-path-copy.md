# 04: Setup path copy — wizard, Your mail, Try a few emails, Check what's hidden

**What to build:** Rewrite the first-run folder wizard, Your mail (mail sources including all eight Add mail flows), Try a few emails (pilot), and Check what's hidden (redaction review including side-by-side viewer, names-to-check list, and Review step 1) for a non-technical reader. Use the approved UI labels and plain privacy sentences ("Stays on this PC", "Safe to share with the AI", "Hiding personal details", "Hidden detail", "Privacy check", "Review step 1: Check hidden details"), remove "Stage N"/zone headline jargon from main views, and move technical facts behind details toggles: folder tree under "What gets created", registry paths/source IDs/paths in Your mail, drop-reason codes/test identifiers/private paths in Try a few emails, and similar internals. Keep every existing field, step, form, picker, path fallback, sync-root guard and exact override phrase, preview/confirmation gate, Import again, Forget credentials, name add/re-run, approval gate, and error behavior unchanged. Update tests to the new copy and add assertions for hidden technical detail/no retired main-screen jargon.

**Blocked by:** 01 — App shell, grouped navigation, Get started home, and detail-disclosure pattern

**Decision refs:** Q42, Q44, Q47, Q48

**Status:** done

- [x] First-run wizard uses plain step headings/descriptions and UI labels; its folder tree is collapsed behind "What gets created"; location/names/addresses/review steps, validation, sync-root block, exact override phrase, resume behavior, and completion stay unchanged.
- [x] Your mail screen and Add mail flows use plain titles/copy ("Your mail", "Add mail", mail import/type names, file export, connected mailbox read-only, mailbox password/Microsoft sign-in) and hide registry paths/source IDs/paths behind details; all eight Source Types, original instructions/safeguards, picker/path fallback, preview/confirm, import, Import again, credential, and error behavior stay unchanged.
- [x] Try a few emails uses plain summary wording with drop-reason codes/test IDs/private paths under "Technical details"; run action, report, samples, and error states stay unchanged.
- [x] Check what's hidden uses plain review wording ("Hidden detail", "Names to check", "Privacy check", "Review step 1: Check hidden details") across side-by-side, names, and review-step panels; gates, add/re-run, approval, and full-run behavior stay unchanged.
- [x] No main-screen "Stage N"/"Private Zone"/"Safe Zone" headlines or retired labels remain in these screens; Arabic/RTL content rendering stays intact.
- [x] Vitest suites updated/added for these screens and fast gate passes.

## Comments

Closed 2026-12-17. Implemented in f0bd6c7 with review fixes in 9ea3e79: plain wizard headings and What gets created disclosure; Your mail/Add mail copy with registry/path/ID detail moved on demand and all eight Source Type descriptions aligned in the Rust catalog (frontend override removed); Try a few emails plain summary with report codes/test details under Technical details; Check what's hidden plain review wording/panels. Forms, pickers, path fallback, sync-root guard/exact override phrase, confirmation gate, import/Import again, credentials, name checks, and approval/full-run gates unchanged. Suites and real proof (synthetic PST import + checks/full run) green.
