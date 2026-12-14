# 01: Free-model pipe in the app shell

**What to build:** A launchable Windows app in which the Settings screen can run a real free-model test: the core spawns the OpenCode CLI on `opencode/deepseek-v4.1-flash-free` as a writer-only, deny-all agent, parses the JSON event stream, and shows the reply text, token usage, and cost. CLI-missing, not-logged-in, and free-limit/429 failures each surface a clear, actionable message. This ticket also establishes the headless workflow-contract test harness with a fake Composer that records every prompt.

**Blocked by:** None (can start immediately).

**Decision refs:** Q1, Q4, Q20 · ADR 0001, ADR 0002

**Status:** ready-for-agent

- [ ] App window opens on Windows from the Tauri dev build; Settings shows the default free OpenCode model profile and a "Test free model" action.
- [ ] The test action invokes the OpenCode CLI in JSON event mode with the free model and a generated deny-all agent; reply text from parsed events appears in the UI, and final cost/tokens are displayed (cost 0 while free).
- [ ] Failures map to distinct user-readable states: OpenCode missing, not signed in, free usage limit/429 (with a switch-to-fallback hint), and malformed/empty output.
- [ ] Workflow-seam tests run the core headlessly against the fake Composer and cover success, multiple text events, each error mapping, and that every invocation uses the deny-all agent.
- [ ] No API key, credential entry, or direct provider HTTP exists on the free path.
