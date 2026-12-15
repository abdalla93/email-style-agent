"""Smoke roundtrip tests: sqlite3/FTS5 and Workspace file roundtrip."""

from __future__ import annotations

import json
import os
import platform
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

PIPELINE_ROOT = Path(__file__).resolve().parent.parent
SCRIPTS_DIR = PIPELINE_ROOT / "scripts"
if str(SCRIPTS_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPTS_DIR))

import smoke  # noqa: E402

SMOKE_SCRIPT = SCRIPTS_DIR / "smoke.py"


def _utf8_env() -> dict[str, str]:
    env = os.environ.copy()
    env["PYTHONUTF8"] = "1"
    env["PYTHONIOENCODING"] = "utf-8"
    return env


class SmokeTests(unittest.TestCase):
    def test_fts5_roundtrip_reports_sqlite_version(self):
        version, fts5 = smoke.check_fts5()
        self.assertTrue(fts5)
        self.assertTrue(version)
        self.assertGreaterEqual(int(version.split(".")[0]), 3)

    def test_workspace_roundtrip_writes_reads_and_cleans_up(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = Path(tmp)
            self.assertTrue(smoke.workspace_roundtrip(workspace, "nonce-abc"))
            safe_dir = workspace / "data" / "safe"
            self.assertTrue(safe_dir.is_dir())
            self.assertEqual(list(safe_dir.glob(".pipeline-smoke-*")), [])

    def test_workspace_roundtrip_requires_existing_workspace(self):
        with tempfile.TemporaryDirectory() as tmp:
            missing = Path(tmp) / "does-not-exist"
            with self.assertRaises(FileNotFoundError):
                smoke.workspace_roundtrip(missing, "nonce-abc")

    def test_smoke_script_roundtrips_nonce_over_stdio(self):
        with tempfile.TemporaryDirectory() as tmp:
            result = subprocess.run(
                [sys.executable, str(SMOKE_SCRIPT), "--workspace", tmp],
                input=json.dumps({"nonce": "roundtrip-nonce-42"}),
                capture_output=True,
                text=True,
                encoding="utf-8",
                env=_utf8_env(),
                timeout=30,
            )

            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(result.stderr, "")
            lines = [line for line in result.stdout.splitlines() if line.strip()]
            self.assertEqual(len(lines), 1)
            payload = json.loads(lines[0])
            self.assertEqual(payload["status"], "ok")
            self.assertEqual(payload["nonce"], "roundtrip-nonce-42")
            self.assertEqual(payload["pythonVersion"], platform.python_version())
            self.assertTrue(payload["fts5"])
            self.assertTrue(payload["workspaceRoundtrip"])
            self.assertTrue(payload["sqliteVersion"])
            self.assertEqual(list((Path(tmp) / "data" / "safe").glob(".pipeline-smoke-*")), [])

    def test_smoke_script_failure_never_echoes_stdin_data(self):
        with tempfile.TemporaryDirectory() as tmp:
            result = subprocess.run(
                [sys.executable, str(SMOKE_SCRIPT), "--workspace", tmp],
                input="{SECRET-STDIN-DATA",
                capture_output=True,
                text=True,
                encoding="utf-8",
                env=_utf8_env(),
                timeout=30,
            )

        self.assertEqual(result.returncode, 1)
        self.assertEqual(result.stdout, "")
        self.assertRegex(
            result.stderr.strip(),
            r"^[A-Za-z_][A-Za-z0-9_]* at [^:\r\n]+:\d+$",
        )
        self.assertNotIn("SECRET-STDIN-DATA", result.stderr)


if __name__ == "__main__":
    unittest.main()
