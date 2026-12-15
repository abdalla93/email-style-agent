"""Pipeline smoke roundtrip through the embedded interpreter.

Usage:
    python scripts/smoke.py --workspace <Workspace path>

Reads a JSON request from stdin (``{"nonce": "..."}``) and prints exactly one
JSON line to stdout containing the echoed nonce, Python/SQLite versions, the
FTS5 roundtrip result, and the Workspace file roundtrip result. Only safe
fields are emitted; failures go through the shared safe-print wrapper.
"""

from __future__ import annotations

import json
import os
import platform
import sqlite3
import sys
from pathlib import Path

SCRIPTS_DIR = Path(__file__).resolve().parent
if str(SCRIPTS_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPTS_DIR))

from safe_print import run_safely, safe_print  # noqa: E402


def check_fts5() -> tuple[str, bool]:
    """Create an in-memory FTS5 table, insert a row, and match it back."""
    connection = sqlite3.connect(":memory:")
    try:
        connection.execute("CREATE VIRTUAL TABLE smoke_fts USING fts5(body)")
        connection.execute(
            "INSERT INTO smoke_fts(body) VALUES (?)",
            ("pipeline smoke roundtrip",),
        )
        row = connection.execute(
            "SELECT body FROM smoke_fts WHERE smoke_fts MATCH ?",
            ("roundtrip",),
        ).fetchone()
    finally:
        connection.close()
    if row is None or row[0] != "pipeline smoke roundtrip":
        raise RuntimeError("FTS5 roundtrip did not return the inserted row")
    return sqlite3.sqlite_version, True


def workspace_roundtrip(workspace: Path, nonce: str) -> bool:
    """Write, read back, and remove a small probe file in the Workspace."""
    if not workspace.is_dir():
        raise FileNotFoundError(str(workspace))
    safe_dir = workspace / "data" / "safe"
    safe_dir.mkdir(parents=True, exist_ok=True)
    probe = safe_dir / f".pipeline-smoke-{os.getpid()}.tmp"
    payload = {"nonce": nonce, "sqlite": sqlite3.sqlite_version}
    probe.write_text(json.dumps(payload, sort_keys=True), encoding="utf-8")
    try:
        read_back = json.loads(probe.read_text(encoding="utf-8"))
    finally:
        try:
            probe.unlink()
        except FileNotFoundError:
            pass
    if read_back != payload:
        raise RuntimeError("Workspace roundtrip did not return the written payload")
    return True


def parse_args(argv):
    args = list(sys.argv[1:] if argv is None else argv)
    workspace = None
    index = 0
    while index < len(args):
        token = args[index]
        if token == "--workspace":
            if index + 1 >= len(args):
                raise ValueError("missing workspace argument")
            workspace = args[index + 1]
            index += 2
            continue
        if token.startswith("--workspace="):
            workspace = token.split("=", 1)[1]
            index += 1
            continue
        raise ValueError("unknown argument")
    if not workspace:
        raise ValueError("workspace argument is required")
    return workspace


def main(argv) -> int:
    workspace = Path(parse_args(argv))
    raw_request = sys.stdin.read()
    request = json.loads(raw_request)
    if not isinstance(request, dict):
        raise ValueError("request must be a JSON object")
    nonce = str(request.get("nonce", ""))

    sqlite_version, fts5 = check_fts5()
    workspace_ok = workspace_roundtrip(workspace, nonce)

    result = {
        "status": "ok",
        "nonce": nonce,
        "pythonVersion": platform.python_version(),
        "sqliteVersion": sqlite_version,
        "fts5": fts5,
        "workspaceRoundtrip": workspace_ok,
    }
    safe_print(json.dumps(result, ensure_ascii=False, sort_keys=True))
    return 0


if __name__ == "__main__":
    raise SystemExit(run_safely(main))
