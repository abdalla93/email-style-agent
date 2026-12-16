"""Synthetic-fixture tests for the Thunderbird local profile Source Adapter."""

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
from unittest import mock

PIPELINE_ROOT = Path(__file__).resolve().parent.parent
SCRIPTS_DIR = PIPELINE_ROOT / "scripts"
ADAPTER_SCRIPT = SCRIPTS_DIR / "thunderbird_adapter.py"
if str(SCRIPTS_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPTS_DIR))

import thunderbird_adapter  # noqa: E402
import mbox_common  # noqa: E402

DEFAULT_ADDRESSES = ["mira@example.com", "mira.ar@example.org"]
RAW_SECRETS = [
    "mira@example.com",
    "mira.ar@example.org",
    "friend@example.net",
    "Synthetic Thunderbird subject",
    "Synthetic Thunderbird body",
    "رسالة سرية",
    "Synthetic attachment content",
    "secret-attachment.txt",
    "PRIVATE-PASSWORD-STORE",
    "PRIVATE-KEY4-DATABASE",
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


def tree_snapshot(root: Path) -> dict[str, tuple[str, int]]:
    snapshot: dict[str, tuple[str, int]] = {}
    for path in sorted(root.rglob("*")):
        if path.is_file():
            digest = hashlib.sha256(path.read_bytes()).hexdigest()
            snapshot[path.relative_to(root).as_posix()] = (
                digest,
                path.stat().st_size,
            )
    return snapshot


def simple_message(
    sender: str,
    subject: str = "Synthetic Thunderbird subject",
    body: str = "Synthetic Thunderbird body",
    *,
    message_id: str | None = "<tb@example.com>",
    date: str = "Mon, 01 Jan 2024 10:00:00 +0000",
) -> bytes:
    headers = [f"From: {sender}", "To: friend@example.net", f"Subject: {subject}"]
    if date:
        headers.append(f"Date: {date}")
    if message_id:
        headers.append(f"Message-ID: {message_id}")
    return raw_message(headers, body + "\n")


def unicode_attachment_message() -> bytes:
    message = email.message.EmailMessage(policy=email.policy.SMTP)
    message["From"] = "Mira <mira@example.com>"
    message["To"] = "friend@example.net"
    message["Subject"] = "Synthetic Thunderbird subject – رسالة سرية"
    message["Date"] = "Mon, 01 Jan 2024 10:05:00 +0000"
    message["Message-ID"] = "<unicode-thunderbird@example.com>"
    message.set_content(
        "Synthetic Thunderbird body\nمرحباً بالعالم\n>From the desk\n",
        charset="utf-8",
    )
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


def build_thunderbird_profile(root: Path) -> Path:
    """Create a synthetic Thunderbird profile tree with Sent and non-Sent files."""
    profile = root / "abcdef.default-release"
    local = profile / "Mail" / "Local Folders"
    imap = profile / "ImapMail" / "imap.example.com"
    local.mkdir(parents=True, exist_ok=True)
    imap.mkdir(parents=True, exist_ok=True)

    local.joinpath("Sent").write_bytes(
        mbox_bytes(
            unicode_attachment_message(),
            simple_message(
                "Friend <friend@example.net>",
                message_id="<friend-in-sent@example.com>",
            ),
            simple_message(
                "Mira <mira@example.com>",
                body="Synthetic Thunderbird body two.",
                message_id="<mira-sent-two@example.com>",
            ),
        )
    )
    local.joinpath("Sent.msf").write_bytes(b"PRIVATE-MSFF-INDEX")
    local.joinpath("Inbox").write_bytes(
        mbox_bytes(
            simple_message(
                "Mira <mira@example.com>",
                body="Inbox body must not be imported.",
                message_id="<inbox@example.com>",
            ),
            simple_message(
                "Friend <friend@example.net>",
                body="Inbox friend body.",
                message_id="<inbox-friend@example.com>",
            ),
        )
    )
    local.joinpath("Unsent Messages").write_bytes(
        mbox_bytes(
            simple_message(
                "Mira <mira@example.com>",
                body="Draft body must not be imported.",
                message_id="<draft@example.com>",
            )
        )
    )
    local.joinpath("notes.txt").write_text("not a mailbox\n", encoding="utf-8")
    local.joinpath("Sent.mbox.bak").write_text("not a mailbox\n", encoding="utf-8")

    imap.joinpath("Sent Items").write_bytes(
        mbox_bytes(
            simple_message(
                "Mira Hanna <MIRA@example.com>",
                body="Synthetic Thunderbird body from Sent Items.",
                message_id="<sent-items-one@example.com>",
            ),
            simple_message(
                "Friend <friend@example.net>",
                body="Friend message in Sent Items.",
                message_id="<sent-items-friend@example.com>",
            ),
            raw_message(
                [
                    "From: Mira <mira@example.com>",
                    "To: friend@example.net",
                    "Subject: Bodyless Sent Items message",
                    "Date: Mon, 01 Jan 2024 10:06:00 +0000",
                    "Message-ID: <sent-items-bodyless@example.com>",
                ],
                "",
            ),
        )
    )
    imap.joinpath("Sent Items.msf").write_bytes(b"PRIVATE-MSFF-INDEX-2")
    imap.joinpath("INBOX").write_bytes(
        mbox_bytes(
            simple_message(
                "Mira <mira@example.com>",
                body="IMAP inbox body must not be imported.",
                message_id="<imap-inbox@example.com>",
            )
        )
    )

    profile.joinpath("prefs.js").write_text(
        'user_pref("mail.accountmanager.accounts", "account1");\n', encoding="utf-8"
    )
    profile.joinpath("logins.json").write_text(
        '{"logins": [{"password": "PRIVATE-PASSWORD-STORE"}]}\n', encoding="utf-8"
    )
    profile.joinpath("key4.db").write_bytes(b"PRIVATE-KEY4-DATABASE")
    profile.joinpath("parent.lock").write_text("lock sentinel", encoding="utf-8")
    return profile


class ThunderbirdProfilePreviewImportTests(unittest.TestCase):
    def test_preview_lists_only_sent_named_mbox_candidates_without_writing(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            workspace = make_workspace(root)
            profile = build_thunderbird_profile(root)
            before = tree_snapshot(profile)

            result = run_cli(
                "preview", "--workspace", str(workspace), "--path", str(profile)
            )
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(result.stderr, "")
            preview = parse_single_json_line(result)
            self.assertEqual(preview["status"], "ok")
            self.assertEqual(preview["configuredAddressCount"], 2)
            self.assertEqual(preview["totalMessageCount"], 6)
            self.assertEqual(preview["fromMatchMessageCount"], 4)
            self.assertEqual(preview["candidateFolderCount"], 2)
            self.assertEqual(preview["candidateMessageCount"], 4)
            entries = {item["folder"]: item for item in preview["folders"]}
            self.assertEqual(
                sorted(entries),
                ["ImapMail/imap.example.com/Sent Items", "Mail/Local Folders/Sent"],
            )
            sent = entries["Mail/Local Folders/Sent"]
            self.assertEqual(sent["totalMessages"], 3)
            self.assertEqual(sent["fromMatchMessages"], 2)
            self.assertEqual(sent["candidateMessages"], 2)
            self.assertTrue(sent["candidate"])
            sent_items = entries["ImapMail/imap.example.com/Sent Items"]
            self.assertEqual(sent_items["totalMessages"], 3)
            self.assertEqual(sent_items["fromMatchMessages"], 2)
            self.assertEqual(sent_items["candidateMessages"], 2)
            self.assertTrue(sent_items["candidate"])
            self.assertNotIn("Inbox", result.stdout)
            self.assertNotIn("INBOX", result.stdout)
            self.assertNotIn("Unsent Messages", result.stdout)
            self.assertNotIn("PRIVATE-MSFF-INDEX", result.stdout + result.stderr)
            for secret in RAW_SECRETS:
                self.assertNotIn(secret, result.stdout + result.stderr)
            self.assertFalse((workspace / "data" / "private" / "eml").exists())
            self.assertEqual(tree_snapshot(profile), before)

    def test_confirmed_import_writes_only_from_matching_messages_and_manifest(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            workspace = make_workspace(root)
            profile = build_thunderbird_profile(root)
            before = tree_snapshot(profile)
            staging = root / "staging"
            result = run_cli(
                "import",
                "--workspace",
                str(workspace),
                "--path",
                str(profile),
                "--source-id",
                "src_thunderbird_0001",
                "--output-dir",
                str(staging),
                "--entry",
                "Mail/Local Folders/Sent",
                "--entry",
                "ImapMail/imap.example.com/Sent Items",
            )
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(result.stderr, "")
            payload = parse_single_json_line(result)
            self.assertEqual(payload["status"], "ok")
            self.assertEqual(payload["sourceId"], "src_thunderbird_0001")
            self.assertEqual(payload["imported"], 3)
            self.assertEqual(payload["skipped"], 2)
            self.assertEqual(payload["dropped"], 1)
            self.assertEqual(payload["skipReasons"], {"from_mismatch": 2})
            self.assertEqual(payload["dropReasons"], {"no_body": 1})
            self.assertEqual(
                payload["folders"],
                ["Mail/Local Folders/Sent", "ImapMail/imap.example.com/Sent Items"],
            )
            self.assertEqual(
                payload["emlDirectory"], "data/private/eml/src_thunderbird_0001"
            )
            self.assertEqual(
                payload["manifestPath"],
                "data/private/eml/src_thunderbird_0001/import_manifest.jsonl",
            )
            for secret in RAW_SECRETS:
                self.assertNotIn(secret, result.stdout + result.stderr)

            eml_files = sorted(staging.glob("*.eml"))
            self.assertEqual(
                [path.name for path in eml_files],
                ["msg-0001.eml", "msg-0002.eml", "msg-0003.eml"],
            )
            first = email.message_from_bytes(
                eml_files[0].read_bytes(), policy=email.policy.default
            )
            self.assertEqual(first["Subject"], "Synthetic Thunderbird subject – رسالة سرية")
            self.assertEqual(first["Message-ID"], "<unicode-thunderbird@example.com>")
            parts = list(first.walk())
            plain = next(part for part in parts if part.get_content_type() == "text/plain")
            plain_text = plain.get_content()
            self.assertIn("مرحباً بالعالم", plain_text)
            self.assertIn("From the desk", plain_text)
            self.assertNotIn("\n>From the desk", plain_text)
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
            self.assertEqual(second["Message-ID"], "<mira-sent-two@example.com>")
            third = email.message_from_bytes(
                eml_files[2].read_bytes(), policy=email.policy.default
            )
            self.assertEqual(third["Message-ID"], "<sent-items-one@example.com>")

            manifest_path = staging / "import_manifest.jsonl"
            rows = [
                json.loads(line)
                for line in manifest_path.read_text(encoding="utf-8").splitlines()
                if line.strip()
            ]
            # Only selected Sent-named entries are considered; Inbox and drafts are untouched.
            self.assertEqual(len(rows), 6)
            for row in rows:
                self.assertEqual(row["source_id"], "src_thunderbird_0001")
                self.assertIn(
                    row["folder"],
                    {
                        "Mail/Local Folders/Sent",
                        "ImapMail/imap.example.com/Sent Items",
                    },
                )
            imported_rows = [row for row in rows if row["status"] == "imported"]
            skipped_rows = [row for row in rows if row["status"] == "skipped"]
            dropped_rows = [row for row in rows if row["status"] == "dropped"]
            self.assertEqual(len(imported_rows), 3)
            self.assertEqual(len(skipped_rows), 2)
            self.assertEqual(len(dropped_rows), 1)
            for row in imported_rows:
                self.assertTrue((staging / row["eml_file"]).is_file())
                self.assertIsNone(row["reason"])
            for row in skipped_rows:
                self.assertIsNone(row["eml_file"])
                self.assertEqual(row["reason"], "from_mismatch")
            self.assertEqual(dropped_rows[0]["reason"], "no_body")
            manifest_text = manifest_path.read_text(encoding="utf-8")
            for secret in RAW_SECRETS:
                self.assertNotIn(secret, manifest_text)
            self.assertEqual(tree_snapshot(profile), before)

    def test_direct_mbox_file_path_is_supported_and_subfolder_ids_are_relative(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            workspace = make_workspace(root)
            profile = build_thunderbird_profile(root)
            sent_file = profile / "Mail" / "Local Folders" / "Sent"
            result = run_cli(
                "preview", "--workspace", str(workspace), "--path", str(sent_file)
            )
            self.assertEqual(result.returncode, 0, result.stderr)
            preview = parse_single_json_line(result)
            self.assertEqual(preview["candidateFolderCount"], 1)
            self.assertEqual(preview["candidateMessageCount"], 2)
            self.assertEqual(preview["folders"][0]["folder"], "Sent")

            staging = root / "staging-file"
            import_result = run_cli(
                "import",
                "--workspace",
                str(workspace),
                "--path",
                str(sent_file),
                "--source-id",
                "src_thunderbird_0001",
                "--output-dir",
                str(staging),
                "--entry",
                "Sent",
            )
            self.assertEqual(import_result.returncode, 0, import_result.stderr)
            payload = parse_single_json_line(import_result)
            self.assertEqual(payload["imported"], 2)
            self.assertEqual(payload["folders"], ["Sent"])

            folder = profile / "Mail" / "Local Folders"
            folder_preview_result = run_cli(
                "preview", "--workspace", str(workspace), "--path", str(folder)
            )
            self.assertEqual(folder_preview_result.returncode, 0, folder_preview_result.stderr)
            folder_preview = parse_single_json_line(folder_preview_result)
            self.assertEqual(
                [item["folder"] for item in folder_preview["folders"]], ["Sent"]
            )

    def test_malformed_sent_mbox_messages_are_dropped_with_reason(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            workspace = make_workspace(root)
            profile = root / "broken.default"
            sent = profile / "Mail" / "Local Folders" / "Sent"
            sent.parent.mkdir(parents=True, exist_ok=True)
            sent.write_bytes(
                mbox_bytes(
                    b"not a header at all\n\nmalformed body\n",
                    simple_message("Mira <mira@example.com>"),
                )
            )
            preview_result = run_cli(
                "preview", "--workspace", str(workspace), "--path", str(profile)
            )
            self.assertEqual(preview_result.returncode, 0, preview_result.stderr)
            preview = parse_single_json_line(preview_result)
            self.assertEqual(preview["totalMessageCount"], 2)
            self.assertEqual(preview["fromMatchMessageCount"], 1)
            self.assertEqual(preview["candidateMessageCount"], 1)

            staging = root / "staging-malformed"
            import_result = run_cli(
                "import",
                "--workspace",
                str(workspace),
                "--path",
                str(profile),
                "--source-id",
                "src_thunderbird_0001",
                "--output-dir",
                str(staging),
                "--entry",
                "Mail/Local Folders/Sent",
            )
            self.assertEqual(import_result.returncode, 0, import_result.stderr)
            payload = parse_single_json_line(import_result)
            self.assertEqual(payload["imported"], 1)
            self.assertEqual(payload["dropped"], 1)
            self.assertEqual(payload["dropReasons"], {"message_unreadable": 1})

    def test_invalid_sent_mbox_file_returns_safe_invalid_export(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            workspace = make_workspace(root)
            profile = root / "bad.default"
            sent = profile / "Mail" / "Local Folders" / "Sent"
            sent.parent.mkdir(parents=True, exist_ok=True)
            sent.write_text(
                "PRIVATE-NOT-MBOX-CONTENT Synthetic Thunderbird body\n", encoding="utf-8"
            )
            result = run_cli(
                "preview", "--workspace", str(workspace), "--path", str(profile)
            )
            self.assertEqual(result.returncode, 1)
            self.assertEqual(result.stdout.count("\n"), 1)
            payload = parse_single_json_line(result)
            self.assertEqual(payload, {"status": "error", "code": "invalid_export"})
            self.assertNotIn("PRIVATE-NOT-MBOX-CONTENT", result.stdout + result.stderr)
            self.assertNotIn("Synthetic Thunderbird body", result.stdout + result.stderr)

    def test_missing_empty_no_match_setup_and_validation_errors_are_safe(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            workspace = make_workspace(root)
            missing = root / "missing-profile"
            result = run_cli(
                "preview", "--workspace", str(workspace), "--path", str(missing)
            )
            self.assertEqual(result.returncode, 1)
            self.assertEqual(
                parse_single_json_line(result),
                {"status": "error", "code": "export_not_found"},
            )

            # A profile/folder with only non-Sent files has no Sent mbox candidates.
            empty_profile = root / "empty.default"
            (empty_profile / "Mail" / "Local Folders").mkdir(parents=True)
            (empty_profile / "Mail" / "Local Folders" / "Inbox").write_bytes(
                mbox_bytes(simple_message("Mira <mira@example.com>"))
            )
            (empty_profile / "prefs.js").write_text("prefs", encoding="utf-8")
            empty_result = run_cli(
                "preview", "--workspace", str(workspace), "--path", str(empty_profile)
            )
            self.assertEqual(empty_result.returncode, 1)
            self.assertEqual(
                parse_single_json_line(empty_result),
                {"status": "error", "code": "empty_export"},
            )

            # A Sent mbox with no configured From matches is a safe no-candidate error.
            no_match = root / "no-match.default"
            sent = no_match / "Mail" / "Local Folders" / "Sent"
            sent.parent.mkdir(parents=True)
            sent.write_bytes(mbox_bytes(simple_message("Friend <friend@example.net>")))
            no_match_result = run_cli(
                "preview", "--workspace", str(workspace), "--path", str(no_match)
            )
            self.assertEqual(no_match_result.returncode, 1)
            self.assertEqual(
                parse_single_json_line(no_match_result),
                {"status": "error", "code": "no_sent_candidates"},
            )
            for secret in ["Friend", "friend@example.net", "Synthetic Thunderbird body"]:
                self.assertNotIn(
                    secret, no_match_result.stdout + no_match_result.stderr
                )

            # Non-Sent direct mbox path is not a candidate.
            direct_inbox = root / "Inbox.mbox"
            direct_inbox.write_bytes(mbox_bytes(simple_message("Mira <mira@example.com>")))
            direct_result = run_cli(
                "preview", "--workspace", str(workspace), "--path", str(direct_inbox)
            )
            self.assertEqual(direct_result.returncode, 1)
            self.assertEqual(
                parse_single_json_line(direct_result),
                {"status": "error", "code": "empty_export"},
            )

            # Setup errors come from the shared helper.
            bare_workspace = root / "bare-workspace"
            bare_workspace.mkdir()
            setup_result = run_cli(
                "preview",
                "--workspace",
                str(bare_workspace),
                "--path",
                str(build_thunderbird_profile(root / "other")),
            )
            self.assertEqual(setup_result.returncode, 1)
            self.assertEqual(
                parse_single_json_line(setup_result),
                {"status": "error", "code": "setup_missing"},
            )
            no_addresses_root = root / "no-addresses"
            no_addresses_workspace = make_workspace(no_addresses_root, addresses=[])
            no_addresses_result = run_cli(
                "preview",
                "--workspace",
                str(no_addresses_workspace),
                "--path",
                str(root / "other" / "abcdef.default-release"),
            )
            self.assertEqual(no_addresses_result.returncode, 1)
            self.assertEqual(
                parse_single_json_line(no_addresses_result),
                {"status": "error", "code": "no_configured_addresses"},
            )

            # Import validation errors.
            staging = root / "staging-validation"
            profile = root / "other" / "abcdef.default-release"
            for args, code in [
                (("--source-id", "bad id", "--output-dir", str(staging)), "invalid_source_id"),
                (
                    (
                        "--source-id",
                        "src_thunderbird_0001",
                        "--output-dir",
                        str(staging),
                    ),
                    "no_folders_selected",
                ),
                (
                    (
                        "--source-id",
                        "src_thunderbird_0001",
                        "--output-dir",
                        str(staging),
                        "--entry",
                        "Mail/Local Folders/Inbox",
                    ),
                    "unknown_entry",
                ),
            ]:
                import_result = run_cli(
                    "import",
                    "--workspace",
                    str(workspace),
                    "--path",
                    str(profile),
                    *args,
                )
                self.assertEqual(import_result.returncode, 1, args)
                self.assertEqual(
                    parse_single_json_line(import_result),
                    {"status": "error", "code": code},
                )
            with self.assertRaises(mbox_common.MboxDomainError) as caught:
                thunderbird_adapter.import_thunderbird(
                    workspace,
                    str(profile),
                    "src_thunderbird_0001",
                    ["Mail/Local Folders/Sent"],
                    None,
                )
            self.assertEqual(caught.exception.code, "adapter_failed")

            zero_profile = root / "zero.default"
            zero_sent = zero_profile / "Mail" / "Local Folders" / "Sent"
            zero_sent.parent.mkdir(parents=True)
            zero_sent.write_bytes(mbox_bytes(simple_message("Friend <friend@example.net>")))
            with self.assertRaises(mbox_common.MboxDomainError) as caught:
                thunderbird_adapter.import_thunderbird(
                    workspace,
                    str(zero_profile),
                    "src_thunderbird_0001",
                    ["Mail/Local Folders/Sent"],
                    staging / "zero",
                )
            self.assertEqual(caught.exception.code, "no_sent_candidates")

    def test_unreadable_profile_is_reported_as_safe_invalid_export(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            workspace = make_workspace(root)
            profile = build_thunderbird_profile(root)
            with mock.patch(
                "thunderbird_adapter.os.walk", side_effect=PermissionError("denied")
            ):
                with self.assertRaises(mbox_common.MboxDomainError) as caught:
                    thunderbird_adapter.inspect_thunderbird(workspace, str(profile))
            self.assertEqual(caught.exception.code, "invalid_export")


if __name__ == "__main__":
    unittest.main()
