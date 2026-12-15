"""Stage 2 pilot: parse -> redact -> audit over a seeded random sample (~50).

Runs the deterministic pipeline over a random subset of imported ``.eml``
files (default 50), writes the Private Zone and Safe Zone artifacts, and prints
a single safe JSON pilot report: counts per language, date range, drop reasons,
injection-flagged count, audit result (must be 0 hits), and up to 10 random
redacted samples. Raw mail is never printed or written to the Safe Zone.

Usage:
    python scripts/run_pilot.py --workspace <dir> [--limit 50] [--seed N] [--samples 10]
"""

from __future__ import annotations

import json
import random
import sys
from pathlib import Path
from typing import Any

SCRIPTS_DIR = Path(__file__).resolve().parent
if str(SCRIPTS_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPTS_DIR))

from safe_print import run_safely, safe_print  # noqa: E402
import parse as parse_lib  # noqa: E402
import redact as redact_lib  # noqa: E402
import redact_audit as audit_lib  # noqa: E402

PILOT_REPORT_REL = "data/safe/stats/pilot_report.json"
DEFAULT_LIMIT = 50
DEFAULT_SAMPLES = 10
TEXT_FIELDS = redact_lib.TEXT_FIELDS


def select_eml_files(
    workspace: Path, limit: int | None = None, seed: int | None = None
) -> tuple[list[Path], int]:
    return parse_lib.select_eml_files(workspace, limit=limit, seed=seed)


def _sample_payload(record: dict[str, Any]) -> dict[str, Any]:
    return {
        "id": str(record.get("id") or ""),
        "language": str(record.get("language") or ""),
        "subject": str(record.get("subject") or ""),
        "greeting": str(record.get("greeting") or ""),
        "body": str(record.get("body") or ""),
        "signoff": str(record.get("signoff") or ""),
        "incomingText": str(record.get("incoming_text") or ""),
    }


def _error(code: str, **extra: Any) -> dict[str, Any]:
    payload: dict[str, Any] = {"status": "error", "code": code}
    payload.update(extra)
    return payload


def run_pilot(
    workspace: Path,
    *,
    limit: int | None = DEFAULT_LIMIT,
    seed: int | None = None,
    samples: int = DEFAULT_SAMPLES,
    write_report: bool = True,
) -> dict[str, Any]:
    if not workspace.is_dir():
        return _error("workspace_missing")
    try:
        parsed = parse_lib.parse_workspace(workspace, limit=limit, seed=seed)
    except parse_lib._DomainError as error:
        return _error(error.code)
    redacted = redact_lib.redact_workspace(workspace)
    if redacted.get("status") != "ok":
        return _error(str(redacted.get("code") or "redaction_failed"))
    audit = audit_lib.audit_workspace(workspace)
    if audit.get("status") == "error":
        return _error(str(audit.get("code") or "audit_failed"))
    if audit["hits"] != 0:
        return _error(
            "audit_hits",
            audit={
                "hits": audit["hits"],
                "categories": audit["categories"],
                "scannedFiles": audit["scannedFiles"],
            },
        )
    parse_stats = parsed["stats"]
    redact_stats = redacted["stats"]
    safe_records = redacted["records"]
    seed_used = parse_stats["seed"]
    sample_rng = random.Random(int(seed_used) ^ 0x5A5A5A5A)
    sample_count = min(max(0, samples), len(safe_records))
    sample_records = (
        sample_rng.sample(safe_records, sample_count) if sample_count else []
    )
    report = {
        "status": "ok",
        "schema": 1,
        "limit": limit,
        "seed": seed_used,
        "selected": parse_stats["selected"],
        "kept": parse_stats["kept"],
        "languageCounts": parse_stats["languageCounts"],
        "dateRange": parse_stats["dateRange"],
        "dropReasons": parse_stats["dropReasons"],
        "injectionFlagged": parse_stats["injectionFlagged"],
        "audit": {
            "hits": audit["hits"],
            "categories": audit["categories"],
            "scannedFiles": audit["scannedFiles"],
        },
        "redaction": {
            "placeholders": redact_stats["placeholders"],
            "candidates": redact_stats["candidates"],
        },
        "samples": [_sample_payload(record) for record in sample_records],
        "paths": {
            "parsedRaw": parse_lib.PARSED_RAW_REL,
            "emailsRedacted": redact_lib.REDACTED_REL,
            "report": PILOT_REPORT_REL,
            "sideBySide": audit_lib.SIDE_BY_SIDE_REL,
            "candidates": redact_lib.CANDIDATES_REL,
            "names": redact_lib.NAMES_REL,
            "placeholderMap": redact_lib.PLACEHOLDER_MAP_REL,
        },
    }
    if write_report:
        report_path = workspace / PILOT_REPORT_REL
        report_path.parent.mkdir(parents=True, exist_ok=True)
        report_path.write_text(
            json.dumps(report, ensure_ascii=False, indent=2, sort_keys=True) + "\n",
            encoding="utf-8",
        )
    return report


def parse_args(argv: list[str] | None) -> dict[str, Any]:
    args = list(sys.argv[1:] if argv is None else argv)
    options: dict[str, Any] = {
        "workspace": None,
        "limit": DEFAULT_LIMIT,
        "seed": None,
        "samples": DEFAULT_SAMPLES,
    }
    index = 0
    while index < len(args):
        token = args[index]
        if token in ("--workspace", "--limit", "--seed", "--samples") and index + 1 < len(args):
            value = args[index + 1]
            if token == "--workspace":
                options["workspace"] = value
            else:
                options[token[2:]] = int(value)
            index += 2
            continue
        if token.startswith("--workspace="):
            options["workspace"] = token.split("=", 1)[1]
            index += 1
            continue
        if token.startswith("--limit="):
            options["limit"] = int(token.split("=", 1)[1])
            index += 1
            continue
        if token.startswith("--seed="):
            options["seed"] = int(token.split("=", 1)[1])
            index += 1
            continue
        if token.startswith("--samples="):
            options["samples"] = int(token.split("=", 1)[1])
            index += 1
            continue
        raise ValueError("unknown argument")
    if not options["workspace"]:
        raise ValueError("workspace required")
    return options


def main(argv: list[str] | None) -> int:
    options = parse_args(argv)
    report = run_pilot(
        Path(options["workspace"]),
        limit=options["limit"],
        seed=options["seed"],
        samples=options["samples"],
    )
    safe_print(json.dumps(report, ensure_ascii=False, sort_keys=True))
    return 0 if report.get("status") == "ok" else 1


if __name__ == "__main__":
    raise SystemExit(run_safely(main))
