"""No-leak contract tests for the shared safe_print helper.

Ground Rule 3: script failures print only the error class, file and line
number -- never the exception message or private data.
"""

from __future__ import annotations

import contextlib
import io
import re
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

PIPELINE_ROOT = Path(__file__).resolve().parent.parent
SCRIPTS_DIR = PIPELINE_ROOT / "scripts"
if str(SCRIPTS_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPTS_DIR))

import safe_print  # noqa: E402


class SafePrintTests(unittest.TestCase):
    def test_safe_print_writes_counts_ids_and_paths(self):
        out = io.StringIO()
        safe_print.safe_print("passed", 3, Path("data") / "safe" / "stats", file=out)
        self.assertEqual(out.getvalue(), f"passed 3 {Path('data') / 'safe' / 'stats'}\n")

    def test_safe_print_escapes_terminal_control_characters(self):
        out = io.StringIO()
        safe_print.safe_print("ok\x07\x1b[31m", file=out)
        self.assertEqual(out.getvalue(), "ok\\x07\\x1b[31m\n")

    def test_run_safely_returns_zero_and_forwards_argv_on_success(self):
        seen: list[list[str]] = []

        def main(argv):
            seen.append(list(argv or []))
            safe_print.safe_print("done")
            return None

        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            code = safe_print.run_safely(main, ["--lang", "en"])

        self.assertEqual(code, 0)
        self.assertEqual(seen, [["--lang", "en"]])
        self.assertEqual(out.getvalue(), "done\n")

    def test_run_safely_passes_through_integer_exit_codes(self):
        self.assertEqual(safe_print.run_safely(lambda argv: 4), 4)

    def test_run_safely_prints_only_class_file_and_line_on_failure(self):
        secret = "SECRET-PRIVATE-VALUE user@example.com 5000"
        mark = "inner"

        def main(argv):
            raise ValueError(secret)

        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            code = safe_print.run_safely(main)

        self.assertEqual(code, 1)
        self.assertEqual(out.getvalue(), "")
        line = err.getvalue().strip()
        self.assertRegex(line, r"^ValueError at test_safe_print\.py:\d+$")
        self.assertNotIn(secret, line)
        self.assertNotIn("SECRET-PRIVATE-VALUE", line)
        self.assertNotIn("user@example.com", line)
        self.assertNotIn("invalid literal", line)
        self.assertTrue(mark)  # keep the failure path local to this test module

    def test_run_safely_never_prints_chained_exception_messages(self):
        def main(argv):
            try:
                raise KeyError("INNER-SECRET-TOKEN")
            except KeyError as exc:
                raise RuntimeError("OUTER-SECRET-TOKEN") from exc

        err = io.StringIO()
        with contextlib.redirect_stderr(err):
            code = safe_print.run_safely(main)

        self.assertEqual(code, 1)
        self.assertRegex(err.getvalue().strip(), r"^RuntimeError at test_safe_print\.py:\d+$")
        self.assertNotIn("INNER-SECRET-TOKEN", err.getvalue())
        self.assertNotIn("OUTER-SECRET-TOKEN", err.getvalue())

    def test_run_safely_never_prints_string_system_exit_messages(self):
        def main(argv):
            raise SystemExit("SECRET-EXIT-TEXT")

        err = io.StringIO()
        with contextlib.redirect_stderr(err):
            code = safe_print.run_safely(main)

        self.assertEqual(code, 1)
        self.assertRegex(err.getvalue().strip(), r"^SystemExit at test_safe_print\.py:\d+$")
        self.assertNotIn("SECRET-EXIT-TEXT", err.getvalue())

    def test_run_safely_keeps_integer_system_exit_codes_silent(self):
        def main(argv):
            raise SystemExit(3)

        err = io.StringIO()
        with contextlib.redirect_stderr(err):
            code = safe_print.run_safely(main)

        self.assertEqual(code, 3)
        self.assertEqual(err.getvalue(), "")

    def test_entry_point_subprocess_leaks_no_private_data(self):
        script_lines = [
            "import sys",
            f"sys.path.insert(0, {str(SCRIPTS_DIR)!r})",
            "from safe_print import run_safely",
            "def main(argv):",
            "    secret = 'sk-SECRET-12345 user@example.com'",
            "    raise ValueError(secret)",
            "if __name__ == '__main__':",
            "    raise SystemExit(run_safely(main))",
        ]
        with tempfile.TemporaryDirectory() as tmp:
            script = Path(tmp) / "leaky_script.py"
            script.write_text("\n".join(script_lines) + "\n", encoding="utf-8")
            result = subprocess.run(
                [sys.executable, str(script)],
                capture_output=True,
                text=True,
                encoding="utf-8",
                timeout=30,
            )

        self.assertEqual(result.returncode, 1)
        self.assertEqual(result.stdout, "")
        self.assertEqual(result.stderr.strip(), "ValueError at leaky_script.py:6")
        self.assertNotIn("sk-SECRET-12345", result.stderr)
        self.assertNotIn("user@example.com", result.stderr)

    def test_format_failure_shape_never_includes_message(self):
        try:
            raise ValueError("PRIVATE-AMOUNT-999")
        except ValueError as exc:
            text = safe_print.format_failure(exc)
        self.assertRegex(text, re.compile(r"^ValueError at test_safe_print\.py:\d+$"))
        self.assertNotIn("PRIVATE-AMOUNT-999", text)


if __name__ == "__main__":
    unittest.main()
