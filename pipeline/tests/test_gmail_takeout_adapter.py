"""Synthetic-fixture tests for the Gmail / Google Workspace Takeout Adapter."""

from __future__ import annotations

import email
import email.policy
import hashlib
import io
import json
import os
import subprocess
import sys
import tarfile
import tempfile
import unittest
import zipfile
from pathlib import Path

PIPELINE_ROOT = Path(__file__).resolve().parent.parent
SCRIPTS_DIR = PIPELINE_ROOT / "scripts"
ADAPTER_SCRIPT = SCRIPTS_DIR / "gmail_takeout_adapter.py"
if str(SCRIPTS_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPTS_DIR))

import gmail_takeout_adapter  # noqa: E402
import mbox_common  # noqa: E402

DEFAULT_ADDRESSES = ["mira@example.com", "mira.ar@example.org"]
RAW_SECRETS = [
    "mira@example.com",
    "friend@example.net",
    "delegate@example.org",
    "Synthetic secret subject",
    "Synthetic secret body",
    "رسالة سرية",
    "Synthetic attachment content",
    "secret-attachment.txt",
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


def write_zip(path: Path, entries: dict[str, bytes]) -> Path:
    with zipfile.ZipFile(path, "w") as archive:
        for name, data in entries.items():
            archive.writestr(name, data)
    return path


def write_tgz(path: Path, entries: dict[str, bytes]) -> Path:
    with tarfile.open(path, "w:gz") as archive:
        for name, data in entries.items():
            info = tarfile.TarInfo(name)
            info.size = len(data)
            archive.addfile(info, io.BytesIO(data))
    return path


def simple_message(
    sender: str,
    subject: str = "Synthetic secret subject",
    body: str = "Synthetic secret body",
    *,
    labels: str | None = "Sent",
    message_id: str | None = "<msg@example.com>",
    date: str = "Mon, 01 Jan 2024 10:00:00 +0000",
) -> bytes:
    headers = [f"From: {sender}", f"To: friend@example.net", f"Subject: {subject}"]
    if date:
        headers.append(f"Date: {date}")
    if message_id:
        headers.append(f"Message-ID: {message_id}")
    if labels is not None:
        headers.append(f"X-Gmail-Labels: {labels}")
    return raw_message(headers, body + "\n")


def unicode_attachment_message() -> bytes:
    message = email.message.EmailMessage(policy=email.policy.SMTP)
    message["From"] = "Mira <mira@example.com>"
    message["To"] = "friend@example.net"
    message["Subject"] = "Synthetic secret subject – رسالة سرية"
    message["Date"] = "Mon, 01 Jan 2024 10:05:00 +0000"
    message["Message-ID"] = "<unicode-flow@example.com>"
    message["X-Gmail-Labels"] = (
        'Sent,Important,"Folder, Name",مهم, "Quoted, ""Comma"""'
    )
    message.set_content("Synthetic secret body\nمرحباً بالعالم\n", charset="utf-8")
    message.add_alternative(
        "<html><body><p>رسالة سرية</p><p>HTML body</p></body></html>",
        subtype="html",
        charset="utf-8",
    )
    message.add_attachment(
        b"Synthetic attachment content",
        maintype="text",
        subtype="plain",
        filename="secret-attachment.txt",
    )
    return message.as_bytes(policy=email.policy.SMTP)


class PreviewImportFlowTests(unittest.TestCase):
    def test_preview_and_import_use_labels_plus_from_rule_and_preserve_content(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            workspace = make_workspace(root)
            export = root / "Sent.mbox"
            export.write_bytes(
                mbox_bytes(
                    unicode_attachment_message(),
                    simple_message(
                        "Friend <friend@example.net>",
                        labels="Sent",
                        message_id="<friend-sent@example.com>",
                    ),
                    simple_message(
                        "Mira <mira@example.com>",
                        labels="Inbox",
                        message_id="<inbox-only@example.com>",
                    ),
                    simple_message(
                        "Mira <mira@example.com>",
                        labels='Sent,Important,"Label, With Comma"',
                        message_id="<second-sent@example.com>",
                    ),
                )
            )
            before_hash = sha256_file(export)

            preview_result = run_cli(
                "preview", "--workspace", str(workspace), "--path", str(export)
            )
            self.assertEqual(preview_result.returncode, 0, preview_result.stderr)
            self.assertEqual(preview_result.stderr, "")
            preview = parse_single_json_line(preview_result)
            self.assertEqual(preview["status"], "ok")
            self.assertEqual(preview["configuredAddressCount"], 2)
            self.assertEqual(preview["totalMessageCount"], 4)
            self.assertEqual(preview["sentLabelMessageCount"], 3)
            self.assertEqual(preview["fromMatchMessageCount"], 3)
            self.assertEqual(preview["candidateFolderCount"], 1)
            self.assertEqual(preview["candidateMessageCount"], 2)
            self.assertEqual(
                preview["folders"],
                [
                    {
                        "folder": "Sent.mbox",
                        "totalMessages": 4,
                        "fromMatchMessages": 3,
                        "sentLabelMessages": 3,
                        "candidateMessages": 2,
                        "candidate": True,
                    }
                ],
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
                "src_gmail_0001",
                "--output-dir",
                str(staging),
                "--entry",
                "Sent.mbox",
            )
            self.assertEqual(import_result.returncode, 0, import_result.stderr)
            self.assertEqual(import_result.stderr, "")
            payload = parse_single_json_line(import_result)
            self.assertEqual(payload["status"], "ok")
            self.assertEqual(payload["sourceId"], "src_gmail_0001")
            self.assertEqual(payload["imported"], 2)
            self.assertEqual(payload["skipped"], 2)
            self.assertEqual(payload["dropped"], 0)
            self.assertEqual(
                payload["skipReasons"],
                {"from_mismatch": 1, "sent_label_mismatch": 1},
            )
            self.assertEqual(payload["dropReasons"], {})
            self.assertEqual(payload["folders"], ["Sent.mbox"])
            self.assertEqual(payload["emlDirectory"], "data/private/eml/src_gmail_0001")
            self.assertEqual(
                payload["manifestPath"],
                "data/private/eml/src_gmail_0001/import_manifest.jsonl",
            )
            for secret in RAW_SECRETS:
                self.assertNotIn(secret, import_result.stdout + import_result.stderr)

            eml_files = sorted(staging.glob("*.eml"))
            self.assertEqual([path.name for path in eml_files], ["msg-0001.eml", "msg-0002.eml"])
            first = email.message_from_bytes(
                eml_files[0].read_bytes(), policy=email.policy.default
            )
            self.assertEqual(first["Subject"], "Synthetic secret subject – رسالة سرية")
            self.assertTrue(first["Message-ID"])
            parts = list(first.walk())
            plain = next(part for part in parts if part.get_content_type() == "text/plain")
            self.assertIn("مرحباً بالعالم", plain.get_content())
            html = next(part for part in parts if part.get_content_type() == "text/html")
            self.assertIn("رسالة سرية", html.get_content())
            attachments = [
                part for part in parts if part.get_content_disposition() == "attachment"
            ]
            self.assertEqual(len(attachments), 1)
            self.assertEqual(attachments[0].get_filename(), "secret-attachment.txt")
            self.assertEqual(
                attachments[0].get_payload(decode=True),
                b"Synthetic attachment content",
            )
            second = email.message_from_bytes(
                eml_files[1].read_bytes(), policy=email.policy.default
            )
            self.assertIn("Label, With Comma", str(second["X-Gmail-Labels"]))
            self.assertIn("Sent", str(second["X-Gmail-Labels"]))

            manifest_path = staging / "import_manifest.jsonl"
            rows = [
                json.loads(line)
                for line in manifest_path.read_text(encoding="utf-8").splitlines()
                if line.strip()
            ]
            self.assertEqual(len(rows), 4)
            for row in rows:
                self.assertEqual(row["source_id"], "src_gmail_0001")
                self.assertEqual(row["folder"], "Sent.mbox")
            imported_rows = [row for row in rows if row["status"] == "imported"]
            skipped_rows = [row for row in rows if row["status"] == "skipped"]
            self.assertEqual(len(imported_rows), 2)
            self.assertEqual(len(skipped_rows), 2)
            self.assertEqual(
                sorted(row["reason"] for row in skipped_rows),
                ["from_mismatch", "sent_label_mismatch"],
            )
            for row in imported_rows:
                self.assertTrue((staging / row["eml_file"]).is_file())
                self.assertIsNone(row["reason"])
            manifest_text = manifest_path.read_text(encoding="utf-8")
            for secret in RAW_SECRETS:
                self.assertNotIn(secret, manifest_text)
            self.assertEqual(sha256_file(export), before_hash)
            self.assertEqual(export.read_bytes().count(b"From sender@example.com"), 4)

    def test_mbox_from_escaping_survives_conversion(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            workspace = make_workspace(root)
            export = root / "Sent.mbox"
            message = raw_message(
                [
                    "From: Mira <mira@example.com>",
                    "Subject: Synthetic secret subject",
                    "Message-ID: <escaping@example.com>",
                    "X-Gmail-Labels: Sent",
                    "Content-Type: text/plain; charset=utf-8",
                ],
                "Synthetic secret body\n>From the desk\n>>From deep\n>Fromage stays\n",
            )
            export.write_bytes(mbox_bytes(message))
            staging = root / "staging"
            result = run_cli(
                "import",
                "--workspace",
                str(workspace),
                "--path",
                str(export),
                "--source-id",
                "src_gmail_0001",
                "--output-dir",
                str(staging),
                "--entry",
                "Sent.mbox",
            )
            self.assertEqual(result.returncode, 0, result.stderr)
            eml = (staging / "msg-0001.eml").read_text(encoding="utf-8")
            self.assertIn(
                "Synthetic secret body\nFrom the desk\n>From deep\n>Fromage stays\n",
                eml,
            )
            self.assertNotIn("\n>From the desk", eml)

    def test_fallback_applies_only_when_labels_header_is_absent_and_export_is_sent_named(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            workspace = make_workspace(root)
            no_header_sent = root / "Sent.mbox"
            no_header_sent.write_bytes(
                mbox_bytes(
                    simple_message(
                        "Mira <mira@example.com>",
                        labels=None,
                        message_id="<fallback-1@example.com>",
                    ),
                    simple_message(
                        "Friend <friend@example.net>",
                        labels=None,
                        message_id="<fallback-2@example.com>",
                    ),
                )
            )
            preview_result = run_cli(
                "preview",
                "--workspace",
                str(workspace),
                "--path",
                str(no_header_sent),
            )
            self.assertEqual(preview_result.returncode, 0, preview_result.stderr)
            preview = parse_single_json_line(preview_result)
            self.assertEqual(preview["totalMessageCount"], 2)
            self.assertEqual(preview["sentLabelMessageCount"], 0)
            self.assertEqual(preview["fromMatchMessageCount"], 1)
            self.assertEqual(preview["candidateMessageCount"], 1)
            staging = root / "staging"
            import_result = run_cli(
                "import",
                "--workspace",
                str(workspace),
                "--path",
                str(no_header_sent),
                "--source-id",
                "src_gmail_0001",
                "--output-dir",
                str(staging),
                "--entry",
                "Sent.mbox",
            )
            self.assertEqual(import_result.returncode, 0, import_result.stderr)
            payload = parse_single_json_line(import_result)
            self.assertEqual(payload["imported"], 1)
            self.assertEqual(payload["skipped"], 1)
            self.assertEqual(payload["skipReasons"], {"from_mismatch": 1})

            none_sent_named = root / "AllMail.mbox"
            none_sent_named.write_bytes(
                mbox_bytes(
                    simple_message(
                        "Mira <mira@example.com>",
                        labels=None,
                        message_id="<fallback-3@example.com>",
                    )
                )
            )
            error_result = run_cli(
                "preview",
                "--workspace",
                str(workspace),
                "--path",
                str(none_sent_named),
            )
            self.assertEqual(error_result.returncode, 1)
            self.assertEqual(
                parse_single_json_line(error_result),
                {"status": "error", "code": "no_sent_candidates"},
            )

            empty_labels_header = root / "SentEmptyLabels.mbox"
            empty_labels_header.write_bytes(
                mbox_bytes(
                    simple_message(
                        "Mira <mira@example.com>",
                        labels="",
                        message_id="<fallback-4@example.com>",
                    )
                )
            )
            empty_result = run_cli(
                "preview",
                "--workspace",
                str(workspace),
                "--path",
                str(empty_labels_header),
            )
            self.assertEqual(empty_result.returncode, 1)
            self.assertEqual(
                parse_single_json_line(empty_result),
                {"status": "error", "code": "no_sent_candidates"},
            )
            self.assertFalse((workspace / "data" / "private" / "eml").exists())


class SplitArchiveTests(unittest.TestCase):
    def split_messages(self) -> tuple[bytes, bytes]:
        m1 = simple_message(
            "Mira <mira@example.com>",
            body="Synthetic secret body one\n",
            labels="Sent,Important",
            message_id="<split-1@example.com>",
        )
        m2 = simple_message(
            "Mira <mira@example.com>",
            body="Synthetic secret body two\n",
            labels="Sent",
            message_id=None,
        )
        m3 = simple_message(
            "Mira <mira@example.com>",
            body="Synthetic secret body three\n",
            labels="Sent",
            message_id="<split-3@example.com>",
        )
        m4 = simple_message(
            "Friend <friend@example.net>",
            body="Synthetic secret body four\n",
            labels="Sent",
            message_id="<split-4@example.com>",
        )
        all_mail = mbox_bytes(
            m1,
            simple_message(
                "Mira <mira@example.com>",
                body="Synthetic secret body two\n",
                labels="Sent,All Mail",
                message_id=None,
            ),
            m4,
        )
        sent = mbox_bytes(m1, m2, m3)
        return all_mail, sent

    def test_zip_split_archive_dedupes_by_message_id_and_fallback_across_entries(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            workspace = make_workspace(root)
            all_mail, sent = self.split_messages()
            archive = write_zip(
                root / "split-takeout.zip",
                {
                    "Takeout/Mail/AllMail.mbox": all_mail,
                    "Takeout/Mail/Sent.mbox": sent,
                },
            )
            original_bytes = archive.read_bytes()
            preview_result = run_cli(
                "preview", "--workspace", str(workspace), "--path", str(archive)
            )
            self.assertEqual(preview_result.returncode, 0, preview_result.stderr)
            preview = parse_single_json_line(preview_result)
            self.assertEqual(preview["totalMessageCount"], 6)
            self.assertEqual(preview["sentLabelMessageCount"], 6)
            self.assertEqual(preview["fromMatchMessageCount"], 5)
            self.assertEqual(preview["candidateMessageCount"], 3)
            self.assertEqual(preview["candidateFolderCount"], 2)
            entries = {item["folder"]: item for item in preview["folders"]}
            self.assertEqual(
                set(entries),
                {
                    "split-takeout.zip/Takeout/Mail/AllMail.mbox",
                    "split-takeout.zip/Takeout/Mail/Sent.mbox",
                },
            )
            for item in entries.values():
                self.assertEqual(item["totalMessages"], 3)
                self.assertTrue(item["candidate"])
            self.assertEqual(
                entries["split-takeout.zip/Takeout/Mail/AllMail.mbox"][
                    "candidateMessages"
                ],
                2,
            )
            self.assertEqual(
                entries["split-takeout.zip/Takeout/Mail/Sent.mbox"]["candidateMessages"],
                3,
            )

            staging = root / "staging"
            args = [
                "import",
                "--workspace",
                str(workspace),
                "--path",
                str(archive),
                "--source-id",
                "src_gmail_0001",
                "--output-dir",
                str(staging),
            ]
            for item in preview["folders"]:
                args.extend(["--entry", item["folder"]])
            import_result = run_cli(*args)
            self.assertEqual(import_result.returncode, 0, import_result.stderr)
            payload = parse_single_json_line(import_result)
            self.assertEqual(payload["imported"], 3)
            self.assertEqual(payload["skipped"], 3)
            self.assertEqual(payload["dropped"], 0)
            self.assertEqual(
                payload["skipReasons"],
                {"duplicate_message": 2, "from_mismatch": 1},
            )
            self.assertEqual(len(list(staging.glob("*.eml"))), 3)
            rows = [
                json.loads(line)
                for line in (staging / "import_manifest.jsonl")
                .read_text(encoding="utf-8")
                .splitlines()
                if line.strip()
            ]
            self.assertEqual(len(rows), 6)
            self.assertEqual(
                sum(1 for row in rows if row["reason"] == "duplicate_message"), 2
            )
            for row in rows:
                self.assertTrue(
                    row["folder"].startswith("split-takeout.zip/Takeout/Mail/")
                )
            self.assertEqual(archive.read_bytes(), original_bytes)

    def test_tgz_split_archive_multiple_files_folders_and_cleanup_are_supported(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            workspace = make_workspace(root)
            m1 = simple_message(
                "Mira <mira@example.com>", message_id="<tgz-1@example.com>"
            )
            m2 = simple_message(
                "Mira <mira@example.com>", message_id="<tgz-2@example.com>"
            )
            archive = write_tgz(
                root / "split.tgz",
                {
                    "Takeout/Mail/Sent.mbox": mbox_bytes(m1),
                    "Takeout/Mail/Sent 2.mbox": mbox_bytes(m1, m2),
                },
            )
            original_archive = archive.read_bytes()

            probe = root / "probe-temp"
            probe.mkdir()
            previous_tempdir = tempfile.tempdir
            tempfile.tempdir = str(probe)
            try:
                preview = gmail_takeout_adapter.inspect_gmail(
                    workspace, [str(archive)]
                )
                self.assertEqual(preview["candidateMessageCount"], 2)
                self.assertEqual(preview["totalMessageCount"], 3)
                self.assertEqual(
                    sorted(path.name for path in probe.iterdir()), []
                )

                staging = root / "staging"
                payload = gmail_takeout_adapter.import_gmail(
                    workspace,
                    [str(archive)],
                    "src_gmail_0001",
                    [item["folder"] for item in preview["folders"]],
                    staging,
                )
                self.assertEqual(payload["imported"], 2)
                self.assertEqual(payload["skipped"], 1)
                self.assertEqual(payload["skipReasons"], {"duplicate_message": 1})
                self.assertEqual(
                    sorted(path.name for path in probe.iterdir()), []
                )
            finally:
                tempfile.tempdir = previous_tempdir
            self.assertEqual(archive.read_bytes(), original_archive)

            part1 = root / "part1.mbox"
            part2 = root / "part2.mbox"
            part1.write_bytes(mbox_bytes(m1))
            part2.write_bytes(mbox_bytes(m2))
            multi_preview = gmail_takeout_adapter.inspect_gmail(
                workspace, [str(part1), str(part2)]
            )
            self.assertEqual(multi_preview["candidateMessageCount"], 2)
            self.assertEqual(
                sorted(item["folder"] for item in multi_preview["folders"]),
                ["part1.mbox", "part2.mbox"],
            )

            folder = root / "TakeoutFolder"
            (folder / "Mail").mkdir(parents=True)
            (folder / "Mail" / "Sent.mbox").write_bytes(mbox_bytes(m1))
            (folder / "Mail" / "All Mail.mbox").write_bytes(mbox_bytes(m1, m2))
            folder_preview = gmail_takeout_adapter.inspect_gmail(
                workspace, [str(folder)]
            )
            self.assertEqual(folder_preview["candidateMessageCount"], 2)
            self.assertEqual(
                sorted(item["folder"] for item in folder_preview["folders"]),
                ["Mail/All Mail.mbox", "Mail/Sent.mbox"],
            )


class FailureAndSafetyTests(unittest.TestCase):
    def test_malformed_and_bodyless_messages_are_dropped_with_reasons(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            workspace = make_workspace(root)
            export = root / "Sent.mbox"
            export.write_bytes(
                mbox_bytes(
                    b"not a header at all\n\nSynthetic secret body\n",
                    raw_message(
                        ["From: Mira <mira@example.com>", "X-Gmail-Labels: Sent"], ""
                    ),
                    simple_message(
                        "Mira <mira@example.com>", message_id="<valid@example.com>"
                    ),
                )
            )
            staging = root / "staging"
            result = run_cli(
                "import",
                "--workspace",
                str(workspace),
                "--path",
                str(export),
                "--source-id",
                "src_gmail_0001",
                "--output-dir",
                str(staging),
                "--entry",
                "Sent.mbox",
            )
            self.assertEqual(result.returncode, 0, result.stderr)
            payload = parse_single_json_line(result)
            self.assertEqual(payload["imported"], 1)
            self.assertEqual(payload["skipped"], 0)
            self.assertEqual(payload["dropped"], 2)
            self.assertEqual(
                payload["dropReasons"], {"message_unreadable": 1, "no_body": 1}
            )
            rows = [
                json.loads(line)
                for line in (staging / "import_manifest.jsonl")
                .read_text(encoding="utf-8")
                .splitlines()
                if line.strip()
            ]
            self.assertEqual(
                sorted(row["reason"] for row in rows if row["status"] == "dropped"),
                ["message_unreadable", "no_body"],
            )
            self.assertEqual(len(list(staging.glob("*.eml"))), 1)

    def test_missing_empty_corrupt_and_unsafe_archives_return_safe_codes(self):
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
            not_mbox.write_bytes(b"just some private text Synthetic secret body\n")
            not_mbox_result = run_cli(
                "preview", "--workspace", str(workspace), "--path", str(not_mbox)
            )
            self.assertEqual(not_mbox_result.returncode, 1)
            self.assertEqual(
                parse_single_json_line(not_mbox_result),
                {"status": "error", "code": "invalid_export"},
            )

            unsupported = root / "export.txt"
            unsupported.write_bytes(b"hello")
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
                "preview",
                "--workspace",
                str(workspace),
                "--path",
                str(empty_folder),
            )
            self.assertEqual(empty_folder_result.returncode, 1)
            self.assertEqual(
                parse_single_json_line(empty_folder_result),
                {"status": "error", "code": "empty_export"},
            )

            empty_zip = write_zip(root / "empty.zip", {"readme.txt": b"no mail"})
            empty_zip_result = run_cli(
                "preview", "--workspace", str(workspace), "--path", str(empty_zip)
            )
            self.assertEqual(empty_zip_result.returncode, 1)
            self.assertEqual(
                parse_single_json_line(empty_zip_result),
                {"status": "error", "code": "empty_export"},
            )

            corrupt_zip = root / "corrupt.zip"
            corrupt_zip.write_bytes(b"PK-not-a-real-zip Synthetic secret body")
            corrupt_zip_result = run_cli(
                "preview",
                "--workspace",
                str(workspace),
                "--path",
                str(corrupt_zip),
            )
            self.assertEqual(corrupt_zip_result.returncode, 1)
            self.assertEqual(
                parse_single_json_line(corrupt_zip_result),
                {"status": "error", "code": "invalid_archive"},
            )
            for text in (
                corrupt_zip_result.stdout + corrupt_zip_result.stderr
            ):
                self.assertNotIn("corrupt.zip", text)
                self.assertNotIn("Synthetic secret body", text)

            corrupt_tgz = root / "corrupt.tgz"
            corrupt_tgz.write_bytes(b"not a tarball")
            corrupt_tgz_result = run_cli(
                "preview",
                "--workspace",
                str(workspace),
                "--path",
                str(corrupt_tgz),
            )
            self.assertEqual(corrupt_tgz_result.returncode, 1)
            self.assertEqual(
                parse_single_json_line(corrupt_tgz_result),
                {"status": "error", "code": "invalid_archive"},
            )

            probe = root / "probe-temp"
            probe.mkdir()
            previous_tempdir = tempfile.tempdir
            tempfile.tempdir = str(probe)
            try:
                traversal_zip = write_zip(
                    root / "traversal.zip",
                    {
                        "../evil.mbox": mbox_bytes(
                            simple_message("Mira <mira@example.com>")
                        )
                    },
                )
                with self.assertRaises(mbox_common.MboxDomainError) as caught:
                    gmail_takeout_adapter.inspect_gmail(
                        workspace, [str(traversal_zip)]
                    )
                self.assertEqual(caught.exception.code, "invalid_archive")
                self.assertFalse((root / "evil.mbox").exists())

                traversal_tgz = write_tgz(
                    root / "traversal.tgz",
                    {
                        "../../evil-tar.mbox": mbox_bytes(
                            simple_message("Mira <mira@example.com>")
                        )
                    },
                )
                with self.assertRaises(mbox_common.MboxDomainError) as caught:
                    gmail_takeout_adapter.inspect_gmail(
                        workspace, [str(traversal_tgz)]
                    )
                self.assertEqual(caught.exception.code, "invalid_archive")
                self.assertFalse((root / "evil-tar.mbox").exists())
                self.assertFalse((root.parent / "evil-tar.mbox").exists())

                symlink_archive = root / "symlink.tgz"
                with tarfile.open(symlink_archive, "w:gz") as tar:
                    info = tarfile.TarInfo("Takeout/Mail/Sent.mbox")
                    info.type = tarfile.SYMTYPE
                    info.linkname = "../../evil.mbox"
                    tar.addfile(info)
                with self.assertRaises(mbox_common.MboxDomainError) as caught:
                    gmail_takeout_adapter.inspect_gmail(
                        workspace, [str(symlink_archive)]
                    )
                self.assertEqual(caught.exception.code, "invalid_archive")

                corrupt_inside_zip = write_zip(
                    root / "inside.zip",
                    {"Takeout/Mail/Bad.mbox": b"not an mbox Synthetic secret body\n"},
                )
                with self.assertRaises(mbox_common.MboxDomainError) as caught:
                    gmail_takeout_adapter.inspect_gmail(
                        workspace, [str(corrupt_inside_zip)]
                    )
                self.assertEqual(caught.exception.code, "invalid_export")
                self.assertEqual(
                    sorted(path.name for path in probe.iterdir()), []
                )
            finally:
                tempfile.tempdir = previous_tempdir
            for path in [
                missing,
                empty,
                not_mbox,
                unsupported,
                empty_zip,
                corrupt_zip,
                corrupt_tgz,
            ]:
                if path.exists():
                    for secret in RAW_SECRETS:
                        self.assertNotIn(secret, path.name)

    def test_setup_errors_and_zero_matches_are_clear_safe_errors(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            workspace = root / "Workspace"
            workspace.mkdir()
            export = root / "Sent.mbox"
            export.write_bytes(
                mbox_bytes(
                    simple_message(
                        "Mira <mira@example.com>",
                        labels="Inbox",
                        message_id="<inbox@example.com>",
                    )
                )
            )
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
            no_candidates = run_cli(
                "preview", "--workspace", str(workspace), "--path", str(export)
            )
            self.assertEqual(no_candidates.returncode, 1)
            self.assertEqual(
                parse_single_json_line(no_candidates),
                {"status": "error", "code": "no_sent_candidates"},
            )
            staging = root / "staging"
            import_no_candidates = run_cli(
                "import",
                "--workspace",
                str(workspace),
                "--path",
                str(export),
                "--source-id",
                "src_gmail_0001",
                "--output-dir",
                str(staging),
                "--entry",
                "Sent.mbox",
            )
            self.assertEqual(import_no_candidates.returncode, 1)
            self.assertEqual(
                parse_single_json_line(import_no_candidates),
                {"status": "error", "code": "no_sent_candidates"},
            )
            self.assertFalse((workspace / "data" / "private" / "eml").exists())
            unknown_entry = run_cli(
                "import",
                "--workspace",
                str(workspace),
                "--path",
                str(root / "missing.mbox"),
                "--source-id",
                "src_gmail_0001",
                "--output-dir",
                str(staging),
                "--entry",
                "Sent.mbox",
            )
            self.assertEqual(unknown_entry.returncode, 1)
            self.assertEqual(
                parse_single_json_line(unknown_entry),
                {"status": "error", "code": "export_not_found"},
            )


if __name__ == "__main__":
    unittest.main()
