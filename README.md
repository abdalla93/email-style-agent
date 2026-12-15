# Email Style Agent

A local-first Windows desktop app that learns your email voice from your sent mail, drafts and replies in that voice, suggests answers and values from your history, and improves from your Picks and Edits. Your mail is processed on your PC, and only redacted Safe Zone text ever reaches the model.

## [Download for Windows](https://github.com/abdalla93/email-style-agent/releases/latest/download/email-style-agent-portable-win-x64.zip)

**One zip — the complete portable folder, not just the executable.** Extract `email-style-agent-portable-win-x64.zip`, keep the extracted `email-style-agent-portable` folder together, and double-click `Start Email Style Agent.cmd`. The link always points to the latest successful build from the project's main branch.

## What the App does

- **Learns how you write.** Imports your Sent mail into a local Workspace and learns your Style Profile per language (English and Arabic), your email types and Variations, your Recipient Categories, and your Answer Bank.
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
- **Classic Outlook only for PST export.** The v1 Source Adapter reads a Sent Items `.pst` export from classic Outlook read-only. Outlook does not need to stay open, and the App never connects to your mailbox.
- **No Python or pip needed.** CPython 3.13.17 and the required wheels are bundled. You do need an internet connection for model calls and for the optional embedding model download (about 129 MiB, only after you approve it in the Index screen).

## Quick start

1. **Download and extract.** Get the zip from the link above and extract it. It creates one folder, `email-style-agent-portable`. Keep `email-style-agent.exe`, the `pipeline\` folder, and the other files together.
2. **Start the App.** Double-click `Start Email Style Agent.cmd` (or `email-style-agent.exe`). The executable is unsigned, so Windows SmartScreen may warn on first launch: choose **More info → Run anyway** only if you downloaded it from this page's GitHub Releases link.
3. **Finish the first-run wizard.** Choose a local **Workspace** folder (inside OneDrive, Dropbox, Google Drive, or a network share is blocked unless you type the explicit override), enter your Latin and Arabic display names, and list the addresses you send from. The wizard creates the two-zone Workspace layout.
4. **Check your Provider (optional now, needed for Drafts).** In **Settings**, use **Test free model**; if you hit the free limit, switch to **NVIDIA NIM** and add your `nvapi-` key.
5. **Bring in your Sent mail.** In classic Outlook, export **Sent Items** to a `.pst` file, then open **Mail sources → Add source → Outlook (classic desktop)**, preview the folders, confirm a Sent folder, and import. Next run **Pilot**, review **Redaction review**, and pass **Checkpoint 1**; then approve or refuse embeddings in **Index**, build the index, and run **Analyze** and the Answer Bank review. The in-App user guide (`README.md` inside the extracted folder) walks through every screen.
6. **Create your first Draft.** Open **Draft**, choose the email type, language, recipient and relationship, and context, then select **Generate 3 Options**. Pick one Option, optionally Edit it, mark it as Final, and use **Restore** to replace Placeholders with real values for your clipboard.

## Privacy model: Private Zone and Safe Zone

Email Style Agent separates your data into two zones, and the App enforces the boundary in code:

| Private Zone — stays on your PC | Safe Zone — may reach the model |
|---|---|
| Raw imported mail, address/name mappings, real Facts, raw Edits and Finals, restored text, and raw review material | Redacted mail, learned Style Profiles, email types, Answer Bank entries, the search index, and the redacted context of a Draft Request |

- **Redaction** runs locally before anything is sent: identifying and sensitive values (emails, phones, amounts, dates, names, organizations, and more) are replaced with stable Placeholders. Unknown capitalized names are masked by default; typed freeform fields are redacted automatically, with a per-field “send as typed” toggle if you explicitly choose it.
- **Redaction Audit** is the automated check that Safe Zone text contains no residual Private Zone values. It must report **zero hits** before a Checkpoint can pass.
- **Checkpoints** are mandatory human review steps. Checkpoint 1 shows raw and redacted mail side by side in the App only; raw review material is never written to the Safe Zone and never enters a prompt. The Checkpoint also requires the pipeline tests to be green.
- **Composer** is the model-driven writing step. It receives only the resolved template, the prepared Draft Request, and Safe Zone context. The model is writer-only: it gets no tools, no file access, and no shell, and returns text only. The App runs the deterministic pipeline and the Voice Check, Fact Check, and Coverage checks locally.
- **Restore** replaces Placeholders with real Facts entirely on your PC, for your eyes or the Windows clipboard. It never calls the model and never writes to the Safe Zone.

Redaction is best-effort, not magic: review the pilot and Checkpoint 1 side by side before you use real mail, and check your model Provider's data-retention terms. At rest, the Workspace relies on your Windows account permissions (enable BitLocker or device encryption for extra protection); the NIM key lives in Windows Credential Manager.

## Updating the App

There is **no auto-updater**, and the App never updates itself. Updates are **manual re-downloads**:

1. Close the App and download the latest zip from the same **Download for Windows** link above.
2. Extract it and replace the old portable folder.
3. Keep your **Workspace** in its own local folder outside the portable app folder. Replacing the portable folder preserves your Workspace, your app settings (`%APPDATA%\com.emailstyleagent.app\settings.json`), and your NIM key in Windows Credential Manager. If your Workspace is inside the old portable folder, move or copy it out first.

Each portable folder includes `BUILD-INFO.txt` with the build UTC time, source commit, executable SHA-256, total size, embedded Python version, and model-weights note. The release description reports the source commit, build time, executable SHA-256, and zip SHA-256.

## Known limitations in v1

- **Unsigned executable, no installer.** This is a portable folder, not an installer, and the executable is not code-signed. Windows SmartScreen may warn on first launch. Download only from the project's GitHub Releases page.
- **No auto-updater.** Updates are manual re-downloads as described above.
- **Outlook classic PST Source only.** The v1 Outlook Adapter imports Sent folders from a classic Outlook `.pst` export; other Sources (Gmail, IMAP, Thunderbird, Microsoft Graph) are listed as coming later. Sent-folder detection is name-based, and RTF-only message bodies are not converted. Import fidelity was validated against synthetic PST fixtures; a real classic-Outlook export is still a manual check.
- **Free tier is limited-time and rate-limited.** The default OpenCode free model is offered for a limited time, is CLI-only, and can return a free-limit/429 error under load. When that happens, Settings offers a one-click switch to the NVIDIA NIM fallback, which needs your own `nvapi-` key. OpenCode's free-tier sharing terms are not verified by this project.
- **LGPL dependency notice.** The portable build redistributes `libpff-python` (LGPL-3.0-or-later, alpha release). `THIRD_PARTY_NOTICES.md` and the full LGPL-3.0-or-later and GPL-3.0-or-later texts under `LICENSES/` ship in the repository and inside the zip, with a source link to `https://github.com/libyal/libpff`. This notice and source-pointer handling is not a formal legal review.
- **Best-effort Redaction.** The Redaction Audit and Checkpoints cannot guarantee that every sensitive detail is caught. Review the side-by-side screens before passing the Checkpoint.
- **One embedding model choice.** The preferred embedding model is `intfloat/multilingual-e5-small` int8 ONNX (about 129 MiB download); if it fails, a built-in fallback is tried. You can also refuse embeddings and use a keyword-only index.
- **English UI chrome.** Arabic content displays with full RTL support; the App's own interface is English in v1.
- **Deferred to v1.1:** Stage 5 evaluation/regression gating, `/refresh` reconciliation, `/unlearn`, the KPI dashboard (shown as coming soon), export, installer and code signing, the OpenCode install button, more mail Adapters, and optional paid Providers. The generated `AGENTS.md` / `.opencode/commands/` TUI entry is a compatibility escape hatch, not release-tested.

## Docs and deeper references

- [Development guide](docs/DEVELOPMENT.md) — build, test, bootstrap, portable packaging, and release work for contributors.
- [Portable user guide](app/portable/README.md) — the longer guide that ships as `README.md` inside the zip (start, providers, mail import, Draft/Reply/Restore, backups, limitations).
- [PLAN.md](PLAN.md) — scope, locked decisions, milestones, and v1.1 deferrals.
- [GLOSSARY.md](GLOSSARY.md) — canonical domain vocabulary.
- [Decision sheet](docs/design-review-2026-12-14.md) and [architecture decisions](docs/adr/) — design review Q1–Q24 and ADRs.
- [Device proof v1](docs/device-proof-v1.md) — real Windows device-pass results, evidence, and known limitations.
- [App README](app/README.md) and [pipeline README](pipeline/README.md) — App architecture/modules and the embedded Python pipeline.

## License and notices

Email Style Agent is open source under the [MIT License](LICENSE), Copyright (c) 2026 Abdallah Hesham. It is provided **as-is, with no warranty** of any kind, express or implied; see [LICENSE](LICENSE) for the full terms.

The portable zip redistributes third-party components. See [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) for notices covering CPython (PSF-2.0), `libpff-python` (LGPL-3.0-or-later, source at `https://github.com/libyal/libpff`), `mail-parser-reply` (MIT), `beautifulsoup4` (MIT), `python-dateutil` (Apache-2.0), `numpy` (BSD-3-Clause), `fastembed` (Apache-2.0), and `onnxruntime` (MIT). Full license texts are in [LICENSES/](LICENSES/), and the same `LICENSE`, `THIRD_PARTY_NOTICES.md`, and `LICENSES/` files ship inside the portable folder.

Built on OpenCode (MIT), not affiliated with the OpenCode team. Email Style Agent is an independent project; OpenCode is a separate product.
