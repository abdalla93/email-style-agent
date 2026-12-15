"""Redaction audit: scan the Safe Zone for residual private values.

Scans ``data/safe/`` for residual emails, phone/ID patterns (including IBAN and
Luhn card numbers), currency amounts, absolute dates (English and Arabic), and
any token listed in ``data/private/maps/names.txt``. It must report zero hits
before a Checkpoint passes. Also writes the user-only side-by-side raw vs
redacted review file to ``data/private/review/side_by_side.html``.

Only counts, file paths, and aggregate numbers are printed; matched text is
never output.

Usage:
    python scripts/redact_audit.py --workspace <dir>
"""

from __future__ import annotations

import html
import json
import re
import sys
from pathlib import Path
from typing import Any

SCRIPTS_DIR = Path(__file__).resolve().parent
if str(SCRIPTS_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPTS_DIR))

from safe_print import run_safely, safe_print  # noqa: E402
import redact as redact_lib  # noqa: E402

PARSED_RAW_REL = "data/private/parsed_raw.jsonl"
REDACTED_REL = "data/safe/emails_redacted.jsonl"
HOLDOUT_REDACTED_REL = "data/safe/holdout_redacted.jsonl"
NAMES_REL = "data/private/maps/names.txt"
SIDE_BY_SIDE_REL = "data/private/review/side_by_side.html"
AUDIT_RESULT_REL = "data/private/review/audit_result.json"
TEXT_FIELDS = redact_lib.TEXT_FIELDS
CATEGORIES = [
    "emails",
    "phones",
    "ids",
    "ibans",
    "cards",
    "amounts",
    "dates",
    "names",
]
SCAN_SUFFIXES = {".jsonl", ".json", ".txt", ".md", ".csv", ".tsv"}


def strip_placeholders(text: str) -> str:
    return redact_lib.PLACEHOLDER_TOKEN_RE.sub(" ", text or "")


def _read_names(workspace: Path) -> list[str]:
    names_path = workspace / NAMES_REL
    if not names_path.is_file():
        return []
    names: list[str] = []
    for line in names_path.read_text(encoding="utf-8").splitlines():
        stripped = line.strip()
        if not stripped or stripped.startswith("#"):
            continue
        if stripped not in names:
            names.append(stripped)
    return names


def _overlaps(span: tuple[int, int], existing: list[tuple[int, int]]) -> bool:
    start, end = span
    for other_start, other_end in existing:
        if start < other_end and other_start < end:
            return True
    return False


def _count_name_hits(text: str, names: list[str]) -> int:
    if not text or not names:
        return 0
    total = 0
    # Longest names first so compound names cannot be double counted via a token.
    for name in sorted(names, key=len, reverse=True):
        if len(name.strip()) < 2:
            continue
        pattern = redact_lib._phrase_regex(name)
        total += len(pattern.findall(text))
    return total


def scan_text(text: str, names: list[str]) -> dict[str, int]:
    """Count residual private-value hits in one text block."""
    counts = {category: 0 for category in CATEGORIES}
    if not text:
        return counts
    stripped = strip_placeholders(text)
    detect = redact_lib.normalize_for_detection(stripped)

    counts["emails"] = len(redact_lib._find_email_spans(detect))
    iban_spans = redact_lib._find_iban_spans(detect)
    phone_spans = redact_lib._find_phone_spans(detect)
    card_spans = [
        span
        for span in redact_lib._find_card_spans(detect)
        if not _overlaps(span, iban_spans + phone_spans)
    ]
    counts["ibans"] = len(iban_spans)
    counts["cards"] = len(card_spans)
    counts["phones"] = len(phone_spans)
    reserved = iban_spans + card_spans + phone_spans
    id_spans = [
        span for span in redact_lib._find_id_spans(detect) if not _overlaps(span, reserved)
    ]
    counts["ids"] = len(id_spans)
    counts["amounts"] = len(redact_lib._find_money_spans(detect))
    counts["dates"] = len(redact_lib._find_date_spans(detect))
    counts["names"] = _count_name_hits(stripped, names)
    return counts


def _load_jsonl(path: Path) -> list[dict[str, Any]]:
    if not path.is_file():
        return []
    rows: list[dict[str, Any]] = []
    for line in path.read_text(encoding="utf-8").splitlines():
        if not line.strip():
            continue
        try:
            value = json.loads(line)
        except ValueError:
            continue
        if isinstance(value, dict):
            rows.append(value)
    return rows


def _record_text(record: dict[str, Any]) -> str:
    return "\n".join(
        str(record.get(field) or "")
        for field in TEXT_FIELDS
        if isinstance(record.get(field), str)
    )


def _should_scan(relative: Path) -> bool:
    if relative.suffix.lower() not in SCAN_SUFFIXES:
        return False
    posix = relative.as_posix()
    # Source metadata and aggregate stats reports carry timestamps/date ranges
    # by design; every other Safe Zone text file (including both redacted
    # email datasets) is scanned.
    if posix == "sources.json" or relative.parts[0] == "stats":
        return False
    return True


def scan_safe_zone(workspace: Path, names: list[str]) -> tuple[dict[str, int], int]:
    safe_dir = workspace / "data" / "safe"
    totals = {category: 0 for category in CATEGORIES}
    scanned_files = 0
    if not safe_dir.is_dir():
        return totals, scanned_files
    for path in sorted(safe_dir.rglob("*")):
        if not path.is_file():
            continue
        relative = path.relative_to(safe_dir)
        if not _should_scan(relative):
            continue
        scanned_files += 1
        try:
            raw_text = path.read_text(encoding="utf-8")
        except (OSError, UnicodeDecodeError):
            continue
        if path.suffix.lower() == ".jsonl":
            for line in raw_text.splitlines():
                if not line.strip():
                    continue
                try:
                    value = json.loads(line)
                except ValueError:
                    value = None
                if isinstance(value, dict) and any(
                    field in value for field in TEXT_FIELDS
                ):
                    scan_target = _record_text(value)
                else:
                    scan_target = line
                counts = scan_text(scan_target, names)
                for category in CATEGORIES:
                    totals[category] += counts[category]
        else:
            counts = scan_text(raw_text, names)
            for category in CATEGORIES:
                totals[category] += counts[category]
    return totals, scanned_files


def _field_block(label: str, value: Any, direction: str = "auto") -> str:
    text = "" if value is None else str(value)
    return (
        f'<div class="field"><div class="field-label">{html.escape(label)}</div>'
        f'<pre dir="{direction}">{html.escape(text)}</pre></div>'
    )


def write_side_by_side(workspace: Path) -> Path:
    raw_rows = _load_jsonl(workspace / PARSED_RAW_REL)
    safe_rows: list[dict[str, Any]] = []
    seen_ids: set[str] = set()
    for relative in (REDACTED_REL, HOLDOUT_REDACTED_REL):
        for row in _load_jsonl(workspace / relative):
            record_id = str(row.get("id") or "")
            if record_id in seen_ids:
                continue
            seen_ids.add(record_id)
            safe_rows.append(row)
    raw_by_id = {str(row.get("id") or ""): row for row in raw_rows}
    sections: list[str] = []
    for safe in safe_rows:
        record_id = str(safe.get("id") or "")
        raw = raw_by_id.get(record_id, {})
        raw_fields = "".join(
            _field_block(field, raw.get(field, "")) for field in TEXT_FIELDS
        )
        safe_fields = "".join(
            _field_block(field, safe.get(field, "")) for field in TEXT_FIELDS
        )
        language = html.escape(str(safe.get("language") or ""))
        sections.append(
            f'<section class="email" data-id="{html.escape(record_id)}">'
            f'<h2>{html.escape(record_id)} <span class="badge">{language}</span></h2>'
            f'<div class="columns"><div class="column raw"><h3>Raw (Private Zone)</h3>{raw_fields}</div>'
            f'<div class="column redacted"><h3>Redacted (Safe Zone)</h3>{safe_fields}</div></div>'
            f"</section>"
        )
    body = "\n".join(sections) if sections else "<p>No redacted emails yet.</p>"
    document = (
        "<!DOCTYPE html>\n"
        '<html lang="en"><head><meta charset="utf-8">'
        "<title>Redaction side-by-side (Private Zone)</title>"
        "<style>"
        "body{font-family:Segoe UI,Arial,sans-serif;margin:24px;color:#1d2330;background:#f6f7f9}"
        "h1{font-size:22px}.notice{padding:12px 16px;border:1px solid #d9a441;background:#fff8e8;border-radius:8px}"
        ".email{background:#fff;border:1px solid #d7dbe2;border-radius:10px;padding:16px;margin:18px 0}"
        ".columns{display:grid;grid-template-columns:1fr 1fr;gap:16px}"
        ".column{min-width:0}.column h3{font-size:13px;text-transform:uppercase;letter-spacing:.04em;color:#5b6474;margin:0 0 8px}"
        ".field{margin-bottom:10px}.field-label{font-size:12px;color:#6a7385;margin-bottom:2px}"
        "pre{margin:0;white-space:pre-wrap;word-break:break-word;background:#f3f5f8;border-radius:6px;padding:8px;font-family:inherit}"
        ".raw pre{background:#fdf1f1}.redacted pre{background:#eef8f0}.badge{font-size:12px;background:#e8edf5;border-radius:999px;padding:2px 8px}"
        "@media(max-width:800px){.columns{grid-template-columns:1fr}}"
        "</style></head><body>"
        "<h1>Redaction side-by-side</h1>"
        '<p class="notice">Private Zone file — for your eyes only. Raw mail stays local and is never sent to the model.</p>'
        f"{body}</body></html>\n"
    )
    target = workspace / SIDE_BY_SIDE_REL
    target.parent.mkdir(parents=True, exist_ok=True)
    target.write_text(document, encoding="utf-8")
    return target


def audit_workspace(workspace: Path) -> dict[str, Any]:
    if not workspace.is_dir():
        return {"status": "error", "code": "workspace_missing"}
    names = _read_names(workspace)
    totals, scanned_files = scan_safe_zone(workspace, names)
    write_side_by_side(workspace)
    hits = sum(totals.values())
    result = {
        "status": "ok" if hits == 0 else "hits_found",
        "hits": hits,
        "categories": totals,
        "scannedFiles": scanned_files,
        "sideBySidePath": SIDE_BY_SIDE_REL,
    }
    try:
        state_path = workspace / AUDIT_RESULT_REL
        state_path.parent.mkdir(parents=True, exist_ok=True)
        state_path.write_text(
            json.dumps({"schema": 1, **result}, ensure_ascii=False, indent=2, sort_keys=True)
            + "\n",
            encoding="utf-8",
        )
    except OSError:
        pass
    return result


def parse_args(argv: list[str] | None) -> dict[str, Any]:
    args = list(sys.argv[1:] if argv is None else argv)
    options: dict[str, Any] = {"workspace": None}
    index = 0
    while index < len(args):
        token = args[index]
        if token == "--workspace" and index + 1 < len(args):
            options["workspace"] = args[index + 1]
            index += 2
            continue
        if token.startswith("--workspace="):
            options["workspace"] = token.split("=", 1)[1]
            index += 1
            continue
        raise ValueError("unknown argument")
    if not options["workspace"]:
        raise ValueError("workspace required")
    return options


def main(argv: list[str] | None) -> int:
    options = parse_args(argv)
    outcome = audit_workspace(Path(options["workspace"]))
    if outcome.get("status") == "error":
        safe_print(json.dumps(outcome, sort_keys=True))
        return 1
    safe_print(json.dumps(outcome, ensure_ascii=False, sort_keys=True))
    return 0 if outcome["hits"] == 0 else 1


if __name__ == "__main__":
    raise SystemExit(run_safely(main))
