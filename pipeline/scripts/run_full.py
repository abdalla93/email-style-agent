"""Stage 2 full run: parse -> redact -> seeded thread holdout -> audit.

Runs the deterministic pipeline over ALL imported ``.eml`` files across every
Source in ``data/private/eml/``, holds out ~10% of THREADS using a recorded
seed, writes the learning dataset to ``data/safe/emails_redacted.jsonl`` and
the holdout dataset to ``data/safe/holdout_redacted.jsonl``, writes raw
holdout records to ``data/private/holdout_raw.jsonl``, audits both Safe Zone
datasets (must be 0 hits), and writes aggregate stats to
``data/safe/stats/full_run_report.json``.

Placeholder numbering is shared across learning and holdout records and stays
stable across re-runs via the private placeholder map. Raw mail is never
printed or written to the Safe Zone.

Usage:
    python scripts/run_full.py --workspace <dir> [--seed N] [--holdout-fraction 0.1]
"""

from __future__ import annotations

import json
import math
import random
import sys
from pathlib import Path
from typing import Any, Iterable

SCRIPTS_DIR = Path(__file__).resolve().parent
if str(SCRIPTS_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPTS_DIR))

from safe_print import run_safely, safe_print  # noqa: E402
import parse as parse_lib  # noqa: E402
import redact as redact_lib  # noqa: E402
import redact_audit as audit_lib  # noqa: E402

FULL_REPORT_REL = "data/safe/stats/full_run_report.json"
HOLDOUT_RAW_REL = "data/private/holdout_raw.jsonl"
HOLDOUT_REDACTED_REL = "data/safe/holdout_redacted.jsonl"
LEARNING_REDACTED_REL = redact_lib.REDACTED_REL
DEFAULT_HOLDOUT_FRACTION = 0.1


def _error(code: str, **extra: Any) -> dict[str, Any]:
    payload: dict[str, Any] = {"status": "error", "code": code}
    payload.update(extra)
    return payload


def choose_holdout_threads(
    thread_ids: Iterable[str],
    seed: int,
    fraction: float = DEFAULT_HOLDOUT_FRACTION,
) -> set[str]:
    """Deterministically choose holdout threads for a seed.

    Threads are sorted before a seeded shuffle so the split depends only on
    the set of thread ids, the seed, and the fraction. At least one thread is
    held out when there are at least two threads, while at least one learning
    thread always remains. A single-thread Workspace holds out nothing so the
    learning dataset is never empty.
    """
    threads = sorted({str(thread) for thread in thread_ids if str(thread)})
    count_total = len(threads)
    if count_total <= 1:
        return set()
    if fraction <= 0:
        return set()
    count = max(1, int(math.floor(count_total * fraction + 0.5)))
    count = min(count, count_total - 1)
    rng = random.Random(seed)
    shuffled = list(threads)
    rng.shuffle(shuffled)
    return set(shuffled[:count])


def _write_json(path: Path, payload: dict[str, Any]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(
        json.dumps(payload, ensure_ascii=False, indent=2, sort_keys=True) + "\n",
        encoding="utf-8",
    )


def _write_jsonl(path: Path, records: list[dict[str, Any]]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("w", encoding="utf-8", newline="\n") as handle:
        for record in records:
            handle.write(json.dumps(record, ensure_ascii=False) + "\n")


def run_full(
    workspace: Path,
    *,
    seed: int | None = None,
    holdout_fraction: float = DEFAULT_HOLDOUT_FRACTION,
    write: bool = True,
) -> dict[str, Any]:
    if not workspace.is_dir():
        return _error("workspace_missing")
    if not (0.0 < holdout_fraction < 1.0):
        raise ValueError("holdout fraction out of range")
    if seed is None:
        seed = random.SystemRandom().randrange(1, 2**31)
    seed = int(seed)

    try:
        parsed = parse_lib.parse_workspace(workspace, limit=None, seed=None)
    except parse_lib._DomainError as error:
        return _error(error.code)
    redacted = redact_lib.redact_workspace(workspace, write=write)
    if redacted.get("status") != "ok":
        return _error(str(redacted.get("code") or "redaction_failed"))

    parse_stats = parsed["stats"]
    redact_stats = redacted["stats"]
    raw_records = parsed["records"]
    safe_records = redacted["records"]

    threads = [str(record.get("thread_id") or "") for record in safe_records]
    holdout_threads = choose_holdout_threads(threads, seed, holdout_fraction)
    learning_records = [
        record
        for record in safe_records
        if str(record.get("thread_id") or "") not in holdout_threads
    ]
    holdout_records = [
        record
        for record in safe_records
        if str(record.get("thread_id") or "") in holdout_threads
    ]
    holdout_raw_records = [
        record
        for record in raw_records
        if str(record.get("thread_id") or "") in holdout_threads
    ]

    if write:
        _write_jsonl(workspace / LEARNING_REDACTED_REL, learning_records)
        _write_jsonl(workspace / HOLDOUT_REDACTED_REL, holdout_records)
        _write_jsonl(workspace / HOLDOUT_RAW_REL, holdout_raw_records)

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

    total_threads = len({thread for thread in threads if thread})
    learning_threads = {thread for thread in threads if thread} - holdout_threads
    report = {
        "status": "ok",
        "schema": 1,
        "seed": seed,
        "holdoutFraction": holdout_fraction,
        "selected": parse_stats["selected"],
        "kept": parse_stats["kept"],
        "totalThreads": total_threads,
        "learningThreads": len(learning_threads),
        "holdoutThreads": len(holdout_threads),
        "learningEmails": len(learning_records),
        "holdoutEmails": len(holdout_records),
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
        "paths": {
            "parsedRaw": parse_lib.PARSED_RAW_REL,
            "holdoutRaw": HOLDOUT_RAW_REL,
            "emailsRedacted": LEARNING_REDACTED_REL,
            "holdoutRedacted": HOLDOUT_REDACTED_REL,
            "report": FULL_REPORT_REL,
            "sideBySide": audit_lib.SIDE_BY_SIDE_REL,
            "candidates": redact_lib.CANDIDATES_REL,
            "names": redact_lib.NAMES_REL,
            "placeholderMap": redact_lib.PLACEHOLDER_MAP_REL,
            "auditResult": audit_lib.AUDIT_RESULT_REL,
        },
    }
    if write:
        _write_json(workspace / FULL_REPORT_REL, report)
    return report


def parse_args(argv: list[str] | None) -> dict[str, Any]:
    args = list(sys.argv[1:] if argv is None else argv)
    options: dict[str, Any] = {
        "workspace": None,
        "seed": None,
        "holdout_fraction": DEFAULT_HOLDOUT_FRACTION,
    }
    index = 0
    while index < len(args):
        token = args[index]
        if token in ("--workspace", "--seed", "--holdout-fraction") and index + 1 < len(args):
            value = args[index + 1]
            if token == "--workspace":
                options["workspace"] = value
            elif token == "--seed":
                options["seed"] = int(value)
            else:
                options["holdout_fraction"] = float(value)
            index += 2
            continue
        if token.startswith("--workspace="):
            options["workspace"] = token.split("=", 1)[1]
            index += 1
            continue
        if token.startswith("--seed="):
            options["seed"] = int(token.split("=", 1)[1])
            index += 1
            continue
        if token.startswith("--holdout-fraction="):
            options["holdout_fraction"] = float(token.split("=", 1)[1])
            index += 1
            continue
        raise ValueError("unknown argument")
    if not options["workspace"]:
        raise ValueError("workspace required")
    return options


def main(argv: list[str] | None) -> int:
    options = parse_args(argv)
    report = run_full(
        Path(options["workspace"]),
        seed=options["seed"],
        holdout_fraction=options["holdout_fraction"],
    )
    safe_print(json.dumps(report, ensure_ascii=False, sort_keys=True))
    return 0 if report.get("status") == "ok" else 1


if __name__ == "__main__":
    raise SystemExit(run_safely(main))
