"""Generate deterministic synthetic generic MBOX fixtures for tests.

All names, addresses, subjects, and bodies are synthetic (example.* only).
Run from the repository root:

    python pipeline/tests/fixtures/generate_mbox_file_fixtures.py
"""

from __future__ import annotations

import base64
from pathlib import Path

HERE = Path(__file__).resolve().parent / "mbox_file"


def encoded_word(text: str) -> str:
    token = base64.b64encode(text.encode("utf-8")).decode("ascii")
    return f"=?utf-8?b?{token}?="


def raw_message(headers: list[str], body: bytes) -> bytes:
    return ("\n".join(headers) + "\n\n").encode("utf-8") + body


def simple_message(
    sender: str,
    message_id: str,
    subject: str,
    body: str,
) -> bytes:
    headers = [
        f"From: {sender}",
        "To: friend@example.net",
        "Date: Mon, 01 Jan 2024 10:00:00 +0000",
        f"Subject: {subject}",
        f"Message-ID: {message_id}",
        "Content-Type: text/plain; charset=utf-8",
        "Content-Transfer-Encoding: 8bit",
    ]
    return raw_message(headers, (body + "\n").encode("utf-8"))


ATTACHMENT = b"Synthetic MBOX attachment"

SENT_ONE = raw_message(
    [
        "From: Mira <mira@example.com>",
        "To: friend@example.net",
        "Date: Mon, 01 Jan 2024 10:05:00 +0000",
        f"Subject: {encoded_word('Synthetic MBOX sent one – رسالة')}",
        "Message-ID: <mbox-sent-1@example.com>",
        "MIME-Version: 1.0",
        'Content-Type: multipart/mixed; boundary="synthetic-mbox-boundary"',
    ],
    (
        "--synthetic-mbox-boundary\r\n"
        "Content-Type: text/plain; charset=utf-8\r\n"
        "Content-Transfer-Encoding: 8bit\r\n"
        "\r\n"
        "Synthetic MBOX body one.\r\n"
        "مرحباً من صندوق البريد\r\n"
        ">From the desk\r\n"
        ">>From deep\r\n"
        ">Fromage stays\r\n"
        "\r\n"
        "--synthetic-mbox-boundary\r\n"
        "Content-Type: text/html; charset=utf-8\r\n"
        "Content-Transfer-Encoding: 8bit\r\n"
        "\r\n"
        "<html><body><p>HTML MBOX part</p><p>رسالة</p></body></html>\r\n"
        "\r\n"
        "--synthetic-mbox-boundary\r\n"
        'Content-Type: application/octet-stream; name="synthetic-attachment.txt"\r\n'
        'Content-Disposition: attachment; filename="synthetic-attachment.txt"\r\n'
        "Content-Transfer-Encoding: base64\r\n"
        "\r\n"
        f"{base64.b64encode(ATTACHMENT).decode('ascii')}\r\n"
        "\r\n"
        "--synthetic-mbox-boundary--\r\n"
    ).encode("utf-8"),
)

SENT_TWO = simple_message(
    "Mira <mira@example.com>",
    "<mbox-sent-2@example.com>",
    "Synthetic MBOX sent two",
    "Synthetic MBOX body two.",
)

SENT_FOREIGN = simple_message(
    "Friend <friend@example.net>",
    "<mbox-foreign@example.com>",
    "Synthetic MBOX foreign",
    "Synthetic MBOX body foreign.",
)

SENT_BODYLESS = raw_message(
    [
        "From: Mira <mira@example.com>",
        "To: friend@example.net",
        "Date: Mon, 01 Jan 2024 10:06:00 +0000",
        "Subject: Synthetic MBOX bodyless",
        "Message-ID: <mbox-bodyless@example.com>",
    ],
    b"",
)

MALFORMED = b"not a header at all\n\nSynthetic MBOX malformed body.\n"

SENT_THREE = simple_message(
    f"{encoded_word('ميرا حنا')} <mira.ar@example.org>",
    "<mbox-sent-3@example.com>",
    encoded_word("Synthetic MBOX sent three – تقرير"),
    "Synthetic MBOX body three.\nمرحباً مرة أخرى",
)

INBOX_USER = simple_message(
    "Mira <mira@example.com>",
    "<mbox-inbox-1@example.com>",
    "Synthetic MBOX inbox user",
    "Synthetic MBOX inbox body user.",
)

INBOX_FOREIGN = simple_message(
    "Friend <friend@example.net>",
    "<mbox-inbox-2@example.com>",
    "Synthetic MBOX inbox foreign",
    "Synthetic MBOX inbox body foreign.",
)


def mbox_bytes(*messages: bytes) -> bytes:
    pieces: list[bytes] = []
    for message in messages:
        block = message if message.endswith(b"\n") else message + b"\n"
        pieces.append(b"From sender@example.com Mon Jan 01 00:00:00 2024\n" + block)
    return b"".join(pieces)


def main() -> None:
    HERE.mkdir(parents=True, exist_ok=True)
    (HERE / "Sent.mbox").write_bytes(
        mbox_bytes(SENT_ONE, SENT_TWO, SENT_FOREIGN, SENT_BODYLESS, MALFORMED)
    )
    (HERE / "Sent-2.mbox").write_bytes(mbox_bytes(SENT_THREE))
    (HERE / "Inbox.mbox").write_bytes(mbox_bytes(INBOX_USER, INBOX_FOREIGN))


if __name__ == "__main__":
    main()
