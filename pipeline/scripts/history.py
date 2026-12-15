"""Stage 4 redacted recipient history summary (ticket 13).

Usage:
    python scripts/history.py --workspace <dir> --alias <recipient_alias> \
        [--limit 5] [--now ISO]

Returns a redacted summary of the last ~5 exchanges with one Recipient Alias
(date, topic, answer pattern), read only from the Safe Zone
``profile/answer_bank.jsonl``. Private Zone facts and mappings are never read.
"""

from __future__ import annotations

import json
import sys
from pathlib import Path
from typing import Any

SCRIPTS_DIR = Path(__file__).resolve().parent
if str(SCRIPTS_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPTS_DIR))

from safe_print import run_safely, safe_print  # noqa: E402
import answer_bank_common as common  # noqa: E402
from hybrid_common import parse_timestamp  # noqa: E402

DEFAULT_LIMIT = 5
MAX_LIMIT = 20


def _error(code: str) -> dict[str, Any]:
    return {"status": "error", "code": code}


def _occurrences(entry: dict[str, Any]) -> list[dict[str, Any]]:
    raw = entry.get("occurrences")
    result: list[dict[str, Any]] = []
    if isinstance(raw, list) and raw:
        for item in raw:
            if isinstance(item, dict):
                result.append(item)
        return result
    entry_id = str(entry.get("id") or "")
    for value in entry.get("values_seen") or []:
        if not isinstance(value, dict):
            continue
        text = str(value.get("value") or "")
        aliases = value.get("recipient_aliases") or entry.get("recipient_aliases") or []
        sources = value.get("source_ids") or entry.get("source_ids") or []
        date = str(value.get("last_used") or entry.get("last_used") or "")
        for alias in aliases:
            result.append(
                {
                    "email_id": f"{entry_id}:{text}:{alias}",
                    "date": date,
                    "recipient_alias": str(alias),
                    "recipient_category": "",
                    "source_id": str(sources[0]) if sources else "",
                    "value": text,
                }
            )
    return result


def history_workspace(
    workspace: Path,
    *,
    alias: str,
    limit: int = DEFAULT_LIMIT,
    now: str = "",
) -> dict[str, Any]:
    if not workspace.is_dir():
        return _error("workspace_missing")
    alias_text = str(alias or "").strip()
    if not alias_text:
        return _error("alias_required")
    if limit < 1 or limit > MAX_LIMIT:
        return _error("invalid_limit")
    entries = common.load_answer_bank(workspace)
    if entries is None:
        return _error("answer_bank_missing")

    rows: list[dict[str, Any]] = []
    for entry in entries:
        topic = str(entry.get("topic") or "")
        pattern = str(entry.get("answer_pattern") or "")
        sensitivity = str(entry.get("sensitivity") or "")
        for occ in _occurrences(entry):
            if str(occ.get("recipient_alias") or "") != alias_text:
                continue
            rows.append(
                {
                    "date": str(occ.get("date") or ""),
                    "topic": topic,
                    "answer_pattern": pattern,
                    "email_id": str(occ.get("email_id") or ""),
                    "source_id": str(occ.get("source_id") or ""),
                    "sensitivity": sensitivity,
                }
            )

    def row_sort_key(row: dict[str, Any]) -> tuple:
        parsed = parse_timestamp(row["date"])
        return (
            -(parsed.timestamp() if parsed else float("-inf")),
            str(row["email_id"]),
            str(row["topic"]),
            str(row["answer_pattern"]),
        )

    rows.sort(key=row_sort_key)
    exchanges: list[dict[str, Any]] = []
    seen_emails: set[str] = set()
    for row in rows:
        email_id = row["email_id"]
        if email_id:
            if email_id in seen_emails:
                continue
            seen_emails.add(email_id)
        exchanges.append(row)
        if len(exchanges) >= limit:
            break

    if exchanges:
        parts = []
        for exchange in exchanges:
            date_part = exchange["date"][:10] if exchange["date"] else "unknown date"
            parts.append(f"{date_part} {exchange['topic']} ({exchange['answer_pattern']})")
        summary = "Previous with this recipient: " + "; ".join(parts)
    else:
        summary = "No previous exchanges with this recipient."
    payload: dict[str, Any] = {
        "status": "ok",
        "alias": alias_text,
        "limit": limit,
        "count": len(exchanges),
        "summary": summary,
        "exchanges": exchanges,
    }
    if now:
        payload["now"] = now
    return payload


def parse_args(argv: list[str] | None) -> dict[str, Any]:
    args = list(sys.argv[1:] if argv is None else argv)
    options: dict[str, Any] = {
        "workspace": None,
        "alias": None,
        "limit": str(DEFAULT_LIMIT),
        "now": None,
    }
    value_flags = {
        "--workspace": "workspace",
        "--alias": "alias",
        "--recipient": "alias",
        "--limit": "limit",
        "--now": "now",
    }
    index = 0
    while index < len(args):
        token = args[index]
        if token in value_flags and index + 1 < len(args):
            options[value_flags[token]] = args[index + 1]
            index += 2
            continue
        matched = False
        for flag, key in value_flags.items():
            if token.startswith(flag + "="):
                options[key] = token.split("=", 1)[1]
                index += 1
                matched = True
                break
        if matched:
            continue
        raise ValueError("unknown argument")
    if not options["workspace"]:
        raise ValueError("workspace required")
    try:
        options["limit"] = int(options["limit"])
    except (TypeError, ValueError):
        raise ValueError("invalid limit") from None
    return options


def main(argv: list[str] | None) -> int:
    options = parse_args(argv)
    payload = history_workspace(
        Path(str(options["workspace"])),
        alias=str(options["alias"] or ""),
        limit=int(options["limit"]),
        now=str(options["now"] or ""),
    )
    safe_print(json.dumps(payload, ensure_ascii=False, sort_keys=True))
    return 0 if payload.get("status") == "ok" else 1


if __name__ == "__main__":
    raise SystemExit(run_safely(main))
