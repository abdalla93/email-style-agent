"""Gmail / Google Workspace Takeout Source Adapter.

Reads Google Takeout mail exports (``.mbox`` files, ``.zip`` or ``.tgz``
archives, including split parts/per-label mboxes or folders of them), finds
Sent mail candidates, and writes plain ``.eml`` files plus
``import_manifest.jsonl`` into the workflow-provided ``--output-dir`` staging
directory. The shared Rust Source workflow owns the atomic swap into
``data/private/eml/<source_id>/``.

Rules:

- Configured sending addresses come from ``profile/setup_state.json``.
- ``X-Gmail-Labels`` is parsed as a CSV-aware list; a message qualifies as a
  Sent candidate only when its From address matches a configured address and
  the labels include ``Sent``.
- Only when the labels header is absent does a Sent-named export fallback
  apply (From match + Sent-named file/path).
- Messages duplicated across split parts or label mboxes are deduplicated by
  Message-ID, with a stable content fallback key when Message-ID is missing.
- Archives are extracted to a temporary directory outside the Workspace,
  guarded against path traversal/symlinks, and always cleaned up. Originals
  are never modified.

Usage::

    python scripts/gmail_takeout_adapter.py preview --workspace <dir> \
        --path <export-or-archive-or-folder> [--path ...]
    python scripts/gmail_takeout_adapter.py import --workspace <dir> \
        --path <export-or-archive-or-folder> [--path ...] \
        --source-id <id> --output-dir <staging-dir> [--entry <entry> ...]
"""

from __future__ import annotations

import json
import os
import re
import shutil
import sys
import tarfile
import tempfile
import zipfile
from collections import Counter
from dataclasses import dataclass
from pathlib import Path, PurePosixPath

SCRIPTS_DIR = Path(__file__).resolve().parent
if str(SCRIPTS_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPTS_DIR))

from mbox_common import (  # noqa: E402
    MboxDomainError,
    NoBodyError,
    SENT_LABEL,
    build_eml,
    read_mbox_messages,
    read_setup_addresses,
)
from safe_print import run_safely, safe_print  # noqa: E402

SOURCE_ID_PATTERN = re.compile(r"^[a-z0-9][a-z0-9_-]{1,63}$")
SENT_NAME_TOKENS = {"sent", "sentmail", "sentitems", "sentmessages"}
SENT_NAME_TOKENS_COMPACT = {"sentmail", "sentitems", "sentmessages"}
ARABIC_SENT_NAMES = ("العناصر المرسلة", "المرسلة", "البريد المرسل")


@dataclass
class ExportEntry:
    entry_id: str
    path: Path
    relative_name: str
    sent_named: bool


def _make_temp_root(workspace: Path) -> Path:
    """Create an extraction root under the system temp dir, outside Workspace."""
    root = Path(tempfile.mkdtemp(prefix="gmail-takeout-"))
    try:
        resolved_root = root.resolve()
        resolved_workspace = workspace.resolve()
        if (
            resolved_root == resolved_workspace
            or resolved_workspace in resolved_root.parents
        ):
            raise MboxDomainError("adapter_failed")
    except Exception:
        shutil.rmtree(root, ignore_errors=True)
        raise
    return root


def _safe_relative_member(name: str) -> Path | None:
    """Return a safe relative path or None for traversal/absolute names."""
    if not name or "\x00" in name:
        return None
    normalized = name.replace("\\", "/")
    if normalized.startswith("/"):
        return None
    if len(normalized) >= 2 and normalized[1] == ":" and normalized[0].isalpha():
        return None
    parts: list[str] = []
    for part in normalized.split("/"):
        if part in ("", "."):
            continue
        if part == ".." or ":" in part:
            return None
        parts.append(part)
    if not parts:
        return None
    return Path(*parts)


def _is_within(root: Path, candidate: Path) -> bool:
    try:
        resolved_root = root.resolve()
        resolved_candidate = candidate.resolve()
    except OSError:
        return False
    return resolved_candidate == resolved_root or resolved_root in resolved_candidate.parents


def _extract_zip(archive: Path, destination: Path) -> None:
    try:
        with zipfile.ZipFile(archive) as zip_file:
            for info in zip_file.infolist():
                relative = _safe_relative_member(info.filename)
                if relative is None:
                    if info.is_dir() and info.filename.replace("\\", "/") in (
                        ".",
                        "./",
                        "/",
                    ):
                        continue
                    raise MboxDomainError("invalid_archive")
                mode = (info.external_attr >> 16) & 0o170000
                if mode == 0o120000:
                    raise MboxDomainError("invalid_archive")
                target = destination / relative
                if not _is_within(destination, target):
                    raise MboxDomainError("invalid_archive")
                if info.is_dir():
                    target.mkdir(parents=True, exist_ok=True)
                    continue
                target.parent.mkdir(parents=True, exist_ok=True)
                with zip_file.open(info) as source, target.open("wb") as sink:
                    shutil.copyfileobj(source, sink)
    except MboxDomainError:
        raise
    except Exception:
        raise MboxDomainError("invalid_archive")


def _extract_tar(archive: Path, destination: Path) -> None:
    try:
        with tarfile.open(archive, mode="r:*") as tar_file:
            for member in tar_file.getmembers():
                relative = _safe_relative_member(member.name)
                if relative is None:
                    if member.isdir() and member.name.replace("\\", "/") in (".", "./"):
                        continue
                    raise MboxDomainError("invalid_archive")
                if member.issym() or member.islnk() or not (
                    member.isfile() or member.isdir()
                ):
                    raise MboxDomainError("invalid_archive")
                target = destination / relative
                if not _is_within(destination, target):
                    raise MboxDomainError("invalid_archive")
                if member.isdir():
                    target.mkdir(parents=True, exist_ok=True)
                    continue
                target.parent.mkdir(parents=True, exist_ok=True)
                source = tar_file.extractfile(member)
                if source is None:
                    raise MboxDomainError("invalid_archive")
                with source, target.open("wb") as sink:
                    shutil.copyfileobj(source, sink)
    except MboxDomainError:
        raise
    except Exception:
        raise MboxDomainError("invalid_archive")


def is_sent_export_name(name: str) -> bool:
    """True when a file/path looks like a Sent-named export for fallback."""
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


def _collect_mbox_files(directory: Path) -> list[tuple[str, Path]]:
    found: list[tuple[str, Path]] = []
    for root, dirs, files in os.walk(directory):
        dirs[:] = sorted(
            item for item in dirs if item not in ("__MACOSX",) and not item.startswith(".")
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


def _unique_entry_id(base: str, taken: set[str]) -> str:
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


def collect_entries(
    workspace: Path, input_paths: list[str]
) -> tuple[list[ExportEntry], Path | None]:
    """Expand input files/archives/folders into mbox entries.

    Extracted archive content lives in a temporary directory outside the
    Workspace; the caller must clean it up. On any error the temporary
    directory is cleaned up before the error propagates.
    """
    if not input_paths:
        raise MboxDomainError("export_not_found")
    temp_root: Path | None = None
    try:
        entries: list[ExportEntry] = []
        taken: set[str] = set()
        for raw_path in input_paths:
            path = Path(raw_path)
            if not path.exists():
                raise MboxDomainError("export_not_found")
            if path.is_dir():
                found = _collect_mbox_files(path)
                for relative_name, full_path in found:
                    entry_id = _unique_entry_id(relative_name, taken)
                    entries.append(
                        ExportEntry(
                            entry_id=entry_id,
                            path=full_path,
                            relative_name=relative_name,
                            sent_named=is_sent_export_name(relative_name),
                        )
                    )
                continue
            if not path.is_file():
                raise MboxDomainError("export_not_found")
            lower = path.name.casefold()
            if lower.endswith(".mbox"):
                entry_id = _unique_entry_id(path.name, taken)
                entries.append(
                    ExportEntry(
                        entry_id=entry_id,
                        path=path,
                        relative_name=path.name,
                        sent_named=is_sent_export_name(path.name),
                    )
                )
                continue
            if lower.endswith((".zip", ".tgz", ".tar.gz")):
                if temp_root is None:
                    temp_root = _make_temp_root(workspace)
                extraction = Path(
                    tempfile.mkdtemp(prefix="archive-", dir=str(temp_root))
                )
                if lower.endswith(".zip"):
                    _extract_zip(path, extraction)
                else:
                    _extract_tar(path, extraction)
                found = _collect_mbox_files(extraction)
                if not found:
                    raise MboxDomainError("empty_export")
                archive_label = path.name
                for relative_name, full_path in found:
                    entry_id = _unique_entry_id(
                        f"{archive_label}/{relative_name}", taken
                    )
                    entries.append(
                        ExportEntry(
                            entry_id=entry_id,
                            path=full_path,
                            relative_name=relative_name,
                            sent_named=is_sent_export_name(relative_name),
                        )
                    )
                continue
            raise MboxDomainError("invalid_export")
        if not entries:
            raise MboxDomainError("empty_export")
        return entries, temp_root
    except Exception:
        if temp_root is not None:
            shutil.rmtree(temp_root, ignore_errors=True)
        raise


def _display_name(input_paths: list[str]) -> str:
    names = [Path(item).name for item in input_paths if item.strip()]
    if not names:
        return "Takeout export"
    if len(names) == 1:
        return names[0]
    return f"{names[0]} (+{len(names) - 1})"


def _safe_read_messages(entry: ExportEntry):
    try:
        return read_mbox_messages(entry.path)
    except MboxDomainError:
        raise
    except OSError:
        raise MboxDomainError("invalid_export")


def _from_matches(info, configured: set[str]) -> bool:
    return any(address in configured for address in info.from_addresses)


def _message_qualifies(info, entry: ExportEntry, configured: set[str]) -> bool:
    if not _from_matches(info, configured):
        return False
    if info.labels is not None:
        return SENT_LABEL in info.labels
    return entry.sent_named


def inspect_gmail(workspace: Path, input_paths: list[str]) -> dict:
    """Preview Sent candidates and counts without writing any files."""
    addresses = read_setup_addresses(workspace)
    configured = set(addresses)
    entries, temp_root = collect_entries(workspace, input_paths)
    try:
        folders: list[dict] = []
        total_messages = 0
        sent_label_total = 0
        from_match_total = 0
        unique_candidates: set[str] = set()
        for entry in entries:
            messages = _safe_read_messages(entry)
            total_entry = len(messages)
            total_messages += total_entry
            entry_from_match = 0
            entry_sent_label = 0
            entry_seen: set[str] = set()
            for info in messages:
                if info.parse_error is not None:
                    continue
                if info.labels is not None and SENT_LABEL in info.labels:
                    entry_sent_label += 1
                if _from_matches(info, configured):
                    entry_from_match += 1
                if _message_qualifies(info, entry, configured):
                    unique_candidates.add(info.dedupe_key)
                    entry_seen.add(info.dedupe_key)
            sent_label_total += entry_sent_label
            from_match_total += entry_from_match
            candidate_messages = len(entry_seen)
            folders.append(
                {
                    "folder": entry.entry_id,
                    "totalMessages": total_entry,
                    "fromMatchMessages": entry_from_match,
                    "sentLabelMessages": entry_sent_label,
                    "candidateMessages": candidate_messages,
                    "candidate": candidate_messages > 0,
                }
            )
        if total_messages == 0:
            raise MboxDomainError("empty_export")
        if not unique_candidates:
            raise MboxDomainError("no_sent_candidates")
        candidate_folder_count = sum(1 for item in folders if item["candidate"])
        return {
            "status": "ok",
            "pstFileName": _display_name(input_paths),
            "configuredAddressCount": len(addresses),
            "totalMessageCount": total_messages,
            "sentLabelMessageCount": sent_label_total,
            "fromMatchMessageCount": from_match_total,
            "folders": folders,
            "candidateFolderCount": candidate_folder_count,
            "candidateMessageCount": len(unique_candidates),
        }
    finally:
        if temp_root is not None:
            shutil.rmtree(temp_root, ignore_errors=True)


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


def import_gmail(
    workspace: Path,
    input_paths: list[str],
    source_id: str,
    selected_entries: list[str],
    output_dir: Path | None,
) -> dict:
    """Convert confirmed Sent candidates from selected entries into .eml."""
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
    entries, temp_root = collect_entries(workspace, input_paths)
    try:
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
        seen_keys: set[str] = set()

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
                if info.labels is not None:
                    if SENT_LABEL not in info.labels:
                        skipped += 1
                        skip_reasons["sent_label_mismatch"] += 1
                        manifest_rows.append(
                            _manifest_row(
                                source_id,
                                None,
                                entry_name,
                                "skipped",
                                "sent_label_mismatch",
                            )
                        )
                        continue
                elif not entry.sent_named:
                    skipped += 1
                    skip_reasons["sent_fallback_unavailable"] += 1
                    manifest_rows.append(
                        _manifest_row(
                            source_id,
                            None,
                            entry_name,
                            "skipped",
                            "sent_fallback_unavailable",
                        )
                    )
                    continue

                qualifying_count += 1
                if not info.has_content:
                    dropped += 1
                    drop_reasons["no_body"] += 1
                    manifest_rows.append(
                        _manifest_row(
                            source_id, None, entry_name, "dropped", "no_body"
                        )
                    )
                    continue
                if info.dedupe_key in seen_keys:
                    skipped += 1
                    skip_reasons["duplicate_message"] += 1
                    manifest_rows.append(
                        _manifest_row(
                            source_id,
                            None,
                            entry_name,
                            "skipped",
                            "duplicate_message",
                        )
                    )
                    continue
                seen_keys.add(info.dedupe_key)
                try:
                    eml_bytes = build_eml(info)
                except NoBodyError:
                    dropped += 1
                    drop_reasons["no_body"] += 1
                    manifest_rows.append(
                        _manifest_row(
                            source_id, None, entry_name, "dropped", "no_body"
                        )
                    )
                    continue
                except Exception:
                    dropped += 1
                    drop_reasons["conversion_failed"] += 1
                    manifest_rows.append(
                        _manifest_row(
                            source_id,
                            None,
                            entry_name,
                            "dropped",
                            "conversion_failed",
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
                    _manifest_row(
                        source_id, file_name, entry_name, "imported", None
                    )
                )

        if qualifying_count == 0:
            raise MboxDomainError("no_sent_candidates")
        manifest_lines = [
            json.dumps(row, ensure_ascii=False, sort_keys=True)
            for row in manifest_rows
        ]
        (output_dir / "import_manifest.jsonl").write_text(
            "\n".join(manifest_lines) + ("\n" if manifest_lines else ""),
            encoding="utf-8",
            newline="\n",
        )
    finally:
        if temp_root is not None:
            shutil.rmtree(temp_root, ignore_errors=True)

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
            payload = inspect_gmail(workspace, list(options["paths"]))
        elif command == "import":
            if not options["source_id"]:
                raise MboxDomainError("invalid_source_id")
            payload = import_gmail(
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
        safe_print(
            '{"code": "adapter_failed", "status": "error"}',
        )
        return 1
    safe_print(json.dumps(payload, ensure_ascii=False, sort_keys=True))
    return 0


if __name__ == "__main__":
    raise SystemExit(run_safely(main))
