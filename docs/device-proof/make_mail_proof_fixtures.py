#!/usr/bin/env python3
"""Build 100% synthetic fixtures for the Mail Source expansion device proof.

Everything generated here is synthetic test data (example.* addresses only).
Committed source fixtures under pipeline/tests/fixtures are copied into the
proof work directory, plus derived archives and temporary Thunderbird profile
trees. Run from any directory:

    python docs/device-proof/make_mail_proof_fixtures.py --out <proof-root>

The script writes <proof-root>/fixtures, <proof-root>/appdata/Thunderbird
(for Thunderbird profile discovery when the App is launched with APPDATA set to
<proof-root>/appdata), and <proof-root>/fixture-manifest.json with SHA-256
hashes of every generated input file so the proof can verify originals are
untouched.
"""

from __future__ import annotations

import argparse
import hashlib
import io
import json
import shutil
import tarfile
import zipfile
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[2]
COMMITTED_FIXTURES = REPO_ROOT / "pipeline" / "tests" / "fixtures"


def sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(65536), b""):
            digest.update(chunk)
    return digest.hexdigest()


def copy_tree(source: Path, destination: Path) -> None:
    shutil.copytree(source, destination, dirs_exist_ok=False)


def copy_file(source: Path, destination: Path) -> None:
    destination.parent.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(source, destination)


def write_bytes(path: Path, data: bytes) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(data)


def write_text(path: Path, text: str) -> None:
    write_bytes(path, text.encode("utf-8"))


def write_zip(path: Path, entries: list[tuple[str, bytes]]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(path, "w", compression=zipfile.ZIP_DEFLATED) as archive:
        for name, data in entries:
            info = zipfile.ZipInfo(name, date_time=(2026, 1, 1, 0, 0, 0))
            info.compress_type = zipfile.ZIP_DEFLATED
            info.external_attr = 0o644 << 16
            archive.writestr(info, data)


def write_tgz(path: Path, entries: list[tuple[str, bytes]]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    with tarfile.open(path, "w:gz") as archive:
        for name, data in entries:
            info = tarfile.TarInfo(name=name)
            info.size = len(data)
            info.mtime = 0
            info.mode = 0o644
            archive.addfile(info, io.BytesIO(data))


def simple_message(
    sender: str,
    subject: str,
    message_id: str,
    body: str,
    labels: str | None = None,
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
    return ("\n".join(headers) + "\n\n" + body + "\n").encode("utf-8")


def mbox_bytes(*messages: bytes) -> bytes:
    pieces: list[bytes] = []
    for message in messages:
        block = message if message.endswith(b"\n") else message + b"\n"
        pieces.append(b"From sender@example.com Mon Jan 01 00:00:00 2024\n" + block)
    return b"".join(pieces)


def write_mbox_blocks(path: Path, blocks: list[str]) -> None:
    data = b""
    for block in blocks:
        if not block.endswith("\n"):
            block += "\n"
        data += b"From sender@example.com Mon Jan 01 00:00:00 2024\n" + block.encode(
            "utf-8"
        )
    write_bytes(path, data)


def thunderbird_unicode_attachment_block() -> str:
    return "\n".join(
        [
            "From: Mira <mira@example.com>",
            "To: friend@example.net",
            "Date: Mon, 01 Jan 2024 10:05:00 +0000",
            "Subject: Synthetic Thunderbird subject – رسالة سرية",
            "Message-ID: <thunderbird-unicode@example.com>",
            "MIME-Version: 1.0",
            'Content-Type: multipart/mixed; boundary="tb-boundary"',
            "",
            "--tb-boundary",
            'Content-Type: text/plain; charset="utf-8"',
            "Content-Transfer-Encoding: 8bit",
            "",
            "Synthetic Thunderbird body",
            "مرحباً من البريد",
            ">From the desk",
            "",
            "--tb-boundary",
            'Content-Type: text/html; charset="utf-8"',
            "Content-Transfer-Encoding: 8bit",
            "",
            "<html><body><p>HTML Thunderbird part</p></body></html>",
            "",
            "--tb-boundary",
            'Content-Type: text/plain; charset="utf-8"; name="thunderbird-attachment.txt"',
            'Content-Disposition: attachment; filename="thunderbird-attachment.txt"',
            "Content-Transfer-Encoding: base64",
            "",
            "U3ludGhldGljIFRodW5kZXJiaXJkIGF0dGFjaG1lbnQ=",
            "",
            "--tb-boundary--",
            "",
        ]
    )


def thunderbird_simple_block(from_header: str, message_id: str, body: str) -> str:
    return (
        f"From: {from_header}\n"
        "To: friend@example.net\n"
        "Date: Mon, 01 Jan 2024 10:00:00 +0000\n"
        "Subject: Synthetic Thunderbird message\n"
        f"Message-ID: {message_id}\n"
        "\n"
        f"{body}\n"
    )


def thunderbird_bodyless_block(from_header: str, message_id: str) -> str:
    return (
        f"From: {from_header}\n"
        "To: friend@example.net\n"
        "Date: Mon, 01 Jan 2024 10:06:00 +0000\n"
        "Subject: Synthetic bodyless Thunderbird message\n"
        f"Message-ID: {message_id}\n"
        "\n"
    )


def build_fixtures(out_root: Path) -> None:
    fixtures = out_root / "fixtures"
    appdata = out_root / "appdata"
    for target in (fixtures, appdata):
        if target.exists():
            shutil.rmtree(target)
    fixtures.mkdir(parents=True)
    appdata.mkdir(parents=True)

    # Classic and new Outlook PST input (committed 100% synthetic PST).
    copy_file(COMMITTED_FIXTURES / "synthetic_sent.pst", fixtures / "synthetic_sent.pst")

    # Gmail / Google Workspace Takeout inputs.
    gmail_src = COMMITTED_FIXTURES / "gmail_takeout"
    gmail_dst = fixtures / "gmail_takeout"
    gmail_dst.mkdir(parents=True)
    for name in ("Sent.mbox", "AllMail.mbox", "SentNoLabels.mbox"):
        copy_file(gmail_src / name, gmail_dst / name)
    sent_bytes = (gmail_src / "Sent.mbox").read_bytes()
    all_bytes = (gmail_src / "AllMail.mbox").read_bytes()
    write_zip(
        fixtures / "gmail_split.zip",
        [
            ("Takeout/Mail/Sent.mbox", sent_bytes),
            ("Takeout/Mail/AllMail.mbox", all_bytes),
        ],
    )
    fresh_sent = mbox_bytes(
        simple_message(
            "Mira <mira@example.com>",
            "Synthetic refreshed Gmail sent",
            "<gmail-refresh-sent@example.com>",
            "Synthetic refreshed Gmail body from the configured address.",
            labels="Sent",
        ),
        simple_message(
            "Friend <friend@example.net>",
            "Synthetic refreshed Gmail foreign sent label",
            "<gmail-refresh-friend@example.com>",
            "Synthetic refreshed Gmail body from a foreign address.",
            labels="Sent",
        ),
    )
    write_tgz(
        fixtures / "gmail_refresh.tgz",
        [("Takeout/Mail/FreshSent.mbox", fresh_sent)],
    )

    # Generic MBOX inputs.
    mbox_src = COMMITTED_FIXTURES / "mbox_file"
    mbox_dst = fixtures / "mbox_file"
    mbox_dst.mkdir(parents=True)
    for name in ("Sent.mbox", "Sent-2.mbox", "Inbox.mbox"):
        copy_file(mbox_src / name, mbox_dst / name)
    fresh_mbox = mbox_bytes(
        simple_message(
            "Mira <mira@example.com>",
            "Synthetic refreshed MBOX sent",
            "<mbox-refresh-sent@example.com>",
            "Synthetic refreshed MBOX body from the configured address.",
        ),
        simple_message(
            "Friend <friend@example.net>",
            "Synthetic refreshed MBOX foreign",
            "<mbox-refresh-friend@example.com>",
            "Synthetic refreshed MBOX body from a foreign address.",
        ),
    )
    write_bytes(fixtures / "mbox_refresh" / "FreshSent.mbox", fresh_mbox)

    # EML files folder and derived .zip archive.
    eml_src = COMMITTED_FIXTURES / "eml_source"
    eml_dst = fixtures / "eml_source"
    copy_tree(eml_src, eml_dst)
    eml_entries: list[tuple[str, bytes]] = []
    for path in sorted(eml_src.rglob("*")):
        if path.is_file():
            rel = path.relative_to(eml_src).as_posix()
            eml_entries.append((f"eml_source/{rel}", path.read_bytes()))
    write_zip(fixtures / "eml_source.zip", eml_entries)

    # Safe error fixtures.
    errors = fixtures / "errors"
    errors.mkdir(parents=True)
    write_bytes(errors / "empty.mbox", b"")
    write_bytes(
        errors / "not_mbox.mbox",
        b"SYNTHETIC-NOT-MBOX content; this is not a standard mbox export.\n",
    )
    write_bytes(
        errors / "corrupt.zip",
        b"SYNTHETIC-CORRUPT-ZIP not a real archive; proof error fixture only.\n",
    )
    write_bytes(
        errors / "corrupt_eml.zip",
        b"SYNTHETIC-CORRUPT-EML-ZIP not a real archive; proof error fixture only.\n",
    )
    write_bytes(
        errors / "InboxOnly.mbox",
        mbox_bytes(
            simple_message(
                "Mira <mira@example.com>",
                "Synthetic Gmail inbox only",
                "<gmail-inbox-only@example.com>",
                "Synthetic Gmail body labelled Inbox only.",
                labels="Inbox",
            )
        ),
    )
    empty_eml = errors / "empty_eml_folder"
    empty_eml.mkdir(parents=True)
    write_text(empty_eml / "notes.txt", "No .eml files in this synthetic folder.\n")

    # Synthetic Thunderbird profile under a proof-only APPDATA root.
    thunderbird_root = appdata / "Thunderbird"
    profile = thunderbird_root / "Profiles" / "proof.default"
    local = profile / "Mail" / "Local Folders"
    imap = profile / "ImapMail" / "imap.example.com"
    write_text(
        thunderbird_root / "profiles.ini",
        "[General]\nStartWithLastProfile=1\nVersion=2\n\n"
        "[Profile0]\nName=Proof Synthetic Profile\nIsRelative=1\n"
        "Path=Profiles/proof.default\nDefault=1\n",
    )
    write_mbox_blocks(
        local / "Sent",
        [
            thunderbird_unicode_attachment_block(),
            thunderbird_simple_block(
                "Friend <friend@example.net>",
                "<friend-sent@example.com>",
                "Friend message in Sent.",
            ),
            thunderbird_bodyless_block(
                "Mira <mira@example.com>", "<mira-bodyless@example.com>"
            ),
        ],
    )
    write_text(local / "Sent.msf", "SYNTHETIC-MSFF-INDEX-NOT-MAIL")
    write_mbox_blocks(
        local / "Inbox",
        [
            thunderbird_simple_block(
                "Mira <mira@example.com>",
                "<inbox@example.com>",
                "Inbox body must not be imported.",
            )
        ],
    )
    write_mbox_blocks(
        local / "Unsent Messages",
        [
            thunderbird_simple_block(
                "Mira <mira@example.com>",
                "<draft@example.com>",
                "Draft body must not be imported.",
            )
        ],
    )
    write_text(local / "notes.txt", "not a mailbox\n")
    write_mbox_blocks(
        imap / "Sent Items",
        [
            thunderbird_simple_block(
                "Mira Hanna <MIRA@example.com>",
                "<sent-items-one@example.com>",
                "Synthetic Thunderbird message from Sent Items.",
            ),
            thunderbird_simple_block(
                "Friend <friend@example.net>",
                "<sent-items-friend@example.com>",
                "Friend message in Sent Items.",
            ),
        ],
    )
    write_text(imap / "Sent Items.msf", "SYNTHETIC-MSFF-INDEX-2-NOT-MAIL")
    write_mbox_blocks(
        imap / "INBOX",
        [
            thunderbird_simple_block(
                "Mira <mira@example.com>",
                "<imap-inbox@example.com>",
                "IMAP inbox body must not be imported.",
            )
        ],
    )
    write_text(
        profile / "prefs.js",
        'user_pref("mail.accountmanager.accounts", "account1");\n',
    )
    write_text(
        profile / "logins.json",
        '{"logins": [{"password": "SYNTHETIC-PROFILE-DECOY-NOT-REAL"}]}\n',
    )
    write_bytes(profile / "key4.db", b"SYNTHETIC-KEY4-DECOY-NOT-REAL")

    # Manifest of generated fixture/appdata origins for untouched checks.
    manifest: dict[str, str] = {}
    for root in (fixtures, appdata):
        for path in sorted(root.rglob("*")):
            if path.is_file():
                rel = path.relative_to(out_root).as_posix()
                manifest[rel] = sha256_file(path)
    write_text(
        out_root / "fixture-manifest.json",
        json.dumps({"files": manifest}, indent=2, sort_keys=True) + "\n",
    )
    print(f"Wrote {len(manifest)} synthetic fixture files under {out_root.name}")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", required=True, help="Proof work directory outside the repo")
    args = parser.parse_args()
    out_root = Path(args.out).resolve()
    out_root.mkdir(parents=True, exist_ok=True)
    build_fixtures(out_root)


if __name__ == "__main__":
    main()
