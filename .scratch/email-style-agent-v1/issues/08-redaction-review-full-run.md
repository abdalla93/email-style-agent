# 08: Native redaction review + full run

**What to build:** Checkpoint 1's review screens in the app: a side-by-side raw-vs-redacted viewer, an unknown-name candidates review where the user adds names/aliases to the private names map and re-runs redaction, and an approval gate. On approval the app runs redaction over all imported mail, holds out ~10% of threads (seeded), writes the Safe Zone datasets, and records aggregate stats.

**Blocked by:** 07.

**Decision refs:** Q5, Q6, Q7 · ADR 0003

**Status:** ready-for-agent

- [ ] Review screens read the Private Zone in-app only; tests assert review content never appears in any Composer prompt or Safe Zone file.
- [ ] Adding a name/alias to the map and re-running updates placeholders and audit; audit must be 0 before approval is enabled.
- [ ] Approval triggers the full run and writes `emails_redacted.jsonl` and seeded `holdout_redacted.jsonl`; repeated runs with the same seed produce the same holdout.
- [ ] The full run emits aggregate stats and the Checkpoint 1 summary (counts, languages, date range, drops, injection count, tests, audit).
- [ ] Pipeline tests green is enforced as a gate before the approve button is available; the Diagnostics result is visible at the checkpoint.
