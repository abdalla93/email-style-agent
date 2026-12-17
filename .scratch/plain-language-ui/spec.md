# Plain-language wording, descriptions, and navigation

**Status:** done

**Date:** 2026-12-17

**Decision source:** [Design review 2026-12-17 Q38–Q50](../../docs/design-review-2026-12-17.md) · [GLOSSARY.md](../../GLOSSARY.md) (`_UI label_` lines) · ADRs 0001–0005 (unchanged; no ADR conflict).

## Problem Statement

The App is functionally complete, but it reads like its own engineering pipeline rather than a
Windows app for someone who just wants help writing email. A new person opening it sees a flat
sidebar of 13 items under one "Workspace" label — Mail sources, Pilot, Redaction review, Index,
Analyze, Recipients, Email types, Answer bank, Lessons, Draft, Reply, Settings, Diagnostics, plus
a dead "Dashboard — Soon" item — with no clue what order to use or where to start. The App opens
on Settings, a screen about model providers, runtime details, and prompt templates, not on
anything that helps a first-time user begin.

Screens speak pipeline: "Stage 2 · Checkpoint 1", "Hybrid index", "Deterministic stats", "Style
Profiles", "Types × Variations × Weights", "Sensitivity classes", "Provenance", "Safe Zone only",
"Private Zone", "Redaction audit", "Test retrieval", "Pipeline tests", "Draft Request", "Pick,
Edit, and Final". Long descriptions explain internal mechanics (Safe Zone files, deterministic
pipelines, `.eml` conversion) instead of what the person can do and what happens next. Technical
artifacts — file paths like `data/safe/sources.json`, record IDs, provider/model/runtime/agent
facts, checksums, BM25/vector/RRF scores — sit on main screens without a way to set them aside.
The result is confusing, intimidating, and not usable by a non-technical person without a guided
tour.

The domain glossary was the source of truth for those words and explicitly required its terms in
UI copy while banning friendlier words (account, mailbox, example, backup). Fixing the screens
naively would drift from the domain model.

## Solution

Make the App understandable to a non-technical person without changing any feature, step, gate,
or backend behavior:

1. **Plain UI labels with the domain model intact.** Canonical glossary terms stay in
   identifiers, tests, and docs; every user-facing term gains a plain `_UI label_` that the UI
   uses consistently (Workspace → "Your folder", Redaction → "Hiding personal details",
   Placeholder → "Hidden detail", Source → "Mail import", Provider → "AI service", Pilot → "Test
   run"/"Try a few emails", Checkpoint → "Review step", Voice/Fact Check → "Style match"/"Facts
   check", and so on). Main screens drop "Stage N" eyebrows and zone headline jargon, replacing
   them with plain sentences ("Stays on this PC", "Safe to share with the AI").
2. **A task-first navigation.** A new **Get started** checklist screen becomes the landing screen:
   five required steps in order (Add your sent mail → Check what's hidden → Set up search → Learn
   your writing style → Write your first email), optional "Make it better" cards (Email types,
   People you email, Saved answers), and completion ticks read from existing saved state. Once
   all five are done the page becomes "You're ready" with Write an email and Reply to an email
   buttons and the checklist collapses under "Setup complete". The sidebar is grouped into Write,
   Your writing, Set up, Advanced, and Settings; the dead Dashboard item disappears; the prompt
   editor moves out of Settings into Advanced → AI instructions.
3. **Technical detail on demand.** Paths, IDs, model/runtime/agent codes, folder trees, report
   codes, and retrieval scores move behind "Show details" / "Technical details" toggles on main
   screens, while Advanced screens (Troubleshooting, AI instructions) and error cards keep full
   technical detail. Forms, gates, checks, files, credentials, and commands behave exactly as
   before.

Acceptance bar: a non-technical person can open the App, finish first-run setup, and produce a
Draft without reading any docs. Browser chrome stays English; Arabic content keeps its RTL
rendering. The brand stays "Email Style Agent" for this pass.

## User Stories

1. As a non-technical person opening the App for the first time, I want it to open on a Get
   started page with a short ordered checklist, so that I know exactly where to begin.
2. As a returning user, I want the App to always open on Get started, so that I have one
   predictable home instead of guessing which screen to visit.
3. As a user, I want the sidebar grouped into Write, Your writing, Set up, Advanced, and Settings,
   so that navigation matches what I am trying to do rather than the internal pipeline stages.
4. As a user, I want every existing screen still reachable directly from the sidebar regardless
   of setup progress, so that reorganizing navigation never locks me out of a feature.
5. As a user, I want step 1 "Add your sent mail" to link to Your mail and tick itself done when
   I have added at least one mail import, so that the checklist reflects real progress.
6. As a user, I want step 2 "Check what's hidden" to explain and link the test run on a few
   emails and the hidden-detail review, ticking done when I approve full processing (Review step
   1), so that I understand the privacy gate without pipeline jargon.
7. As a user, I want step 3 "Set up search" to tick done once the search index exists, so that I
   know search is ready for drafting.
8. As a user, I want step 4 "Learn your writing style" to tick done once analysis has run, so that
   I know the App has learned how I write.
9. As a user, I want step 5 "Write your first email" to tick done once I have saved a draft, so
   that the checklist ends in the App's actual payoff.
10. As a user, I want the first unfinished required step to be visually marked as the next thing
    to do, so that I never have to work out the order myself.
11. As a user who has finished all five required steps, I want the page header to become "You're
    ready" with prominent "Write an email" and "Reply to an email" buttons, so that the App
    immediately helps me write.
12. As a user who has finished setup, I want the completed checklist collapsed under "Setup
    complete" with an option to expand it, so that the home page stays calm and focused.
13. As a user, I want optional "Make it better" cards for Email types, People you email, and Saved
    answers, so that I can discover tune-ups without being told they are mandatory.
14. As a user, I want each checklist step to load its status independently and show a plain "We
    couldn't check this step right now" note if one check fails, so that one bad read never
    blocks the whole home page.
15. As a user, I want Get started links to open the existing screens without merging or changing
    their flows, so that all current behavior and gates remain intact.
16. As a user, I want the sidebar's "Workspace" block replaced by a plain "Your folder" indicator
    showing the folder name and path, so that I still know where my data lives.
17. As a user, I want the disabled "Dashboard — Soon" item gone, so that the navigation contains
    no dead placeholders.
18. As a user, I want Settings to stay in the sidebar and the prompt editor to appear under
    Advanced as "AI instructions", so that technical configuration is off the main path but still
    one click away.
19. As a user, I want every screen title, heading, lede, button, empty state, and form label to
    use the approved plain UI labels, so that I never need to learn words like Workspace,
    Source, Provider, Style Profile, Variation, Answer Bank, Sensitivity Class, or Lesson.
20. As a user, I want "Try a few emails" (was Pilot redaction) and "Check what's hidden" (was
    Redaction review) to explain privacy in plain sentences such as "Stays on this PC" and "Safe
    to share with the AI", so that I understand the privacy promise without zone terminology.
21. As a user, I want main screens to stop showing "Stage 2", "Stage 4", "Stage 6", "Safe Zone
    only", "Private Zone", and "Checkpoint" eyebrows, so that the interface reads like a normal
    app.
22. As a user, I want hidden personal data called "Hidden detail" (tokens still shown as
    `[NAME_1]`), the local cleanup called "Hiding personal details", the automated check called
    "Privacy check", and real values called "Real details", so that the redaction flow is
    understandable end to end.
23. As a user, I want Write an email to use "Email details", "Draft", "Option", "Final text", and
    "Show real details", so that drafting and restoring are clear.
24. As a user, I want the three checked options to show "Style match" and "Facts check" badges
    instead of "Voice Check" and "Fact Check", so that checks read as reassurance, not jargon.
25. As a user, I want Writing style, Patterns (was Variations), Past email examples (was
    Exemplars), and "Your writing style" instead of Style Profiles, so that the learning screens
    describe what I get.
26. As a user, I want "People you email" with "Relationship" categories (Manager, Client, Vendor…)
    instead of Recipients/Recipient Categories, so that the screen is self-explanatory.
27. As a user, I want "Saved answers" and "Saved answer" with "Privacy handling" (Show normally /
    Show as hidden detail / Never save) instead of Answer Bank/Sensitivity Class, so that I
    control reusable answers in familiar terms.
28. As a user, I want "What I've learned", "Learned preferences", "Chosen option", "Your changes",
    "Restore point", and "Held-back emails" (Advanced/stats only), so that the learning loop is
    described without internal terms.
29. As a user, I want "Your mail" with "Add mail" and "Mail import", "File export",
    "Connected mailbox (read-only)", and "Mailbox password / Microsoft sign-in" instead of Source,
    File Source, Network Source, and Source Credentials, so that adding mail makes sense.
30. As a user, I want "AI service" (was Provider), "Troubleshooting" (was Diagnostics), and "AI
    instructions" (was Prompts), so that technical settings are named by purpose.
31. As a user, I want "Review step 1: Check hidden details" and "Review step 2: Saved answers"
    instead of Checkpoint 1/2, so that the human gates sound like review steps.
32. As a user, I want error cards to show a plain title, message, and "What to do next" hint, with
    any technical detail still available in an expander, so that mistakes are actionable without
    exposing machinery.
33. As a user, I want label wording to stay consistent across every subscreen and dialog
    (suggestion picker, restore dialog, feedback prompt, reply panels, review panels), so that one
    concept never changes name between screens.
34. As a user, I want technical detail on main screens — file paths, metadata paths, record IDs,
    token/cost tables, model/runtime/agent identifiers, context facts, retrieval scores — hidden
    behind "Show details" / "Technical details" toggles, so that screens stay readable while power
    users can still inspect them.
35. As a user, I want the first-run wizard to keep its four steps and folder/location behavior
    with plain headings and descriptions, and its folder tree collapsed behind "What gets
    created", so that setup feels simple without losing the sync-folder warning or override.
36. As a user, I want the Settings AI service card to show the simple choice and connection test
    first and the model/runtime/agent/price/context facts behind "Show details", while key entry,
    masking, switching, and test behavior stay identical.
37. As a user, I want Your mail to hide the registry path and per-source IDs/paths behind
    details, so that the list shows what I imported and when without file-system noise.
38. As a user, I want Try a few emails to show a plain summary (counts, languages, date range,
    checks passed, privacy check clean) with drop-reason codes, test identifiers, and private
    file paths under "Technical details", so that the test result is readable.
39. As a user, I want Search to present the download approval as a plain choice with size and
    license, model identifiers/checksums/source links behind details, and "Try a search" results
    as past email examples with scores under "Technical details", while approval, refusal,
    keyword-only fallback, and build behavior stay identical.
40. As a user, I want Writing style, Email types, and People you email to present stats, profiles,
    patterns, avoid phrases, and signatures in plain language with file paths hidden, so that I
    can review what the App learned.
41. As a user, I want Saved answers provenance (times used, last used, file paths, internal ids)
    behind details while the answers, privacy handling, and review step stay front and center, so
    that the screen stays useful without leaking implementation detail.
42. As a user, I want Troubleshooting and AI instructions to keep full technical detail and may
    mention Private Zone/Safe Zone, so that diagnostics and prompt editing remain precise for
    power users.
43. As a user, I want every existing form, button, gate, validation rule, sync-folder block and
    typed override phrase, download approval/refusal, credential masking, clipboard copy, restore
    flow, learning loop, and persistence behavior unchanged, so that simplification is purely
    presentational.
44. As an existing user, I want my Workspace files, settings, Source registry, drafts, feedback,
    and stored credentials untouched with no migration, so that updating the App changes nothing
    about my data.
45. As a user, I want no new step to block me and no existing review step removed, so that Draft
    and Reply work under the same rules as before.
46. As a user, I want Arabic content (email bodies, samples, drafts, replies) to keep full RTL
    rendering and fonts, and the UI chrome to remain English, so that the wording pass does not
    regress bilingual use.
47. As a developer, I want the navigation sections and grouped sidebar represented in one typed
    App-shell seam, with Get started receiving a navigation callback, so that adding or renaming
    a section stays consistent.
48. As a developer, I want Get started's checklist logic in a small injectable API adapter and
    pure status model using existing read commands, so that it is testable without a live
    backend and no new Tauri commands are needed.
49. As a developer, I want one reusable disclosure pattern for "Show details" / "Technical
    details", so that hiding technical facts is consistent and accessible everywhere.
50. As a maintainer, I want the vocabulary lint updated to enforce the new UI-label conventions
    instead of the old Checkpoint/Lesson wording, so that mechanical drift is still caught.
51. As a maintainer, I want user-facing human-readable failure/profile strings from the Rust core
    aligned with the UI labels while error codes, wire shapes, and behavior stay identical, so
    that backend messages match the screens.
52. As a maintainer, I want existing frontend suites updated for new labels and new tests for the
    grouped sidebar, Get started checklist, landing behavior, Settings/AI instructions split, and
    detail toggles, so that the copy contract is verified rather than assumed.
53. As a maintainer, I want GLOSSARY/AGENTS/coding-standards/ticket-runner pointers consistent
    with the UI-label policy, and developer docs/portable guide left technical, so that future
    agents follow the new rule without a docs rewrite.
54. As a maintainer, I want the fast verification gate green with no new wheels or packaging
    changes, so that the pass stays low-risk.
55. As a maintainer, I want one final model-free Windows device proof showing the new navigation,
    Get started progression, plain labels, detail toggles, and a Draft on synthetic fixtures, so
    that the real App is proven without live accounts or model calls.
56. As a maintainer, I want out-of-scope items recorded (flow merging, Arabic UI, brand rename,
    portable guide rewrite), so that nothing is silently assumed.

## Implementation Decisions

### Vocabulary and copy policy

- Canonical GLOSSARY terms govern identifiers, tests, and docs. User-facing UI copy uses each
  entry's `_UI label_` line where present, and `_Avoid_` words may appear inside UI labels only.
  The approved plain-label table is already recorded in GLOSSARY.md; AGENTS.md,
  CODING_STANDARDS.md, and the ticket-runner brief point to the same rule.
- Screen and navigation names: **Get started**; **Write an email** (Draft); **Reply to an email**
  (Reply); **Writing style** (Analyze); **Email types**; **People you email** (Recipients);
  **Saved answers** (Answer bank); **What I've learned** (Lessons); **Your mail** (Mail sources);
  **Try a few emails** (Pilot); **Check what's hidden** (Redaction review); **Search** (Index);
  **Troubleshooting** (Diagnostics); **AI instructions** (prompt editor); **Settings** stays
  Settings.
- Every screen's title, lede, headings, eyebrows, empty states, buttons, field labels, badges,
  statuses, and error/hint copy are reviewed against the label table and rewritten in plain
  sentences. "Stage N" eyebrows and zone names ("Safe Zone", "Private Zone") are removed from
  main screens; privacy is expressed as plain sentences ("Stays on this PC", "Safe to share with
  the AI"). Zone names may remain on Advanced screens (Troubleshooting, AI instructions).
- Key in-screen conversions: Draft Request → Email details; Voice Check → Style match; Fact Check
  → Facts check; Style Profile → Writing style; Variation → Pattern; Exemplar → Past email example;
  Answer Bank/Entry → Saved answers/Saved answer; Suggestion → Suggested answer; Sensitivity
  Class → Privacy handling with values Show normally / Show as hidden detail / Never save; Pick →
  Chosen option; Edit → Your changes; Lesson → Learned preference; Snapshot → Restore point;
  Holdout → Held-back emails (Advanced/stats only); Pilot → Test run; Checkpoint 1 → Review step 1:
  Check hidden details; Checkpoint 2 → Review step 2: Saved answers; Placeholder → Hidden detail;
  Fact → Real detail; Redaction → Hiding personal details; Redaction Audit → Privacy check;
  Restore → Show real details; Draft Request's "Recipient relationship" uses Relationship;
  Provider → AI service; Source → Mail import; File Source → File export; Network Source →
  Connected mailbox (read-only); Source Credentials → Mailbox password / Microsoft sign-in.
- Backend human-readable failure titles/messages/hints and profile summaries may be reworded to
  the same UI labels (for example review-step names instead of "Checkpoint 1", "switch AI service"
  instead of profile jargon). Error code enums, wire payloads, schema versions, command names,
  and behavior do not change. Contract tests asserting old human-readable strings are updated to
  the new copy; tests asserting codes/structure stay as they are.
- Brand stays "Email Style Agent" with the existing tagline; the unaffiliated-OpenCode footer line
  stays. Preserve existing English chrome + RTL content behavior.

### App shell and navigation

- Replace the flat sidebar with grouped navigation in this order:
  - **Get started** (ungrouped, first)
  - **Write**: Write an email; Reply to an email
  - **Your writing**: Writing style; Email types; People you email; Saved answers; What I've
    learned
  - **Set up**: Your mail; Try a few emails; Check what's hidden; Search
  - **Advanced**: Troubleshooting; AI instructions
  - **Settings** (standalone, after the groups)
- Remove the disabled "Dashboard — Soon" entry. Keep accessible navigation semantics
  (navigation landmarks, current-page indication); group labels are plain headings.
- The App's default section becomes Get started. Always open there, including after setup is
  complete; do not remember the last screen.
- Selected screens keep the same component behavior, but their workspace-required empty states
  use the new screen names and plain copy.
- The sidebar Workspace status block becomes a plain "Your folder" indicator showing the folder
  name and full path (plus OS text if retained, in plain wording); it does not expose zone names.
- Settings keeps its screen and behavior but loses the embedded prompt editor. The prompt editor
  becomes the standalone Advanced → AI instructions screen. Settings retains AI service selection
  (free default and NVIDIA NIM fallback), masked key entry/replacement/clearing, connection tests,
  explicit switching, and existing one-click fallback behavior with simplified copy and technical
  facts behind a details toggle.

### Get started screen

- New screen rendered when the Get started section is active, fed a navigate callback from the
  shell so its step buttons open existing screens. It uses existing Tauri read commands only — no
  new commands, schemas, or gates.
- Required checklist (in order) and completion sources:
  1. **Add your sent mail** → Your mail; done when the sources view lists at least one Source.
  2. **Check what's hidden** → Check what's hidden; reflects the test run and Review step 1 —
     done when the review snapshot contains a passed Checkpoint 1 record. The row explains the
     two-part action plainly (run a test on a few emails, review what gets hidden, approve
     processing all mail); when the test run has not happened yet it points the user to Try a few
     emails first, and it never replaces or tightens the existing gates.
  3. **Set up search** → Search; done when the index snapshot reports an existing index.
  4. **Learn your writing style** → Writing style; done when the analysis snapshot reports stats
     exist.
  5. **Write your first email** → Write an email; done when the draft snapshot lists at least one
     saved draft.
- Each step shows a done/not-done state and a plain one-line description; the first unfinished
  required step is marked as the next action. The first four steps' actions open their screens;
  the fifth opens Write an email.
- Data loads independently per step/group. Failures (for example a missing workspace or command
  error) render a plain note on that item, keep its link usable, and do not block other items or
  expose raw errors on the main view (a technical-detail toggle may carry details).
- Optional "Make it better" cards: Email types, People you email, Saved answers, each linking to
  its screen with a plain description; their done indicators, if shown, come from existing screen
  snapshots and never affect "You're ready".
- Ready state: once all five required steps are done, the page header changes to "You're ready"
  with two prominent buttons — "Write an email" and "Reply to an email" — and the checklist
  collapses under an expandable "Setup complete" disclosure. Optional cards remain accessible.
- Reload status whenever the screen mounts (returning from another screen refreshes ticks).

### Technical-detail disclosure

- Introduce one consistent, accessible disclosure pattern ("Show details" / "Technical details")
  used across main screens; content and triggers are keyboard accessible and state is conveyed to
  assistive technology. Error cards keep their existing expandable detail behavior using the same
  pattern.
- Hidden on main screens (available on demand): internal file/metadata paths, record/Source IDs,
  manifest names, token/cost/usage tables, model/runtime/agent identifiers, context facts,
  checksums/source URLs/model names, report drop-reason codes, test IDs/counts where technical,
  private-zone paths, retrieval scores/ranks, provenance paths, generated artifact names.
- Per-screen defaults:
  - **First-run wizard (Your folder setup)**: plain step headings/descriptions while preserving
    the four steps, address/name fields, sync-root guard, and exact override phrase behavior; the
    folder tree is collapsed behind "What gets created".
  - **Settings / AI service**: simple service cards and connection test first; provider/model/
    runtime/agent/price/context facts and endpoint details behind "Show details".
  - **Your mail**: plain lede and list of mail imports; registry path, source IDs, and per-source
    paths behind details; all eight Source Types, pickers, path fallback, preview/confirmation,
    import/Import again, Forget credentials, and error states unchanged.
  - **Try a few emails**: plain summary and samples first; drop-reason codes, test identifiers,
    and private review-file paths behind "Technical details"; run action, report, and error
    states unchanged.
  - **Check what's hidden**: plain review copy (hidden details, names to check, privacy check,
    side-by-side raw vs hidden view, Review step 1 and full-run result); gates, name-map edits,
    re-run, and approval behavior unchanged.
  - **Search**: plain "Download the search add-on?" choice with size and license; model
    identifiers, checksums, source info behind details; "Build search" and "Try a search" with
    past-email examples first and ranks/scores behind details; approve/refuse/keyword-only/
    retrieval behavior unchanged.
  - **Writing style, Email types, People you email, Saved answers, What I've learned**: plain
    labels, headings, and descriptions; paths and raw internal keys behind details where they
    were shown; all run/edit/confirm/suggest actions unchanged.
  - **Write an email / Reply to an email and shared dialogs**: plain labels ("Email details",
    "Style match", "Facts check", "Hidden detail", "Show real details", "Suggested answer",
    required-question coverage in plain words); remove persistence-path copy from the main view;
    suggestion picker, restore dialog, feedback/learning prompts, and reply panels use the same
    labels; behavior (three options, checks, suggestions, restore, clipboard, learning) unchanged.
  - **Troubleshooting** and **AI instructions**: full technical detail and canonical/zone terms
    permitted; keep all tests, paths, artifacts, templates, overrides, save/reset, and error
    behavior; update only stale screen-name references where needed for clarity.

### Tooling, docs, and invariants

- Update the vocabulary lint's explicit mechanical patterns so they enforce the new UI-label
  conventions (for example review-step and learned-preference wording) and flag the retired
  Checkpoint/Lesson copy patterns on main screens, without turning it into prose policing or
  blocking zone terminology on Advanced screens.
- Keep GLOSSARY/AGENTS/coding-standards/ticket-runner vocabulary pointers aligned (already
  updated for the policy). Do not rewrite root README, developer READMEs, or the portable user
  guide in plain language; update only references required by the vocabulary-policy change.
- Add a reusable Get started API adapter + pure status model using the existing read commands;
  keep `App`'s section state typed and exhaustive.
- No changes to storage layout, `sources.json` schema, settings files, credential handling, Python
  pipeline scripts, pipeline behavior, workflow gates, clipboard/restore behavior, or network
  posture. No new wheels or packaging/release changes.

## Testing Decisions

- Good tests assert observable user-facing behavior: accessible roles/names and visible plain
  labels, grouped sidebar navigation and landing behavior, checklist tick/next/ready states
  derived from snapshot inputs, disclosure toggles revealing/hiding technical detail, preserved
  command invocations and payloads, and unchanged error/empty/loading behaviors. They do not
  assert CSS class names, DOM implementation structure, or internal helper names. Because the UI
  copy itself is the feature, visible-label assertions are appropriate here; contract/release
  checks still must not assert guide prose beyond required legal/disclaimer lines.
- **Primary seam — existing frontend component/App-shell seam (Vitest + Testing Library)**: App
  tests already mock `@tauri-apps/api/core` invoke with a command map; screen tests already inject
  fake API adapters. Use the same seams for the grouped sidebar, default landing on Get started,
  section switches, Settings/AI instructions split, and updated copy. Add a small injectable Get
  started API adapter + pure status-model seam (highest point above DOM where statuses are
  computed), following the prior art of injected screen APIs and pure models like the suggestion
  picker model. New tests cover checklist statuses, partial completion, ready state, optional
  cards, loading, per-item failure, and navigation callbacks.
- **Disclosure seam**: test through rendered behavior (toggle reveals technical facts, hides by
  default, accessible name/expanded state) across representative screens (Settings, Your mail,
  wizard folder tree, Search, Try a few emails, Write an email) plus the shared component's
  keyboard/ARIA behavior.
- **Existing screen suites**: update copy expectations in each screen's Vitest suite to the new
  labels and verify preserved behavior (commands, disabled/busy/error states, secret non-disclosure
  checks). Add assertions that main screens do not show retired pipeline headings/zone jargon.
- **Vocabulary lint + static checks**: extend the narrow vocabulary lint patterns; run it through
  the fast verification gate alongside Vitest, Rust tests, and contract checks.
- **Rust contract seam (existing)**: only if human-readable failure/profile strings are reworded,
  update the workflow-seam contract tests' string expectations; keep code/structure/leakage
  assertions identical. No new backend seam.
- **Device ownership**: per repo policy, child tickets rely on automated tests and bundle smoke
  checks only. The single final integration/device-proof ticket owns one model-free Windows
  Tauri/WebView2 proof using synthetic fixtures and the existing CDP driver, covering Get started
  progression, grouped sidebar navigation, plain labels on key screens, disclosure toggles,
  Settings/AI instructions, and a Draft; live model calls remain optional/unverified follow-ups
  and are never fabricated.

## Out of Scope

- Merging flows or adding wizards beyond the Get started checklist (for example one combined
  "Prepare my mail" sequence, auto-advancing between screens, or fewer gates).
- Removing, disabling, or changing behavior of any existing feature or screen, including
  Diagnostics, prompt editor, retrieval test, sensitivity editor, review steps, Restore, learning
  loop, and optional cards.
- Arabic translation of UI chrome (RTL content rendering stays), non-Windows platforms.
- Renaming the product, window title, executable, folder names, or package identity.
- Rewriting the portable user guide, root README product page, or developer docs in plain
  language; adding installers, signing, or auto-update.
- Any schema, storage, wire-format, Tauri command, credential, pipeline, or network-policy change;
  any new backend command for checklist state.
- New features such as a full dashboard, settings sync, draft history redesign, or additional
  Provider choices.
- Broad lint prose rules or contract checks that assert guide headings/paragraph wording.

## Further Notes

- **Seams to confirm with the user**: existing frontend Vitest seams (App shell mock-IPC command
  map + injected screen API adapters) plus a new small Get started API adapter/pure status model
  (no new backend seam); existing narrow vocabulary lint; existing Rust contract seam only for
  reworded human-readable strings; one final model-free Windows device-proof ticket.
- **Planned child slices (to be published by `/to-tickets`, not created here)**:
  01 shell navigation + Get started screen + shared detail-disclosure pattern;
  02 vocabulary lint, backend human-readable copy alignment, docs pointers;
  03 setup-path screen copy (wizard, Your mail/AddSource forms, Try a few emails, Check what's
  hidden/Review step 1);
  04 learning/review screen copy (Search, Writing style, Email types, People you email, Saved
  answers, What I've learned);
  05 writing/settings screen copy (Write an email/Draft, Reply to an email/Reply components,
  suggestion picker, restore dialog, feedback/learning prompts, Settings/AI service, AI
  instructions advanced copy);
  06 final integration + model-free Windows device proof + closure.
  Slices touching shared composition (App shell/Get started and Settings/PromptEditor split) are
  sequenced first; later slices should be split further by `to-tickets` if shared components
  overlap, per the spec checklist.
- Decision references for tickets use Q38–Q50 from `docs/design-review-2026-12-17.md`.
- Manual follow-ups after closure: user visual review of the simplified app; optional plain
  language pass on the portable guide; flow-merging round only if requested.

## Closure

Closed 2026-12-17 on branch `t3/simplify-app-wording-navigation` (base `a23a998`).
Tickets 01–08 are done: implementation in `ea892c3`, `ff300fa`, `456008a`,
`f0bd6c7`, `fb33e30`, `124d686`, `982cdc1`; two-axis review fixes in
`9ea3e79`; closure proof/evidence under [`docs/device-proof/`](../../docs/device-proof/)
with the write-up in [`docs/device-proof-plain-language.md`](../../docs/device-proof-plain-language.md).
The final fast verification gate (`scripts/check.ps1 -Quiet`) passes on the
integrated branch. The real Windows Tauri/WebView2 model-free proof used
synthetic fixtures only and recorded grouped navigation, the Get started
landing and partial progression (2/5 steps done, Set up search marked next),
Add mail/import, Try a few emails, Check what's hidden approval/full run, plain
writing screens, Settings details disclosure, AI instructions, and
Troubleshooting. No live model calls were made: live Draft/Reply generation and
model-backed screens, the full "You're ready" state in the real App, real mail
accounts/exports, and further visual/product review are recorded as
unverified/manual follow-ups. Out-of-scope items remain: flow merging, Arabic
UI chrome translation, brand rename, and a plain-language rewrite of the
portable user guide.
