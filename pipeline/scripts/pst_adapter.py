"""Outlook classic PST Source Adapter: Sent Items -> .eml in the Private Zone.

Contract (ADR 0004): this adapter only reads a user-exported ``.pst`` file and
writes plain ``.eml`` files for messages in the user-confirmed Sent folders
whose ``From`` address matches one of the sending addresses saved in
``profile/setup_state.json``. It never modifies the ``.pst`` file and never
writes parsed records; downstream stages own parsing, redaction, and indexing.

Output layout in the Workspace (Private Zone only):

    data/private/eml/<source_id>/msg-0001.eml ...
    data/private/eml/<source_id>/import_manifest.jsonl

Every manifest row carries ``source_id`` (snake_case on disk). Manifest rows
contain only safe identifiers/enums (folder path, eml file name, status,
reason code); no subjects, addresses, headers, or bodies are logged or written
to the manifest. Script stdout/stderr contain only counts, paths, folder
candidates, and error codes via :mod:`safe_print`.

Usage::

    python scripts/pst_adapter.py preview --workspace <dir> --pst <file.pst>
    python scripts/pst_adapter.py import --workspace <dir> --pst <file.pst> \
        --source-id <id> --folder "Sent Items" [--folder ...]
    python scripts/pst_adapter.py import ... --output-dir <staging-dir>

When ``--output-dir`` is supplied (the shared Source workflow does this), the
adapter writes only into that staging directory; the workflow owns the atomic
swap into ``data/private/eml/<source_id>/``. Without it, direct CLI use keeps
the standalone staging/backup swap for backwards compatibility.
"""

from __future__ import annotations

import email
import email.message
import email.parser
import email.policy
import email.utils
import json
import mimetypes
import os
import re
import shutil
import sys
from collections import Counter
from pathlib import Path

SCRIPTS_DIR = Path(__file__).resolve().parent
if str(SCRIPTS_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPTS_DIR))

from safe_print import run_safely, safe_print  # noqa: E402

SOURCE_ID_PATTERN = re.compile(r"^[a-z0-9][a-z0-9_-]{1,63}$")

# Folder names that look like Sent mail folders in common Outlook locales.
SENT_FOLDER_NAMES = {
    "sent items",
    "sent",
    "sent mail",
    "sent messages",
    "sent elements",
    "gesendete elemente",
    "éléments envoyés",
    "elementos enviados",
    "itens enviados",
    "العناصر المرسلة",
    "المرسلة",
    "البريد المرسل",
}
SENT_WORD_PATTERN = re.compile(r"(^|[\s_\-/(])sent([\s_\-/)]|$)")

HEADER_ONLY_EXCLUDED = {
    "content-type",
    "content-transfer-encoding",
    "mime-version",
    "content-disposition",
    "content-length",
}

# MAPI property identifiers used for fallbacks when transport headers are
# missing from a stored message.
MAPI_SENDER_EMAIL = 0x0C1F
MAPI_SENDER_EMAIL_ALT = 0x0065
MAPI_SENDER_NAME = 0x0C1A
MAPI_SENDER_NAME_ALT = 0x0042
MAPI_ATTACH_MIME_TAG = 0x370E


class AdapterDomainError(Exception):
    """Expected adapter error identified only by a safe code."""

    def __init__(self, code: str) -> None:
        super().__init__(code)
        self.code = code


class NoBodyError(Exception):
    """A stored message has no plain, HTML, or attachment content."""


def _pypff():
    try:
        import pypff  # type: ignore
    except Exception:
        raise AdapterDomainError("adapter_unavailable")
    return pypff


def is_sent_folder_name(name: str | None) -> bool:
    """True when a folder name looks like a Sent folder candidate."""
    if not name:
        return False
    normalized = " ".join(name.replace("\u00a0", " ").split()).casefold()
    if not normalized:
        return False
    if normalized in SENT_FOLDER_NAMES:
        return True
    if SENT_WORD_PATTERN.search(normalized):
        return True
    return "العناصر المرسلة" in normalized or "المرسلة" in normalized


def read_setup_addresses(workspace: Path) -> list[str]:
    """Read configured sending addresses from profile/setup_state.json."""
    state_path = workspace / "profile" / "setup_state.json"
    if not state_path.is_file():
        raise AdapterDomainError("setup_missing")
    try:
        state = json.loads(state_path.read_text(encoding="utf-8-sig"))
    except Exception:
        raise AdapterDomainError("setup_invalid")
    if not isinstance(state, dict):
        raise AdapterDomainError("setup_invalid")
    raw_addresses = state.get("addresses")
    if raw_addresses is None:
        raise AdapterDomainError("no_configured_addresses")
    if not isinstance(raw_addresses, list):
        raise AdapterDomainError("setup_invalid")
    addresses: list[str] = []
    for item in raw_addresses:
        if not isinstance(item, str):
            continue
        text = item.strip()
        if not text:
            continue
        _, parsed = email.utils.parseaddr(text)
        address = (parsed or text).strip().lower()
        if address and address not in addresses:
            addresses.append(address)
    if not addresses:
        raise AdapterDomainError("no_configured_addresses")
    return addresses


def _open_pst(pst_path: Path):
    if not pst_path.is_file():
        raise AdapterDomainError("pst_not_found")
    try:
        size = pst_path.stat().st_size
    except OSError:
        raise AdapterDomainError("pst_not_found")
    if size == 0:
        raise AdapterDomainError("empty_pst")
    pypff = _pypff()
    pff = pypff.file()
    try:
        pff.open(str(pst_path))
    except Exception:
        try:
            pff.close()
        except Exception:
            pass
        raise AdapterDomainError("invalid_pst")
    return pff


def _iter_folders(pff) -> list[tuple[str, object]]:
    """Return [(folder path, pypff.folder)] recursively, excluding the root."""
    root = pff.root_folder
    if root is None:
        return []
    folders: list[tuple[str, object]] = []
    if root.number_of_sub_messages:
        folders.append(("(root)", root))

    def visit(folder, prefix: str) -> None:
        name = (folder.name or "").strip() or "(unnamed)"
        path = f"{prefix}/{name}" if prefix else name
        folders.append((path, folder))
        for index in range(folder.number_of_sub_folders):
            sub_folder = folder.get_sub_folder(index)
            if sub_folder is not None:
                visit(sub_folder, path)

    def visit_top(folder) -> None:
        # libpff exposes default folders under a synthesized store wrapper such
        # as "Top of Outlook data file"; hide that wrapper from folder paths.
        name = (folder.name or "").strip()
        if name.casefold() == "top of outlook data file" and not folder.number_of_sub_messages:
            for index in range(folder.number_of_sub_folders):
                sub_folder = folder.get_sub_folder(index)
                if sub_folder is not None:
                    visit_top(sub_folder)
            return
        if folder.number_of_sub_messages:
            folders.append((name or "(unnamed)", folder))
        for index in range(folder.number_of_sub_folders):
            sub_folder = folder.get_sub_folder(index)
            if sub_folder is not None:
                visit(sub_folder, name)

    for index in range(root.number_of_sub_folders):
        sub_folder = root.get_sub_folder(index)
        if sub_folder is not None:
            visit_top(sub_folder)
    return folders


def _transport_headers(message) -> str:
    try:
        raw = message.transport_headers
    except Exception:
        return ""
    if isinstance(raw, bytes):
        try:
            return raw.decode("utf-8")
        except UnicodeDecodeError:
            return raw.decode("latin-1", errors="replace")
    if isinstance(raw, str):
        return raw
    return ""


def _parse_headers(headers_text: str):
    if not headers_text.strip():
        return None
    text = headers_text
    if not text.endswith("\r\n"):
        text = text.replace("\r\n", "\n").replace("\r", "\n").replace("\n", "\r\n") + "\r\n"
    try:
        return email.parser.Parser(policy=email.policy.SMTP).parsestr(text)
    except Exception:
        return None


def _mapi_string(message, entry_types: tuple[int, ...]) -> str | None:
    try:
        record_set_count = message.number_of_record_sets
    except Exception:
        return None
    for set_index in range(record_set_count):
        try:
            record_set = message.get_record_set(set_index)
        except Exception:
            continue
        for entry_index in range(record_set.number_of_entries):
            try:
                entry = record_set.get_entry(entry_index)
            except Exception:
                continue
            if entry.entry_type not in entry_types:
                continue
            try:
                value = entry.data_as_string
            except Exception:
                continue
            if isinstance(value, bytes):
                value = value.decode("utf-8", errors="replace")
            if isinstance(value, str) and value.strip():
                return value.strip()
    return None


def extract_from_addresses(message) -> list[str]:
    """Return lowercased From addresses from transport headers or MAPI fields."""
    parsed = _parse_headers(_transport_headers(message))
    addresses: list[str] = []
    if parsed is not None:
        values = parsed.get_all("From") or []
        for _, address in email.utils.getaddresses([str(value) for value in values]):
            normalized = address.strip().lower()
            if normalized and "@" in normalized and normalized not in addresses:
                addresses.append(normalized)
    if not addresses:
        fallback = _mapi_string(message, (MAPI_SENDER_EMAIL, MAPI_SENDER_EMAIL_ALT))
        if fallback:
            _, address = email.utils.parseaddr(fallback)
            normalized = (address or fallback).strip().lower()
            if normalized and "@" in normalized:
                addresses.append(normalized)
    return addresses


def _message_matches(message, configured_addresses: set[str]) -> bool:
    return any(address in configured_addresses for address in extract_from_addresses(message))


def _decode_body(data) -> str | None:
    if data is None:
        return None
    if isinstance(data, str):
        return data
    if isinstance(data, (bytes, bytearray)):
        raw = bytes(data)
        try:
            return raw.decode("utf-8")
        except UnicodeDecodeError:
            return raw.decode("latin-1", errors="replace")
    return str(data)


def _attachment_mime_type(attachment, filename: str) -> str:
    try:
        record_set_count = attachment.number_of_record_sets
    except Exception:
        record_set_count = 0
    for set_index in range(record_set_count):
        try:
            record_set = attachment.get_record_set(set_index)
        except Exception:
            continue
        for entry_index in range(record_set.number_of_entries):
            try:
                entry = record_set.get_entry(entry_index)
            except Exception:
                continue
            if entry.entry_type != MAPI_ATTACH_MIME_TAG:
                continue
            try:
                value = entry.data_as_string
            except Exception:
                continue
            if isinstance(value, bytes):
                value = value.decode("ascii", errors="replace")
            if isinstance(value, str) and "/" in value:
                maintype, _, subtype = value.strip().partition("/")
                if maintype and subtype:
                    return f"{maintype}/{subtype}"
    guessed, _ = mimetypes.guess_type(filename)
    return guessed or "application/octet-stream"


def _collect_attachments(message) -> list[tuple[str, str, bytes]]:
    attachments: list[tuple[str, str, bytes]] = []
    try:
        count = message.number_of_attachments
    except Exception:
        count = 0
    for index in range(count):
        try:
            attachment = message.get_attachment(index)
            filename = (attachment.long_filename or "").strip() or f"attachment-{index + 1}"
            size = int(attachment.size or 0)
            data = bytes(attachment.read_buffer(size)) if size > 0 else b""
            mime = _attachment_mime_type(attachment, filename)
        except Exception:
            raise
        attachments.append((filename, mime, data))
    return attachments


def build_eml(message) -> bytes:
    """Reconstruct a plain RFC 5322 .eml from a pypff message.

    Original transport headers are kept, except MIME framing headers which are
    regenerated for the reconstructed plain/HTML/attachment structure. Raises
    :class:`NoBodyError` when there is no body and no attachment to store.
    """
    headers_text = _transport_headers(message)
    parsed_headers = _parse_headers(headers_text)
    plain = _decode_body(getattr(message, "plain_text_body", None))
    html = _decode_body(getattr(message, "html_body", None))
    attachments = _collect_attachments(message)
    if not plain and not html and not attachments:
        raise NoBodyError()

    result = email.message.EmailMessage(policy=email.policy.SMTP)
    if parsed_headers is not None:
        for key, value in parsed_headers.raw_items():
            if key.lower() in HEADER_ONLY_EXCLUDED:
                continue
            result[key] = value

    # Fallbacks for messages whose PST transport headers were not stored.
    if not result.get("Subject"):
        subject = getattr(message, "subject", None)
        if isinstance(subject, bytes):
            subject = subject.decode("utf-8", errors="replace")
        if subject:
            result["Subject"] = str(subject)
    if not result.get("From"):
        sender_name = getattr(message, "sender_name", None) or ""
        if isinstance(sender_name, bytes):
            sender_name = sender_name.decode("utf-8", errors="replace")
        sender_email = _mapi_string(message, (MAPI_SENDER_EMAIL, MAPI_SENDER_EMAIL_ALT)) or ""
        if sender_email or sender_name:
            result["From"] = email.utils.formataddr((str(sender_name), sender_email))
    if not result.get("Date"):
        delivery_time = getattr(message, "delivery_time", None)
        if delivery_time is not None:
            try:
                result["Date"] = email.utils.format_datetime(delivery_time)
            except Exception:
                pass

    if plain and html:
        result.set_content(plain, subtype="plain", charset="utf-8")
        result.add_alternative(html, subtype="html", charset="utf-8")
    elif html:
        result.set_content(html, subtype="html", charset="utf-8")
    else:
        result.set_content(plain or "", subtype="plain", charset="utf-8")

    for filename, mime, data in attachments:
        maintype, _, subtype = mime.partition("/")
        result.add_attachment(
            data,
            maintype=maintype or "application",
            subtype=subtype or "octet-stream",
            filename=filename,
        )

    if not result.get("MIME-Version"):
        result["MIME-Version"] = "1.0"
    return result.as_bytes(policy=email.policy.SMTP)


def inspect_pst(workspace: Path, pst_path: Path) -> dict:
    """Preview folder candidates and sender-match counts without writing files."""
    addresses = read_setup_addresses(workspace)
    configured = set(addresses)
    pff = _open_pst(pst_path)
    try:
        folder_infos: list[dict] = []
        any_messages = False
        for folder_path, folder in _iter_folders(pff):
            try:
                total = int(folder.number_of_sub_messages or 0)
            except Exception:
                total = 0
            if total:
                any_messages = True
            matches = 0
            for index in range(total):
                try:
                    message = folder.get_sub_message(index)
                except Exception:
                    continue
                if _message_matches(message, configured):
                    matches += 1
            candidate = is_sent_folder_name(folder_path.rsplit("/", 1)[-1])
            if total > 0 or candidate:
                folder_infos.append(
                    {
                        "folder": folder_path,
                        "totalMessages": total,
                        "fromMatchMessages": matches,
                        "candidate": candidate,
                    }
                )
    finally:
        pff.close()
    if not any_messages:
        raise AdapterDomainError("empty_pst")
    candidates = [info for info in folder_infos if info["candidate"]]
    return {
        "status": "ok",
        "pstFileName": pst_path.name,
        "configuredAddressCount": len(addresses),
        "folders": folder_infos,
        "candidateFolderCount": len(candidates),
        "candidateMessageCount": sum(info["fromMatchMessages"] for info in candidates),
    }


def _validate_source_id(source_id: str) -> str:
    if not isinstance(source_id, str) or not SOURCE_ID_PATTERN.match(source_id):
        raise AdapterDomainError("invalid_source_id")
    return source_id


def import_pst(
    workspace: Path,
    pst_path: Path,
    source_id: str,
    selected_folders: list[str],
    output_dir: Path | None = None,
) -> dict:
    """Convert matching messages from selected folders into .eml + manifest."""
    source_id = _validate_source_id(source_id)
    addresses = read_setup_addresses(workspace)
    configured = set(addresses)
    selected: list[str] = []
    for folder in selected_folders:
        if isinstance(folder, str) and folder.strip() and folder not in selected:
            selected.append(folder)
    if not selected:
        raise AdapterDomainError("no_folders_selected")

    pff = _open_pst(pst_path)
    owns_staging = output_dir is None
    eml_root = workspace / "data" / "private" / "eml"
    if owns_staging:
        staged = eml_root / f".staging-{source_id}-{os.getpid()}"
    else:
        staged = output_dir
    try:
        all_folders = _iter_folders(pff)
        by_path = {path: folder for path, folder in all_folders}
        for folder_name in selected:
            if folder_name not in by_path:
                raise AdapterDomainError("unknown_folder")
            if not is_sent_folder_name(folder_name.rsplit("/", 1)[-1]):
                raise AdapterDomainError("not_sent_folder")
        any_messages = any(
            int(folder.number_of_sub_messages or 0) > 0 for _, folder in all_folders
        )
        if not any_messages:
            raise AdapterDomainError("empty_pst")

        if owns_staging and staged.exists():
            shutil.rmtree(staged)
        staged.mkdir(parents=True, exist_ok=True)

        imported = 0
        skipped = 0
        dropped = 0
        skip_reasons: Counter[str] = Counter()
        drop_reasons: Counter[str] = Counter()
        manifest_rows: list[dict] = []

        for folder_name in selected:
            folder = by_path[folder_name]
            total = int(folder.number_of_sub_messages or 0)
            for index in range(total):
                try:
                    message = folder.get_sub_message(index)
                except Exception:
                    dropped += 1
                    drop_reasons["message_unreadable"] += 1
                    manifest_rows.append(
                        {
                            "source_id": source_id,
                            "eml_file": None,
                            "folder": folder_name,
                            "status": "dropped",
                            "reason": "message_unreadable",
                        }
                    )
                    continue
                if not _message_matches(message, configured):
                    skipped += 1
                    skip_reasons["from_mismatch"] += 1
                    manifest_rows.append(
                        {
                            "source_id": source_id,
                            "eml_file": None,
                            "folder": folder_name,
                            "status": "skipped",
                            "reason": "from_mismatch",
                        }
                    )
                    continue
                try:
                    eml_bytes = build_eml(message)
                except NoBodyError:
                    dropped += 1
                    drop_reasons["no_body"] += 1
                    manifest_rows.append(
                        {
                            "source_id": source_id,
                            "eml_file": None,
                            "folder": folder_name,
                            "status": "dropped",
                            "reason": "no_body",
                        }
                    )
                    continue
                except Exception:
                    dropped += 1
                    drop_reasons["conversion_failed"] += 1
                    manifest_rows.append(
                        {
                            "source_id": source_id,
                            "eml_file": None,
                            "folder": folder_name,
                            "status": "dropped",
                            "reason": "conversion_failed",
                        }
                    )
                    continue
                imported += 1
                file_name = f"msg-{imported:04d}.eml"
                (staged / file_name).write_bytes(eml_bytes)
                manifest_rows.append(
                    {
                        "source_id": source_id,
                        "eml_file": file_name,
                        "folder": folder_name,
                        "status": "imported",
                        "reason": None,
                    }
                )

        manifest_lines = [
            json.dumps(row, ensure_ascii=False, sort_keys=True) for row in manifest_rows
        ]
        (staged / "import_manifest.jsonl").write_text(
            "\n".join(manifest_lines) + ("\n" if manifest_lines else ""),
            encoding="utf-8",
        )

        if owns_staging:
            eml_root.mkdir(parents=True, exist_ok=True)
            final_dir = eml_root / source_id
            backup_dir = eml_root / f".old-{source_id}-{os.getpid()}"
            if backup_dir.exists():
                shutil.rmtree(backup_dir)
            if final_dir.exists():
                final_dir.rename(backup_dir)
            try:
                staged.rename(final_dir)
            except Exception:
                if final_dir.exists():
                    shutil.rmtree(final_dir, ignore_errors=True)
                if backup_dir.exists():
                    backup_dir.rename(final_dir)
                raise
            else:
                if backup_dir.exists():
                    shutil.rmtree(backup_dir, ignore_errors=True)
    finally:
        pff.close()
        if owns_staging and staged.exists():
            shutil.rmtree(staged, ignore_errors=True)

    return {
        "status": "ok",
        "sourceId": source_id,
        "imported": imported,
        "skipped": skipped,
        "dropped": dropped,
        "skipReasons": dict(sorted(skip_reasons.items())),
        "dropReasons": dict(sorted(drop_reasons.items())),
        "folders": selected,
        "emlDirectory": f"data/private/eml/{source_id}",
        "manifestPath": f"data/private/eml/{source_id}/import_manifest.jsonl",
    }


def parse_args(argv: list[str] | None) -> tuple[str, dict]:
    args = list(sys.argv[1:] if argv is None else argv)
    if not args:
        raise ValueError("missing command")
    command = args[0]
    options: dict = {
        "workspace": None,
        "pst": None,
        "source_id": None,
        "output_dir": None,
        "folders": [],
    }
    index = 1
    while index < len(args):
        token = args[index]
        if token in (
            "--workspace",
            "--pst",
            "--source-id",
            "--output-dir",
            "--folder",
        ):
            if index + 1 >= len(args):
                raise ValueError("missing argument value")
            value = args[index + 1]
            index += 2
            if token == "--workspace":
                options["workspace"] = value
            elif token == "--pst":
                options["pst"] = value
            elif token == "--source-id":
                options["source_id"] = value
            elif token == "--output-dir":
                options["output_dir"] = value
            else:
                options["folders"].append(value)
            continue
        raise ValueError("unknown argument")
    if not options["workspace"]:
        raise ValueError("workspace argument is required")
    if not options["pst"]:
        raise ValueError("pst argument is required")
    return command, options


def main(argv: list[str] | None) -> int:
    command, options = parse_args(argv)
    workspace = Path(options["workspace"])
    pst_path = Path(options["pst"])
    try:
        if command == "preview":
            payload = inspect_pst(workspace, pst_path)
        elif command == "import":
            if not options["source_id"]:
                raise AdapterDomainError("invalid_source_id")
            payload = import_pst(
                workspace,
                pst_path,
                options["source_id"],
                list(options["folders"]),
                Path(options["output_dir"]) if options["output_dir"] else None,
            )
        else:
            raise ValueError("unknown command")
    except AdapterDomainError as error:
        safe_print(
            json.dumps(
                {"status": "error", "code": error.code},
                ensure_ascii=False,
                sort_keys=True,
            )
        )
        return 1
    safe_print(json.dumps(payload, ensure_ascii=False, sort_keys=True))
    return 0


if __name__ == "__main__":
    raise SystemExit(run_safely(main))
