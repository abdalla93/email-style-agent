# Design review — 2026-12-16 (mail Source expansion)

Status: **closed — approved and implemented (2026-12-16). Tickets 01–11 are done on
`feat/mail-source-expansion`; the model-free Windows device proof is recorded in
[device-proof-mail-expansion.md](device-proof-mail-expansion.md).** Decision sheet for the mail Source
expansion tree; pairs with [PLAN.md](../PLAN.md), [GLOSSARY.md](../GLOSSARY.md), and [ADRs](adr/) (new:
[ADR 0005](adr/0005-readonly-network-sources.md)).

## Decision sheet

| # | Question | Answer |
|---|---|---|
| Q25 | Meaning of "Google Docs" | **Gmail / Google Workspace mail only** — not literal Google Docs documents. Takeout `.mbox` tile plus the IMAP preset; no new non-mail corpus. |
| Q26 | Network access boundary | **Allow opt-in read-only network Sources** (IMAP app passwords, Microsoft Graph device-code OAuth) alongside local-export routes for every provider. |
| Q27 | New Outlook route | **Dedicated Outlook (new for Windows) tile** accepting its mail-only `.pst` export (Settings → Files → Export) through the existing PST Adapter, plus Thunderbird/mbox fallback. |
| Q28 | Local-file adapters | Add **Gmail/Google Workspace Takeout `.mbox`**, **generic MBOX file**, **Thunderbird local profile/Sent mbox**, and **generic EML folder/zip**. Outlook for Mac `.olm` deferred. |
| Q29 | Delivery bar | **Full feature set** on this branch: generalized Source Adapter seam, catalog + Add source flows, native picker, Python/Rust/Vitest tests with synthetic fixtures, docs/README/PLAN updates, `scripts/check.ps1` green, portable build/CI verification, model-free device proof. |
| Q30 | Native file/folder picker | **Yes** for file/folder-based Sources (Tauri dialog plugin), keeping the editable/pasteable path input as fallback. |
| Q31 | Graph client ID | **User-supplied free Entra app registration client ID** (public client flows enabled, delegated `Mail.Read` + `offline_access`, no client secret), guided steps, stored in the Private Zone; work-tenant admin-consent errors surfaced clearly. |
| Q32 | Gmail OAuth provider | **Deferred this round** — Gmail uses the Takeout tile and the IMAP Gmail preset with an app password; no Google OAuth client flow. |
| Q33 | Credential storage | **Per-Source secret in Windows Credential Manager**; non-secret connection profile in `data/private/sources/<source_id>.json`; "Forget credentials" action; password fields masked; never in Safe Zone, logs, or Tauri responses. |
| Q34 | Repeat imports | **"Import again" for every Source**: re-run its Adapter with a new export or fresh fetch, atomically replace that Source's `.eml` set and manifest under the same `source_id`, update counts/timestamp; no `/refresh` reconciliation or KPIs this round. |
| Q35 | Source catalog | **Eight Source Types, in this order:** `outlook_pst` Outlook (classic desktop); `outlook_new_pst` Outlook (new for Windows); `gmail_takeout` Gmail / Google Workspace; `mbox_file` MBOX file; `eml_files` EML files; `thunderbird` Thunderbird; `imap` IMAP (read-only); `microsoft_graph` Microsoft 365 / Outlook.com (read-only). Distinct tiles, not one generic tile; Gmail app-password access is the IMAP Gmail preset. |
| Q36 | Sent verification rules | **Uniform human gate:** preview candidate folders/files with total + configured-address `From`-match counts and require explicit confirmation before import. Gmail Takeout: `Sent` label from `X-Gmail-Labels` (CSV-aware; fallback Sent-named export/From match) + `From` match, dedupe split/label mboxes by `Message-ID`. Thunderbird/MBOX: preview Sent-named mbox files. EML folder/zip: total + From-match counts. IMAP: `\Sent` special-use flag discovery (never name alone), `EXAMINE` + `BODY.PEEK[]`. Graph: `sentitems`, GET-only under `Mail.Read`. |
| Q37 | ADR and glossary | **ADR 0005 accepted** plus glossary terms **File Source**, **Network Source**, **Source Credentials**, and **Source Type** (canonicalizing "Source type" over "provider" for mail sources; GLOSSARY's Provider remains the model service). PLAN/README wording updated. |

## Implementation defaults carried from the existing decisions

- New Adapters use Python stdlib only (`mailbox`, `imaplib`, `email`, `zipfile`/`tarfile`, `urllib`) behind the generalized `SourceAdapter` seam; no new wheels or third-party notices. Output layout stays `data/private/eml/<source_id>/msg-NNNN.eml` + `import_manifest.jsonl`, with `source_id` on every manifest row.
- Gmail Takeout input accepts extracted `.mbox` files and `.zip`/`.tgz` Takeout archives (read into a temp dir outside the Workspace; originals untouched); split/multi-part selection via multi-file picker or folder; dedupe by `Message-ID`.
- Thunderbird detects default local profiles and allows browsing to another profile/mbox; generic MBOX selects a file (or folder for split parts); EML accepts a folder or zip.
- IMAP presets: Gmail, iCloud, Yahoo, Zoho, Fastmail, plus custom host/port/TLS; TLS verification stays on; `\Sent` discovery with user confirmation; read-only only.
- Graph authority `common`; scopes `offline_access Mail.Read User.Read`; device-code UI shows the code and link; tokens in Credential Manager; expired/revoked refresh tokens prompt re-sign-in and leave existing `.eml` files untouched.
- Error presentations distinguish auth failures, consent/admin-approval needed, network/timeout, malformed server output, and blocked/missing creds without printing secrets or raw mail. Failed re-imports leave the previous `.eml` set and manifest intact (stage and swap).
- `data/safe/sources.json` schema stays version 1; new Source Types are additive. Internal Rust `provider_*` identifiers may remain for compatibility; user-facing copy uses Source type names.

## Facts that shaped decisions (2026-12-16)

- New Outlook for Windows (2026) exports mail only to `.pst` via **Settings → Files → Export → Get started**; it has no OST-style cache to read directly. The `.pst` should fit the existing `libpff-python` converter.
- Google Takeout Gmail exports are mbox with `X-Gmail-Labels` (labels can be quoted when they contain commas) and `X-GM-THRID`; "All mail" includes Spam/Trash, label-scoped exports produce one `.mbox` per label, and the same message can appear in multiple files.
- Gmail app passwords still exist in 2026 but require 2-Step Verification and are unavailable under security-key-only 2SV, Advanced Protection, or Workspace admin restrictions; normal Google passwords are rejected for IMAP.
- Microsoft Graph supports device-code sign-in for public clients and delegated `Mail.Read`; sent mail is reachable via well-known folder `sentitems`, and raw MIME via `GET /me/messages/{id}/$value`.
- The repo already has a Windows Credential Manager seam (`WindowsCredentialStore`) used for the NVIDIA NIM key; the embedded Python 3.13.17 includes the stdlib modules needed above.

## Open items (flagged, not blocking the tree)

1. **Real new-Outlook `.pst` export validation** — automated tests use synthetic PST fixtures only; importing a real new-Outlook-exported `.pst` is a manual follow-up.
2. **Live network sign-in/fetch validation** — IMAP and Graph run against synthetic fixtures/fake transports in tests; real account tests are manual follow-ups. Graph users need their own Entra app registration; work accounts may require admin consent.
3. **Gmail OAuth provider** — deferred (Testing-mode refresh tokens expire after ~7 days; restricted Gmail scopes need verification).
4. **Outlook for Mac `.olm`** — deferred.
5. **`/refresh` reconciliation, KPIs, unlearn** — still deferred; after "Import again" or a new export, Stages 2–4 re-run remains manual.

## Confirmation gate

Implementation was approved via `/implement-spec` and completed through the published ticket
slices (01–11). The original gate text is kept for provenance: implementation starts only on an
explicit standalone go-ahead: *confirmed*, *go*, or *build it*.
