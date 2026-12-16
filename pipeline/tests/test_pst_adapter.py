"""Synthetic-fixture tests for the Outlook classic PST Source Adapter.

The fixture is 100% synthetic (fake names, example.* addresses). Tests never
touch real Outlook data. Assertions on stdout/stderr check the no-leak rule:
no raw subjects, senders, addresses, or bodies appear in logs.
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
from pathlib import Path

PIPELINE_ROOT = Path(__file__).resolve().parent.parent
SCRIPTS_DIR = PIPELINE_ROOT / "scripts"
FIXTURES_DIR = Path(__file__).resolve().parent / "fixtures"
FIXTURE_PST = FIXTURES_DIR / "synthetic_sent.pst"
ADAPTER_SCRIPT = SCRIPTS_DIR / "pst_adapter.py"

if str(SCRIPTS_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPTS_DIR))

import pst_adapter  # noqa: E402

DEFAULT_ADDRESSES = ["mira@example.com", "mira.ar@example.org"]

RAW_SECRETS = [
    "Synthetic plain sent message",
    "Synthetic HTML sent message",
    "Synthetic foreign sender",
    "رسالة اختبار عربية",
    "Synthetic plain-text sent message",
    "Plain fallback body",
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
        "timestamp": "2026-12-15T09:00:00Z",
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


class PreviewTests(unittest.TestCase):
    def test_sent_folder_name_candidates(self):
        for name in [
            "Sent Items",
            "sent items",
            "Sent",
            "Sent Mail",
            "Sent Messages",
            "العناصر المرسلة",
            "Sent Items 2025",
        ]:
            self.assertTrue(pst_adapter.is_sent_folder_name(name), name)
        for name in ["Inbox", "Archive", "Deleted Items", "Drafts", "Consent", ""]:
            self.assertFalse(pst_adapter.is_sent_folder_name(name), name)

    def test_preview_lists_folder_counts_and_sent_candidates(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp))
            result = run_cli(
                "preview", "--workspace", str(workspace), "--pst", str(FIXTURE_PST)
            )
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(result.stderr, "")
            payload = parse_single_json_line(result)
            self.assertEqual(payload["status"], "ok")
            self.assertEqual(payload["pstFileName"], FIXTURE_PST.name)
            self.assertEqual(payload["configuredAddressCount"], 2)
            self.assertEqual(payload["candidateFolderCount"], 1)
            self.assertEqual(payload["candidateMessageCount"], 3)
            folders = {item["folder"]: item for item in payload["folders"]}
            self.assertEqual(
                folders["Sent Items"],
                {
                    "folder": "Sent Items",
                    "totalMessages": 4,
                    "fromMatchMessages": 3,
                    "candidate": True,
                },
            )
            self.assertEqual(folders["Inbox"]["totalMessages"], 1)
            self.assertEqual(folders["Inbox"]["fromMatchMessages"], 0)
            self.assertFalse(folders["Inbox"]["candidate"])
            self.assertEqual(folders["Archive"]["totalMessages"], 1)
            self.assertEqual(folders["Archive"]["fromMatchMessages"], 1)
            self.assertFalse(folders["Archive"]["candidate"])
            combined = result.stdout + result.stderr
            for secret in RAW_SECRETS:
                self.assertNotIn(secret, combined)


class ImportTests(unittest.TestCase):
    def test_import_converts_matching_sent_messages_only_and_leaves_pst_untouched(self):
        before_hash = sha256_file(FIXTURE_PST)
        before_size = FIXTURE_PST.stat().st_size
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp))
            result = run_cli(
                "import",
                "--workspace",
                str(workspace),
                "--pst",
                str(FIXTURE_PST),
                "--source-id",
                "src_outlook_0001",
                "--folder",
                "Sent Items",
            )
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(result.stderr, "")
            payload = parse_single_json_line(result)
            self.assertEqual(payload["status"], "ok")
            self.assertEqual(payload["sourceId"], "src_outlook_0001")
            self.assertEqual(payload["imported"], 3)
            self.assertEqual(payload["skipped"], 1)
            self.assertEqual(payload["dropped"], 0)
            self.assertEqual(payload["skipReasons"], {"from_mismatch": 1})
            self.assertEqual(payload["dropReasons"], {})
            self.assertEqual(payload["folders"], ["Sent Items"])
            self.assertEqual(
                payload["emlDirectory"], "data/private/eml/src_outlook_0001"
            )
            self.assertEqual(
                payload["manifestPath"],
                "data/private/eml/src_outlook_0001/import_manifest.jsonl",
            )

            eml_dir = workspace / "data" / "private" / "eml" / "src_outlook_0001"
            eml_files = sorted(path.name for path in eml_dir.glob("*.eml"))
            self.assertEqual(len(eml_files), 3)
            # No files from non-selected folders (Inbox / Archive) are written.
            self.assertFalse(any("archive" in name.lower() for name in eml_files))

            manifest_path = eml_dir / "import_manifest.jsonl"
            self.assertTrue(manifest_path.is_file())
            rows = [
                json.loads(line)
                for line in manifest_path.read_text(encoding="utf-8").splitlines()
                if line.strip()
            ]
            self.assertEqual(len(rows), 4)
            for row in rows:
                self.assertEqual(row["source_id"], "src_outlook_0001")
                self.assertEqual(row["folder"], "Sent Items")
            imported_rows = [row for row in rows if row["status"] == "imported"]
            skipped_rows = [row for row in rows if row["status"] == "skipped"]
            self.assertEqual(len(imported_rows), 3)
            self.assertEqual(len(skipped_rows), 1)
            self.assertEqual(skipped_rows[0]["reason"], "from_mismatch")
            self.assertIsNone(skipped_rows[0]["eml_file"])
            for row in imported_rows:
                self.assertIn(row["eml_file"], eml_files)
            stored_ids = set()
            for name in eml_files:
                parsed = email.message_from_bytes(
                    (eml_dir / name).read_bytes(), policy=email.policy.default
                )
                stored_ids.add(str(parsed["Message-ID"]))
            self.assertEqual(
                stored_ids,
                {
                    "<plain-001@example.com>",
                    "<html-002@example.com>",
                    "<arabic-004@example.org>",
                },
            )

            combined = result.stdout + result.stderr
            for secret in RAW_SECRETS:
                self.assertNotIn(secret, combined)
            manifest_text = manifest_path.read_text(encoding="utf-8")
            for secret in RAW_SECRETS:
                self.assertNotIn(secret, manifest_text)

        self.assertEqual(sha256_file(FIXTURE_PST), before_hash)
        self.assertEqual(FIXTURE_PST.stat().st_size, before_size)

    def test_output_dir_writes_only_staging_and_leaves_final_directory_untouched(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp))
            final_dir = workspace / "data" / "private" / "eml" / "src_outlook_0001"
            final_dir.mkdir(parents=True)
            previous = final_dir / "msg-0001.eml"
            previous.write_bytes(b"PREVIOUS-EML-CONTENT\n")
            staging = workspace / "data" / "private" / "eml" / ".staging-test"
            result = run_cli(
                "import",
                "--workspace",
                str(workspace),
                "--pst",
                str(FIXTURE_PST),
                "--source-id",
                "src_outlook_0001",
                "--output-dir",
                str(staging),
                "--folder",
                "Sent Items",
            )
            self.assertEqual(result.returncode, 0, result.stderr)
            payload = parse_single_json_line(result)
            self.assertEqual(payload["status"], "ok")
            self.assertEqual(payload["sourceId"], "src_outlook_0001")
            self.assertEqual(payload["imported"], 3)
            self.assertEqual(
                payload["emlDirectory"], "data/private/eml/src_outlook_0001"
            )
            self.assertEqual(
                payload["manifestPath"],
                "data/private/eml/src_outlook_0001/import_manifest.jsonl",
            )
            self.assertEqual(len(list(staging.glob("*.eml"))), 3)
            self.assertTrue((staging / "import_manifest.jsonl").is_file())
            self.assertEqual(list(final_dir.iterdir()), [previous])
            self.assertEqual(previous.read_bytes(), b"PREVIOUS-EML-CONTENT\n")

    def test_eml_preserves_headers_bodies_and_attachments(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp))
            result = run_cli(
                "import",
                "--workspace",
                str(workspace),
                "--pst",
                str(FIXTURE_PST),
                "--source-id",
                "src_outlook_0001",
                "--folder",
                "Sent Items",
            )
            self.assertEqual(result.returncode, 0, result.stderr)
            eml_dir = workspace / "data" / "private" / "eml" / "src_outlook_0001"
            by_message_id = {}
            for path in eml_dir.glob("*.eml"):
                parsed = email.message_from_bytes(
                    path.read_bytes(), policy=email.policy.default
                )
                by_message_id[str(parsed["Message-ID"])] = parsed

            plain = by_message_id["<plain-001@example.com>"]
            self.assertEqual(str(plain["From"]), "Mira Hanna <mira@example.com>")
            self.assertEqual(str(plain["To"]), "Friend One <friend@example.net>")
            self.assertEqual(str(plain["Cc"]), "colleague@example.net")
            self.assertEqual(str(plain["Subject"]), "Synthetic plain sent message")
            self.assertEqual(str(plain["X-Synthetic-Test"]), "header-value-123")
            self.assertIn("Mon, 05 Jan 2026 09:30:00 +0000", str(plain["Date"]))
            plain_body = plain.get_body(preferencelist=("plain",)).get_content()
            self.assertIn(
                "This is the synthetic plain-text sent message used by the PST adapter tests.",
                plain_body,
            )
            self.assertIsNone(plain.get_body(preferencelist=("html",)))

            html_message = by_message_id["<html-002@example.com>"]
            self.assertEqual(str(html_message["Subject"]), "Synthetic HTML sent message")
            self.assertEqual(
                str(html_message["X-Synthetic-Test"]), "html-attachment-456"
            )
            self.assertIn(
                "Plain fallback body for the synthetic HTML message.",
                html_message.get_body(preferencelist=("plain",)).get_content(),
            )
            html_part = html_message.get_body(preferencelist=("html",)).get_content()
            self.assertIn("<h1>Synthetic HTML heading</h1>", html_part)
            self.assertIn("<b>Client</b>", html_part)
            attachments = list(html_message.iter_attachments())
            self.assertEqual(len(attachments), 1)
            self.assertEqual(attachments[0].get_filename(), "synthetic-attachment.txt")
            self.assertEqual(attachments[0].get_content_type(), "text/plain")
            self.assertEqual(
                attachments[0].get_payload(decode=True),
                b"Synthetic attachment content.\nLine two.\n",
            )

            arabic = by_message_id["<arabic-004@example.org>"]
            self.assertEqual(str(arabic["Subject"]), "رسالة اختبار عربية")
            from_header = arabic["From"]
            self.assertEqual(from_header.addresses[0].addr_spec, "mira.ar@example.org")
            self.assertEqual(from_header.addresses[0].display_name, "ميرا حنا")
            arabic_body = arabic.get_body(preferencelist=("plain",)).get_content()
            self.assertIn("هذه رسالة اختبار عربية اصطناعية.", arabic_body)
            self.assertIn("مع التحية،", arabic_body)
            arabic_attachments = list(arabic.iter_attachments())
            self.assertEqual(len(arabic_attachments), 1)
            self.assertEqual(arabic_attachments[0].get_filename(), "synthetic.bin")
            self.assertEqual(
                arabic_attachments[0].get_content_type(), "application/octet-stream"
            )
            self.assertEqual(
                arabic_attachments[0].get_payload(decode=True), bytes(range(16))
            )

    def test_from_filtering_uses_configured_addresses_case_insensitively(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp), addresses=["MIRA@EXAMPLE.COM"])
            result = run_cli(
                "import",
                "--workspace",
                str(workspace),
                "--pst",
                str(FIXTURE_PST),
                "--source-id",
                "src_outlook_0001",
                "--folder",
                "Sent Items",
            )
            self.assertEqual(result.returncode, 0, result.stderr)
            payload = parse_single_json_line(result)
            self.assertEqual(payload["imported"], 2)
            self.assertEqual(payload["skipped"], 2)
            self.assertEqual(payload["skipReasons"], {"from_mismatch": 2})

    def test_import_requires_valid_source_id_and_selected_known_folders(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp))
            no_folders = run_cli(
                "import",
                "--workspace",
                str(workspace),
                "--pst",
                str(FIXTURE_PST),
                "--source-id",
                "src_outlook_0001",
            )
            self.assertEqual(no_folders.returncode, 1)
            self.assertEqual(
                parse_single_json_line(no_folders)["code"], "no_folders_selected"
            )
            self.assertEqual(no_folders.stderr, "")
            self.assertFalse((workspace / "data" / "private" / "eml" / "src_outlook_0001").exists())

            bad_id = run_cli(
                "import",
                "--workspace",
                str(workspace),
                "--pst",
                str(FIXTURE_PST),
                "--source-id",
                "../escape",
                "--folder",
                "Sent Items",
            )
            self.assertEqual(bad_id.returncode, 1)
            self.assertEqual(parse_single_json_line(bad_id)["code"], "invalid_source_id")
            self.assertFalse((workspace / "data" / "private" / "escape").exists())

            unknown = run_cli(
                "import",
                "--workspace",
                str(workspace),
                "--pst",
                str(FIXTURE_PST),
                "--source-id",
                "src_outlook_0001",
                "--folder",
                "No Such Folder",
            )
            self.assertEqual(unknown.returncode, 1)
            self.assertEqual(parse_single_json_line(unknown)["code"], "unknown_folder")
            self.assertEqual(unknown.stderr, "")
            self.assertFalse((workspace / "data" / "private" / "eml" / "src_outlook_0001").exists())

            not_sent = run_cli(
                "import",
                "--workspace",
                str(workspace),
                "--pst",
                str(FIXTURE_PST),
                "--source-id",
                "src_outlook_0001",
                "--folder",
                "Inbox",
            )
            self.assertEqual(not_sent.returncode, 1)
            self.assertEqual(parse_single_json_line(not_sent)["code"], "not_sent_folder")
            self.assertEqual(not_sent.stderr, "")
            self.assertFalse((workspace / "data" / "private" / "eml" / "src_outlook_0001").exists())

    def test_second_source_import_uses_its_own_directory_and_manifest(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp))
            for source_id in ("src_outlook_0001", "src_outlook_0002"):
                result = run_cli(
                    "import",
                    "--workspace",
                    str(workspace),
                    "--pst",
                    str(FIXTURE_PST),
                    "--source-id",
                    source_id,
                    "--folder",
                    "Sent Items",
                )
                self.assertEqual(result.returncode, 0, result.stderr)
            eml_root = workspace / "data" / "private" / "eml"
            for source_id in ("src_outlook_0001", "src_outlook_0002"):
                source_dir = eml_root / source_id
                self.assertEqual(len(list(source_dir.glob("*.eml"))), 3)
                rows = [
                    json.loads(line)
                    for line in (source_dir / "import_manifest.jsonl")
                    .read_text(encoding="utf-8")
                    .splitlines()
                    if line.strip()
                ]
                self.assertEqual(len(rows), 4)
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

    def test_empty_and_malformed_and_missing_pst_errors(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            workspace = make_workspace(root)

            empty = root / "empty.pst"
            empty.write_bytes(b"")
            result = run_cli(
                "preview", "--workspace", str(workspace), "--pst", str(empty)
            )
            self._assert_error(result, "empty_pst")

            garbage = root / "garbage.pst"
            garbage.write_bytes(b"SECRET-SUBJECT this is not a PST file")
            result = run_cli(
                "preview", "--workspace", str(workspace), "--pst", str(garbage)
            )
            self._assert_error(
                result, "invalid_pst", raw_secrets=["SECRET-SUBJECT"]
            )

            truncated = root / "truncated.pst"
            truncated.write_bytes(FIXTURE_PST.read_bytes()[:400])
            result = run_cli(
                "preview", "--workspace", str(workspace), "--pst", str(truncated)
            )
            self._assert_error(result, "invalid_pst")

            missing = root / "does-not-exist.pst"
            result = run_cli(
                "preview", "--workspace", str(workspace), "--pst", str(missing)
            )
            self._assert_error(
                result, "pst_not_found", raw_secrets=["does-not-exist"]
            )

    def test_setup_and_address_errors_do_not_leak(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            workspace = root / "Workspace"
            workspace.mkdir()
            result = run_cli(
                "preview", "--workspace", str(workspace), "--pst", str(FIXTURE_PST)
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
                "preview", "--workspace", str(workspace), "--pst", str(FIXTURE_PST)
            )
            self._assert_error(result, "no_configured_addresses", raw_secrets=["SECRET-NAME"])

            (workspace / "profile" / "setup_state.json").write_text(
                "{not json: SECRET-BROKEN", encoding="utf-8"
            )
            result = run_cli(
                "preview", "--workspace", str(workspace), "--pst", str(FIXTURE_PST)
            )
            self._assert_error(result, "setup_invalid", raw_secrets=["SECRET-BROKEN"])


if __name__ == "__main__":
    unittest.main()
