# Email Style Agent — portable v1 (Windows, no installer)

This folder is a self-contained Windows build of Email Style Agent. It contains
the app, the embedded Python 3.13.17 pipeline runtime and wheels, and the
pipeline scripts/tests. It does **not** need Python, pip, or a network connection
for local pipeline work, and it includes no model weights or mail data.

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
   - Classic Outlook is only needed to export your mail; the App reads the
     exported `.pst` file read-only.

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
  before replacing the folder. The NVIDIA NIM key stays in Windows Credential
  Manager.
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
- App settings live in `%APPDATA%\com.emailstyleagent.app\settings.json`.
- The default embedding-model cache is `%LOCALAPPDATA%\com.emailstyleagent.app\model-cache`.
  To keep model weights off C:, set `EMAIL_STYLE_AGENT_MODEL_CACHE` to a folder
  outside the Workspace and repository before starting the App, for example:
  ```powershell
  $env:EMAIL_STYLE_AGENT_MODEL_CACHE = "H:\work\email-model-cache"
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

## Mail import (Outlook classic PST)

1. In Outlook classic: **File → Open & Export → Import/Export → Export to a
   file → Outlook Data File (.pst)**, select **Sent Items** (include
   subfolders if you use them), and finish the export.
2. In the App open **Mail sources → Add source → Outlook (classic desktop)**.
   Enter a source name and the exported `.pst` path.
3. The App previews every folder with total and From-match counts. Confirm a
   **Sent** folder candidate and import. Only messages whose From address
   matches a configured sending address are converted to `.eml` in the Private
   Zone; the original `.pst` is never modified. Imported, skipped, and dropped
   counts with reasons are shown. Other providers (Gmail, IMAP, Thunderbird)
   are listed as coming later.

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
through the embedded interpreter against your Workspace. No system Python,
pip, or network connection is used.

## Backups and recovery

The small, important files to back up regularly (copy while the App is
closed):

- `profile/` (setup state, Style Profiles, weights, Answer Bank, Lessons,
  `CHANGELOG.md`, and `profile/history/` snapshots)
- `data/private/maps/` (placeholder ↔ real-value mappings and names)
- `data/private/facts.json` (real masked facts for Restore/Suggestions)
- optionally `data/safe/`, `drafts/`, `feedback/`, `prompts/`, and
  `data/private/restored/`

Do not copy raw `data/private/` mail or `data/private/facts.json` into a sync
folder or share it. Lesson/weight/snapshot recovery can use
`profile/history/<timestamp>/`; a full restore is copying the files above back
into the Workspace while the App is closed. App settings are only
`%APPDATA%\com.emailstyleagent.app\settings.json`; the NIM key is in Windows
Credential Manager. Model weights can be re-downloaded after approval.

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
- Outlook import was validated on the committed **synthetic** PST fixture;
  importing a real classic-Outlook Sent-Items `.pst` export is unverified here
  (see `docs/device-proof-v1.md`). Folder candidate detection is name-based;
  RTF-only bodies are not converted.
- `libpff-python` is LGPL-3.0-or-later and an alpha release. The portable
  folder ships `THIRD_PARTY_NOTICES.md` with a `libpff-python` source link and
  the LGPL-3.0-or-later/GPL-3.0-or-later texts under `LICENSES\`; this notice
  and source-pointer handling is not a formal legal review. The evaluated MIT
  Rust `outlook-pst` fallback is not wired in.
- Deferred to v1.1: Stage 5 evaluation/regression gating, `/refresh`
  reconciliation, `/unlearn`, KPI dashboard, export, installer/signing,
  OpenCode install button, more adapters (Gmail Takeout, IMAP, Thunderbird,
  Graph), and optional paid providers.
- The TUI/`AGENTS.md`/`.opencode/commands` entry is a generated compatibility
  escape hatch, not release-tested. English UI chrome; Arabic content renders
  RTL.
- Best-effort redaction is not a guarantee: review the pilot and Checkpoint 1
  side-by-side before approving, and remember the provider's data-retention
  settings.
