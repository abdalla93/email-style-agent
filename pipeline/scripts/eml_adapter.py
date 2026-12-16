"""EML files Source Adapter: folder or .zip of .eml -> .eml in the Private Zone.

Contract (ADR 0004): this adapter only reads a user-selected folder (scanned
recursively for ``.eml`` files) or a ``.zip`` archive of ``.eml`` files and
writes plain ``.eml`` files for messages whose ``From`` address matches one of
the sending addresses saved in ``profile/setup_state.json``. Original files and
archives are never modified. Standard-library modules only.

Output layout in the Workspace (Private Zone only):

    data/private/eml/<source_id>/msg-0001.eml ...
    data/private/eml/<source_id>/import_manifest.jsonl

Every manifest row carries ``source_id`` (snake_case on disk). Manifest rows
contain only safe identifiers/enums (relative folder, eml file name, status,
reason code); no subjects, addresses, headers, or bodies are logged or written
to the manifest. Script stdout/stderr contain only counts, names, paths, and
error codes via :mod:`safe_print`.

Usage::

    python scripts/eml_adapter.py preview --workspace <dir> --eml-path <folder-or-zip>
    python scripts/eml_adapter.py import --workspace <dir> --eml-path <folder-or-zip> \
        --source-id <id> [--output-dir <staging-dir>]

When ``--output-dir`` is supplied (the shared Source workflow does this), the
adapter writes only into that staging directory; the workflow owns the atomic
swap into ``data/private/eml/<source_id>/``. Without it, direct CLI use keeps
the standalone staging/backup swap for backwards compatibility.
"""

from __future__ import annotations

import email
import email.parser
import email.policy
import email.utils
import json
import os
import re
import shutil
import sys
import zipfile
from collections import Counter
from contextlib import contextmanager
from pathlib import Path
from typing import Callable, Iterator

SCRIPTS_DIR = Path(__file__).resolve().parent
if str(SCRIPTS_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPTS_DIR))

from safe_print import run_safely, safe_print  # noqa: E402

SOURCE_ID_PATTERN = re.compile(r"^[a-z0-9][a-z0-9_-]{1,63}$")
DRIVE_PREFIX_PATTERN = re.compile(r"^[A-Za-z]:")

LOADER = Callable[[], bytes]


class AdapterDomainError(Exception):
    """Expected adapter error identified only by a safe code."""

    def __init__(self, code: str) -> None:
        super().__init__(code)
        self.code = code


class MessageUnreadable(Exception):
    """One .eml entry could not be read or parsed and is dropped safely."""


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


def _normalize_zip_name(name: str) -> str | None:
    """Return a safe relative posix path for a zip entry, or None if unsafe."""
    if not name or "\x00" in name:
        return None
    normalized = name.replace("\\", "/")
    if normalized.startswith("/") or DRIVE_PREFIX_PATTERN.match(normalized):
        return None
    parts = [part for part in normalized.split("/") if part not in ("", ".")]
    if not parts or any(part == ".." for part in parts):
        return None
    return "/".join(parts)


def _folder_loader(path: Path) -> LOADER:
    def load() -> bytes:
        try:
            return path.read_bytes()
        except OSError:
            raise MessageUnreadable() from None

    return load


def _zip_loader(archive: zipfile.ZipFile, info: zipfile.ZipInfo) -> LOADER:
    def load() -> bytes:
        try:
            return archive.read(info)
        except Exception:
            raise AdapterDomainError("invalid_eml_archive") from None

    return load


def _scan_folder(root: Path) -> tuple[list[tuple[str, LOADER]], int]:
    entries: list[tuple[str, LOADER]] = []
    ignored = 0
    for current_dir, dirnames, filenames in os.walk(root, followlinks=False):
        dirnames.sort()
        filenames.sort()
        current = Path(current_dir)
        for name in filenames:
            file_path = current / name
            if file_path.suffix.lower() != ".eml":
                ignored += 1
                continue
            try:
                relative_parent = file_path.parent.relative_to(root)
            except ValueError:
                continue
            folder = (
                "(root)" if relative_parent == Path(".") else relative_parent.as_posix()
            )
            entries.append((folder, _folder_loader(file_path)))
    return entries, ignored


def _zip_entries(
    archive: zipfile.ZipFile,
) -> tuple[list[tuple[str, LOADER]], int]:
    entries: list[tuple[str, LOADER]] = []
    ignored = 0
    for info in archive.infolist():
        name = info.filename
        if info.is_dir() or name.endswith(("/", "\\")):
            continue
        normalized = _normalize_zip_name(name)
        if normalized is None:
            ignored += 1
            continue
        if not normalized.lower().endswith(".eml"):
            ignored += 1
            continue
        parts = normalized.split("/")
        folder = "(root)" if len(parts) == 1 else "/".join(parts[:-1])
        entries.append((folder, _zip_loader(archive, info)))
    return entries, ignored


@contextmanager
def open_eml_input(
    input_path: Path,
) -> Iterator[tuple[list[tuple[str, LOADER]], int]]:
    """Yield ``(entries, ignored_count)`` for a folder or .zip without writing."""
    try:
        exists = input_path.exists()
    except OSError:
        raise AdapterDomainError("eml_not_found")
    if not exists:
        raise AdapterDomainError("eml_not_found")
    if input_path.is_dir():
        entries, ignored = _scan_folder(input_path)
        yield entries, ignored
        return
    if not input_path.is_file():
        raise AdapterDomainError("eml_not_found")
    try:
        archive = zipfile.ZipFile(input_path, "r")
    except Exception:
        raise AdapterDomainError("invalid_eml_archive") from None
    try:
        try:
            entries, ignored = _zip_entries(archive)
        except Exception:
            raise AdapterDomainError("invalid_eml_archive") from None
        yield entries, ignored
    finally:
        try:
            archive.close()
        except Exception:
            pass


def _parse_eml(raw: bytes):
    if not raw or not raw.strip():
        raise MessageUnreadable()
    try:
        message = email.parser.BytesParser(
            policy=email.policy.default
        ).parsebytes(raw)
    except Exception:
        raise MessageUnreadable() from None
    try:
        if not message.keys():
            raise MessageUnreadable()
    except MessageUnreadable:
        raise
    except Exception:
        raise MessageUnreadable() from None
    return message


def extract_from_addresses(message) -> list[str]:
    """Return lowercased From addresses parsed with the stdlib email module."""
    try:
        values = message.get_all("From", [])
    except Exception:
        return []
    from_values = [str(value) for value in values if value is not None]
    if not from_values:
        return []
    try:
        pairs = email.utils.getaddresses(from_values)
    except Exception:
        return []
    addresses: list[str] = []
    for _, address in pairs:
        normalized = (address or "").strip().lower()
        if normalized and "@" in normalized and normalized not in addresses:
            addresses.append(normalized)
    return addresses


def _message_matches(message, configured_addresses: set[str]) -> bool:
    return any(
        address in configured_addresses
        for address in extract_from_addresses(message)
    )


def _part_has_content(part) -> bool:
    if part.is_multipart():
        payload = part.get_payload()
        if isinstance(payload, list):
            return any(
                _part_has_content(child)
                for child in payload
                if child is not None
            )
        return False
    try:
        disposition = (part.get_content_disposition() or "").lower()
    except Exception:
        disposition = ""
    try:
        filename = part.get_filename()
    except Exception:
        filename = None
    if disposition == "attachment" or filename:
        return True
    try:
        content_type = (part.get_content_type() or "").lower()
    except Exception:
        content_type = "text/plain"
    if content_type in ("text/plain", "text/html"):
        try:
            content = part.get_content()
        except Exception:
            payload = part.get_payload(decode=True)
            if isinstance(payload, bytes):
                content = payload.decode("utf-8", errors="replace")
            else:
                content = str(part.get_payload() or "")
        return bool(str(content or "").strip())
    try:
        payload = part.get_payload(decode=True)
    except Exception:
        payload = None
    return bool(payload)


def _has_body_or_attachment(message) -> bool:
    try:
        return _part_has_content(message)
    except Exception:
        return False


def inspect_eml(workspace: Path, input_path: Path) -> dict:
    """Preview total .eml files and From-match counts without writing files."""
    addresses = read_setup_addresses(workspace)
    configured = set(addresses)
    total = 0
    matches = 0
    with open_eml_input(input_path) as (entries, ignored):
        if not entries:
            raise AdapterDomainError("empty_eml")
        for _folder, loader in entries:
            total += 1
            try:
                raw = loader()
                message = _parse_eml(raw)
            except MessageUnreadable:
                continue
            if _message_matches(message, configured):
                matches += 1
    return {
        "status": "ok",
        "inputName": input_path.name or "EML files",
        "configuredAddressCount": len(addresses),
        "totalEmlFiles": total,
        "fromMatchFiles": matches,
        "ignoredEntries": ignored,
    }


def _validate_source_id(source_id: str) -> str:
    if not isinstance(source_id, str) or not SOURCE_ID_PATTERN.match(source_id):
        raise AdapterDomainError("invalid_source_id")
    return source_id


def _manifest_row(
    source_id: str,
    folder: str,
    status: str,
    reason: str | None,
    eml_file: str | None = None,
) -> dict:
    return {
        "source_id": source_id,
        "eml_file": eml_file,
        "folder": folder,
        "status": status,
        "reason": reason,
    }


def import_eml(
    workspace: Path,
    input_path: Path,
    source_id: str,
    output_dir: Path | None = None,
) -> dict:
    """Convert From-matching .eml messages into .eml files + manifest."""
    source_id = _validate_source_id(source_id)
    addresses = read_setup_addresses(workspace)
    configured = set(addresses)
    owns_staging = output_dir is None
    eml_root = workspace / "data" / "private" / "eml"
    staged = (
        eml_root / f".staging-{source_id}-{os.getpid()}"
        if owns_staging
        else output_dir
    )
    try:
        with open_eml_input(input_path) as (entries, _ignored):
            if not entries:
                raise AdapterDomainError("empty_eml")
            if owns_staging and staged.exists():
                shutil.rmtree(staged)
            staged.mkdir(parents=True, exist_ok=True)

            imported = 0
            skipped = 0
            dropped = 0
            skip_reasons: Counter[str] = Counter()
            drop_reasons: Counter[str] = Counter()
            manifest_rows: list[dict] = []
            folders: set[str] = set()

            for folder, loader in entries:
                folders.add(folder)
                try:
                    raw = loader()
                    message = _parse_eml(raw)
                except MessageUnreadable:
                    dropped += 1
                    drop_reasons["message_unreadable"] += 1
                    manifest_rows.append(
                        _manifest_row(
                            source_id, folder, "dropped", "message_unreadable"
                        )
                    )
                    continue
                if not _message_matches(message, configured):
                    skipped += 1
                    skip_reasons["from_mismatch"] += 1
                    manifest_rows.append(
                        _manifest_row(
                            source_id, folder, "skipped", "from_mismatch"
                        )
                    )
                    continue
                if not _has_body_or_attachment(message):
                    dropped += 1
                    drop_reasons["no_body"] += 1
                    manifest_rows.append(
                        _manifest_row(source_id, folder, "dropped", "no_body")
                    )
                    continue
                imported += 1
                file_name = f"msg-{imported:04d}.eml"
                (staged / file_name).write_bytes(raw)
                manifest_rows.append(
                    _manifest_row(
                        source_id,
                        folder,
                        "imported",
                        None,
                        eml_file=file_name,
                    )
                )

            manifest_lines = [
                json.dumps(row, ensure_ascii=False, sort_keys=True)
                for row in manifest_rows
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
        "folders": sorted(folders),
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
        "eml_path": None,
        "source_id": None,
        "output_dir": None,
    }
    index = 1
    while index < len(args):
        token = args[index]
        if token in (
            "--workspace",
            "--eml-path",
            "--source-id",
            "--output-dir",
        ):
            if index + 1 >= len(args):
                raise ValueError("missing argument value")
            value = args[index + 1]
            index += 2
            if token == "--workspace":
                options["workspace"] = value
            elif token == "--eml-path":
                options["eml_path"] = value
            elif token == "--source-id":
                options["source_id"] = value
            else:
                options["output_dir"] = value
            continue
        raise ValueError("unknown argument")
    if not options["workspace"]:
        raise ValueError("workspace argument is required")
    if not options["eml_path"]:
        raise ValueError("eml-path argument is required")
    return command, options


def main(argv: list[str] | None) -> int:
    command, options = parse_args(argv)
    workspace = Path(options["workspace"])
    input_path = Path(options["eml_path"])
    try:
        if command == "preview":
            payload = inspect_eml(workspace, input_path)
        elif command == "import":
            if not options["source_id"]:
                raise AdapterDomainError("invalid_source_id")
            payload = import_eml(
                workspace,
                input_path,
                options["source_id"],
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
