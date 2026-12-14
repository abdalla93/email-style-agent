import type { SetupSnapshot } from "./types";

/** Compact sidebar indicator of the Workspace the App reopened into. */
export function WorkspaceStatus({ snapshot }: { snapshot: SetupSnapshot }) {
  if (!snapshot.setupComplete) {
    return null;
  }
  const path = snapshot.workspacePath ?? snapshot.state?.workspacePath ?? "";
  const parts = path.split(/[\\/]/).filter(Boolean);
  const name = parts.length > 0 ? parts[parts.length - 1] : path;

  return (
    <div className="workspace-status" data-testid="workspace-status">
      <p className="nav-label">Active Workspace</p>
      <p className="workspace-status-name">{name}</p>
      <p className="workspace-status-path" title={path}>
        {path}
      </p>
      <p className="workspace-status-meta">Detected OS: {snapshot.os.label}</p>
    </div>
  );
}
