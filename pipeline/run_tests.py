"""Stdlib test runner for the Python pipeline.

Usage:
    python run_tests.py [--workspace <Workspace path>] [--tests-dir <dir>]

Runs every ``test_*.py`` under ``pipeline/tests`` and prints only safe output:
one status line per test id (counts/ids only, never failure message text) and
a final machine-readable line::

    PIPELINE_RESULT {"passed": 5, "failed": 0, ...}

Failures never print tracebacks, exception messages, or test data. The runner
exits 0 only when at least one test ran and none failed.
"""

from __future__ import annotations

import json
import os
import sys
import unittest
from pathlib import Path

PIPELINE_ROOT = Path(__file__).resolve().parent
SCRIPTS_DIR = PIPELINE_ROOT / "scripts"
if str(SCRIPTS_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPTS_DIR))

from safe_print import run_safely, safe_print  # noqa: E402

RESULT_PREFIX = "PIPELINE_RESULT "


class SafeTestResult(unittest.TestResult):
    """Collect per-test outcomes without storing or printing tracebacks."""

    def __init__(self) -> None:
        super().__init__()
        self.records: list[tuple[str, str]] = []

    def _record(self, test, status: str) -> None:
        self.records.append((test.id(), status))

    def addSuccess(self, test) -> None:
        self._record(test, "passed")

    def addFailure(self, test, err) -> None:
        self._record(test, "failed")

    def addError(self, test, err) -> None:
        self._record(test, "failed")

    def addSkip(self, test, reason) -> None:
        self._record(test, "skipped")

    def addExpectedFailure(self, test, err) -> None:
        self._record(test, "passed")

    def addUnexpectedSuccess(self, test) -> None:
        self._record(test, "failed")

    def addSubTest(self, test, subtest, err) -> None:
        if err is not None:
            self._record(subtest, "failed")


def parse_args(argv) -> tuple[str | None, Path]:
    args = list(sys.argv[1:] if argv is None else argv)
    workspace = None
    tests_dir = PIPELINE_ROOT / "tests"
    index = 0
    while index < len(args):
        token = args[index]
        if token == "--workspace" and index + 1 < len(args):
            workspace = args[index + 1]
            index += 2
            continue
        if token.startswith("--workspace="):
            workspace = token.split("=", 1)[1]
            index += 1
            continue
        if token == "--tests-dir" and index + 1 < len(args):
            tests_dir = Path(args[index + 1])
            index += 2
            continue
        if token.startswith("--tests-dir="):
            tests_dir = Path(token.split("=", 1)[1])
            index += 1
            continue
        raise ValueError("unknown argument")
    return workspace, tests_dir


def discover_tests(tests_dir: Path) -> unittest.TestSuite:
    loader = unittest.TestLoader()
    return loader.discover(
        str(tests_dir),
        pattern="test_*.py",
        top_level_dir=str(tests_dir),
    )


def summarize(records: list[tuple[str, str]]) -> dict:
    passed = sum(1 for _, status in records if status == "passed")
    failed = sum(1 for _, status in records if status == "failed")
    skipped = sum(1 for _, status in records if status == "skipped")
    return {
        "schema": 1,
        "passed": passed,
        "failed": failed,
        "skipped": skipped,
        "total": len(records),
        "tests": [{"id": test_id, "status": status} for test_id, status in records],
    }


def main(argv) -> int:
    workspace, tests_dir = parse_args(argv)
    if workspace:
        os.environ["PIPELINE_WORKSPACE"] = workspace
    if not tests_dir.is_dir():
        raise FileNotFoundError(str(tests_dir))

    suite = discover_tests(tests_dir)
    result = SafeTestResult()
    suite.run(result)

    for test_id, status in result.records:
        safe_print(f"{status.upper()} {test_id}")

    summary = summarize(result.records)
    safe_print(RESULT_PREFIX + json.dumps(summary, ensure_ascii=False, sort_keys=True))

    if summary["failed"] > 0 or summary["total"] == 0:
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(run_safely(main))
