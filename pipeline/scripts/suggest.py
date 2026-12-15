"""Stage 4 Answer Bank suggestion query (ticket 13).

Usage:
    python scripts/suggest.py --workspace <dir> --lang en|ar|mixed \
        --query "<context>" --recipient <recipient_alias> [--k 5] [--now ISO]

Reads only the Safe Zone ``profile/answer_bank.jsonl`` (never Private Zone
facts or maps). Enforces the suggestion rules:

- Same Recipient Alias required for MASKED entries; cross-alias MASKED
  entries are rejected completely.
- Cross-recipient suggestions are limited to LOW pattern-level entries and
  are labeled "from other recipients"; other recipients' aliases and
  recipient-specific values are never revealed.
- Entries older than 12 months are flagged "may be outdated".
- Values are ordered most recent first; a change over time is mentioned.
- Returns up to k=5 relevant same-language entries with provenance.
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

MAX_K = 5
OUTDATED_NOTE = "may be outdated"


def _error(code: str) -> dict[str, Any]:
    return {"status": "error", "code": code}


def _sorted_dates(values: list[str]) -> tuple[str, str]:
    first = ""
    last = ""
    for value in values:
        if not value:
            continue
        first = common.iso_min(first, value)
        last = common.iso_max(last, value)
    return first, last


def _entry_occurrences(entry: dict[str, Any]) -> list[dict[str, Any]]:
    raw = entry.get("occurrences")
    result: list[dict[str, Any]] = []
    if isinstance(raw, list) and raw:
        for item in raw:
            if isinstance(item, dict):
                result.append(item)
        return result
    # Fallback for hand-written fixtures without occurrences: synthesize rows
    # from values_seen (Safe Zone only).
    entry_id = str(entry.get("id") or "")
    for value in entry.get("values_seen") or []:
        if not isinstance(value, dict):
            continue
        text = str(value.get("value") or "")
        aliases = value.get("recipient_aliases") or entry.get("recipient_aliases") or []
        categories = value.get("recipient_categories") or entry.get("recipient_categories") or []
        sources = value.get("source_ids") or entry.get("source_ids") or []
        count = max(1, int(value.get("count") or 1))
        date = str(value.get("last_used") or entry.get("last_used") or "")
        for index in range(count):
            for alias in aliases:
                result.append(
                    {
                        "email_id": f"{entry_id}:{text}:{alias}:{index}",
                        "date": date,
                        "recipient_alias": str(alias),
                        "recipient_category": str(categories[0]) if categories else "uncategorized",
                        "source_id": str(sources[0]) if sources else "",
                        "value": text,
                    }
                )
    return result


def _value_time_key(value: dict[str, Any]) -> tuple:
    last_dt = parse_timestamp(value.get("last_used"))
    first_dt = parse_timestamp(value.get("first_used"))
    return (
        -(last_dt.timestamp() if last_dt else float("-inf")),
        -(first_dt.timestamp() if first_dt else float("-inf")),
        -int(value.get("count") or 0),
        str(value.get("value") or ""),
    )


def _aggregate_values(
    entry: dict[str, Any],
    *,
    recipient: str,
    scoped_occurrences: list[dict[str, Any]],
    cross_recipient: bool,
    now: str,
) -> list[dict[str, Any]]:
    values_raw = [
        value
        for value in (entry.get("values_seen") or [])
        if isinstance(value, dict) and str(value.get("value") or "")
    ]
    result: list[dict[str, Any]] = []
    for value in values_raw:
        text = str(value.get("value") or "")
        if scoped_occurrences:
            matching = [
                occ
                for occ in scoped_occurrences
                if str(occ.get("value") or "") == text
            ]
            if not matching:
                continue
            seen_emails: set[tuple[str, str]] = set()
            for occ in matching:
                seen_emails.add(
                    (str(occ.get("email_id") or ""), str(occ.get("value") or ""))
                )
            count = len(seen_emails)
            dates = [str(occ.get("date") or "") for occ in matching]
            first_used, last_used = _sorted_dates(dates)
            categories = sorted(
                {
                    str(occ.get("recipient_category") or "")
                    for occ in matching
                    if str(occ.get("recipient_category") or "")
                }
            )
            sources = sorted(
                {
                    str(occ.get("source_id") or "")
                    for occ in matching
                    if str(occ.get("source_id") or "")
                }
            )
        else:
            value_aliases = [str(a) for a in (value.get("recipient_aliases") or [])]
            if not cross_recipient and recipient not in value_aliases:
                continue
            count = int(value.get("count") or 0)
            first_used = str(value.get("first_used") or "")
            last_used = str(value.get("last_used") or "")
            categories = sorted(
                str(c) for c in (value.get("recipient_categories") or []) if str(c)
            )
            sources = sorted(str(s) for s in (value.get("source_ids") or []) if str(s))
        if count <= 0:
            continue
        outdated = common.is_outdated(last_used, now)
        result.append(
            {
                "value": text,
                "count": count,
                "first_used": first_used,
                "last_used": last_used,
                "recipient_aliases": [] if cross_recipient else [recipient],
                "recipient_categories": categories,
                "source_ids": sources,
                "used_with_recipient": not cross_recipient,
                "from_other_recipients": cross_recipient,
                "outdated": outdated,
                "outdated_note": OUTDATED_NOTE if outdated else None,
            }
        )
    result.sort(key=_value_time_key)
    for index, value in enumerate(result):
        value["most_recent"] = index == 0
    return result


def _change_metadata(values: list[dict[str, Any]]) -> tuple[bool, dict[str, str] | None, str | None]:
    if len(values) >= 2 and values[0]["value"] != values[1]["value"]:
        newest = values[0]
        previous = values[1]
        newest_last = parse_timestamp(newest.get("last_used"))
        previous_last = parse_timestamp(previous.get("last_used"))
        if newest_last is not None and previous_last is not None and newest_last > previous_last:
            newest_first = parse_timestamp(newest.get("first_used"))
            change_date = (
                str(newest.get("first_used") or "")
                if newest_first is not None and newest_first > previous_last
                else str(newest.get("last_used") or "")
            )
            change = {
                "from": str(previous["value"]),
                "to": str(newest["value"]),
                "date": change_date,
            }
            change_note = (
                f"Value changed from '{previous['value']}' to '{newest['value']}' "
                f"on {change_date}; the most recent value is shown first."
            )
            return True, change, change_note
    return False, None, None


def _build_suggestion(
    entry: dict[str, Any],
    *,
    recipient: str,
    now: str,
    score: float,
    rank_penalty: float = 0.0,
    rejection_count: int = 0,
) -> dict[str, Any] | None:
    sensitivity = str(entry.get("sensitivity") or "")
    if sensitivity not in common.EDITABLE_SENSITIVITIES:
        return None
    all_occurrences = _entry_occurrences(entry)
    own_occurrences = [
        occ
        for occ in all_occurrences
        if str(occ.get("recipient_alias") or "") == recipient
    ]
    entry_aliases = {
        str(alias) for alias in (entry.get("recipient_aliases") or []) if isinstance(alias, str)
    }
    value_aliases = {
        recipient
        for value in (entry.get("values_seen") or [])
        if isinstance(value, dict)
        and recipient in [str(a) for a in (value.get("recipient_aliases") or [])]
    }
    used_by_recipient = bool(own_occurrences) or recipient in entry_aliases or bool(value_aliases)

    if sensitivity == common.SENSITIVITY_MASKED and not used_by_recipient:
        # Same-recipient required for MASKED; reject cross-alias queries.
        return None

    if used_by_recipient:
        source = "same_recipient"
        cross = False
        scoped_occurrences = own_occurrences
    else:
        if not all_occurrences:
            return None
        source = "other_recipients"
        cross = True
        scoped_occurrences = all_occurrences

    values = _aggregate_values(
        entry,
        recipient=recipient,
        scoped_occurrences=scoped_occurrences,
        cross_recipient=cross,
        now=now,
    )
    if not values:
        return None

    if scoped_occurrences:
        unique_emails = {
            str(occ.get("email_id") or f"{occ.get('date')}:{occ.get('value')}")
            for occ in scoped_occurrences
        }
        times_used = len(unique_emails)
        first_used, last_used = _sorted_dates(
            [str(occ.get("date") or "") for occ in scoped_occurrences]
        )
        categories = sorted(
            {
                str(occ.get("recipient_category") or "")
                for occ in scoped_occurrences
                if str(occ.get("recipient_category") or "")
            }
        )
        sources = sorted(
            {
                str(occ.get("source_id") or "")
                for occ in scoped_occurrences
                if str(occ.get("source_id") or "")
            }
        )
    else:
        times_used = sum(int(value["count"]) for value in values)
        first_used, last_used = _sorted_dates(
            [str(value.get("first_used") or "") for value in values]
            + [str(value.get("last_used") or "") for value in values]
        )
        categories = sorted(
            {category for value in values for category in value["recipient_categories"]}
        )
        sources = sorted({source_id for value in values for source_id in value["source_ids"]})

    outdated = common.is_outdated(last_used, now)
    changed, change, change_note = _change_metadata(values)

    return {
        "entry_id": str(entry.get("id") or ""),
        "topic": str(entry.get("topic") or ""),
        "lang": str(entry.get("lang") or ""),
        "sensitivity": sensitivity,
        "answer_pattern": str(entry.get("answer_pattern") or ""),
        "source": source,
        "label": "from other recipients" if cross else "same recipient",
        "from_other_recipients": cross,
        "pattern_level": True,
        "times_used": times_used,
        "first_used": first_used,
        "last_used": last_used,
        "recipient_categories": categories,
        "recipient_aliases": [] if cross else [recipient],
        "source_ids": sources,
        "outdated": outdated,
        "outdated_note": OUTDATED_NOTE if outdated else None,
        "changed": changed,
        "change": change,
        "change_note": change_note,
        "values": values,
        "score": score,
        "rank_penalty": rank_penalty,
        "rank_lowered": rank_penalty > 0,
        "rejection_count": rejection_count,
    }


def suggest_workspace(
    workspace: Path,
    *,
    lang: str,
    query: str,
    recipient: str,
    k: int,
    now: str,
    request: str = "",
) -> dict[str, Any]:
    if not workspace.is_dir():
        return _error("workspace_missing")
    language = str(lang or "").strip().lower()
    if language not in common.LANGUAGE_ORDER:
        return _error("invalid_language")
    query_text = str(query or "").strip()
    if not query_text:
        return _error("invalid_query")
    recipient_alias = str(recipient or "").strip()
    if not recipient_alias:
        return _error("invalid_recipient")
    if k < 1:
        return _error("invalid_k")
    k = min(int(k), MAX_K)
    entries = common.load_answer_bank(workspace)
    if entries is None:
        return _error("answer_bank_missing")

    request_text = str(request or "").strip()
    request_kinds = (
        common.request_fact_kinds(request_text) if request_text else {}
    )
    state = common.read_json(workspace / common.STATE_REL, {})
    topic_rejections: dict[str, Any] = {}
    if isinstance(state, dict) and isinstance(state.get("topicRejections"), dict):
        topic_rejections = state["topicRejections"]
    suppressed = 0
    candidates: list[tuple[float, dict[str, Any]]] = []
    for entry in entries:
        if str(entry.get("lang") or "").strip().lower() != language:
            continue
        raw_score = common.relevance_score(entry, query_text)
        if raw_score <= 0:
            continue
        rejection_key = f"{entry.get('lang')}|{entry.get('topic')}"
        rejection_record = topic_rejections.get(rejection_key)
        try:
            penalty = float(entry.get("rankPenalty") or 0.0)
        except (TypeError, ValueError):
            penalty = 0.0
        try:
            rejection_count = int(entry.get("rejectionCount") or 0)
        except (TypeError, ValueError):
            rejection_count = 0
        if isinstance(rejection_record, dict):
            if rejection_count <= 0:
                try:
                    rejection_count = int(rejection_record.get("count") or 0)
                except (TypeError, ValueError):
                    rejection_count = 0
            if penalty <= 0 and rejection_count >= 3:
                try:
                    penalty = float(rejection_record.get("rankPenalty") or 0.0)
                except (TypeError, ValueError):
                    penalty = 0.0
                if penalty <= 0:
                    penalty = min(0.75, 0.25 * (rejection_count - 2))
        if rejection_count >= 3 and penalty <= 0:
            penalty = min(0.75, 0.25 * (rejection_count - 2))
        penalty = max(0.0, round(penalty, 4))
        score = max(0.01, round(raw_score - penalty, 4))
        suggestion = _build_suggestion(
            entry,
            recipient=recipient_alias,
            now=now,
            score=score,
            rank_penalty=penalty,
            rejection_count=rejection_count,
        )
        if suggestion is None:
            continue
        if request_text:
            kept_values = common.filter_suggestion_values_for_request(
                suggestion, request_text, request_kinds
            )
            if not kept_values:
                suppressed += 1
                continue
            if len(kept_values) != len(suggestion["values"]):
                suggestion["values"] = kept_values
                for index, value in enumerate(kept_values):
                    value["most_recent"] = index == 0
                changed, change, change_note = _change_metadata(kept_values)
                suggestion["changed"] = changed
                suggestion["change"] = change
                suggestion["change_note"] = change_note
        candidates.append((score, suggestion))

    def sort_key(item: tuple[float, dict[str, Any]]) -> tuple:
        score, suggestion = item
        last_dt = parse_timestamp(suggestion.get("last_used"))
        return (
            -score,
            -(last_dt.timestamp() if last_dt else float("-inf")),
            str(suggestion.get("entry_id") or ""),
        )

    candidates.sort(key=sort_key)
    suggestions = [item[1] for item in candidates[:k]]
    return {
        "status": "ok",
        "lang": language,
        "query": query_text,
        "recipient": recipient_alias,
        "k": k,
        "count": len(suggestions),
        "candidates": len(candidates),
        "suppressed": suppressed,
        "suggestions": suggestions,
    }


def parse_args(argv: list[str] | None) -> dict[str, Any]:
    args = list(sys.argv[1:] if argv is None else argv)
    options: dict[str, Any] = {
        "workspace": None,
        "lang": None,
        "query": None,
        "recipient": None,
        "request": "",
        "k": "5",
        "now": None,
    }
    value_flags = {
        "--workspace": "workspace",
        "--lang": "lang",
        "--query": "query",
        "--recipient": "recipient",
        "--request": "request",
        "--k": "k",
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
        options["k"] = int(options["k"])
    except (TypeError, ValueError):
        raise ValueError("invalid k") from None
    if not options["now"]:
        options["now"] = common.now_iso()
    return options


def main(argv: list[str] | None) -> int:
    options = parse_args(argv)
    payload = suggest_workspace(
        Path(str(options["workspace"])),
        lang=str(options["lang"] or ""),
        query=str(options["query"] or ""),
        recipient=str(options["recipient"] or ""),
        k=int(options["k"]),
        now=str(options["now"]),
        request=str(options["request"] or ""),
    )
    safe_print(json.dumps(payload, ensure_ascii=False, sort_keys=True))
    return 0 if payload.get("status") == "ok" else 1


if __name__ == "__main__":
    raise SystemExit(run_safely(main))
