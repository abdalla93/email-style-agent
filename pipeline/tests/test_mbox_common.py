"""Synthetic-fixture tests for the shared stdlib mbox reader/converter."""

from __future__ import annotations

import email
import email.policy
import sys
import tempfile
import unittest
from pathlib import Path

PIPELINE_ROOT = Path(__file__).resolve().parent.parent
SCRIPTS_DIR = PIPELINE_ROOT / "scripts"
if str(SCRIPTS_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPTS_DIR))

import mbox_common  # noqa: E402


def raw_message(headers: list[str], body: str) -> bytes:
    return ("\n".join(headers) + "\n\n" + body).encode("utf-8")


class SharedMboxReaderTests(unittest.TestCase):
    def test_csv_quoted_labels_keep_commas_and_unicode(self):
        raw = raw_message(
            [
                "From: Mira <mira@example.com>",
                'X-Gmail-Labels: Sent,Important,"Folder, Name",مهم, "Quoted, ""Comma"""',
            ],
            "hello",
        )
        info = mbox_common.parse_mbox_message(raw)
        self.assertIsNone(info.parse_error)
        self.assertTrue(info.has_labels_header)
        self.assertEqual(
            info.labels,
            ["Sent", "Important", "Folder, Name", "مهم", 'Quoted, "Comma"'],
        )
        self.assertEqual(info.from_addresses, ["mira@example.com"])

        encoded = raw_message(
            ["From: mira@example.com", "X-Gmail-Labels: =?UTF-8?B?2YXYp9mF?=,Sent"],
            "hello",
        )
        self.assertEqual(mbox_common.parse_mbox_message(encoded).labels, ["مام", "Sent"])

        absent = raw_message(["From: mira@example.com"], "hello")
        info = mbox_common.parse_mbox_message(absent)
        self.assertIsNone(info.labels)
        self.assertFalse(info.has_labels_header)

    def test_mbox_from_escaping_is_removed_from_body_only(self):
        raw = raw_message(
            [
                "From: mira@example.com",
                "Subject: =?UTF-8?B?2YXYs9iq2YXYsQ==?=",
                "X-Gmail-Labels: Sent",
                "Content-Type: text/plain; charset=utf-8",
            ],
            "Hello\n>From the desk\n>>From deep\n>Fromage stays\n",
        )
        info = mbox_common.parse_mbox_message(raw)
        self.assertIsNone(info.parse_error)
        self.assertTrue(info.has_content)
        eml = mbox_common.build_eml(info)
        text = eml.decode("utf-8")
        self.assertIn("Hello\nFrom the desk\n>From deep\n>Fromage stays\n", text)
        self.assertIn("X-Gmail-Labels: Sent", text)
        self.assertNotIn("\n>From the desk", text)

    def test_attachment_html_plain_and_unicode_are_preserved(self):
        message = email.message.EmailMessage(policy=email.policy.SMTP)
        message["From"] = "Mira <mira@example.com>"
        message["To"] = "friend@example.com"
        message["Subject"] = "تقرير التقدم"
        message["Message-ID"] = "<unicode-1@example.com>"
        message["X-Gmail-Labels"] = "Sent"
        message.set_content("مرحباً\nThis is the plain body.\n", charset="utf-8")
        message.add_alternative(
            "<html><body><p>مرحباً</p><p>HTML body</p></body></html>",
            subtype="html",
            charset="utf-8",
        )
        message.add_attachment(
            "مرفق data".encode("utf-8"),
            maintype="application",
            subtype="octet-stream",
            filename="تقرير.txt",
        )
        raw = message.as_bytes(policy=email.policy.SMTP)
        info = mbox_common.parse_mbox_message(raw)
        self.assertIsNone(info.parse_error)
        self.assertTrue(info.has_content)
        eml = mbox_common.build_eml(info)
        parsed = email.message_from_bytes(eml, policy=email.policy.default)
        self.assertEqual(parsed["Subject"], "تقرير التقدم")
        self.assertEqual(str(parsed["From"]), "Mira <mira@example.com>")
        self.assertTrue(parsed.is_multipart())
        parts = list(parsed.walk())
        self.assertTrue(any(part.get_content_type() == "text/plain" for part in parts))
        self.assertTrue(any(part.get_content_type() == "text/html" for part in parts))
        attachments = [
            part for part in parts if part.get_content_disposition() == "attachment"
        ]
        self.assertEqual(len(attachments), 1)
        self.assertEqual(attachments[0].get_filename(), "تقرير.txt")
        self.assertEqual(attachments[0].get_payload(decode=True), "مرفق data".encode("utf-8"))
        plain = next(part for part in parts if part.get_content_type() == "text/plain")
        self.assertIn("مرحباً", plain.get_content())
        html = next(part for part in parts if part.get_content_type() == "text/html")
        self.assertIn("HTML body", html.get_content())

    def test_malformed_and_bodyless_messages_report_reasons(self):
        malformed = mbox_common.parse_mbox_message(b"not a header at all\n\nbody\n")
        self.assertEqual(malformed.parse_error, "message_unreadable")
        self.assertFalse(malformed.has_content)

        bodyless = raw_message(
            ["From: mira@example.com", "X-Gmail-Labels: Sent"], ""
        )
        info = mbox_common.parse_mbox_message(bodyless)
        self.assertIsNone(info.parse_error)
        self.assertFalse(info.has_content)
        with self.assertRaises(mbox_common.NoBodyError):
            mbox_common.build_eml(info)

    def test_dedupe_key_prefers_message_id_and_falls_back_to_stable_content(self):
        with_id = raw_message(
            ["From: mira@example.com", "Message-ID: <ABC@Example.com>"], "one"
        )
        info = mbox_common.parse_mbox_message(with_id)
        self.assertEqual(info.dedupe_key, "mid:abc@example.com")

        first = raw_message(
            [
                "From: mira@example.com",
                "Date: Mon, 01 Jan 2024 10:00:00 +0000",
                "Subject: Same",
                "X-Gmail-Labels: Sent,All Mail",
            ],
            "same body\n>From quoted\n",
        )
        second = raw_message(
            [
                "From: mira@example.com",
                "Date: Mon, 01 Jan 2024 10:00:00 +0000",
                "Subject: Same",
                "X-Gmail-Labels: Sent",
            ],
            "same body\n>From quoted\n",
        )
        third = raw_message(
            [
                "From: mira@example.com",
                "Date: Mon, 01 Jan 2024 10:00:00 +0000",
                "Subject: Same",
                "X-Gmail-Labels: Sent",
            ],
            "different body\n",
        )
        key1 = mbox_common.parse_mbox_message(first).dedupe_key
        key2 = mbox_common.parse_mbox_message(second).dedupe_key
        key3 = mbox_common.parse_mbox_message(third).dedupe_key
        self.assertTrue(key1.startswith("fallback:"))
        self.assertEqual(key1, key2)
        self.assertNotEqual(key1, key3)

    def test_non_mbox_file_is_invalid_export(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "not.mbox"
            path.write_text("From: mira@example.com\n\nbody\n", encoding="utf-8")
            with self.assertRaises(mbox_common.MboxDomainError) as caught:
                mbox_common.read_mbox_messages(path)
            self.assertEqual(caught.exception.code, "invalid_export")

    def test_sent_export_name_detection_shared_by_mbox_adapters(self):
        for name in [
            "Sent.mbox",
            "Sent-2.mbox",
            "Mail/Sent Messages.mbox",
            "Archive/Sent Items.mbox",
            "SentMail.mbox",
            "العناصر المرسلة.mbox",
        ]:
            self.assertTrue(mbox_common.is_sent_export_name(name), name)
        for name in [
            "Inbox.mbox",
            "AllMail.mbox",
            "Drafts.mbox",
            "Outbox/Inbox.mbox",
            "",
        ]:
            self.assertFalse(mbox_common.is_sent_export_name(name), name)

    def test_setup_addresses_errors_and_parsing(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = Path(tmp) / "Workspace"
            with self.assertRaises(mbox_common.MboxDomainError) as caught:
                mbox_common.read_setup_addresses(workspace)
            self.assertEqual(caught.exception.code, "setup_missing")
            (workspace / "profile").mkdir(parents=True)
            state_path = workspace / "profile" / "setup_state.json"
            state_path.write_text("{bad", encoding="utf-8")
            with self.assertRaises(mbox_common.MboxDomainError) as caught:
                mbox_common.read_setup_addresses(workspace)
            self.assertEqual(caught.exception.code, "setup_invalid")
            state_path.write_text('{"addresses": []}', encoding="utf-8")
            with self.assertRaises(mbox_common.MboxDomainError) as caught:
                mbox_common.read_setup_addresses(workspace)
            self.assertEqual(caught.exception.code, "no_configured_addresses")
            state_path.write_text(
                '{"addresses": ["Mira <MIRA@example.com>", "mira@example.com", "  ", "bad"]}',
                encoding="utf-8",
            )
            self.assertEqual(
                mbox_common.read_setup_addresses(workspace), ["mira@example.com"]
            )


if __name__ == "__main__":
    unittest.main()
