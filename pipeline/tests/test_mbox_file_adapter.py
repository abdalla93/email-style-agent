"""Synthetic-fixture tests for the generic MBOX file Source Adapter."""

from __future__ import annotations

import email
import email.policy
import hashlib
import json
import os
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

PIPELINE_ROOT = Path(__file__).resolve().parent.parent
SCRIPTS_DIR = PIPELINE_ROOT / "scripts"
ADAPTER_SCRIPT = SCRIPTS_DIR / "mbox_file_adapter.py"
FIXTURE_DIR = PIPELINE_ROOT / "tests" / "fixtures" / "mbox_file"
if str(SCRIPTS_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPTS_DIR))

DEFAULT_ADDRESSES = ["mira@example.com", "mira.ar@example.org"]
RAW_SECRETS = [
    "mira@example.com",
    "mira.ar@example.org",
    "friend@example.net",
    "Synthetic MBOX body",
    "Synthetic MBOX sent",
    "Synthetic MBOX foreign",
    "Synthetic MBOX inbox",
    "Synthetic MBOX malformed body",
    "HTML MBOX part",
    "synthetic-attachment.txt",
    "U3ludGhldGljIE1CT1ggYXR0YWNobWVudA==",
    "مرحباً من صندوق البريد",
    "مرحباً مرة أخرى",
    "رسالة",
]


def make_workspace(root: Path, addresses: list[str] | None = DEFAULT_ADDRESSES) -> Path:
    workspace = root / "Workspace"
    (workspace / "profile").mkdir(parents=True, exist_ok=True)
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


def raw_message(headers: list[str], body: str) -> bytes:
    return ("\n".join(headers) + "\n\n" + body).encode("utf-8")


def simple_message(
    sender: str,
    subject: str = "Synthetic MBOX subject",
    body: str = "Synthetic MBOX body",
    *,
    message_id: str | None = "<msg@example.com>",
) -> bytes:
    headers = [
        f"From: {sender}",
        "To: friend@example.net",
        "Date: Mon, 01 Jan 2024 10:00:00 +0000",
        f"Subject: {subject}",
    ]
    if message_id is not None:
        headers.append(f"Message-ID: {message_id}")
    return raw_message(headers, body + "\n")


def mbox_bytes(*messages: bytes) -> bytes:
    pieces: list[bytes] = []
    for message in messages:
        block = message if message.endswith(b"\n") else message + b"\n"
        pieces.append(b"From sender@example.com Mon Jan 01 00:00:00 2024\n" + block)
    return b"".join(pieces)


def run_cli(*args: str) -> subprocess.CompletedProcess[str]:
    env = os.environ.copy()
    env["PYTHONUTF8"] = "1"
    env["PYTHONIOENCODING"] = "utf-8"
    return subprocess.run(
        [sys.executable, str(ADAPTER_SCRIPT), *args],
        capture_output=True,
        text=True,
        encoding="utf-8",
        env=env,
        timeout=60,
    )


def parse_single_json_line(result: subprocess.CompletedProcess[str]) -> dict:
    lines = [line for line in result.stdout.splitlines() if line.strip()]
    if len(lines) != 1:
        raise AssertionError(f"expected one JSON line, got {len(lines)} lines")
    return json.loads(lines[0])


def sha256_file(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def read_manifest(staging: Path) -> list[dict]:
    return [
        json.loads(line)
        for line in (staging / "import_manifest.jsonl")
        .read_text(encoding="utf-8")
        .splitlines()
        if line.strip()
    ]


class PreviewImportFlowTests(unittest.TestCase):
    def test_preview_and_import_fixture_preserve_originals_and_report_counts(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            workspace = make_workspace(root)
            export = root / "Sent.mbox"
            shutil.copyfile(FIXTURE_DIR / "Sent.mbox", export)
            before_hash = sha256_file(export)

            preview_result = run_cli(
                "preview", "--workspace", str(workspace), "--path", str(export)
            )
            self.assertEqual(preview_result.returncode, 0, preview_result.stderr)
            self.assertEqual(preview_result.stderr, "")
            preview = parse_single_json_line(preview_result)
            self.assertEqual(
                preview,
                {
                    "status": "ok",
                    "pstFileName": "Sent.mbox",
                    "configuredAddressCount": 2,
                    "totalMessageCount": 5,
                    "fromMatchMessageCount": 3,
                    "folders": [
                        {
                            "folder": "Sent.mbox",
                            "totalMessages": 5,
                            "fromMatchMessages": 3,
                            "candidateMessages": 3,
                            "candidate": True,
                        }
                    ],
                    "candidateFolderCount": 1,
                    "candidateMessageCount": 3,
                },
            )
            self.assertFalse((workspace / "data" / "private" / "eml").exists())
            for secret in RAW_SECRETS:
                self.assertNotIn(secret, preview_result.stdout + preview_result.stderr)

            staging = root / "staging"
            import_result = run_cli(
                "import",
                "--workspace",
                str(workspace),
                "--path",
                str(export),
                "--source-id",
                "src_mbox_0001",
                "--output-dir",
                str(staging),
                "--entry",
                "Sent.mbox",
            )
            self.assertEqual(import_result.returncode, 0, import_result.stderr)
            self.assertEqual(import_result.stderr, "")
            payload = parse_single_json_line(import_result)
            self.assertEqual(payload["status"], "ok")
            self.assertEqual(payload["sourceId"], "src_mbox_0001")
            self.assertEqual(payload["imported"], 2)
            self.assertEqual(payload["skipped"], 1)
            self.assertEqual(payload["dropped"], 2)
            self.assertEqual(payload["skipReasons"], {"from_mismatch": 1})
            self.assertEqual(
                payload["dropReasons"],
                {"message_unreadable": 1, "no_body": 1},
            )
            self.assertEqual(payload["folders"], ["Sent.mbox"])
            self.assertEqual(payload["emlDirectory"], "data/private/eml/src_mbox_0001")
            self.assertEqual(
                payload["manifestPath"],
                "data/private/eml/src_mbox_0001/import_manifest.jsonl",
            )
            for secret in RAW_SECRETS:
                self.assertNotIn(secret, import_result.stdout + import_result.stderr)

            eml_files = sorted(staging.glob("*.eml"))
            self.assertEqual(
                [path.name for path in eml_files],
                ["msg-0001.eml", "msg-0002.eml"],
            )
            rows = read_manifest(staging)
            self.assertEqual(len(rows), 5)
            for row in rows:
                self.assertEqual(row["source_id"], "src_mbox_0001")
                self.assertEqual(row["folder"], "Sent.mbox")
            imported_rows = [row for row in rows if row["status"] == "imported"]
            skipped_rows = [row for row in rows if row["status"] == "skipped"]
            dropped_rows = [row for row in rows if row["status"] == "dropped"]
            self.assertEqual(len(imported_rows), 2)
            self.assertEqual(len(skipped_rows), 1)
            self.assertEqual(len(dropped_rows), 2)
            self.assertEqual([row["reason"] for row in skipped_rows], ["from_mismatch"])
            self.assertEqual(
                sorted(row["reason"] for row in dropped_rows),
                ["message_unreadable", "no_body"],
            )
            for row in imported_rows:
                self.assertTrue((staging / row["eml_file"]).is_file())
                self.assertIsNone(row["reason"])
            for row in skipped_rows + dropped_rows:
                self.assertIsNone(row["eml_file"])
            manifest_text = (staging / "import_manifest.jsonl").read_text(encoding="utf-8")
            for secret in RAW_SECRETS:
                self.assertNotIn(secret, manifest_text)
            self.assertEqual(sha256_file(export), before_hash)
            self.assertEqual(export.read_bytes().count(b"From sender@example.com"), 5)

    def test_from_escaping_attachments_and_unicode_survive_conversion(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            workspace = make_workspace(root)

            export = root / "Sent.mbox"
            shutil.copyfile(FIXTURE_DIR / "Sent.mbox", export)
            staging = root / "staging-sent"
            result = run_cli(
                "import",
                "--workspace",
                str(workspace),
                "--path",
                str(export),
                "--source-id",
                "src_mbox_0001",
                "--output-dir",
                str(staging),
                "--entry",
                "Sent.mbox",
            )
            self.assertEqual(result.returncode, 0, result.stderr)
            first_bytes = (staging / "msg-0001.eml").read_bytes()
            first_text = first_bytes.decode("utf-8")
            normalized = first_text.replace("\r\n", "\n")
            self.assertIn(
                "Synthetic MBOX body one.\nمرحباً من صندوق البريد\nFrom the desk\n>From deep\n>Fromage stays\n",
                normalized,
            )
            self.assertNotIn("\n>From the desk\n", normalized)
            first = email.message_from_bytes(first_bytes, policy=email.policy.default)
            self.assertEqual(first["Subject"], "Synthetic MBOX sent one – رسالة")
            self.assertEqual(str(first["From"]), "Mira <mira@example.com>")
            parts = list(first.walk())
            plain = next(part for part in parts if part.get_content_type() == "text/plain")
            self.assertIn("مرحباً من صندوق البريد", plain.get_content())
            html = next(part for part in parts if part.get_content_type() == "text/html")
            self.assertIn("HTML MBOX part", html.get_content())
            self.assertIn("رسالة", html.get_content())
            attachments = [
                part for part in parts if part.get_content_disposition() == "attachment"
            ]
            self.assertEqual(len(attachments), 1)
            self.assertEqual(attachments[0].get_filename(), "synthetic-attachment.txt")
            self.assertEqual(
                attachments[0].get_payload(decode=True), b"Synthetic MBOX attachment"
            )

            unicode_export = root / "Sent-2.mbox"
            shutil.copyfile(FIXTURE_DIR / "Sent-2.mbox", unicode_export)
            unicode_staging = root / "staging-unicode"
            unicode_result = run_cli(
                "import",
                "--workspace",
                str(workspace),
                "--path",
                str(unicode_export),
                "--source-id",
                "src_mbox_0001",
                "--output-dir",
                str(unicode_staging),
                "--entry",
                "Sent-2.mbox",
            )
            self.assertEqual(unicode_result.returncode, 0, unicode_result.stderr)
            unicode_payload = parse_single_json_line(unicode_result)
            self.assertEqual(unicode_payload["imported"], 1)
            unicode_message = email.message_from_bytes(
                (unicode_staging / "msg-0001.eml").read_bytes(),
                policy=email.policy.default,
            )
            self.assertEqual(
                unicode_message["Subject"], "Synthetic MBOX sent three – تقرير"
            )
            self.assertIn("ميرا حنا", str(unicode_message["From"]))
            self.assertIn("mira.ar@example.org", str(unicode_message["From"]))
            unicode_plain = next(
                part
                for part in unicode_message.walk()
                if part.get_content_type() == "text/plain"
            )
            self.assertIn("Synthetic MBOX body three.", unicode_plain.get_content())
            self.assertIn("مرحباً مرة أخرى", unicode_plain.get_content())

    def test_split_mboxes_folder_scan_and_multi_file_selection(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            workspace = make_workspace(root)
            folder = root / "MailExport"
            shutil.copytree(FIXTURE_DIR, folder)
            before_hashes = {
                path.name: sha256_file(path) for path in sorted(folder.glob("*.mbox"))
            }

            folder_preview_result = run_cli(
                "preview", "--workspace", str(workspace), "--path", str(folder)
            )
            self.assertEqual(folder_preview_result.returncode, 0, folder_preview_result.stderr)
            folder_preview = parse_single_json_line(folder_preview_result)
            self.assertEqual(folder_preview["pstFileName"], "MailExport")
            self.assertEqual(folder_preview["configuredAddressCount"], 2)
            self.assertEqual(folder_preview["totalMessageCount"], 8)
            self.assertEqual(folder_preview["fromMatchMessageCount"], 5)
            self.assertEqual(folder_preview["candidateFolderCount"], 2)
            self.assertEqual(folder_preview["candidateMessageCount"], 4)
            self.assertEqual(
                [
                    (
                        item["folder"],
                        item["totalMessages"],
                        item["fromMatchMessages"],
                        item["candidateMessages"],
                        item["candidate"],
                    )
                    for item in folder_preview["folders"]
                ],
                [
                    ("Inbox.mbox", 2, 1, 0, False),
                    ("Sent-2.mbox", 1, 1, 1, True),
                    ("Sent.mbox", 5, 3, 3, True),
                ],
            )

            multi_preview_result = run_cli(
                "preview",
                "--workspace",
                str(workspace),
                "--path",
                str(folder / "Sent.mbox"),
                "--path",
                str(folder / "Sent-2.mbox"),
                "--path",
                str(folder / "Inbox.mbox"),
            )
            self.assertEqual(multi_preview_result.returncode, 0, multi_preview_result.stderr)
            multi_preview = parse_single_json_line(multi_preview_result)
            self.assertEqual(multi_preview["totalMessageCount"], 8)
            self.assertEqual(multi_preview["fromMatchMessageCount"], 5)
            self.assertEqual(multi_preview["candidateFolderCount"], 2)
            self.assertEqual(multi_preview["candidateMessageCount"], 4)
            self.assertEqual(
                {item["folder"] for item in multi_preview["folders"]},
                {"Sent.mbox", "Sent-2.mbox", "Inbox.mbox"},
            )

            staging = root / "staging-split"
            import_result = run_cli(
                "import",
                "--workspace",
                str(workspace),
                "--path",
                str(folder),
                "--source-id",
                "src_mbox_0001",
                "--output-dir",
                str(staging),
                "--entry",
                "Sent.mbox",
                "--entry",
                "Sent-2.mbox",
            )
            self.assertEqual(import_result.returncode, 0, import_result.stderr)
            payload = parse_single_json_line(import_result)
            self.assertEqual(payload["imported"], 3)
            self.assertEqual(payload["skipped"], 1)
            self.assertEqual(payload["dropped"], 2)
            self.assertEqual(payload["skipReasons"], {"from_mismatch": 1})
            self.assertEqual(
                payload["dropReasons"], {"message_unreadable": 1, "no_body": 1}
            )
            self.assertEqual(payload["folders"], ["Sent.mbox", "Sent-2.mbox"])
            self.assertEqual(len(list(staging.glob("*.eml"))), 3)
            rows = read_manifest(staging)
            self.assertEqual(len(rows), 6)
            self.assertEqual({row["folder"] for row in rows}, {"Sent.mbox", "Sent-2.mbox"})
            self.assertNotIn("Inbox.mbox", {row["folder"] for row in rows})

            only_part_staging = root / "staging-part"
            only_part = run_cli(
                "import",
                "--workspace",
                str(workspace),
                "--path",
                str(folder),
                "--source-id",
                "src_mbox_0001",
                "--output-dir",
                str(only_part_staging),
                "--entry",
                "Sent-2.mbox",
            )
            self.assertEqual(only_part.returncode, 0, only_part.stderr)
            only_payload = parse_single_json_line(only_part)
            self.assertEqual(only_payload["imported"], 1)
            self.assertEqual(only_payload["skipped"], 0)
            self.assertEqual(only_payload["dropped"], 0)
            self.assertEqual(only_payload["folders"], ["Sent-2.mbox"])
            self.assertEqual(len(list(only_part_staging.glob("*.eml"))), 1)

            self.assertEqual(
                {path.name: sha256_file(path) for path in sorted(folder.glob("*.mbox"))},
                before_hashes,
            )

    def test_explicit_non_sent_named_selection_skips_safely(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            workspace = make_workspace(root)
            folder = root / "MailExport"
            shutil.copytree(FIXTURE_DIR, folder)
            staging = root / "staging-mixed"
            result = run_cli(
                "import",
                "--workspace",
                str(workspace),
                "--path",
                str(folder),
                "--source-id",
                "src_mbox_0001",
                "--output-dir",
                str(staging),
                "--entry",
                "Sent.mbox",
                "--entry",
                "Inbox.mbox",
            )
            self.assertEqual(result.returncode, 0, result.stderr)
            payload = parse_single_json_line(result)
            self.assertEqual(payload["imported"], 2)
            self.assertEqual(payload["skipped"], 3)
            self.assertEqual(payload["dropped"], 2)
            self.assertEqual(
                payload["skipReasons"],
                {"from_mismatch": 2, "not_sent_named": 1},
            )
            rows = read_manifest(staging)
            self.assertEqual(len(rows), 7)
            self.assertEqual(
                sum(
                    1
                    for row in rows
                    if row["folder"] == "Inbox.mbox" and row["reason"] == "not_sent_named"
                ),
                1,
            )


class FailureAndSafetyTests(unittest.TestCase):
    def test_no_matches_non_mbox_missing_empty_and_folder_errors_are_safe(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            workspace = make_workspace(root)
            staging = root / "staging"

            missing = root / "missing.mbox"
            missing_result = run_cli(
                "preview", "--workspace", str(workspace), "--path", str(missing)
            )
            self.assertEqual(missing_result.returncode, 1)
            self.assertEqual(
                parse_single_json_line(missing_result),
                {"status": "error", "code": "export_not_found"},
            )
            self.assertEqual(missing_result.stderr, "")

            empty = root / "empty.mbox"
            empty.write_bytes(b"")
            empty_result = run_cli(
                "preview", "--workspace", str(workspace), "--path", str(empty)
            )
            self.assertEqual(empty_result.returncode, 1)
            self.assertEqual(
                parse_single_json_line(empty_result),
                {"status": "error", "code": "empty_export"},
            )

            not_mbox = root / "not-mbox.mbox"
            not_mbox.write_bytes(b"just some private text Synthetic MBOX body\n")
            not_mbox_result = run_cli(
                "preview", "--workspace", str(workspace), "--path", str(not_mbox)
            )
            self.assertEqual(not_mbox_result.returncode, 1)
            self.assertEqual(
                parse_single_json_line(not_mbox_result),
                {"status": "error", "code": "invalid_export"},
            )
            self.assertNotIn("Synthetic MBOX", not_mbox_result.stdout + not_mbox_result.stderr)

            unsupported = root / "export.txt"
            unsupported.write_bytes(mbox_bytes(simple_message("Mira <mira@example.com>")))
            unsupported_result = run_cli(
                "preview", "--workspace", str(workspace), "--path", str(unsupported)
            )
            self.assertEqual(unsupported_result.returncode, 1)
            self.assertEqual(
                parse_single_json_line(unsupported_result),
                {"status": "error", "code": "invalid_export"},
            )

            empty_folder = root / "EmptyFolder"
            empty_folder.mkdir()
            empty_folder_result = run_cli(
                "preview", "--workspace", str(workspace), "--path", str(empty_folder)
            )
            self.assertEqual(empty_folder_result.returncode, 1)
            self.assertEqual(
                parse_single_json_line(empty_folder_result),
                {"status": "error", "code": "empty_export"},
            )

            sent_no_match = root / "SentNoMatch.mbox"
            sent_no_match.write_bytes(
                mbox_bytes(
                    simple_message(
                        "Friend <friend@example.net>",
                        message_id="<no-match@example.com>",
                    )
                )
            )
            no_match_result = run_cli(
                "preview", "--workspace", str(workspace), "--path", str(sent_no_match)
            )
            self.assertEqual(no_match_result.returncode, 1)
            self.assertEqual(
                parse_single_json_line(no_match_result),
                {"status": "error", "code": "no_sent_candidates"},
            )
            for secret in RAW_SECRETS:
                self.assertNotIn(
                    secret, no_match_result.stdout + no_match_result.stderr
                )

            inbox_only = root / "InboxOnly.mbox"
            inbox_only.write_bytes(
                mbox_bytes(
                    simple_message(
                        "Mira <mira@example.com>",
                        message_id="<inbox-only@example.com>",
                    )
                )
            )
            inbox_only_result = run_cli(
                "preview", "--workspace", str(workspace), "--path", str(inbox_only)
            )
            self.assertEqual(inbox_only_result.returncode, 1)
            self.assertEqual(
                parse_single_json_line(inbox_only_result),
                {"status": "error", "code": "no_sent_candidates"},
            )

            import_no_match = run_cli(
                "import",
                "--workspace",
                str(workspace),
                "--path",
                str(sent_no_match),
                "--source-id",
                "src_mbox_0001",
                "--output-dir",
                str(staging),
                "--entry",
                "SentNoMatch.mbox",
            )
            self.assertEqual(import_no_match.returncode, 1)
            self.assertEqual(
                parse_single_json_line(import_no_match),
                {"status": "error", "code": "no_sent_candidates"},
            )
            self.assertFalse((staging / "import_manifest.jsonl").exists())
            self.assertEqual(list(staging.glob("*.eml")), [])
            self.assertFalse((workspace / "data" / "private" / "eml").exists())

            unknown_entry = run_cli(
                "import",
                "--workspace",
                str(workspace),
                "--path",
                str(sent_no_match),
                "--source-id",
                "src_mbox_0001",
                "--output-dir",
                str(staging),
                "--entry",
                "Missing.mbox",
            )
            self.assertEqual(unknown_entry.returncode, 1)
            self.assertEqual(
                parse_single_json_line(unknown_entry),
                {"status": "error", "code": "unknown_entry"},
            )

            valid = root / "Sent.mbox"
            shutil.copyfile(FIXTURE_DIR / "Sent.mbox", valid)
            no_selection = run_cli(
                "import",
                "--workspace",
                str(workspace),
                "--path",
                str(valid),
                "--source-id",
                "src_mbox_0001",
                "--output-dir",
                str(staging),
            )
            self.assertEqual(no_selection.returncode, 1)
            self.assertEqual(
                parse_single_json_line(no_selection),
                {"status": "error", "code": "no_folders_selected"},
            )

    def test_setup_errors_and_invalid_source_ids_are_clear_safe_errors(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            export = root / "Sent.mbox"
            shutil.copyfile(FIXTURE_DIR / "Sent.mbox", export)
            workspace = root / "Workspace"
            workspace.mkdir()
            missing_setup = run_cli(
                "preview", "--workspace", str(workspace), "--path", str(export)
            )
            self.assertEqual(missing_setup.returncode, 1)
            self.assertEqual(
                parse_single_json_line(missing_setup),
                {"status": "error", "code": "setup_missing"},
            )
            (workspace / "profile").mkdir()
            state_path = workspace / "profile" / "setup_state.json"
            state_path.write_text("{bad", encoding="utf-8")
            invalid_setup = run_cli(
                "preview", "--workspace", str(workspace), "--path", str(export)
            )
            self.assertEqual(invalid_setup.returncode, 1)
            self.assertEqual(
                parse_single_json_line(invalid_setup),
                {"status": "error", "code": "setup_invalid"},
            )
            state_path.write_text('{"addresses": []}', encoding="utf-8")
            no_addresses = run_cli(
                "preview", "--workspace", str(workspace), "--path", str(export)
            )
            self.assertEqual(no_addresses.returncode, 1)
            self.assertEqual(
                parse_single_json_line(no_addresses),
                {"status": "error", "code": "no_configured_addresses"},
            )
            make_workspace(root)
            staging = root / "staging"
            bad_source = run_cli(
                "import",
                "--workspace",
                str(workspace),
                "--path",
                str(export),
                "--source-id",
                "Bad Source!",
                "--output-dir",
                str(staging),
                "--entry",
                "Sent.mbox",
            )
            self.assertEqual(bad_source.returncode, 1)
            self.assertEqual(
                parse_single_json_line(bad_source),
                {"status": "error", "code": "invalid_source_id"},
            )


if __name__ == "__main__":
    unittest.main()
