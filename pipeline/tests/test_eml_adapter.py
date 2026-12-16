"""Synthetic-fixture tests for the EML files Source Adapter.

The fixtures are 100% synthetic (fake names, example.* addresses). Tests never
touch real mail. Assertions on stdout/stderr/manifest check the no-leak rule:
no raw subjects, senders, addresses, or bodies appear in logs or manifests.
"""

from __future__ import annotations

import email
import email.policy
import hashlib
import json
import os
import subprocess
import sys
import tempfile
import unittest
import zipfile
from pathlib import Path

PIPELINE_ROOT = Path(__file__).resolve().parent.parent
SCRIPTS_DIR = PIPELINE_ROOT / "scripts"
FIXTURES_DIR = Path(__file__).resolve().parent / "fixtures"
EML_FIXTURE = FIXTURES_DIR / "eml_source"
ADAPTER_SCRIPT = SCRIPTS_DIR / "eml_adapter.py"

DEFAULT_ADDRESSES = ["mira@example.com", "mira.ar@example.org"]

RAW_SECRETS = [
    "Synthetic plain sent message",
    "Synthetic HTML sent message",
    "Synthetic foreign sender",
    "Synthetic no match message",
    "Synthetic bodyless message",
    "رسالة اختبار عربية",
    "Synthetic plain-text sent message",
    "synthetic-attachment.txt",
    "synthetic.bin",
    "mira@example.com",
    "mira.ar@example.org",
    "delegate@example.net",
    "friend@example.net",
    "Synthetic attachment content",
]


def _utf8_env() -> dict[str, str]:
    env = os.environ.copy()
    env["PYTHONUTF8"] = "1"
    env["PYTHONIOENCODING"] = "utf-8"
    return env


def make_workspace(root: Path, addresses: list[str] | None = None) -> Path:
    workspace = root / "Workspace"
    (workspace / "profile").mkdir(parents=True, exist_ok=True)
    (workspace / "data" / "private" / "eml").mkdir(parents=True, exist_ok=True)
    (workspace / "data" / "safe").mkdir(parents=True, exist_ok=True)
    state = {
        "stage": "complete",
        "status": "completed",
        "timestamp": "2026-12-16T09:00:00Z",
        "workspacePath": str(workspace),
        "displayNames": {"latin": "Mira Hanna", "arabic": "ميرا حنا"},
        "addresses": DEFAULT_ADDRESSES if addresses is None else addresses,
        "syncOverride": False,
        "syncRoot": None,
    }
    (workspace / "profile" / "setup_state.json").write_text(
        json.dumps(state), encoding="utf-8"
    )
    return workspace


def run_cli(*args: str) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        [sys.executable, str(ADAPTER_SCRIPT), *args],
        capture_output=True,
        text=True,
        encoding="utf-8",
        env=_utf8_env(),
        timeout=60,
    )


def parse_single_json_line(result: subprocess.CompletedProcess[str]) -> dict:
    lines = [line for line in result.stdout.splitlines() if line.strip()]
    if len(lines) != 1:
        raise AssertionError(f"expected one JSON line, got {len(lines)} lines")
    return json.loads(lines[0])


def sha256_file(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def tree_hashes(root: Path) -> dict[str, str]:
    return {
        path.relative_to(root).as_posix(): sha256_file(path)
        for path in sorted(root.rglob("*"))
        if path.is_file()
    }


def make_zip_from_fixture(path: Path) -> Path:
    with zipfile.ZipFile(path, "w", compression=zipfile.ZIP_DEFLATED) as archive:
        for file_path in sorted(EML_FIXTURE.rglob("*")):
            if file_path.is_file():
                arcname = file_path.relative_to(EML_FIXTURE).as_posix()
                archive.write(file_path, arcname)
        archive.writestr(
            "../escape.eml",
            "From: Mira Hanna <mira@example.com>\n"
            "Subject: Synthetic traversal message\n"
            "\n"
            "This traversal entry must only be skipped.\n",
        )
    return path


def read_manifest(path: Path) -> list[dict]:
    return [
        json.loads(line)
        for line in path.read_text(encoding="utf-8").splitlines()
        if line.strip()
    ]


class PreviewTests(unittest.TestCase):
    def test_preview_folder_scans_nested_eml_recursively_and_counts_matches(self):
        before = tree_hashes(EML_FIXTURE)
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp))
            result = run_cli(
                "preview", "--workspace", str(workspace), "--eml-path", str(EML_FIXTURE)
            )
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(result.stderr, "")
            payload = parse_single_json_line(result)
            self.assertEqual(payload["status"], "ok")
            self.assertEqual(payload["inputName"], EML_FIXTURE.name)
            self.assertEqual(payload["configuredAddressCount"], 2)
            self.assertEqual(payload["totalEmlFiles"], 7)
            self.assertEqual(payload["fromMatchFiles"], 4)
            self.assertGreaterEqual(payload["ignoredEntries"], 2)
            combined = result.stdout + result.stderr
            for secret in RAW_SECRETS:
                self.assertNotIn(secret, combined)
            self.assertFalse((workspace / "data/private/eml/src_eml_0001").exists())
        self.assertEqual(tree_hashes(EML_FIXTURE), before)

    def test_preview_zip_counts_matches_ignores_non_eml_and_traversal_and_leaves_zip_untouched(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            workspace = make_workspace(root)
            archive = make_zip_from_fixture(root / "sent-eml.zip")
            before_hash = sha256_file(archive)
            result = run_cli(
                "preview", "--workspace", str(workspace), "--eml-path", str(archive)
            )
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(result.stderr, "")
            payload = parse_single_json_line(result)
            self.assertEqual(payload["status"], "ok")
            self.assertEqual(payload["inputName"], "sent-eml.zip")
            self.assertEqual(payload["configuredAddressCount"], 2)
            self.assertEqual(payload["totalEmlFiles"], 7)
            self.assertEqual(payload["fromMatchFiles"], 4)
            self.assertGreaterEqual(payload["ignoredEntries"], 3)
            self.assertFalse((root / "escape.eml").exists())
            self.assertFalse((root / "Workspace" / "escape.eml").exists())
            combined = result.stdout + result.stderr
            for secret in RAW_SECRETS:
                self.assertNotIn(secret, combined)
            self.assertEqual(sha256_file(archive), before_hash)

    def test_preview_no_matches_reports_zero_matches_without_error(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp))
            result = run_cli(
                "preview",
                "--workspace",
                str(workspace),
                "--eml-path",
                str(EML_FIXTURE / "NoMatch"),
            )
            self.assertEqual(result.returncode, 0, result.stderr)
            payload = parse_single_json_line(result)
            self.assertEqual(payload["totalEmlFiles"], 1)
            self.assertEqual(payload["fromMatchFiles"], 0)

    def test_uppercase_eml_suffix_is_scanned(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            workspace = make_workspace(root)
            export = root / "Upper"
            (export / "Nested").mkdir(parents=True)
            (export / "Nested" / "MESSAGE.EML").write_bytes(
                (EML_FIXTURE / "Sent" / "01-plain.eml").read_bytes()
            )
            result = run_cli(
                "preview", "--workspace", str(workspace), "--eml-path", str(export)
            )
            self.assertEqual(result.returncode, 0, result.stderr)
            payload = parse_single_json_line(result)
            self.assertEqual(payload["totalEmlFiles"], 1)
            self.assertEqual(payload["fromMatchFiles"], 1)


class ImportTests(unittest.TestCase):
    def test_import_folder_writes_only_matching_messages_manifest_and_preserves_raw_mail(self):
        before = tree_hashes(EML_FIXTURE)
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp))
            result = run_cli(
                "import",
                "--workspace",
                str(workspace),
                "--eml-path",
                str(EML_FIXTURE),
                "--source-id",
                "src_eml_0001",
            )
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(result.stderr, "")
            payload = parse_single_json_line(result)
            self.assertEqual(payload["status"], "ok")
            self.assertEqual(payload["sourceId"], "src_eml_0001")
            self.assertEqual(payload["imported"], 3)
            self.assertEqual(payload["skipped"], 2)
            self.assertEqual(payload["dropped"], 2)
            self.assertEqual(payload["skipReasons"], {"from_mismatch": 2})
            self.assertEqual(
                payload["dropReasons"], {"message_unreadable": 1, "no_body": 1}
            )
            self.assertEqual(payload["folders"], ["NoMatch", "Sent", "Sent/2025"])
            self.assertEqual(
                payload["emlDirectory"], "data/private/eml/src_eml_0001"
            )
            self.assertEqual(
                payload["manifestPath"],
                "data/private/eml/src_eml_0001/import_manifest.jsonl",
            )

            eml_dir = workspace / "data" / "private" / "eml" / "src_eml_0001"
            eml_files = sorted(path.name for path in eml_dir.glob("*.eml"))
            self.assertEqual(
                eml_files, ["msg-0001.eml", "msg-0002.eml", "msg-0003.eml"]
            )
            expected_bytes = {
                (EML_FIXTURE / "Sent" / "01-plain.eml").read_bytes(),
                (EML_FIXTURE / "Sent" / "02-html-attachment.eml").read_bytes(),
                (EML_FIXTURE / "Sent" / "2025" / "04-arabic.eml").read_bytes(),
            }
            imported_bytes = {(eml_dir / name).read_bytes() for name in eml_files}
            self.assertEqual(imported_bytes, expected_bytes)

            by_message_id = {}
            for name in eml_files:
                parsed = email.message_from_bytes(
                    (eml_dir / name).read_bytes(), policy=email.policy.default
                )
                by_message_id[str(parsed["Message-ID"])] = parsed
            self.assertEqual(
                set(by_message_id),
                {
                    "<plain-001@example.com>",
                    "<html-002@example.com>",
                    "<arabic-004@example.org>",
                },
            )
            plain = by_message_id["<plain-001@example.com>"]
            self.assertEqual(str(plain["From"]), "Mira Hanna <mira@example.com>")
            self.assertEqual(str(plain["To"]), "Friend One <friend@example.net>")
            self.assertEqual(str(plain["Cc"]), "colleague@example.net")
            self.assertEqual(str(plain["Subject"]), "Synthetic plain sent message")
            self.assertEqual(str(plain["X-Synthetic-Test"]), "header-value-123")
            self.assertIn(
                "This is the synthetic plain-text sent message used by the PST adapter tests.",
                plain.get_body(preferencelist=("plain",)).get_content(),
            )

            html_message = by_message_id["<html-002@example.com>"]
            self.assertEqual(str(html_message["Subject"]), "Synthetic HTML sent message")
            self.assertEqual(str(html_message["X-Synthetic-Test"]), "html-attachment-456")
            attachments = list(html_message.iter_attachments())
            self.assertEqual(len(attachments), 1)
            self.assertEqual(attachments[0].get_filename(), "synthetic-attachment.txt")
            self.assertEqual(attachments[0].get_content_type(), "text/plain")
            self.assertEqual(
                attachments[0].get_payload(decode=True),
                b"Synthetic attachment content.\nLine two.\n",
            )
            self.assertIn(
                "<h1>Synthetic HTML heading</h1>",
                html_message.get_body(preferencelist=("html",)).get_content(),
            )

            arabic = by_message_id["<arabic-004@example.org>"]
            self.assertEqual(str(arabic["Subject"]), "رسالة اختبار عربية")
            from_header = arabic["From"]
            self.assertEqual(from_header.addresses[0].addr_spec, "mira.ar@example.org")
            self.assertEqual(from_header.addresses[0].display_name, "ميرا حنا")
            arabic_attachments = list(arabic.iter_attachments())
            self.assertEqual(len(arabic_attachments), 1)
            self.assertEqual(arabic_attachments[0].get_filename(), "synthetic.bin")
            self.assertEqual(
                arabic_attachments[0].get_payload(decode=True), bytes(range(16))
            )

            manifest_path = eml_dir / "import_manifest.jsonl"
            rows = read_manifest(manifest_path)
            self.assertEqual(len(rows), 7)
            for row in rows:
                self.assertEqual(row["source_id"], "src_eml_0001")
                self.assertIn(row["folder"], {"NoMatch", "Sent", "Sent/2025"})
            imported_rows = [row for row in rows if row["status"] == "imported"]
            skipped_rows = [row for row in rows if row["status"] == "skipped"]
            dropped_rows = [row for row in rows if row["status"] == "dropped"]
            self.assertEqual(len(imported_rows), 3)
            self.assertEqual(len(skipped_rows), 2)
            self.assertEqual(len(dropped_rows), 2)
            self.assertTrue(all(row["reason"] is None for row in imported_rows))
            self.assertEqual({row["reason"] for row in skipped_rows}, {"from_mismatch"})
            self.assertEqual(
                {row["reason"] for row in dropped_rows},
                {"no_body", "message_unreadable"},
            )
            for row in imported_rows:
                self.assertIn(row["eml_file"], eml_files)
            for row in skipped_rows + dropped_rows:
                self.assertIsNone(row["eml_file"])
            dropped_by_folder_reason = {
                (row["folder"], row["reason"]) for row in dropped_rows
            }
            self.assertEqual(
                dropped_by_folder_reason,
                {("Sent", "no_body"), ("Sent", "message_unreadable")},
            )

            combined = result.stdout + result.stderr
            manifest_text = manifest_path.read_text(encoding="utf-8")
            for secret in RAW_SECRETS:
                self.assertNotIn(secret, combined)
                self.assertNotIn(secret, manifest_text)
            self.assertEqual(
                {row["folder"] for row in imported_rows},
                {"Sent", "Sent/2025"},
            )
        self.assertEqual(tree_hashes(EML_FIXTURE), before)

    def test_import_zip_with_output_dir_writes_only_staging_and_leaves_final_untouched(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            workspace = make_workspace(root)
            archive = make_zip_from_fixture(root / "sent-eml.zip")
            archive_hash = sha256_file(archive)
            final_dir = workspace / "data" / "private" / "eml" / "src_eml_0001"
            final_dir.mkdir(parents=True)
            previous = final_dir / "msg-0001.eml"
            previous.write_bytes(b"PREVIOUS-EML-CONTENT\n")
            staging = workspace / "data" / "private" / "eml" / ".staging-test"
            result = run_cli(
                "import",
                "--workspace",
                str(workspace),
                "--eml-path",
                str(archive),
                "--source-id",
                "src_eml_0001",
                "--output-dir",
                str(staging),
            )
            self.assertEqual(result.returncode, 0, result.stderr)
            payload = parse_single_json_line(result)
            self.assertEqual(payload["status"], "ok")
            self.assertEqual(payload["imported"], 3)
            self.assertEqual(payload["skipped"], 2)
            self.assertEqual(payload["dropped"], 2)
            self.assertEqual(
                payload["emlDirectory"], "data/private/eml/src_eml_0001"
            )
            self.assertEqual(
                payload["manifestPath"],
                "data/private/eml/src_eml_0001/import_manifest.jsonl",
            )
            self.assertEqual(len(list(staging.glob("*.eml"))), 3)
            rows = read_manifest(staging / "import_manifest.jsonl")
            self.assertEqual(len(rows), 7)
            self.assertEqual(list(final_dir.iterdir()), [previous])
            self.assertEqual(previous.read_bytes(), b"PREVIOUS-EML-CONTENT\n")
            self.assertFalse((root / "escape.eml").exists())
            self.assertEqual(sha256_file(archive), archive_hash)

    def test_import_no_matches_succeeds_with_skipped_summary_and_empty_eml_set(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp))
            result = run_cli(
                "import",
                "--workspace",
                str(workspace),
                "--eml-path",
                str(EML_FIXTURE / "NoMatch"),
                "--source-id",
                "src_eml_0001",
            )
            self.assertEqual(result.returncode, 0, result.stderr)
            payload = parse_single_json_line(result)
            self.assertEqual(payload["imported"], 0)
            self.assertEqual(payload["skipped"], 1)
            self.assertEqual(payload["dropped"], 0)
            self.assertEqual(payload["skipReasons"], {"from_mismatch": 1})
            self.assertEqual(payload["dropReasons"], {})
            self.assertEqual(payload["folders"], ["(root)"])
            eml_dir = workspace / "data" / "private" / "eml" / "src_eml_0001"
            self.assertEqual(list(eml_dir.glob("*.eml")), [])
            rows = read_manifest(eml_dir / "import_manifest.jsonl")
            self.assertEqual(
                rows,
                [
                    {
                        "source_id": "src_eml_0001",
                        "eml_file": None,
                        "folder": "(root)",
                        "status": "skipped",
                        "reason": "from_mismatch",
                    }
                ],
            )

    def test_from_filtering_is_case_insensitive_and_uses_configured_addresses(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp), addresses=["MIRA@EXAMPLE.COM"])
            result = run_cli(
                "import",
                "--workspace",
                str(workspace),
                "--eml-path",
                str(EML_FIXTURE),
                "--source-id",
                "src_eml_0001",
            )
            self.assertEqual(result.returncode, 0, result.stderr)
            payload = parse_single_json_line(result)
            self.assertEqual(payload["imported"], 2)
            self.assertEqual(payload["skipped"], 3)
            self.assertEqual(payload["dropped"], 2)
            self.assertEqual(payload["skipReasons"], {"from_mismatch": 3})
            self.assertEqual(
                payload["dropReasons"], {"message_unreadable": 1, "no_body": 1}
            )

    def test_second_source_import_uses_its_own_directory_and_manifest(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp))
            for source_id in ("src_eml_0001", "src_eml_0002"):
                result = run_cli(
                    "import",
                    "--workspace",
                    str(workspace),
                    "--eml-path",
                    str(EML_FIXTURE),
                    "--source-id",
                    source_id,
                )
                self.assertEqual(result.returncode, 0, result.stderr)
            eml_root = workspace / "data" / "private" / "eml"
            for source_id in ("src_eml_0001", "src_eml_0002"):
                source_dir = eml_root / source_id
                self.assertEqual(len(list(source_dir.glob("*.eml"))), 3)
                rows = read_manifest(source_dir / "import_manifest.jsonl")
                self.assertEqual(len(rows), 7)
                self.assertTrue(all(row["source_id"] == source_id for row in rows))


class ErrorTests(unittest.TestCase):
    def _assert_error(
        self,
        result: subprocess.CompletedProcess[str],
        expected_code: str,
        *,
        raw_secrets: list[str] | None = None,
    ) -> dict:
        self.assertEqual(result.returncode, 1)
        self.assertEqual(result.stderr, "")
        payload = parse_single_json_line(result)
        self.assertEqual(payload, {"status": "error", "code": expected_code})
        combined = result.stdout + result.stderr
        for secret in raw_secrets or []:
            self.assertNotIn(secret, combined)
        return payload

    def test_missing_empty_and_corrupt_inputs_return_safe_codes(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            workspace = make_workspace(root)

            missing = root / "does-not-exist-eml"
            result = run_cli(
                "preview", "--workspace", str(workspace), "--eml-path", str(missing)
            )
            self._assert_error(
                result, "eml_not_found", raw_secrets=["does-not-exist-eml"]
            )

            empty_dir = root / "empty-dir"
            empty_dir.mkdir()
            result = run_cli(
                "preview", "--workspace", str(workspace), "--eml-path", str(empty_dir)
            )
            self._assert_error(result, "empty_eml", raw_secrets=["empty-dir"])

            non_eml_dir = root / "non-eml-dir"
            non_eml_dir.mkdir()
            (non_eml_dir / "notes.txt").write_text("PRIVATE-NOTES", encoding="utf-8")
            result = run_cli(
                "preview", "--workspace", str(workspace), "--eml-path", str(non_eml_dir)
            )
            self._assert_error(result, "empty_eml", raw_secrets=["PRIVATE-NOTES"])

            empty_zip = root / "empty.zip"
            empty_zip.write_bytes(b"")
            result = run_cli(
                "preview", "--workspace", str(workspace), "--eml-path", str(empty_zip)
            )
            self._assert_error(result, "invalid_eml_archive", raw_secrets=["empty.zip"])

            garbage_zip = root / "garbage.zip"
            garbage_zip.write_bytes(b"PRIVATE-GARBAGE-CONTENT not a zip archive")
            result = run_cli(
                "preview",
                "--workspace",
                str(workspace),
                "--eml-path",
                str(garbage_zip),
            )
            self._assert_error(
                result,
                "invalid_eml_archive",
                raw_secrets=["PRIVATE-GARBAGE-CONTENT", "garbage.zip"],
            )

            zip_without_eml = root / "files-only.zip"
            with zipfile.ZipFile(zip_without_eml, "w") as archive:
                archive.writestr("notes.txt", "PRIVATE-ZIP-NOTE")
            result = run_cli(
                "preview",
                "--workspace",
                str(workspace),
                "--eml-path",
                str(zip_without_eml),
            )
            self._assert_error(
                result,
                "empty_eml",
                raw_secrets=["PRIVATE-ZIP-NOTE", "files-only.zip"],
            )

    def test_import_missing_or_corrupt_input_does_not_create_output(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            workspace = make_workspace(root)
            final_dir = workspace / "data" / "private" / "eml" / "src_eml_0001"
            missing = root / "missing.zip"
            result = run_cli(
                "import",
                "--workspace",
                str(workspace),
                "--eml-path",
                str(missing),
                "--source-id",
                "src_eml_0001",
            )
            self._assert_error(result, "eml_not_found")
            self.assertFalse(final_dir.exists())

            garbage = root / "garbage.zip"
            garbage.write_bytes(b"PRIVATE-REIMPORT-CONTENT")
            result = run_cli(
                "import",
                "--workspace",
                str(workspace),
                "--eml-path",
                str(garbage),
                "--source-id",
                "src_eml_0001",
            )
            self._assert_error(
                result,
                "invalid_eml_archive",
                raw_secrets=["PRIVATE-REIMPORT-CONTENT", "garbage.zip"],
            )
            self.assertFalse(final_dir.exists())

            bad_id_dir = run_cli(
                "import",
                "--workspace",
                str(workspace),
                "--eml-path",
                str(EML_FIXTURE),
                "--source-id",
                "../escape",
            )
            self._assert_error(bad_id_dir, "invalid_source_id")
            self.assertFalse((workspace / "data" / "private" / "escape").exists())
            self.assertFalse(final_dir.exists())

    def test_setup_and_address_errors_do_not_leak(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            workspace = root / "Workspace"
            workspace.mkdir()
            result = run_cli(
                "preview",
                "--workspace",
                str(workspace),
                "--eml-path",
                str(EML_FIXTURE),
            )
            self._assert_error(result, "setup_missing")

            (workspace / "profile").mkdir()
            (workspace / "profile" / "setup_state.json").write_text(
                json.dumps(
                    {
                        "addresses": [],
                        "displayNames": {"latin": "SECRET-NAME", "arabic": ""},
                    }
                ),
                encoding="utf-8",
            )
            result = run_cli(
                "preview",
                "--workspace",
                str(workspace),
                "--eml-path",
                str(EML_FIXTURE),
            )
            self._assert_error(
                result, "no_configured_addresses", raw_secrets=["SECRET-NAME"]
            )

            (workspace / "profile" / "setup_state.json").write_text(
                "{not json: SECRET-BROKEN", encoding="utf-8"
            )
            result = run_cli(
                "preview",
                "--workspace",
                str(workspace),
                "--eml-path",
                str(EML_FIXTURE),
            )
            self._assert_error(result, "setup_invalid", raw_secrets=["SECRET-BROKEN"])


if __name__ == "__main__":
    unittest.main()
