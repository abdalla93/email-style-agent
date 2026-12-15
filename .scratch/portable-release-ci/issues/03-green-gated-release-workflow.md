# 03: Green-gated rolling release workflow

**What to build:** A GitHub Actions release workflow that, on every push to `main` (and manual dispatch), sets up the Windows toolchain from a clean checkout, runs the full repository verification gate, builds the portable zip, smoke-tests the extracted zip with its embedded Python, and only then creates or refreshes the rolling non-prerelease `latest` GitHub Release. Any failure leaves the previous release asset, body, and tag untouched.

**Blocked by:** 01 — Licensing, notices, and release-ready portable zip

**Decision refs:** Q3, Q4, Q19 · ADR 0002

**Status:** ready-for-agent

- [ ] Workflow triggers are push to `main` and `workflow_dispatch` only (no pull-request or fork publishing path), with `contents: write` permissions, only the built-in workflow token, and a concurrency group that serializes release runs without canceling an in-progress publish.
- [ ] On `windows-latest`, the workflow sets up Python 3.13, Node 22, and stable Rust/MSVC, vendors the embedded Python bundle and pinned wheels, installs npm dependencies from the lockfile, overrides the Cargo target directory away from the local `H:` path, and runs the existing single verification gate without implicit bootstrap before any publish step.
- [ ] After a fully green verification run, the workflow builds the portable zip through the portable build script and smoke-checks the extracted archive by running the pipeline test suite through the extracted embedded interpreter; a failure at any earlier or smoke step stops before any release mutation.
- [ ] Publishing creates the release if absent, replaces the fixed asset `email-style-agent-portable-win-x64.zip` in place on the non-prerelease release tagged `latest` titled "Email Style Agent — Windows portable (latest)", refreshes the release body with source commit, build UTC time, executable SHA-256, zip SHA-256, and test status, and moves the `latest` tag to the source commit.
- [ ] The workflow does not commit artifacts to git and does not duplicate the packaging layout; local and CI builds share the portable build script's output contract.
