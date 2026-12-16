"""Thunderbird local profile / Sent mbox Source Adapter.

Reads plain local Thunderbird mbox files from a profile folder, a mail folder,
or a single Sent mbox file, finds Sent-named mbox candidates (for example
``Sent``, ``Sent Items``, ``Sent.mbox``), and writes plain ``.eml`` files plus
``import_manifest.jsonl`` into the workflow-provided ``--output-dir`` staging
directory. The shared Rust Source workflow owns the atomic swap into
``data/private/eml/<source_id>/``.

Rules:

- Configured sending addresses come from ``profile/setup_state.json``.
- Only plain local mbox files with Sent-like names are read; Thunderbird
  profile databases, ``.msf`` indexes, password stores, and other files are
  ignored. Nothing in the profile or export is ever written or modified.
- Only messages whose From address matches a configured sending address are
  converted. Reused shared mbox parsing/conversion lives in ``mbox_common.py``.
- Malformed message blocks are dropped with safe reason codes; a selected
  Sent mbox file that is not an mbox at all is a safe ``invalid_export`` error.

Usage::

    python scripts/thunderbird_adapter.py preview --workspace <dir> \
        --path <profile-or-folder-or-mbox>
    python scripts/thunderbird_adapter.py import --workspace <dir> \
        --path <profile-or-folder-or-mbox> --source-id <id> \
        --output-dir <staging-dir> [--entry <entry> ...]
"""

from __future__ import annotations

import json
import os
import re
import sys
from collections import Counter
from dataclasses import dataclass
from pathlib import Path

SCRIPTS_DIR = Path(__file__).resolve().parent
if str(SCRIPTS_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPTS_DIR))

from mbox_common import (  # noqa: E402
    MboxDomainError,
    NoBodyError,
    build_eml,
    is_sent_export_name,
    read_mbox_messages,
    read_setup_addresses,
)
from safe_print import run_safely, safe_print  # noqa: E402

SOURCE_ID_PATTERN = re.compile(r"^[a-z0-9][a-z0-9_-]{1,63}$")
_ALLOWED_MBOX_SUFFIXES = {"", ".mbox", ".mbx"}


@dataclass
class ThunderbirdEntry:
    entry_id: str
    path: Path


def _is_sent_mbox_filename(name: str) -> bool:
    """True for a plain Sent-named Thunderbird mbox file name.

    Thunderbird stores folder mailboxes as extensionless files (``Sent``,
    ``Sent Items``) and keeps ``.msf`` summary indexes beside them; both the
    sidecars and unrelated profile files are ignored. Sent-name matching is
    shared with the Gmail Takeout fallback in ``mbox_common``.
    """
    if not name or name.startswith(".") or name.startswith("._"):
        return False
    if Path(name).suffix.casefold() not in _ALLOWED_MBOX_SUFFIXES:
        return False
    return is_sent_export_name(name)


def _raise_walk_error(error: OSError) -> None:
    raise error


def _collect_dir_entries(root: Path) -> list[ThunderbirdEntry]:
    found: list[ThunderbirdEntry] = []
    try:
        for current, dirs, files in os.walk(
            root, onerror=_raise_walk_error, followlinks=False
        ):
            current_path = Path(current)
            dirs[:] = sorted(
                directory
                for directory in dirs
                if not directory.startswith(".")
                and directory != "__MACOSX"
                and not (current_path / directory).is_symlink()
            )
            for filename in sorted(files):
                if not _is_sent_mbox_filename(filename):
                    continue
                full = current_path / filename
                try:
                    if full.is_symlink() or not full.is_file():
                        continue
                except OSError as error:
                    raise error
                relative = full.relative_to(root).as_posix()
                found.append(ThunderbirdEntry(entry_id=relative, path=full))
    except MboxDomainError:
        raise
    except OSError:
        raise MboxDomainError("invalid_export")
    found.sort(key=lambda item: item.entry_id.casefold())
    return found


def collect_entries(input_path: str) -> list[ThunderbirdEntry]:
    """Resolve a profile/folder/mbox path into Sent-named mbox entries.

    Symlinks are never followed. Missing paths report ``export_not_found``;
    unreadable paths report a safe ``invalid_export``; a profile or folder with
    no Sent-named mbox candidates reports ``empty_export``.
    """
    if not isinstance(input_path, str) or not input_path.strip():
        raise MboxDomainError("export_not_found")
    path = Path(input_path)
    try:
        exists = path.exists()
    except OSError:
        raise MboxDomainError("invalid_export")
    if not exists:
        raise MboxDomainError("export_not_found")
    try:
        if path.is_dir():
            entries = _collect_dir_entries(path)
        elif path.is_file():
            if _is_sent_mbox_filename(path.name):
                entries = [ThunderbirdEntry(entry_id=path.name, path=path)]
            else:
                entries = []
        else:
            raise MboxDomainError("invalid_export")
    except MboxDomainError:
        raise
    except OSError:
        raise MboxDomainError("invalid_export")
    if not entries:
        raise MboxDomainError("empty_export")
    return entries


def _display_name(input_path: str) -> str:
    path = Path(input_path)
    name = path.name.strip()
    return name if name else "Thunderbird profile"


def _safe_read_messages(entry: ThunderbirdEntry):
    try:
        return read_mbox_messages(entry.path)
    except MboxDomainError:
        raise
    except OSError:
        raise MboxDomainError("invalid_export")


def _from_matches(info, configured: set[str]) -> bool:
    return any(address in configured for address in info.from_addresses)


def inspect_thunderbird(workspace: Path, input_path: str) -> dict:
    """Preview Sent-named mbox candidates and counts without writing files."""
    addresses = read_setup_addresses(workspace)
    configured = set(addresses)
    entries = collect_entries(input_path)
    folders: list[dict] = []
    total_messages = 0
    from_match_total = 0
    for entry in entries:
        messages = _safe_read_messages(entry)
        total_entry = len(messages)
        total_messages += total_entry
        entry_from_match = 0
        for info in messages:
            if info.parse_error is not None:
                continue
            if _from_matches(info, configured):
                entry_from_match += 1
        from_match_total += entry_from_match
        folders.append(
            {
                "folder": entry.entry_id,
                "totalMessages": total_entry,
                "fromMatchMessages": entry_from_match,
                "candidateMessages": entry_from_match,
                "candidate": entry_from_match > 0,
            }
        )
    if total_messages == 0:
        raise MboxDomainError("empty_export")
    if from_match_total == 0:
        raise MboxDomainError("no_sent_candidates")
    candidate_folder_count = sum(1 for item in folders if item["candidate"])
    return {
        "status": "ok",
        "pstFileName": _display_name(input_path),
        "configuredAddressCount": len(addresses),
        "totalMessageCount": total_messages,
        "fromMatchMessageCount": from_match_total,
        "folders": folders,
        "candidateFolderCount": candidate_folder_count,
        "candidateMessageCount": from_match_total,
    }


def _validate_source_id(source_id: str) -> str:
    if not isinstance(source_id, str) or not SOURCE_ID_PATTERN.match(source_id):
        raise MboxDomainError("invalid_source_id")
    return source_id


def _manifest_row(
    source_id: str,
    eml_file: str | None,
    folder: str,
    status: str,
    reason: str | None,
) -> dict:
    return {
        "source_id": source_id,
        "eml_file": eml_file,
        "folder": folder,
        "status": status,
        "reason": reason,
    }


def import_thunderbird(
    workspace: Path,
    input_path: str,
    source_id: str,
    selected_entries: list[str],
    output_dir: Path | None,
) -> dict:
    """Convert confirmed Sent mbox entries' From-matching messages into .eml."""
    source_id = _validate_source_id(source_id)
    if output_dir is None:
        raise MboxDomainError("adapter_failed")
    addresses = read_setup_addresses(workspace)
    configured = set(addresses)
    selected: list[str] = []
    for entry_name in selected_entries:
        if isinstance(entry_name, str):
            trimmed = entry_name.strip()
            if trimmed and trimmed not in selected:
                selected.append(trimmed)
    if not selected:
        raise MboxDomainError("no_folders_selected")
    entries = collect_entries(input_path)
    by_entry = {entry.entry_id: entry for entry in entries}
    for entry_name in selected:
        if entry_name not in by_entry:
            raise MboxDomainError("unknown_entry")
    try:
        output_dir.mkdir(parents=True, exist_ok=True)
    except OSError:
        raise MboxDomainError("replace_failed")

    imported = 0
    skipped = 0
    dropped = 0
    qualifying_count = 0
    skip_reasons: Counter[str] = Counter()
    drop_reasons: Counter[str] = Counter()
    manifest_rows: list[dict] = []

    for entry_name in selected:
        entry = by_entry[entry_name]
        messages = _safe_read_messages(entry)
        for info in messages:
            if info.parse_error is not None:
                dropped += 1
                drop_reasons[info.parse_error] += 1
                manifest_rows.append(
                    _manifest_row(
                        source_id, None, entry_name, "dropped", info.parse_error
                    )
                )
                continue
            if not _from_matches(info, configured):
                skipped += 1
                skip_reasons["from_mismatch"] += 1
                manifest_rows.append(
                    _manifest_row(
                        source_id, None, entry_name, "skipped", "from_mismatch"
                    )
                )
                continue
            qualifying_count += 1
            if not info.has_content:
                dropped += 1
                drop_reasons["no_body"] += 1
                manifest_rows.append(
                    _manifest_row(source_id, None, entry_name, "dropped", "no_body")
                )
                continue
            try:
                eml_bytes = build_eml(info)
            except NoBodyError:
                dropped += 1
                drop_reasons["no_body"] += 1
                manifest_rows.append(
                    _manifest_row(source_id, None, entry_name, "dropped", "no_body")
                )
                continue
            except Exception:
                dropped += 1
                drop_reasons["conversion_failed"] += 1
                manifest_rows.append(
                    _manifest_row(
                        source_id, None, entry_name, "dropped", "conversion_failed"
                    )
                )
                continue
            imported += 1
            file_name = f"msg-{imported:04d}.eml"
            try:
                (output_dir / file_name).write_bytes(eml_bytes)
            except OSError:
                raise MboxDomainError("replace_failed")
            manifest_rows.append(
                _manifest_row(source_id, file_name, entry_name, "imported", None)
            )

    if qualifying_count == 0:
        raise MboxDomainError("no_sent_candidates")
    manifest_lines = [
        json.dumps(row, ensure_ascii=False, sort_keys=True) for row in manifest_rows
    ]
    try:
        (output_dir / "import_manifest.jsonl").write_text(
            "\n".join(manifest_lines) + ("\n" if manifest_lines else ""),
            encoding="utf-8",
            newline="\n",
        )
    except OSError:
        raise MboxDomainError("replace_failed")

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
        "path": None,
        "source_id": None,
        "output_dir": None,
        "entries": [],
    }
    index = 1
    while index < len(args):
        token = args[index]
        if token in (
            "--workspace",
            "--path",
            "--source-id",
            "--output-dir",
            "--entry",
        ):
            if index + 1 >= len(args):
                raise ValueError("missing argument value")
            value = args[index + 1]
            index += 2
            if token == "--workspace":
                options["workspace"] = value
            elif token == "--path":
                options["path"] = value
            elif token == "--source-id":
                options["source_id"] = value
            elif token == "--output-dir":
                options["output_dir"] = value
            else:
                options["entries"].append(value)
            continue
        raise ValueError("unknown argument")
    if not options["workspace"]:
        raise ValueError("workspace argument is required")
    if not options["path"]:
        raise ValueError("path argument is required")
    return command, options


def main(argv: list[str] | None) -> int:
    try:
        command, options = parse_args(argv)
        workspace = Path(options["workspace"])
        if command == "preview":
            payload = inspect_thunderbird(workspace, options["path"])
        elif command == "import":
            if not options["source_id"]:
                raise MboxDomainError("invalid_source_id")
            payload = import_thunderbird(
                workspace,
                options["path"],
                options["source_id"],
                list(options["entries"]),
                Path(options["output_dir"]) if options["output_dir"] else None,
            )
        else:
            raise ValueError("unknown command")
    except MboxDomainError as error:
        safe_print(
            json.dumps(
                {"status": "error", "code": error.code},
                ensure_ascii=False,
                sort_keys=True,
            )
        )
        return 1
    except Exception:
        safe_print(
            '{"code": "adapter_failed", "status": "error"}',
        )
        return 1
    safe_print(json.dumps(payload, ensure_ascii=False, sort_keys=True))
    return 0


if __name__ == "__main__":
    raise SystemExit(run_safely(main))
