# PLAN — Email Style Agent (Windows app)

Status: **v1 implemented (2026-12-15) — tickets 01–21 done on `feat/v1`; portable build + device proof in
[docs/device-proof-v1.md](docs/device-proof-v1.md). Mail Source expansion (2026-12-16) — tickets 01–11 implemented:
eight Source Types, generalized Source workflow, native file/folder picker, Import again with atomic replacement,
optional read-only Network Sources per [ADR 0005](docs/adr/0005-readonly-network-sources.md), and the integrated
model-free Windows device proof recorded in [docs/device-proof-mail-expansion.md](docs/device-proof-mail-expansion.md).**
Manual follow-ups: real classic Outlook and real new-Outlook Sent `.pst` exports, live IMAP and Microsoft Graph
sign-in/fetch and Entra admin consent, live NVIDIA NIM key test, retry model-backed Analyze/Draft/Reply after the
free-tier 429 clears; Gmail OAuth, `.olm`, and `/refresh` remain deferred. Decision sheets:
[docs/design-review-2026-12-14.md](docs/design-review-2026-12-14.md) and
[docs/design-review-2026-12-16.md](docs/design-review-2026-12-16.md) · Vocabulary: [GLOSSARY.md](GLOSSARY.md) · ADRs:
[docs/adr/](docs/adr/) · Mail expansion spec: [.scratch/mail-source-expansion/spec.md](.scratch/mail-source-expansion/spec.md) ·
Research: [research/windows-email-app-research.md](research/windows-email-app-research.md) (incl. 2026-12-14 addendum) ·
Functional spec: [docs/ORIGINAL_SPEC.md](docs/ORIGINAL_SPEC.md).

Sections 1–8 record the 2026-12-14 v1 baseline and milestone history with the mail-source rows updated where the
2026-12-16 expansion superseded them; section 10 records the expansion in detail.

## 1. Goal

A Windows desktop app that learns my voice from my sent mail, drafts and replies in my voice,
suggests past answers/values, and improves from feedback — with a streamlined native UI instead of a
chat prompt. The model is **OpenCode's free DeepSeek V4.1 Flash**, called through the OpenCode CLI
(the free tier is client-gated to OpenCode; verified live). v1 is for **me only**; packaging and
sharing come in v1.1.

## 2. Locked decisions (2026-12-14; mail expansion 2026-12-16)

| Area | Decision |
|---|---|
| Model role | **Writer-only.** The model never calls tools, reads files, or runs scripts. The App runs the deterministic pipeline, assembles prompts, and receives text. OpenCode is invoked with a deny-all agent. |
| Model & runtime | Default: `opencode/deepseek-v4.1-flash-free` (DeepSeek V4.1 Flash 1017, $0, 200K context, zero-retention provider, "for a limited time") via `opencode run --format json` spawned per Composer call; stored OpenCode auth; no key, no key UI. Free tier is CLI-only — the raw service API returns 429. |
| Fallback | NVIDIA NIM direct HTTP (`deepseek-ai/deepseek-v4.1-flash`, `https://integrate.api.nvidia.com/v1`, `nvapi-` key, free trial ~1,000 credits / 40 RPM secondary). One-click profile in Settings. OpenCode Go / DeepSeek official / Ollama optional later. |
| Privacy | Two zones. Absolute routing guarantee + best-effort redaction with zero-hit audit and mandatory human review gates. Unknown capitalized names masked by default; typed freeform fields auto-redacted with a per-field "send as typed" toggle. Raw edits in Private Zone; redacted copies in `feedback/` for lessons. **Local exports stay offline; Network Sources connect read-only only when you add one.** Network Sources are opt-in, read-only, never sync in the background, and store Source Credentials only in Windows Credential Manager with non-secret connection profiles in the Private Zone (ADR 0005). |
| At rest | Windows account ACLs + BitLocker advisory; no app crypto. NVIDIA NIM fallback key and per-Source Source Credentials live in Windows Credential Manager; non-secret Network Source connection profiles (`data/private/sources/<source_id>.json`) stay in the Private Zone. Workspaces inside known sync roots are blocked unless explicitly overridden. |
| Stack | Tauri 2 + React/TS/Vite frontend + Rust core; embedded CPython 3.13.17 sidecar (build-time vendored wheels, no runtime pip); WebView2; Tauri dialog plugin for the native file/folder picker. *(Carried from the prior approved plan; not re-asked.)* |
| Prompts | App defaults + optional per-Workspace overrides. `AGENTS.md`, `opencode.json`, `.opencode/commands/` are generated compatibility artifacts, not the source of truth. |
| Mail import | **Expanded 2026-12-16 (design review Q25–Q37, ADR 0004/0005):** eight Source Types in the Add source catalog — Outlook (classic desktop) `.pst`, Outlook (new for Windows) mail-only `.pst`, Gmail / Google Workspace Takeout (`.mbox`/`.zip`/`.tgz`/folder), MBOX file, EML files (folder or `.zip`), Thunderbird local profile/Sent mbox, IMAP (read-only), and Microsoft 365 / Outlook.com (read-only, Microsoft Graph). One generalized Source Adapter workflow seam owns catalog, add/preview/confirm/import/Import again/Forget credentials, Safe Zone registry schema v1 (`data/safe/sources.json`), stable per-type `source_id`, and safe error presentations. Every Adapter only converts Sent mail to plain `.eml` files + `import_manifest.jsonl` in `data/private/eml/<source_id>/`; previews and explicit confirmation precede any write; Import again atomically replaces a Source's `.eml` set under the same `source_id`. PST uses `libpff-python`; all new Adapters use Python standard-library modules only (no new wheels/notices). Network Sources are optional and read-only (IMAP app-password presets/custom TLS with `EXAMINE`/`BODY.PEEK[]`; Graph device-code sign-in with a user-supplied free Entra client ID, GET-only under `Mail.Read`). Native Windows file/folder picker with editable/pasteable path fallback. |
| v1 scope | **Core first:** Stages 0–4, 6–7, basic learning loop (pick/edit/suggestion logging, weights, lessons, snapshots, changelog), plus the 2026-12-16 mail Source expansion (eight Source Types, picker, Import again, optional read-only Network Sources). **v1.1:** Stage 5 evaluation/regression, `/refresh` reconciliation, `/unlearn`, KPI dashboard, export, installer/signing, OpenCode install button, optional paid Provider UI, and Gmail OAuth / Outlook for Mac `.olm` support. Full parity remains the destination. |
| TUI | Compatibility only: folder is plain/readable and artifacts are generated, but the TUI path is not release-tested. |
| Embeddings | Download on first use (size + license shown, checksum). `fastembed` ONNX: try `intfloat/multilingual-e5-small` int8 custom model (113 MiB); fallback built-in `paraphrase-multilingual-MiniLM-L12-v2` (220 MB); torch rejected (~1.2 GiB). |
| UI | English chrome in v1; Arabic content rendered with full RTL/fonts; logical CSS properties from day one. |

## 3. Architecture

```
┌────────────────────────── Windows app (Tauri 2) ──────────────────────────────┐
│ Web frontend (React/TS): wizard · mail sources picker/import · review · draft  │
│            reply · dashboard                                                   │
│ Rust core: sidecar supervision · OpenCode CLI runner · native dialogs · files  │
│            generalized Source workflow + SourceAdapterRegistry · credential    │
│            store (Windows Credential Manager) · Private Zone profile store     │
│            ENFORCES: only Safe Zone text is ever placed into a prompt          │
└──────────┬──────────────────────────────────┬─────────────────────────────────┘
           │ spawn per Composer call          │ stdio + files
┌──────────▼─────────────────────┐   ┌────────▼──────────────────────────────┐
│ opencode run --format json     │   │ Python pipeline (embedded 3.13.17)    │
│ deny-all agent · free model    │   │ spec scripts + tests, provider-agnostic│
│ (optional NIM HTTPS fallback)  │   │ stdlib mail Adapters · PST libpff     │
└──────────┬─────────────────────┘   └────────┬──────────────────────────────┘
           │ stored OpenCode auth             │ reads/writes
           │ (free tier is CLI-only)          │
┌──────────▼──────────────────────────────────▼──────────────────────────────┐
│ Workspace (user-chosen, non-synced)                                        │
│ data/private/  raw .eml, maps, facts, raw edits, source profiles — NEVER   │
│                seen by the model; data/private/eml/<source_id>/ + manifest │
│ data/safe/ + profile/ + drafts/ + feedback/ + tests/ + prompts/            │
│ data/safe/sources.json (Source registry schema v1, metadata only)          │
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
- **Generalized Source Adapter workflow (2026-12-16).** `SOURCE_TYPE_CATALOG` lists the eight Source
  Types in agreed order with stable `source_id` prefixes (`outlook`, `outlook_new`, `gmail`, `mbox`,
  `eml`, `thunderbird`, `imap`, `graph`); `SourceAdapterRegistry` dispatches preview/import to the
  Adapter for the stored Source Type. The shared workflow requires explicit confirmation, stages
  writes under `data/private/eml/.staging-*`, swaps atomically only after conversion and registry
  update succeed, and keeps the previous `.eml` set and manifest on any failed Import again.
  Adapters emit only `.eml` + manifest rows carrying `source_id`; downstream Stages 2–4 stay
  Source-Type-agnostic.
- **Optional read-only Network Sources (ADR 0005).** IMAP and Microsoft Graph connect only on
  explicit user preview/sign-in/import, never in the background. IMAP uses app-password presets
  (Gmail, iCloud, Yahoo, Zoho, Fastmail) or custom host/port/TLS with certificate verification
  always on, discovers Sent folders only via the `\Sent` special-use flag, and uses `EXAMINE` +
  `BODY.PEEK[]`. Graph uses device-code OAuth (`offline_access Mail.Read User.Read`, `common`
  authority) with a user-supplied free Entra client ID, GET-only `sentitems` metadata and raw MIME
  fetches, paging and throttling backoff. Source Credentials live only in Windows Credential
  Manager per Source; non-secret profiles live in the Private Zone; views/logs/errors/response
  bodies never carry secrets; **Forget credentials** deletes one Source's secret idempotently while
  keeping the Source record/profile/imported mail.
- **Native picker and Import again.** File/folder-based Source flows use a native Windows Tauri
  dialog picker behind an injectable frontend dependency, keeping the editable/pasteable path field
  as fallback. Every Source gains Import again with the same preview/confirmation safeguards.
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
| 0 Setup/questions | First-run wizard: local Workspace with sync-root guard, names/addresses (Latin + Arabic), resumable via `setup_state.json` | v1 |
| 1 Source adapter | **Generalized Source workflow (expanded 2026-12-16):** eight Source Types (classic/new Outlook `.pst` via `libpff-python`; Gmail Takeout, MBOX file, EML files, Thunderbird, IMAP, Microsoft Graph via stdlib-only Adapters); catalog + native picker/path fallback; preview/folder-file candidates with total + From-match counts; explicit confirmation; `source_id` + manifest; Import again atomic replacement; optional read-only Network Sources with WCM credentials/Private Zone profiles/Forget credentials | v1 (mail expansion 2026-12-16) |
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
email-style-agent\
├── PLAN.md · GLOSSARY.md · docs/ (ORIGINAL_SPEC.md, design-review-2026-12-14.md, design-review-2026-12-16.md, adr/, …)
├── research/windows-email-app-research.md
├── app/                    # Tauri 2 app
│   ├── src/                # React/TS frontend (incl. Source picker/forms, Mail sources)
│   ├── src-tauri/          # Rust core (CLI runner, sidecars, Source workflow, credential store)
│   └── portable/README.md  # portable user guide copied into the zip
├── pipeline/               # the spec's Python scripts + stdlib mail Adapters + tests
├── scripts/                # bootstrap, check gate, portable verifier, offline release contract check, lints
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
- **Mail expansion facts (2026-12-16):** new Outlook for Windows exports mail only to `.pst` via
  Settings → Files → Export → Get started; Google Takeout Gmail exports use `X-Gmail-Labels` with
  CSV-quoted labels and can split across `.mbox`/archives; Gmail IMAP app passwords require 2-Step
  Verification and are blocked by security-key-only 2SV, Advanced Protection, and some Workspace
  admins; Graph device-code flow works for public clients with delegated `Mail.Read` and a
  user-supplied free Entra client ID, with admin consent possible in work/school tenants. The new
  Adapters use only stdlib modules (`mailbox`, `imaplib`, `email`, `zipfile`/`tarfile`, `urllib`);
  no new wheels or notices were added.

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
- **Mail Source expansion (2026-12-16):** tickets 01–11 implemented: native picker, generalized Source
  workflow, Outlook (new for Windows), Import again atomic replacement, Gmail Takeout, Thunderbird,
  generic MBOX file, EML files, IMAP read-only + credential store/profile/Forget credentials, Microsoft
  Graph read-only, docs/privacy/release contract updates, and the integrated model-free Windows device
  proof in [docs/device-proof-mail-expansion.md](docs/device-proof-mail-expansion.md). Live accounts and
  real classic/new Outlook exports are manual follow-ups, never fabricated.
- **v1.1 — Parity & sharing:** Stage 5 evaluation/regression, `/refresh` reconciliation, `/unlearn`,
  KPI dashboard, export; NSIS installer, signing decision, OpenCode install button; Gmail OAuth and
  Outlook for Mac `.olm` support; optional paid Providers UI.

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
- Mail expansion: new Outlook exports mail-only `.pst`; Gmail Takeout `.mbox` carries `X-Gmail-Labels`
  and split parts; Gmail app passwords exist with restrictions; Graph device-code + delegated
  `Mail.Read` works with a user-supplied free Entra client ID; stdlib-only Adapters need no new
  wheels/notices (2026-12-16).

Still open / manual follow-ups:

1. **Free-tier longevity/terms** — "limited time"; fallback NIM profile ships; re-check terms before
   sharing a CLI-wrapping App.
2. **NIM trial-credit size/expiry** (secondary: ~1,000 credits / 40 RPM) and **live NIM test** — key
   handling verified in tests; a real `nvapi-` key call is a manual follow-up. Settings hint on
   402/429 and one-click switch ship.
3. **M1 deny-all agent validation** — validated through generated config/args and contract tests.
4. **PST validation** — `libpff-python` validated on synthetic classic PST fixtures; real classic
   and real new-Outlook `.pst` exports remain manual checks.
5. **M3 embedding smoke test** — synthetic smoke comparison done; retrieval quality vs MiniLM is not
   a benchmark.
6. **PST export policy** — if blocked by org policy, the Thunderbird/MBOX/EML local export routes and
   optional read-only IMAP/Graph Source Types are implemented fallbacks; Graph work/school tenants
   may still need admin consent.
7. **Signing/SmartScreen** — deferred to v1.1.
8. **BitLocker advisory** — status check may be limited without elevation; advisory only.
9. **Live network Sources** — real IMAP app-password sign-in/fetch and real Microsoft Graph
   device-code sign-in/fetch are manual follow-ups; tests use synthetic fixtures and fake transports.
10. **Deferred features** — Gmail OAuth, Outlook for Mac `.olm`, `/refresh` reconciliation, KPIs,
    `/unlearn`, Stage 5 evaluation/regression, export, installer/signing, and optional paid Provider
    UI remain deferred.

## 9. Naming

Working title: **Email Style Agent**. Rename anytime before packaging. The OpenCode repo asks
third-party projects with "opencode" in their name to state they are unaffiliated — our name avoids
it, but About/README should still say "built on OpenCode (MIT), not affiliated with the OpenCode
team".

## 10. Mail Source expansion (2026-12-16)

Decision refs: design review Q25–Q37, ADR 0003 (two-zone privacy invariant), ADR 0004 (`.eml` Adapter
boundary), ADR 0005 (opt-in read-only Network Sources + per-Source credentials in Windows Credential
Manager). Vocabulary: **Source**, **Source Type**, **File Source**, **Network Source**, **Source
Credentials**, **Adapter**, **Provider** (model service only). Spec:
[.scratch/mail-source-expansion/spec.md](.scratch/mail-source-expansion/spec.md).

**Eight Source Types, all available in this catalog order:**

| Order | Id | Label | Route |
|---|---|---|---|
| 1 | `outlook_pst` | Outlook (classic desktop) | Classic Outlook Sent Items `.pst` export |
| 2 | `outlook_new_pst` | Outlook (new for Windows) | New Outlook mail-only `.pst` export (Settings → Files → Export → Get started) |
| 3 | `gmail_takeout` | Gmail / Google Workspace | Google Takeout `.mbox`/`.zip`/`.tgz`/folder (Sent label + From match, CSV labels, fallback, Message-ID dedupe) |
| 4 | `mbox_file` | MBOX file | Generic `.mbox` files/folder (Sent-named candidates, From match) |
| 5 | `eml_files` | EML files | Folder recursively or `.zip` of `.eml` files (From match, raw-byte copies) |
| 6 | `thunderbird` | Thunderbird | Default local Thunderbird profile discovery or browsed profile/mail folder/plain Sent mbox |
| 7 | `imap` | IMAP (read-only) | Optional Network Source: presets (Gmail, iCloud, Yahoo, Zoho, Fastmail) or custom host/port/TLS; app password |
| 8 | `microsoft_graph` | Microsoft 365 / Outlook.com (read-only) | Optional Network Source: user-supplied free Entra client ID, device-code sign-in, GET-only `sentitems` |

**Shared workflow and boundaries:**

- Safe Zone Source registry stays `data/safe/sources.json` schema version 1 with stable per-type
  `source_id` prefixes and additive Source Types; no migration. Source views expose labels, status,
  counts, paths, and only a boolean saved-credentials status for Network Sources — never secrets or
  addresses in Safe Zone.
- One Source Adapter workflow seam owns catalog, add Source, preview, confirm/import, Import again,
  Forget credentials, load registry, and safe error/outcome presentations. Adapters receive an
  output staging directory and only write `.eml` files + `import_manifest.jsonl` there; the shared
  workflow owns atomic swap into `data/private/eml/<source_id>/` and registry/count/timestamp updates.
  Preview never writes `.eml` files, creates a Source, or persists credentials.
- Native Windows file/folder picker (Tauri dialog plugin, narrow `dialog:allow-open` capability,
  injectable fake in UI tests) plus editable/pasteable path fallback for every file/folder Source.
- Import again works for all eight Source Types, keeps the same `source_id`, and leaves the previous
  `.eml` set/manifest/counts/time byte-for-byte untouched on failure (staging cleanup + rollback).
- Network Sources are optional and read-only. IMAP uses `EXAMINE`/`BODY.PEEK[]` and `\Sent`
  special-use discovery; Graph is GET-only under `Mail.Read`. Secrets live only in Windows Credential
  Manager per Source (`email-style-agent/source/<source_id>`); non-secret connection profiles live
  under `data/private/sources/<source_id>.json`; inputs are masked; secrets never appear in Tauri
  responses, logs, Safe Zone, or errors. **Forget credentials** deletes one Source's secret
  idempotently while keeping the Source record/profile/imported `.eml` files. No background sync or
  scheduling.
- All new Adapters are Python standard-library only; only the existing `libpff-python` wheel remains
  relevant to PST. No new wheels, licenses, or notices.
- Verification: Python adapter suites + Rust workflow-seam contract tests + Vitest UI tests + offline
  release/docs contract check; synthetic fixtures and fake transports only (no live accounts, no
  network in tests). Live Graph/IMAP sign-in/fetch, real new-Outlook `.pst`, real classic PST, Gmail
  OAuth, `.olm`, `/refresh` reconciliation, KPIs, and `/unlearn` are explicit manual/deferred items.
