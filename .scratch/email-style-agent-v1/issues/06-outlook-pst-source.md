# 06: Outlook PST Source: import + Sent verification

**What to build:** The first mail Source Adapter: "Add source" → Outlook (classic desktop). The app gives the export steps, accepts the user's exported `.pst`, extracts Sent Items into `.eml` files in the Private Zone through `libpff-python`, tags every message with a new `source_id`, and shows folder/sender counts so the user confirms which mail is Sent mail from their addresses. Other provider types are listed as coming later.

**Blocked by:** 02, 03.

**Decision refs:** Q11, Q22', Q23, Q24 · ADR 0004

**Status:** ready-for-agent

- [ ] "Add source" offers Outlook as enabled and Gmail/IMAP/Thunderbird as coming later; adding a Source records its type, label, and stable `source_id`.
- [ ] The PST Adapter converts only Sent-folder messages whose From matches the user's configured addresses into `.eml` files, leaving the original `.pst` untouched.
- [ ] Import shows folder candidates and counts, requires user confirmation, and reports imported/skipped/dropped counts with no raw content in logs.
- [ ] Synthetic PST fixtures test conversion, From filtering, header/attachment preservation, and malformed/empty PST errors.
- [ ] `libpff-python` is vendored into the embedded Python bundle; the Adapter is isolated behind the Source Adapter contract so a future Adapter adds `.eml` without touching downstream stages. If it cannot reconstruct `.eml` faithfully, the fallback converter is chosen and recorded.
- [ ] A second Source can be added later without schema change; every stored email row carries `source_id`.
