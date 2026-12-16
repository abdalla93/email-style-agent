# Development guide

This guide is for contributors who want to build, test, or package Email Style Agent from source. For the end-user product page (download link, screenshots, quick start, privacy model, and limitations), see the root [README.md](../README.md).

Deeper references:

- [PLAN.md](../PLAN.md) — scope, locked decisions, milestones, mail Source expansion, v1.1 deferrals
- [GLOSSARY.md](../GLOSSARY.md) — canonical domain vocabulary (use these terms in UI copy, identifiers, and tests)
- [docs/design-review-2026-12-14.md](design-review-2026-12-14.md) — design review Q1–Q24 (v1)
- [docs/design-review-2026-12-16.md](design-review-2026-12-16.md) — design review Q25–Q37 (Mail Source expansion)
- [.scratch/mail-source-expansion/spec.md](../.scratch/mail-source-expansion/spec.md) — Mail Source expansion spec
- [docs/adr/](adr/) — architecture decision records 0001–0005 (including ADR 0005 read-only Network Sources)
- [app/README.md](../app/README.md) — App architecture, commands, and module notes
- [pipeline/README.md](../pipeline/README.md) — Python pipeline scripts, adapters, vendoring, and tests
- [docs/device-proof-v1.md](device-proof-v1.md) — real Windows device-proof results and known limitations
- [docs/device-proof-mail-expansion.md](device-proof-mail-expansion.md) — Mail Source expansion Windows device proof, evidence, and manual follow-ups
- [docs/agents/spec-checklist.md](agents/spec-checklist.md) — spec/ticket rules: contract checks, parallel composition, device-proof ownership, worktree env, tool economy
- [CODING_STANDARDS.md](../CODING_STANDARDS.md) — review-time judgement calls (tests, docs/steering, tooling hygiene)

## Repository layout

```
.
├── app/                       Tauri 2 desktop App
│   ├── src/                   React + TypeScript frontend
│   ├── src-tauri/             Rust core (Composer runner, sidecars, privacy boundary, workflow seams)
│   ├── scripts/build-portable.ps1
│   └── portable/README.md     portable user guide (copied into the zip as README.md)
├── pipeline/                  embedded Python 3.13.17 scripts + tests (shipped with the App)
├── scripts/                   bootstrap, check, portable verification, model probe, worktree helpers, Node lints
├── docs/                      design review, ADRs, device proof, this guide, product screenshots under docs/images/
├── LICENSES/                  LGPL-3.0-or-later.txt and GPL-3.0-or-later.txt (libpff-python)
├── LICENSE                    MIT license
├── THIRD_PARTY_NOTICES.md     third-party notices + libpff-python source link
├── CODING_STANDARDS.md        review-time judgement calls
├── PLAN.md · GLOSSARY.md · README.md · AGENTS.md
├── .cargo/config.toml         shared Cargo target base (scripts default each worktree to <base>\<worktree-leaf>)
├── .githooks/pre-commit       runs scripts/check.ps1
└── .gitignore                 excludes build outputs, vendored Python, model caches, local Workspaces
```

Never commit binaries, portable zips, `pipeline/vendor/`, `app/node_modules/`, `app/dist/`, Cargo `target/` output, model weights, or runtime mail/Workspace data. The repository stays source-only.

## Prerequisites

On the Windows build machine:

- **Node.js 22+ / npm** for the frontend and build scripts.
- **Rust 1.100+** on `PATH` (`%USERPROFILE%\.cargo\bin`) with Visual Studio Build Tools (C++ workload) and the Windows SDK for linking.
- **Python 3.13 on `PATH`** — build-time only, used by the vendoring scripts; the App runs its own embedded CPython 3.13.17.
- **OpenCode CLI v2.5.1+** on `PATH` (or `%USERPROFILE%\.opencode\bin`), signed in once with `opencode auth login`, for the default free Provider. Model calls are only needed for live/manual runs, never for the automated test gate.
- **Git** and **PowerShell 5.1+**.

`.cargo/config.toml` sets the shared Cargo build base to `H:\work\email-target\cargo`. To avoid parallel-worktree collisions, `scripts/check.ps1`, `scripts/verify-portable.ps1`, and `app/scripts/build-portable.ps1` default each worktree to its own subdirectory `<base>\<worktree-leaf>` (for example `H:\work\email-target\cargo\t3-706c6942-0a34ee32083cd2d8`) unless `CARGO_TARGET_DIR` is explicitly set; an explicit value always wins. On a machine without `H:`, set `CARGO_TARGET_DIR` for the session (the verification scripts inherit it) or use the fallback path selected when the `H:` drive is absent. A manual `cargo` command that bypasses these scripts uses the shared base in `.cargo/config.toml`, so prefer the scripts or export a per-worktree `CARGO_TARGET_DIR` yourself.

## Bootstrap a fresh checkout or worktree

Run `scripts/setup-worktree.ps1` once per fresh checkout/worktree (idempotent):

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\setup-worktree.ps1
```

It:

- seeds the gitignored `pipeline/vendor/python` bundle from the shared cache at `%LOCALAPPDATA%\email-style-agent\vendor-cache` when present and valid (`vendor_wheels.py --check`), so new worktrees avoid repeating the CPython download and `pip --target` wheel install; on a miss it vendors the official CPython 3.13.17 embeddable runtime and pinned wheels (`vendor_python.py`, then `vendor_wheels.py`) and refreshes the cache;
- on later runs, verifies the existing bundle with `vendor_wheels.py --check` and re-installs wheels if the check fails;
- runs `npm ci` in `app/` when `app/node_modules/` is missing.

Useful switches: `-SkipNpm`, `-ForceVendor`, `-VendorCache <path>` (pass an empty string to disable the shared cache).

Enable the repository pre-commit hook once per clone:

```powershell
git config core.hooksPath .githooks
```

The hook runs `scripts/check.ps1 -Quiet` (fast gate: results and summary only; full log saved to a temp file and tail printed on failure). For work-in-progress commits only, set `$env:SKIP_CHECK='1'` in the shell before `git commit` (the hook prints a skip notice). Do not bypass checks on final commits.

Worktree cleanup:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\remove-worktree.ps1 -Path <worktree-path> -Force -DeleteBranch
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\cleanup-worktrees.ps1
```

Ticket work happens on `ticket/NN-slug` branches; do not edit ticket status files from implementation work.

## Vendored Python and wheels (build-time only)

The App ships a self-contained Python pipeline, so `pipeline/vendor/` (gitignored) must exist before building or testing Rust/portable code:

```powershell
python pipeline/scripts/vendor_python.py
python pipeline/scripts/vendor_wheels.py
python pipeline/scripts/vendor_wheels.py --check
```

- `vendor_python.py` downloads the official `python-3.13.17-embed-amd64.zip` from python.org, verifies its pinned SHA-256 (cached under `pipeline/vendor/.cache/`), extracts it to `pipeline/vendor/python/`, enables `Lib\site-packages` plus `import site` in `python313._pth`, and creates the site-packages folder. Re-run with `--force` to refresh.
- `vendor_wheels.py` installs the active pinned packages from `pipeline/requirements.txt` into `pipeline/vendor/python/Lib/site-packages` with the build machine's `pip --target`, verifies each `# import: <module>` annotation with the bundled interpreter, and writes `.vendor-manifest.json`. `--check` verifies without installing.
- Current pinned wheels cover PST import (`libpff-python`), parsing (`mail-parser-reply`, `beautifulsoup4`, `python-dateutil`), and hybrid retrieval (`numpy`, `fastembed`, `onnxruntime`). The 2026-12-16 mail Source expansion Adapters (EML, Gmail Takeout, MBOX, Thunderbird, IMAP, Microsoft Graph) use Python standard-library modules only, so no new wheels or notices were added. See [pipeline/README.md](../pipeline/README.md) for details and test commands.
- The bundled interpreter never runs pip and needs no system Python. Embedding model weights are **not** vendored or bundled: after explicit user approval in the Index screen they download into an external cache (`EMAIL_STYLE_AGENT_MODEL_CACHE`, or `%LOCALAPPDATA%\com.emailstyleagent.app\model-cache` by default). A cache inside the Workspace or repository is rejected.

Run the pipeline tests directly with:

```powershell
pipeline\vendor\python\python.exe pipeline\run_tests.py
```

## Run the App in development

```powershell
cd app
npm install
npm run tauri dev
```

Frontend-only build: `npm run build` (`tsc && vite build`).

For dev runs that use real embeddings, point `EMAIL_STYLE_AGENT_MODEL_CACHE` at a folder outside the repository and Workspace, for example:

```powershell
$env:EMAIL_STYLE_AGENT_MODEL_CACHE = "<path-outside-repo-and-workspace>"
```

The app default is a `model-cache` folder in the app local-data directory; a cache inside the Workspace or repository is rejected before any download. See [app/README.md](../app/README.md) for architecture, Tauri commands, and per-screen module notes.

## Verification gate

`scripts/check.ps1` is the single source of truth for the fast verification gate (used locally, by the pre-commit hook, and by CI):

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\check.ps1 -Quiet
```

It auto-bootstraps if the vendored Python or `app/node_modules/` is missing, then runs:

1. pipeline tests (`pipeline\vendor\python\python.exe pipeline\run_tests.py`)
2. Rust `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, and `cargo test` in `app\src-tauri` (Stage 2 contract tests use the fast pipeline stub in `app/src-tauri/tests/support/`; the real embedded suite is covered by pipeline diagnostics and the full Stage 2 success test)
3. frontend `npm test` (Vitest) and `npm run build` in `app`
4. ticket graph lint (`scripts/check-tickets.mjs`), vocabulary lint (`scripts/lint-vocabulary.mjs`), and the offline release/docs contract check (`scripts/check-release-contract.mjs`)

Portable package verification (`scripts/verify-portable.ps1`) is intentionally **not** part of the default fast gate: it builds the release binary, assembles the 170 MiB portable folder, creates/extracts the zip, and runs the embedded pipeline suite. Run it directly (or pass `-WithPortable` to `scripts/check.ps1`) whenever packaging, workflow, legal files, or the portable guide change; the release workflow runs it after the fast gate and publishes that exact verified archive.

Local switches: `-Quiet` prints only step results and the summary, writing full output to `-LogPath` and printing the failing tail on error. The default `-LogPath` is unique per worktree/run under `%TEMP%` (`email-style-agent-check-<worktree-leaf>-<pid>-<timestamp>.log`), so parallel worktrees never overwrite each other's logs. Targeted skips: `-SkipPipeline`, `-SkipRust`, `-SkipFrontend`, `-SkipLint`, `-NoBootstrap`. The final check before handoff or merge must run with no skip switches. To inspect a saved log without dumping per-test lines or the `PIPELINE_RESULT` JSON, run `node scripts/summarize-check-log.mjs <log-path>`; it prints the step results and test counts only.

Test rules: use the workflow contract seams (`FakeComposer`, fake HTTP transport, fake embedder, temp Workspace, real embedded Python). Tests never download models, call live model Providers, or touch real mail. Add tests for new behavior and keep existing suites green; do not weaken or skip failing tests to pass. Review-time judgement calls live in [CODING_STANDARDS.md](../CODING_STANDARDS.md).

## Portable build, zip, and release packaging

The portable folder is the distribution artifact (no installer, no code signing). Build it from the repository root after bootstrapping:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File app\scripts\build-portable.ps1 `
  -Destination <destination-folder> -Zip
```

- `-Destination` is replaced on each build. The script refuses a drive root, the repository root, or the App source tree. Close a running portable App before rebuilding.
- The script runs `npm run build` (skip with `-SkipFrontend`), then `cargo build --release --features tauri/custom-protocol` (skip with `-SkipBuild`). The `tauri/custom-protocol` feature embeds the built `dist` frontend; a plain `cargo build --release` leaves WebView2 pointing at the Vite dev URL. Cargo defaults to this worktree's `<base>\<worktree-leaf>` target directory derived from `.cargo/config.toml` unless `CARGO_TARGET_DIR` or `-TargetDir` is set.
- It assembles the portable folder with the release executable, the `pipeline\` resource tree (scripts, tests, model manifest, vendored CPython 3.13.17 + wheels, without `__pycache__`), `Start Email Style Agent.cmd`, `README.md` (copied from `app/portable/README.md`), `BUILD-INFO.txt`, `LICENSE`, `THIRD_PARTY_NOTICES.md`, and `LICENSES\` (LGPL-3.0-or-later and GPL-3.0-or-later texts).
- `BUILD-INFO.txt` records the build UTC time, build commit, executable SHA-256, total size (bytes and MiB), embedded Python version, and a model-weights note. Model weights and mail/Workspace data are never included.
- `-Zip` (or `-ZipPath <path>`) also produces `email-style-agent-portable-win-x64.zip` with one top-level folder named `email-style-agent-portable`, and prints the zip SHA-256. With plain `-Zip`, the zip is written next to the destination folder.
- The same script is the single packaging path used locally and by the release workflow. The stable download link in the root README points to the rolling `latest` GitHub Release asset `email-style-agent-portable-win-x64.zip`, rebuilt from `main` only after the fast verification gate and portable package verification pass.

Portable folder layout:

```
email-style-agent-portable\
├── email-style-agent.exe        # Tauri 2 release binary (WebView2)
├── Start Email Style Agent.cmd  # launcher; starts the exe next to it
├── README.md                    # user guide (app/portable/README.md)
├── BUILD-INFO.txt               # build metadata and hashes
├── LICENSE                      # MIT license
├── THIRD_PARTY_NOTICES.md       # third-party notices + libpff-python source link
├── LICENSES\
│   ├── LGPL-3.0-or-later.txt
│   └── GPL-3.0-or-later.txt
└── pipeline\
    ├── run_tests.py
    ├── embedding_models.json
    ├── scripts\
    ├── tests\
    └── vendor\python\           # embedded CPython 3.13.17 + site-packages wheels
```

Verify the real packaging path with:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\verify-portable.ps1
```

`verify-portable.ps1` builds the real zip in a work directory, extracts it, and checks the single top-level folder, required files and layout, legal files and hashes, `BUILD-INFO.txt` fields and hashes/sizes, absence of caches/Workspace/settings/keys/model weights, the extracted embedded interpreter's pipeline test suite, and refusal of unsafe destinations. Useful flags: `-WorkDir <path>`, `-KeepWorkDir`. The release workflow calls it with `-WorkDir <release root> -KeepWorkDir` so the next release step publishes that exact verified zip and extracted `BUILD-INFO.txt` without building twice. Without `-WorkDir` it uses an `H:` work directory when available, otherwise the system temp directory, and cleans up afterward.

The portable user guide source is [app/portable/README.md](../app/portable/README.md); update it when user-facing behavior, update wording, or limitations change. `verify-portable.ps1` checks that the zip copy matches the source and that required license/update/disclaimer terms are present.

## License and third-party notices

- [LICENSE](../LICENSE) is MIT with the exact line `Copyright (c) 2026 Abdallah Hesham`.
- [THIRD_PARTY_NOTICES.md](../THIRD_PARTY_NOTICES.md) covers the redistributed stack (CPython PSF-2.0, `libpff-python` LGPL-3.0-or-later with source link `https://github.com/libyal/libpff`, `mail-parser-reply` MIT, `beautifulsoup4` MIT, `python-dateutil` Apache-2.0, `numpy` BSD-3-Clause, `fastembed` Apache-2.0, `onnxruntime` MIT) and notes that wheel license files stay in site-packages.
- `LICENSES/` holds the full LGPL-3.0-or-later and GPL-3.0-or-later texts required by `libpff-python`.
- `app/scripts/build-portable.ps1` copies all of these into the portable folder and zip; update the notices and bundled license files if the redistributed dependency set changes.
- The notice/source-pointer handling is not a formal legal review, and OpenCode free-tier sharing terms remain an unverified open item.

## Model probe and live Windows UI proof

Before any live model-backed or device-proof phase, probe the free OpenCode model with `scripts/model-probe.ps1` (one minimal call, one-line result, exits 0 = ok, 2 = blocked, 1 = failed/unavailable):

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\model-probe.ps1
```

The free tier is limited-time and can hit 429/free-limit. On `MODEL_PROBE blocked`, record the phase as **BLOCKED** honestly and use clearly labelled synthetic fixtures; never fabricate model output.

For live Windows UI proof, reuse [docs/device-proof/ui.mjs](device-proof/ui.mjs) (drives WebView2 over Chrome DevTools Protocol on port 9223) instead of writing a new driver. Phase scripts and captured evidence JSONs live under [docs/device-proof/](device-proof/); the full v1 pass and its limitations are in [docs/device-proof-v1.md](device-proof-v1.md). Keep proof Workspaces, model caches, and screenshots outside the repository unless a clean screenshot is intentionally committed under `docs/images/` for the product README. Do not commit real mail, real API keys, or model weights.

## Project status and manual follow-ups

v1 scope and v1.1 deferrals are tracked in [PLAN.md](../PLAN.md); the real Windows device passes and known limitations are in [docs/device-proof-v1.md](device-proof-v1.md) and [docs/device-proof-mail-expansion.md](device-proof-mail-expansion.md).

Manual checks still open after the v1 device proof:

- Export a real classic-Outlook Sent-Items `.pst` and run Mail sources → import → Pilot → Redaction review.
- Export a real new-Outlook (for Windows) mail-only `.pst` and import it under Outlook (new for Windows).
- Sign in live with a user-supplied Entra client ID and preview/import Microsoft 365 or Outlook.com Sent Items through Microsoft Graph; live IMAP app-password preview/import is also a manual follow-up. Work/school Graph tenants may require administrator consent.
- Add a real `nvapi-` key in Settings and test the NVIDIA NIM fallback live.
- Retry model-backed Analyze / Draft / Reply when the OpenCode free-tier quota clears.

The 2026-12-16 Mail Source expansion (tickets 01–11) is implemented and its integrated model-free Windows device proof (synthetic fixtures, real WebView2 UI) is recorded in [docs/device-proof-mail-expansion.md](device-proof-mail-expansion.md); real classic/new Outlook `.pst` exports, live IMAP/Graph sign-in/fetch and Entra admin consent, Gmail OAuth, `.olm`, and `/refresh` remain manual/deferred items. Remaining v1.1 items (Stage 5 evaluation/regression, `/refresh` reconciliation, `/unlearn`, KPI dashboard, export, installer/signing, OpenCode install button, optional paid Provider UI, Gmail OAuth, Outlook for Mac `.olm`) are listed in [PLAN.md](../PLAN.md).

## Docs map

| Doc | What it covers |
|---|---|
| [README.md](../README.md) | Product page: download, screenshots, requirements, quick start, privacy model, limitations, license/notices |
| [docs/DEVELOPMENT.md](DEVELOPMENT.md) | This guide: layout, bootstrap, vendored Python, checks, portable build, model probe |
| [PLAN.md](../PLAN.md) | Scope, locked decisions, milestones, v1.1 deferrals, open items |
| [GLOSSARY.md](../GLOSSARY.md) | Canonical domain vocabulary and avoided synonyms |
| [CODING_STANDARDS.md](../CODING_STANDARDS.md) | Review-time judgement calls for tests, docs/steering, and tooling hygiene |
| [docs/design-review-2026-12-14.md](design-review-2026-12-14.md) | Design review Q1–Q24 decision sheet (v1) |
| [docs/design-review-2026-12-16.md](design-review-2026-12-16.md) | Design review Q25–Q37 decision sheet (Mail Source expansion) |
| [docs/adr/](adr/) | Hard-to-reverse architecture decisions (0001–0005; ADR 0005 read-only Network Sources) |
| [docs/ORIGINAL_SPEC.md](ORIGINAL_SPEC.md) | Original functional spec (verbatim) |
| [docs/device-proof-v1.md](device-proof-v1.md) | v1 device proof results, evidence, and known limitations |
| [docs/device-proof-mail-expansion.md](device-proof-mail-expansion.md) | Mail Source expansion Windows device proof, evidence, and manual follow-ups |
| [.scratch/email-style-agent-v1/spec.md](../.scratch/email-style-agent-v1/spec.md) | v1 spec record and ticket links |
| [.scratch/portable-release-ci/spec.md](../.scratch/portable-release-ci/spec.md) | Portable release, CI release refresh, and product README spec |
| [app/README.md](../app/README.md) | App architecture, commands, and module notes |
| [pipeline/README.md](../pipeline/README.md) | Python pipeline scripts, vendoring, and tests |
| [app/portable/README.md](../app/portable/README.md) | Portable user guide shipped inside the zip |
| [AGENTS.md](../AGENTS.md) | Agent entry point and pointers |
| [docs/agents/ticket-runner-brief.md](agents/ticket-runner-brief.md) | Ticket workflow, bootstrap, verification, and reporting rules |
| [docs/agents/spec-checklist.md](agents/spec-checklist.md) | Spec/ticket rules: contract checks, shared composition, device-proof ownership, worktree env, tool economy |
| [THIRD_PARTY_NOTICES.md](../THIRD_PARTY_NOTICES.md) | Third-party notices and license pointers |
| [LICENSE](../LICENSE) | MIT license text |
