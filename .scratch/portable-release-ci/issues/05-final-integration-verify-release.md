# 05: Final integration — verify the published release on main

**What to build:** The single real end-to-end release verification once all changes are on `main`: confirm the first workflow run is green and the rolling `latest` release serves the fixed zip from the README stable URL, hashes and build metadata agree, the archive extracts to the single portable folder, and the App launches and passes Diagnostics on Windows. Fix and republish if the real run exposes a problem while keeping the last good release intact.

**Blocked by:** 01 — Licensing, notices, and release-ready portable zip, 02 — Product README, development guide, and screenshots, 03 — Green-gated rolling release workflow, 04 — Offline release and docs contract check

**Decision refs:** Q3, Q4, Q5, Q20 · ADR 0002, ADR 0003, ADR 0004

**Status:** ready-for-agent

- [ ] After merge to `main`, the release workflow run triggered by the merge is green, and the `latest` release exists as a non-prerelease with the fixed asset `email-style-agent-portable-win-x64.zip`, the required title, the refreshed body (source commit, build UTC time, executable and zip SHA-256, test status), and the `latest` tag at the built commit.
- [ ] Downloading from the README's stable URL returns the zip; its SHA-256 matches the release body; the extracted zip has the single `email-style-agent-portable` folder with the expected license/notices/guide/BUILD-INFO/pipeline contents; the executable SHA-256 in `BUILD-INFO.txt` matches the actual exe.
- [ ] On Windows, launching via `Start Email Style Agent.cmd` opens the App and Diagnostics passes using the extracted folder's embedded Python, with no Workspace/mail/settings/keys/model weights present in the fresh extraction.
- [ ] The root README renders as a product page with a working download link and the three screenshot images, and the verification results/follow-ups are recorded in this ticket's comments.
