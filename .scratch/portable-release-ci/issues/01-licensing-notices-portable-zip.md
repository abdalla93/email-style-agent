# 01: Licensing, notices, and release-ready portable zip

**What to build:** A locally buildable, redistributable portable zip of the App that ships the legal files alongside the complete portable folder, updates the user guide for the new download/update model, and reports the archive hash. Anyone can build the zip on Windows and get a self-contained folder that extracts cleanly, carries MIT licensing plus third-party/LGPL notices for the bundled Python stack, and contains no Workspace, mail, settings, keys, model weights, or build caches.

**Blocked by:** None (can start immediately)

**Decision refs:** Q4, Q19, Q22' · ADR 0004

**Status:** ready-for-agent

- [ ] Repository root has an MIT license naming `Copyright (c) 2026 Abdallah Hesham`, a third-party notices document covering the redistributed stack (CPython PSF-2.0, libpff-python LGPL-3.0-or-later, mail-parser-reply MIT, beautifulsoup4 MIT, python-dateutil Apache-2.0, numpy BSD-3-Clause, fastembed Apache-2.0, onnxruntime MIT) with a `libpff-python` source link, and the LGPL-3.0-or-later license text.
- [ ] The portable build script copies the license, third-party notices, and LGPL text into the portable folder (LGPL text under a LICENSES folder) and the portable user guide lists those files and explains manual re-download updates preserving the Workspace and app settings, no auto-updater, and the unsigned/SmartScreen caveat, while keeping the existing usage, Restore, Reply, backups, and limitations content intact.
- [ ] The portable build script can produce `email-style-agent-portable-win-x64.zip` containing exactly one top-level folder named `email-style-agent-portable`, reports the zip SHA-256, keeps its unsafe-destination refusal, preserves `BUILD-INFO.txt` fields (UTC build time, build commit, executable SHA-256, total size, embedded Python version, model-weights note), and is the same packaging path local builds and CI will use.
- [ ] Automated packaging verification builds the zip, extracts it, and confirms: executable, launcher, portable guide, `BUILD-INFO.txt`, license/notices/LGPL files, and the complete `pipeline` tree with embedded Python, scripts, tests, and model manifest are present; `__pycache__`, Workspace/mail data, app settings, credentials, and model weights are absent; `BUILD-INFO.txt` hashes and sizes match the actual files; the emitted zip SHA-256 matches the archive; the extracted zip's embedded interpreter runs the pipeline test suite green; unsafe destinations are still refused.
- [ ] No executable, zip, vendored Python, model weights, or build output is tracked by git, and existing ignore rules for them remain intact.
