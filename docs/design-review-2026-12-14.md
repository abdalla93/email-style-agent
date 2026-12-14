# Design review — 2026-12-14

Status: **closed — awaiting the explicit go token.** Decision sheet for the design tree; pairs with
[PLAN.md](../PLAN.md), [GLOSSARY.md](../GLOSSARY.md), and [ADRs](adr/).

## Decision sheet

| # | Question | Answer |
|---|---|---|
| Q1 | Model's role | **(a) Writer-only** — no tools, file reads, or script execution; App runs the Python pipeline, builds prompts, model returns text. |
| Q2 | TUI / dual entry | **(b) Compatibility, not a promise** — folder stays plain and readable; `AGENTS.md` + `.opencode/commands/` generated from prompt sources; TUI path not release-tested. |
| Q3 | v1 scope | **(b) Core first** — Stages 0–4, 6–7, basic learning loop (pick/edit/suggestion logging, weights, lessons, snapshots, changelog). v1.1: Stage 5 evaluation/regression, refresh, unlearn, KPIs, export. Full parity remains the destination. |
| Q4 | Target user | **(a) Me only** for v1; installer, signing, OpenCode install button deferred to v1.1. |
| Q5 | Privacy promise | **(a)** Absolute routing guarantee (Private Zone never routed to the model) + best-effort redaction with zero-hit audit and mandatory human review gates; wording *"redacted before any model call; you review the redaction first"*. |
| Q6 | Redaction strictness / typed input | Mask unknown capitalized names by default; typed freeform fields auto-redacted with a per-field "send as typed" toggle; local mapping kept so suggestions/restore work. |
| Q7 | Edit logs | **(b)** Raw edits/finals in Private Zone (`data/private/edits/`); redacted copies in `feedback/` feed lessons. |
| Q8 | UI language | **(a)** English chrome v1; Arabic content with full RTL/fonts; logical CSS properties from day one. |
| Q9 | Workspace location | **(b)** Block known sync roots (OneDrive, Dropbox, …), explicit typed override; local default; App-owned backup of profile/maps/facts. |
| Q10 | Vocabulary | Accepted in full → [GLOSSARY.md](../GLOSSARY.md). |
| Q11 | Mail provider | Gmail → **changed to Outlook**; classic Outlook is installed on this PC; see Q22'. |
| Q12 | Runtime | Originally (b) direct HTTP → **superseded by Q19–Q20**: free model is CLI-only. |
| Q13 | Prompt ownership | **(c)** App defaults + optional per-Workspace overrides; commands/AGENTS.md generated from the same sources. |
| Q14 | Embeddings | Download on first use with size/license shown; `fastembed` ONNX; try `intfloat/multilingual-e5-small` int8 custom model (113 MiB), fallback built-in `paraphrase-multilingual-MiniLM-L12-v2` (220 MB); torch rejected (~1.2 GiB). |
| Q15 | At rest | **(a)** Windows account ACLs + BitLocker/device-encryption advisory; no app-level crypto; fallback keys in Windows Credential Manager. |
| Q16 | Existing auth | OpenCode provider auth stored on this machine (OpenCode Go, OpenCode, DeepSeek). |
| Q17 | Credential path | Originally OpenCode Go API key → **superseded**: free path needs no key; NVIDIA NIM key only when the fallback profile is used. |
| Q18 | M1 acceptance | Originally direct-HTTP pipe proof → **superseded by Q20**: free CLI pipe proof. |
| Q19 | What "free" means | **(c)** OpenCode free-tier model → `opencode/deepseek-v4.1-flash-free` = DeepSeek V4.1 Flash 1017, $0, 200K context, zero-retention provider, "for a limited time". |
| Q20 | Free runtime | **(a)** App spawns `opencode run --format json` per Composer call with a deny-all agent; parses `text` events; handles 429/limit; M1 proves this pipe. No key UI. |
| Q21 | Paid fallback | **(a)** NVIDIA NIM free trial (`deepseek-ai/deepseek-v4.1-flash`, `nvapi-` key, ~1,000 credits / 40 RPM secondary) as the one-click fallback profile; direct HTTP. OpenCode Go / DeepSeek / Ollama optional later. |
| Q22 | Gmail route | (a) Takeout → **void** (provider changed). |
| Q22' | Outlook route | **(a)** Classic Outlook PST export (Sent Items) → App converts to `.eml` via `libpff-python`; no credentials/network; validated in M2; MIT Rust `outlook-pst` fallback; LGPL note for sharing. |
| Q23 | Multi-source | **(a)** `source_id` on every email from day one; "Add source" UI with Outlook enabled and Gmail/IMAP/Thunderbird listed as coming later. |
| Q24 | Adapter boundary | **(a)** Adapters only fetch/convert to `.eml`; shared pipeline owns parse, redact, index, metadata. |

## Carried from the prior approved plan (not re-asked)

- Stack: Tauri 2 + React/TS/Vite + Rust core; embedded Python 3.13.17 sidecar; WebView2.
- Working title: **Email Style Agent**.

## Facts that shaped decisions (2026-12-14)

- Free model works via `opencode run` (cost 0; JSON events); raw service API returns 429 for free
  models — see [ADR 0002](adr/0002-opencode-cli-free-runtime.md).
- `libpff-python` 20261030 cp313-win_amd64 wheel imports in the 3.13.17 embeddable; actual PST
  parsing not yet exercised.
- `fastembed` 0.9.1 lacks e5-small built-in; int8 custom ONNX 113 MiB; MiniLM fallback 220 MB.
- 3.13.17 embeddable SQLite 3.50.4 has FTS5 working.
- Classic Outlook present at `C:\Program Files\Microsoft Office\Office16\OUTLOOK.EXE`; new Outlook
  app not installed.
- Rust toolchain and MSVC Build Tools missing; account is in Administrators (UAC-elevatable).

## Open items (flagged, not blocking the tree)

1. **Free-tier longevity and terms** — "free for a limited time"; fallback NIM profile ships. Re-check
   terms before sharing a CLI-wrapping app.
2. **NIM trial credits/expiry** — secondary-verified (~1,000 credits, 40 RPM); show a Settings hint on
   402/429 and offer one-click profile switch.
3. **M1 prerequisites & validation** — install Rust + MSVC via winget (UAC approval); validate that
   `opencode run --agent <deny-all>` really exposes no tools; if not, generate a config/command that does.
4. **M2 PST validation** — actual `libpff-python` parsing/`.eml` reconstruction on synthetic + real PST;
   LGPL-3.0 static-link question only if the App is ever shared.
5. **M3 embedding smoke test** — custom e5-small int8 compatibility and retrieval quality vs MiniLM;
   show download size before approval.
6. **PST export policy** — if org policy blocks export, fall back to Thunderbird OAuth route or Graph.
7. **Signing / SmartScreen** — deferred to v1.1.
8. **BitLocker advisory** — status check may be limited without elevation; advisory only.

## Confirmation gate

Implementation (M1) starts only on an explicit standalone go-ahead: *confirmed*, *go*, or *build it*.
A per-question answer is not a go-ahead.
