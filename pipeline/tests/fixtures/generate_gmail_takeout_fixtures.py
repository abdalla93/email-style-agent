"""Generate deterministic synthetic Gmail Takeout fixtures for tests.

All names, addresses, subjects, and bodies are synthetic (example.* only).
Run from the repository root:

    python pipeline/tests/fixtures/generate_gmail_takeout_fixtures.py
"""

from __future__ import annotations

from pathlib import Path

HERE = Path(__file__).resolve().parent / "gmail_takeout"


def raw_message(headers: list[str], body: bytes) -> bytes:
    return ("\n".join(headers) + "\n\n").encode("utf-8") + body


def simple_message(
    sender: str,
    labels: str | None,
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
    ]
    if labels is not None:
        headers.append(f"X-Gmail-Labels: {labels}")
    return raw_message(headers, (body + "\n").encode("utf-8"))


SENT_ONE = raw_message(
    [
        "From: Mira <mira@example.com>",
        "To: friend@example.net",
        "Date: Mon, 01 Jan 2024 10:05:00 +0000",
        "Subject: Synthetic Gmail sent one",
        "Message-ID: <gmail-sent-1@example.com>",
        'X-Gmail-Labels: Sent,Important,"Label, With Comma",مهم',
        "MIME-Version: 1.0",
        'Content-Type: multipart/mixed; boundary="synthetic-boundary"',
    ],
    (
        "--synthetic-boundary\r\n"
        "Content-Type: text/plain; charset=utf-8\r\n"
        "Content-Transfer-Encoding: 8bit\r\n"
        "\r\n"
        "Synthetic Gmail body one.\r\n"
        "مرحباً من البريد\r\n"
        "\r\n"
        "--synthetic-boundary\r\n"
        "Content-Type: text/html; charset=utf-8\r\n"
        "Content-Transfer-Encoding: 8bit\r\n"
        "\r\n"
        "<html><body><p>HTML sent part</p></body></html>\r\n"
        "\r\n"
        "--synthetic-boundary\r\n"
        "Content-Type: application/octet-stream; name=\"synthetic-attachment.txt\"\r\n"
        "Content-Disposition: attachment; filename=\"synthetic-attachment.txt\"\r\n"
        "Content-Transfer-Encoding: base64\r\n"
        "\r\n"
        "U3ludGhldGljIEdtYWlsIGF0dGFjaG1lbnQ=\r\n"
        "\r\n"
        "--synthetic-boundary--\r\n"
    ).encode("utf-8"),
)

SENT_TWO = simple_message(
    "Mira <mira@example.com>",
    "Sent",
    "<gmail-sent-2@example.com>",
    "Synthetic Gmail sent two",
    "Synthetic Gmail body two.",
)
SENT_FOREIGN = simple_message(
    "Friend <friend@example.net>",
    "Sent",
    "<gmail-friend@example.com>",
    "Synthetic Gmail foreign sent label",
    "Synthetic Gmail body foreign.",
)
SENT_INBOX = simple_message(
    "Mira <mira@example.com>",
    "Inbox",
    "<gmail-inbox@example.com>",
    "Synthetic Gmail inbox only",
    "Synthetic Gmail body inbox.",
)

ALL_SENT_ONE = raw_message(
    [
        "From: Mira <mira@example.com>",
        "To: friend@example.net",
        "Date: Mon, 01 Jan 2024 10:05:00 +0000",
        "Subject: Synthetic Gmail sent one",
        "Message-ID: <gmail-sent-1@example.com>",
        'X-Gmail-Labels: Sent,All Mail,Important,"Label, With Comma",مهم',
        "MIME-Version: 1.0",
        'Content-Type: multipart/mixed; boundary="synthetic-boundary"',
    ],
    SENT_ONE.split(b"\n\n", 1)[1],
)
ALL_SENT_TWO = simple_message(
    "Mira <mira@example.com>",
    "Sent,All Mail",
    "<gmail-sent-2@example.com>",
    "Synthetic Gmail sent two",
    "Synthetic Gmail body two.",
)
ALL_INBOX = simple_message(
    "Mira <mira@example.com>",
    "Inbox",
    "<gmail-all-inbox@example.com>",
    "Synthetic Gmail all mail inbox",
    "Synthetic Gmail body all inbox.",
)
ALL_FOREIGN = simple_message(
    "Friend <friend@example.net>",
    "Inbox",
    "<gmail-all-foreign@example.com>",
    "Synthetic Gmail all mail foreign",
    "Synthetic Gmail body all foreign.",
)


def mbox_bytes(*messages: bytes) -> bytes:
    pieces: list[bytes] = []
    for message in messages:
        block = message if message.endswith(b"\n") else message + b"\n"
        pieces.append(b"From sender@example.com Mon Jan 01 00:00:00 2024\n" + block)
    return b"".join(pieces)


def main() -> None:
    HERE.mkdir(parents=True, exist_ok=True)
    sent = mbox_bytes(SENT_ONE, SENT_TWO, SENT_FOREIGN, SENT_INBOX)
    all_mail = mbox_bytes(ALL_SENT_ONE, ALL_SENT_TWO, ALL_INBOX, ALL_FOREIGN)
    (HERE / "Sent.mbox").write_bytes(sent)
    (HERE / "AllMail.mbox").write_bytes(all_mail)
    (HERE / "SentNoLabels.mbox").write_bytes(
        mbox_bytes(
            simple_message(
                "Mira <mira@example.com>",
                None,
                "<gmail-fallback-1@example.com>",
                "Synthetic Gmail fallback",
                "Synthetic Gmail fallback body.",
            ),
            simple_message(
                "Friend <friend@example.net>",
                None,
                "<gmail-fallback-2@example.com>",
                "Synthetic Gmail fallback foreign",
                "Synthetic Gmail fallback foreign body.",
            ),
        )
    )


if __name__ == "__main__":
    main()
