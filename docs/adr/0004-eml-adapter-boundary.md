# Adapters convert to .eml; downstream is provider-agnostic

Status: accepted (2026-12-14)

Every mail Source Adapter only fetches or converts Sent mail into plain `.eml` files in the Private Zone; parsing, redaction, indexing, and metadata stay in the shared Python pipeline. Every email records a `source_id` from day one, and the import screen has an "Add source" list (Outlook enabled, other providers listed as coming later).

## Considered Options

- **Adapters write parsed records directly** — faster per adapter, but every new provider would reimplement parsing, sanitization, and tests.
- **Single-source model now, migrate later** — rejected: adding the second provider would force re-parsing and re-indexing everything.

## Consequences

- A new provider (Gmail Takeout, IMAP read-only, Thunderbird mbox, Graph) is a small converter with fixture tests, not a second pipeline.
- v1 ships the Outlook classic PST Adapter only: user exports Sent Items to `.pst`, the App converts via `libpff-python` (LGPL-3.0, alpha) and verifies Sent counts; actual PST parsing is validated in M2 with synthetic and real exports, with the MIT Rust `outlook-pst` crate as fallback.
- Downstream code must not assume Outlook- or Gmail-specific folders or headers.
