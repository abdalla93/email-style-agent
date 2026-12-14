# Two zones, including learning inputs

Status: accepted (2026-12-14)

The Private Zone (raw mail, mappings, Facts, raw edits) is never routed to the model; only Safe Zone text is. Because the original spec's `feedback/` sits outside `data/private/` while edit pairs can contain restored real values, raw edit and final copies live in the Private Zone and redacted copies in `feedback/` feed lessons and checks. Redaction is best-effort with a zero-hit audit and mandatory human review gates before the first model call; unknown capitalized names are masked by default, and typed freeform fields are redacted by default with a per-field "send as typed" override that keeps its local mapping.

## Considered Options

- **Store raw edits in `feedback/` as the spec implies** — rejected: the Composer reads `feedback/`, so private values could return to the model.
- **Let unknown names through and rely on the audit** — rejected: a shared-app user will not read the Ground Rules, and silent egress of a typed name ends trust.
- **App-level encryption at rest** — rejected: it breaks the folder/scripts/TUI contract, backups, and recovery; the threat model is another local user or a stolen disk.

## Consequences

- Lessons derive only from redacted pairs; raw copies remain available for re-redaction later.
- The public promise is a routing guarantee plus reviewed redaction, never "fully sanitized".
- At rest, the Workspace relies on Windows account ACLs plus a BitLocker/device-encryption advisory; Workspaces inside known sync roots (OneDrive, Dropbox, etc.) are blocked unless explicitly overridden.
- Model keys (paid fallback only) go to Windows Credential Manager, never a plaintext settings file.
