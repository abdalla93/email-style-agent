"""Regenerate the synthetic Outlook PST fixture used by the PST adapter tests.

The fixture is 100% synthetic: fake names, fake example.* addresses, and
fixed dates. It is built from plain .eml sources with pstsmith (MIT), an
independent pure-Rust PST writer, and then read back with libpff-python by
the adapter under test.

Usage (build machine only; pstsmith is NOT an app dependency):

    python pipeline/tests/fixtures/generate_pst_fixture.py --pstsmith path\\to\\pstsmith.exe

The generated .pst is committed; the .eml sources are committed alongside it
for provenance. Requires the fixture directory's pst_source tree to already
exist (written by this script if missing).
"""

from __future__ import annotations

import argparse
import email.message
import email.policy
import subprocess
import sys
from pathlib import Path

FIXTURES = Path(__file__).resolve().parent
SOURCE_DIR = FIXTURES / "pst_source"
OUTPUT_PST = FIXTURES / "synthetic_sent.pst"

PLAIN_BODY = (
    "Hello Friend,\r\n\r\n"
    "This is the synthetic plain-text sent message used by the PST adapter tests.\r\n"
    "It has no attachment and no HTML body.\r\n\r\n"
    "Best,\r\nMira\r\n"
)
HTML_PLAIN_BODY = (
    "Hello Client,\r\n\r\n"
    "Plain fallback body for the synthetic HTML message.\r\n\r\n"
    "Regards,\r\nMira\r\n"
)
HTML_BODY = (
    "<html><body><h1>Synthetic HTML heading</h1>"
    "<p>Hello <b>Client</b>, this is the <i>HTML</i> body.</p></body></html>"
)
ARABIC_BODY = (
    "مرحبا صديق،\r\n\r\n"
    "هذه رسالة اختبار عربية اصطناعية.\r\n\r\n"
    "مع التحية،\r\nميرا\r\n"
)
ATTACHMENT_TEXT = b"Synthetic attachment content.\nLine two.\n"
ATTACHMENT_BINARY = bytes(range(16))


def build_message(
    *,
    sender: str,
    recipient: str,
    subject: str,
    date: str,
    message_id: str,
    extra_headers: dict[str, str] | None = None,
) -> email.message.EmailMessage:
    message = email.message.EmailMessage(policy=email.policy.SMTP.clone(linesep="\r\n"))
    message["From"] = sender
    message["To"] = recipient
    message["Date"] = date
    message["Message-ID"] = message_id
    message["Subject"] = subject
    for key, value in (extra_headers or {}).items():
        message[key] = value
    return message


def write_bytes(path: Path, data: bytes) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(data)


def generate_sources() -> None:
    sent = SOURCE_DIR / "Sent Items"
    inbox = SOURCE_DIR / "Inbox"
    archive = SOURCE_DIR / "Archive"
    for folder in (sent, inbox, archive):
        folder.mkdir(parents=True, exist_ok=True)

    # 1. Plain-text sent message from the primary configured address.
    message = build_message(
        sender="Mira Hanna <mira@example.com>",
        recipient="Friend One <friend@example.net>",
        subject="Synthetic plain sent message",
        date="Mon, 05 Jan 2026 09:30:00 +0000",
        message_id="<plain-001@example.com>",
        extra_headers={
            "Cc": "colleague@example.net",
            "X-Synthetic-Test": "header-value-123",
        },
    )
    message.set_content(PLAIN_BODY, subtype="plain", charset="utf-8", cte="8bit")
    write_bytes(sent / "01-plain.eml", message.as_bytes())

    # 2. HTML + plain alternative with a text attachment.
    message = build_message(
        sender="Mira Hanna <mira@example.com>",
        recipient="Client Team <client@example.net>",
        subject="Synthetic HTML sent message",
        date="Mon, 05 Jan 2026 11:00:00 +0000",
        message_id="<html-002@example.com>",
        extra_headers={"X-Synthetic-Test": "html-attachment-456"},
    )
    message.set_content(HTML_PLAIN_BODY, subtype="plain", charset="utf-8", cte="8bit")
    message.add_alternative(HTML_BODY, subtype="html", charset="utf-8", cte="8bit")
    message.add_attachment(
        ATTACHMENT_TEXT,
        maintype="text",
        subtype="plain",
        filename="synthetic-attachment.txt",
    )
    write_bytes(sent / "02-html-attachment.eml", message.as_bytes())

    # 3. Sent Items message whose From is NOT one of the user's addresses.
    message = build_message(
        sender="Delegated Sender <delegate@example.net>",
        recipient="Someone Else <someone@example.net>",
        subject="Synthetic foreign sender",
        date="Mon, 05 Jan 2026 12:15:00 +0000",
        message_id="<foreign-003@example.com>",
    )
    message.set_content(
        "Hello,\r\n\r\nThis message sits in Sent Items but was not sent by the user.\r\n",
        subtype="plain",
        charset="utf-8",
        cte="8bit",
    )
    write_bytes(sent / "03-not-user.eml", message.as_bytes())

    # 4. Arabic sent message from the second configured address, binary attachment.
    message = build_message(
        sender="ميرا حنا <mira.ar@example.org>",
        recipient="صديق <friend@example.net>",
        subject="رسالة اختبار عربية",
        date="Tue, 06 Jan 2026 08:00:00 +0000",
        message_id="<arabic-004@example.org>",
        extra_headers={"X-Synthetic-Test": "arabic-789"},
    )
    message.set_content(ARABIC_BODY, subtype="plain", charset="utf-8", cte="8bit")
    message.add_attachment(
        ATTACHMENT_BINARY,
        maintype="application",
        subtype="octet-stream",
        filename="synthetic.bin",
    )
    write_bytes(sent / "04-arabic.eml", message.as_bytes())

    # 5. Non-Sent folder (Inbox) message received by the user.
    message = build_message(
        sender="Friend One <friend@example.net>",
        recipient="Mira Hanna <mira@example.com>",
        subject="Synthetic inbox message",
        date="Tue, 06 Jan 2026 09:00:00 +0000",
        message_id="<inbox-101@example.net>",
    )
    message.set_content(
        "Hello Mira,\r\n\r\nThis is a synthetic inbox message.\r\n",
        subtype="plain",
        charset="utf-8",
        cte="8bit",
    )
    write_bytes(inbox / "01-inbox.eml", message.as_bytes())

    # 6. Non-Sent folder (Archive) message sent by the user: proves only Sent
    #    folders are converted after confirmation.
    message = build_message(
        sender="Mira Hanna <mira@example.com>",
        recipient="Old Contact <old@example.net>",
        subject="Synthetic archived sent message",
        date="Wed, 07 Jan 2026 10:00:00 +0000",
        message_id="<archive-201@example.com>",
    )
    message.set_content(
        "Hello,\r\n\r\nThis archived message was sent by the user but is not in Sent Items.\r\n",
        subtype="plain",
        charset="utf-8",
        cte="8bit",
    )
    write_bytes(archive / "01-archive.eml", message.as_bytes())


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--pstsmith", required=True)
    parser.add_argument("--keep-sources", action="store_true")
    args = parser.parse_args(argv)
    generate_sources()
    if OUTPUT_PST.exists():
        OUTPUT_PST.unlink()
    result = subprocess.run(
        [
            args.pstsmith,
            "convert",
            str(SOURCE_DIR),
            "-o",
            str(OUTPUT_PST),
            "--json",
        ],
        capture_output=True,
        text=True,
        encoding="utf-8",
    )
    if result.returncode != 0:
        sys.stderr.write(result.stderr)
        return result.returncode
    print(result.stdout.strip())
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
