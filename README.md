# Email Style Agent

A local-first Windows desktop app that learns your email voice from your sent mail, drafts and replies in that voice, suggests answers and values from your history, and improves from your Picks and Edits. Your mail is processed on your PC, and only redacted Safe Zone text ever reaches the model.

## [Download for Windows](https://github.com/abdalla93/email-style-agent/releases/latest/download/email-style-agent-portable-win-x64.zip)

**One zip — the complete portable folder, not just the executable.** Extract `email-style-agent-portable-win-x64.zip`, keep the extracted `email-style-agent-portable` folder together, and double-click `Start Email Style Agent.cmd`. The link always points to the latest successful build from the project's main branch.

## What the App does

- **Learns how you write.** Imports your Sent mail into a local Workspace and learns your Style Profile per language (English and Arabic), your email types and Variations, your Recipient Categories, and your Answer Bank.
- **Imports from eight Source Types.** Bring in Sent mail from classic Outlook `.pst`, new Outlook for Windows `.pst`, Gmail / Google Workspace Takeout, generic MBOX files, EML folders or `.zip` archives, or a local Thunderbird profile. Optional read-only Network Sources can read Sent mail from IMAP (app password) or Microsoft 365 / Outlook.com (Microsoft Graph with your own free Entra client ID).
- **Drafts in your voice.** Describe the Draft Request (email type, language, recipient, context). The App asks the writer-only Composer for exactly three Options, runs a deterministic Voice Check and Fact Check, and lets you Pick one, Edit it, and mark the result as Final.
- **Suggests from your history.** Offers answers and values from your Answer Bank with provenance, sensitivity badges, and “may be outdated” warnings.
- **Replies to incoming mail.** Paste or import an incoming email; the App redacts it locally, flags injection attempts, drafts three reply Options, checks that every question is covered, and lets you Restore real values for the clipboard.
- **Reviewable privacy.** Raw mail stays in a Private Zone; only redacted Safe Zone text is ever sent to the model. A mandatory human Checkpoint and a zero-hit Redaction Audit come before any redacted mail context reaches the model.
- **Never sends mail.** The App helps you write and copy the Final text; you paste it into Outlook yourself.

## Screenshots

![First-run Workspace wizard](docs/images/first-run-workspace-wizard.png)

*The first-run Workspace wizard. Screenshot uses synthetic demo data.*

![Redaction review with raw mail shown in-app only](docs/images/redaction-review.png)

*Redaction review: Private Zone raw mail is shown in the App only for Checkpoint 1, never written to the Safe Zone or sent to the model. Screenshot uses synthetic demo data.*

![Answer Bank with Sensitivity Classes](docs/images/answer-bank.png)

*The Answer Bank with LOW, MASKED, and NEVER STORE Sensitivity Classes. Screenshot uses synthetic demo data.*

## Requirements

- **Windows 10 or Windows 11, 64-bit (x64).**
- **Microsoft Edge WebView2 Runtime** — preinstalled on current Windows 11; install it from Microsoft if it is missing on Windows 10.
- **Default free Provider:** **OpenCode CLI v2.5.1 or newer** on `PATH` (or in `%USERPROFILE%\.opencode\bin`), signed in once with:

  ```powershell
  opencode auth login
  ```

  No API key is entered in the App for the free profile.
- **Alternative Provider:** an **NVIDIA NIM API key** (`nvapi-...`) entered in Settings, stored in Windows Credential Manager. Use this if the free profile is unavailable or you prefer the fallback.
- **Mail import needs no single mail client.** Local-file Source Types read only the export, folder, archive, or plain Thunderbird mbox files you choose, and leave originals untouched. Classic Outlook is needed only if you use its `.pst` export; new Outlook for Windows has its own mail-only `.pst` export. Optional Network Sources (IMAP read-only and Microsoft 365 / Outlook.com read-only) connect to your mail server only when you add one.
- **No Python or pip needed.** CPython 3.13.17 and the required wheels are bundled. You do need an internet connection for model calls, for an optional Network Source when you preview or import it, and for the optional embedding model download (about 129 MiB, only after you approve it in the Index screen). Local exports stay offline.

## Quick start

1. **Download and extract.** Get the zip from the link above and extract it. It creates one folder, `email-style-agent-portable`. Keep `email-style-agent.exe`, the `pipeline\` folder, and the other files together.
2. **Start the App.** Double-click `Start Email Style Agent.cmd` (or `email-style-agent.exe`). The executable is unsigned, so Windows SmartScreen may warn on first launch: choose **More info → Run anyway** only if you downloaded it from this page's GitHub Releases link.
3. **Finish the first-run wizard.** Choose a local **Workspace** folder (inside OneDrive, Dropbox, Google Drive, or a network share is blocked unless you type the explicit override), enter your Latin and Arabic display names, and list the addresses you send from. The wizard creates the two-zone Workspace layout.
4. **Check your Provider (optional now, needed for Drafts).** In **Settings**, use **Test free model**; if you hit the free limit, switch to **NVIDIA NIM** and add your `nvapi-` key.
5. **Bring in your Sent mail.** Open **Mail sources → Add source**, choose a Source Type, follow its inline steps, preview the Sent candidates and counts, tick the confirmation checkbox, and import. Next run **Pilot**, review **Redaction review**, and pass **Checkpoint 1**; then approve or refuse embeddings in **Index**, build the index, and run **Analyze** and the Answer Bank review. The in-App user guide (`README.md` inside the extracted folder) walks through every screen and Source Type.
6. **Create your first Draft.** Open **Draft**, choose the email type, language, recipient and relationship, and context, then select **Generate 3 Options**. Pick one Option, optionally Edit it, mark it as Final, and use **Restore** to replace Placeholders with real values for your clipboard.

## Mail sources

A **Source Type** is the mail route and Adapter you choose in **Mail sources → Add source**. All eight Source Types are available in this order:

| Source Type | What it reads | Setup or export steps |
|---|---|---|
| **Outlook (classic desktop)** (`outlook_pst`) | Classic Outlook `.pst` export | In Outlook classic open **File → Open & Export → Import/Export → Export to a file → Outlook Data File (.pst)**, select **Sent Items** (include subfolders if you use them), and finish the export. |
| **Outlook (new for Windows)** (`outlook_new_pst`) | New Outlook mail-only `.pst` export | In Outlook (new for Windows) open **Settings → Files → Export → Get started** and export the mail-only `.pst`. Calendar and contacts are not included in this export. |
| **Gmail / Google Workspace** (`gmail_takeout`) | Google Takeout `.mbox`, `.zip`, `.tgz`, a folder, or multiple split parts | Open Google Takeout, choose **Mail**, select the **Sent** label or all mail, create the export, and download/extract it. You can choose an extracted `.mbox`, a `.zip`/`.tgz` archive, a folder, or several files. Sent detection uses `X-Gmail-Labels` `Sent` (CSV-aware, including quoted or non-Latin labels) plus your configured From address, falls back only when the labels header is absent and the export is Sent-named, and deduplicates split/label mboxes by `Message-ID`. |
| **MBOX file** (`mbox_file`) | Standard `.mbox` files from Apple Mail, Thunderbird export, or another mail tool | Export the Sent mailbox as one or more `.mbox` files and choose the files or their folder. Sent-named files are previewed; only messages matching your configured addresses are imported. |
| **EML files** (`eml_files`) | A folder (scanned recursively) or `.zip` archive of `.eml` files, such as a Windows Mail/People export | Collect Sent messages as `.eml` files in a folder or `.zip` archive. Matching messages are copied as `.eml`; non-`.eml` entries and malformed or bodyless messages are ignored or dropped safely. |
| **Thunderbird** (`thunderbird`) | Default local Thunderbird profiles or a plain local Sent mbox file | Close Thunderbird first. The App checks default local profile locations (`profiles.ini` and the `Profiles` folder) and lists Sent-named mbox candidates such as `Sent` and `Sent Items`; you can also browse to another profile folder/mail folder/plain mbox or type its path. Only plain local mbox files are read; the profile is never modified and password stores are not read. |
| **IMAP (read-only)** (`imap`) | Optional Network Source: Sent folders on an IMAP server | Choose a preset for Gmail, iCloud, Yahoo, Zoho, or Fastmail, or enter a custom host/port/TLS mode (implicit TLS or STARTTLS; certificate verification is always on), then enter the username and masked app password. Gmail app passwords require 2-Step Verification and are unavailable with security-key-only 2-Step Verification, Advanced Protection, or Google Workspace admin blocks; Gmail rejects the normal account password for IMAP. Sent folders are discovered only from the RFC 6154 `\Sent` special-use flag, then confirmed. |
| **Microsoft 365 / Outlook.com (read-only)** (`microsoft_graph`) | Optional Network Source: Sent Items through Microsoft Graph | Create your own free Microsoft Entra app registration (multitenant + personal accounts, **Allow public client flows = Yes**, delegated `Mail.Read` and `User.Read`, no client secret), copy its Application (client) ID, and sign in with Microsoft using the in-App device code (open the verification URL, enter or copy the code). Work or school tenants may require an administrator to grant admin consent; personal accounts do not. Sign-in requests `offline_access Mail.Read User.Read` against the `common` authority. |

Every Source Type shows its setup steps inline, then previews candidate folders, files, or entries with total and configured-address From-match counts before anything is written. File/folder flows have a native Windows file/folder picker, while each path field stays editable and pasteable as a fallback. You must explicitly confirm the Sent candidates before import. Each Adapter writes plain `.eml` files to `data/private/eml/<source_id>/` plus `import_manifest.jsonl` with `source_id` on every row; original exports and Thunderbird profiles are never modified.

Every Source has **Import again**. For local-file Source Types it asks for a fresh export, folder, archive, or Thunderbird profile/mbox and repeats preview and explicit confirmation; for Network Sources it reuses the saved Private Zone connection profile and Source Credentials, or asks you to update the app password / sign in again if they are missing or expired. Import again keeps the same `source_id` and Source record and atomically replaces that Source's `.eml` set and manifest only after conversion succeeds; a failed re-import leaves the previous `.eml` files, manifest, counts, and last-imported time untouched.

**Optional read-only Network Sources:** Network Sources are opt-in and never start automatically. There is no background sync or scheduling; the App contacts a mail server only when you preview or import a Network Source. IMAP uses read-only `EXAMINE` and `BODY.PEEK[]` operations and Microsoft Graph uses GET-only requests under `Mail.Read`; neither sends mail or changes messages, flags, folders, or labels. Source Credentials (IMAP app password or Graph refresh token) are stored only in Windows Credential Manager per Source (`email-style-agent/source/<source_id>`), never in the Workspace, logs, errors, or Tauri responses, and password fields are masked. Non-secret connection details (IMAP host/port/TLS/username or Graph client ID/account) live in the Private Zone at `data/private/sources/<source_id>.json`, never in the Safe Zone. The Sources list shows only whether credentials are saved and offers **Forget credentials** for Network Sources: it deletes the stored secret idempotently, keeping the Source record, connection profile, and already-imported `.eml` files.

The full per-Source-Type walkthrough is in the [portable user guide](app/portable/README.md); architecture and test details are in the [app README](app/README.md) and [pipeline README](pipeline/README.md), with the mail expansion decisions in the [2026-12-16 design review](docs/design-review-2026-12-16.md) and [ADR 0005](docs/adr/0005-readonly-network-sources.md).

## Privacy model: Private Zone and Safe Zone

Email Style Agent separates your data into two zones, and the App enforces the boundary in code:

| Private Zone — stays on your PC | Safe Zone — may reach the model |
|---|---|
| Raw imported mail, address/name mappings, real Facts, raw Edits and Finals, restored text, raw review material, and non-secret Network Source connection profiles | Redacted mail, learned Style Profiles, email types, Answer Bank entries, the search index, Source registry metadata, and the redacted context of a Draft Request |

- **Local exports stay offline; Network Sources connect read-only only when you add one.** Choosing a local-file Source Type never contacts a mail server. A Network Source reads Sent mail read-only only when you explicitly preview, sign in to, or import it; its secret is stored only in Windows Credential Manager and its non-secret connection profile stays in the Private Zone.
- **Redaction** runs locally before anything is sent: identifying and sensitive values (emails, phones, amounts, dates, names, organizations, and more) are replaced with stable Placeholders. Unknown capitalized names are masked by default; typed freeform fields are redacted automatically, with a per-field “send as typed” toggle if you explicitly choose it.
- **Redaction Audit** is the automated check that Safe Zone text contains no residual Private Zone values. It must report **zero hits** before a Checkpoint can pass.
- **Checkpoints** are mandatory human review steps. Checkpoint 1 shows raw and redacted mail side by side in the App only; raw review material is never written to the Safe Zone and never enters a prompt. The Checkpoint also requires the pipeline tests to be green.
- **Composer** is the model-driven writing step. It receives only the resolved template, the prepared Draft Request, and Safe Zone context. The model is writer-only: it gets no tools, no file access, and no shell, and returns text only. The App runs the deterministic pipeline and the Voice Check, Fact Check, and Coverage checks locally.
- **Restore** replaces Placeholders with real Facts entirely on your PC, for your eyes or the Windows clipboard. It never calls the model and never writes to the Safe Zone.

Redaction is best-effort, not magic: review the pilot and Checkpoint 1 side by side before you use real mail, and check your model Provider's data-retention terms. At rest, the Workspace relies on your Windows account permissions (enable BitLocker or device encryption for extra protection); the NVIDIA NIM key and per-Source Source Credentials live in Windows Credential Manager.

## Updating the App

There is **no auto-updater**, and the App never updates itself. Updates are **manual re-downloads**:

1. Close the App and download the latest zip from the same **Download for Windows** link above.
2. Extract it and replace the old portable folder.
3. Keep your **Workspace** in its own local folder outside the portable app folder. Replacing the portable folder preserves your Workspace, your app settings (`%APPDATA%\com.emailstyleagent.app\settings.json`), the NIM key in Windows Credential Manager, and any Network Source credentials stored there. If your Workspace is inside the old portable folder, move or copy it out first.

Each portable folder includes `BUILD-INFO.txt` with the build UTC time, source commit, executable SHA-256, total size, embedded Python version, and model-weights note. The release description reports the source commit, build time, executable SHA-256, and zip SHA-256.

## Known limitations

- **Unsigned executable, no installer.** This is a portable folder, not an installer, and the executable is not code-signed. Windows SmartScreen may warn on first launch. Download only from the project's GitHub Releases page.
- **No auto-updater.** Updates are manual re-downloads as described above.
- **Gmail OAuth is deferred.** The App does not use Google OAuth or a project-owned Google client. Gmail / Google Workspace is covered by Google Takeout and by the IMAP (read-only) Gmail app-password preset, which is subject to Google's 2-Step Verification, security-key, Advanced Protection, and Workspace admin restrictions.
- **Outlook for Mac `.olm` is deferred.** `.olm` archives are not supported.
- **Network Sources are optional and read-only.** Microsoft Graph requires your own free Entra app registration client ID (no project-owned client ID is assumed or baked in); work or school tenants may require administrator consent, and personal Outlook.com accounts do not. IMAP discovers Sent folders only from the `\Sent` special-use flag and always verifies TLS certificates. There is no background sync, and `/refresh` reconciliation, KPIs, and `/unlearn` remain deferred.
- **Manual validation follow-ups.** Automated tests use synthetic fixtures and deterministic fake transports; no live account is contacted in tests. Importing a real new-Outlook `.pst` export and live IMAP and Microsoft Graph sign-in/fetch are manual validation follow-ups. Classic Outlook PST import fidelity was validated against synthetic PST fixtures; a real classic-Outlook export is still a manual check. Sent-folder detection for PST is name-based, RTF-only bodies are not converted, Thunderbird reads only plain local mbox files (no profile password stores or decryption), and malformed or bodyless messages are dropped with safe reason counts.
- **Free tier is limited-time and rate-limited.** The default OpenCode free model is offered for a limited time, is CLI-only, and can return a free-limit/429 error under load. When that happens, Settings offers a one-click switch to the NVIDIA NIM fallback, which needs your own `nvapi-` key. OpenCode's free-tier sharing terms are not verified by this project.
- **LGPL dependency notice unchanged.** The portable build redistributes `libpff-python` (LGPL-3.0-or-later, alpha release). No new Python wheels or notices were added for the eight Source Types; the new Adapters use Python standard-library modules only. `THIRD_PARTY_NOTICES.md` and the full LGPL-3.0-or-later and GPL-3.0-or-later texts under `LICENSES/` ship in the repository and inside the zip, with a source link to `https://github.com/libyal/libpff`. This notice and source-pointer handling is not a formal legal review.
- **Best-effort Redaction.** The Redaction Audit and Checkpoints cannot guarantee that every sensitive detail is caught. Review the side-by-side screens before passing the Checkpoint.
- **One embedding model choice.** The preferred embedding model is `intfloat/multilingual-e5-small` int8 ONNX (about 129 MiB download); if it fails, a built-in fallback is tried. You can also refuse embeddings and use a keyword-only index.
- **English UI chrome.** Arabic content displays with full RTL support; the App's own interface is English.
- **Deferred to v1.1:** Stage 5 evaluation/regression gating, `/refresh` reconciliation, `/unlearn`, the KPI dashboard (shown as coming soon), export, installer and code signing, the OpenCode install button, and optional paid Provider UI. Gmail OAuth and Outlook for Mac `.olm` are also deferred. The generated `AGENTS.md` / `.opencode/commands/` TUI entry is a compatibility escape hatch, not release-tested.

## Docs and deeper references

- [Development guide](docs/DEVELOPMENT.md) — build, test, bootstrap, portable packaging, and release work for contributors.
- [Portable user guide](app/portable/README.md) — the longer guide that ships as `README.md` inside the zip (start, Providers, all eight Source Types, network credentials, Draft/Reply/Restore, backups, limitations).
- [PLAN.md](PLAN.md) — scope, locked decisions, milestones, mail Source expansion, and v1.1 deferrals.
- [GLOSSARY.md](GLOSSARY.md) — canonical domain vocabulary (Source, Source Type, File Source, Network Source, Source Credentials, Adapter, Provider).
- [Design review 2026-12-14](docs/design-review-2026-12-14.md) and [design review 2026-12-16](docs/design-review-2026-12-16.md) — decision sheets Q1–Q24 and Q25–Q37.
- [Architecture decisions](docs/adr/) — ADRs 0001–0005, including [ADR 0005 read-only Network Sources](docs/adr/0005-readonly-network-sources.md).
- [Device proof v1](docs/device-proof-v1.md) — previously recorded Windows device-pass results, evidence, and known limitations.
- [Device proof — Mail Source expansion](docs/device-proof-mail-expansion.md) — model-free Windows WebView2 proof for the eight Source Types, picker, Import again, error/credential states, and manual live-account follow-ups.
- [App README](app/README.md) and [pipeline README](pipeline/README.md) — App architecture/modules, generalized Source workflow, adapters, and tests.

## License and notices

Email Style Agent is open source under the [MIT License](LICENSE), Copyright (c) 2026 Abdallah Hesham. It is provided **as-is, with no warranty** of any kind, express or implied; see [LICENSE](LICENSE) for the full terms.

The portable zip redistributes third-party components. See [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) for notices covering CPython (PSF-2.0), `libpff-python` (LGPL-3.0-or-later, source at `https://github.com/libyal/libpff`), `mail-parser-reply` (MIT), `beautifulsoup4` (MIT), `python-dateutil` (Apache-2.0), `numpy` (BSD-3-Clause), `fastembed` (Apache-2.0), and `onnxruntime` (MIT). Full license texts are in [LICENSES/](LICENSES/), and the same `LICENSE`, `THIRD_PARTY_NOTICES.md`, and `LICENSES/` files ship inside the portable folder.

Built on OpenCode (MIT), not affiliated with the OpenCode team. Email Style Agent is an independent project; OpenCode is a separate product.
