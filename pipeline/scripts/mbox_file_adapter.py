"""Generic MBOX file Source Adapter.

Reads one or multiple ``.mbox`` files or a folder of them (for example an
Apple Mail export, a Thunderbird mbox export, or another mail tool), finds
Sent-named mbox candidates, and converts messages whose ``From`` address
matches the configured sending addresses into plain ``.eml`` files plus
``import_manifest.jsonl`` inside the workflow-provided ``--output-dir`` staging
directory. The shared Rust Source workflow owns the atomic swap into
``data/private/eml/<source_id>/``.

Rules:

- Configured sending addresses come from ``profile/setup_state.json``.
- A file is a Sent candidate when its name/path is Sent-named and it contains
  at least one well-formed message from a configured address.
- Only confirmed Sent-named entries import messages; inside them, only
  From-matching messages are written as ``.eml``. Original exports are only
  read and never modified.
- Mbox parsing, ``From `` unescaping, header/attachment/Unicode preservation,
  and From matching come from the shared stdlib :mod:`mbox_common` module.

Usage::

    python scripts/mbox_file_adapter.py preview --workspace <dir> \
        --path <mbox-or-folder> [--path ...]
    python scripts/mbox_file_adapter.py import --workspace <dir> \
        --path <mbox-or-folder> [--path ...] \
        --source-id <id> --output-dir <staging-dir> [--entry <entry> ...]
"""

from __future__ import annotations

import json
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
    collect_mbox_files,
    display_name,
    is_sent_export_name,
    manifest_row,
    read_mbox_messages,
    read_setup_addresses,
    unique_entry_id,
    validate_source_id,
)
from safe_print import run_safely, safe_print  # noqa: E402


@dataclass
class MboxEntry:
    entry_id: str
    path: Path
    sent_named: bool


def collect_entries(input_paths: list[str]) -> list[MboxEntry]:
    """Expand input .mbox files/folders into unique entries without writing."""
    if not input_paths:
        raise MboxDomainError("export_not_found")
    entries: list[MboxEntry] = []
    taken: set[str] = set()
    for raw_path in input_paths:
        path = Path(raw_path)
        if not path.exists():
            raise MboxDomainError("export_not_found")
        if path.is_dir():
            for relative_name, full_path in collect_mbox_files(path):
                entry_id = unique_entry_id(relative_name, taken)
                entries.append(
                    MboxEntry(
                        entry_id=entry_id,
                        path=full_path,
                        sent_named=is_sent_export_name(relative_name),
                    )
                )
            continue
        if not path.is_file():
            raise MboxDomainError("export_not_found")
        if not path.name.casefold().endswith(".mbox"):
            raise MboxDomainError("invalid_export")
        entry_id = unique_entry_id(path.name, taken)
        entries.append(
            MboxEntry(
                entry_id=entry_id,
                path=path,
                sent_named=is_sent_export_name(path.name),
            )
        )
    if not entries:
        raise MboxDomainError("empty_export")
    return entries


def _safe_read_messages(entry: MboxEntry):
    try:
        return read_mbox_messages(entry.path)
    except MboxDomainError:
        raise
    except OSError:
        raise MboxDomainError("invalid_export")


def _from_matches(info, configured: set[str]) -> bool:
    return any(address in configured for address in info.from_addresses)


def inspect_mbox(workspace: Path, input_paths: list[str]) -> dict:
    """Preview Sent-named mbox candidates and counts without writing files."""
    addresses = read_setup_addresses(workspace)
    configured = set(addresses)
    entries = collect_entries(input_paths)
    folders: list[dict] = []
    total_messages = 0
    from_match_total = 0
    candidate_message_total = 0
    candidate_folder_count = 0
    for entry in entries:
        messages = _safe_read_messages(entry)
        total_entry = len(messages)
        total_messages += total_entry
        entry_from_match = 0
        entry_candidates = 0
        for info in messages:
            if info.parse_error is not None:
                continue
            if not _from_matches(info, configured):
                continue
            entry_from_match += 1
            if entry.sent_named:
                entry_candidates += 1
        candidate = entry.sent_named and entry_candidates > 0
        if candidate:
            candidate_folder_count += 1
        candidate_message_total += entry_candidates
        from_match_total += entry_from_match
        folders.append(
            {
                "folder": entry.entry_id,
                "totalMessages": total_entry,
                "fromMatchMessages": entry_from_match,
                "candidateMessages": entry_candidates,
                "candidate": candidate,
            }
        )
    if total_messages == 0:
        raise MboxDomainError("empty_export")
    if candidate_message_total == 0:
        raise MboxDomainError("no_sent_candidates")
    return {
        "status": "ok",
        "pstFileName": display_name(input_paths, "MBOX export"),
        "configuredAddressCount": len(addresses),
        "totalMessageCount": total_messages,
        "fromMatchMessageCount": from_match_total,
        "folders": folders,
        "candidateFolderCount": candidate_folder_count,
        "candidateMessageCount": candidate_message_total,
    }


def import_mbox(
    workspace: Path,
    input_paths: list[str],
    source_id: str,
    selected_entries: list[str],
    output_dir: Path | None,
) -> dict:
    """Convert confirmed From-matching messages from Sent-named entries."""
    source_id = validate_source_id(source_id)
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
    entries = collect_entries(input_paths)
    by_entry = {entry.entry_id: entry for entry in entries}
    for entry_name in selected:
        if entry_name not in by_entry:
            raise MboxDomainError("unknown_entry")
    output_dir.mkdir(parents=True, exist_ok=True)

    imported = 0
    skipped = 0
    dropped = 0
    qualifying_count = 0
    skip_reasons: Counter[str] = Counter()
    drop_reasons: Counter[str] = Counter()
    manifest_rows: list[dict] = []

    for entry_name in selected:
        entry = by_entry[entry_name]
        for info in _safe_read_messages(entry):
            if info.parse_error is not None:
                dropped += 1
                drop_reasons[info.parse_error] += 1
                manifest_rows.append(
                    manifest_row(source_id, None, entry_name, "dropped", info.parse_error)
                )
                continue
            if not _from_matches(info, configured):
                skipped += 1
                skip_reasons["from_mismatch"] += 1
                manifest_rows.append(
                    manifest_row(source_id, None, entry_name, "skipped", "from_mismatch")
                )
                continue
            if not entry.sent_named:
                skipped += 1
                skip_reasons["not_sent_named"] += 1
                manifest_rows.append(
                    manifest_row(source_id, None, entry_name, "skipped", "not_sent_named")
                )
                continue
            qualifying_count += 1
            if not info.has_content:
                dropped += 1
                drop_reasons["no_body"] += 1
                manifest_rows.append(
                    manifest_row(source_id, None, entry_name, "dropped", "no_body")
                )
                continue
            try:
                eml_bytes = build_eml(info)
            except NoBodyError:
                dropped += 1
                drop_reasons["no_body"] += 1
                manifest_rows.append(
                    manifest_row(source_id, None, entry_name, "dropped", "no_body")
                )
                continue
            except Exception:
                dropped += 1
                drop_reasons["conversion_failed"] += 1
                manifest_rows.append(
                    manifest_row(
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
                manifest_row(source_id, file_name, entry_name, "imported", None)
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
        "paths": [],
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
                options["paths"].append(value)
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
    if not options["paths"]:
        raise ValueError("path argument is required")
    return command, options


def main(argv: list[str] | None) -> int:
    try:
        command, options = parse_args(argv)
        workspace = Path(options["workspace"])
        if command == "preview":
            payload = inspect_mbox(workspace, list(options["paths"]))
        elif command == "import":
            if not options["source_id"]:
                raise MboxDomainError("invalid_source_id")
            payload = import_mbox(
                workspace,
                list(options["paths"]),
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
        safe_print('{"code": "adapter_failed", "status": "error"}')
        return 1
    safe_print(json.dumps(payload, ensure_ascii=False, sort_keys=True))
    return 0


if __name__ == "__main__":
    raise SystemExit(run_safely(main))
