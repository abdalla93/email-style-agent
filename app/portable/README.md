# Email Style Agent — portable v1 (Windows, no installer)

This folder is a self-contained Windows build of Email Style Agent. It contains
the app, the embedded Python 3.13.17 pipeline runtime and wheels, and the
pipeline scripts/tests. It does **not** need Python, pip, or a network connection
for local pipeline work, and it includes no model weights or mail data.

**Local exports stay offline; Network Sources connect read-only only when you
add one.**

Built on OpenCode (MIT), not affiliated with the OpenCode team.

## Start

1. Double-click `Start Email Style Agent.cmd` (or `email-style-agent.exe`).
2. Keep `email-style-agent.exe` and the `pipeline\` folder together. Copying the
   exe alone will break Diagnostics and every workflow that uses the pipeline.
3. Requirements on the PC:
   - Windows 10/11 x64 with Microsoft Edge WebView2 Runtime (preinstalled on
     current Windows 11).
   - For the default free OpenCode profile: OpenCode CLI v2.5.1+ on `PATH`
     (or `%USERPROFILE%\.opencode\bin`), signed in once with
     `opencode auth login`. No API key is entered in the App.
   - No single mail client is required. Classic Outlook is needed only if you use
     the **Outlook (classic desktop)** Source Type; new Outlook for Windows has
     its own mail-only `.pst` export. Optional Network Sources need an internet
     connection only when you preview or import them.

No installer or code signing is included, and there is no auto-updater. The
executable is unsigned, so Windows SmartScreen may warn when you first run it;
download this portable zip only from the project's GitHub Releases page. Do not
move the portable folder inside OneDrive/Dropbox/Google Drive if you intend to
use it as your Workspace; Workspace setup blocks sync roots and network paths
unless you type the explicit override.

## Updating and license files

- Updates are manual re-downloads: download the latest
  `email-style-agent-portable-win-x64.zip` from GitHub Releases, extract it,
  and replace this portable app folder. There is no auto-updater and the App
  never updates itself.
- Replacing the portable folder preserves your **Workspace** and app settings:
  keep the Workspace in its own local folder outside the portable app folder,
  and app settings stay in `%APPDATA%\com.emailstyleagent.app\settings.json`.
  If your Workspace is inside the old portable folder, move or copy it out
  before replacing the folder. The NVIDIA NIM key and per-Source Source
  Credentials stay in Windows Credential Manager; non-secret Network Source
  connection profiles live inside the Workspace's Private Zone.
- License and build files shipped alongside the App:
  - `LICENSE` — MIT license for Email Style Agent
  - `THIRD_PARTY_NOTICES.md` — third-party notices for the bundled Python
    stack, including the `libpff-python` source link
  - `LICENSES\LGPL-3.0-or-later.txt` and `LICENSES\GPL-3.0-or-later.txt` —
    LGPL-3.0-or-later and incorporated GPL-3.0-or-later license texts
  - `BUILD-INFO.txt` — build UTC time, build commit, executable SHA-256, total
    size, embedded Python version, and model-weights note
  - `README.md` — this user guide
  - `pipeline\` — embedded Python 3.13.17 runtime, wheels, scripts, tests, and
    `embedding_models.json`; individual wheel license files remain under
    `pipeline\vendor\python\Lib\site-packages\*.dist-info\licenses\`

## First run and Workspace

- The first-run wizard asks for a local **Workspace** folder, your Latin and
  Arabic display names, and every address you send from.
- The Workspace keeps two zones: `data/private/` (raw mail, mappings, real
  facts, restored drafts, review files — stays on this PC and is never sent to
  the model) and `data/safe/` + `profile/` + `drafts/` + `feedback/`
  (redacted/derived text the App may send to the model).
- Network Source connection details (IMAP host/port/TLS/username or Microsoft
  Graph client ID/account) are non-secret and live in the Private Zone at
  `data/private/sources/<source_id>.json`. Source Credentials never live in the
  Workspace; they stay only in Windows Credential Manager.
- App settings live in `%APPDATA%\com.emailstyleagent.app\settings.json`.
- The default embedding-model cache is `%LOCALAPPDATA%\com.emailstyleagent.app\model-cache`.
  To keep model weights off the system drive, set
  `EMAIL_STYLE_AGENT_MODEL_CACHE` to a folder outside the Workspace and portable
  folder before starting the App, for example:
  ```powershell
  $env:EMAIL_STYLE_AGENT_MODEL_CACHE = "<folder-outside-workspace-and-portable-app>"
  & ".\Start Email Style Agent.cmd"
  ```
  The cache inside the Workspace or portable repository is rejected.

## Providers

- **OpenCode Free — DeepSeek V4.1 Flash (default):** `opencode/deepseek-v4.1-flash-free`
  through the OpenCode CLI, writer-only with a deny-all agent (no tools, no file
  reads, no scripts). No API key. The free tier is offered for a limited time;
  when the free limit/429 is reached, Settings explains the limit and offers a
  one-click switch to the NVIDIA NIM fallback.
- **NVIDIA NIM fallback:** direct HTTPS to `deepseek-ai/deepseek-v4.1-flash`.
  Paste an `nvapi-` key in Settings; it is stored in Windows Credential Manager
  (`email-style-agent/nvidia-nim-api-key`), never in settings files or the
  Workspace. Switch back to the free profile at any time.
- Settings → "Test free model" / "Test NIM fallback" makes a writer-only test
  call and shows the reply, tokens, and cost/failure state.

## Mail import: eight Source Types

Open **Mail sources → Add source**. All eight Source Types are available in
this order. Each one shows its own setup steps inline, a native Windows
file/folder picker where files or folders are involved, and an editable or
pasteable path field as a fallback. Choosing with the picker fills the path
field; you can also type or paste a path. For every Source Type the App previews
the folders/files/entries with total and configured-address From-match counts
and requires an explicit confirmation checkbox before anything is imported.

Only messages whose From address matches one of the sending addresses saved in
Workspace setup are converted. Converted mail becomes plain `.eml` files in the
Private Zone at `data/private/eml/<source_id>/msg-0001.eml` ... plus
`import_manifest.jsonl`; every manifest row carries `source_id`. Original
exports, folders, archives, and profiles are never modified.

### 1. Outlook (classic desktop)

1. In Outlook classic open **File → Open & Export → Import/Export**, choose
   **Export to a file → Outlook Data File (.pst)**, select **Sent Items**
   (include subfolders if you use them), and finish the export.
2. In the App open **Mail sources → Add source → Outlook (classic desktop)**.
   Enter a Source name and choose or enter the exported `.pst` path.
3. Preview every folder with total and From-match counts, confirm a **Sent**
   folder candidate, and import. Sent-folder detection is name-based and shown
   for your confirmation; RTF-only message bodies are not converted.

### 2. Outlook (new for Windows)

1. In new Outlook for Windows open **Settings → Files → Export → Get started**
   and export the mail-only `.pst` file. Calendar and contacts are not included
   in this export.
2. In the App choose **Outlook (new for Windows)**, enter a Source name, and
   choose or enter the exported `.pst` path.
3. Preview, confirm the Sent folder candidate, and import through the same
   verification and conversion path as classic Outlook.

### 3. Gmail / Google Workspace

1. Open Google Takeout, choose **Mail**, select the **Sent** label or all mail,
   and create the export. Download and extract the archive if you prefer; split
   exports may contain multiple `.mbox` parts or per-label `.mbox` files.
2. In the App choose **Gmail / Google Workspace**. Select a `.mbox` file, a
   `.zip` or `.tgz` archive, or a folder, or choose multiple files / type one
   path per line. Archives are extracted into a temporary folder outside the
   Workspace and cleaned up; originals stay untouched.
3. Preview the Takeout entries with total, Gmail Sent label, and From-match
   counts. A message is a Sent candidate when its From address matches your
   configured address and `X-Gmail-Labels` includes `Sent` (quoted labels with
   commas and non-Latin labels are parsed as proper CSV). Only when the labels
   header is absent does a Sent-named export fallback apply. Messages repeated
   across split parts or label mboxes are deduplicated by `Message-ID`.

### 4. MBOX file

1. Export your Sent mailbox as standard `.mbox` files from Apple Mail,
   Thunderbird, or another mail tool.
2. In the App choose **MBOX file**. Choose one or more `.mbox` files or a
   folder of `.mbox` files, or type one path per line.
3. Preview Sent-named `.mbox` candidates with total and From-match counts,
   confirm, and import From-matching messages. Original files are untouched.

### 5. EML files

1. Collect Sent messages as individual `.eml` files (for example from a
   Windows Mail/People export or another mail tool) in a folder or a `.zip`
   archive.
2. In the App choose **EML files**. Choose the folder (scanned recursively for
   `.eml` files) or `.zip` archive, or enter its path. Non-`.eml` entries are
   ignored safely.
3. Preview the `.eml` count and From-match count, confirm, and import. Matching
   messages are copied as `.eml`; malformed or bodyless messages are dropped
   with safe reason counts.

### 6. Thunderbird

1. Close Thunderbird before importing so its mailbox files are not being
   written while the App reads them.
2. In the App choose **Thunderbird**. The App checks the default local
   Thunderbird profile locations (`profiles.ini` and the `Profiles` folder) and
   lists default profiles. Choose a listed profile, or browse to another
   profile folder, mail folder, or plain Sent mbox file, or type its path.
3. Preview Sent-named mbox candidates such as `Sent` and `Sent Items` with
   total and From-match counts, confirm, and import. Only plain local mbox
   files are read; `.msf` indexes, password stores, and other profile data are
   ignored, and the Thunderbird profile is never modified.

### 7. IMAP (read-only) — optional Network Source

1. Turn on the required account security and create an app password for your mail service
   when your mail service requires one:
   - **Gmail** — `imap.gmail.com:993`, implicit TLS. Turn on 2-Step Verification
     and create an app password (Google Account → Security → App passwords).
     Gmail rejects your normal Google password for IMAP. App passwords are
     unavailable with security-key-only 2-Step Verification, Advanced
     Protection, or when a Google Workspace admin blocks app passwords or IMAP
     access; use a local export Source Type instead if blocked.
   - **iCloud** — `imap.mail.me.com:993`, implicit TLS. Create an app-specific
     password at appleid.apple.com.
   - **Yahoo** — `imap.mail.yahoo.com:993`, implicit TLS. Generate an app
     password in Yahoo Account Security.
   - **Zoho** — `imap.zoho.com:993`, implicit TLS. Use an app password or your
     Zoho mail password if app passwords are not enabled.
   - **Fastmail** — `imap.fastmail.com:993`, implicit TLS. Create an app
     password in Fastmail Settings → Privacy & Security → App passwords.
   - **Custom IMAP server** — enter the host, port (993 implicit TLS or 143
     STARTTLS are typical), TLS mode, and username.
2. In the App choose **IMAP (read-only)**, pick a preset or Custom, enter the
   username and masked app password, and check Sent folders. TLS certificate
   verification is always on; there is no option to bypass it.
3. The App discovers Sent folders only from the RFC 6154 `\Sent` special-use
   flag and shows candidates for explicit confirmation. It reads with
   `EXAMINE` and `BODY.PEEK[]` only; it never sets flags, deletes, moves, copies,
   appends, or expunges anything, and logs out cleanly. Preview counts total and
   From-match messages before you confirm.

### 8. Microsoft 365 / Outlook.com (read-only) — optional Network Source

1. Register your own free Microsoft Entra app (one-time setup; no project-owned
   client ID is assumed or shipped):
   - In the Microsoft Entra admin center open **App registrations → New
     registration**. Under **Supported account types** choose **Accounts in any
     organizational directory (Any Microsoft Entra ID tenant - Multitenant) and
     personal Microsoft accounts (e.g. Skype, Xbox)**.
   - Under **Authentication → Advanced settings**, set **Allow public client
     flows** to **Yes**. No client secret and no redirect URI are needed; never
     create a client secret for this desktop app.
   - Under **API permissions → Add a permission → Microsoft Graph → Delegated
     permissions**, add `Mail.Read` and `User.Read` (no application
     permissions). The app requests `offline_access Mail.Read User.Read`
     against the `common` authority; access tokens stay in App memory only and
     the refresh token goes only to Windows Credential Manager.
   - Copy the **Application (client) ID** GUID and keep it for the App.
2. In the App choose **Microsoft 365 / Outlook.com (read-only)**, enter a
   Source name and your client ID, then select **Sign in with Microsoft**.
   Open the Microsoft verification page in your browser (or copy the code) and
   enter the displayed user code. The App polls until you approve, stops when
   the code expires, and lets you cancel.
3. Work or school tenants may require an administrator to approve or grant
   admin consent; contact your administrator if Microsoft reports admin
   consent required, or use a local export Source Type. Personal Outlook.com
   accounts do not need this step.
4. Preview the well-known `sentitems` folder with paged total and From-match
   counts, confirm, and import. All requests are GET-only under `Mail.Read`;
   raw MIME is fetched from `/me/messages/{id}/$value` with paging and
   retry/backoff on throttling. No message, folder, or flag is changed.

### Import again and common import behavior

- Every Source in the list has **Import again**. Local-file Source Types ask
  for a fresh export, archive, folder, or Thunderbird profile/mbox and run the
  same preview and explicit confirmation again. Network Sources reuse the saved
  Private Zone connection profile and Source Credentials, or ask you to update
  the app password / sign in with Microsoft again if the saved credentials are
  missing or expired.
- Import again keeps the same `source_id` and Source record. It converts into a
  staging directory and atomically replaces that Source's `.eml` set and
  manifest only after conversion succeeds, updating imported/skipped/dropped
  counts and the last-imported time. A failed Import again leaves the previous
  `.eml` files, manifest, counts, and timestamp untouched.
- Preview actions never create a Source, write `.eml` files, or save
  credentials; a new Source and its credentials (for Network Sources) are
  registered only after you confirm.

### Network Source credentials and Forget credentials

- Network Sources are optional. Nothing contacts a network until you start
  preview, sign-in, or import for a Network Source; there is no background sync
  or scheduling.
- Source Credentials (IMAP app password or Microsoft Graph refresh token) are
  stored only in Windows Credential Manager, one target per Source
  (`email-style-agent/source/<source_id>`). They are masked in password fields
  and never returned by the App, written to Workspace files, logged, or
  included in error text.
- Non-secret connection details live only in the Private Zone at
  `data/private/sources/<source_id>.json`: IMAP host, port, TLS mode, username;
  or Graph client ID and signed-in account. No addresses or credentials are put
  in the Safe Zone Source registry (`data/safe/sources.json`); the Sources list
  shows only whether credentials are saved.
- For a Network Source with saved credentials, **Forget credentials** removes
  the stored secret while keeping the Source record, connection profile, and
  already-imported `.eml` files. It is safe to repeat and succeeds harmlessly
  when no secret is stored. After forgetting, use **Import again** to reconnect
  and save a new app password or sign in again.

## Redaction pipeline and Checkpoint 1

1. **Pilot** — runs the pipeline test suite first, then parses/redacts a ~50
   email random sample (all mail if fewer) into a safe report with up to 10
   redacted samples and a mandatory zero-hit Safe Zone audit.
2. **Redaction review** — app-only side-by-side raw vs redacted viewer, unknown
   name candidates (add a name/alias and re-run redaction; the audit must stay
   at 0 hits), and the Checkpoint 1 panel. Pass Checkpoint 1 to run the full
   pipeline with a seeded ~10% thread Holdout; raw review material stays in the
   Private Zone and never enters a prompt.

## Index, Stats, and Style Profiles

- **Index** — before any download the embedding approval dialog shows the model
  name, exact download size, license, SHA-256 checksum, and fallback model. The
  preferred model is `intfloat/multilingual-e5-small` int8 ONNX (112.8 MiB
  weights / 129.1 MiB total download, MIT, pinned Xenova conversion); the
  automatic fallback is built-in `paraphrase-multilingual-MiniLM-L12-v2`
  (224.2 MiB weights / 240.5 MiB total, Apache-2.0). After approval the model
  downloads to the external cache, is checksum-verified and smoke-loaded, and
  the hybrid index (SQLite FTS5 + numpy cosine + RRF) is built. Refusing
  embeddings keeps the App usable with a keyword-only BM25 index. Build never
  downloads on its own.
- **Analyze** — deterministic stats dashboards (English/Arabic, Arabic script
  habits, thin-data warnings) and separate English/Arabic Style Profiles
  generated through the writer-only Composer. Fewer than 40 emails in a language
  is "too thin": no full Style Profile is built for it and Drafting uses
  sensible defaults plus your feedback; fewer than 150 is marked thin.
- **Recipients / Email types / Answer bank** — recipient categories and people
  notes (confirm/rename), email types × variations with weights, avoid phrases
  and verbatim signature templates, and the Answer Bank with LOW/MASKED
  sensitivity classes and private facts.

## Draft, Pick / Edit / Final

- **Draft** — choose type, language, recipient/relationship, and context.
  Typed freeform context is auto-redacted locally (with a per-field "send as
  typed" toggle); accepted Suggestions come from the Answer Bank. The App asks
  the writer-only Composer for exactly three Options mapped to your top
  Variations, then runs Voice Check and Fact Check before showing them, fixing
  up to 2 rounds. Unresolved placeholders are highlighted/listed.
- **Pick 1/2/3**, **Edit** (optional critique), and **Final** update Variation
  weights (never below the 10% floor), log redacted choices/edits/finals, feed
  Lessons, snapshot `profile/history/` and append `profile/CHANGELOG.md`.
  Raw edit/final copies stay in the Private Zone; Final promotes an approved
  draft into retrieval (capped at 40% of exemplars).

## Restore (real values) and clipboard

- On a saved Draft or reply Draft, choose **Restore real values…**. The Restore
  dialog lists every unresolved placeholder with same-Recipient-Alias
  candidates and provenance (values from your own request context or `<ME>` are
  also offered); placeholders with no candidate are marked **Manual fill**.
- The restored preview is **app-only** and reads the Private Zone only for
  display. **Copy** sends the exact restored text to the real Windows clipboard;
  **Save** writes `<draft_id>_option_<n>.txt` under `data/private/restored/`.
  Paste into Outlook yourself — the App never sends mail.
- Restore never calls the model and never writes the Safe Zone, `drafts/`, or
  `feedback/`.

## Reply intake and reply Draft

- Open **Reply**. Paste the incoming email, drop/import a `.txt` or `.eml`
  file, or save it as `data/private/inbox/incoming.txt` in the Workspace.
- The App sanitizes visible text, flags injection attempts with a one-line
  warning, redacts locally, audits the preview, and shows the redacted preview
  wrapped as `<untrusted_email>`. Raw incoming text stays in the Private Zone.
- The writer-only Composer analyses sender category, language, tone,
  questions/requests, deadlines, and an optional clarifying question; the App
  classifies the reply type and retrieves same-language exemplars.
- **Draft 3 reply Options** generates three replies in the incoming language
  (or your explicit override) with per-question Suggestions, Voice Check, Fact
  Check, and deterministic every-question **Coverage** verification (up to 2
  fix rounds). Reply-mode `feedback/pending.json` stores a summary only (no
  incoming or context text). Restore works on reply Drafts too.

## Diagnostics

Open **Diagnostics** to see the bundled Python 3.13.17 bundle status and run
the pipeline test suite and a smoke roundtrip (SQLite FTS5 + Workspace probe)
through the embedded interpreter against your Workspace. No system Python, pip,
or model download is needed. The pipeline test suite uses synthetic fixtures
and fake transports only; it never contacts a live mail server or account.

## Backups and recovery

The small, important files to back up regularly (copy while the App is
closed):

- `profile/` (setup state, Style Profiles, weights, Answer Bank, Lessons,
  `CHANGELOG.md`, and `profile/history/` snapshots)
- `data/private/maps/` (placeholder ↔ real-value mappings and names)
- `data/private/facts.json` (real masked facts for Restore/Suggestions)
- optionally `data/private/sources/` (non-secret Network Source connection
  profiles), `data/safe/`, `drafts/`, `feedback/`, `prompts/`, and
  `data/private/restored/`

Do not copy raw `data/private/` mail or `data/private/facts.json` into a sync
folder or share it. Lesson/weight/snapshot recovery can use
`profile/history/<timestamp>/`; a full restore is copying the files above back
into the Workspace while the App is closed. App settings are only
`%APPDATA%\com.emailstyleagent.app\settings.json`; the NIM key and Network
Source Source Credentials are in Windows Credential Manager and are not part of
the Workspace backup (restoring a Workspace elsewhere keeps Network Sources'
profiles/imported `.eml` files, but you must reconnect and save each Network
Source's credential again with Import again). Model weights can be re-downloaded
after approval.

## Known limitations (v1)

- **No installer and no code signing** (v1.1), and **no auto-updater**:
  portable folder updates are manual re-downloads from Releases that replace
  the app folder while preserving your Workspace and app settings. The unsigned
  executable may trigger Windows SmartScreen.
- The free OpenCode model tier is **for a limited time** and CLI-only; heavy use
  can hit the free-limit/429 state. The NIM fallback needs your own `nvapi-`
  key and has not been exercised live with a real key in this build's proof.
- Embedding choice: e5-small int8 (custom fastembed/ONNX) is preferred; the
  MiniLM fallback is automatic on failure. The retrieval comparison is only a
  tiny synthetic smoke test, not a quality benchmark.
- **Gmail OAuth is deferred.** Gmail / Google Workspace uses Google Takeout and
  the IMAP app-password preset; Gmail app passwords have the 2-Step
  Verification, security-key-only, Advanced Protection, and Workspace admin
  restrictions described above.
- **Outlook for Mac `.olm` is deferred.**
- **Optional Network Sources are read-only and unverified live here.** IMAP and
  Microsoft Graph automated tests use synthetic fixtures and deterministic fake
  transports; live IMAP and Graph sign-in/fetch are manual follow-ups and no
  live account is exercised in tests. Microsoft Graph uses your own free Entra
  app registration client ID (no project-owned client ID is baked in), and work
  or school tenants may require an administrator to grant admin consent. IMAP
  relies on the server's `\Sent` special-use flag and always verifies TLS
  certificates; servers without that flag cannot be previewed through IMAP.
- **PST and file imports were validated on synthetic fixtures.** Real classic
  Outlook and real new-Outlook `.pst` exports are manual follow-ups. Classic
  Sent-folder detection is name-based; RTF-only bodies are not converted.
  Thunderbird reads only plain local mbox files and never reads encrypted
  password stores. Malformed or bodyless messages are dropped with safe reason
  counts. There is no background sync, and `/refresh` reconciliation, KPIs, and
  `/unlearn` remain deferred.
- `libpff-python` is LGPL-3.0-or-later and an alpha release. The portable
  folder ships `THIRD_PARTY_NOTICES.md` with a `libpff-python` source link and
  the LGPL-3.0-or-later/GPL-3.0-or-later texts under `LICENSES\`; this notice
  and source-pointer handling is not a formal legal review. No new wheels or
  notices were added for the eight Source Types; the new Adapters use Python
  standard-library modules only. The evaluated MIT Rust `outlook-pst` fallback
  is not wired in.
- Deferred to v1.1: Stage 5 evaluation/regression gating, `/refresh`
  reconciliation, `/unlearn`, KPI dashboard, export, installer/signing,
  OpenCode install button, optional paid Providers, and Gmail OAuth /
  Outlook for Mac `.olm` support.
- The TUI/`AGENTS.md`/`.opencode/commands` entry is a generated compatibility
  escape hatch, not release-tested. English UI chrome; Arabic content renders
  RTL.
- Best-effort redaction is not a guarantee: review the pilot and Checkpoint 1
  side-by-side before approving, and remember the model Provider's
  data-retention settings.
