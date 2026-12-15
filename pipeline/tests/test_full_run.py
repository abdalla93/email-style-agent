"""Synthetic-fixture tests for the Stage 2 full run, seeded holdout, and review re-run."""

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

import redact_audit as audit_module  # noqa: E402
import run_full as full_module  # noqa: E402


RAW_SECRETS = [
    "SyntheticPass-9988",
    "friend@example.net",
    "mira@example.com",
    "khaled@example.net",
    "Acme Corporation",
    "Tarek",
    "خالد",
    "5,000",
    "12 March 2026",
    "+20 10 1234 5678",
    "010 9876 5432",
    "HIDDEN-TEXT-SENTINEL",
    "HIDDEN-COMMENT-SENTINEL",
]


def _run_full(workspace: Path, *extra: str):
    return run_script("run_full.py", "--workspace", str(workspace), *extra)


def _safe_text(workspace: Path) -> str:
    safe_dir = workspace / "data" / "safe"
    chunks: list[str] = []
    for path in sorted(safe_dir.rglob("*")):
        if path.is_file():
            chunks.append(path.read_text(encoding="utf-8"))
    return "\n".join(chunks)


class FullRunTests(unittest.TestCase):
    def test_full_run_writes_seeded_holdout_and_zero_hit_audit_on_both_datasets(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp))
            copy_stage2_fixtures(workspace)
            result = _run_full(workspace, "--seed", "42")
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(result.stderr, "")
            report = parse_json_output(result)
            self.assertEqual(report["status"], "ok")
            self.assertEqual(report["seed"], 42)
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

            total_threads = report["totalThreads"]
            holdout_threads = report["holdoutThreads"]
            self.assertGreaterEqual(total_threads, 2)
            self.assertGreaterEqual(holdout_threads, 1)
            self.assertLess(holdout_threads, total_threads)
            self.assertEqual(
                report["learningEmails"] + report["holdoutEmails"], report["kept"]
            )
            self.assertGreaterEqual(report["holdoutEmails"], 1)
            self.assertGreaterEqual(report["learningEmails"], 1)
            self.assertEqual(
                report["learningThreads"] + report["holdoutThreads"],
                report["totalThreads"],
            )

            learning = read_jsonl(workspace / "data" / "safe" / "emails_redacted.jsonl")
            holdout = read_jsonl(
                workspace / "data" / "safe" / "holdout_redacted.jsonl"
            )
            self.assertEqual(len(learning), report["learningEmails"])
            self.assertEqual(len(holdout), report["holdoutEmails"])
            self.assertEqual(len(learning) + len(holdout), 5)
            learning_ids = {row["id"] for row in learning}
            holdout_ids = {row["id"] for row in holdout}
            self.assertFalse(learning_ids & holdout_ids)
            learning_threads = {row["thread_id"] for row in learning}
            holdout_thread_ids = {row["thread_id"] for row in holdout}
            self.assertFalse(learning_threads & holdout_thread_ids)
            self.assertEqual(len(holdout_thread_ids), holdout_threads)

            raw_holdout = read_jsonl(
                workspace / "data" / "private" / "holdout_raw.jsonl"
            )
            self.assertEqual({row["id"] for row in raw_holdout}, holdout_ids)
            parsed_raw = read_jsonl(
                workspace / "data" / "private" / "parsed_raw.jsonl"
            )
            self.assertEqual(len(parsed_raw), 5)
            self.assertTrue(
                holdout_ids.issubset({row["id"] for row in parsed_raw})
            )

            saved_report = json.loads(
                (
                    workspace / "data" / "safe" / "stats" / "full_run_report.json"
                ).read_text(encoding="utf-8")
            )
            self.assertEqual(saved_report["seed"], 42)
            self.assertEqual(saved_report["holdoutEmails"], report["holdoutEmails"])
            self.assertEqual(saved_report["audit"]["hits"], 0)
            self.assertEqual(
                saved_report["redaction"]["candidates"],
                report["redaction"]["candidates"],
            )

            # Audit result metadata is persisted for the in-app checkpoint.
            audit_state = json.loads(
                (
                    workspace / "data" / "private" / "review" / "audit_result.json"
                ).read_text(encoding="utf-8")
            )
            self.assertEqual(audit_state["hits"], 0)
            for category, count in audit_state["categories"].items():
                self.assertEqual(count, 0, category)

            # Standalone audit over the workspace must also stay at 0 hits and scan
            # both datasets.
            audit_result = run_script(
                "redact_audit.py", "--workspace", str(workspace)
            )
            self.assertEqual(audit_result.returncode, 0, audit_result.stderr)
            audit_payload = parse_json_output(audit_result)
            self.assertEqual(audit_payload["hits"], 0)
            self.assertGreaterEqual(audit_payload["scannedFiles"], 2)

            # Private side-by-side includes holdout records too.
            side = (
                workspace / "data" / "private" / "review" / "side_by_side.html"
            ).read_text(encoding="utf-8")
            for record in holdout:
                self.assertIn(record["id"], side)

            # No raw values in the Safe Zone, CLI output, or saved report.
            safe_text = _safe_text(workspace)
            combined = result.stdout + result.stderr
            saved_report_text = json.dumps(saved_report, ensure_ascii=False)
            for secret in RAW_SECRETS:
                self.assertNotIn(secret, safe_text)
                self.assertNotIn(secret, combined)
                self.assertNotIn(secret, saved_report_text)
            self.assertRegex(safe_text, r"<PERSON_\d+>")
            self.assertRegex(safe_text, r"<ME>")

    def test_repeated_runs_with_same_seed_produce_identical_holdout_and_placeholders(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp))
            copy_stage2_fixtures(workspace)
            first = _run_full(workspace, "--seed", "77")
            self.assertEqual(first.returncode, 0, first.stderr)
            first_report = parse_json_output(first)
            first_holdout = read_jsonl(
                workspace / "data" / "safe" / "holdout_redacted.jsonl"
            )
            first_learning = read_jsonl(
                workspace / "data" / "safe" / "emails_redacted.jsonl"
            )
            first_map = json.loads(
                (
                    workspace / "data" / "private" / "maps" / "placeholder_map.json"
                ).read_text(encoding="utf-8")
            )

            second = _run_full(workspace, "--seed", "77")
            self.assertEqual(second.returncode, 0, second.stderr)
            second_report = parse_json_output(second)
            second_holdout = read_jsonl(
                workspace / "data" / "safe" / "holdout_redacted.jsonl"
            )
            second_learning = read_jsonl(
                workspace / "data" / "safe" / "emails_redacted.jsonl"
            )
            second_map = json.loads(
                (
                    workspace / "data" / "private" / "maps" / "placeholder_map.json"
                ).read_text(encoding="utf-8")
            )
            self.assertEqual(
                [row["id"] for row in first_holdout],
                [row["id"] for row in second_holdout],
            )
            self.assertEqual(
                [row["id"] for row in first_learning],
                [row["id"] for row in second_learning],
            )
            self.assertEqual(first_holdout, second_holdout)
            self.assertEqual(first_learning, second_learning)
            self.assertEqual(first_map, second_map)
            self.assertEqual(
                first_report["holdoutEmails"], second_report["holdoutEmails"]
            )
            self.assertEqual(
                first_report["holdoutThreads"], second_report["holdoutThreads"]
            )

    def test_different_seeds_choose_a_different_holdout_split(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp))
            for index in range(24):
                day = 1 + (index % 25)
                content = (
                    "From: Mira Hanna <mira@example.com>\n"
                    "To: Friend One <friend@example.net>\n"
                    f"Date: Mon, {day:02d} Jan 2026 {8 + (index % 10):02d}:00:00 +0000\n"
                    f"Message-ID: <holdout-split-{index:03d}@example.com>\n"
                    f"Subject: Synthetic holdout topic {index:03d}\n"
                    "MIME-Version: 1.0\n"
                    'Content-Type: text/plain; charset="utf-8"\n\n'
                    "Hello Friend One,\n\n"
                    f"This synthetic message number {index:03d} has plenty of ordinary "
                    "words so that it passes the minimum content length rule.\n\n"
                    "Best,\nMira Hanna\n"
                )
                write_eml(workspace, f"msg-{index:04d}.eml", content)

            first = _run_full(workspace, "--seed", "1")
            self.assertEqual(first.returncode, 0, first.stderr)
            report_a = parse_json_output(first)
            self.assertEqual(report_a["kept"], 24)
            self.assertEqual(report_a["totalThreads"], 24)
            self.assertEqual(report_a["holdoutThreads"], 2)
            self.assertEqual(report_a["holdoutEmails"], 2)
            holdout_a = {
                row["id"]
                for row in read_jsonl(
                    workspace / "data" / "safe" / "holdout_redacted.jsonl"
                )
            }
            learning_a = {
                row["id"]
                for row in read_jsonl(
                    workspace / "data" / "safe" / "emails_redacted.jsonl"
                )
            }

            second = _run_full(workspace, "--seed", "2")
            self.assertEqual(second.returncode, 0, second.stderr)
            report_b = parse_json_output(second)
            holdout_b = {
                row["id"]
                for row in read_jsonl(
                    workspace / "data" / "safe" / "holdout_redacted.jsonl"
                )
            }
            self.assertEqual(report_b["holdoutThreads"], 2)
            self.assertNotEqual(holdout_a, holdout_b)
            self.assertEqual(
                holdout_a | learning_a,
                set(row["id"] for row in read_jsonl(workspace / "data" / "private" / "parsed_raw.jsonl")),
            )

    def test_adding_name_to_map_and_rerunning_full_run_clears_candidate_and_keeps_placeholder(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp))
            copy_stage2_fixtures(workspace)
            first = _run_full(workspace, "--seed", "42")
            self.assertEqual(first.returncode, 0, first.stderr)
            report_before = parse_json_output(first)
            candidates_path = (
                workspace / "data" / "private" / "review" / "unredacted_candidates.txt"
            )
            candidates_before = candidates_path.read_text(encoding="utf-8")
            self.assertIn("Tarek", candidates_before)
            self.assertIn("Tarek", candidates_path.read_text(encoding="utf-8"))
            map_path = (
                workspace / "data" / "private" / "maps" / "placeholder_map.json"
            )
            map_before = json.loads(map_path.read_text(encoding="utf-8"))
            tarek_placeholders = [
                placeholder
                for placeholder, entry in map_before["placeholders"].items()
                if entry.get("kind") == "person" and entry.get("real") == "Tarek"
            ]
            self.assertEqual(len(tarek_placeholders), 1)
            placeholder = tarek_placeholders[0]
            holdout_before = read_jsonl(
                workspace / "data" / "safe" / "holdout_redacted.jsonl"
            )
            learning_before = read_jsonl(
                workspace / "data" / "safe" / "emails_redacted.jsonl"
            )
            before_text = json.dumps(learning_before + holdout_before, ensure_ascii=False)
            self.assertIn(placeholder, before_text)

            names_path = workspace / "data" / "private" / "maps" / "names.txt"
            names_path.write_text(
                names_path.read_text(encoding="utf-8") + "\nTarek\n", encoding="utf-8"
            )
            second = _run_full(workspace, "--seed", "42")
            self.assertEqual(second.returncode, 0, second.stderr)
            report_after = parse_json_output(second)
            candidates_after = candidates_path.read_text(encoding="utf-8")
            self.assertNotIn("Tarek", candidates_after)
            self.assertNotIn("Tarek", report_after["audit"]["categories"])
            self.assertLess(
                report_after["redaction"]["candidates"],
                report_before["redaction"]["candidates"],
            )
            self.assertEqual(report_after["audit"]["hits"], 0)

            map_after = json.loads(map_path.read_text(encoding="utf-8"))
            self.assertEqual(map_after["placeholders"][placeholder]["real"], "Tarek")
            self.assertEqual(
                [
                    key
                    for key, entry in map_after["placeholders"].items()
                    if entry.get("kind") == "person" and entry.get("real") == "Tarek"
                ],
                [placeholder],
            )
            holdout_after = read_jsonl(
                workspace / "data" / "safe" / "holdout_redacted.jsonl"
            )
            learning_after = read_jsonl(
                workspace / "data" / "safe" / "emails_redacted.jsonl"
            )
            self.assertEqual(
                [row["id"] for row in holdout_before],
                [row["id"] for row in holdout_after],
            )
            after_text = json.dumps(learning_after + holdout_after, ensure_ascii=False)
            self.assertIn(placeholder, after_text)
            self.assertNotIn("Dr. Tarek", after_text)
            self.assertIn("Tarek", names_path.read_text(encoding="utf-8"))

    def test_full_run_processes_all_sources_and_records_source_ids(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp))
            for source_id, subject in [
                ("src_outlook_0001", "Synthetic first source topic"),
                ("src_outlook_0002", "Synthetic second source topic"),
            ]:
                content = (
                    "From: Mira Hanna <mira@example.com>\n"
                    "To: Friend One <friend@example.net>\n"
                    "Date: Mon, 05 Jan 2026 09:30:00 +0000\n"
                    f"Message-ID: <multi-source-{source_id}@example.com>\n"
                    f"Subject: {subject}\n"
                    "MIME-Version: 1.0\n"
                    'Content-Type: text/plain; charset="utf-8"\n\n'
                    "Hello Friend One,\n\n"
                    "This synthetic multi-source message has plenty of ordinary words so that "
                    "it passes the minimum content length rule.\n\n"
                    "Best,\nMira Hanna\n"
                )
                write_eml(
                    workspace,
                    f"{source_id}.eml",
                    content,
                    source_id=source_id,
                )
            result = _run_full(workspace, "--seed", "42")
            self.assertEqual(result.returncode, 0, result.stderr)
            report = parse_json_output(result)
            self.assertEqual(report["selected"], 2)
            self.assertEqual(report["kept"], 2)
            self.assertEqual(report["totalThreads"], 2)
            self.assertEqual(report["holdoutThreads"], 1)
            self.assertEqual(report["learningEmails"], 1)
            self.assertEqual(report["holdoutEmails"], 1)
            learning = read_jsonl(workspace / "data" / "safe" / "emails_redacted.jsonl")
            holdout = read_jsonl(
                workspace / "data" / "safe" / "holdout_redacted.jsonl"
            )
            sources = {row["source_id"] for row in learning + holdout}
            self.assertEqual(sources, {"src_outlook_0001", "src_outlook_0002"})
            self.assertEqual(report["audit"]["hits"], 0)

    def test_full_run_error_states_and_audit_hits_do_not_leak(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp))
            no_mail = _run_full(workspace, "--seed", "42")
            self.assertEqual(no_mail.returncode, 1)
            self.assertEqual(no_mail.stderr, "")
            self.assertEqual(
                parse_json_output(no_mail),
                {"status": "error", "code": "no_emails"},
            )

            missing = run_script(
                "run_full.py",
                "--workspace",
                str(Path(tmp) / "does-not-exist"),
                "--seed",
                "42",
            )
            self.assertEqual(missing.returncode, 1)
            self.assertEqual(missing.stderr, "")
            self.assertEqual(
                parse_json_output(missing),
                {"status": "error", "code": "workspace_missing"},
            )

            copy_stage2_fixtures(workspace)
            leaked_email = "residual-leak@example.com"
            leaked_date = "2026-03-12"
            (workspace / "data" / "safe" / "stray-leak.txt").write_text(
                f"{leaked_email} {leaked_date}", encoding="utf-8"
            )
            audit_fail = _run_full(workspace, "--seed", "42")
            self.assertEqual(audit_fail.returncode, 1)
            self.assertEqual(audit_fail.stderr, "")
            payload = parse_json_output(audit_fail)
            self.assertEqual(payload["status"], "error")
            self.assertEqual(payload["code"], "audit_hits")
            self.assertGreater(payload["audit"]["hits"], 0)
            combined = audit_fail.stdout + audit_fail.stderr
            self.assertNotIn(leaked_email, combined)
            self.assertNotIn(leaked_date, combined)
            self.assertNotIn("friend@example.net", combined)

            bad_arg = run_script("run_full.py", "--definitely-unknown-argument")
            self.assertEqual(bad_arg.returncode, 1)
            self.assertEqual(bad_arg.stdout, "")
            self.assertRegex(
                bad_arg.stderr.strip(), r"^ValueError at run_full\.py:\d+$"
            )

    def test_choose_holdout_threads_is_seeded_and_keeps_at_least_one_learning_thread(self):
        threads = [f"thr_{index:02d}" for index in range(20)]
        selected_a = full_module.choose_holdout_threads(threads, 5, 0.1)
        selected_b = full_module.choose_holdout_threads(threads, 5, 0.1)
        self.assertEqual(selected_a, selected_b)
        self.assertEqual(len(selected_a), 2)
        self.assertTrue(selected_a.issubset(set(threads)))
        self.assertEqual(full_module.choose_holdout_threads([], 5, 0.1), set())
        self.assertEqual(full_module.choose_holdout_threads(["thr_only"], 5, 0.1), set())
        two = full_module.choose_holdout_threads(["thr_a", "thr_b"], 5, 0.1)
        self.assertEqual(len(two), 1)


if __name__ == "__main__":
    unittest.main()
