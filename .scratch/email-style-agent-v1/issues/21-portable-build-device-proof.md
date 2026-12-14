# 21: Portable v1 build + final device proof

**What to build:** The shippable v1 for self-use: a portable Windows build (no installer) with the embedded Python runtime, wheels, prompts, and README, plus one real end-to-end device pass on Windows covering the full v1 journey: real free-model call through the OpenCode CLI with the deny-all agent, real classic-Outlook Sent-Items PST export → import → pilot → native review → full run → index build (with approved embedding download) → analysis → Draft with both checks → Pick/Edit/Final → Restore to clipboard → Reply flow. This is the single device-proof ticket; earlier tickets use automated seams only.

**Blocked by:** 02, 03, 04, 05, 06, 07, 08, 09, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20.

**Decision refs:** Q3, Q4, Q20, Q21 · ADR 0002, ADR 0003, ADR 0004

**Status:** ready-for-agent

- [ ] The portable build launches on this Windows machine without system Python; Diagnostics passes and the README covers usage, reply intake, Restore, backups, and known limitations.
- [ ] The real device pass completes the full journey with the free OpenCode profile; the deny-all agent performs no tool calls across the pass.
- [ ] Real classic Outlook PST export imports with correct Sent verification counts; Restore copies restored text to the real clipboard.
- [ ] The free-limit/429 path is exercised or simulated, and the NIM fallback switch works with a real or mocked endpoint as appropriate.
- [ ] The known-limitations list records: the free tier is limited-time, the e5-small vs MiniLM outcome, PST library license/validation, and deferred v1.1 items.
