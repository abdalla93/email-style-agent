# Writer-only model, App owns the pipeline

Status: accepted (2026-12-14)

The model never calls tools, reads files, or runs scripts. The App runs every deterministic step in the bundled Python pipeline, assembles the prompt from App-owned templates and Safe Zone files, and the model returns text only. Prompts ship as App defaults with optional per-Workspace overrides; `AGENTS.md` and `.opencode/commands/` are generated compatibility artifacts, not the source of truth.

## Considered Options

- **Tool-using agent** — the model chooses scripts/reads and the App approves each action. Rejected: privacy would rest on permission policy and dialogs rather than structure, and non-technical use would face permission fatigue.
- **Hybrid** — writer for drafting, agent for qualitative analysis. Deferred until analysis quality is shown to need an agent loop.

## Consequences

- No tool path exists from the model to the Private Zone; the two-zone guarantee is structural.
- OpenCode's agent tool surface must be disabled with a deny-all agent when the App invokes the CLI (validated in M1).
- TUI entry is compatibility only; it runs its own agent under its own permissions and is not release-tested.
