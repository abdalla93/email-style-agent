# Portable download, CI release refresh, and product README

**Status:** done (2026-12-15)

**Final proof:** Implemented on `feat/portable-release-ci` and merged to `main` at `d3f5cd6`; workflow run [49599120438](https://github.com/abdalla93/email-style-agent/actions/runs/49599120438) green in 28m17s; rolling release [latest](https://github.com/abdalla93/email-style-agent/releases/tag/latest) non-prerelease with asset `email-style-agent-portable-win-x64.zip` (zip SHA-256 `df5fe70ac097a3474632cc3fff57964df11e92a37a48d3a9e0e52e7d305437c6`); stable URL downloaded HTTP 200, extracted layout/BUILD-INFO/hashes verified, and Diagnostics passed on Windows via the extracted embedded Python (197 passed / 0 failed; smoke Python 3.13.17, SQLite 3.50.4, FTS5/Workspace/nonce OK). Evidence: `H:\work\email-target\release-verify-05\` (`release-latest.json`, `out-diagnostics-release05.json`). Tickets 01–05 done.

**Date:** 2026-12-15

**Decision source:** grilling decision sheet Q1–Q9 (2026-12-15) in this conversation; design-review refs Q3, Q4 (reopened), Q5, Q8, Q19, Q20, Q22' and ADRs 0002, 0003, 0004.

---

## Problem Statement

Today the App is public source code on GitHub, but nobody can actually get a working copy from the repository. There is no release, no zip, and no download link. Sharing it means copying a 170 MiB portable folder from one specific machine (`H:\work\email-portable\v1`), and the exe cannot be shared alone because it needs the bundled `pipeline\` folder (embedded Python, wheels, scripts, tests) next to it. Every update is another manual rebuild and hand-delivered folder copy.

The repository's root README is a developer and status document full of local `H:\` paths, ticket numbers, and build commands. A visitor who just wants to use the App cannot tell what it does, what they need, how to get it, or what the privacy and licensing terms are. The project code has no license, and the portable folder redistributes LGPL-3.0-or-later `libpff-python` with no notices or license text, which the v1 proof already flagged as an open issue for sharing.

## Solution

Publish the portable folder as a single downloadable zip on a rolling GitHub Release, rebuilt and replaced automatically whenever a push to `main` passes the full check suite. The product README links a stable download URL so visitors can always get the latest green build from the repository page without building anything.

The zip stays the whole self-contained portable folder (exe + `pipeline\` + launcher + user guide + build info), plus the license and third-party notices required for redistribution. No binary is committed to git. The root README becomes a readable product page with a download button, real screenshots of the App, requirements, quick start, privacy model, honest limitations, and links to deeper docs. Developer build/check/architecture content moves into a dedicated development guide.

## User Stories

1. As a visitor to the public repository, I want to understand in the first screen what Email Style Agent is and does, so that I can decide whether it fits my need.
2. As a visitor, I want a prominent "Download for Windows" link in the README, so that I can get the App without building from source.
3. As a visitor, I want that download link to always resolve to the newest successful build from `main`, so that I know I am getting current code.
4. As a visitor, I want the download to be one zip of the whole portable folder, so that I do not break the App by copying only the exe.
5. As a visitor, I want to see real screenshots of the App before downloading, so that I know what the interface looks like.
6. As a visitor, I want the README to say the screenshots use synthetic demo data, so that I never mistake them for real mail.
7. As a visitor, I want clear requirements listed (Windows 10/11 x64, WebView2 Runtime, OpenCode CLI signed in for the free model or an NVIDIA NIM key, classic Outlook only for PST export), so that I can check prerequisites before downloading.
8. As a visitor, I want a short quick-start path from unzip to first-run wizard and Workspace choice, so that I can get to first use without reading a manual.
9. As a visitor, I want the privacy model explained in plain language (Private Zone vs Safe Zone, local Redaction with zero-hit Redaction Audit, human Checkpoints, writer-only model), so that I can decide whether to use my own mail.
10. As a visitor, I want honest limitations stated up front (unsigned exe and SmartScreen warning, Outlook classic PST Source only, free tier limited-time and rate-limited, no installer, no auto-updater), so that I am not surprised after downloading.
11. As a visitor, I want to know the project is built on OpenCode (MIT) and is not affiliated with the OpenCode team, so that I do not mistake it for an official OpenCode product.
12. As a visitor, I want links to the deeper docs (device proof, development guide, PLAN, GLOSSARY, ADRs, pipeline and App READMEs), so that I can verify claims or contribute.

13. As a Windows user, I want to download one zip from a stable URL, so that I do not have to hunt through release history.
14. As a Windows user, I want the zip to extract into a single top-level folder, so that its files do not scatter into my Downloads folder.
15. As a Windows user, I want a launcher (`Start Email Style Agent.cmd`) and the exe side by side, so that I can start the App with a double-click.
16. As a Windows user, I want the zip to be self-contained (embedded Python 3.13.17, wheels, pipeline scripts, tests, model manifest), so that I do not need system Python or pip.
17. As a Windows user, I want the zip to contain no mail data, no Workspace, no App settings, no API keys, and no model weights, so that downloading or passing the folder around is safe and private.
18. As a Windows user, I want `BUILD-INFO.txt` with build UTC time, source commit, exe SHA-256, total size, embedded Python version, and model-weights note, so that I can verify what I downloaded.
19. As a Windows user, I want the release description to state the source commit, build UTC time, exe SHA-256, zip SHA-256, and test status, so that I can check provenance without unzipping.
20. As a Windows user, I want an explanation of the unsigned-exe SmartScreen prompt, so that I understand why it appears and how to proceed.
21. As a Windows user, I want the user guide inside the zip to stay accurate for this release (start, Workspace, providers, mail import, Draft/Reply/Restore, backups, limitations), so that the portable folder remains self-documenting.
22. As a Windows user, I want the user guide to say updates are manual re-downloads that preserve my Workspace and settings, so that I know how to update and what not to delete.

23. As an existing user, I want to re-download from the same README link and replace the portable folder while keeping my Workspace and app settings, so that updating does not lose my learned style, mail data, or configuration.
24. As an existing user, I want updates to be published only after the full check suite is green, so that I am never handed a broken build from a red `main`.
25. As an existing user, I want a failed publish run to leave the previous good release asset in place, so that the download keeps working while `main` is fixed.

26. As a privacy-conscious user, I want the README to state exactly what stays local and what reaches the model, so that I can trust the two-zone promise before importing mail.
27. As a user, I want the project code clearly licensed under MIT with `Copyright (c) 2026 Abdallah Hesham`, so that I know how I may use and modify it.
28. As a user, I want third-party notices and the LGPL-3.0 text plus a `libpff-python` source link inside the zip and repository, so that I can review the redistributed dependencies.
29. As a user, I want a no-warranty statement, the limited-time free-tier caveat, and the unaffiliated notice in the README, so that I understand the real support and terms situation.

30. As a maintainer, I want every push to `main` to trigger the release workflow, so that the downloadable zip always matches the current `main`.
31. As a maintainer, I want the workflow to run the full repository verification gate (pipeline tests, Rust fmt/clippy/tests, frontend tests/build, ticket and vocabulary lints) before building and publishing, so that red builds never publish.
32. As a maintainer, I want the workflow to publish only on a completely green run, so that a failure at any step leaves the previous release untouched.
33. As a maintainer, I want a manual `workflow_dispatch` trigger, so that I can republish without pushing a new commit.
34. As a maintainer, I want docs-only pushes to `main` to also rebuild and publish, so that the release commit and `BUILD-INFO.txt` always reflect `main` HEAD.
35. As a maintainer, I want the workflow to run on a GitHub-hosted Windows runner with pinned Python 3.13, Node 22, stable Rust/MSVC, vendored Python and wheels, `npm ci`, and a Cargo target directory outside the local `H:` config path, so that it builds cleanly from a fresh checkout.
36. As a maintainer, I want one rolling, non-prerelease release with fixed tag `latest` and fixed asset name `email-style-agent-portable-win-x64.zip` replaced in place, so that the README stable URL never changes.
37. As a maintainer, I want the `latest` tag, release body, and asset refreshed together so that tag, commit, `BUILD-INFO.txt`, and release body agree.
38. As a maintainer, I want the release body refreshed on each publish with source commit, build UTC, exe SHA-256, zip SHA-256, and test status.
39. As a maintainer, I want minimal workflow permissions (`contents: write`) and no secrets beyond the workflow token, so that the attack surface stays small.
40. As a maintainer, I want the workflow to run only for pushes to `main` and manual dispatch, so that pull requests and forks cannot publish or overwrite the release.
41. As a maintainer, I want concurrent release runs to be serialized, so that two pushes close together cannot interleave and leave a stale asset.
42. As a maintainer, I want packaging logic in the portable build script used both locally and by CI, so that local folder builds and published zips have identical layout and legal files.
43. As a maintainer, I want the local portable build to keep refusing unsafe destinations and never commit binaries, build outputs, vendored Python, or model weights, so that the git repository stays small and cloneable.

44. As a contributor, I want developer build, test, worktree, and architecture content moved into a dedicated development guide, so that the root README stays end-user focused.
45. As a contributor, I want existing internal docs pointers updated to the development guide, so that nothing points at moved content.
46. As a contributor, I want a fast offline repository contract check added to the verification gate, so that a broken download link, missing screenshot, mismatched asset name, missing license/notice, or forbidden local path fails before merge.
47. As a contributor, I want the portable packaging contract checked (zip layout, single top-level folder, required files, `BUILD-INFO.txt` fields and hashes, embedded Python smoke test, no private/runtime data), so that packaging regressions are caught before publishing.
48. As a contributor, I want the verification gate to remain the single source of truth for local and CI checks, so that I do not have to run a separate CI-only definition.

## Implementation Decisions

### Distribution and release channel

- The App continues to ship as a portable Windows folder, not an installer and not a signed build; signing and installers remain v1.1 work.
- No executable, zip, vendored Python, model weights, or other binary artifact is committed to the git tree. The repository stays source-only and `.gitignore` continues to exclude build outputs and vendored/runtime paths.
- The downloadable artifact is a zip of the complete portable folder named `email-style-agent-portable-win-x64.zip`.
- The zip contains exactly one top-level folder (named `email-style-agent-portable`) holding the portable folder contents, so extracting it creates a clean folder instead of scattering files.
- The portable folder and zip contain the executable, `pipeline\` (scripts, tests, model manifest, vendored CPython 3.13.17 and wheels, without `__pycache__`), `Start Email Style Agent.cmd`, the portable user guide as `README.md`, `BUILD-INFO.txt`, `LICENSE`, `THIRD_PARTY_NOTICES.md`, and the LGPL-3.0 license text under a `LICENSES` folder. They contain no Workspace, mail, app settings, credentials, or model weights.
- Publishing uses one rolling GitHub Release: fixed tag `latest`, title "Email Style Agent — Windows portable (latest)", normal non-prerelease release so GitHub's `/releases/latest` resolves to it. The asset is replaced in place under the same name on each successful publish, and the `latest` tag moves to the published commit.
- README links the stable download URL `https://github.com/abdalla93/email-style-agent/releases/latest/download/email-style-agent-portable-win-x64.zip`.
- Each publish refreshes the release body with source commit, build UTC time, executable SHA-256, zip SHA-256, and test status.

### CI release workflow

- A GitHub Actions workflow runs on `windows-latest` for every push to `main` and for `workflow_dispatch`. It does not run for pull requests and does not publish from forks.
- Workflow permissions are minimal (`contents: write` needed to create/refresh the release and tag), uses only the built-in workflow token, and serializes runs with a concurrency group so publishes cannot overlap.
- The workflow sets up Python 3.13, Node 22, and stable Rust/MSVC, vendors the embedded Python bundle and pinned wheels, installs npm dependencies from the lockfile, and overrides the Cargo target directory away from the local `H:` path.
- The workflow runs the existing verification gate without bootstrap (the setup steps perform the bootstrap explicitly) before building anything publishable. Only a fully green run proceeds to build the portable zip.
- Packaging is performed by the existing portable build script, extended to add the license/notice files and optional zip creation (with the single top-level folder) and to report the zip SHA-256. The workflow orchestrates setup, verification, packaging, and release publication; it does not duplicate the packaging layout.
- After packaging, the extracted zip is smoke-checked with its own embedded Python running the pipeline test suite, proving the archive is self-contained.
- Release mutation happens last: create the release if absent, upload/replace the fixed asset, refresh the release body, and force-move the `latest` tag to the source commit. Any failure before that point leaves the previous release asset, body, and tag untouched.
- The stable download URL is intentionally not generated or rewritten by the workflow; it is a fixed external contract repeated in the README and checked by the repository contract check.

### Licensing and notices

- Add an MIT license at the repository root with the line `Copyright (c) 2026 Abdallah Hesham`.
- Add a third-party notices document at the repository root covering the redistributed stack, including CPython (PSF-2.0), `libpff-python` (LGPL-3.0-or-later), `mail-parser-reply` (MIT), `beautifulsoup4` (MIT), `python-dateutil` (Apache-2.0), `numpy` (BSD-3-Clause), `fastembed` (Apache-2.0), and `onnxruntime` (MIT), and noting that individual wheel license files remain in the bundled site-packages.
- Include the LGPL-3.0-or-later license text and a source link for `libpff-python` in the repository and inside the portable zip/notices, so the redistribution has the required notice and source pointer.
- README states plainly: provided as-is with no warranty; unsigned executable may trigger SmartScreen; the OpenCode free tier is limited-time and rate-limited; the project is unaffiliated with the OpenCode team.
- The LGPL handling is notice, license text, and source link, not a formal legal review; the free-tier sharing terms stay an unverified open item.

### Product README and development guide

- Rewrite the root README as an end-user product page: title and one-line pitch, prominent "Download for Windows" link to the stable release URL, what the App does, three embedded screenshots with captions noting synthetic demo data, requirements, quick start from unzip to first Workspace and first Draft, privacy model using the GLOSSARY terms (Private Zone, Safe Zone, Redaction, Redaction Audit, Checkpoint, Composer), updating notes (manual re-download, keep Workspace/settings, no auto-updater), honest v1 limitations, docs links, license/notices pointer, and the unaffiliated OpenCode note.
- The product README must not contain local machine paths or internal status/ticket logs.
- Move the current developer/status/quick-start/build/check/docs-map content out of the root README into a dedicated development guide under `docs/`, rewritten to stay accurate for a fresh contributor (worktree bootstrap, vendored Python/wheels, checks, portable build, layout, model probe, license/notices, where the product README lives).
- Update internal pointers that referenced the old README developer content so they point at the development guide; leave `PLAN.md`, `GLOSSARY.md`, ADRs, `app/README.md`, and `pipeline/README.md` as the deeper references.
- Copy the three clean synthetic proof screenshots into the repository under `docs/images/` and reference them from the product README: first-run Workspace wizard (`00-first-run`), Redaction review (`07-redaction-review`), and Answer Bank (`12-answer-bank`). Do not use fixture-labelled, local-path-revealing, or 429-error screenshots.
- Update the portable user guide (served as the zip's `README.md`) so its limitations and update wording reflect the new distribution: updates are manual re-downloads from Releases, the build is still unsigned with no auto-updater, and license/notices files ship alongside it.

### Verification seam

- Extend the existing portable build script (the single packaging seam) rather than adding a parallel release builder.
- Add one offline repository contract check (a Node script in the style of the existing ticket/vocabulary lints) and wire it into the existing verification gate. It validates the cross-cutting contracts that unit tests cannot reach: workflow triggers/permissions/concurrency, release tag/title/asset name, the README stable URL matching the asset name, README and development guide link/screenshot existence, required license and notice content including the exact copyright line and `libpff-python` source pointer, absence of local machine paths in the product README, portable guide update wording, and that binary/build artifacts remain ignored and untracked.
- No App runtime, frontend, pipeline, prompt, or packaging format changes are needed beyond the added legal files and zip assembly.

## Testing Decisions

- Good tests here assert observable artifacts and contracts, not internal implementation details: the bytes and layout of the produced zip, the fields of `BUILD-INFO.txt`, the presence and content of required license/notice/link/screenshot files, and the declarative workflow contract (triggers, permissions, release identity). They must not assert prose wording beyond required license/copyright/disclaimer lines, must not assert workflow step ordering, and must not require network access, GitHub API access, model calls, or real mail.
- Seam 1 — portable packaging (existing portable build script, extended): run the real packaging path on a test destination and assert the produced zip has one top-level folder, contains the exe, launcher, portable guide, `BUILD-INFO.txt`, `LICENSE`, `THIRD_PARTY_NOTICES.md`, LGPL text under `LICENSES`, `pipeline\` with embedded `python.exe`, scripts, tests, and model manifest; excludes `__pycache__`, Workspace/mail/settings/keys/model weights; `BUILD-INFO.txt` contains UTC build time, commit, exe SHA-256 matching the actual exe, total size, embedded Python version, and model-weights note; the zip SHA-256 is emitted; the embedded interpreter from the extracted zip runs the pipeline test suite green; unsafe destination refusal still works. This reuses the existing build script and the same path CI publishes through, so there is no second packaging implementation.
- Seam 2 — repository contract check (one new offline Node check, wired into the existing verification gate): asserts the workflow declares push-to-`main` plus `workflow_dispatch`, `contents: write`, serialized concurrency, no pull-request publishing trigger; the rolling release uses non-prerelease tag `latest`, the required title, and asset `email-style-agent-portable-win-x64.zip`; the product README contains the stable `/releases/latest/download/email-style-agent-portable-win-x64.zip` URL and no local machine paths; the three screenshot files referenced by the README exist; the development guide exists and is linked from the README; `LICENSE` exists with `Copyright (c) 2026 Abdallah Hesham`; third-party notices and LGPL text exist and reference the `libpff-python` source link; the portable guide mentions manual re-download updates; `.gitignore` still excludes portable/vendor/build outputs and the check confirms no release binary/zip is tracked.
- Prior art: the existing Node lints (`check-tickets.mjs`, `lint-vocabulary.mjs`) wired into `scripts/check.ps1`; the existing portable build script and its destination-safety checks; the Rust/Python workflow-seam tests that use temp directories and the real embedded interpreter; the v1 device-proof inventory of expected portable folder contents.
- The GitHub Actions run itself and the real release publication cannot be meaningfully tested offline. Acceptance for that outside-the-code path is the first successful run on `main`: Actions run green, the `latest` release exists as non-prerelease with the fixed asset and refreshed body, downloading via the README stable URL returns the zip whose hashes match `BUILD-INFO.txt` and the release body, and the zip extracts and runs its embedded smoke check.
- Device ownership: this feature introduces no App UI or runtime change, so no separate device-proof ticket is required for child tickets; child tickets rely on automated tests and bundle smoke checks. The final integration ticket owns the one real Windows verification of the published artifact (download via stable URL, extract, confirm folder layout and `BUILD-INFO.txt`, launch the App via launcher, run Diagnostics) once the workflow has run on `main`.

## Out of Scope

- In-app auto-updater, update checks, or in-App release notifications.
- Code signing, certificate procurement, SmartScreen reputation, NSIS/installer packaging, or auto-install.
- Versioned release tags or release channels per version (only the rolling `latest` release).
- Pull-request CI workflows, matrix builds, macOS/Linux builds, or fork publishing.
- Any change to App behavior, UI, Rust core, React frontend, Python pipeline logic, prompts, or the free/NIM Provider flows beyond shipping the added legal files in the portable folder.
- Committing any binary, zip, vendored Python, model weights, or build output to git.
- A formal LGPL legal review, relinking mechanism, or replacement of `libpff-python`; verifying or negotiating OpenCode free-tier sharing terms.
- Hosting download artifacts anywhere other than GitHub Releases.
- Translating the README into other languages; the App chrome remains English.
- v1.1 features already deferred in `PLAN.md`: Stage 5 evaluation/regression, refresh reconciliation, unlearn, KPI dashboard, export, additional mail Adapters, OpenCode install button, installer/signing.

## Further Notes

- This spec deliberately reopens two earlier framing decisions: design-review Q4 ("target user: me only for v1") and the consequence in ADR 0002 ("wrapping the CLI in a shared app may need a terms re-check; v1 is self-use only"). Public distribution is now in scope without adding an installer or signing; the free-tier terms and LGPL position are handled as explicit README/notice disclaimers and remain flagged open items rather than verified legal positions. ADR 0003 (two zones) and ADR 0004 (Adapters) are unchanged; the zip carries no Workspace, mail, settings, keys, or model weights.
- The README stable download URL will return 404 until the workflow first runs successfully on `main`; the release is created by the first green run after these changes land. Verification of the real workflow/release therefore happens on `main`, not on the feature branch.
- Published child tickets (all done, 2026-12-15): `issues/01-licensing-notices-portable-zip.md`, `issues/02-product-readme-development-guide.md`, `issues/03-green-gated-release-workflow.md`, `issues/04-offline-release-docs-contract-check.md`, `issues/05-final-integration-verify-release.md`.
- Dependency order used: 01 licensing/packaging first; 02 product README/development guide and 03 release workflow in parallel after 01; 04 offline contract check after 01–03; 05 final integration/release verification last. A two-axis code review ran before 05 and its findings were fixed in `3b21c66`; a CI timeout fix followed in `d3f5cd6`.
