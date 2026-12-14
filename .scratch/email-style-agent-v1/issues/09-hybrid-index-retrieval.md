# 09: Hybrid index + retrieval + embedding approval

**What to build:** An Index screen that asks approval before downloading the embedding model (shows size, license, checksum; tries e5-small int8 custom ONNX, falls back to built-in MiniLM), builds the hybrid index over Safe Zone text (FTS5/BM25 with Arabic normalization + L2-normalized float32 embeddings with RRF fusion, recency, source weight, approved-draft cap, ~2,000-token context, `<untrusted_email>` wrapping), shows progress, and offers a retrieval test box with language/type/recipient/query filters to inspect redacted exemplars and ids.

**Blocked by:** 08.

**Decision refs:** Q14, Q23 · ADR 0003, ADR 0004

**Status:** ready-for-agent

- [ ] Model download requires explicit approval showing name, size, license, and checksum; refusal leaves the app usable without embeddings and records the choice.
- [ ] Index build stores metadata (id, lang, type, recipient_category, recipient_alias, tone, date, source, weight, thread_id, is_holdout, source_id) and indexes only Safe Zone text.
- [ ] Retrieval enforces the hard language filter, excludes holdout, fuses BM25 and vector ranks with RRF(k=60), applies recency half-life, source weight, the 40% approved_draft cap, token budget, and wraps each exemplar in `<untrusted_email>`.
- [ ] The retrieval test UI shows results, and workflow tests assert the assembled context contains no Private Zone values.
- [ ] Pipeline tests cover Arabic normalization, RRF math, filters, and deterministic fake embeddings; a smoke test records whether custom e5-small int8 works and which model was selected.
