"""Synthetic-fixture tests for typed Draft Request context redaction (ticket 14)."""

from __future__ import annotations

import json
import tempfile
import unittest
from pathlib import Path

from stage2_helpers import (
    make_workspace,
    parse_json_output,
    run_script,
    write_identity_sources,
)

import redact_field as redact_field_lib


class RedactFieldTests(unittest.TestCase):
    def test_redacts_typed_context_keeps_private_mapping_and_no_raw_output(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp))
            write_identity_sources(workspace, display_names=["Mira Hanna"])
            raw = (
                "Tell Karim Zylophone the invoice 5000 EGP is due 12 March 2026 "
                "and email karim.private@example.org or call +20 10 9999 8888."
            )
            input_path = Path(tmp) / "request.json"
            input_path.write_text(json.dumps({"text": raw}), encoding="utf-8")
            proc = run_script(
                "redact_field.py",
                "--workspace",
                str(workspace),
                "--input-file",
                str(input_path),
            )
            self.assertEqual(proc.returncode, 0, proc.stderr)
            output = parse_json_output(proc)
            self.assertEqual(output["status"], "ok")
            self.assertEqual(output["audit"]["hits"], 0)
            redacted = output["redacted"]
            for sentinel in [
                "Karim",
                "Zylophone",
                "5000",
                "12 March 2026",
                "karim.private@example.org",
                "+20 10 9999 8888",
            ]:
                self.assertNotIn(sentinel, redacted)
                self.assertNotIn(sentinel, proc.stdout)
                self.assertNotIn(sentinel, proc.stderr)
            for token in ["<PERSON_1>", "<AMOUNT_1>", "<DATE_1>", "<EMAIL_1>", "<PHONE_1>"]:
                self.assertIn(token, redacted)
                self.assertIn(token, output["placeholders"])
            map_path = workspace / "data/private/maps/placeholder_map.json"
            self.assertTrue(map_path.is_file())
            payload = json.loads(map_path.read_text(encoding="utf-8"))
            reals = json.dumps(payload["placeholders"], ensure_ascii=False)
            self.assertIn("Zylophone", reals)
            self.assertIn("karim.private@example.org", reals)
            # The Safe Zone must not contain the raw values.
            safe_text = (workspace / "data/safe").rglob("*")
            for path in safe_text:
                if path.is_file():
                    self.assertNotIn("Zylophone", path.read_text(encoding="utf-8", errors="ignore"))

    def test_in_process_redaction_is_stable_with_existing_map_and_errors_are_safe(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp))
            first = redact_field_lib.redact_field(
                workspace, "Send 5000 EGP to karim.private@example.org"
            )
            second = redact_field_lib.redact_field(
                workspace, "Reminder about 5000 EGP for karim.private@example.org"
            )
            self.assertEqual(first["status"], "ok")
            self.assertEqual(second["status"], "ok")
            self.assertIn("<AMOUNT_1>", first["redacted"])
            self.assertIn("<AMOUNT_1>", second["redacted"])
            self.assertIn("<EMAIL_1>", second["redacted"])
            missing = redact_field_lib.redact_field(Path(tmp) / "Nope", "hello")
            self.assertEqual(missing["code"], "workspace_missing")
            empty = redact_field_lib.redact_field(workspace, "   ")
            self.assertEqual(empty["code"], "empty_text")
            bad = run_script("redact_field.py", "--workspace", str(workspace), "--nope")
            self.assertEqual(bad.returncode, 1)
            self.assertRegex(bad.stderr.strip(), r"^ValueError at redact_field\.py:\d+$")


if __name__ == "__main__":
    unittest.main()
