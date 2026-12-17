# Coding standards — review-time judgement calls

Mechanical rules live in tooling (`scripts/check.ps1`, `cargo fmt`/clippy, Vitest, and the Node contract checks). This file holds the judgement calls the Standards review axis enforces where no linter can. Build and check commands live in [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md).

## Tests and contract checks

- **Assert contracts, not prose.** Contract tests and checks assert observable artifacts and required contracts: zip layout, hashes, external identifiers (release tag/title/asset name, stable download URL), and exact required legal/copyright/disclaimer lines. They do not assert guide headings, paragraph wording, or script variable syntax.
- **No workflow step-ordering assertions.** GitHub Actions runs steps sequentially and stops on failure; express ordering structurally (`needs:` or sequential steps), not by indexing step names in a test.
- **Declarative identity.** Keep release tag, title, and asset name in declarative config (top-level workflow env constants) and validate those values there. Do not regex internal PowerShell assignments or quoted CLI snippets as the contract.
- **Fast pipeline tests.** Do not run the full embedded Python test suite from every Stage 2 contract test. Use the shared `fast_test_pipeline` helper in `app/src-tauri/tests/support/` (real interpreter, wheels, and scripts; instant passing `run_tests.py` stub) and keep the dedicated real-suite coverage in `pipeline_diagnostics_contract` plus the one full Stage 2 success test.
- **Portable verification boundaries.** `scripts/verify-portable.ps1` may assert layout, hashes/sizes, exclusions, legal/update/disclaimer terms, embedded smoke tests, and unsafe-destination refusal. It does not assert arbitrary guide headings or prose.

## Docs and steering

- **Single source for the gate.** The verification-gate description lives in `docs/DEVELOPMENT.md` and the `scripts/check.ps1` help. `AGENTS.md`, `docs/agents/ticket-runner-brief.md`, and `.githooks/pre-commit` point to it instead of restating the step list.
- **Product vs developer docs.** The root `README.md` is the end-user product page; build, test, and packaging details live in `docs/DEVELOPMENT.md`.
- **Vocabulary.** Use `GLOSSARY.md` canonical terms in identifiers, tests, and docs, and each term's `_UI label_` in UI copy; `_Avoid_` words may appear inside UI labels only.

## Tooling hygiene

- Use `scripts/check.ps1 -Quiet` for hooks, background runs, and agent loops. The full log is written to `-LogPath` (default temp file) and the failing tail prints on failure.
- Run `scripts/verify-portable.ps1` directly (or `scripts/check.ps1 -WithPortable`) when changing packaging, workflow, legal files, or the portable guide.
