# PLAN — Email Style Agent (Windows app)

Status: **v1 implemented (2026-12-15) — tickets 01–21 done on `feat/v1`; portable build + device proof in
[docs/device-proof-v1.md](docs/device-proof-v1.md).** Manual follow-ups: real Outlook Sent-Items `.pst` export,
live NVIDIA NIM key test, retry model-backed Analyze/Draft/Reply after the free-tier 429 clears. Decision sheet: [docs/design-review-2026-12-14.md](docs/design-review-2026-12-14.md) ·
Vocabulary: [GLOSSARY.md](GLOSSARY.md) · ADRs: [docs/adr/](docs/adr/) · Research:
[research/windows-email-app-research.md](research/windows-email-app-research.md) (incl. 2026-12-14
addendum) · Functional spec: [docs/ORIGINAL_SPEC.md](docs/ORIGINAL_SPEC.md).

## 1. Goal

A Windows desktop app that learns my voice from my sent mail, drafts and replies in my voice,
suggests past answers/values, and improves from feedback — with a streamlined native UI instead of a
chat prompt. The model is **OpenCode's free DeepSeek V4.1 Flash**, called through the OpenCode CLI
(the free tier is client-gated to OpenCode; verified live). v1 is for **me only**; packaging and
sharing come in v1.1.

## 2. Locked decisions (2026-12-14)

| Area | Decision |
|---|---|
| Model role | **Writer-only.** The model never calls tools, reads files, or runs scripts. The App runs the deterministic pipeline, assembles prompts, and receives text. OpenCode is invoked with a deny-all agent. |
| Model & runtime | Default: `opencode/deepseek-v4.1-flash-free` (DeepSeek V4.1 Flash 1017, $0, 200K context, zero-retention provider, "for a limited time") via `opencode run --format json` spawned per Composer call; stored OpenCode auth; no key, no key UI. Free tier is CLI-only — the raw service API returns 429. |
| Fallback | NVIDIA NIM direct HTTP (`deepseek-ai/deepseek-v4.1-flash`, `https://integrate.api.nvidia.com/v1`, `nvapi-` key, free trial ~1,000 credits / 40 RPM secondary). One-click profile in Settings. OpenCode Go / DeepSeek official / Ollama optional later. |
| Privacy | Two zones. Absolute routing guarantee + best-effort redaction with zero-hit audit and mandatory human review gates. Unknown capitalized names masked by default; typed freeform fields auto-redacted with a per-field "send as typed" toggle. Raw edits in Private Zone; redacted copies in `feedback/` for lessons. |
| At rest | Windows account ACLs + BitLocker advisory; no app crypto. Fallback keys in Windows Credential Manager. Workspaces inside known sync roots are blocked unless explicitly overridden. |
| Stack | Tauri 2 + React/TS/Vite frontend + Rust core; embedded CPython 3.13.17 sidecar (build-time vendored wheels, no runtime pip); WebView2. *(Carried from the prior approved plan; not re-asked.)* |
| Prompts | App defaults + optional per-Workspace overrides. `AGENTS.md`, `opencode.json`, `.opencode/commands/` are generated compatibility artifacts, not the source of truth. |
| Mail import | **Outlook classic PST first**: user exports Sent Items to `.pst`; App converts to `.eml` via `libpff-python` (LGPL-3.0, alpha; MIT Rust `outlook-pst` fallback). Adapters only produce `.eml`; every email carries `source_id` from day one; "Add source" list with other providers "coming later". |
| v1 scope | **Core first:** Stages 0–4, 6–7, basic learning loop (pick/edit/suggestion logging, weights, lessons, snapshots, changelog). **v1.1:** Stage 5 evaluation/regression, `/refresh` reconciliation, `/unlearn`, KPI dashboard, export, installer/signing, OpenCode install button, more adapters (Gmail Takeout, IMAP read-only, Thunderbird, Graph). Full parity remains the destination. |
| TUI | Compatibility only: folder is plain/readable and artifacts are generated, but the TUI path is not release-tested. |
| Embeddings | Download on first use (size + license shown, checksum). `fastembed` ONNX: try `intfloat/multilingual-e5-small` int8 custom model (113 MiB); fallback built-in `paraphrase-multilingual-MiniLM-L12-v2` (220 MB); torch rejected (~1.2 GiB). |
| UI | English chrome in v1; Arabic content rendered with full RTL/fonts; logical CSS properties from day one. |

## 3. Architecture

```
┌────────────────────────── Windows app (Tauri 2) ──────────────────────────────┐
│ Web frontend (React/TS): wizard · import · review · draft · reply · dashboard  │
│ Rust core: sidecar supervision · OpenCode CLI runner · native dialogs · files  │
│            ENFORCES: only Safe Zone text is ever placed into a prompt          │
└──────────┬──────────────────────────────────┬─────────────────────────────────┘
           │ spawn per Composer call          │ stdio + files
┌──────────▼─────────────────────┐   ┌────────▼──────────────────────────────┐
│ opencode run --format json     │   │ Python pipeline (embedded 3.13.17)    │
│ deny-all agent · free model    │   │ spec scripts + tests, provider-agnostic│
└──────────┬─────────────────────┘   └────────┬──────────────────────────────┘
           │ stored OpenCode auth             │ reads/writes
           │ (free tier is CLI-only)          │
┌──────────▼──────────────────────────────────▼──────────────────────────────┐
│ Workspace (user-chosen, non-synced)                                        │
│ data/private/  raw .eml, maps, facts, raw edits — model NEVER sees         │
│ data/safe/ + profile/ + drafts/ + feedback/ + tests/ + prompts/            │
│ generated: AGENTS.md · opencode.json · .opencode/commands/                 │
└────────────────────────────────────────────────────────────────────────────┘
   Paid fallback profile: Rust core → direct HTTPS to OpenAI-compatible endpoint
```

Key points:

- **The App is the trusted privacy boundary.** It may read the Private Zone to *display to the user
  only* (side-by-side review, unredacted-candidates review, restore dialog, real-values view); those
  values never travel to the model or to a prompt.
- **Writer-only model.** Prompts are App-owned defaults with optional Workspace overrides. The CLI is
  called with a deny-all agent so no tool surface reaches the model; validated in M1.
- **OpenCode CLI runner.** Per Composer call: `opencode run --format json --model
  opencode/deepseek-v4.1-flash-free --agent <writer> --archived` (exact flag wiring validated in M1).
  Parse `text` events, surface `step_finish.cost`/tokens, handle free-limit/429 and CLI-missing/auth
  errors. No service API, no key UI for the free path.
- **Paid fallback.** Settings provider profile: NVIDIA NIM (OpenAI-compatible) called directly from
  Rust; key in Credential Manager; error hints on 402/429 with one-click switch.
- **Determinism stays in Python.** Parse/redact/index/retrieve/stats/checks/suggestions are the
  spec's scripts on embedded Python; the model is used only for qualitative analysis and writing.
- **Dual entry is compatibility, not a promise.** The Workspace keeps the spec's structure with
  generated `AGENTS.md` / commands; no TUI parity testing.
- **Dual-zone learning inputs.** Raw edit/final copies live in `data/private/edits/`; redacted pairs
  in `feedback/` feed lessons.
- **Suggestions UI.** Native picker: value + provenance (times used, last used, recipient
  categories) + sensitivity class; LOW values with counts, MASKED as placeholders only; real values
  only in an App-only screen.

## 4. Original stages → app features

| Spec stage | App feature | Release |
|---|---|---|
| 0 Setup/questions | First-run wizard: provider (Outlook default, others listed as coming later), names/addresses (Latin + Arabic), resumable via `setup_state.json` | v1 |
| 1 Provider adapter | Outlook classic PST → Sent Items → `.eml` via `libpff-python`; sent verification with counts; `source_id`; future adapters additive | v1 |
| 2 Parse/sanitize/redact | Pilot (~50) → audit report → native side-by-side + unknown-name candidates review → approve → full run; Diagnostics runs the test suite | v1 |
| 3 Hybrid index | Index build with progress; embedding download behind approval; FTS5 + numpy cosine | v1 |
| 4 Analyze | Stats dashboard (incl. Arabic script habits), Style Profiles, recipient categories (confirm/rename), types × variations, Answer Bank with sensitivity editor | v1 |
| 5 Validate/regression | Holdout drafts vs reality, regression set + baseline tracking | v1.1 |
| 6 Draft | Type/language/recipient/context → 3 Options side-by-side, Voice + Fact Check badges, Suggestion picker, placeholders highlighted, saved to `drafts/` + `feedback/pending.json` | v1 |
| 7 Reply | Incoming email → local redaction → redacted preview → 3 replies verified against every question → Restore dialog | v1 |
| 8 Learning loop | Picks/edits logged; lessons; snapshots + CHANGELOG; unlearn / refresh (drift) / KPIs | basic in v1; rest v1.1 |
| 9 Lockdown | Generated `opencode.json` permissions as a compatibility layer behind the App's boundary | v1 |
| 10 Entry points | Workspace README + generated commands; terminal conveniences become App features or scripts | v1 |

## 5. Repo layout (app project)

```
H:\work\email\
├── PLAN.md · GLOSSARY.md · docs/ (ORIGINAL_SPEC.md, design-review-2026-12-14.md, adr/, …)
├── research/windows-email-app-research.md
├── app/                    # Tauri 2 app
│   ├── src/                # React/TS frontend
│   └── src-tauri/          # Rust core (CLI runner, sidecars, provider profiles, zone enforcement)
├── pipeline/               # the spec's Python scripts + tests (shipped with the app)
└── dev-workspace/          # gitignored; scratch workspace the app manages during dev
```

## 6. Dev environment (checked 2026-12-14)

- Node v22.22.2 / npm 10.8.1 ✓ · Python 3.13.15 ✓ · OpenCode v2.5.1 ✓ · winget v1.30.320 ✓ ·
  WebView2 present ✓ · classic Outlook installed ✓ (`Office16\OUTLOOK.EXE`) · new Outlook not
  installed.
- **Free model validated live:** `opencode run --model opencode/deepseek-v4.1-flash-free --archived`
  → `OK`, `step_finish.cost = 0`; `--format json` emits `step_start` / `text` / `step_finish`. Raw
  service API (`POST /api/experimental/generate/text`, `model: {id, providerID}`) returns 429 for the
  free model while the CLI works. Output shape is event JSON, not token deltas.
- **PST wheel:** `libpff-python` 20261030 cp313-win_amd64 wheel imports in the 3.13.17 embeddable;
  actual parsing validated in M2. (`pypff` on PyPI is a different project — do not use.)
- **Embeddable Python:** 3.13.17 x64 zip (latest fetchable; 3.13.18 → 404) has SQLite 3.50.4 with
  FTS5 verified.
- **Embeddings:** fastembed 0.9.1 + onnxruntime 1.32.0 stack 133.7 MiB; e5-small int8 113 MiB custom;
  MiniLM-L12-v2 220 MB built-in.
- **Missing (M1 blocker):** Rust toolchain and MSVC C++ Build Tools. Installable via winget; account
  is in Administrators (UAC-elevatable), so approval prompt is expected. WebView2 needs nothing.

## 7. Milestones

- **M0 — Research + design review: DONE (2026-12-14).** Free OpenCode model found and tested; CLI-only
  constraint verified; PST/embedding/Python facts checked; decision tree closed.
- **M1 — Free pipe proof:** install Rust + MSVC (approval); scaffold `app/` (Tauri 2 + React-TS);
  Settings shell; spawn `opencode run --format json` with a deny-all agent on the free model; parse
  `text` events, show output/cost, handle limit/429 and CLI-missing/auth errors. No Workspace, no
  mail. Validates deny-all `--agent` wiring.
- **M2 — Workspace + Outlook import + redaction:** Workspace creation (sync-root guard), embedded
  Python sidecar, Outlook PST Adapter (`libpff-python`), `source_id`, Sent verification, pilot
  redaction, audit + native review screens (Stages 0–2).
- **M3 — Index + analysis:** `build_index`, embedding download approval + e5-small/MiniLM smoke test,
  stats dashboards, profiles, Answer Bank, checkpoints (Stages 3–4).
- **M4 — Draft screen:** 3 Options, both checks, Suggestion picker, drafts persistence (Stage 6).
- **M5 — Reply screen:** incoming redaction, question verification, Restore dialog (Stage 7).
- **M6 — Basic learning loop:** pick/edit/suggestion logging, weights, lessons, snapshots, changelog
  (Stage 8 logging; no regression gating yet).
- **M7 — v1 hardening:** portable build, README, clean run-through; no installer or signing.
- **v1.1 — Parity & sharing:** Stage 5 evaluation/regression, `/refresh` (IMAP adapter or repeat PST)
  + reconciliation, `/unlearn`, KPI dashboard, export; NSIS installer, signing decision, OpenCode
  install button; Gmail Takeout / IMAP / Thunderbird / Graph adapters; optional paid providers UI.

Every milestone ends with a runnable build and `pipeline` tests green.

## 8. Resolved by research — and still open

Resolved (details + sources in [research/windows-email-app-research.md](research/windows-email-app-research.md) and its addendum):

- OpenCode offers the exact target model free (`opencode/deepseek-v4.1-flash-free`), CLI-only.
- `opencode run --format json` is the free runtime; raw service API is gated (429).
- OpenCode Go is $10/mo (optional, not default); DeepSeek official is paid; OpenRouter has no free
  DeepSeek; NVIDIA NIM free trial is the fallback.
- `libpff-python` replaces `pypff` for PST; wheel verified in embeddable Python.
- fastembed lacks e5-small built-in; int8 custom / MiniLM fallback sizes measured.
- Embeddable Python 3.13.17 has FTS5; Tauri 2 facts as researched.

Still open (close during implementation):

1. **Free-tier longevity/terms** — "limited time"; fallback NIM profile ships; re-check terms before
   sharing a CLI-wrapping App.
2. **NIM trial-credit size/expiry** (secondary: ~1,000 credits / 40 RPM) — Settings hint on 402/429,
   one-click switch.
3. **M1 deny-all agent validation** — confirm `opencode run --agent` exposes no tools; else generate
   a config/command that does.
4. **M2 PST validation** — actual `libpff-python` parse + `.eml` reconstruction on synthetic and real
   PST; LGPL static-link question only when sharing.
5. **M3 embedding smoke test** — e5-small int8 custom compatibility and retrieval quality vs MiniLM;
   show download size before approval.
6. **PST export policy** — if blocked by org policy, fall back to Thunderbird OAuth route or Graph.
7. **Signing/SmartScreen** — deferred to v1.1.
8. **BitLocker advisory** — status check may be limited without elevation; advisory only.

## 9. Naming

Working title: **Email Style Agent**. Rename anytime before packaging. The OpenCode repo asks
third-party projects with "opencode" in their name to state they are unaffiliated — our name avoids
it, but About/README should still say "built on OpenCode (MIT), not affiliated with the OpenCode
team".
