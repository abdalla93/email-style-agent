# 02: Backend user-facing failure and profile copy aligned to UI labels

**What to build:** Reword the human-readable failure titles/messages/hints and profile summaries returned by the Rust workflows so screens speak the approved UI labels and plain privacy sentences (for example "Review step 1", "AI service", "mail import", "Stays on this PC", "Safe to share with the AI") instead of pipeline jargon. Error code enums, wire payload shapes, commands, schemas, and all behavior remain identical; internal prompts, workspace compatibility artifacts, and developer docs stay canonical. Existing Rust workflow-seam contract tests that assert old user-facing strings are updated to the new copy.

**Blocked by:** None (can start immediately)

**Decision refs:** Q38, Q40, Q42, Q48

**Status:** done

- [x] User-visible failure presentations from pilot, review/checkpoint, index, analysis, email types, recipients, answer bank, draft, reply, learning/lessons, sources, and AI service/profile workflows use the approved UI labels or plain sentences rather than retired pipeline/zone jargon.
- [x] Prompt templates, learning notes/provenance, generated compatibility artifacts, and developer-only text keep canonical terminology as before.
- [x] Error codes, wire payloads, schemas, commands, and workflow behavior are unchanged.
- [x] Rust contract tests asserting reworded strings are updated; code/structure/secret-safety assertions stay intact; Rust unit + contract suites and the fast gate pass.

## Comments

Closed 2026-12-17. Implemented in ff300fa with review fixes in 9ea3e79: human-readable failure/profile strings aligned to approved UI labels and plain privacy sentences across pilot, review, index, analysis, email types, recipients, saved answers, draft/reply, learning, sources, and AI service errors; error codes, payload shapes, commands, schemas, and behavior unchanged. Internal prompts/learning notes/compatibility artifacts/developer comments kept canonical. `cargo fmt`, `cargo clippy --all-targets -- -D warnings`, full `cargo test`, and final `scripts/check.ps1 -Quiet` gate green.
