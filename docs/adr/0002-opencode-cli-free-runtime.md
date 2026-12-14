# OpenCode CLI is the runtime for the free model

Status: accepted (2026-12-14)

The default model is OpenCode's free `opencode/deepseek-v4.1-flash-free` (DeepSeek V4.1 Flash 1017, $0, 200K context, zero-retention provider). OpenCode gates free-tier chat models to its own client: on 2026-12-14 `opencode run --model opencode/deepseek-v4.1-flash-free --archived` returned `OK` with `step_finish.cost = 0`, while the raw service API `POST /api/experimental/generate/text` returned HTTP 429 "Free usage limit reached. Free models work in OpenCode" for the same model. The App therefore spawns `opencode run --format json` per composition and parses its `text` events.

## Considered Options

- **Direct HTTP to OpenCode Console / OpenAI-compatible gateway** — rejected for the free tier: docs say free chat models require OpenCode, and the raw API refused the call.
- **OpenCode service API (`/api/experimental/generate/text`)** — rejected for the free tier for the same reason; endpoint shape was still verified.
- **Paid direct HTTP now (NIM / OpenCode Go / DeepSeek)** — kept as fallback profile only; not free.

## Consequences

- No API key or key UI is needed for the free path; the stored OpenCode account auth is used.
- Each call pays CLI startup plus ~10k input tokens of OpenCode scaffolding (cost 0 while free).
- The free tier is "for a limited time"; `opencode run` output and limit errors must be surfaced, and a paid fallback profile (NVIDIA NIM first) talks directly to an OpenAI-compatible endpoint.
- Wrapping the CLI in a shared app may need a terms re-check; v1 is self-use only.
