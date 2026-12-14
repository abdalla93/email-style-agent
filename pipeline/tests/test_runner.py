"""Tests for the stdlib pipeline test runner and its safe result contract."""

from __future__ import annotations

import json
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

PIPELINE_ROOT = Path(__file__).resolve().parent.parent
RUNNER = PIPELINE_ROOT / "run_tests.py"
RESULT_PREFIX = "PIPELINE_RESULT "


def _utf8_env() -> dict[str, str]:
    env = os.environ.copy()
    env["PYTHONUTF8"] = "1"
    env["PYTHONIOENCODING"] = "utf-8"
    return env


def _run_runner(tests_dir: Path) -> tuple[subprocess.CompletedProcess[str], dict | None]:
    result = subprocess.run(
        [sys.executable, str(RUNNER), "--tests-dir", str(tests_dir)],
        capture_output=True,
        text=True,
        encoding="utf-8",
        env=_utf8_env(),
        timeout=60,
    )
    payload = None
    for line in result.stdout.splitlines():
        if line.startswith(RESULT_PREFIX):
            payload = json.loads(line[len(RESULT_PREFIX) :])
    return result, payload


class RunnerTests(unittest.TestCase):
    def test_runner_reports_counts_and_exit_status_for_mixed_results(self):
        with tempfile.TemporaryDirectory() as tmp:
            tests_dir = Path(tmp)
            (tests_dir / "test_good.py").write_text(
                "import unittest\n"
                "class GoodTests(unittest.TestCase):\n"
                "    def test_ok(self):\n"
                "        self.assertEqual(1 + 1, 2)\n"
                "    @unittest.skip('later')\n"
                "    def test_skipped(self):\n"
                "        self.fail('never runs')\n",
                encoding="utf-8",
            )
            (tests_dir / "test_bad.py").write_text(
                "import unittest\n"
                "class BadTests(unittest.TestCase):\n"
                "    def test_failure(self):\n"
                "        self.fail('PRIVATE-FAILURE-TEXT user@example.com')\n",
                encoding="utf-8",
            )
            result, payload = _run_runner(tests_dir)

        self.assertEqual(result.returncode, 1)
        self.assertIsNotNone(payload)
        assert payload is not None
        self.assertEqual(payload["passed"], 1)
        self.assertEqual(payload["failed"], 1)
        self.assertEqual(payload["skipped"], 1)
        self.assertEqual(payload["total"], 3)
        statuses = {entry["id"]: entry["status"] for entry in payload["tests"]}
        self.assertEqual(statuses["test_bad.BadTests.test_failure"], "failed")
        self.assertEqual(statuses["test_good.GoodTests.test_ok"], "passed")
        self.assertEqual(statuses["test_good.GoodTests.test_skipped"], "skipped")
        combined = result.stdout + result.stderr
        self.assertNotIn("PRIVATE-FAILURE-TEXT", combined)
        self.assertNotIn("user@example.com", combined)

    def test_runner_exits_zero_when_all_tests_pass(self):
        with tempfile.TemporaryDirectory() as tmp:
            tests_dir = Path(tmp)
            (tests_dir / "test_only.py").write_text(
                "import unittest\n"
                "class OnlyTests(unittest.TestCase):\n"
                "    def test_ok(self):\n"
                "        self.assertTrue(True)\n",
                encoding="utf-8",
            )
            result, payload = _run_runner(tests_dir)

        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIsNotNone(payload)
        assert payload is not None
        self.assertEqual(payload["passed"], 1)
        self.assertEqual(payload["failed"], 0)
        self.assertEqual(payload["total"], 1)


if __name__ == "__main__":
    unittest.main()
