# Design review — 2026-12-17 (plain-language wording and navigation)

Status: **closed — implemented 2026-12-17; tickets 01–08 done, proof recorded in [docs/device-proof-plain-language.md](device-proof-plain-language.md).** Decision sheet
for the plain-language UI wording and navigation tree; pairs with [PLAN.md](../PLAN.md),
[GLOSSARY.md](../GLOSSARY.md), and [ADRs](adr/). Spec:
[.scratch/plain-language-ui/spec.md](../.scratch/plain-language-ui/spec.md).

## Decision sheet

| # | Question | Answer |
|---|---|---|
| Q38 | Target user and bar | A non-technical person can open the App, finish first-run setup, and get a believable Draft without help. English chrome for now; Arabic UI remains a later project. |
| Q39 | Scope | **Presentation-only first:** same features, steps, gates, behavior, and contracts. Only labels, descriptions, grouping, ordering, and next-step cues change. Dead "Dashboard — Soon" item removed. Flow merging is a separate later round. |
| Q40 | Glossary procedure | (a) Canonical terms stay in code, tests, and docs; each user-facing entry gains a plain `_UI label_`; `_Avoid_` words are allowed only inside UI labels. Applied to GLOSSARY.md, AGENTS.md, coding standards, and the ticket-runner brief. |
| Q41 | Navigation shape | "Get started" checklist home (landing screen) plus a task-first grouped sidebar: Write, Your writing, Set up, Advanced, Settings. |
| Q42 | Technical surfaces and privacy jargon | Keep Diagnostics, prompt editor, retrieval test, sensitivity editor, and review gates working; move technical surfaces into a secondary Advanced area. Main screens use plain labels and privacy sentences ("Stays on this PC", "Safe to share with the AI"); zone names appear only on Advanced screens. |
| Q43 | Acceptance test | Finish first-run setup and produce a Draft without reading any docs. |
| Q44 | Sidebar map | Approved as listed: **Get started**; **Write**: Write an email, Reply to an email; **Your writing**: Writing style, Email types, People you email, Saved answers, What I've learned; **Set up**: Your mail, Try a few emails, Check what's hidden, Search; **Advanced**: Troubleshooting, AI instructions; **Settings** (AI service, folder). "Your folder: path" stays at the bottom. "Dashboard — Soon" deleted. Prompt editor moved out of Settings into Advanced → AI instructions. |
| Q45 | Get started checklist | (a) Five required steps: Add your sent mail → Check what's hidden (Try a few emails, then Review step 1: approve full processing) → Set up search → Learn your writing style → Write your first email. Optional "Make it better" cards: Email types, People you email, Saved answers. Completion ticks come from existing saved state; no new gates. |
| Q46 | Landing behavior | (a) Always opens on Get started; when the five steps are ticked, the header becomes "You're ready" with Write an email / Reply to an email buttons and the checklist collapses under "Setup complete". |
| Q47 | Technical detail | (a) File paths, IDs, model/runtime/agent codes, folder tree, and retrieval scores are hidden behind "Show details" / "Technical details" toggles on main screens; full detail stays in Advanced and error expanders. Wizard folder tree collapses behind "What gets created". Behavior and data unchanged. |
| Q48 | Plain-label table | Approved as proposed; every label is recorded as `_UI label_` in GLOSSARY.md (Workspace→Your folder, Redaction→Hiding personal details, Placeholder→Hidden detail, Source→Mail import, Provider→AI service, Style Profile→Writing style, Variation→Pattern, Exemplar→Past email example, Answer Bank→Saved answers, Sensitivity Class→Privacy handling, Lesson→Learned preference, Pilot→Test run, Checkpoint→Review step, Voice/Fact Check→Style match / Facts check, Diagnostics→Troubleshooting, Prompts→AI instructions, and the rest of the table). |
| Q49 | Brand name in UI | Keep "Email Style Agent" (and the tagline) in the UI for v1; renaming is a separate pre-sharing decision. |
| Q50 | Shipped user guide | In-app UI only this pass; `app/portable/README.md`, the root README, and developer docs stay technical/canonical. A plain-language rewrite of the portable guide is a flagged follow-up. |

## Implementation defaults

- All user-facing copy uses each term's `_UI label_` and plain sentences; canonical terms stay in identifiers,
  wire/storage strings, tests, and docs. Main screens drop "Stage N" eyebrows and zone headline jargon.
- New Get started screen reads completion from existing snapshots (`get_sources`, `get_redaction_review`,
  `get_index_snapshot`, `get_analysis_snapshot`, `get_draft_snapshot`); no new backend commands, schemas, or gates.
  Optional cards use existing screen snapshots.
- One consistent disclosure pattern ("Show details" / "Technical details") on main screens; Advanced screens
  (Troubleshooting, AI instructions) keep full technical detail.
- Settings keeps AI service selection, key handling, and connection tests with simplified copy; the prompt editor
  leaves Settings and becomes the Advanced → AI instructions screen.
- Backend human-readable error/profile strings may be reworded to the UI labels; error codes, payload shapes, and
  behavior stay unchanged. The narrow vocabulary lint in `scripts/lint-vocabulary.mjs` is updated to enforce the new
  mechanical conventions instead of the old Checkpoint/Lesson wording.
- Existing Vitest suites are updated for new labels plus new tests for the sidebar, Get started, and disclosures;
  one final model-free Windows device proof covers the new navigation and flow.

## Facts that shaped decisions (2026-12-17)

- The sidebar was one flat list of 13 items plus a disabled "Dashboard — Soon" item, all under one "Workspace"
  label; every screen was reachable in arbitrary order and the App always opened on Settings.
- Screens used pipeline terminology ("Stage 2 · Checkpoint 1", "Hybrid index", "Deterministic stats", "Style
  Profiles", "Types × Variations × Weights", "Sensitivity classes", "Provenance", "Safe Zone only", "Private Zone",
  "Redaction audit", "Test retrieval", "Pipeline tests", "Draft Request", "Pick, Edit, and Final").
- GLOSSARY.md previously required its terms in UI copy with explicit `_Avoid_` lists that rejected words like
  "mailbox", "example", and "backup"; frontend suites assert much of the existing copy (255 tests across 33 files
  before this change), and `scripts/lint-vocabulary.mjs` enforces narrow Checkpoint/Lesson copy patterns.
- Existing snapshots already expose everything the checklist needs: source count, pilot report and Checkpoint 1
  record, index existence, analysis stats existence, and saved draft count.
- `scripts/check-release-contract.mjs` asserts specific legal/update lines in the portable guide, reinforcing that
  the guide rewrite is a separate follow-up.

## Open items (flagged, not blocking the tree)

1. Flow merging (e.g. one guided "Prepare my mail" sequence with fewer manual gates) — later round if wanted.
2. Arabic UI chrome — separate later project; Arabic content RTL rendering stays as is.
3. App brand rename before sharing (`Email Style Agent` → friendlier display name) — separate decision.
4. Portable user guide plain-language rewrite — follow-up after the in-app pass.
5. The 2026-12-14/16 decision sheets and developer docs keep canonical terminology; only the UI adopts the
   plain labels.

## Confirmation gate

Spec published via `/to-spec` on 2026-12-17; implementation starts after ticket breakdown (`/to-tickets`) and an
explicit go-ahead.
