# 07: Parse/sanitize, pilot redaction, audit report

**What to build:** The Stage 2 pipeline and its synthetic-fixture tests, exposed through a "Run pilot" action (~50 emails): parse `.eml` into structured records, render visible text only, strip invisible/bidi smuggling characters, flag injection attempts, strip quoted history/signatures/footers, classify language, drop low-value/auto mail, deduplicate, and redact identifiers/amounts/dates/names/orgs into thread-consistent placeholders. The pilot report shows counts per language, date range, drop reasons, injection-flagged count, tests passed, audit result (must be 0 hits), and 10 random redacted samples (never raw). Private side-by-side and unknown-name candidate files are written for the user.

**Blocked by:** 06.

**Decision refs:** Q5, Q6, Q7 · ADR 0003

**Status:** ready-for-agent

- [ ] Pipeline tests exist first and pass on synthetic fixtures: Arabic-Indic/Persian digits, phones, IBAN mod-97, Luhn cards, IDs, money/date formats (en/ar), names/orgs, hidden HTML text, zero-width/tag/bidi chars, injection strings, Arabic/Outlook reply blocks, mixed RTL/LTR, auto-replies/bounces, dedupe.
- [ ] Redaction is thread-consistent, keeps greeting shape, removes secret sentences, keeps relative dates/durations, and writes mappings only to the Private Zone.
- [ ] Unknown capitalized/honorific/greeting/sign-off tokens go to the private candidates list; the audit scans the Safe Zone for residual emails, phones/IDs, currency amounts, absolute dates, and names and reports 0 hits.
- [ ] The pilot report UI shows the required aggregates and 10 random redacted samples, and never displays or logs raw mail.
- [ ] Script failures leak only error class, file, and line number through the shared safe-print helper.
