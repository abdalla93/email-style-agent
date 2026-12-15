# 05: Final integration — verify the published release on main

**What to build:** The single real end-to-end release verification once all changes are on `main`: confirm the first workflow run is green and the rolling `latest` release serves the fixed zip from the README stable URL, hashes and build metadata agree, the archive extracts to the single portable folder, and the App launches and passes Diagnostics on Windows. Fix and republish if the real run exposes a problem while keeping the last good release intact.

**Blocked by:** 01 — Licensing, notices, and release-ready portable zip, 02 — Product README, development guide, and screenshots, 03 — Green-gated rolling release workflow, 04 — Offline release and docs contract check

**Decision refs:** Q3, Q4, Q5, Q20 · ADR 0002, ADR 0003, ADR 0004

**Status:** done

- [x] After merge to `main`, the release workflow run triggered by the merge is green, and the `latest` release exists as a non-prerelease with the fixed asset `email-style-agent-portable-win-x64.zip`, the required title, the refreshed body (source commit, build UTC time, executable and zip SHA-256, test status), and the `latest` tag at the built commit.
- [x] Downloading from the README's stable URL returns the zip; its SHA-256 matches the release body; the extracted zip has the single `email-style-agent-portable` folder with the expected license/notices/guide/BUILD-INFO/pipeline contents; the executable SHA-256 in `BUILD-INFO.txt` matches the actual exe.
- [x] On Windows, launching via `Start Email Style Agent.cmd` opens the App and Diagnostics passes using the extracted folder's embedded Python, with no Workspace/mail/settings/keys/model weights present in the fresh extraction.
- [x] The root README renders as a product page with a working download link and the three screenshot images, and the verification results/follow-ups are recorded in this ticket's comments.

## Comments

Closed 2026-12-15. Integration branch `feat/portable-release-ci` merged fast-forward to `main` and pushed at `d3f5cd6`. Workflow run [49599120438](https://github.com/abdalla93/email-style-agent/actions/runs/49599120438) succeeded in 28m17s after the first run `49594319790` hit Stage 2 contract-test timeouts on the 4-vCPU runner (fixed with `RUST_TEST_THREADS=1`, leaving the previous release state untouched because publish is last). Rolling release [latest](https://github.com/abdalla93/email-style-agent/releases/tag/latest) is non-prerelease with exact title, `latest` tag at `d3f5cd6820daaf0d4429c4038548983cb639fe30`, asset `email-style-agent-portable-win-x64.zip` (64,980,544 bytes, zip SHA-256 `df5fe70ac097a3474632cc3fff57964df11e92a37a48d3a9e0e52e7d305437c6`), and body fields matching BUILD-INFO.txt (build UTC 2026-12-15T17:38:27Z, exe SHA-256 `a35a4df013e6504f5d2bd42b5dcf9ca3b4e15aef5e2b4470072e8ff418f68945`).

Downloaded via the README stable URL (`HTTP 200`) into `H:\work\email-target\release-verify-05`; extraction produced the single `email-style-agent-portable` folder containing LICENSE, THIRD_PARTY_NOTICES.md, LICENSES/, README.md, BUILD-INFO.txt, Start Email Style Agent.cmd, exe, and pipeline, with no Workspace/mail/settings/keys/model weights. Launched via `Start Email Style Agent.cmd` with WebView2 CDP; Diagnostics passed through the extracted embedded Python (`\\?\H:\work\email-target\release-verify-05\extract\email-style-agent-portable\pipeline\vendor\python\python.exe`): tests 197 passed / 0 failed / 0 skipped, smoke Python 3.13.17, SQLite 3.50.4, FTS5 OK, Workspace OK, nonce OK (`out-diagnostics-release05.json`); App closed cleanly. GitHub `main` README raw contains the stable download link and all three `docs/images/*.png` screenshots returned HTTP 200. Remaining manual checks from the v1 proof are unchanged (real Outlook PST export, live NIM key); LGPL/free-tier disclaimers remain as recorded in the spec.
