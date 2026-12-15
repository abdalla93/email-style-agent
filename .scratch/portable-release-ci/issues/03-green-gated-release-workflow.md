# 03: Green-gated rolling release workflow

**What to build:** A GitHub Actions release workflow that, on every push to `main` (and manual dispatch), sets up the Windows toolchain from a clean checkout, runs the full repository verification gate, builds the portable zip, smoke-tests the extracted zip with its embedded Python, and only then creates or refreshes the rolling non-prerelease `latest` GitHub Release. Any failure leaves the previous release asset, body, and tag untouched.

**Blocked by:** 01 — Licensing, notices, and release-ready portable zip

**Decision refs:** Q3, Q4, Q19 · ADR 0002

**Status:** done

- [x] Workflow triggers are push to `main` and `workflow_dispatch` only (no pull-request or fork publishing path), with `contents: write` permissions, only the built-in workflow token, and a concurrency group that serializes release runs without canceling an in-progress publish.
- [x] On `windows-latest`, the workflow sets up Python 3.13, Node 22, and stable Rust/MSVC, vendors the embedded Python bundle and pinned wheels, installs npm dependencies from the lockfile, overrides the Cargo target directory away from the local `H:` path, and runs the existing single verification gate without implicit bootstrap before any publish step.
- [x] After a fully green verification run, the workflow builds the portable zip through the portable build script and smoke-checks the extracted archive by running the pipeline test suite through the extracted embedded interpreter; a failure at any earlier or smoke step stops before any release mutation.
- [x] Publishing creates the release if absent, replaces the fixed asset `email-style-agent-portable-win-x64.zip` in place on the non-prerelease release tagged `latest` titled "Email Style Agent — Windows portable (latest)", refreshes the release body with source commit, build UTC time, executable SHA-256, zip SHA-256, and test status, and moves the `latest` tag to the source commit.
- [x] The workflow does not commit artifacts to git and does not duplicate the packaging layout; local and CI builds share the portable build script's output contract.

## Comments

Closed 2026-12-15. Implemented on `t3/green-gated-release-workflow` (merged `1366406`; release identity declared via top-level env constants in `3b21c66`; runner test serialization in `d3f5cd6`). `.github/workflows/release.yml` triggers on push to `main` and `workflow_dispatch`, has `contents: write`, serialized concurrency, sets up Python 3.13/Node 22/stable Rust, vendors Python/wheels, runs `check.ps1 -NoBootstrap` (with `CARGO_TARGET_DIR` off `H:` and `RUST_TEST_THREADS=1` to avoid 4-vCPU timeouts), builds/smoke-tests the zip, and publishes the rolling non-prerelease `latest` release with asset/body/tag updates last. First real run `49594319790` failed on Stage 2 pilot-test timeouts under parallel Rust tests; rerun `49599120438` on `d3f5cd6` succeeded in 28m17s.
