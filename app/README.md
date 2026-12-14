# Email Style Agent — App (Tauri 2 + React/TS + Rust)

Tickets 01, 02, 03, 04, 05: free-model pipe, NVIDIA NIM fallback profile, first-run Workspace
setup, the bundled Python pipeline + Diagnostics screen, and App-owned prompt templates with
per-Workspace overrides plus generated compatibility artifacts in the app shell. Settings shows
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

## Test

First vendor the embedded Python bundle on the build machine (once per checkout; `pipeline/vendor/` is gitignored):

```powershell
python pipeline/scripts/vendor_python.py
python pipeline/scripts/vendor_wheels.py
```

Then:

```powershell
cd app
npm test                    # frontend Vitest UI tests (47 tests: free profile, provider profiles/NIM, Workspace setup, Diagnostics, prompt editor)
npm run build               # tsc + vite build
cd src-tauri
cargo test                  # headless core/workflow-contract tests (7 unit + 60 contract, incl. the real embedded interpreter)
```

Keep Rust build output off the tight C: drive if needed by setting
`CARGO_TARGET_DIR` (for example `H:\work\email-target\ticket-02`).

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

## Notes

- Free tier is "for a limited time" and CLI-only (ADR 0002); the 429 state carries a
  switch-to-NVIDIA-NIM-fallback hint and one-click switch button.
- Not-signed-in detection keys on OpenCode's `provider.auth` error type, HTTP 401, and auth
  message patterns (`opencode auth login`, etc.); contract tests cover the fixtures. The real
  account was signed in, so that state was not reproduced by logging out.
- The Workspace setup wizard was verified through Rust workflow-seam tests, Vitest UI tests,
  TypeScript/Vite build, and cargo test; a live desktop window run-through of ticket 02 was not
  performed in this session.
