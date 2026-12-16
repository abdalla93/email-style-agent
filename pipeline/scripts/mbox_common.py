"""Reusable Python standard-library mbox reader and .eml converter.

Used by file Source Adapters that read mbox exports (Gmail / Google
Workspace Takeout, Thunderbird profiles, and generic MBOX files). It only reads the
original export and returns raw RFC 5322 message bytes for the Adapter to write
as plain ``.eml`` files; it never writes to the export or parses mail into
downstream records.

Key behavior:

- Mbox messages are split on RFC 4155-style ``From `` separator lines and
  mboxrd ``>From `` body escaping is removed (one leading ``>`` from any body
  line matching ``^>+From ``), so converted ``.eml`` files keep the original
  body text.
- Message bytes (headers, MIME structure, attachments, encoded words, and
  8-bit Unicode/Arabic bodies) are preserved verbatim after the separator line
  and unescaping.
- Malformed message blocks are reported with safe reason codes instead of
  raising; a file that is not an mbox at all raises :class:`MboxDomainError`.
- ``X-Gmail-Labels`` is parsed as a CSV-aware list (quoted commas and Unicode
  labels preserved) and exposed to the Adapter; label matching itself stays in
  the Gmail Adapter.
"""

from __future__ import annotations

import csv
import email
import email.message
import email.parser
import email.policy
import email.utils
import hashlib
import json
import os
import re
from dataclasses import dataclass
from pathlib import Path, PurePosixPath
from typing import Iterator

SETUP_STATE_REL = "profile/setup_state.json"
GMAIL_LABELS_HEADER = "X-Gmail-Labels"
SENT_LABEL = "Sent"
SENT_NAME_TOKENS = {"sent", "sentmail", "sentitems", "sentmessages"}
SENT_NAME_TOKENS_COMPACT = {"sentmail", "sentitems", "sentmessages"}
ARABIC_SENT_NAMES = ("العناصر المرسلة", "المرسلة", "البريد المرسل")
SOURCE_ID_PATTERN = re.compile(r"^[a-z0-9][a-z0-9_-]{1,63}$")

_BLANK_LINE_SPLIT = re.compile(rb"\r?\n\r?\n")


class MboxDomainError(Exception):
    """Expected Adapter error identified only by a safe code."""

    def __init__(self, code: str) -> None:
        super().__init__(code)
        self.code = code


class NoBodyError(Exception):
    """A message has no plain, HTML, or attachment content to convert."""


def read_setup_addresses(workspace: Path) -> list[str]:
    """Read configured sending addresses from profile/setup_state.json."""
    state_path = workspace / SETUP_STATE_REL
    if not state_path.is_file():
        raise MboxDomainError("setup_missing")
    try:
        state = json.loads(state_path.read_text(encoding="utf-8-sig"))
    except Exception:
        raise MboxDomainError("setup_invalid")
    if not isinstance(state, dict):
        raise MboxDomainError("setup_invalid")
    raw_addresses = state.get("addresses")
    if raw_addresses is None:
        raise MboxDomainError("no_configured_addresses")
    if not isinstance(raw_addresses, list):
        raise MboxDomainError("setup_invalid")
    addresses: list[str] = []
    for item in raw_addresses:
        if not isinstance(item, str):
            continue
        text = item.strip()
        if not text:
            continue
        _, parsed = email.utils.parseaddr(text)
        address = (parsed or text).strip().lower()
        if address and "@" in address and address not in addresses:
            addresses.append(address)
    if not addresses:
        raise MboxDomainError("no_configured_addresses")
    return addresses


def _iter_raw_blocks(path: Path) -> Iterator[bytes]:
    """Yield raw message blocks between ``From `` separator lines.

    The separator line itself is omitted. A non-empty file whose first
    non-blank line is not a ``From `` line is treated as an invalid export.
    """
    with path.open("rb") as handle:
        current: list[bytes] | None = None
        checked_first_content = False
        for line in handle:
            if not checked_first_content:
                if line.strip() == b"":
                    continue
                checked_first_content = True
                if line.startswith(b"\xef\xbb\xbf"):
                    line = line[3:]
                if not line.startswith(b"From "):
                    raise MboxDomainError("invalid_export")
            if line.startswith(b"From "):
                if current is not None:
                    yield b"".join(current)
                current = []
                continue
            if current is not None:
                current.append(line)
        if current is not None:
            yield b"".join(current)


def _unescape_mbox_from(raw: bytes) -> bytes:
    """Undo mboxrd-style ``>From `` escaping in the message body only."""
    match = _BLANK_LINE_SPLIT.search(raw)
    if match is None:
        return raw
    head = raw[: match.end()]
    body = raw[match.end() :]
    if b"From " not in body:
        return raw
    out: list[bytes] = []
    for line in body.splitlines(keepends=True):
        if line.endswith(b"\r\n"):
            content, ending = line[:-2], b"\r\n"
        elif line.endswith(b"\n"):
            content, ending = line[:-1], b"\n"
        elif line.endswith(b"\r"):
            content, ending = line[:-1], b"\r"
        else:
            content, ending = line, b""
        index = 0
        while index < len(content) and content[index : index + 1] == b">":
            index += 1
        if index > 0 and content[index:].startswith(b"From "):
            content = content[1:]
        out.append(content + ending)
    return head + b"".join(out)


def _parse_label_csv(value: str) -> list[str]:
    text = value.replace("\r\n", " ").replace("\n", " ").strip()
    if not text:
        return []
    try:
        rows = list(csv.reader([text], skipinitialspace=True))
    except csv.Error:
        rows = [[part.strip() for part in text.split(",")]]
    labels: list[str] = []
    for row in rows:
        for raw in row:
            label = raw.strip()
            if label:
                labels.append(label)
    return labels


def parse_gmail_labels(message: email.message.Message) -> list[str] | None:
    """Return parsed X-Gmail-Labels values, or None when the header is absent."""
    try:
        raw_headers = message.get_all(GMAIL_LABELS_HEADER)
    except Exception:
        return None
    if raw_headers is None:
        return None
    labels: list[str] = []
    for header in raw_headers:
        try:
            text = str(header)
        except Exception:
            continue
        labels.extend(_parse_label_csv(text))
    return labels


def extract_from_addresses(message: email.message.Message) -> list[str]:
    """Return lowercased From addresses parsed from the message headers."""
    try:
        values = message.get_all("From") or []
    except Exception:
        return []
    raw_values: list[str] = []
    for value in values:
        try:
            raw_values.append(str(value))
        except Exception:
            continue
    addresses: list[str] = []
    try:
        parsed = email.utils.getaddresses(raw_values)
    except Exception:
        parsed = []
    for _, address in parsed:
        normalized = address.strip().lower()
        if normalized and "@" in normalized and normalized not in addresses:
            addresses.append(normalized)
    return addresses


def _header_values(message: email.message.Message, name: str) -> list[str]:
    try:
        values = message.get_all(name) or []
    except Exception:
        return []
    normalized: list[str] = []
    for value in values:
        try:
            text = " ".join(str(value).split())
        except Exception:
            continue
        if text:
            normalized.append(text)
    return normalized


def message_id_key(message: email.message.Message) -> str:
    """Return a stable dedupe key for Message-ID, or empty when absent."""
    ids = _header_values(message, "Message-ID")
    if not ids:
        return ""
    normalized = ids[0].strip().strip("<>").strip().lower()
    return f"mid:{normalized}" if normalized else ""


def fallback_dedupe_key(raw: bytes, message: email.message.Message) -> str:
    """Stable content-based dedupe key for messages missing Message-ID.

    Header differences that vary by label export (for example
    X-Gmail-Labels) are excluded; canonical address/date/subject headers and
    the normalized body bytes identify the message across split/label mboxes.
    """
    headers = "\x1e".join(
        f"{name}:{'|'.join(_header_values(message, name))}"
        for name in ("From", "To", "Cc", "Date", "Subject")
    )
    match = _BLANK_LINE_SPLIT.search(raw)
    body = raw[match.end() :] if match is not None else b""
    body = body.replace(b"\r\n", b"\n").replace(b"\r", b"\n").rstrip(b"\n")
    digest = hashlib.sha256(
        headers.encode("utf-8", errors="replace") + b"\x1f" + body
    ).hexdigest()
    return f"fallback:{digest}"


def _part_bytes(part: email.message.Message) -> bytes | None:
    try:
        payload = part.get_payload(decode=True)
    except Exception:
        payload = None
    if isinstance(payload, (bytes, bytearray)):
        return bytes(payload)
    try:
        raw = part.get_payload()
    except Exception:
        return None
    if isinstance(raw, bytes):
        return raw
    if isinstance(raw, str):
        return raw.encode("utf-8", errors="replace")
    return None


def message_has_content(message: email.message.Message) -> bool:
    """True when the message has a non-empty body or attachment payload."""
    parts = list(message.walk()) if message.is_multipart() else [message]
    for part in parts:
        if part.is_multipart():
            continue
        try:
            content_type = (part.get_content_type() or "").lower()
            disposition = (part.get_content_disposition() or "").lower()
            filename = part.get_filename()
        except Exception:
            content_type, disposition, filename = "", "", None
        payload = _part_bytes(part)
        if payload is None:
            continue
        has_payload = bool(payload.strip())
        if disposition == "attachment" or filename:
            if has_payload:
                return True
            continue
        if content_type in ("text/plain", "text/html"):
            if has_payload:
                return True
            continue
        if has_payload:
            return True
    return False


@dataclass
class MboxMessageInfo:
    raw: bytes
    message: email.message.Message | None
    parse_error: str | None
    from_addresses: list[str]
    labels: list[str] | None
    has_labels_header: bool
    message_id: str
    dedupe_key: str
    has_content: bool


def parse_mbox_message(raw_block: bytes) -> MboxMessageInfo:
    """Parse one raw mbox message block into conversion/matching metadata."""
    processed = _unescape_mbox_from(raw_block)
    if not processed.strip():
        return MboxMessageInfo(
            raw=processed,
            message=None,
            parse_error="message_unreadable",
            from_addresses=[],
            labels=None,
            has_labels_header=False,
            message_id="",
            dedupe_key="",
            has_content=False,
        )
    try:
        message = email.parser.BytesParser(policy=email.policy.default).parsebytes(
            processed
        )
        keys = list(message.keys())
    except Exception:
        return MboxMessageInfo(
            raw=processed,
            message=None,
            parse_error="message_unreadable",
            from_addresses=[],
            labels=None,
            has_labels_header=False,
            message_id="",
            dedupe_key="",
            has_content=False,
        )
    if not keys:
        return MboxMessageInfo(
            raw=processed,
            message=None,
            parse_error="message_unreadable",
            from_addresses=[],
            labels=None,
            has_labels_header=False,
            message_id="",
            dedupe_key="",
            has_content=False,
        )

    from_addresses = extract_from_addresses(message)
    labels = parse_gmail_labels(message)
    has_labels_header = labels is not None
    message_id = message_id_key(message)
    dedupe_key = message_id or fallback_dedupe_key(processed, message)
    try:
        has_content = message_has_content(message)
    except Exception:
        return MboxMessageInfo(
            raw=processed,
            message=message,
            parse_error="message_unreadable",
            from_addresses=from_addresses,
            labels=labels,
            has_labels_header=has_labels_header,
            message_id=message_id,
            dedupe_key=dedupe_key,
            has_content=False,
        )
    return MboxMessageInfo(
        raw=processed,
        message=message,
        parse_error=None,
        from_addresses=from_addresses,
        labels=labels,
        has_labels_header=has_labels_header,
        message_id=message_id,
        dedupe_key=dedupe_key,
        has_content=has_content,
    )


def read_mbox_messages(path: Path) -> list[MboxMessageInfo]:
    """Read and parse all message blocks from one mbox file."""
    return [parse_mbox_message(block) for block in _iter_raw_blocks(path)]


def build_eml(info: MboxMessageInfo) -> bytes:
    """Return plain RFC 5322 .eml bytes preserving the original message."""
    if info.parse_error is not None:
        raise NoBodyError()
    if not info.has_content:
        raise NoBodyError()
    raw = info.raw
    if not raw.endswith(b"\n"):
        raw += b"\n"
    return raw


def is_sent_export_name(name: str) -> bool:
    """True when a file/path looks like a Sent-named mbox export."""
    if not name:
        return False
    for component in PurePosixPath(name.replace("\\", "/")).parts:
        text = component
        if text.casefold().endswith(".mbox"):
            text = text[:-5]
        camel_spaced = re.sub(r"(?<=[a-z0-9])(?=[A-Z])", " ", text)
        normalized = re.sub(r"[_\-.]+", " ", camel_spaced).strip()
        folded = normalized.casefold()
        if not folded:
            continue
        if folded in SENT_NAME_TOKENS:
            return True
        compact = re.sub(r"\s+", "", folded)
        if compact in SENT_NAME_TOKENS_COMPACT:
            return True
        if "sent" in folded.split():
            return True
        if any(marker in text for marker in ARABIC_SENT_NAMES):
            return True
    return False


def collect_mbox_files(directory: Path) -> list[tuple[str, Path]]:
    """Return sorted ``(relative_posix_name, path)`` for .mbox files."""
    found: list[tuple[str, Path]] = []
    for root, dirs, files in os.walk(directory):
        dirs[:] = sorted(
            item
            for item in dirs
            if item not in ("__MACOSX",) and not item.startswith(".")
        )
        for filename in sorted(files):
            if filename.startswith("._"):
                continue
            if not filename.casefold().endswith(".mbox"):
                continue
            full = Path(root) / filename
            if not full.is_file():
                continue
            found.append((full.relative_to(directory).as_posix(), full))
    found.sort(key=lambda item: item[0].casefold())
    return found


def unique_entry_id(base: str, taken: set[str]) -> str:
    """Return a stable unique entry id, disambiguating duplicate names."""
    normalized = base.replace("\\", "/").lstrip("/")
    if normalized not in taken:
        taken.add(normalized)
        return normalized
    counter = 2
    while f"{normalized} ({counter})" in taken:
        counter += 1
    candidate = f"{normalized} ({counter})"
    taken.add(candidate)
    return candidate


def display_name(input_paths: list[str], fallback: str) -> str:
    """Safe display label derived only from input path file names."""
    names = [Path(item).name for item in input_paths if item.strip()]
    if not names:
        return fallback
    if len(names) == 1:
        return names[0]
    return f"{names[0]} (+{len(names) - 1})"


def validate_source_id(source_id: str) -> str:
    if not isinstance(source_id, str) or not SOURCE_ID_PATTERN.match(source_id):
        raise MboxDomainError("invalid_source_id")
    return source_id


def manifest_row(
    source_id: str,
    eml_file: str | None,
    folder: str,
    status: str,
    reason: str | None,
) -> dict:
    """One safe import_manifest.jsonl row shared by mbox-based Adapters."""
    return {
        "source_id": source_id,
        "eml_file": eml_file,
        "folder": folder,
        "status": status,
        "reason": reason,
    }
