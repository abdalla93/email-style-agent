# Email Style Agent — App (Tauri 2 + React/TS + Rust)

Ticket 01: free-model pipe in the app shell. Settings shows the default free OpenCode
profile and can run a real writer-only test through the OpenCode CLI.
Ticket 02: first-run Workspace setup wizard (location + sync-root guard, Latin/Arabic display
names, sending addresses, auto-detected OS, resumable `setup_state.json`, two-zone folder
structure).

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

```powershell
cd app
npm test                    # frontend Vitest UI tests (20 tests)
npm run build               # tsc + vite build
cd src-tauri
cargo test                  # headless core/workflow-contract tests (7 unit + 24 contract)
# PowerShell: set CARGO_TARGET_DIR=H:\work\email-target\ticket-02 to keep build artifacts off C:
```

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
  `submit_setup_names`, `submit_setup_addresses`, `complete_workspace_setup`.
- `src-tauri/tests/workspace_setup_contract.rs` — workflow-seam tests against temp dirs:
  fresh creation, resume at each saved step, sync-root block + override, folder structure,
  existing-file preservation, wire format and OS detection (12 tests).
- `src/App.tsx`, `src/App.css` — Settings shell, free profile card, "Test free model" action,
  reply/tokens/cost result, distinct error states with hints; gates first-run setup before
  Settings and reopens into the remembered Workspace.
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

No API key, credential entry, or direct provider HTTP exists on this path: there is no HTTP
client dependency, no frontend `fetch`, and no credential fields.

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
  `feedback/`, `tests/`, `prompts/`. It does not read mail and does not generate
  `AGENTS.md`, `opencode.json`, or `.opencode/commands/` (ticket 05).
- Folder selection uses a path input behind `workspaceApi.ts` (no native dialog plugin added).

## Notes

- Free tier is "for a limited time" and CLI-only (ADR 0002); the 429 state carries a
  switch-to-NVIDIA-NIM-fallback hint. The NIM profile itself is ticket 04.
- Not-signed-in detection keys on OpenCode's `provider.auth` error type, HTTP 401, and auth
  message patterns (`opencode auth login`, etc.); contract tests cover the fixtures. The real
  account was signed in, so that state was not reproduced by logging out.
- The Workspace setup wizard was verified through Rust workflow-seam tests, Vitest UI tests,
  TypeScript/Vite build, and cargo test; a live desktop window run-through of ticket 02 was not
  performed in this session.
