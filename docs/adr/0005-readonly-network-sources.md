# Opt-in read-only network Sources; per-Source credentials in Windows Credential Manager

Status: accepted (2026-12-16)

v1 mail import was local-export-only (classic Outlook PST) with no mailbox credentials or network access. The App now also supports opt-in Network Sources that read Sent mail directly from the mail server: read-only IMAP with app passwords and Microsoft Graph with device-code OAuth (`Mail.Read`, user-supplied Entra client ID). Network access happens only when the user adds a Network Source; every Adapter still converts Sent mail into plain `.eml` files in the Private Zone, so the two-zone model, Redaction, Redaction Audit, and the model boundary stay unchanged. Source Credentials live in Windows Credential Manager per Source; non-secret connection profiles live in the Private Zone; Safe Zone metadata, logs, and Tauri responses never carry credentials or addresses. Local export routes remain available for every provider.

## Considered Options

- **Local exports only (PST, Takeout, mbox, EML, Thunderbird)** — rejected: unavailable where new Outlook export is absent or blocked, Workspace admins disable app passwords, or tenant policy blocks CLI/export routes; no fresh fetch for later Sent mail.
- **Store credentials in Workspace files** — rejected: Q15 rules out app-level crypto, leaving plaintext passwords/tokens on disk.
- **Project-owned OAuth client baked in now** — deferred: requires an Entra registration owned by the project and work tenants may still require admin consent; users supply their own client ID in this round.
- **Gmail OAuth provider** — deferred: Google OAuth in testing status expires refresh tokens after about 7 days, and restricted Gmail scopes need verification; Gmail is covered by Google Takeout and the IMAP app-password preset.

## Consequences

- README, PLAN, and the portable guide change from "the App never connects to your mailbox" to "local exports stay offline; Network Sources connect read-only only when you add one."
- Adapters must use read-only protocol operations (`EXAMINE` + `BODY.PEEK[]` for IMAP, GET-only requests for Graph) and write `.eml` files only into `data/private/eml/<source_id>/`.
- Graph work/school accounts may require admin consent; failures surface clear hints without leaking tokens or mail content.
- Repeat imports atomically replace a Source's `.eml` set and manifest under the same `source_id`; `/refresh` reconciliation and KPIs remain deferred.
- `.olm` support and Gmail OAuth remain out of scope for this round.
