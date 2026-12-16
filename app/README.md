# Email Style Agent — App (Tauri 2 + React/TS + Rust)

Tickets 01–20: free-model pipe, NVIDIA NIM fallback profile, first-run Workspace
setup, the bundled Python pipeline + Diagnostics screen, App-owned prompt templates with
per-Workspace overrides plus generated compatibility artifacts in the app shell, the
2026-12-16 Mail Source expansion (tickets 01–09: eight Source Types, generalized
Source-Type-driven workflow/registry, native Windows file/folder picker with editable
path fallback, Import again with atomic replacement, optional read-only Network Sources
with per-Source Windows Credential Manager credentials, Private Zone connection profiles,
and Forget credentials), the Stage 2
parse/redaction pilot with a "Run pilot" action and safe pilot report, the native redaction
review + Checkpoint 1 pass/full run (side-by-side viewer, unknown-name candidates with
add-name re-run, Checkpoint gate, seeded ~10% thread holdout), the Stage 3 hybrid index
screen with explicit embedding-model approval, index build progress/result, and a retrieval
test box (filters, redacted exemplars + ids, assembled `<untrusted_email>` context), plus the
Reply intake screen (paste/import/drop, local redaction to Private Zone inbox + redacted
preview, injection warning, Composer analysis fields, optional clarifying question, reply type
and tone-filtered exemplars), plus the Stage 6 Draft screen (Draft Request form with auto-redacted
typed context and per-field send-as-typed toggle, top-3 weighted Variations, exactly 3 Options with
Voice Check + Fact Check badges before display, fix/recheck loop, highlighted/listed placeholders,
saved Drafts + feedback/pending.json restore, and a suggestions-picker seam for ticket 15), the Stage 6/7
Restore dialog (same-Recipient-Alias candidates with provenance, manual-fill markers, app-only real-value
preview, Windows clipboard copy behind a Clipboard trait, and Private Zone save with hard
no-Composer/no-Safe-Zone-write invariants), the Stage 7 reply drafting workflow (3 reply Options in
the incoming language or explicit override, per-question Suggestion flow, Voice/Fact/Coverage checks
with up to 2 fix rounds, reply-mode pending.json summary-only persistence, and Restore on reply
Drafts), and the
Stage 4 Analyze screen with deterministic stats dashboards
(incl. Arabic script habits), thin-data warnings, a full/quick analysis action, and separate
English/Arabic Style Profile viewers, plus the Email types screen (types × language × count ×
Variations, weights summary, avoid phrases, verbatim signature templates, and optional Composer
labeling), plus the Answer bank screen (topics × language × counts × sensitivity class, values and
provenance, Checkpoint 2 summary, LOW/MASKED class editor with private fact migration/removal, and
an optional suggestion preview). Settings shows
the default free OpenCode profile and the NVIDIA NIM
fallback profile, lets the user switch between them explicitly (persisted), stores the NIM
`nvapi-` key in Windows Credential Manager, and runs a writer-only test call through either
Provider. The first-run wizard chooses a local Workspace folder (sync-root guard + typed
override), collects Latin/Arabic display names and sending addresses, shows the auto-detected
OS, persists resumable progress in `setup_state.json`, and creates the two-zone folder
structure. Settings also edits the four prompt templates (Setup, Analysis, Draft, Reply) with
optional Workspace overrides and regenerates `AGENTS.md`, `opencode.json`, and
`.opencode/commands/*.md` from the same resolved sources.

## Run

Prerequisites on Windows:

- Node.js 22+ / npm
- Rust 1.100+ on `PATH` (`%USERPROFILE%\.cargo\bin`) with Visual Studio Build Tools (C++
  workload) and the Windows SDK for linking
- OpenCode CLI v2.5.1+ on `PATH` (or `%USERPROFILE%\.opencode\bin`), signed in with
  `opencode auth login`. No API key is entered in the App.

```powershell
cd app
npm install
npm run tauri dev
```

Build the frontend only: `npm run build` (TypeScript check + Vite build).

## Portable v1 build (Windows, no installer)

The v1 deliverable is a portable folder (no installer, no code signing; v1.1 adds
installer/signing). The folder contains the release executable, the embedded CPython
3.13.17 runtime + wheels, the pipeline scripts/tests, the user guide, and a start
script. It does not include model weights or mail data.

Build on the build machine (once per checkout, from the repository root):

```powershell
python pipeline/scripts/vendor_python.py
python pipeline/scripts/vendor_wheels.py
powershell -NoProfile -ExecutionPolicy Bypass -File app\scripts\build-portable.ps1 -Destination H:\work\email-portable\v1 -Zip
```

`build-portable.ps1` runs `npm run build` (skip with `-SkipFrontend`), runs
`cargo build --release --features tauri/custom-protocol` with the per-worktree
`CARGO_TARGET_DIR` under `H:\work\email-target\cargo\<worktree-leaf>` by default
(or an explicit `CARGO_TARGET_DIR` / `-TargetDir`);
the `tauri/custom-protocol` feature embeds the built `dist` frontend; a plain
`cargo build --release` would leave WebView2 pointing at the Vite dev URL), and
assembles the folder. Tauri's
build script copies the `pipeline` resources into the release target directory; the
script copies the exe and that resource tree into the destination, adds the start
script, copies `app/portable/README.md` as `README.md`, copies `LICENSE`,
`THIRD_PARTY_NOTICES.md`, and the LGPL/GPL license texts under `LICENSES\`, and
writes `BUILD-INFO.txt` with the build commit, exe SHA-256, and exact total size.
Pass `-Zip` (or `-ZipPath <path>`) to also produce
`email-style-agent-portable-win-x64.zip` with one top-level folder named
`email-style-agent-portable`; the script reports the zip SHA-256. The same script
is the packaging path used by local builds and CI. It refuses to overwrite a drive
root, the repository root, or the app source tree, and replaces the destination
folder. Close a running portable app before rebuilding.
`scripts/verify-portable.ps1` (run by the release workflow, or locally directly /
with `scripts/check.ps1 -WithPortable`) builds the real zip in a work directory,
extracts it, checks layout/legal files/BUILD-INFO hashes and exclusions, runs the
extracted embedded interpreter's pipeline test suite, and checks unsafe-destination
refusal.

Portable folder layout (`H:\work\email-portable\v1` in the device proof):

```
v1\
├── email-style-agent.exe        # Tauri 2 release binary (WebView2)
├── Start Email Style Agent.cmd  # small launcher (starts the exe next to it)
├── README.md                    # user guide: usage, updates, reply intake, Restore, backups, limitations
├── BUILD-INFO.txt               # build UTC time, commit, exe SHA-256, total size, embedded Python, model-weights note
├── LICENSE                      # MIT license
├── THIRD_PARTY_NOTICES.md       # third-party notices + libpff-python source link
├── LICENSES\
│   ├── LGPL-3.0-or-later.txt    # LGPL-3.0-or-later text (libpff-python)
│   └── GPL-3.0-or-later.txt     # GPL-3.0-or-later text incorporated by LGPL-3.0
└── pipeline\
    ├── run_tests.py
    ├── embedding_models.json
    ├── scripts\                 # deterministic pipeline scripts
    ├── tests\                   # pipeline tests + synthetic fixtures
    └── vendor\python\           # embedded CPython 3.13.17 + Lib\site-packages wheels
```

Run it:

```powershell
# Normal launch (no system Python needed; OpenCode CLI is only needed for the free model profile)
& "H:\work\email-portable\v1\Start Email Style Agent.cmd"
# or directly, with the model cache kept off C: (optional; the default is the app local-data folder)
$env:EMAIL_STYLE_AGENT_MODEL_CACHE = "H:\work\email-target\model-cache"
& "H:\work\email-portable\v1\email-style-agent.exe"
```

Tauri's Windows resource directory is the executable's folder, so
`pipeline::resolve_pipeline_root(Packaged, ...)` resolves to `<exe folder>\pipeline`.
Diagnostics runs `run_tests.py` and `smoke.py` through
`<portable folder>\pipeline\vendor\python\python.exe` with `PYTHONPATH`/`PYTHONHOME`
removed, so a machine without system Python (or with Python removed from `PATH`) works.
Model weights are downloaded only after approval in the Index screen into
`EMAIL_STYLE_AGENT_MODEL_CACHE` (or `%LOCALAPPDATA%\com.emailstyleagent.app\model-cache`);
the cache inside the Workspace or repository is rejected. Never commit the portable
output, `pipeline/vendor/`, `node_modules/`, `dist/`, `target/`, `*.pdb`, or model
weights; those paths are gitignored. The full v1 device proof and known limitations are
recorded in [docs/device-proof-v1.md](../docs/device-proof-v1.md).

## Test

First vendor the embedded Python bundle on the build machine (once per checkout; `pipeline/vendor/` is gitignored):

```powershell
python pipeline/scripts/vendor_python.py
python pipeline/scripts/vendor_wheels.py
```

Then:

```powershell
cd app
npm test                    # frontend Vitest UI tests (255 tests across 33 files: free/Provider profiles, Workspace setup, Diagnostics, prompts, Mail sources + Add source + picker/path fallback + Import again + Gmail/Thunderbird/MBOX/EML/IMAP/Graph Source Types, Pilot, Redaction review/Checkpoint 1, Hybrid index, Reply intake, Reply drafting + coverage, Draft + suggestion picker, Restore dialog, Analyze, Recipients, Email types, Answer bank, Suggestion feedback + Lessons)
npm run build               # tsc + vite build
cd src-tauri
cargo test                  # headless core/workflow-contract tests (26 unit + 186 contract = 212, incl. the real embedded interpreter, libpff-python PST classic/new adapters, generalized Source workflow/Import again/atomic replacement, stdlib Gmail Takeout/Thunderbird/MBOX/EML/IMAP/Graph adapters with injected fake transports and credential store, Stage 2 pilot, review/full run, hybrid index/retrieval, reply intake, Reply drafting + every-question coverage, Stage 6 Draft + checks + suggestion picker, Restore + clipboard, Stage 4 stats/Style Profiles, Recipient Categories/people notes, Email types/variations/weights/avoid/signatures, Answer Bank/history/suggestions/class editor, Pick/Edit/Final learning, and suggestion feedback + Lessons)
```

For dev runs that use the real embedding model, point the model cache outside the repository
(for example `EMAIL_STYLE_AGENT_MODEL_CACHE=H:\work\email-target\model-cache`); the app default
is a `model-cache` folder in the app local-data directory. The cache inside the Workspace or
repository is rejected before any download.

Rust tests need the MSVC linker (`link.exe`) and Windows SDK libs; if Rust is not on `PATH`
for the shell, prepend `%USERPROFILE%\.cargo\bin`. The verification/build scripts default
Cargo output to this worktree's `H:\work\email-target\cargo\<worktree-leaf>` directory;
set `CARGO_TARGET_DIR` explicitly to override it.

Rust tests need the MSVC linker (`link.exe`) and Windows SDK libs; if Rust is not on `PATH`
for the shell, prepend `%USERPROFILE%\.cargo\bin`.

## Layout

- `src-tauri/src/free_model.rs` — workflow seam: builds the writer-only invocation, parses
  OpenCode's NDJSON event stream (`step_start` / `text` / `step_finish` / `error`), maps
  failures (`opencode_missing`, `not_signed_in`, `free_limit`, `malformed_output`,
  `empty_output`, `invocation_failed`), and owns the default free profile.
- `src-tauri/src/composer.rs` — `Composer` trait, `OpenCodeComposer` real spawn, generated
  deny-all `opencode.json`, exact CLI args, PATH/shim binary resolution.
- `src-tauri/src/testing.rs` — `FakeComposer` headless harness that records every prompt and
  invocation (including model and writer-agent spec) and replays queued raw outputs.
- `src-tauri/tests/free_model_contract.rs` — workflow-seam contract tests: success, multiple
  text events, every error mapping, deny-all agent on every invocation, config/args shape.
- `src-tauri/src/workspace.rs` — Workspace setup workflow seam: sync-root guard + typed
  override, validation for names/addresses, folder creation, `setup_state.json` persistence,
  app-level settings store for the chosen Workspace path, OS detection, UTC timestamps.
- `src-tauri/src/lib.rs` — thin Tauri commands `get_free_model_profile` and `test_free_model`,
  plus Workspace setup commands `get_setup_snapshot`, `submit_workspace_location`,
  `submit_setup_names`, `submit_setup_addresses`, `complete_workspace_setup`, and Prompt
  editor commands `get_prompt_workspace`, `save_prompt_override`, `reset_prompt_override`.
  Completing or opening a Workspace regenerates its compatibility artifacts from the resolved
  prompt sources.
- `src-tauri/src/prompts.rs` — App-owned prompt defaults for Setup/Analysis/Draft/Reply,
  `{{variable}}` parsing/rendering, Workspace override persistence in
  `prompts/overrides.json`, strict key/template validation, default-vs-override resolution,
  reset, and `build_composer_invocation` (writer-only Composer invocation from the resolved
  template plus caller-supplied Safe Zone/request variables only).
- `src-tauri/src/compat_artifacts.rs` — generates `AGENTS.md`, OpenCode V2 `opencode.json`
  lockdown permissions, and the eight `.opencode/commands/*.md` stubs from the resolved prompt
  sources, with a manifest (`prompts/.generated-artifacts.json`) that preserves unrelated or
  user-modified files and reports conflicts.
- `src-tauri/tests/prompts_compat_contract.rs` — 9 workflow-seam tests: substantive structured
  defaults, resolution/persistence/reset, unknown/unsafe key and template rejection, artifact
  generation/regeneration, escape-hatch/unaffiliated/AGENTS content, lock-down rule
  evaluation with last-match-wins, user-file preservation, and Composer prompt capture with
  Private Zone sentinel files proving no private paths/values leak.
- `src/PromptEditor.tsx`, `src/PromptEditor.test.tsx`, `src/promptApi.ts`, `src/prompts.css` —
  prompt editor cards (App default vs Workspace override provenance, variables, editable
  template, save override, reset to App default, load/save/reset error states, problem and
  conflict notices, generated files summary) with Vitest UI tests.
- `src-tauri/tests/workspace_setup_contract.rs` — workflow-seam tests against temp dirs:
  fresh creation, resume at each saved step, sync-root block + override, folder structure,
  existing-file preservation, shared app settings, wire format and OS detection (13 tests).
- `src/App.tsx`, `src/App.css` — Settings shell, free profile card, "Test free model" action,
  reply/tokens/cost result, distinct error states with hints, a one-click "Switch to NVIDIA
  NIM fallback" button on the free-limit state, and a gate that shows first-run Workspace
  setup before Settings and reopens into the remembered Workspace.
- `src-tauri/src/credential_store.rs` — `CredentialStore` trait, `InMemoryCredentialStore`
  test fake, and `WindowsCredentialStore` using the Windows Credential Manager API
  (`CredWriteW` / `CredReadW` / `CredDeleteW`) with target
  `email-style-agent/nvidia-nim-api-key`. The key is never written to settings or returned to
  the frontend.
- `src-tauri/src/nim.rs` — NIM workflow seam: validates `nvapi-` keys, builds the
  OpenAI-compatible request from `ComposerInvocation::writer_only(prompt)` (same writer-only
  prompt path as the free profile), sends it over HTTPS with `ureq` (rustls), parses reply
  text + token usage, and maps 401/402/429/timeout/network/malformed responses to
  user-readable failures with hints and scrubbed details. The API key travels only in the
  `Authorization: Bearer` header; `scrub_secret` removes it from any surfaced detail.
- `src-tauri/src/provider_profiles.rs` — the two Provider profiles (free OpenCode default,
  NVIDIA NIM fallback), `FileSettingsStore` persisting only `activeProfileId` in the app
  config directory (`settings.json`), explicit validated switching, and key-saved status.
- `src-tauri/src/testing.rs` — also provides `FakeHttpTransport`, which records NIM requests
  and replays queued responses/transport errors with no network access.
- `src-tauri/tests/nim_fallback_contract.rs` — 17 NIM workflow-seam tests: success request
  shape + usage, shared writer-only prompt path, 401/402/429/timeout/network/malformed/empty/
  missing-key mappings, key non-disclosure across outcomes/errors/serialized JSON, key
  validation, credential-store save/clear, settings persistence and key-free settings file,
  profile listing, and an isolated real Windows Credential Manager round-trip test.
- `src/ProviderProfiles.tsx`, `src/useProviderProfiles.ts`, `src/ProviderProfiles.test.tsx` —
  Provider profile list/active state, explicit switching both ways, hidden-until-requested
  password key entry, NIM test call result/error rendering, one-click switch to free on
  402/429 and to NIM from the free-limit state, with Vitest UI coverage.
- `src/WorkspaceSetup.tsx`, `src/WorkspaceSetup.test.tsx`, `src/workspace.css` — wizard UI
  (location / names / addresses / review / complete, sync-root blocked state, resume banner,
  creating state, OS chip, two-zone preview).
- `src/WorkspaceStatus.tsx` — sidebar indicator for the active Workspace.
- `src/workspaceApi.ts` — small adapter around the Tauri setup commands; the UI takes a path
  input so headless tests inject paths.
- `src-tauri/src/sources.rs` — generalized Source-Type-driven workflow seam: the eight-item
  Source Type catalog (all available) with stable per-type `source_id` prefixes, Workspace Source
  registry (`data/safe/sources.json` schema v1, multiple Sources additive), the `SourceAdapter`
  trait + `SourceAdapterRegistry` dispatch, shared preview/confirmation/import/Import again/
  Forget-credentials workflow with atomic staged replacement, and Source-Type-aware error
  presentation. Production Adapters run the embedded Python `pst_adapter.py`, `eml_adapter.py`,
  `gmail_takeout_adapter.py`, `mbox_file_adapter.py`, `thunderbird_adapter.py`,
  `imap_adapter.py`, and `graph_adapter.py` (see "Mail Source expansion" below).
- `src-tauri/tests/outlook_pst_contract.rs` — 7 workflow-seam tests through the real embedded
  interpreter + libpff-python on a temporary Workspace with the synthetic PST fixture: Source Type
  catalog, add source registry/rejections, preview folder candidates/counts and PST errors,
  confirmation requirement, import counts/manifest rows with `source_id`, untouched original
  PST, classic error presentations, and second-source readiness.
- `src-tauri/tests/outlook_new_pst_contract.rs` — 5 workflow-seam tests for the new Outlook Source
  Type and generalized workflow: catalog order/availability/prefixes, `src_outlook_new_NNNN`
  ids and schema v1, preview counts, shared safe errors, confirmation gating, import
  artifacts/manifest with `source_id`, untouched original PST, and timeout/malformed mappings.
- `src/MailSources.tsx`, `src/AddSource.tsx`, `src/OutlookPstForm.tsx`, `src/sourceTypeFlows.tsx`,
  `src/SourceErrorAlert.tsx`, `src/SourcePathField.tsx`, `src/sourceApi.ts`, `src/sourcePicker.ts`,
  `src/MailSources.test.tsx`, `src/sources.css` — Mail sources list (status, stable id, counts,
  paths) and generalized Add source flow with pluggable Source-Type form slots (classic and new
  Outlook export instructions + label/path form with native picker/path fallback, PST preview
  with folder candidate counts, explicit confirmation checkbox, import result with
  imported/skipped/dropped counts and reasons, error states) with Vitest UI tests.
- `src-tauri/src/pilot.rs` — Stage 2 pilot workflow seam: verifies the bundle, checks for
  imported `.eml` files, gates on the pipeline test suite, runs `pipeline/scripts/run_pilot.py`
  through the embedded interpreter, parses the safe JSON report (counts per language, date
  range, drop reasons, injection-flagged count, zero-hit audit, 10 redacted samples, private
  paths), and maps domain/timeout/malformed/audit errors to clear failure states. Never reads
  or returns raw mail.
- `src-tauri/tests/stage2_pilot_contract.rs` — 4 workflow-seam tests through the real embedded
  interpreter + synthetic Stage 2 `.eml` fixtures on a temporary Workspace: full report and
  zero-hit audit, limit/seed/sample cap, no-emails/missing-workspace/missing-bundle errors,
  and residual Safe Zone leak blocking the pilot with AuditHits and no leaked value.
- `src-tauri/src/review.rs` — Stage 2 native review + Checkpoint 1 workflow seam: loads the
  in-app review snapshot (private raw-vs-redacted email pairs, unknown-name candidates, names
  map, pilot summary, latest audit/redaction state, full-run report, checkpoint record), validates
  and appends names/aliases to the private names map then re-runs redaction + audit, enforces the
  approval gate (fresh pipeline test suite green and Safe Zone audit 0 hits), runs
  `pipeline/scripts/run_full.py` with a recorded seed, and writes `profile/checkpoint1.json`.
  Review content stays in-app only: never written to the Safe Zone or placed in a Composer prompt.
- `src-tauri/tests/stage2_review_contract.rs` — 4 workflow-seam tests through the real embedded
  interpreter + synthetic Stage 2 `.eml` fixtures on temporary Workspaces: side-by-side snapshot
  with sentinel private values proving no Safe Zone/Composer prompt leak, name-map add + re-run
  clearing candidates with stable placeholders and 0-hit audit, approval running the full run with
  deterministic seeded holdout and recording Checkpoint 1, and gate blocks for audit hits,
  failing pipeline tests, missing pilot/mail/workspace/bundle.
- `src/RedactionReview.tsx`, `src/SideBySideReview.tsx`, `src/CandidateReview.tsx`,
  `src/CheckpointPanel.tsx`, `src/reviewApi.ts`, `src/RedactionReview.test.tsx`, `src/review.css`
  — sidebar "Redaction review" screen: in-app raw-vs-redacted viewer, unknown-name candidates with
  add-name/alias and re-run controls, and the Checkpoint 1 summary + Checkpoint panel (counts,
  languages, date range, drop reasons, injection count, audit, Diagnostics test result, gate
  blockers, full-run/holdout counts) with Vitest UI tests.
- `src/PilotReport.tsx`, `src/pilotApi.ts`, `src/PilotReport.test.tsx`, `src/pilot.css` —
  sidebar "Pilot" screen with a "Run pilot" action (~50 random imported emails), aggregate
  report (counts per language, date range, drop reasons, injection-flagged count, tests
  passed, audit 0 hits), up to 10 random redacted samples rendered with RTL support, Private
  Zone review-file paths, loading/disabled state, and clear failure/request-error states,
  with Vitest UI tests.

## Free-model pipe and writer-only agent

For each call the core generates an isolated temp directory containing `opencode.json`:

```json
{
  "agents": {
    "email-writer": {
      "description": "Writer-only agent for Email Style Agent: return text only, never call tools.",
      "mode": "primary",
      "permissions": [{ "action": "*", "resource": "*", "effect": "deny" }]
    }
  }
}
```

and spawns that directory as the CLI working directory:

```
opencode run --format json --model opencode/deepseek-v4.1-flash-free
  --agent email-writer --archived -- "Reply with exactly: OK"
```

No API key, credential entry, or direct provider HTTP exists on this path: the free path makes
no HTTP call, uses no frontend `fetch`, and has no credential fields (the ticket 04 fallback
adds a separate direct-HTTPS client and credential store for NVIDIA NIM only).

### What was verified with OpenCode v2.5.1 (2026-12-15)

- `npm run tauri dev` launched the app window (`Email Style Agent`) on Windows; Settings
  displayed the default free OpenCode profile and the "Test free model" action. Invoking the
  action in the running app drove the real Tauri command → `OpenCodeComposer` → OpenCode CLI
  and rendered the live `provider.free-limit` failure state with the switch-to-fallback hint
  (the free tier limit was active during this session).
- Project config discovery + `--agent` binding: in a directory containing the generated
  `opencode.json`, `opencode debug agents` lists `email-writer`; its permissions are the base
  policy followed by the final `{action:"*", resource:"*", effect:"deny"}` rule (OpenCode uses
  the last matching rule, so every action is denied).
- `opencode run --agent <unknown>` returns a `{"type":"error","error":{"type":"unknown",
  "message":"Agent not found: ..."}}` event, while `--agent email-writer` is accepted and
  proceeds to the provider call, confirming the flag binds to the generated agent.
- A live `--agent email-writer` attempt on 2026-12-15 hit the free tier limit and emitted the
  real NDJSON error event (`{"type":"error","error":{"type":"provider.free-limit",...,
  "status":429,...}}`); that captured event is the `FREE_LIMIT_STREAM` fixture in the contract
  tests. The free model reply path (`step_start` / `text` / `step_finish` with `cost: 0`) was
  verified live in the 2026-12-14 research (see `PLAN.md` section 6); a fresh live success
  through the agent could not be re-run during this session because the free quota was
  exhausted, so the success and not-signed-in mappings are covered by headless contract tests
  with representative/captured event streams rather than a new live reply call.
- `opencode debug agents` shows the agent's effective permissions include the final wildcard
  `deny`; contract tests assert the generated config and command args on every invocation, and
  the event parser only surfaces text/usage (tool events are never consumed).

## Workspace setup (ticket 02)

- The App saves the chosen Workspace path in its app-level config folder
  (`app_config_dir()/settings.json`). On startup `get_setup_snapshot` reads that file and
  `profile/setup_state.json`; incomplete setup resumes at the saved stage, completed setup
  opens Settings with the active Workspace shown in the sidebar.
- Sync-root guard blocks paths inside OneDrive, Dropbox, Google Drive (folder names or
  environment roots) and UNC/network paths (`\\server\share`, `//server/share`,
  `\\?\UNC\...`) before creating anything. The only override is typing `USE SYNC FOLDER`
  (trimmed, case-insensitive); the override is recorded in `setup_state.json` and survives
  resume. Mapped network drive letters are not detected by the lexical guard.
- Completing setup creates `data/private/{raw,eml,maps,inbox,restored,review,edits}`,
  `data/private/facts.json` (only if absent), `data/safe/`, `profile/`, `drafts/`,
  `feedback/`, `tests/`, `prompts/`. It does not read mail. The `workspace::complete_setup`
  seam stays file-layout only; the Tauri `complete_workspace_setup` / `get_setup_snapshot`
  adapters call the Prompt workflow to generate/regenerate `AGENTS.md`, `opencode.json`, and
  `.opencode/commands/` (ticket 05).
- Folder selection uses a path input behind `workspaceApi.ts` (no native dialog plugin added).
- App settings (`settings.json`) hold both `workspacePath` and `activeProfileId`; both writers
  merge into the existing JSON object so switching Provider never forgets the Workspace path
  and choosing a Workspace never forgets the active Provider.

## NVIDIA NIM fallback profile (ticket 04)

- **Switching:** Settings lists free OpenCode (default) and NVIDIA NIM fallback. Switching
  uses explicit "Use …" buttons, is validated in Rust, and persists `activeProfileId` in
  app settings (`%APPDATA%\com.emailstyleagent.app\settings.json` via Tauri's app config dir);
  no key material ever goes there.
- **Key handling:** The user pastes an `nvapi-` key into a password field (revealed only when
  clicking "Add API key"/"Replace API key", so the default free view has no credential input).
  The key is validated, trimmed, stored in Windows Credential Manager, and cleared from the
  field after the attempt. The UI afterwards shows only "saved" status; the key is never
  re-displayed, logged, returned by commands, or written to Workspace/settings files.
- **Test call:** `test_nim_model` runs the blocking HTTPS request off the UI thread:
  `POST https://integrate.api.nvidia.com/v1/chat/completions` with model
  `deepseek-ai/deepseek-v4.1-flash`, a writer-only system message + the same
  `FREE_MODEL_TEST_PROMPT` used by the free test, and `stream: false`. The UI shows reply text,
  input/output token usage, the NIM cost note (free trial credits; no per-call dollar cost is
  reported), model, and endpoint.
- **Failure mapping:** 401 → auth failure with replace-key hint; 402 → credits exhausted with
  one-click switch-to-free hint/button; 429 → rate limit with one-click switch-to-free
  hint/button; timeout/network/malformed/empty/other HTTP status → distinct clear states.
  Error details from response bodies or transport messages are scrubbed of the key before
  display.
- **Verification:** All NIM workflow tests use `FakeHttpTransport` (no real network asserted).
  The real Windows Credential Manager save/load/delete round-trip test runs against an isolated
  test target on this Windows machine. A live NIM HTTP call with a real `nvapi-` key was not
  run (no key was available in this session); the HTTPS transport compiles and is covered by
  request-shape contract tests only. The free profile's live OpenCode limits/results are
  unchanged from ticket 01.

## Bundled Python pipeline + Diagnostics (ticket 03)

- **Vendor setup (build time only):** from the repo root run
  `python pipeline/scripts/vendor_python.py` then `python pipeline/scripts/vendor_wheels.py`
  (see `pipeline/README.md`). The first script downloads the official CPython 3.13.17 Windows
  embeddable x64 zip from python.org into the gitignored `pipeline/vendor/python/`, verifies its
  SHA-256, enables `Lib/site-packages` + `import site` in `python313._pth`, and creates the
  site-packages folder. The second installs active `pipeline/requirements.txt` wheels into the
  vendored site-packages with build-machine `pip --target`, verifies each `# import: <module>`
  annotation with the bundled interpreter, and writes `.vendor-manifest.json` (currently no
  third-party wheels are required; later tickets add `libpff-python`, `numpy`, `fastembed`).
  The App never runs pip or requires network access at runtime.
- **Verified bundle:** CPython 3.13.17 runs with SQLite 3.50.4 and FTS5 working; `_pth`
  includes the vendored site-packages; ~21.6 MiB extracted interpreter (plus ~11.4 MiB cached
  zip under `pipeline/vendor/.cache`). The wheel-install path was exercised with a temporary
  `packaging==25.0` requirement and then reset to the empty default manifest.
- **Python pipeline:** `pipeline/scripts/safe_print.py` provides `safe_print`, `format_failure`
  and `run_safely(main)` — failures print only `<ErrorClass> at <file>:<line>` to stderr and
  never exception messages or private data. `pipeline/scripts/smoke.py` checks sqlite3/FTS5 with
  an in-memory insert + MATCH, writes/reads/removes a probe file in the Workspace's
  `data/safe/`, and echoes an stdin nonce. `pipeline/run_tests.py` is the stdlib runner with
  safe output and a `PIPELINE_RESULT {...}` summary line (20 starter tests covering safe_print
  no-leak behavior, smoke roundtrips, runner counts, and vendor parsing/import verification).
- **Rust workflow seam:** `src-tauri/src/pipeline.rs` resolves the pipeline root (dev repo
  `pipeline/` vs packaged `<resource dir>/pipeline`), verifies interpreter/`_pth`/manifest/
  required wheels/scripts before running, then invokes `run_tests.py` and `smoke.py` by
  absolute path via `std::process::Command` (no shell, piped stdio, timeouts, UTF-8/isolated
  env) and parses their output. `src-tauri/build.rs` fails compilation clearly if the vendored
  bundle or a declared required wheel is missing; `src-tauri/tauri.conf.json` bundles
  `pipeline/` scripts/tests/vendor as resources for packaged builds.
- **Tauri commands / UI:** `get_pipeline_bundle` and `run_pipeline_diagnostics` are thin
  commands. `src/Diagnostics.tsx` (with `usePipelineDiagnostics.ts`, `pipelineApi.ts`,
  `diagnostics.css`) is reachable from the sidebar Diagnostics nav item and shows bundle
  ready/missing, test passed/failed/skipped counts, exit status, failed test ids, and the smoke
  roundtrip (Python/SQLite versions, FTS5, Workspace/nonce roundtrips).
- **Tests:** `src-tauri/tests/pipeline_diagnostics_contract.rs` (9 tests) runs the real bundled
  interpreter against a temporary Workspace, covers MissingBundle/pth/required-wheel rejection,
  dev/packaged path resolution, fail-count parsing, and safe smoke error lines.
  `src/Diagnostics.test.tsx` (7 Vitest tests) covers pass counts, fail counts/ids, running
  state, missing bundle, command failure, smoke failure, and sidebar navigation. A live
  packaged (`tauri build`) run-through and packaged resource path were not exercised here;
  resource bundling is configured and the path resolver is unit-tested.

## Prompts and compatibility artifacts (ticket 05)

- **Prompt sources:** Four App-owned defaults (`setup`, `analysis`, `draft`, `reply`) live in
  `src-tauri/src/prompts.rs`, each with Role/Inputs/Rules/Output format sections and
  `{{variable}}` placeholders. There are no placeholder-only defaults. Resolution picks a
  Workspace override from `prompts/overrides.json` or the App default; the resolved template
  and provenance (`app_default` / `workspace_override`) are what the Prompt editor displays
  and what `build_composer_invocation` feeds to the Composer. `render_template` errors on
  missing variables; variables come from the caller (Safe Zone context/request text only),
  and `prompts.rs` never reads Private Zone files or injects Workspace files.
- **Override validation:** Only the four known prompt keys are accepted. Unknown keys
  (`friday`, `Draft`, `suggest`) and unsafe/path-like keys (`../AGENTS.md`,
  `data/private/facts`, `draft/sub`, surrounding whitespace, empty) are rejected before any
  write. Empty/whitespace templates, NUL characters, and templates over 50,000 characters
  are rejected. A hand-edited overrides file with an unknown/unsafe key is rejected on read;
  the editor reports the problem, falls back to App defaults in the view, and never
  overwrites the broken file. Saving merges with other existing overrides; reset removes only
  that key and restores the App default.
- **Generated files:** `load_prompt_workspace`, `save_prompt_override`, and
  `reset_prompt_override` regenerate:
  - `AGENTS.md` — lean (<150 lines) generated guide with folder map, two-zone/no-leak rules,
    command list, prompt source provenance/digests, provider/feedback notes, the
    "Built on OpenCode (MIT); unaffiliated with the OpenCode team." note, and the explicit
    statement that the TUI entry is a compatibility escape hatch, not a supported parity
    path.
  - `opencode.json` — OpenCode V2 `permissions` array (ordered last-match-wins): `read`
    allows Safe Zone/profile but denies `data/private/**`, `*.env`, `*.env.*`, and
    `scripts/restore.py`, `scripts/suggest_local.py`, `scripts/export_eml.py`; `edit` asks by
    default (scripts, `opencode.json`, `AGENTS.md` stay on ask) and allows
    `profile/**`, `feedback/**`, `drafts/**`; `shell` asks by default, allows
    `python scripts/*`, and denies the three private-only helper scripts plus `curl`/`wget`/
    `ssh`/`scp`/`nc`/`rm -rf`/`git push`; `webfetch`/`websearch` ask;
    `external_directory` denies; `question` allows. The generated config shape was parsed by
    the installed OpenCode v2.5.1 (`opencode debug agents` merged the generated permission
    rules); the App's own Composer still uses its separate temp-dir deny-all writer agent.
  - `.opencode/commands/{setup,draft,reply,suggest,refresh,unlearn,profile,export}.md` —
    compatibility stubs with `description` frontmatter, the escape-hatch statement, prompt
    source provenance/digests, and embedded resolved templates for setup/draft/reply.
    `reply.md` uses a fixed shell block that runs `python scripts/redact_incoming.py`, with
    `$ARGUMENTS` only outside the block; no command puts `$ARGUMENTS` inside a shell block.
- **User-file safety:** `prompts/.generated-artifacts.json` records content hashes of files
  the App wrote. Regeneration updates/leaves unchanged those files, but preserves and reports
  as conflicts any pre-existing unrelated file or user-modified generated file (including
  `AGENTS.md`/`opencode.json`); unrelated files elsewhere in `.opencode/commands/` and
  `prompts/` are never touched.
- **Verification:** Rust workflow-seam tests (9 contract tests) and Vitest UI tests (8 tests)
  pass, plus TypeScript/Vite build. Prompt capture uses `FakeComposer` with Private Zone
  sentinel files present to confirm only the resolved template plus supplied Safe Zone/request
  text reach the Composer. A live desktop run-through of the Prompt editor was not performed
  in this session; the Tauri commands are thin wrappers over the tested workflow functions.
  TUI parity is explicitly out of scope (compatibility escape hatch only).

## Outlook PST sources (ticket 06, generalized in ticket 02; expanded 2026-12-16)

- **Add source flow:** the sidebar "Mail sources" section lists registered Sources and opens the
  "Add source" flow. The catalog now lists all eight Source Types in agreed order, all available:
  Outlook (classic desktop), Outlook (new for Windows), Gmail / Google Workspace, MBOX file, EML
  files, Thunderbird, IMAP (read-only), and Microsoft 365 / Outlook.com (read-only). All eight
  tiles are available; adding a Source records its type, label, created timestamp, and a
  stable per-type `source_id` (`src_outlook_0001` for classic, `src_outlook_new_0001` for new
  Outlook, `src_gmail_0001`, `src_mbox_0001`, `src_eml_0001`, `src_thunderbird_0001`,
  `src_imap_0001`, `src_graph_0001`) in the Safe Zone at `data/safe/sources.json` (schema version
  1). This store carries metadata only — no mail content or addresses.
- **Preview and confirmation:** the Tauri command `preview_source` dispatches by Source Type
  through `SourceAdapterRegistry`, validates the chosen input (`.pst` path, EML folder/zip, Gmail
  Takeout paths, Thunderbird profile/folder/mbox, MBOX paths, or IMAP/Graph connection options), and
  runs `preview` through the embedded Python interpreter. The UI shows every non-empty folder/file
  with total and From-match counts, marks Sent candidates, lists other candidates as not imported,
  and requires ticking an explicit confirmation checkbox before "Confirm and import" enables.
  Import rejects selections that are empty, unknown, or not Sent candidates (no silent import of
  Inbox/Archive). Preview never creates a Source, writes `.eml` files, or persists credentials.
- **Conversion:** `add_source` registers the Source after confirmation, then `import_source`
  dispatches by the stored Source Type and runs the Python Adapter which reads the configured
  sending addresses from `profile/setup_state.json`, filters Sent candidates' messages by
  case-insensitive From match, and writes plain `.eml` files to a workflow-owned staging directory
  that is atomically swapped into `data/private/eml/<source_id>/msg-0001.eml` ... plus
  `import_manifest.jsonl`. Every manifest row carries `"source_id"` plus safe fields (`eml_file`,
  `folder`, `status`, `reason`). Original exports/profiles are read-only and never modified. The UI
  reports imported/skipped/dropped counts with reason breakdowns and updates the Sources list; the
  Source record stores counts, folders, and relative eml/manifest paths. `reimport_source` performs
  Import again under the same `source_id` with atomic replacement and rollback on failure.
- **Adapter contract:** `SourceAdapter` in `sources.rs` is the Source-Type-driven seam
  (`source_types`, `prepare_preview`, `prepare_import`, `preview`, `import`), with
  `SourceAdapterRegistry` dispatching Source Types to Adapters. `PstSourceAdapter` serves both
  Outlook Source Types; `EmlSourceAdapter`, `GmailTakeoutSourceAdapter`, `ThunderbirdSourceAdapter`,
  `MboxFileSourceAdapter`, `ImapSourceAdapter`, and `GraphSourceAdapter` serve the other six. Each
  Adapter only needs to produce the same `.eml` layout + manifest rows with its `source_id`;
  downstream stages and the Workspace schema do not change. The frontend mirrors this with
  pluggable Source-Type form slots in `sourceTypeFlows.tsx` shared by `AddSource.tsx`.
- **Library decision:** `libpff-python` 20261030 (LGPL-3.0-or-later, alpha) is vendored into the
  embedded Python bundle (`pipeline/requirements.txt`, verified with
  `vendor_wheels.py --check` and `import pypff`). It successfully reconstructed faithful `.eml`
  files from the synthetic PST fixture (original transport headers, plain + HTML alternatives,
  text and binary attachments, Arabic UTF-8 bodies, malformed/empty PST errors), so the
  evaluated fallback (MIT Rust `outlook-pst` reader) was not needed. Fixture generation used
  pstsmith 0.1.2 (MIT) at build time only; no Outlook or real user PST data is involved. The new
  mail Adapters use Python standard-library modules only — no new wheels or notices.
- **Verification:** pipeline tests (current total 280; see "Mail Source expansion" below),
  Rust workflow-seam contract tests (7 classic + 5 new Outlook/generalized tests through the real
  embedded interpreter and 50 further mail-expansion contract tests), Vitest UI tests, `npm run
  build`, and the full `cargo test` suite pass. A live desktop click-through, a real
  Outlook-exported PST, and a real new-Outlook `.pst` export were not exercised in this session;
  adapter parsing was validated against the committed synthetic PST fixture only.
  Folder candidate detection is name-based (Sent Items / Sent / Sent Mail / Sent Messages and
  common locale names) and shown to the user for confirmation; a PST with an unusual localized
  Sent folder name would list no candidate. New Outlook's export is mail-only (no calendar or
  contacts).

## Stage 2 pilot (ticket 07)

- **Pipeline scripts:** `pipeline/scripts/parse.py` (sanitize, visible HTML text, invisible/tag/
  bidi stripping, encoding repair, English + Arabic/Outlook quoted-history stripping, recurring
  signature/footer/disclaimer stripping, greeting/sign-off fields, script-ratio language, auto/
  OOO/calendar/bounce/under-10-word/duplicate/injection drops), `injection_scan.py`,
  `redact.py` (thread-consistent numbered placeholders for emails, phones, URLs, mod-97 IBAN,
  Luhn cards, 9–14 digit IDs, amounts, en/ar absolute dates, names/own `<ME>`, orgs from
  domains/signatures; secret-sentence removal; relative date/duration preservation; private
  maps/names.txt/candidates), `redact_audit.py` (Safe Zone residual scan must report 0 hits;
  writes private `side_by_side.html`), and `run_pilot.py` (pilot report + saved
  `data/safe/stats/pilot_report.json`). All use `safe_print.run_safely` and print only safe
  counts/ids/paths/redacted text.
- **Run pilot seam:** `run_pilot` in `pilot.rs` verifies the bundle, requires a valid Workspace
  with imported `.eml` files, runs the pipeline test suite first (fails with `tests_failed`
  before any pilot run), then runs `run_pilot.py --workspace ... --limit 50 --samples 10` with
  a random seed. It returns only the safe report and 10 redacted samples; raw mail stays in the
  Private Zone. Side-by-side review and unknown-name candidates are written to
  `data/private/review/` for the user (native review screens are ticket 08).
- **Error states:** `no_emails`, `workspace_missing`, `missing_bundle`, `setup_missing`,
  `setup_invalid`, `tests_failed`, `audit_hits` (with count only, no leaked value), `timeout`,
  `malformed_output`, and `invocation_failed` each map to a distinct title/message/hint.
- **Verification:** 56 pipeline tests (27 new Stage 2 synthetic-fixture tests), 5 Rust pilot
  unit tests + 4 real-bundle workflow-seam contract tests, 5 new Vitest UI tests (62 total),
  `npm run build`, and the full `cargo test` suite pass. A live desktop click-through was not
  performed; the workflow seam, embedded interpreter, and UI are covered by tests. The pilot
  ignores structured metadata date/aggregate files in the Safe Zone audit (`sources.json`,
  `stats/pilot_report.json`) and scans all other Safe Zone text/mail records.

## Stage 2 native review and full run (ticket 08)

- **Full-run pipeline:** `pipeline/scripts/run_full.py` parses and redacts ALL imported `.eml`
  files across every Source (`data/private/eml/<source_id>/`), chooses ~10% of threads with a
  recorded seed (`--seed`; deterministic for the same seed, at least one learning thread kept),
  writes learning records to `data/safe/emails_redacted.jsonl`, holdout records to
  `data/safe/holdout_redacted.jsonl`, raw holdout records to
  `data/private/holdout_raw.jsonl`, aggregate stats to
  `data/safe/stats/full_run_report.json`, and audits both Safe Zone datasets (must report 0
  hits). Placeholder numbering is shared across both datasets and stable across runs through the
  private placeholder map. `redact_audit.py` ignores aggregate `stats/` metadata (and
  `sources.json`) while scanning both redacted datasets, writes the full private side-by-side
  file (learning + holdout), and persists aggregate audit counts in
  `data/private/review/audit_result.json`.
- **Name-map update re-run:** the unknown-name candidates screen lists
  `data/private/review/unredacted_candidates.txt` for in-app review. Adding a name/alias appends
  it to `data/private/maps/names.txt` and re-runs `redact.py` + `redact_audit.py` through the
  embedded interpreter. The candidate clears from the list, placeholders stay consistent via the
  existing placeholder map, and the audit result refreshes (must be 0 hits before approval).
- **Checkpoint gate:** the Checkpoint 1 panel shows the pilot summary (kept/selected counts,
  language counts, date range, drop reasons, injection-flagged count, placeholders/candidates),
  the latest audit result, and the Diagnostics pipeline test result (run from the checkpoint or
  loaded from the snapshot; pass/fail/skipped/total and failed ids are visible). "Pass Checkpoint
  1 and run full pipeline" is disabled unless tests are green (0 failed, passed > 0) AND audit
  hits are 0 AND the checkpoint has not already passed. The Rust workflow re-runs the test suite,
  re-audits the Safe Zone, runs the full pipeline with a recorded seed, and records the
  Checkpoint 1 outcome in `profile/checkpoint1.json`. After the Checkpoint passes, name-map
  edits/re-runs/re-passing are refused (`already_approved` wire status retained).
- **Native review screens / Tauri commands:** `get_redaction_review` (in-app snapshot),
  `add_private_name` (add + re-run), `rerun_redaction`, and `approve_checkpoint1` are thin
  wrappers over `review::*` workflow functions. Raw review data is read from the Private Zone
  only to display it in-app; it is never written to the Safe Zone and never enters a Composer
  prompt (contract tests capture a real `FakeComposer` prompt and assert sentinel private values
  never appear, while they do appear in the raw review column).
- **Verification:** 63 pipeline tests (7 new full-run/holdout/name-add tests), 4 new Rust
  workflow-seam contract tests (plus the existing 12 unit + 70 contract tests), 9 new Vitest UI
  tests (71 total), `npm run build`, and the full `cargo test` suite pass. A live desktop
  click-through was not performed in this session; the workflow seam, embedded interpreter, and
  UI are covered by tests. Holdout selection holds out at least one thread when there are at
  least two threads, so very small Workspaces hold out more than 10% by count (~10% target).

## Hybrid index + retrieval + embedding approval (ticket 09)

- **Index screen:** the sidebar "Index" item opens `src/IndexScreen.tsx` (with
  `src/indexApi.ts`, `src/index.css`). It shows the embedding approval state, the approval
  dialog/cards, the Build index action with live progress (`get_index_snapshot`,
  `approve_embedding_model`, `refuse_embedding_model`, `build_index`, `retrieve_index` Tauri
  commands in `lib.rs`, all thin wrappers over `src-tauri/src/index.rs` workflow functions),
  build result/error states, and the retrieval test box.
- **Approval dialog:** before any download the dialog shows the preferred model name, download
  size (e.g. 112.8 MiB weights / 129.1 MiB total, exact bytes), license, SHA-256 checksum, source
  repo/revision/file, and the automatic fallback model's name/size/license/checksum, plus the
  external model cache path. The user must click "Approve and download model" or "Refuse
  embeddings"; the download only starts after approval. Approval runs
  `pipeline/scripts/embedding_models.py prepare` through the embedded interpreter (custom
  `intfloat/multilingual-e5-small` int8 ONNX via fastembed `add_custom_model`, falling back to
  built-in `paraphrase-multilingual-MiniLM-L12-v2`), streams progress JSON lines as Tauri
  `index-progress` events, verifies pinned file sizes/SHA-256, and records the selected model in
  `profile/embeddings.json` (`choice: "approved"`, `selectedModelId`, `fallbackUsed`,
  `decidedAt`, `cacheDir`). Failures map to clear error states and leave retry/refuse available.
- **Refusal:** writes `profile/embeddings.json` with `choice: "refused"`, timestamp, and cache
  dir; no model is downloaded. The screen explains embeddings are declined and keeps "Build
  index" usable: the Rust workflow builds a keyword-only (BM25) index, and retrieval still works
  with `vectorUsed: false` (semantic search off). An undecided Workspace likewise builds
  keyword-only and never downloads during build; an approved choice whose cache files are
  missing fails the build with `model_not_downloaded` (hint to re-approve/download or refuse).
- **Model cache:** resolved by `EMAIL_STYLE_AGENT_MODEL_CACHE` (dev:
  `H:\work\email-target\model-cache`) or the app local-data `model-cache` folder. The workflow
  rejects a cache inside the Workspace or repository/pipeline tree (`cache_dir_invalid`) before
  starting any download; tests use temp cache dirs outside the repo.
- **Build/progress/result:** `build_index` streams progress events (`loading`, `embedding` with
  `done/total`, `writing`) to the UI progress bar/status, then returns the safe report counts
  (total/learning/holdout, FTS rows, embedding rows, embedder id/dims/keyword-only, builtAt) and
  refreshes the snapshot (index path `data/safe/index.sqlite`, aggregate sidecar
  `data/safe/stats/index_meta.json`). The pipeline only reads Safe Zone redacted datasets and
  never includes Private Zone content.
- **Retrieval test:** filters for language (`en`/`ar`/`mixed`), type, recipient, query, and k;
  results show the counts (candidates/BM25/vector/selected), vector on/off status, token usage vs
  budget, and each redacted exemplar with id, metadata, BM25/vector ranks, RRF/recency/source/
  final scores, RTL-aware fields, approved-draft badge, and the assembled context in
  `<untrusted_email id="...">` wrappers. Holdout rows are always excluded. Empty results and
  pipeline/command failure states are shown clearly.
- **Rust workflow seam tests:** `src-tauri/tests/hybrid_index_contract.rs` (5 tests) uses a temp
  Workspace, the real embedded interpreter in deterministic fake-embedder mode, and Private Zone
  sentinel values to assert: snapshot model facts and undecided state; full build + retrieval
  with hard language/type/recipient filters, holdout exclusion, ranks/weights, 40% approved-draft
  cap, token budget, `<untrusted_email>` wrapping, progress events, and no Private Zone sentinel
  in the assembled context, results, Safe Zone, or index bytes; refusal recording + keyword-only
  build/retrieval; cache-location rejection and build-never-downloads (`model_not_downloaded`);
  and clear error states (`workspace_missing`, `no_emails`, `index_missing`, `invalid_language`,
  `invalid_query`, `missing_bundle`). No network/model download is used in tests.
- **Vitest UI tests:** `src/IndexScreen.test.tsx` (10 tests) covers the approval dialog facts and
  no-download-before-approval, approval progress + ready/fallback state, approval failure and
  snapshot refresh, refusal + keyword-only build, build progress/result/failure/request error,
  retrieval filters + exemplars/ids/context, empty/keyword-only/failure/request errors, load
  error retry, and sidebar navigation.
- **Verification:** pipeline tests 88 total (25 new hybrid tests), Rust 12 unit + 79 contract
  tests (5 new), Vitest 81 tests (10 new), and `npm run build` pass. A live desktop click-through
  of the Index screen was not performed in this session; the workflow seam, embedded interpreter,
  and UI are covered by tests. The real-model smoke was run manually via
  `pipeline/scripts/embedding_smoke.py` against `H:\work\email-target\model-cache`: the custom
  e5-small int8 model loaded and was selected (no fallback), scoring 6/6 top-1 (MRR 1.0) on
  synthetic en/ar/mixed queries; the built-in MiniLM fallback loaded and scored 5/6 top-1
  (MRR 0.9167). Tiny synthetic query set — indicative only.

## Stats + Style Profiles (ticket 10)

- **Analyze screen:** the sidebar "Analyze" item opens `src/AnalysisScreen.tsx` (with
  `src/analysisApi.ts`, `src/analysis.css`). It provides a Full (~150 emails/language)
  or Quick provisional (~40 emails/language) run with an optional reproducible seed
  (`get_analysis_snapshot`, `run_analysis` Tauri commands in `lib.rs`, thin wrappers over
  `src-tauri/src/analysis.rs`), a per-language stats dashboard (counts, date range, word/
  paragraph percentiles, greeting/sign-off frequencies, question rate, punctuation/emoji,
  recency-weighted aggregates, small-sample noise warnings, Arabic script habits), thin-data
  warnings, error/empty/loading states, and separate English/Arabic Style Profile viewers
  (RTL `dir="auto"` rendering, provisional/thin badges, too-thin defaults + feedback path).
- **Deterministic stats + sampling:** `pipeline/scripts/stats.py` writes only aggregates to
  `data/safe/stats/stats.json` and seeded single-language redacted samples to
  `data/safe/samples/{en,ar}.jsonl`. Holdout and Private Zone files are never read. Thin
  thresholds: `<150` emails = thin (weaker profile, rely on retrieval + explicit rules,
  suggest more samples); `<40` = too thin (no full profile; sensible defaults + feedback
  learning, no Composer call for that language).
- **Style Profiles via the Composer:** `analysis.rs` renders the resolved Analysis prompt
  (`prompts.rs` App default or Workspace override) separately per language with that
  language's aggregates and `<untrusted_email>`-wrapped redacted sample only, calls the
  writer-only Composer, validates the reply, and writes `profile/style_en.md` /
  `profile/style_ar.md` plus `profile/analysis_state.json`. Profiles require tone,
  formality, directness, greetings, sign-offs, openers/closers, politeness formulas,
  hedging, recurring phrases, phrases avoided (each with short redacted examples), and for
  Arabic a `Register by recipient category` section naming MSA / Egyptian colloquial /
  mixed with a confidence label. Certainty claims (e.g. "definitely Egyptian") are rejected;
  missing confidence labels get a deterministic `(confidence: low)` label. Quick profiles
  are marked provisional in the file, state, and UI.
- **Rust workflow-seam tests:** `src-tauri/tests/analysis_contract.rs` (5 tests) uses temp
  Workspaces, the real embedded interpreter, synthetic Safe Zone fixtures, FakeComposer,
  and Private Zone sentinels. It asserts captured English/Arabic prompts contain only the
  chosen language's sample and no other-language or Private Zone content, stats-journal
  aggregate-only output, profile sections/Arabic register confidence/certainty rejection,
  quick/provisional and too-thin skip behavior, Workspace Analysis prompt overrides, and
  clear error states (`missing_bundle`, `workspace_missing`, `no_emails`, composer
  failures, invalid profiles, empty/corrupt snapshot).
- **Vitest UI tests:** `src/AnalysisScreen.test.tsx` (8 tests) covers the empty state +
  full run, quick/seed provisional run, dashboard details/noise warnings/Arabic habits,
  too-thin defaults/feedback path, failure/request errors, load-error retry, running
  disabled state, and sidebar navigation.
- **Verification:** pipeline tests 107 total after merging ticket 17 (8 new for ticket 10),
  Rust 16 unit + 90 contract tests (5 new), Vitest 95 tests (8 new), and `npm run build`
  pass. A live desktop click-through and live Composer Style Profile generation were not
  performed in this session; the workflow seam, embedded interpreter, and UI are covered by
  tests with FakeComposer.

## Recipient categories + people notes (ticket 11)

- **Workflow seam (`src-tauri/src/recipients.rs`):**
  `get_recipients_snapshot` reads Safe Zone profile files only
  (`profile/recipients_state.json`, `profile/recipients.md`,
  `profile/people.json`) and joins per-alias people notes; `run_recipients_inference`
  runs `recipients.py --action infer` then `people.py` through the embedded
  interpreter; `confirm_recipient_category`, `rename_recipient_category`, and
  `assign_recipient_category` wrap the persistent state actions (rename updates
  `recipients.md` and Safe Zone index tags, and rebuilds re-apply the canonical
  category map). Thin Tauri commands in `lib.rs` are thin wrappers; the pipeline
  bundle check now also requires `scripts/recipients.py`,
  `scripts/people.py`, and `scripts/recipient_common.py`.
- **UI:** new `src/RecipientsScreen.tsx` (with `src/recipientsApi.ts`,
  `src/recipients.css`) adds the sidebar "Recipients" entry via minimal additive
  edits to `src/App.tsx` and `src/types.ts`: infer/refresh action, empty state,
  category cards with evidence/confidence/status plus Confirm and Rename
  controls, recipient alias rows with category selector and people notes
  (language, register, greeting/sign-off patterns), Markdown preview, loading/
  request-error/failure states, and problem banner. Reserved `unknown` category
  is not renameable; names/addresses never appear in the snapshot.
- **Tests:** pipeline `test_recipients.py` (7 tests; 114 total), Rust
  `src-tauri/tests/recipients_contract.rs` (2 workflow-seam tests: end-to-end
  inference/rename/confirm/assign/people/index persistence across rebuilds with
  private sentinel no-leak checks; error states, corrupt state, and empty
  snapshot), Vitest `src/RecipientsScreen.test.tsx` (9 tests: list/evidence/
  notes, confirm, rename, alias selector, empty+infer, failure/request/busy,
  load error retry, problem banner, sidebar navigation; 104 Vitest tests
  total). `npm run build`, `cargo test` (16 unit + 92 contract), and pipeline
  tests (114) pass. A live desktop click-through was not
  performed in this session; the workflow seam, embedded interpreter, and UI
  are covered by tests.

## Email types × variations + weights + avoid/signatures (ticket 12)

- **Pipeline script:** `pipeline/scripts/email_types.py` (with deterministic
  rules/seeds in `pipeline/scripts/email_types_common.py`) clusters Safe Zone
  learning emails (`data/safe/emails_redacted.jsonl`; holdout/Private Zone raw
  mail are never read for clustering) into canonical email types `payment`,
  `scheduling`, `follow_up`, `request`, `acknowledgement`, `general` per
  language bucket (`en`, `ar`, `mixed` strictly separate), with up to 3
  Variations each (structural length/greeting/sign-off/question/list key;
  rarer groups merged into the nearest kept variation). Writes
  `profile/email_types/<type>_<lang>.md` with when-used, count/share %,
  top-3 Variations (name, one-line description, share, skeleton, p10–p90
  length range, 2–3 example ids), and `Thin: yes/no` at `<8` emails. Tone is
  deterministic (`angry > urgent > friendly > neutral`). See
  `pipeline/README.md` for the full `weights.json` schema and rules.
- **Weights / avoid / signatures:** `profile/weights.json` (schema 1) is
  initialized from observed Variation shares (`weight == observedShare`,
  sums to 1 per type × language) with `defaults.minShare = 0.1`,
  `smoothing = "laplace"`, `picks: 0`, and `recipientCategories: {}` ready for
  Stage 8 learning updates. `profile/avoid_phrases.txt` is seeded with generic
  AI-sounding English + Arabic openers/closers and removes any phrase found in
  the user's Safe Zone learning mail (normalized match), listing removed ones in
  state. `profile/signature_en.txt` / `signature_ar.txt` contain the most
  frequent real closing block verbatim with placeholders kept
  (`source: safe_zone`), or a locally redacted fallback from Private Zone
  `identity_sources.json` (`source: private_redacted`); if none exists the file
  is empty (`found: false`) — templates are never generated.
- **Index tags + reply alignment:** `analyze` updates `data/safe/index.sqlite`
  in place with canonical `type` + `tone` and applies the canonical
  `profile/recipients_state.json` category map when present, otherwise
  preserves existing `recipient_category`; `build_index.py` re-applies
  `profile/email_types_state.json` `emailTags` on every rebuild so tags survive
  rebuilds. Ticket 17 reply ids map to canonical types (`reply_payment →
  payment`, `reply_schedule → scheduling`, `reply_followup → follow_up`,
  `reply_request → request`, `reply_acknowledgement → acknowledgement`,
  `reply_general → general`) and are exposed in state `replyTypeMap` plus
  `ReplyTypeInfo.emailType` so ticket 18 can reuse the same canonical type
  taxonomy.
- **Workflow seam (`src-tauri/src/email_types.rs`):**
  `get_email_types_snapshot` reads only Safe Zone profile/state files
  (types/variations, weights summary, avoid phrases, signature templates,
  reply map, Composer labels status); `run_email_types` verifies the bundle,
  runs `email_types.py --action analyze`, then optionally (UI checkbox, default
  off) calls the writer-only Composer once per language using the resolved
  Analysis prompt template with only that language's deterministic Safe Zone
  context and `<untrusted_email>`-wrapped redacted examples. Labels are
  strictly validated (known type/variation ids, single-line length caps) and
  applied via `apply-labels`; failures/invalid labels degrade to deterministic
  labels with `composerLabels.status = "fallback"` and a safe note. Tauri
  commands `get_email_types_snapshot` and `run_email_types` in `lib.rs` are
  thin wrappers; `pipeline::verify_bundle` / `build.rs` now also require
  `scripts/email_types.py` and `scripts/email_types_common.py`.
- **UI:** new `src/EmailTypesScreen.tsx` (with `src/emailTypesApi.ts`,
  `src/emailTypes.css`) adds the sidebar "Email types" entry via minimal
  additive edits to `src/App.tsx` and `src/types.ts`: types × language ×
  count × Variations table with thin badges, weights summary table, avoid
  phrases list + removed list, signature template cards (RTL `dir="auto"`,
  explicit never-generated empty message), reply-type alignment note,
  Analyze/Re-analyze action with optional Composer labeling toggle, result
  summary/fallback note, loading/empty/problem/load-error/request-error/failure
  states.
- **Tests:** pipeline `test_email_types.py` (12 tests; 126 pipeline tests
  total), Rust `src-tauri/tests/email_types_contract.rs` (4 workflow-seam
  tests through the real embedded interpreter, FakeComposer, synthetic
  fixtures, and Private Zone sentinel leak guards: end-to-end files/weights/
  avoid/signatures/index tags + rebuild retrieval; Composer labels apply and
  failure/invalid fallback with per-language prompt separation; Private Zone
  signature fallback redaction; error/corrupt-state/empty-snapshot states),
  Vitest `src/EmailTypesScreen.test.tsx` (8 tests: table/variations/weights/
  avoid/signatures, empty+analyze with Composer toggle, fallback result,
  failure/request/busy states, load-error retry, problem/weights banners,
  empty signature message, sidebar navigation; 112 Vitest tests total).
  `npm run build`, `cargo test` (16 unit + 96 contract), and pipeline tests
  (126) pass. A live desktop click-through and a live Composer labeling call
  were not performed in this session; the workflow seam, embedded interpreter,
  and UI are covered by tests with FakeComposer.

## Answer Bank + history + suggestions (ticket 13)

- **Pipeline scripts:** `pipeline/scripts/answer_bank.py` (shared deterministic
  rules/policy in `pipeline/scripts/answer_bank_common.py`) extracts candidate
  answers/commitments from redacted Safe Zone learning emails into
  `profile/answer_bank.jsonl` + `profile/answer_bank_state.json` with per-language
  separation and required fields (`id, topic, lang, answer_pattern,
  values_seen` with counts/provenance, `last_used, first_used,
  recipient_categories, recipient_aliases, source_ids, sensitivity` plus
  `count`, redacted `occurrences`, `classSource`, `sensitivityHistory`). Fixed
  serialized sensitivity policy: LOW values (durations, policies, availability
  habits, standard reasons/phrases, relative dates) live in the Safe Zone;
  MASKED entries (money amounts, absolute dates/deadlines, business-meaning
  quantities, people/org names) hold placeholders only while real values from
  the private placeholder map are written to
  `data/private/facts.json` under `answerBank[<entry id>][<recipient_alias>]
  [<placeholder>]` (`value, kind, count, firstUsed, lastUsed, source`; existing
  unrelated facts preserved); NEVER STORE material (IBAN, card numbers, IDs,
  passwords) is detected via placeholder kinds and raw patterns and never
  persisted (clauses skipped, count in `neverStoreSkipped`). `--action
  set-class` moves an entry LOW→MASKED (values/pattern/occurrences become
  `<MASKED_n>` placeholders, real values written only to private facts per
  alias) or MASKED→LOW (that entry's private facts removed; placeholders stay
  safe; real values never copied to the Safe Zone). `history.py --alias`
  returns the redacted last ~5 exchanges (date, topic, answer pattern, summary
  line) from the Safe Zone bank only. `suggest.py --lang --query --recipient
  [--k 5]` returns up to 5 same-language suggestions with provenance, rejecting
  cross-alias MASKED entries, limiting cross-recipient suggestions to LOW
  pattern-level ones labeled "from other recipients" (other aliases and
  recipient-specific values hidden), flagging entries older than 12 months
  "may be outdated", and ordering values most recent first with a change note.
  See `pipeline/README.md` for the full policy/schema details.
- **Workflow seam (`src-tauri/src/answer_bank.rs`):**
  `get_answer_bank_snapshot` reads only Safe Zone profile files
  (`profile/answer_bank.jsonl`, `profile/answer_bank_state.json`) and never
  reads `data/private/facts.json`; `run_answer_bank_extraction` and
  `set_answer_bank_sensitivity` run `answer_bank.py` through the embedded
  interpreter; `preview_answer_suggestions` runs `suggest.py`. Thin Tauri
  commands `get_answer_bank_snapshot`, `run_answer_bank_extraction`,
  `set_answer_bank_sensitivity`, and `preview_answer_suggestions` in `lib.rs`
  are wrappers; `pipeline::verify_bundle` / `build.rs` also require
  `scripts/answer_bank.py`, `scripts/answer_bank_common.py`,
  `scripts/history.py`, and `scripts/suggest.py`.
- **UI:** new `src/AnswerBankScreen.tsx` (with `src/answerBankApi.ts`,
  `src/answerBank.css`) adds the sidebar "Answer bank" entry via minimal
  additive edits to `src/App.tsx` and `src/types.ts`: Extract/Re-extract
  action with result/error/request states, policy cards, Checkpoint 2 summary
  table (topic, language, count, sensitivity class), Answer Bank table with
  values/counts, provenance (first/last used, categories, aliases, sources),
  LOW values visible and MASKED placeholders with an explicit private-facts
  note, a sensitivity-class select per entry that moves topics between LOW and
  MASKED and surfaces fact migration/removal, and a compact suggestion preview
  form showing provenance, "from other recipients", "may be outdated", and
  change notes.
- **Tests:** pipeline `test_answer_bank.py` (12 tests; 138 pipeline tests
  total), Rust `src-tauri/tests/answer_bank_contract.rs` (4 workflow-seam
  tests through the real embedded interpreter, synthetic Safe Zone fixtures,
  and Private Zone sentinel mappings/facts: end-to-end extraction + facts +
  determinism + no-leak; class migration/removal; suggestion same-alias
  MASKED rejection/cross-recipient LOW labeling/language filter/no-leak; error
  states; 16 unit + 100 contract total), Vitest
  `src/AnswerBankScreen.test.tsx` (9 tests: table/values/provenance/Checkpoint
  2 summary, empty + extract, extraction failures/request errors, class editor
  success/failure, suggestion preview labels/outdated/change, suggestion
  errors, load-error retry/problem banner, sidebar navigation; 121 Vitest
  tests total). `npm run build`, `cargo test`, and pipeline tests pass. Topic
  labeling is deterministic (no Composer call); a live desktop click-through
  was not performed in this session.

## Reply intake and analysis (ticket 17)

- **Pipeline script:** `pipeline/scripts/redact_incoming.py` reads
  `data/private/inbox/incoming.txt` (Private Zone), sanitizes (shared
  `parse.py` decoding/invisible-bidi stripping/visible HTML/`.eml` body
  extraction), injection-scans, redacts through the shared `redact.py`
  context/registry so placeholders stay consistent with the Private Zone
  `data/private/maps/placeholder_map.json`, audits the preview (non-zero hits
  blocks output with `audit_hits`), and prints one safe JSON line with only the
  redacted `<untrusted_email id="incoming">`-wrapped preview, a one-line
  injection warning when flagged, and aggregate counts/paths. Raw incoming text
  is never printed or stored in the Safe Zone.
- **Rust workflow seam (`src-tauri/src/reply.rs`):** `submit_reply` handles
  empty/whitespace input with zero Composer calls and leaves the inbox
  untouched. Otherwise it writes raw text ONLY to
  `data/private/inbox/incoming.txt`, runs `redact_incoming.py`, builds the
  writer-only analysis prompt from the redacted wrapped preview only, calls the
  Composer (FakeComposer in tests), parses the returned 2-3 line analysis into
  sender category, language, tone (`friendly|neutral|angry|urgent`), every
  question/request, every deadline, and an optional single clarifying question
  (only when present; `NONE` variants are skipped), classifies the reply type
  deterministically, retrieves same-language exemplars using the incoming tone
  and reply type via `retrieve.py` (fake embedder in tests; missing index is
  handled gracefully as `no_index` and never mixes languages), and persists
  only redacted intake state at `data/safe/reply/intake.json` for ticket 18.
  Thin Tauri commands `submit_reply` and `get_reply_intake` wrap the workflow;
  `pipeline::verify_bundle` also requires `scripts/redact_incoming.py`.
- **UI:** new `src/ReplyScreen.tsx` (with `src/replyApi.ts`,
  `src/incomingFile.ts`, `src/reply.css`) adds the sidebar Reply entry via
  minimal additive edits to `src/App.tsx` and `src/types.ts`: paste textarea,
  drop zone, `.txt`/`.eml` file import behind the testable `IncomingFileAdapter`,
  loading/empty/error states, redacted preview with injection warning, analysis
  card fields with clarifying question when present, reply type and exemplar
  cards, and missing-index notice.
- **Tests:** Python `pipeline/tests/test_reply_intake.py` (10 synthetic tests;
  107 pipeline tests total after merging ticket 10), Rust `src-tauri/tests/reply_intake_contract.rs`
  (6 workflow-seam contract tests using temp Workspaces, the real embedded
  interpreter, FakeComposer, and fake embedder mode: captured prompts contain
  no raw sentinels, empty input makes zero Composer calls, analysis fields and
  clarifying-question rule parsed, reply type/tone/language retrieval never
  mixes languages, missing index graceful, errors clear), and Vitest
  `src/ReplyScreen.test.tsx` (6 UI tests: loading/preview/warning/analysis/
  clarifying/exemplars, clear analysis + no-index, empty/server-empty,
  failure/request errors, file import/drop adapter errors, mount loading/load
  error/sidebar navigation; 95 UI tests total after merging ticket 10).

## Draft: 3 Options + Voice/Fact checks (ticket 14)

- **Pipeline checks + context redaction:** `pipeline/scripts/voice_check.py`
  (Variation p10–p90 length with no inflation, greeting/sign-off used for the
  language + recipient category, `avoid_phrases.txt`, signature-phrase overuse
  beyond observed normal rate, 8-word copy rejection against a single exemplar,
  language + Arabic script habits for digits/punctuation/honorifics/
  code-switching, meaningful Option differences, verbatim appended signature,
  unresolved placeholders), `pipeline/scripts/fact_check.py` (every number,
  duration, date, and commitment traces to the Draft Request or accepted
  Suggestions; untraced facts are returned in `issues` and replaced with
  `[NUMBER_n]`/`[DATE_n]`/`[DURATION_n]`/`[COMMITMENT_n]` placeholders in the
  sanitized Option; signature preserved), and `pipeline/scripts/redact_field.py`
  (typed context redacted locally through the shared Stage 2 registry/audit).
  See `pipeline/README.md` for exact rules and outputs.
- **Workflow seam (`src-tauri/src/draft.rs`):** `generate_draft` validates the
  Draft Request (type, language, recipient/relationship, context) before any
  model call, redacts typed context by default (raw context + placeholder
  mapping kept only in `data/private/drafts/<draft_id>.json` +
  `data/private/maps/placeholder_map.json`; raw values never enter the prompt or
  Safe Zone drafts when the toggle is off), and honors the per-field "send as
  typed" toggle. It loads only the chosen language's Style Profile
  (`profile/style_<lang>.md`), type file
  (`profile/email_types/<type>_<lang>.md`), recipient notes
  (`profile/recipients.md` filtered recipient fields as applicable), weights
  excerpt, `profile/lessons.md`, avoid phrases, signature template, and the
  known recipient's `profile/people.json` notes; it never reads the other
  language's profile/type files. Exemplars come from `retrieve.py` with the
  same language and type/recipient filters (fake embedder mode in tests; a
  missing index/embedding model degrades gracefully to `no_index`/`unavailable`
  with a note). The resolved Draft prompt (App default or Workspace override via
  `prompts.rs`) is sent to the writer-only Composer (FakeComposer in tests) and
  parsed into exactly 3 Options mapped to the top-3 Variations ordered by
  category-weighted `weights.json` (including `recipientCategories`
  overrides). Fewer than 3 Variations marks the extra Option(s) as
  `extrapolation` and notes it; an unknown type proposes the closest available
  type from the request context and notes the proposal. The App appends the
  language's signature template verbatim (never generated; empty when no real
  signature exists).
- **Checks before display + fix loop:** both check scripts run on every Option
  before the Draft is persisted/displayed. On failures the workflow sends a
  Composer fix prompt with the issues + previous Options and re-checks up to 2
  times; if issues remain it applies Fact Check's sanitized text (so no
  untraced fact survives) and surfaces one unresolved line. Persistence writes
  `drafts/<draft_id>.json` and `feedback/pending.json` with request, accepted
  Suggestions (empty seam), Options, checks, exemplar ids, notes, and one-line
  unresolved status; `get_draft_snapshot` re-opens the pending/latest Draft and
  lists saved Drafts. Tauri commands `get_draft_snapshot` and `generate_draft`
  in `lib.rs` are thin wrappers; `pipeline::verify_bundle`/`build.rs` also
  require `scripts/voice_check.py`, `scripts/fact_check.py`, and
  `scripts/redact_field.py`.
- **Fact Check tracing with redacted context:** when auto-redact is on
  (default), the prompt and saved Draft Request contain the redacted context
  (for example `invoice <AMOUNT_1> due <DATE_1>`). Fact Check is deterministic
  over that same redacted request text plus accepted Suggestions: placeholder
  tokens are allowed and listed for Restore, while any literal number, date,
  duration, or commitment must appear in the redacted request (or accepted
  Suggestions). Local real values are never read by Fact Check; the Private
  Zone mapping (`data/private/maps/placeholder_map.json` +
  `data/private/drafts/<draft_id>.json`) remains available for Restore. When
  "send as typed" is on, literal context is sent/saved and Fact Check traces
  its literal facts instead.
- **UI:** new `src/DraftScreen.tsx` (with `src/draftApi.ts`, `src/draft.css`)
  adds the sidebar "Draft" entry via minimal additive edits to `src/App.tsx`
  and `src/types.ts`: type/language/recipient/context form, per-field
  "Send context as typed" toggle, Generate action with loading state, saved
  Drafts list/open + pending Draft restore, Draft Request summary (context
  mode, notes, unresolved line, replacement notes, exemplar ids), and three
  Options side-by-side with variation label, extrapolation badge, description,
  subject, body with highlighted placeholders, Voice/Fact Check badges, issue
  details, and unresolved placeholder lists. `DraftScreen` accepts a
  `renderSuggestions` prop (`DraftSuggestionSeam`: language, recipient, context,
  acceptedSuggestions + setter) as the clean seam for ticket 15's suggestion
  picker; no picker is built yet, and accepted Suggestions are sent/persisted
  in the Draft Request when provided.
- **Tests:** pipeline `test_voice_check.py` (10), `test_fact_check.py` (9),
  `test_redact_field.py` (2) (159 pipeline tests total); Rust
  `src-tauri/tests/draft_contract.rs` (9 workflow-seam tests through the real
  embedded interpreter, FakeComposer, fake embedder, synthetic Safe Zone
  profiles, and Private Zone sentinels: full English draft with category-
  weighted Variation order, chosen-language-only prompt, no Private Zone leaks,
  placeholder redaction + local mapping, persistence/reopen; send-as-typed
  literal tracing; 2-round fix loop then one unresolved line + sanitized
  placeholder; 1-round fix success; <3 Variations extrapolation + unknown type
  closest proposal; graceful missing index + validation/missing-workspace
  errors; Composer limit/invalid-output/missing-bundle/corrupt-draft states;
  accepted-Suggestions seam; no-leak capture; 4 new unit tests; 20 unit + 109
  contract total); Vitest `src/DraftScreen.test.tsx` (9 tests: empty/load,
  generation/loading/3 Options/badges/highlighted placeholders/notes/saved
  list, send-as-typed toggle, persisted Draft open/restore, failed checks/
  unresolved line, validation/failure/request errors, load-error retry,
  suggestions seam, sidebar navigation; 130 Vitest tests total). `npm run
  build`, `cargo test`, and pipeline tests pass. A live desktop click-through
  and live Composer generation were not performed in this session; the
  workflow seam, embedded interpreter, and UI are covered by tests with
  FakeComposer/fake embedder.

## Restore dialog + clipboard (ticket 16)

- **Rust workflow seam (`src-tauri/src/restore.rs`):** `get_restore_snapshot` lists the chosen Draft's
  unresolved placeholders per Option and, for each one, candidate real values with provenance. Values
  come from the Private Zone `data/private/facts.json`
  (`answerBank[entryId][recipientAlias][placeholder]` with `value/kind/count/firstUsed/lastUsed/source`)
  and `data/private/maps/placeholder_map.json`; a mapping value is only offered when it was actually
  used with the same Recipient Alias in redacted mail, or when the placeholder came from this Draft's
  own redacted request context, or for the user's own `<ME>` name. Values used only with another
  Recipient Alias are never listed. Placeholders with no candidate are marked `manualFill`.
  `preview_restore` is pure read-only and returns the app-only restored subject/body/text plus remaining
  and manual-fill placeholders; it only accepts listed candidate values for that placeholder.
  `copy_restore` sends the exact text through the `Clipboard` trait (`WindowsClipboard` uses the Win32
  clipboard API; `FakeClipboard` is the headless test adapter). `save_restore` is the only write path
  and writes `<draft_id>_option_<n>.txt` under `data/private/restored/` only. Restore never imports or
  calls the Composer, never builds a prompt, and never writes the Safe Zone, `drafts/`, or `feedback/`.
  Thin Tauri commands `get_restore_snapshot`, `preview_restore`, `copy_restore`, and `save_restore` in
  `lib.rs` are wrappers. No new pipeline helper was needed: the lookup rules operate on existing private
  facts/mappings, and tests still run the real embedded interpreter to redact the Draft context, run
  Voice/Fact checks, and generate private facts through `answer_bank.py`.
- **UI:** new `src/RestoreDialog.tsx` (with `src/restoreApi.ts`, `src/restore.css`) adds a "Restore real
  values…" action on every Draft Option in `src/DraftScreen.tsx` (minimal additive edits; no ticket-14
  refactor). The modal shows the Draft/Recipient summary, notes, Option tabs, per-placeholder candidate
  radios with provenance, explicit Manual fill badges/hints, an app-only restored preview (subject/body,
  remaining and manual-fill warnings), Copy and Save actions with busy/success/failure/request-error
  states, retry for snapshot load/step failures, and Close/Escape. Real values appear only inside this
  dialog and the Private Zone restored file; the main Draft view stays redacted.
- **Tests:** Rust `src-tauri/tests/restore_contract.rs` (4 workflow-seam tests with a temp Workspace,
  the real embedded interpreter, FakeComposer, FakeClipboard, two aliases, and sentinel values: same-alias
  facts/mapping candidates with provenance and cross-alias rejection in both directions; preview/copy/save
  with zero new Composer calls/prompts and byte-identical Safe Zone/drafts/feedback files (save adds only
  the Private Zone restored file); clipboard exact-text and placeholder-intact copy; manual-fill;
  clipboard/save/error states; alias-less Drafts never show alias-scoped values; main Draft snapshot and
  non-private files contain no real values) plus 3 unit tests; Vitest `src/RestoreDialog.test.tsx`
  (6 tests: Draft entry point/candidates/provenance/manual-fill and main-view isolation, selection ->
  local preview and Option switching, placeholder-intact copy and copy busy/success/failure/request errors,
  Save success/failure/request errors, snapshot load/failure/retry/problem/notes/empty placeholders, and
  preview failure/Escape close; 141 Vitest tests total). The real `WindowsClipboard` Win32 implementation
  was exercised once manually (clipboard read-back) in addition to the fake-adapter contract tests. A live
  desktop click-through of the dialog was not performed in this session.

## Suggestions picker + history line (ticket 15)

- **Pipeline rules:** `suggest.py --request <redacted context>` now applies the
  undetermined-only rule (facts already in the request suppress the matching
  suggestion/values, including duration/date/amount/quantity/contact kinds and
  LOW value wording). New `pipeline/scripts/suggestion_answers.py` redacts and
  classifies custom answers through the shared local redactor: LOW keeps only
  redacted Safe Zone text; MASKED keeps placeholders in the Safe Zone while
  real values go only to `data/private/facts.json`
  `customSuggestions[<entryId>][<recipient_alias>][<placeholder>]` (plus the
  private placeholder map); NEVER STORE material (IBAN, card, long IDs,
  passwords/tokens) is rejected before redaction and never persisted or
  echoed; accepted answers return safe `learningEvent` seams for ticket 20
  (no Answer Bank mutation yet).
- **Workflow seam (`src-tauri/src/draft_suggestions.rs`):**
  `get_draft_suggestions` redacts the typed context locally via
  `redact_field.py`, runs `suggest.py --request` + `history.py`, returns at most
  5 Suggestions with provenance plus the one-line `Previous with this
  recipient: ...` line when it exists (missing Answer Bank -> empty + note).
  `apply_suggestion_answers` validates selected Suggestions (MASKED must be a
  placeholder-only same-recipient answer), classifies custom answers,
  persists normalized accepted/custom values in `feedback/pending.json`
  (`mode: "suggestions"`), and returns the accepted list plus rejected
  never-store notes/events. Thin Tauri commands
  `preview_draft_suggestions` / `apply_draft_suggestion_answers` wrap these;
  `verify_bundle`/`build.rs` require `scripts/suggestion_answers.py`.
- **Draft flow:** accepted/custom values are passed in
  `DraftRequestInput.acceptedSuggestions`; the Draft prompt lists them with the
  explicit instruction to use every accepted value in all 3 Options, Fact Check
  recognizes them as sources, and generated Options/pending.json hold only
  Safe Zone values (MASKED placeholders; real values stay in Private Zone
  facts). A clean `SuggestionLearningEvent` list is returned for ticket 20.
- **UI:** new `src/SuggestionPicker.tsx` (+ `suggestionPickerModel.ts`,
  `suggestionApi.ts`, `suggestionPicker.css`) is wired into `DraftScreen` via
  its `renderSuggestions` seam in `App.tsx`: Find suggestions (disabled until
  recipient/context exist), history line, at most 3 topic question groups and
  5 value options with value label + provenance description (LOW counts,
  MASKED placeholder-only note, same recipient/from other recipients, may be
  outdated, change note), radios for scalar topics and multi-select checkboxes
  for policy/reason/commitment/availability/payment-term topics, always-present
  custom answer input per group, Apply answers with loading/applied/
  never-store-rejected/error states.
- **Tests:** pipeline 164 tests (5 new `test_suggestion_picker.py`), Rust 23
  unit + 116 contract tests (3 new `suggestion_picker_contract.rs` using temp
  Workspaces, real embedded interpreter, FakeComposer, and Private Zone
  sentinels asserting accepted/custom values in prompts and all 3 Options,
  pending.json contents, and MASKED/NEVER STORE real values never in prompts/
  Safe Zone; plus ticket 16 Restore tests), Vitest 141 tests (5 new
  `SuggestionPicker.test.tsx` covering groups/caps, multi-select, custom
  answer, history line, apply and Draft generation, error states, and App
  wiring), `npm run build`, `cargo test`, and pipeline tests pass. A live
  desktop click-through was not performed in this session; the workflow seam,
  embedded interpreter, and UI are covered by tests.

## Reply drafting + coverage (ticket 18)

- **Workflow seam (`src-tauri/src/reply_draft.rs`):** `generate_reply_draft`
  loads the saved redacted reply intake state (`data/safe/reply/intake.json`),
  defaults the reply language to the incoming language, honors an explicit
  `en`/`ar`/`mixed` override, and reuses the shared Draft building blocks
  (category-weighted Variations, chosen-language Safe Zone Style Profile/type
  file/weights/signature/lessons/avoid, writer-only Composer, Voice Check +
  Fact Check fix loop up to 2 rounds). Retrieval uses the incoming tone and
  canonical email-type taxonomy with a hard language filter (never mixes
  language profiles or exemplars). The App-owned Reply prompt
  (`prompts.rs`, App default or Workspace override) drives the initial Composer
  call. A new deterministic pipeline helper `pipeline/scripts/reply_coverage.py`
  verifies that every Option answers every question/request (arbitrary
  placeholder kinds, light EN/AR stemming + prefix match, small bilingual
  concept map for language overrides); missed questions are included in the
  fix prompt and rechecked up to 2 times, then surfaced in one clear
  unresolved line.
- **Per-question Suggestions:** `preview_reply_question_suggestions` runs the
  reused ticket 15 suggestion flow (`suggest.py` + `history.py`) for each
  question/request that needs a fact from the user, returning per-question
  Suggestions with provenance and a custom-answer path; applying answers
  reuses `apply_draft_suggestion_answers` (LOW Safe Zone values, MASKED
  placeholders only and same-Recipient-Alias rules, NEVER STORE rejected) and
  accepted/custom values feed all 3 Options and Fact Check.
- **Persistence:** reply Drafts are saved to `drafts/<id>.json` with
  `mode: "reply"` and the standard Option/placeholder structure compatible with
  `restore.rs` plus an additive `reply` metadata block (incoming summary,
  reply type, languages, coverage indices/summary).
  `feedback/pending.json` for reply mode stores ONLY `mode: "reply"`, draft
  id/timestamp, `incomingSummary` (`type`, `tone`, `senderCategory`),
  `acceptedSuggestions`, `options`, `checks`, `exemplarIds`, compact coverage
  counts, and unresolved placeholders/line — never `request`/context or raw or
  redacted incoming email text. Restore offers only this Draft's own context
  placeholder mapping / own name / same-Recipient-Alias facts and never calls
  the Composer or writes Safe Zone/drafts/feedback files.
- **UI:** `src/ReplyDraftPanel.tsx` (+ `ReplyDraftView.tsx`,
  `ReplyQuestionSuggestions.tsx`, `replyDraft.css`) is wired into
  `ReplyScreen.tsx` with minimal additive props: a "Draft reply" action after
  intake, Reply language selector (incoming default or override), per-question
  Suggestions preview/apply with custom answers and sensitivity badges, 3
  Options side-by-side with variation labels/descriptions/subject/body,
  highlighted/listed unresolved placeholders, Voice/Fact/Coverage badges,
  every-question coverage indicator with unanswered question listings, one
  unresolved line, Restore real values… via the existing Restore dialog,
  persisted reply Drafts list/open, and loading/empty/invalid/failure/request/
  load-error states. Tauri commands `generate_reply_draft` and
  `preview_reply_question_suggestions` in `lib.rs` are thin wrappers;
  `pipeline::verify_bundle`/`build.rs` also require `scripts/reply_coverage.py`.
- **Tests:** pipeline `test_reply_coverage.py` (7 tests; 171 pipeline tests
  total), Rust `src-tauri/tests/reply_draft_contract.rs` (7 workflow-seam
  tests with temp Workspace, real embedded interpreter, FakeComposer, fake
  embedder, synthetic intake/profile/Answer Bank/index fixtures, and Private
  Zone sentinel assertions: default incoming-language 3 Options/pending
  summary-only/no incoming text/no private prompt values; language override
  isolation; missed-question detection + 1-round and 2-round fix loop; per-
  question Suggestions preview/apply/custom/NEVER STORE feeding all Options;
  Restore on reply Draft with zero Composer calls and unchanged non-restored
  files; Workspace Reply prompt override; clear errors), and 3 new unit tests
  in `reply_draft.rs`. Vitest `src/ReplyDraft.test.tsx` (7 tests) covers
  Options/badges/coverage/placeholders/Restore, language override,
  per-question Suggestions + apply feeding Draft reply, persisted reply Draft
  open/restore and non-reply filtering, missed-question indicators/unresolved
  line, loading/empty/invalid/failure/request/suggestion errors, and snapshot
  load-error retry. `npm run build`, full `npm test`, full `cargo test`, and
  pipeline tests pass; a live desktop click-through and live Composer call were
  not performed in this session.

## Pick / Edit / Final learning loop (ticket 19)

- **Pipeline script:** `pipeline/scripts/learning.py` (with shared Stage 2
  redaction helpers and Stage 4 type/avoid rules) executes deterministic
  `--action pick|edit|final` learning steps against a Private Zone JSON payload
  and prints one safe JSON line via `safe_print.run_safely`. See
  `pipeline/README.md` for the exact payload/result schema and math.
  - **Pick:** logs `feedback/choices.jsonl` (timestamp, mode, type, language,
    recipient category/alias, redacted context summary, redacted options shown,
    chosen Option/Variation, accepted suggestions, exemplar ids, snapshot), raises
    the chosen Variation weight with a Laplace-smoothed posterior
    `(picks + prior) / (sumPicks + 1)` and a water-filling `defaults.minShare`
    floor (never below 10%), lowers the others, and writes category-specific
    weights to `recipientCategories[category]` after 3 consecutive picks for one
    Recipient Category (`categoryPicks` tracking + `categoryPreference`).
  - **Edit:** applies edited subject/body, computes a deterministic diff
    (original/final word counts, removed/added phrases via `SequenceMatcher`,
    greeting/sign-off before/after and changed flags, subject changed) on the
    redacted pair, saves the RAW pair/critique only to
    `data/private/edits/<edit_id>.json`, and appends only a redacted copy + diff
    to `feedback/edits.jsonl`. Optional critique/removed phrases feed
    `profile/avoid_phrases.txt` (and `email_types_state.json`), and Voice Check
    flags them as `avoid_phrase`.
  - **Final:** redacts the final subject/body locally first (stable Private Zone
    placeholder map, zero-hit audit), saves raw only in
    `data/private/finals/<final_id>.json`, appends redacted copies to
    `feedback/finals.jsonl` and `data/safe/approved_drafts.jsonl`, and inserts a
    `source=approved_draft` row into `data/safe/index.sqlite` (FTS-indexed);
    `build_index.py` includes `approved_drafts.jsonl` on rebuilds and retrieval
    enforces the 40% approved-draft cap.
  - **Snapshots/CHANGELOG/summary:** every action snapshots `profile/**` plus the
    current index into `profile/history/<timestamp>/` before changing anything,
    appends to `profile/CHANGELOG.md`, and returns a single-line `summary`.
- **Rust workflow seam (`src-tauri/src/learning.rs`):** `pick_option`,
  `apply_edit`, and `finalize_draft` load the saved Draft from `drafts/` (Draft
  or Reply Draft), validate inputs, prepare a Private Zone payload, run
  `learning.py` through the embedded interpreter, remove the temporary payload,
  and parse the safe result. No Composer call is made for Pick/Edit/Final.
  Thin Tauri commands `pick_draft_option`, `apply_draft_edit`, and
  `finalize_draft` in `lib.rs` wrap these; `pipeline::verify_bundle`/`build.rs`
  also require `scripts/learning.py`.
- **UI:** new `src/LearningPanel.tsx` (with `src/learningApi.ts`,
  `src/learning.css`) is rendered in `DraftScreen` and `ReplyDraftPanel`
  (through `ReplyScreen`) for saved Draft and Reply Drafts: Pick 1/2/3 controls,
  an Edit form (Option selector, subject/body prefilled, optional critique),
  Apply edit showing the redacted new version + diff (length, removed/added
  phrases, greeting/sign-off changes), avoid-phrase additions, Final approval
  action, one-line learning summary, weights/category-preference details,
  snapshot/changelog paths, busy/disabled states, and clear failure/invalid/
  request-error states.
- **Tests:** pipeline `test_learning.py` adds 13 tests (184 total); Rust
  `src-tauri/tests/learning_contract.rs` adds 2 workflow-seam tests using a temp
  Workspace, the real embedded interpreter, FakeComposer to generate a Draft and
  a Reply Draft, fake embedder retrieval, and Private Zone sentinels covering
  choices/edits/finals logs, weight math/floor, category preference, raw-only
  Private Zone edits/finals vs redacted feedback/Safe Zone/index, avoid list
  updates, approved_draft promotion + 40% cap, snapshots/CHANGELOG, one-line
  summaries, and no Composer calls for learning actions. Vitest
  `src/Learning.test.tsx` adds 6 UI tests (154 total) covering DraftScreen and
  ReplyScreen integration, Pick controls/summary/weights, Edit diff + critique +
  avoid additions, Final using edited/picked text, approved_draft promotion
  display, and busy/failure/invalid/request-error states. `npm run build`, full
  `cargo test`, and pipeline tests pass; a live desktop click-through and live
  Composer call were not performed in this session.

## Stage 8 suggestion feedback + Lessons + snapshots (ticket 20)

- **Suggestion feedback seam (`src-tauri/src/suggestion_feedback.rs`):** validates
  selected Suggestions (MASKED must be placeholder-only and same-recipient),
  ticket 15 `SuggestionLearningEvent` seam events, raw custom answers, topic
  rejections, and value changes; writes a temporary Private Zone payload
  (`data/private/learning/suggestion-feedback-*.json`), runs
  `pipeline/scripts/suggestion_feedback.py` through the embedded interpreter,
  removes the payload, and returns `SuggestionFeedbackOutcome::Applied`
  (`result` one-line summary/counts/changes/rejections + refreshed Safe Zone
  `AnswerBankSnapshot`) or safe invalid/failure states. Thin Tauri command
  `record_suggestion_feedback` wraps it.
- **Lessons seam (`src-tauri/src/lessons.rs`):** `get_lessons_snapshot` runs
  `pipeline/scripts/lessons.py --action show` (active Lessons with provenance,
  pending confirmation questions, log, markdown, counts/paths);
  `confirm_lesson_question` validates accept/decline, prepares a Private Zone
  payload, runs `--action confirm`, removes the payload, and returns the updated
  snapshot + one-line summary. `learning.rs` `LearningResult` now carries the
  optional `lesson` result so Edit responses surface generalized rules,
  conflicts, and pending questions immediately. Thin Tauri commands
  `get_lessons_snapshot` and `confirm_lesson_question` wrap these;
  `pipeline::verify_bundle`/`build.rs` require `scripts/suggestion_feedback.py`
  and `scripts/lessons.py`.
- **UI:** new modular components `src/SuggestionFeedbackPanel.tsx` (with
  `src/suggestionFeedbackApi.ts`, `src/suggestionFeedback.css`) mounted in the
  Answer bank review screen for accept / reject-topic / change affordances with
  loading/empty/error states, one-line applied summary, changed-value dates,
  and rejection rank-lowered notes; `src/LessonsScreen.tsx` (+ `lessonsApi.ts`,
  `lessons.css`) adds a sidebar "Lessons" view showing active Lessons with
  provenance, pending questions with Remember as a general preference / Keep as
  log only (the no-op/log-only path), Lesson log history, and loading/empty/
  error states; `src/RememberPreferencePrompt.tsx` is reused by
  `LearningPanel.tsx` after an Edit to show the "Should I remember this as a
  general preference?" confirmation flow plus the one-line Lesson summary,
  generalized Lesson, and conflict notice.
- **Re-extraction reconciliation decision:** `answer_bank.py` now preserves user
  sensitivity overrides/`classSource`, feedback-adjusted counts/recency
  (`feedbackCount`/`lastFeedbackAt`), feedback-added/custom entries and values,
  value-change history, and topic rejection rank penalties across re-extraction;
  fresh email counts are merged with stored feedback counts, and MASKED/custom
  facts are merged rather than reset. Regression gating (`regress.py`) remains
  delegated to v1.1 and is not implemented.
- **Tests:** pipeline `test_suggestion_feedback_lessons.py` adds 12 tests (196
  total); Rust `src-tauri/tests/suggestion_feedback_lessons_contract.rs` adds 2
  workflow-seam contract tests using temp Workspaces, the real embedded
  interpreter, and Private Zone sentinels covering accept / ticket 15 seam
  event / custom LOW+MASKED+NEVER STORE / 3-rejection rank drop / change date +
  newest-first preview, explicit always/never/from now on rule, 2+ pattern
  generalization, pending prompt accept/decline, conflict supersession +
  CHANGELOG, snapshots, one-line summaries, and no-leak checks. Vitest
  `src/SuggestionFeedback.test.tsx` and `src/Lessons.test.tsx` add 10 UI tests
  (164 total) covering loading/empty/error states, accept/reject/change
  submissions, rules/provenance, pending accept/decline, LearningPanel
  confirmation prompt/conflict notice, and sidebar Lessons navigation.
  `npm run build`, full `cargo test`, and pipeline tests pass; a live desktop
  click-through was not performed in this session.

## Mail Source expansion (2026-12-16, tickets 01–09)

Decision references: design review Q25–Q37, ADR 0003/0004, and
[ADR 0005 read-only Network Sources](../docs/adr/0005-readonly-network-sources.md). Pointers:
[mail expansion spec](../.scratch/mail-source-expansion/spec.md),
[design review 2026-12-16](../docs/design-review-2026-12-16.md),
[GLOSSARY.md](../GLOSSARY.md) (Source Type, File Source, Network Source, Source Credentials,
Adapter; Provider remains the model service), and [pipeline/README.md](../pipeline/README.md).

- **Catalog and registry (`src-tauri/src/sources.rs`):** `SOURCE_TYPE_CATALOG` lists all eight
  Source Types in agreed order, all available — `outlook_pst` Outlook (classic desktop),
  `outlook_new_pst` Outlook (new for Windows), `gmail_takeout` Gmail / Google Workspace,
  `mbox_file` MBOX file, `eml_files` EML files, `thunderbird` Thunderbird, `imap` IMAP
  (read-only), and `microsoft_graph` Microsoft 365 / Outlook.com (read-only) — with stable
  `source_id` prefixes (`outlook`, `outlook_new`, `gmail`, `mbox`, `eml`, `thunderbird`, `imap`,
  `graph`). `data/safe/sources.json` remains schema version 1 with additive Source Types;
  `SourceView` exposes `typeLabel`, status/counts/paths, and for Network Sources only a
  `credentialsSaved` boolean. `SourceAdapterRegistry::with_builtin_adapters_with_graph_auth`
  registers all seven Adapter structs serving the eight Source Types; the shared workflow owns
  catalog, add, preview, confirm/import, Import again, Forget credentials, and safe outcomes.
  Tauri commands in `lib.rs` are thin wrappers: `get_sources`, `discover_thunderbird_profiles`,
  `add_source`, `preview_source`, `import_source`, `reimport_source`,
  `get_source_credentials_status`, `forget_source_credentials`, `start_graph_sign_in`,
  `start_graph_reauth`, `poll_graph_sign_in`, and `cancel_graph_sign_in`.
- **Shared Adapter contract and atomic staging:** `SourceAdapter` defines `source_types`,
  optional `prepare_preview` / `prepare_import`, `preview`, and `import`. Adapters write only into
  the workflow-provided `output_dir` staging directory and return safe counts + a
  `import_manifest.jsonl` carrying `source_id` on every row; the Rust workflow verifies the
  manifest, swaps staging into `data/private/eml/<source_id>/` atomically, updates registry
  counts/timestamps, and rolls back/cleans up on any failure. Import again reuses the same Source
  record and `source_id`; a failed Import again leaves prior `.eml` files, manifest, counts, and
  timestamp untouched. Preview actions never register a Source, write `.eml`, or persist
  credentials; credential/profile storage failures abort before conversion.
- **Local-file Adapters (Python standard-library only except PST):**
  - `PstSourceAdapter` (`scripts/pst_adapter.py`, libpff-python) serves both classic Outlook and
    new Outlook (mail-only `.pst`); unchanged name-based Sent folder candidate preview,
    From-match filtering, attachments/headers/Arabic fidelity, and safe error mappings.
  - `EmlSourceAdapter` (`scripts/eml_adapter.py`) accepts a folder recursively or a `.zip` of
    `.eml` files, ignores non-`.eml`/traversal entries, preserves raw message bytes for matching
    `.eml` copies, and reports skip/drop reasons (`from_mismatch`, `no_body`,
    `message_unreadable`).
  - `GmailTakeoutSourceAdapter` (`scripts/gmail_takeout_adapter.py` + shared
    `scripts/mbox_common.py`) accepts `.mbox`/`.zip`/`.tgz`/folder/multiple paths, extracts
    archives into a temporary directory outside the Workspace (traversal/symlink-safe, cleaned
    up), parses `X-Gmail-Labels` as CSV-aware labels, requires From match + `Sent` label (fallback
    only when labels header is absent and export is Sent-named), and deduplicates split/label
    mboxes by `Message-ID` with a stable fallback key.
  - `MboxFileSourceAdapter` (`scripts/mbox_file_adapter.py` + `mbox_common.py`) accepts generic
    `.mbox` files/folders/split parts, previews Sent-named candidates with total/From-match
    counts, and imports only From-matching messages with mboxrd `From ` unescaping.
  - `ThunderbirdSourceAdapter` (`scripts/thunderbird_adapter.py` + `mbox_common.py`) accepts a
    profile folder, mail folder, or plain Sent mbox file; `ThunderbirdProfileDiscovery` discovers
    default local profiles from injectable roots (`profiles.ini` / `Profiles` folder; production
    uses the current user's Thunderbird roots, tests inject synthetic temp roots). Only plain
    local Sent-named mbox files are read; `.msf`, password stores, and other profile data are
    ignored and the profile is never modified.
- **Optional read-only Network Source Adapters:**
  - `ImapSourceAdapter` (`scripts/imap_adapter.py` + `src/imapPresets.ts` + `src/ImapForm.tsx`)
    supports Gmail, iCloud, Yahoo, Zoho, Fastmail presets plus custom host/port/TLS (implicit TLS
    or STARTTLS; certificate verification always on), username + masked app password, and
    Private Zone `ImapConnectionProfile`. Discovery uses only the RFC 6154 `\Sent` special-use
    flag; preview counts total/From-match messages; import uses `EXAMINE` and `BODY.PEEK[]` only
    (no STORE/EXPUNGE/APPEND/COPY/MOVE) and logs out. `ImaplibTransport` is the production
    transport; tests inject deterministic `ScriptedImapTransport` via the test-only
    `--fake-transport` hook and never open a socket.
  - `GraphSourceAdapter` (`scripts/graph_adapter.py` + `src/GraphForm.tsx` +
    `src/graphClientId.ts`) validates a user-supplied free Entra client ID GUID, runs device-code
    sign-in against `https://login.microsoftonline.com/common` with scopes `offline_access
    Mail.Read User.Read` (UI shows verification URL/user code, copy/open-browser/cancel actions,
    polls until approved/expired), and uses GET-only requests: paged `sentitems` metadata for
    preview and `/me/messages/{id}/$value` raw MIME for import, with throttling retry/backoff.
    Access tokens stay in memory in `GraphAuthState`; `UrllibGraphTransport` verifies TLS; tests
    inject `ScriptedGraphTransport`. Error presentations cover `admin_consent_required`,
    `credential_expired`, `rate_limited`, sign-in expiry/decline/cancel, invalid client, auth,
    network/timeout, and TLS without leaking tokens or mail content.
- **Source Credentials, Private Zone profiles, and Forget credentials:** `credential_store.rs`
  generalizes the Windows Credential Manager seam to per-Source targets
  (`email-style-agent/source/<source_id>`; NIM remains
  `email-style-agent/nvidia-nim-api-key`) with `WindowsCredentialStore` and
  `InMemoryCredentialStore` for tests. `source_profiles.rs` atomically reads/writes non-secret
  connection profiles under `data/private/sources/<source_id>.json` (IMAP host/port/security/
  username; Graph client ID/account), never in the Safe Zone registry. Secrets are masked in
  inputs, `SourceOptions` Debug output redacts secret-like keys, secrets never appear in Tauri
  responses/views/errors/logs/Safe Zone, and rollback restores/removes profiles if credential
  storage fails. `forget_source_credentials` deletes one Network Source's secret idempotently
  (succeeds harmlessly when absent), keeping the Source record, connection profile, and imported
  `.eml` files; Network Sources prompt for an updated app password or fresh sign-in on Import
  again when credentials are missing or expired. No background sync/scheduling exists.
- **Native Windows file/folder picker + generalized UI:** `src/sourcePicker.ts` wraps `@tauri-apps/plugin-dialog`
  (`open`, with a narrow `dialog:allow-open` permission in `src-tauri/capabilities/default.json`)
  behind an injectable `SourcePicker` returning `null` on cancel; forms use it for file/folder
  flows and keep `SourcePathField.tsx`/editable path inputs as fallback. `AddSource.tsx` +
  `sourceTypeFlows.tsx` provide pluggable form slots and preview/confirmation/result screens for
  all eight Source Types (`OutlookPstForm.tsx`, `GmailTakeoutForm.tsx`, `MboxFileForm.tsx`,
  `EmlFilesForm.tsx`, `ThunderbirdForm.tsx`, `ImapForm.tsx`, `GraphForm.tsx`) with inline
  instructions, busy/disabled states, safe `SourceErrorAlert` title/message/hint errors, and no
  raw mail/secrets. `MailSources.tsx` lists Source Type labels/status/counts/paths, exposes
  **Import again** for every Source and **Forget credentials** for Network Sources with saved
  credentials, and shows only saved/not-saved credential status.
- **Fixtures and pipeline scripts/tests:** new Adapter fixtures are 100% synthetic —
  `pipeline/tests/fixtures/synthetic_sent.pst` (shared by classic/new PST), `eml_source/`
  (nested `.eml`, HTML/attachment/Arabic/malformed/bodyless cases), `gmail_takeout/`
  (`Sent.mbox`, `AllMail.mbox`, `SentNoLabels.mbox`, plus `generate_gmail_takeout_fixtures.py`),
  and `mbox_file/` (`Sent.mbox`, `Sent-2.mbox`, `Inbox.mbox`, plus
  `generate_mbox_file_fixtures.py`); Thunderbird discovery/import tests build synthetic temp
  profiles; IMAP/Graph tests inject scripted fake transports. Pipeline tests total **282** now,
  including `test_pst_adapter.py` (10), `test_eml_adapter.py` (12),
  `test_gmail_takeout_adapter.py` (8), `test_mbox_common.py` (8),
  `test_mbox_file_adapter.py` (6), `test_thunderbird_adapter.py` (7),
  `test_imap_adapter.py` (16), and `test_graph_adapter.py` (25). New Rust workflow-seam contract
  suites run the real embedded interpreter with temporary Workspaces, injected in-memory
  credential store, and fake transports: `outlook_pst_contract.rs` (7),
  `outlook_new_pst_contract.rs` (5), `import_again_contract.rs` (6),
  `gmail_takeout_contract.rs` (5), `thunderbird_source_contract.rs` (6),
  `mbox_file_contract.rs` (5), `eml_files_contract.rs` (4), `imap_contract.rs` (9), and
  `graph_contract.rs` (10); the shared catalog contract test lives in
  `source_catalog_contract.rs` (1) with fixtures/helpers in `tests/support/mod.rs` (per-adapter
  suites assert only their own Source Type). Overall `cargo test` is 26 unit + 186 contract tests.
  Frontend Vitest is 255 tests across 33 files; Source Type catalog fixtures live in
  `src/sourceCatalogTestFixtures.ts`, and secret DOM assertions use
  `src/test/secretAssertions.ts`. No test downloads models, opens a network socket, contacts a
  live account, or reads real mail; a live desktop click-through and real account/new-Outlook
  `.pst` validation remain manual follow-ups.
- **Wheels/notices and deferred items:** no new Python wheels or third-party notices were added
  (`pipeline/requirements.txt` still has the seven existing wheels; new Adapters use stdlib only).
  Gmail OAuth, Outlook for Mac `.olm`, `/refresh` reconciliation, KPIs, `/unlearn`, Stage 5
  evaluation/regression, export, installer/signing, and optional paid Provider UI remain deferred
  or open per [PLAN.md](../PLAN.md); Microsoft Graph work/school tenants may require admin
  consent; live IMAP/Graph sign-in/fetch and real new-Outlook `.pst` import are manual validation
  follow-ups.

## Notes

- **UI vocabulary (glossary):** user-facing copy uses "Checkpoint" (not approval/gate) and
  "Lesson(s)" (not rules). Stable wire contracts, storage fields, JSON keys, commands, and tests
  retain their historical names (`rules`, `rule`, `rule_added`, `approved`, `approvedAt`,
  `approve_checkpoint1`, `/lessons` paths) so existing workspaces and callers stay compatible.
- Free tier is "for a limited time" and CLI-only (ADR 0002); the 429 state carries a
  switch-to-NVIDIA-NIM-fallback hint and one-click switch button.
- Not-signed-in detection keys on OpenCode's `provider.auth` error type, HTTP 401, and auth
  message patterns (`opencode auth login`, etc.); contract tests cover the fixtures. The real
  account was signed in, so that state was not reproduced by logging out.
- The Workspace setup wizard was verified through Rust workflow-seam tests, Vitest UI tests,
  TypeScript/Vite build, and cargo test; a live desktop window run-through of ticket 02 was not
  performed in this session.
