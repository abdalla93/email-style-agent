# 04: Offline release and docs contract check

**What to build:** One fast, offline repository contract check in the style of the existing ticket and vocabulary lints, wired into the single verification gate. It catches mismatches between the product README, screenshots, development guide, license/notices, portable guide, git ignore rules, and the declarative release workflow/release identity before merge, with no network or GitHub API access.

**Blocked by:** 01 — Licensing, notices, and release-ready portable zip, 02 — Product README, development guide, and screenshots, 03 — Green-gated rolling release workflow

**Decision refs:** Q3, Q4, Q5, Q19 · ADR 0002, ADR 0003, ADR 0004

**Status:** ready-for-agent

- [ ] The verification gate runs a new offline Node contract check that prints a clear PASS/FAIL result and exits non-zero on violation, matching the prior art of the existing ticket and vocabulary lints.
- [ ] The check validates the workflow contract: push-to-`main` plus `workflow_dispatch` triggers, no pull-request publishing, `contents: write`, serialized concurrency, non-prerelease tag `latest`, the required release title, and the fixed asset `email-style-agent-portable-win-x64.zip`.
- [ ] The check validates documentation and licensing contracts: root README contains the stable `/releases/latest/download/email-style-agent-portable-win-x64.zip` URL and no local machine paths; referenced screenshots and the development guide exist and are linked; MIT copyright line is exactly `Copyright (c) 2026 Abdallah Hesham`; third-party notices and LGPL text exist and reference the `libpff-python` source link; the portable guide mentions manual re-download updates; no release executable/zip is tracked by git and ignore rules still cover portable/vendor/build outputs.
- [ ] The gate remains the single source of truth for local and CI verification, and the contract check is run as part of it.
