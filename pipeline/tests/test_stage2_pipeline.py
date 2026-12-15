"""End-to-end synthetic-fixture tests for the Stage 2 pilot pipeline."""

from __future__ import annotations

import json
import re
import tempfile
import unittest
from pathlib import Path

from stage2_helpers import (
    copy_stage2_fixtures,
    make_workspace,
    parse_json_output,
    read_jsonl,
    run_script,
    write_eml,
)

import run_pilot as pilot_module  # noqa: E402


RAW_SECRETS = [
    "SyntheticPass-9988",
    "friend@example.net",
    "mira@example.com",
    "mira.ar@example.org",
    "khaled@example.net",
    "Acme Corporation",
    "Tarek",
    "خالد",
    "5,000",
    "12 March 2026",
    "+20 10 1234 5678",
    "010 9876 5432",
    "٠١٠١٢٣٤٥٦٧٨",
    "HIDDEN-TEXT-SENTINEL",
    "HIDDEN-COMMENT-SENTINEL",
]


class PilotEndToEndTests(unittest.TestCase):
    def test_pilot_report_aggregates_samples_and_zero_hit_audit(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp))
            copy_stage2_fixtures(workspace)
            result = run_script(
                "run_pilot.py",
                "--workspace",
                str(workspace),
                "--limit",
                "50",
                "--seed",
                "42",
            )
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(result.stderr, "")
            report = parse_json_output(result)
            self.assertEqual(report["status"], "ok")
            self.assertEqual(report["selected"], 12)
            self.assertEqual(report["kept"], 5)
            self.assertEqual(report["injectionFlagged"], 1)
            self.assertEqual(
                report["languageCounts"], {"en": 3, "ar": 1, "mixed": 1}
            )
            self.assertEqual(
                report["dateRange"], {"from": "2026-01-05", "to": "2026-02-12"}
            )
            self.assertEqual(
                report["dropReasons"],
                {
                    "auto_reply": 1,
                    "bounce": 1,
                    "calendar": 1,
                    "duplicate": 1,
                    "injection_flagged": 1,
                    "out_of_office": 1,
                    "too_short": 1,
                },
            )
            self.assertEqual(report["audit"]["hits"], 0)
            for category, count in report["audit"]["categories"].items():
                self.assertEqual(count, 0, category)
            self.assertEqual(len(report["samples"]), 5)
            for sample in report["samples"]:
                self.assertTrue(
                    {"id", "language", "subject", "greeting", "body", "signoff", "incomingText"}
                    .issubset(sample.keys())
                )
                sample_text = json.dumps(sample, ensure_ascii=False)
                for secret in RAW_SECRETS:
                    self.assertNotIn(secret, sample_text)
            serialized = json.dumps(report, ensure_ascii=False)
            for secret in RAW_SECRETS:
                self.assertNotIn(secret, serialized)
                self.assertNotIn(secret, result.stdout + result.stderr)
            self.assertRegex(serialized, r"<PERSON_\d+>")
            self.assertRegex(serialized, r"<ME>")
            self.assertRegex(serialized, r"<EMAIL_\d+>")

            workspace_paths = [
                "data/private/parsed_raw.jsonl",
                "data/safe/emails_redacted.jsonl",
                "data/safe/stats/pilot_report.json",
                "data/private/review/side_by_side.html",
                "data/private/review/unredacted_candidates.txt",
                "data/private/maps/names.txt",
                "data/private/maps/my_names.txt",
                "data/private/maps/placeholder_map.json",
            ]
            for relative in workspace_paths:
                self.assertTrue((workspace / relative).is_file(), relative)
            saved_report = json.loads(
                (workspace / "data" / "safe" / "stats" / "pilot_report.json").read_text(
                    encoding="utf-8"
                )
            )
            self.assertEqual(saved_report["kept"], 5)
            for secret in RAW_SECRETS:
                self.assertNotIn(secret, json.dumps(saved_report, ensure_ascii=False))

            # Private review artifacts hold raw values only in the Private Zone.
            side = (workspace / "data" / "private" / "review" / "side_by_side.html").read_text(
                encoding="utf-8"
            )
            self.assertIn("Dear Friend One", side)
            self.assertIn("&lt;PERSON_", side)
            self.assertIn("SyntheticPass-9988", side)
            candidates = (
                workspace / "data" / "private" / "review" / "unredacted_candidates.txt"
            ).read_text(encoding="utf-8")
            self.assertIn("Tarek", candidates)

    def test_pilot_samples_max_ten_and_limit_selects_fifty_random_emails(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp))
            for index in range(60):
                day = 1 + (index % 25)
                content = (
                    "From: Mira Hanna <mira@example.com>\n"
                    f"To: Friend One <friend@example.net>\n"
                    f"Date: Mon, {day:02d} Jan 2026 {8 + (index % 10):02d}:00:00 +0000\n"
                    f"Message-ID: <bulk-{index:03d}@example.com>\n"
                    f"Subject: Synthetic bulk note {index:03d}\n"
                    "MIME-Version: 1.0\n"
                    'Content-Type: text/plain; charset="utf-8"\n\n'
                    f"Hello Friend One,\n\nThis synthetic bulk message number {index:03d} has "
                    "plenty of ordinary words so that it passes the minimum content length rule.\n\n"
                    "Best,\nMira Hanna\n"
                )
                write_eml(workspace, f"msg-{index:04d}.eml", content)
            first = run_script(
                "run_pilot.py",
                "--workspace",
                str(workspace),
                "--limit",
                "50",
                "--seed",
                "1234",
            )
            self.assertEqual(first.returncode, 0, first.stderr)
            report = parse_json_output(first)
            self.assertEqual(report["selected"], 50)
            self.assertEqual(report["kept"], 50)
            self.assertEqual(len(report["samples"]), 10)
            self.assertEqual(report["languageCounts"], {"en": 50, "ar": 0, "mixed": 0})

            files_a, seed_a = pilot_module.select_eml_files(workspace, limit=50, seed=1234)
            files_b, seed_b = pilot_module.select_eml_files(workspace, limit=50, seed=5678)
            self.assertEqual(len(files_a), 50)
            self.assertEqual(len(files_b), 50)
            self.assertEqual(seed_a, 1234)
            self.assertEqual(seed_b, 5678)
            self.assertNotEqual(
                sorted(p.name for p in files_a), sorted(p.name for p in files_b)
            )
            again_a, _ = pilot_module.select_eml_files(workspace, limit=50, seed=1234)
            self.assertEqual(
                [str(p) for p in files_a], [str(p) for p in again_a]
            )
            all_files, _ = pilot_module.select_eml_files(workspace, limit=None, seed=1)
            self.assertEqual(len(all_files), 60)

    def test_pilot_error_states_are_clear_and_do_not_leak(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp))
            no_mail = run_script(
                "run_pilot.py", "--workspace", str(workspace), "--limit", "50"
            )
            self.assertEqual(no_mail.returncode, 1)
            self.assertEqual(no_mail.stderr, "")
            self.assertEqual(
                parse_json_output(no_mail),
                {"status": "error", "code": "no_emails"},
            )

            missing = run_script(
                "run_pilot.py",
                "--workspace",
                str(Path(tmp) / "does-not-exist"),
                "--limit",
                "50",
            )
            self.assertEqual(missing.returncode, 1)
            self.assertEqual(missing.stderr, "")
            self.assertEqual(
                parse_json_output(missing),
                {"status": "error", "code": "workspace_missing"},
            )

            copy_stage2_fixtures(workspace)
            leak_text = "residual-leak@example.com on 2026-03-12"
            (workspace / "data" / "safe" / "stray-leak.txt").write_text(
                leak_text, encoding="utf-8"
            )
            audit_fail = run_script(
                "run_pilot.py",
                "--workspace",
                str(workspace),
                "--limit",
                "50",
                "--seed",
                "7",
            )
            self.assertEqual(audit_fail.returncode, 1)
            self.assertEqual(audit_fail.stderr, "")
            payload = parse_json_output(audit_fail)
            self.assertEqual(payload["status"], "error")
            self.assertEqual(payload["code"], "audit_hits")
            self.assertGreater(payload["audit"]["hits"], 0)
            combined = audit_fail.stdout + audit_fail.stderr
            self.assertNotIn("residual-leak@example.com", combined)
            self.assertNotIn("2026-03-12", combined)

    def test_scripts_fail_with_only_class_file_and_line(self):
        for script_name in [
            "parse.py",
            "injection_scan.py",
            "redact.py",
            "redact_audit.py",
            "run_pilot.py",
        ]:
            result = run_script(script_name, "--definitely-unknown-argument")
            self.assertEqual(result.returncode, 1, script_name)
            self.assertEqual(result.stdout, "", script_name)
            self.assertRegex(
                result.stderr.strip(),
                rf"^ValueError at {re.escape(script_name)}:\d+$",
                script_name,
            )

    def test_redact_refuses_missing_parsed_file_and_audit_missing_workspace_safely(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp))
            redact_result = run_script("redact.py", "--workspace", str(workspace))
            self.assertEqual(redact_result.returncode, 1)
            self.assertEqual(redact_result.stderr, "")
            self.assertEqual(
                parse_json_output(redact_result),
                {"status": "error", "code": "parsed_missing"},
            )
            audit_result = run_script(
                "redact_audit.py", "--workspace", str(Path(tmp) / "missing-workspace")
            )
            self.assertEqual(audit_result.returncode, 1)
            self.assertEqual(audit_result.stderr, "")
            self.assertEqual(
                parse_json_output(audit_result),
                {"status": "error", "code": "workspace_missing"},
            )


if __name__ == "__main__":
    unittest.main()
