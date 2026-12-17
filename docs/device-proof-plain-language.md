# Device proof — Plain-language wording and navigation (ticket 08)

Date: **2026-12-17** (UTC). Ticket:
[08-final-integration-device-proof.md](../.scratch/plain-language-ui/issues/08-final-integration-device-proof.md).
This is the real Windows Tauri App model-free device pass for the plain-language
UI pass (tickets 01–07): grouped task-first navigation, the Get started
checklist landing screen, plain labels and descriptions, technical detail behind
shared disclosures, the Settings → AI instructions split, and the vocabulary
lint. The build used synthetic fixtures only and made **no live model calls**;
no real mail account, mailbox export, credential, or live provider request was
used.

Proof artifacts (fixture tree, proof Workspace, screenshots, portable build
output) live outside the repository under **`<proof-root>`** (local example:
`plain-language-proof` next to a separate portable build). Committed proof
scripts and sanitized JSON evidence live under
[`docs/device-proof/`](device-proof/); screenshots are stored outside the repo
at `<proof-root>\screenshots\`. Evidence JSON contains no local machine paths,
raw mail, tokens, or secrets. The App ran against fresh isolated App settings
for the first-run proof; the prior App settings were restored afterwards and no
`email-style-agent` process was left running.

## Build and toolchain

| Item | Value |
|---|---|
| Branch | `t3/simplify-app-wording-navigation` (from base `a23a998`) |
| Proof binary build commit | `9ea3e79e01007cf8a45103a87a9a3b34c3cd9e03` (`fix(review): address plain-language review findings and share UI label helpers`) |
| Portable build UTC | `2026-12-17T12:32:19Z` |
| Executable | `email-style-agent.exe`, SHA-256 `453766877146b017f9d3f4c5d2e3015c3fa3ebef0c77a22df4d38543a8213c3be` |
| Portable folder | 171 MiB / 179,269,643 bytes (embedded CPython 3.13.17; model weights not included) |
| Machine / OS | Windows 11 x64 (build machine), interactive desktop session |
| UI driver | [`docs/device-proof/ui.mjs`](device-proof/ui.mjs) over WebView2 CDP port 9223 |
| Proof scripts | [`plain_00_setup.js`](device-proof/plain_00_setup.js), [`plain_01_flow_progress.js`](device-proof/plain_01_flow_progress.js), [`plain_02_capture_view.js`](device-proof/plain_02_capture_view.js) |
| Synthetic fixture builder | [`docs/device-proof/make_mail_proof_fixtures.py`](device-proof/make_mail_proof_fixtures.py) (38 synthetic fixture files, including `synthetic_sent.pst`) |

## Exact commands (proof pattern)

Machine-specific paths are shown as placeholders; no local paths are stored in
committed scripts or evidence.

```powershell
# 1. Fast verification gate on the integrated branch
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\check.ps1 -Quiet

# 2. Portable proof build from commit 9ea3e79
powershell -NoProfile -ExecutionPolicy Bypass -File app\scripts\build-portable.ps1 -Destination <proof-root>\portable

# 3. Synthetic fixtures only
python docs\device-proof\make_mail_proof_fixtures.py --out <proof-root>

# 4. Launch the real portable App from a fresh App-settings state with WebView2 CDP
$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--remote-debugging-port=9223"
Start-Process "<proof-root>\portable\email-style-agent.exe"

# 5. Inject the proof roots at runtime (values stay out of the repo)
node docs\device-proof\ui.mjs run <proof-root>\plain_init.js

# 6. Run phases and capture sanitized evidence
node docs\device-proof\ui.mjs run docs\device-proof\plain_00_setup.js > docs\device-proof\out-plain-00-setup.json
node docs\device-proof\ui.mjs shot <proof-root>\screenshots\plain-01-get-started.png
node docs\device-proof\ui.mjs run docs\device-proof\plain_01_flow_progress.js > docs\device-proof\out-plain-01-flow-progress.json
node docs\device-proof\ui.mjs eval "window.__proof.captureNav = 'Get started'; return 'set';"
node docs\device-proof\ui.mjs run docs\device-proof\plain_02_capture_view.js > docs\device-proof\out-plain-02-get-started-progress.json
node docs\device-proof\ui.mjs shot <proof-root>\screenshots\plain-02-get-started-progress.png
node docs\device-proof\ui.mjs eval "window.__proof.captureNav = 'Write an email'; return 'set';"
node docs\device-proof\ui.mjs run docs\device-proof\plain_02_capture_view.js > docs\device-proof\out-plain-03-write-an-email.json
node docs\device-proof\ui.mjs shot <proof-root>\screenshots\plain-03-write-an-email.png
node docs\device-proof\ui.mjs eval "window.__proof.captureNav = 'Settings'; return 'set';"
node docs\device-proof\ui.mjs run docs\device-proof\plain_02_capture_view.js > docs\device-proof\out-plain-04-settings.json
node docs\device-proof\ui.mjs shot <proof-root>\screenshots\plain-04-settings.png
# expand the Settings "Show details" disclosure, then capture the open state
node docs\device-proof\ui.mjs shot <proof-root>\screenshots\plain-04-settings-details.png
node docs\device-proof\ui.mjs eval "window.__proof.captureNav = 'AI instructions'; return 'set';"
node docs\device-proof\ui.mjs shot <proof-root>\screenshots\plain-05-ai-instructions.png

# 7. Close the App, restore the prior App settings, and confirm no process remains.
```

## Per-phase results

Status legend: **PASS** = exercised in the real portable UI with captured
evidence; **UNVERIFIED** = not reachable without a live model/provider or real
account and recorded honestly as a manual follow-up.

| Phase | What was exercised | Result | Evidence under `docs/device-proof/` |
|---|---|---|---|
| 00 Setup | Fresh first-run wizard on Windows: `Your folder` → `Your names` → `Your addresses` → `Review and create your folder` → `Your folder is ready`; the `What gets created` folder tree starts collapsed and expands to plain folder groups (`Stays on this PC`, `Safe to share with the AI`, `Your writing and settings`); `Open your folder` lands on **Get started** (`GET STARTED` eyebrow, plain five-step lede, `YOUR FOLDER` path indicator); grouped sidebar renders `WRITE`, `YOUR WRITING`, `SET UP`, `ADVANCED` with all 15 plain items in order and no `Dashboard` placeholder; all five checklist steps start `Not done yet` with only `Add your sent mail` marked `Next step` and `Add mail`; optional `Make it better` cards show Email types, People you email, Saved answers | **PASS** | `out-plain-00-setup.json`; screenshot `plain-01-get-started.png` |
| 01 Flow + progress | Get started `Add your sent mail` → **Your mail** → `Add mail` shows all eight mail types in order with `Add …` buttons (Outlook classic, Outlook new for Windows, Gmail / Google Workspace, MBOX file, EML files, Thunderbird, IMAP read-only, Microsoft 365 / Outlook.com read-only); Outlook classic form accepts synthetic `synthetic_sent.pst` and previews `2 sending addresses · 1 Sent folder candidate · 3 messages match your addresses`; `Confirm and import` is disabled until confirmation and then imports 3 / skips 1 / drops 0 with the plain skip reason `From address did not match your configured addresses: 1` and `The original .pst file was not modified.`; **Try a few emails** shows `Run on a few emails` and produces `Test run summary` / `Ready for review` (3 tested, 1 kept, 0 flagged, 0 privacy hits, English 1, 2 emails left out, privacy check clean over 1 hidden file, 282 app checks passed) with `Technical details` collapsed; **Check what's hidden** shows plain lede, `Run checks` completes (282 checks passed, 0 failed), `Approve and process all mail` becomes enabled, approval records `Review step 1 passed and recorded at 2026-12-17T12:38:17Z`, and the full-run result shows `All mail processed` / `Privacy check clean` (1 kept, 1 for learning, 0 held-back, 10% held-back share) with `Technical details` collapsed; back on **Get started**, live progress refreshes: `Add your sent mail` is `Done`, `Check what's hidden` is `Done`, `Set up search` is `Next step`, and the remaining steps stay `Not done yet` | **PASS** | `out-plain-01-flow-progress.json`; screenshot `plain-02-get-started-progress.png` |
| 01 Writing screens | **Write an email** (`Write an email` h1, plain lede, `Email details`, `Relationship`, `What should the email say?`, `Suggested answers`, `Saved drafts` 0, `No saved Drafts yet`) and **Reply to an email** (`Reply to an email` h1, plain lede, incoming-email paste/drop, `Hide personal details and analyze`, saved reply drafts empty state) render plain wording with no retired `Stage N` / zone headline jargon and no `drafts/` or `feedback/pending.json` path copy | **PASS (screens/copy, no draft generated)** | `out-plain-01-flow-progress.json`; screenshot `plain-03-write-an-email.png` |
| 01 Settings + Advanced | **Settings** shows `AI service` h1 with plain lede, the free service card (`OpenCode Free — DeepSeek V4.1 Flash`, `Default`, `Free`, plain summary, `Test free model`), and `Choose your AI service`; technical facts (`Provider OpenCode`, model id, `OpenCode CLI`, `email-writer · deny-all tools`, price, context) are collapsed behind `Show details` and revealed after toggling (screenshot); **AI instructions** is reachable under `ADVANCED` (h1 `AI instructions`, template/variables/override UI retaining canonical technical wording); **Troubleshooting** is reachable under `ADVANCED` (h1 `Troubleshooting`, plain lede, bundled Python/smoke detail) | **PASS** | `out-plain-01-flow-progress.json`; screenshots `plain-04-settings.png`, `plain-04-settings-details.png`, `plain-05-ai-instructions.png` |
| 02–04 Captures | Leaving the App on each view confirmed the active nav item and heading: Get started (`Get started`), Write an email (`Write an email`), and Settings (`Settings` active, h1 `AI service`) | **PASS** | `out-plain-02-get-started-progress.json`, `out-plain-03-write-an-email.json`, `out-plain-04-settings.json` |

### Screenshot hashes (stored outside the repo at `<proof-root>\screenshots\`)

| File | Bytes | SHA-256 |
|---|---|---|
| `plain-01-get-started.png` | 157,530 | `65A813A45E5C6C27F5F43136B3D60A78935D30D579D8ED25233AFBB2F1B6AFDB` |
| `plain-02-get-started-progress.png` | 156,225 | `0B6475E13ACAE8154689D355CAB8CA4FA02E2661E6F6B79934BDE6C2F24B6683` |
| `plain-03-write-an-email.png` | 167,815 | `973DD8B5ADA76E25E4C40B33522FFE83D9939B6A11EF7BB357B427038F10E37E` |
| `plain-04-settings.png` | 164,496 | `EFA462FC5C91FE601B6903DB90C92FC0653F749688E0D71F517A1482BAA7447F` |
| `plain-04-settings-details.png` | 154,150 | `2D0983A6B1F69884B445F0788D2EC05D215E98CBC10F64E82EE0B4275FBAFE0B` |
| `plain-05-ai-instructions.png` | 154,988 | `6FB9E35C8440474DF975C9E4C11303D613B1B11C7AC542D941B8DA4EB92DC6A0` |

The synthetic fixtures contain no real mail or real secrets. The proof App was
run model-free and never clicked `Test free model`, `Generate 3 Options`,
`Hide personal details and analyze`, or any other model-backed action.

## Final gates

| Gate | Result |
|---|---|
| `scripts/check.ps1 -Quiet` on the integrated branch after proof/doc edits | **PASS** — pipeline tests, Rust `fmt`/`clippy`/tests, frontend Vitest suites and production build, ticket graph lint, vocabulary lint, and release contract check all green |
| `app\scripts\build-portable.ps1` at commit `9ea3e79` | **PASS** — portable folder built (171 MiB, embedded Python 3.13.17, no model weights included) and used for this real Windows proof |
| Device-proof cleanup | **PASS** — no `email-style-agent` processes left; prior user App settings restored (`workspacePath` back to the prior `device-proof-21` folder) |

## Unverified / manual follow-ups (not proven by this synthetic model-free pass)

1. **Full "You're ready" state on the real App**: the device proof reached a
   meaningful partial state (2 of 5 required steps done, `Set up search` is
   `Next step`). Completing search, Writing style, and the first saved Draft
   would require approving the search add-on and a live model call; the
   ready/collapsed "Setup complete" state is covered by `GetStarted.test.tsx`
   and the screen flow by component tests.
2. **Live model-backed Draft and Reply generation**: `Generate 3 Options`,
   Reply analysis/drafting, Writing style analysis, Email types, People you
   email inference, Saved answers extraction, and the live AI service test/switch
   in Settings were not exercised on the device; no live model or provider call
   was made. Their UI/error behavior is covered by Vitest tests with fakes and
   Rust contract tests with `FakeComposer`; a manual pass with a signed-in
   OpenCode free model or NVIDIA NIM key remains for the user.
3. **Search add-on download/approval, retrieval test, and model-backed
   analysis flows in the real App**: these need the optional embedding model
   download / live model and are covered by automated tests only.
4. **User visual review** of the simplified App, and the optional plain-language
   rewrite of the portable guide (out of scope per Q50), remain manual
   follow-ups.
5. Real mail imports/accounts remain covered only by the prior synthetic
   mail-source device proof and existing manual follow-ups; this pass used
   `synthetic_sent.pst` and the synthetic fixture tree only.
