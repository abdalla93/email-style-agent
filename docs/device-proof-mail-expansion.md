# Device proof — Mail Source expansion (ticket 11)

Date: **2026-12-16** (UTC). Ticket:
[11-integration-device-proof.md](../.scratch/mail-source-expansion/issues/11-integration-device-proof.md).
This is the real Windows Tauri App model-free device pass for the Mail Source
expansion (tickets 01–10): eight Source Types, generalized Source workflow,
native file/folder picker with editable path fallback, Import again atomic
replacement, per-Source Windows Credential Manager secrets, Private Zone
profiles, and Forget credentials. The build used synthetic fixtures only; no
model call, live mail account, real mailbox export, or real credential was used.

Proof artifacts (fixture tree, synthetic Thunderbird profile APPDATA, Workspace,
screenshots, build output) live outside the repository under **`<proof-root>`**
(local example: `device-proof-11` next to the portable build). Committed proof
scripts, fixture maker, helpers, and JSON evidence live under
[`docs/device-proof/`](device-proof/). Screenshots are stored outside the repo
at `<proof-root>\screenshots\` (`mail-01-catalog.png`,
`mail-19-after-forget.png`). Evidence JSON contains no local machine paths,
real mail, tokens, or secrets.

## Build and toolchain

| Item | Value |
|---|---|
| Branch | `ticket/11-integration-device-proof` (from `feat/mail-source-expansion` tip `0747393`) |
| Proof binary build commit | `926555a798d859d64f9da376cc1d5662d32e7956` (includes the proof-discovered `MaskedSecretInput` fix below; ticket 11 docs/proof scripts are added in the following commit) |
| Portable build UTC | `2026-12-16T17:58:50Z` |
| Executable | `email-style-agent.exe`, SHA-256 `53352e6615494c782686c10436718d5945b2c3187161952bd0452561ec97e557` |
| Portable folder | 171 MiB / 179,270,155 bytes (embedded CPython 3.13.17; model weights not included) |
| Machine / OS | Windows 11 x64 (build machine), interactive desktop session |
| UI driver | [`docs/device-proof/ui.mjs`](device-proof/ui.mjs) over WebView2 CDP port 9223 |
| Synthetic fixture builder | [`docs/device-proof/make_mail_proof_fixtures.py`](device-proof/make_mail_proof_fixtures.py) |

### App fix found during the proof

The real WebView2 proof showed React 19 mirroring a controlled IMAP app-password
input's value into the serialized `value` DOM attribute (so the secret appeared
in `document.documentElement.outerHTML` even though the field was masked).
Fixed minimally in `926555a`: IMAP password fields now render through
[`MaskedSecretInput`](../app/src/MaskedSecretInput.tsx), an uncontrolled
password input whose value lives only in the live input property, with tests in
[`MaskedSecretInput.test.tsx`](../app/src/MaskedSecretInput.test.tsx) and an
`innerHTML` assertion in [`ImapSource.test.tsx`](../app/src/ImapSource.test.tsx).
The proof was restarted from a fresh Workspace on the rebuilt portable app;
`out-mail-02-picker-forms.json` and `out-mail-17-network-ui.json` record
`secretInHtml: false` / `secretInDom: false`.

## Exact commands (proof pattern)

Machine-specific paths are shown as placeholders; no local paths are stored in
committed scripts or evidence.

```powershell
# 1. Initial gates on merged feature tree (commit 0747393)
$env:CARGO_TARGET_DIR = "<isolated-cargo-dir>"
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\check.ps1 -Quiet -LogPath <check-log>
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\verify-portable.ps1 -WorkDir <portable-verify-dir>

# 2. Build the portable proof app from the branch (after commit 926555a)
powershell -NoProfile -ExecutionPolicy Bypass -File app\scripts\build-portable.ps1 -Destination <portable-dir>

# 3. Synthetic fixtures + proof-only APPDATA for Thunderbird discovery
python docs\device-proof\make_mail_proof_fixtures.py --out <proof-root>

# 4. Launch the portable app (fresh app settings, proof-only APPDATA)
$env:APPDATA = "<proof-root>\appdata"
$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--remote-debugging-port=9223"
Start-Process "<portable-dir>\email-style-agent.exe"

# 5. Give the proof scripts the proof roots at runtime (paths stay out of repo)
node docs\device-proof\ui.mjs eval "window.__proof = { root: '<proof-root>', workspace: '<proof-root>\\Workspace', fixtures: '<proof-root>\\fixtures', appdata: '<proof-root>\\appdata' }; return 'proof-set';"

# 6. Run each phase and save sanitized evidence JSON
node docs\device-proof\ui.mjs run docs\device-proof\mail_00_setup.js > docs\device-proof\out-mail-00-setup.json
node docs\device-proof\ui.mjs run docs\device-proof\mail_01_catalog.js > docs\device-proof\out-mail-01-catalog.json
node docs\device-proof\ui.mjs run docs\device-proof\mail_02_picker_forms.js > docs\device-proof\out-mail-02-picker-forms.json
node docs\device-proof\ui.mjs run docs\device-proof\mail_03a_picker_prepare.js > docs\device-proof\out-mail-03a-picker-prepare.json
powershell -NoProfile -ExecutionPolicy Bypass -File docs\device-proof\mail_native_picker.ps1 -DialogTitle "Choose exported PST file" -FilePath "<proof-root>\fixtures\synthetic_sent.pst" > docs\device-proof\out-mail-03-native-dialog.json
node docs\device-proof\ui.mjs run docs\device-proof\mail_03b_picker_result.js > docs\device-proof\out-mail-03b-picker-result.json
node docs\device-proof\ui.mjs run docs\device-proof\mail_10_pst.js > docs\device-proof\out-mail-10-pst.json
node docs\device-proof\ui.mjs run docs\device-proof\mail_11_gmail.js > docs\device-proof\out-mail-11-gmail.json
node docs\device-proof\ui.mjs run docs\device-proof\mail_12_mbox.js > docs\device-proof\out-mail-12-mbox.json
node docs\device-proof\ui.mjs run docs\device-proof\mail_13_eml.js > docs\device-proof\out-mail-13-eml.json
node docs\device-proof\ui.mjs run docs\device-proof\mail_14_thunderbird.js > docs\device-proof\out-mail-14-thunderbird.json

# 7. Pre-reimport artifact snapshot/report, then Import again success/failure
node docs\device-proof\mail_verify_artifacts.mjs <proof-root> --forbidden-secret-env MAIL_PROOF_FORBIDDEN_SECRETS > docs\device-proof\out-mail-20-pre-reimport-artifacts.json
node docs\device-proof\ui.mjs run docs\device-proof\mail_15_reimport.js > docs\device-proof\out-mail-15-reimport.json
node docs\device-proof\mail_verify_artifacts.mjs <proof-root> --save-snapshot <proof-root>\pre-failure-snapshot.json
node docs\device-proof\ui.mjs run docs\device-proof\mail_16_reimport_failure.js > docs\device-proof\out-mail-16-reimport-failure.json
node docs\device-proof\mail_verify_artifacts.mjs <proof-root> --compare-snapshot <proof-root>\pre-failure-snapshot.json > docs\device-proof\out-mail-16b-reimport-preservation.json

# 8. Network UI states without live accounts; safe error states
node docs\device-proof\ui.mjs run docs\device-proof\mail_17_network_ui.js > docs\device-proof\out-mail-17-network-ui.json
node docs\device-proof\ui.mjs run docs\device-proof\mail_18_errors.js > docs\device-proof\out-mail-18-errors.json

# 9. Pre-seeded synthetic Network Source + Credential Manager helper, then Forget credentials
python docs\device-proof\mail_seed_network_source.py --workspace <proof-root>\Workspace --meta <proof-root>\network-seed-meta.json
powershell -NoProfile -ExecutionPolicy Bypass -File docs\device-proof\mail_credential_helper.ps1 -Action write -Target email-style-agent/source/src_imap_0001 -Secret <synthetic-proof-secret>
powershell -NoProfile -ExecutionPolicy Bypass -File docs\device-proof\mail_credential_helper.ps1 -Action check -Target email-style-agent/source/src_imap_0001
node docs\device-proof\ui.mjs run docs\device-proof\mail_19_credentials.js > docs\device-proof\out-mail-19-credentials.json
powershell -NoProfile -ExecutionPolicy Bypass -File docs\device-proof\mail_credential_helper.ps1 -Action check -Target email-style-agent/source/src_imap_0001
powershell -NoProfile -ExecutionPolicy Bypass -File docs\device-proof\mail_credential_helper.ps1 -Action delete -Target email-style-agent/source/src_imap_0001

# 10. Final artifact/untouched/secret scan, close app, restore prior app settings, final gates
node docs\device-proof\mail_verify_artifacts.mjs <proof-root> --forbidden-secret-env MAIL_PROOF_FORBIDDEN_SECRETS > docs\device-proof\out-mail-21-artifacts.json
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\check.ps1 -Quiet -LogPath <final-check-log>
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\verify-portable.ps1 -WorkDir <final-portable-verify-dir>
```

## Per-phase results

Status legend: **PASS** = exercised in the real portable UI with captured
evidence; **UNVERIFIED** = not reachable without a live account or real export
and recorded honestly as a manual follow-up.

| Phase | What was exercised | Result | Evidence under `docs/device-proof/` |
|---|---|---|---|
| 00 Setup | Fresh first-run setup wizard through the UI with `mira@example.com` and `mira.ar@example.org` creating `<proof-root>\Workspace` | **PASS** | `out-mail-00-setup.json` |
| 01 Catalog | Mail sources → Add source shows all eight Source Types in exact order, all enabled, no "Coming later" states | **PASS** | `out-mail-01-catalog.json`; screenshot `mail-01-catalog.png` |
| 02 Picker controls + fallback + IMAP/Graph UI | Every file/folder form has its picker button(s) and editable/pasteable path control that accepts input; IMAP presets (Gmail, iCloud, Yahoo, Zoho, Fastmail, custom) render server/port/TLS, custom fields become editable, password input is masked and absent from DOM HTML; Graph client-ID validation error shows inline and locally | **PASS** | `out-mail-02-picker-forms.json` |
| 03 Native Windows picker | In the real Outlook classic form, clicking **Choose file** opened the real Windows `Choose exported PST file` dialog; the Win32 proof helper entered `<fixtures>\synthetic_sent.pst` and clicked **Open**; the path field filled, and **Inspect PST** previewed the PST (4 messages in Sent Items / 3 from addresses), then discarded without import | **PASS** | `out-mail-03a-picker-prepare.json`, `out-mail-03-native-dialog.json`, `out-mail-03b-picker-result.json` |
| 10 Outlook PST | Classic PST flow from committed `synthetic_sent.pst` with missing-file error recovery (`pst_not_found`), preview counts (Sent Items 4/3, Inbox 1/0, Archive 1/1), confirmation gate disabled until checked, import 3/1/0 (`from_mismatch:1`), source `src_outlook_0001`; Outlook (new for Windows) flow shows its own instructions (Settings → Files → Export → Get started; calendar/contacts note), preview counts, gate, import 3/1/0, source `src_outlook_new_0001`; both report original `.pst` untouched | **PASS (synthetic PSTs) / UNVERIFIED (real exports)** | `out-mail-10-pst.json` |
| 11 Gmail / Google Workspace | Synthetic split `.zip` Takeout archive import (8 total / 5 Sent label / 6 from / 2 candidate files / 2 candidates; 2 imported, 6 skipped with duplicate/from/label reasons; `src_gmail_0001`); split multi-file input (`Sent.mbox` + `AllMail.mbox`; same counts; 2 imported, 6 skipped; `src_gmail_0002`); confirmation gating and original note | **PASS** | `out-mail-11-gmail.json` |
| 12 MBOX file | Multi-file input `Sent.mbox` + `Sent-2.mbox` + `Inbox.mbox`: preview lists 2 Sent-named candidates (Sent 5/3/3, Sent-2 1/1/1) and Inbox as non-candidate; confirmation gate; import 3 imported / 1 skipped / 2 dropped (`from_mismatch:1`, `no_body:1`, `message_unreadable:1`); `src_mbox_0001` | **PASS** | `out-mail-12-mbox.json` |
| 13 EML files | Committed `eml_source` folder and synthetic `eml_source.zip`: 7 `.eml` files / 4 From matches preview, confirmation gate, import 3 imported / 2 skipped / 2 dropped (`from_mismatch:2`, `no_body:1`, `message_unreadable:1`), `src_eml_0001` and `src_eml_0002` | **PASS** | `out-mail-13-eml.json` |
| 14 Thunderbird | Proof-only APPDATA synthetic profile discovered in the App (`Proof Synthetic Profile`, Default profile, path sanitized), **Use this profile** filled the editable path field, preview 5 total / 3 From matches / 2 Sent mbox candidates / 3 candidates, confirmation gate, import 2 imported / 2 skipped / 1 dropped (`from_mismatch:2`, `no_body:1`), `src_thunderbird_0001`; decoy password stores were not opened or imported | **PASS (synthetic profile) / UNVERIFIED (real Thunderbird profile)** | `out-mail-14-thunderbird.json` |
| 15 Import again (success) | Gmail `src_gmail_0001` refreshed with synthetic `gmail_refresh.tgz`: 1/1/0, same source id, 8 sources before/after, no duplicate, preview gate; MBOX `src_mbox_0001` refreshed with synthetic `mbox_refresh` folder: 1/1/0, same source id, 8 sources before/after; artifact report shows updated counts/timestamps and manifests | **PASS** | `out-mail-15-reimport.json`, `out-mail-20-pre-reimport-artifacts.json`, `out-mail-21-artifacts.json` |
| 16 Import again (failure) | MBOX `src_mbox_0001` Import again with missing path shows safe `export_not_found` error and no preview; after closing flow source count/record unchanged; before/after snapshot of `sources.json` and all `.eml`/manifest bytes is identical (`preserved: true`, `diffs: []`) | **PASS** | `out-mail-16-reimport-failure.json`, `out-mail-16b-reimport-preservation.json` |
| 17 IMAP/Graph UI states | IMAP presets/custom form, TLS-always-on note, masked password input, local connection to `127.0.0.1:9` yields safe `network_failed` with no live mail server and no secret/path in DOM or error; Graph instructions, invalid-format client-ID inline error + local submission error, synthetic valid-format fake GUID sent to the real Microsoft device-code endpoint returned `invalid_client` mapped to safe **App client ID was rejected** error; no tokens in DOM | **PASS (UI/error paths) / UNVERIFIED (live sign-in, device-code panel, fetch)** | `out-mail-17-network-ui.json` |
| 18 Safe error states | Gmail empty export (`empty_export`), wrong-format export (`invalid_export`), invalid archive (`invalid_archive`), zero Sent candidates (`no_sent_candidates`); EML empty folder (`empty_eml`) and invalid archive (`invalid_eml_archive`); MBOX wrong format (`invalid_export`); each shows title/message/hint, no preview card, no local path or raw mail in alert | **PASS** | `out-mail-18-errors.json` |
| 19 Credentials + Forget credentials | Proof helper seeded a clearly labelled synthetic IMAP Source record (`src_imap_0001`, label `SYNTHETIC PROOF IMAP (no live account)`), Private Zone profile, `.eml`/manifest, and a synthetic Credential Manager secret under `email-style-agent/source/src_imap_0001`. Real App showed **Credentials saved** and **Forget credentials**; clicking Forget changed to **Credentials not saved**, hid the button, raised no error, kept the Source record/profile/`.eml` unchanged (hashes verified), and the helper confirmed the Credential Manager entry was absent; cleanup `delete` confirmed absent. Local Sources show no credentials field | **PASS** | `out-mail-19-credentials.json`, `out-mail-21-artifacts.json`; screenshot `mail-19-after-forget.png` |
| 20/21 Artifacts | 8 imported local Sources pre-reimport, 9 Sources with the seeded synthetic Network Source final; schema v1, unique ids, type prefixes (`src_outlook_*`, `src_outlook_new_*`, `src_gmail_*`, `src_mbox_*`, `src_eml_*`, `src_thunderbird_*`, `src_imap_*`), all manifests valid and source-id-consistent; all 38 fixture/profile originals unchanged; forbidden synthetic secrets absent from Workspace (43 files scanned); profile decoys absent | **PASS** | `out-mail-20-pre-reimport-artifacts.json`, `out-mail-21-artifacts.json` |

### Native dialog note

The real native Windows file dialog was exercised for the Outlook classic PST
**Choose file** picker (phase 03) through Win32 dialog automation; selection
filled the editable path field and drove a real preview. The other Source forms'
picker buttons were verified present in the real UI and share the same picker
wrapper, while their flows were driven through the editable/pasted path
fallback; individually opening/automating a native dialog for each remaining
Source form was not repeated and is a minor automated/manual follow-up.

### Device-code panel note

With a syntactically valid but fake Entra client GUID, Microsoft's real
device-code endpoint returned `invalid_client` before a device code was issued,
so the device-code panel (start/copy/open/cancel) was **not reachable** in the
real App without a valid app registration; no success or panel state was
fabricated. Panel rendering, polling, cancel, expiry/decline/admin-consent error
states, and secret non-leakage are covered by frontend Vitest tests and Rust
contract tests with the fake Graph transport.

## Final gates

| Gate | Result |
|---|---|
| `scripts/check.ps1 -Quiet` (isolated `CARGO_TARGET_DIR`) on merged tree | **PASS** (pipeline tests, Rust fmt/clippy/tests, frontend tests/build, ticket graph lint, vocabulary lint, release contract check) |
| `scripts/verify-portable.ps1` on merged tree | **PASS** — zip layout/legal/exclusions/BUILD-INFO/hashes verified, extracted embedded Python pipeline tests passed (282 passed, 0 failed, 0 skipped), unsafe destinations refused; no new wheels/notices, no Workspace/mail/credentials/model weights |
| `scripts/check.ps1 -Quiet` after proof/app fix and proof/doc edits | **PASS** (re-run with isolated `CARGO_TARGET_DIR`; final commit also passes the pre-commit gate) |
| `scripts/verify-portable.ps1` after proof/doc edits | **PASS** (re-run; same packaging contract, embedded pipeline tests 282 passed) |

## Manual follow-ups (not proven by this synthetic model-free pass)

1. **Real classic Outlook `.pst` export**: export real Sent Items from classic
   Outlook desktop and run Add source → Outlook (classic desktop) → preview →
   confirm → import.
2. **Real new Outlook (for Windows) `.pst` export**: export mail-only `.pst`
   from Settings → Files → Export → Get started and import under Outlook (new
   for Windows). Real new-Outlook export format/content is not proven here.
3. **Live IMAP (read-only)**: real app-password sign-in/preview/import against
   Gmail, iCloud, Yahoo, Zoho, Fastmail, or a custom IMAP server; real Sent
   folder special-use discovery and large-mailbox behavior.
4. **Live Microsoft Graph (read-only)**: real Entra app client ID device-code
   sign-in (panel polling/copy/open/cancel), consent, Sent Items preview/import,
   pagination/throttling, and **Entra admin consent** behavior for work/school
   tenants; personal Outlook.com account.
5. **Gmail OAuth**: out of scope/deferred (Gmail covered by Takeout and the
   IMAP app-password preset).
6. **Outlook for Mac `.olm`**: out of scope/deferred; not supported.
7. **`/refresh` reconciliation**: deferred v1.1; Import again is the supported
   update workflow.
8. **Real Thunderbird profile**: discovery against a real default profile and
   non-default profile browsing; synthetic profile proof only (no real profile
   was opened or modified).
9. **Native picker for each remaining file/folder Source form**: the classic PST
   native dialog was automated; other forms' native dialogs can be checked
   manually or with an automated wrapper.
