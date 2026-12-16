# Mail Source expansion: new Outlook, Gmail/Workspace, file exports, IMAP, and Microsoft Graph

**Status:** done (2026-12-16)

**Decision source:** [design review Q25–Q37](../../docs/design-review-2026-12-16.md) · [ADR 0005](../../docs/adr/0005-readonly-network-sources.md) · ADRs 0003, 0004 · GLOSSARY terms **Source**, **Source Type**, **File Source**, **Network Source**, **Source Credentials**, **Adapter**.

## Problem Statement

Today the only way to bring sent mail into a Workspace is a classic Outlook `.pst` export. The Add source list shows Gmail / Google Workspace, IMAP, and Thunderbird as "coming later", and there is no way to import from new Outlook for Windows, Thunderbird, generic MBOX or EML exports, or a mailbox directly.

That excludes people who send from newer clients or services, people whose organizations block classic Outlook PST export, and people whose Gmail or Microsoft account cannot use a local export route at all. Even after a successful import there is no way to bring in newly sent mail: every import must create a new Source from scratch. And choosing an export currently means typing a raw path into a text field, which is fragile for multi-file exports, archives, folders, and Thunderbird profiles.

## Solution

Turn Add source into a complete Source Type catalog covering eight routes:

1. Outlook (classic desktop) — existing `.pst` export.
2. Outlook (new for Windows) — new Outlook's mail-only `.pst` export (Settings → Files → Export).
3. Gmail / Google Workspace — Google Takeout mail export (`.mbox`, `.zip`, or `.tgz`, including split parts).
4. MBOX file — a generic `.mbox` export from any client.
5. EML files — a folder or `.zip` of `.eml` files.
6. Thunderbird — local Thunderbird profile or Sent mbox files.
7. IMAP (read-only) — app-password presets for Gmail, iCloud, Yahoo, Zoho, and Fastmail, plus a custom host.
8. Microsoft 365 / Outlook.com (read-only) — Microsoft Graph device-code sign-in using a user-supplied free Entra app client ID.

Every Source Type has guided instructions, a native Windows file/folder picker with editable path fallback where files or folders are involved, a preview of Sent candidates with total and configured-address From-match counts, and an explicit confirmation before any `.eml` is written. Every Adapter still only produces `.eml` files in the Private Zone with a `source_id` on every manifest row; parsing, redaction, indexing, and metadata stay in the shared pipeline.

Network Sources are optional and clearly labelled as such. Their secrets live only in Windows Credential Manager, their non-secret connection profiles live in the Private Zone, and they read mail only with read-only operations. Every Source gains **Import again** with atomic replacement under the same `source_id`, and Network Sources gain **Forget credentials**. Documentation changes from "the App never connects to your mailbox" to "local exports stay offline; Network Sources connect read-only only when you add one."

## User Stories

1. As a user who sends from new Outlook for Windows, I want an **Outlook (new for Windows)** Source Type with the Settings → Files → Export steps, so that I can export my sent mail to `.pst` and import it without guessing which Outlook instructions apply.
2. As a new Outlook user, I want the imported `.pst` to go through the existing folder preview, From-match verification, confirmation, and conversion flow, so that only my Sent mail is written as `.eml`.
3. As a new Outlook user, I want to be told that new Outlook's export contains mail only (not calendar or contacts), so that I do not expect calendar items in my style data.
4. As a Gmail or Google Workspace user, I want a **Gmail / Google Workspace** Source Type with Google Takeout instructions, so that I can export my Sent mail without sharing my Google password with the App.
5. As a Gmail user, I want to give the App an extracted `.mbox` file, a `.zip`, or a `.tgz` Takeout archive, so that I do not have to unpack archives manually first.
6. As a Gmail user with a large Takeout split into several archives or per-label `.mbox` files, I want to select multiple files or a folder, so that all parts are considered in one import.
7. As a Gmail user, I want messages recognised as sent mail from the `X-Gmail-Labels` Sent label plus my configured From addresses, so that mail I only received is never imported as my writing.
8. As a Gmail user with labels containing commas, non-Latin characters, or quoted label names, I want the label header parsed as a proper list, so that Sent detection does not break or mis-split labels.
9. As a Gmail user, I want messages repeated across split parts or label exports deduplicated by `Message-ID`, so that my style profile is not skewed by duplicate copies.
10. As a Gmail user whose export lacks a labels header, I want a safe fallback (Sent-named export or From matches shown for confirmation), so that an otherwise valid export is not silently discarded.
11. As a user with an Apple Mail, Thunderbird, or other `.mbox` export, I want a **MBOX file** Source Type that previews Sent-named mbox files and imports messages from my configured addresses, so that any standard mbox works without a Gmail-specific path.
12. As a user with a split mbox export, I want to select multiple `.mbox` files together, so that one import handles all parts.
13. As a Thunderbird user, I want the App to detect my local Thunderbird profiles and list candidate Sent mbox files, so that I do not need to know where Thunderbird hides its profile folder.
14. As a Thunderbird user, I want to browse to a different profile or mbox file, so that non-default profile locations work too.
15. As a Thunderbird user with an Outlook or Gmail account connected through Thunderbird OAuth, I want the local Sent mbox to import cleanly, so that Thunderbird works as the local fallback route for those providers.
16. As a user with exported `.eml` messages (for example from Windows Mail or another tool), I want an **EML files** Source Type that accepts a folder or a `.zip` archive, so that I can import an `.eml` collection without first rebuilding an mbox.
17. As an EML user, I want the preview to tell me how many `.eml` files match my configured addresses before importing, so that importing a folder of mixed mail is predictable.
18. As a user with mixed-language mail and attachments, I want Unicode, Arabic text, CSV-quoted labels, encoded headers, attachments, and HTML/plain bodies to survive conversion unchanged, so that downstream parsing and redaction behave exactly as with PST imports.
19. As a user, I want malformed, empty, unreadable, or bodyless messages counted as dropped or skipped with safe reason labels instead of crashing the import, so that one bad file does not block the rest.
20. As a user, I want original exports and Thunderbird profiles to remain untouched, so that importing never risks my mailbox archive.
21. As a user, I want an IMAP (read-only) Source Type with presets for Gmail, iCloud, Yahoo, Zoho, and Fastmail plus a custom host/port/security option, so that most mailboxes need only an app password.
22. As a Gmail user whose account uses 2-Step Verification, I want the Gmail IMAP preset to explain app passwords and their account/admin restrictions, so that I know why a normal password will not work.
23. As an iCloud, Yahoo, Zoho, or Fastmail user, I want each preset to show the correct server and port, so that I do not have to look them up.
24. As a custom IMAP user, I want to specify host, port, and TLS mode (implicit TLS or STARTTLS) with certificate verification always on, so that I can connect to a private or less common provider safely.
25. As an IMAP user, I want Sent folders discovered from the `\Sent` special-use flag, with folder candidates listed and explicitly confirmed, so that folder names in another language or unusual naming conventions still work.
26. As an IMAP user, I want the adapter to use read-only selection (`EXAMINE`) and peek fetches (`BODY.PEEK[]`), never setting flags, deleting, moving, or appending, so that looking at my Sent mail never changes my mailbox.
27. As an IMAP user, I want to preview candidate Sent folders with total and From-match message counts before confirming, so that I only import mail that is actually mine.
28. As an IMAP user, I want clear errors for bad credentials, rejected app passwords, missing IMAP access, timeouts, and network failures, so that I know what to fix without exposing my password.
29. As a Microsoft 365 or Outlook.com user, I want a **Microsoft 365 / Outlook.com (read-only)** Source Type that connects through Microsoft Graph device-code sign-in, so that I can read my Sent Items without a local export or classic Outlook.
30. As a Graph user, I want guided steps to create my own free Entra app registration (public client flows enabled, delegated `Mail.Read`, no client secret), so that I understand the one-time setup.
31. As a Graph user signing in on another device, I want the device-code screen to show the verification URL and code, offer copy and open-browser actions, poll until I approve or the code expires, and let me cancel, so that sign-in is usable without a terminal.
32. As a Graph user, I want the App to read only the well-known `sentitems` folder using GET requests under `Mail.Read`, so that it can never send, modify, move, or delete mail.
33. As a Graph user, I want to see Sent Items total and From-match counts and confirm before import, so that only my own sent mail is converted.
34. As a Graph user in a work or school tenant, I want a clear hint when my organization requires admin consent or blocks the app, so that I know to contact my administrator rather than retrying blindly.
35. As a Graph user with a long history, I want pagination and retry/backoff on throttling handled so that large Sent folders complete without manual restarts.
36. As a Network Source user, I want my IMAP app password or Graph refresh token stored only in Windows Credential Manager, so that no plaintext secret lives in my Workspace or App settings.
37. As a Network Source user, I want non-secret connection details (IMAP host, port, security, username; Graph client ID and signed-in account) kept in the Private Zone, never in the Safe Zone's Source registry, so that addresses and account details never cross the privacy boundary.
38. As a user, I want password fields masked and no credential value ever returned by backend responses, printed in logs, or included in error text, so that secrets cannot leak through the UI.
39. As a Network Source user, I want a **Forget credentials** action that removes my stored secret while keeping the Source record and already-imported `.eml` files, so that I can revoke access without losing past imports.
40. As a Network Source user, I want Forget credentials to succeed harmlessly when no secret is stored, so that repeated use is safe.
41. As a Network Source user with an expired or revoked credential, I want a clear re-sign-in or password-update prompt, so that I can recover without creating a duplicate Source.
42. As a user of any Source, I want an **Import again** action, so that newly sent mail or a corrected export can replace my Source's imported mail.
43. As a local-file Source user, I want Import again to prompt for a fresh export (file, folder, or archive), run the preview and confirmation again, and then replace that Source's `.eml` set, so that updates use the same safeguards as the first import.
44. As a Network Source user, I want Import again to use my stored connection profile and credentials (or prompt to sign in/password again if missing), re-run the preview and confirmation, and replace that Source's `.eml` set, so that revising the import needs no re-entry of host details.
45. As a user, I want Import again to keep the same `source_id`, Source record, and label, updating counts and last-imported time instead of creating a duplicate Source, so that downstream provenance stays stable.
46. As a user, I want a failed Import again to leave the previous `.eml` set and manifest untouched, so that a broken export or network failure never destroys my last good import.
47. As a user, I want the `sources.json` registry schema to remain version 1 and old Workspaces with classic PST Sources to keep loading, so that no migration or data loss is needed.
48. As an existing classic Outlook user, I want classic PST import behaviour preserved exactly, including folder candidate detection, confirmation, attachments, errors, and tests, so that the new catalog does not regress my working flow.
49. As a user on Windows, I want a native file/folder picker for every file-based Source flow, so that I can choose PSTs, mboxes, archives, and profiles without typing paths.
50. As a user who already knows a path or wants to paste one, I want the editable path field kept as a fallback beside the picker, so that both workflows are available.
51. As a user, I want the Sources list to show friendly Source Type labels, status, last-import counts, and paths for all eight Source Types, so that I can tell what I imported and from where.
52. As a user, I want the Add source catalog to list all eight Source Types in the agreed order with no "coming later" placeholders left, so that every route is discoverable.
53. As a user, I want busy/progress states with disabled double-submit for previews, imports, and sign-in polling, so that slow archives or servers do not look frozen.
54. As a user, I want server errors, archive errors, and sign-in errors shown with a title, plain message, and hint, never raw mail content, so that mistakes are actionable and private.
55. As a user, I want Add source instructions for each Source Type to appear inline before the form, so that export/setup steps are available when I need them.
56. As a privacy-conscious user, I want the README to state plainly that local exports stay offline and only an added Network Source connects to a mail server, read-only, so that the App's promise stays accurate.
57. As a developer, I want one generalized Source Adapter workflow seam shared by all Source Types, so that adding or changing an Adapter does not fork the Source registry, confirmation, manifest, or API logic.
58. As a developer, I want network Adapters to accept an injectable transport (real sockets/HTTP by default, deterministic fakes in tests), so that IMAP and Graph behavior can be tested without network access or accounts.
59. As a maintainer, I want all new Adapters implemented with Python standard-library modules only, so that no new wheels, licenses, or notices are required.
60. As a maintainer, I want Python adapter tests, Rust workflow-seam contract tests, frontend Vitest tests, the offline release/docs contract check, and `scripts/check.ps1` all green, so that the expansion meets the existing verification bar.
61. As a maintainer, I want the portable build/zip verification and release workflow to include the new scripts/tests and still pass, so that downloadable builds carry the feature.
62. As a maintainer, I want one final model-free Windows device proof using synthetic fixtures covering the new Source flows, errors, re-import, and forget-credentials paths, so that the UI is proven on the real App without live accounts.
63. As a maintainer, I want live Graph/IMAP sign-in, real new-Outlook `.pst` import, Gmail OAuth, `.olm`, and `/refresh` reconciliation recorded as deferred/manual follow-ups, so that nothing unverified is presented as proven.
64. As a maintainer, I want the design review, ADR 0005, GLOSSARY terms, PLAN, README, portable guide, and app/pipeline READMEs kept consistent with the new Source Types and network posture, so that future agents use the same vocabulary and rules.

## Implementation Decisions

### Source Type catalog and registry

- The Add source catalog lists exactly eight Source Types, all available, in this order: `outlook_pst` (**Outlook (classic desktop)**), `outlook_new_pst` (**Outlook (new for Windows)**), `gmail_takeout` (**Gmail / Google Workspace**), `mbox_file` (**MBOX file**), `eml_files` (**EML files**), `thunderbird` (**Thunderbird**), `imap` (**IMAP (read-only)**), `microsoft_graph` (**Microsoft 365 / Outlook.com (read-only)**).
- Each Source Type has its own stable `source_id` prefix: classic Outlook keeps `outlook` (`src_outlook_0001`…), new Outlook uses `outlook_new`, Gmail uses `gmail`, MBOX uses `mbox`, EML uses `eml`, Thunderbird uses `thunderbird`, IMAP uses `imap`, Graph uses `graph`.
- The Safe Zone Source registry keeps schema version 1 and the existing record fields (type, label, timestamps, status, import summary counts/folders/paths). New Source Types are additive values; no schema change or migration is required. The legacy internal `provider_*` Rust identifiers may stay for wire compatibility, but all new user-facing copy and new domain/README text use "Source Type", never "provider" for mail routes (Provider remains the model service).
- The Source view exposes catalogue labels, whether Source Credentials are saved (boolean, Network Sources only), and enough safe metadata for the Sources list; it never carries secrets.

### Generalized Source Adapter workflow

- The Source Adapter seam becomes Source-Type-aware instead of PST-only. One shared workflow owns: catalog, adding a Source, previewing candidates, importing after explicit confirmation, importing again, forgetting credentials, loading the registry, and presenting safe errors/outcomes. Tauri commands remain thin wrappers over that workflow.
- Each Adapter supplies preview (candidate folders/files + total/From-match counts), import (convert confirmed candidates to `.eml` + manifest), and re-import using the same confirmation contract. Network Adapters add credential/sign-in and forget-credentials capabilities.
- Preview actions never create a Source, write `.eml` files, or persist Source Credentials. On confirmation: a new Source is registered and its credentials (for Network Sources) are stored in Windows Credential Manager before conversion; an Import again reuses the existing Source record and `source_id`. If credential storage fails, no `.eml` files are replaced.
- Adapters run through the embedded Python pipeline as separate stdlib-only scripts/modules; each returns the last-line safe JSON status contract (`ok` or `error` plus a safe code). Errors map to a code/title/plain message/hint; raw mail content and secrets never appear in output, logs, or Safe Zone.
- All Adapters write the existing layout: `data/private/eml/<source_id>/msg-NNNN.eml` plus `import_manifest.jsonl`, with every row carrying `source_id`, `eml_file`, `folder`, `status`, and `reason`. Downstream stages keep consuming every Source directory unchanged.
- Import again writes into a staging directory under the Private Zone and swaps it into place only after conversion succeeds; on any failure the old `.eml` set and manifest remain and staging is cleaned up. Counts and timestamps update on success only.
- Existing error categories remain (missing/invalid/empty export, setup missing/invalid, no From-matching maps, confirmation selection problems, store failures) and new ones cover archive extraction, no Sent candidates, format errors, credential missing/invalid/expired, admin consent required, rate limiting, network/timeouts, and sign-in cancelled/expired. All are distinguishable and free of secrets/raw mail.

### Local-file Source Types

- **Outlook classic PST**: unchanged conversion via `libpff-python`, folder candidate detection, From filtering, counts, and error behaviour; gains the shared picker, Import again, and catalog presentation.
- **Outlook (new for Windows)**: uses new Outlook's mail-only `.pst` export (Settings → Files → Export → Get started) and the same PST conversion/preview/confirmation path, with its own Source Type, instructions, prefix, and labels. Instructions note calendar/contacts are not exported by new Outlook.
- **Gmail / Google Workspace**: accepts extracted `.mbox` files plus `.zip` and `.tgz` Takeout archives, including multi-select or folder selection for split parts. Archives are extracted into a temporary directory outside the Workspace and cleaned up; originals are untouched. `X-Gmail-Labels` is parsed as a CSV list (quoted commas preserved); a message is a Sent candidate when its From address matches a configured address and its labels include `Sent`, falling back only when the header is absent to a Sent-named export. Split/label mboxes are deduplicated by `Message-ID` (stable fallback key for missing IDs). Preview lists file/source candidates with total, Sent-label, and From-match counts.
- **MBOX file**: accepts one or multiple `.mbox` files or a folder of them; previews Sent-named mbox candidates with total and From-match counts; imports From-matching messages from confirmed files. Uses the shared mbox reader (From-line escaping, headers, attachments).
- **Thunderbird**: detects default local Thunderbird profiles and lists Sent-named mbox files as candidates, with browse-to-another-profile/mbox; previews total and From-match counts and imports only confirmed From-matching messages. Never modifies the profile; uses the shared mbox reader.
- **EML files**: accepts a folder (recursive) or `.zip` of `.eml` files; previews total `.eml` and From-match counts; imports From-matching `.eml` files after confirmation; dropped reasons for unreadable/bodyless messages.
- All local Adapters reuse Workspace setup addresses and report imported/skipped/dropped counts with the existing reason breakdown conventions.

### Network Source Types

- **IMAP (read-only)**: presets for Gmail (imap.gmail.com:993, app-password guidance including 2-Step Verification and admin/security-key restrictions), iCloud (imap.mail.me.com:993, app-specific password), Yahoo (imap.mail.yahoo.com:993), Zoho (imap.zoho.com:993), Fastmail (imap.fastmail.com:993), plus custom host/port/TLS (implicit TLS or STARTTLS). Certificate verification is always on. Uses `EXAMINE` (read-only), discovers Sent via `\Sent` special-use (RFC 6154) and lists candidates for explicit selection — never picks by name alone; counts total and From-match messages from headers; fetches full messages with `BODY.PEEK[]`; never uses STORE/EXPUNGE/APPEND/COPY/MOVE; logs out cleanly. Connection profile (host, port, security, username) lives in the Private Zone; app password lives in Windows Credential Manager.
- **Microsoft Graph (read-only)**: the user enters a client ID from their own free Entra app registration (public client flows enabled, delegated `Mail.Read`, no client secret), with guided instructions inline; work accounts may still need admin consent. Device-code flow uses the multi-tenant/common authority and requests `offline_access Mail.Read User.Read`; the UI shows the verification URL and user code (copy/open browser), polls until approval, and handles expiry/cancel/declined. Tokens: refresh token in Windows Credential Manager, access token only in memory; connection profile (client ID, signed-in account identifier) in the Private Zone. Preview reads the well-known `sentitems` folder metadata and message senders (paged) for total and From-match counts; import fetches raw MIME via GET `/me/messages/{id}/$value` with pagination and backoff on throttling; all requests are GET-only under `Mail.Read`. Missing/expired credentials prompt re-sign-in and leave existing imports untouched.
- **Credentials and secrets**: the credential store seam is generalized from one global NIM secret to per-Source targets used for IMAP app passwords and Graph refresh tokens. Secrets are masked in inputs, never returned in Tauri responses/views, never written to the Workspace/Safe Zone/logs, and never included in errors. **Forget credentials** deletes the secret for one source id idempotently; it keeps the Source record and imported `.eml` files (Graph profile may remain in Private Zone for re-sign-in). The Sources view exposes only whether credentials are saved.
- Both Network Source Adapters are optional user actions; nothing contacts a network until the user starts preview/sign-in/import for a Network Source, and no background sync/scheduling exists.

### Frontend and picker

- A native Windows file/folder picker is added for file/folder-based Source flows using the Tauri dialog plugin with narrowly scoped capabilities; the picker is injected as a dependency in UI tests (fakes), while the real implementation is a thin wrapper. Each path input remains editable/pasteable as fallback; choosing via picker fills the field.
- Add source flow is generalized: catalog screen lists all eight Source Types; selecting one shows its instructions, label field, Source-Type inputs (file/folder pickers or paths; IMAP preset/host/security/username/app password; Graph client ID + device-code panel), preview candidates with counts and checkboxes, explicit confirmation checkbox, Import action, result screen with counts/reason breakdown/paths/source id, and Add another/Done. Preview failures render the safe error title/message/hint without losing inputs; busy states disable double-submit.
- Sources list adds **Import again** for every registered/imported Source and **Forget credentials** for Network Sources with saved credentials (hidden/disabled appropriately for others, e.g. classic PST). Import again for local Sources opens the same Source flow prefilled with label/type for a fresh selection + preview + confirmation; for Network Sources it reuses the stored profile/credentials (or prompts to update/sign in if missing) and repeats preview + confirmation before replacing. Results update the list counts/last-imported time and keep the same source id.
- UI copy uses Source Type labels and GLOSSARY vocabulary (Source, Source Type, File Source, Network Source, Source Credentials, Adapter); no "coming later" items remain and no raw secrets are rendered.

### Documentation and checks

- README, PLAN, portable user guide, app/pipeline READMEs, and design docs are updated for the eight Source Types, native picker, Import again, optional read-only Network Sources, credential storage, and the new "local exports stay offline; Network Sources connect read-only only when added" privacy wording.
- The offline release/docs contract check is extended for new README claims/links and Source Type/catalog requirements as appropriate; `scripts/check.ps1` stays the single verification gate. No new Python wheels or third-party notices are introduced; portable build/zip verification must still pass with the new scripts/tests included.

## Testing Decisions

- Good tests assert observable contracts and artifacts: Source catalog order/availability/labels, `source_id` and manifest rows, `.eml` output layout and content fidelity, preview counts, confirmation gating, registry JSON, credential-store targets (never secrets in outputs), error codes/presentations, atomic replacement on success/failure, and safe UI copy. They do not assert private function names, log wording, or prose beyond required contract lines.
- **Primary seam — Source workflow contract seam (existing, generalized)**: Rust workflow tests run the real embedded Python pipeline against temporary Workspaces, synthetic fixtures, and an injected in-memory credential store. They cover all eight Source Types end-to-end through preview → confirm → import → re-import/forget, schema v1 compatibility, legacy classic PST regression, two-zone/no-leak checks, and failure/retry states. Prior art: the existing Outlook PST workflow-seam contract tests and the Portable release packaging contract tests.
- **Only new seam — Adapter transport seam for Network Sources**: IMAP and Graph Adapter modules accept an injectable transport (thin interfaces around IMAP commands and HTTP requests). Production defaults use `imaplib` and `urllib` with TLS verification; tests inject deterministic fake transports that script server responses and record calls. Tests assert read-only usage (`EXAMINE`, `BODY.PEEK[]`, no STORE/EXPUNGE/APPEND; Graph GET-only, `Mail.Read` scopes), pagination, retry/backoff, auth/consent/rate-limit errors, device-code polling/expiry, and that no network socket/DNS call occurs. No real accounts or network access in tests.
- **Python Adapter seam (existing)**: pipeline tests exercise the adapter modules and scripts directly against committed synthetic fixtures (mbox, EML folder/zip, split Takeout archives, Thunderbird profile, malformed messages, attachments, Arabic/Unicode, CSV-quoted Gmail labels, Message-ID dedupe) and fake transports for network module logic. Prior art: the existing PST adapter and Stage 2 fixture tests.
- **Frontend seam (existing injection seam, extended)**: Vitest renders `MailSources` / `AddSource` with an injected fake Source API and fake picker; tests cover the catalog, every Source Type flow, picker fills path and editable fallback, device-code panel, preview/confirmation gating, result/error/retry states, Import again, Forget credentials, masked secret inputs, and that secrets never appear in rendered output. Tauri command handlers and native dialogs are thin wrappers not unit-tested.
- **Packaging/release checks**: extend/adjust portable zip verification and the offline contract check for new scripts/tests/docs; run `scripts/check.ps1` (and `scripts/verify-portable.ps1` as required) green.
- **Device ownership**: per repo policy, only the final integration/device-proof ticket runs a real Windows App proof (Tauri build + WebView2) using synthetic fixtures and model-free paths (file-based Source flows, picker, re-import, forget-credentials, error states). Child tickets rely on automated tests and bundle smoke checks. Live Graph/IMAP sign-in and a real new-Outlook `.pst` export are manual follow-ups by the user and must not be fabricated in proof artifacts.

## Out of Scope

- Literal Google Docs documents as a style corpus, input, or output destination.
- Outlook for Mac `.olm` archives.
- Gmail OAuth (Google Cloud OAuth client, Gmail API, or XOAUTH2) and any project-owned Google client.
- A project-owned/default Entra client ID or automated Entra app registration; users supply their own client ID.
- `/refresh` reconciliation, KPI dashboard, `/unlearn`, export, installers, code signing, auto-updater, OpenCode install button, or new paid model Provider UI.
- Automatic background/scheduled network sync; network access only on explicit user action.
- Sending mail or modifying mailboxes (flags, moves, deletes, drafts) — all Adapters are read-only.
- Removing or renaming Sources, editing labels, cross-Source dedupe in the registry, and re-running Stages 2–4 automatically after Import again (manual as today).
- Native picker for Workspace setup or other screens outside Source flows.
- Non-Windows platforms and live-account CI tests.
- Firefox/Thunderbird profile password decryption or reading protected profile stores; Thunderbird reads only plain local mbox files.

## Further Notes

- Published ticket slices (all done, blockers first): [01 picker](issues/01-native-file-folder-picker.md), [02 Outlook new + generalized workflow](issues/02-outlook-new-pst-source.md), [03 Import again/atomic replace](issues/03-import-again-atomic.md), [04 Gmail Takeout](issues/04-gmail-takeout-source.md), [05 Thunderbird](issues/05-thunderbird-source.md), [06 MBOX file](issues/06-mbox-file-source.md), [07 EML files](issues/07-eml-files-source.md), [08 IMAP + credentials](issues/08-imap-network-source.md), [09 Microsoft Graph](issues/09-microsoft-graph-source.md), [10 docs/privacy/contracts](issues/10-docs-privacy-release-contracts.md), [11 integration + device proof](issues/11-integration-device-proof.md).
- Final closure (2026-12-16): all tickets 01–11 are done on integration branch `feat/mail-source-expansion` (ticket 11 merged at `a0bc0ce`). `scripts/check.ps1` and `scripts/verify-portable.ps1` are green (282 embedded pipeline tests; portable zip layout/legal/hashes/exclusions verified). The real model-free Windows WebView2 proof and its synthetic scripts/evidence are recorded in [docs/device-proof-mail-expansion.md](../../docs/device-proof-mail-expansion.md) and `docs/device-proof/mail_*.js`/`out-mail-*.json`; the proof-discovered IMAP app-password DOM serialization bug was fixed in `MaskedSecretInput` (926555a). Pre-final two-axis code review findings were fixed and merged (2643473/0747393) before ticket 11.
- Open items flagged in the design review remain manual/deferred: real new-Outlook and real classic-Outlook `.pst` export validation, live IMAP/Graph sign-in/fetch and Entra admin-consent variation, Gmail OAuth, Outlook for Mac `.olm`, and `/refresh` reconciliation/KPIs/unlearn.
- Domain vocabulary is authoritative: use **Source Type**, **File Source**, **Network Source**, **Source Credentials**, **Adapter**, **Private Zone**, and **Safe Zone** as defined in GLOSSARY.md; ADR 0005 records the opt-in read-only network posture and credential handling.
