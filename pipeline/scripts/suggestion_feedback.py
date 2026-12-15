"""Stage 8 suggestion feedback loop (ticket 20).

Consumes the ticket 15 ``SuggestionLearningEvent`` seam plus optional raw custom
answers, topic rejections, and value-change requests, and updates the Answer
Bank deterministically:

- Accepting a Suggestion raises that value's count and recency in
  ``profile/answer_bank.jsonl`` (plus state/counts).
- A custom answer is redacted and classified locally through the shared
  ``suggestion_answers.py`` logic: NEVER STORE material is rejected and never
  persisted, LOW stays in the Safe Zone, and MASKED real values go only to the
  Private Zone facts file (``data/private/facts.json``).
- Rejecting a topic 3+ times lowers that topic's suggestion rank
  (``rankPenalty`` on the entries + state rejection counters consumed by
  ``suggest.py``).
- A newer value replacing an older one records the change date in the entry
  and is returned newest-first by ``suggest.py``.

Every call snapshots ``profile/`` to ``profile/history/<timestamp>/`` BEFORE
changing anything, appends one line to ``profile/CHANGELOG.md``, logs a safe
copy to ``feedback/suggestion_feedback.jsonl``, and returns a one-line
learning summary. Only safe JSON (counts, ids, paths, redacted values,
placeholders) is printed via ``safe_print.run_safely``.

Usage:
    python scripts/suggestion_feedback.py --workspace <dir> \
        --input-file <private json> [--now ISO]
"""

from __future__ import annotations

import json
import re
import sys
from pathlib import Path
from typing import Any

SCRIPTS_DIR = Path(__file__).resolve().parent
if str(SCRIPTS_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPTS_DIR))

from safe_print import run_safely, safe_print  # noqa: E402
import answer_bank as answer_bank_lib  # noqa: E402
import answer_bank_common as common  # noqa: E402
import learning as learning_lib  # noqa: E402
import suggestion_answers as suggestion_answers_lib  # noqa: E402
from hybrid_common import parse_timestamp  # noqa: E402

FEEDBACK_LOG_REL = "feedback/suggestion_feedback.jsonl"
CHANGELOG_REL = learning_lib.CHANGELOG_REL
LOW = common.SENSITIVITY_LOW
MASKED = common.SENSITIVITY_MASKED
FEEDBACK_SOURCE_ID = "app_feedback"
MAX_VALUE_CHARS = 2000
MAX_TEXT_CHARS = 1000
_TOPIC_CLEAN_RE = re.compile(r"[^a-z0-9_]+")


def _error(code: str, **extra: Any) -> dict[str, Any]:
    return {"status": "error", "code": code, **extra}


def _text(value: Any) -> str:
    return value.strip() if isinstance(value, str) else ""


def _clean_topic(raw: Any) -> str:
    topic = " ".join(str(raw or "").split()).strip().lower()
    topic = _TOPIC_CLEAN_RE.sub("_", topic).strip("_")
    return topic[:60]


def _clean_language(raw: Any) -> str | None:
    language = str(raw or "").strip().lower()
    if language in common.LANGUAGE_ORDER:
        return language
    return None


def _value_key(value: Any) -> str:
    return common.normalize_arabic_search(str(value or ""))


def _clone(value: Any) -> Any:
    return json.loads(json.dumps(value)) if value is not None else None


def _compact_timestamp(now: str) -> str:
    value = "".join(ch for ch in now if ch.isalnum())
    return value or "feedback"


def _find_entry(entries: list[dict[str, Any]], entry_id: str) -> dict[str, Any] | None:
    if not entry_id:
        return None
    for entry in entries:
        if str(entry.get("id") or "") == entry_id:
            return entry
    return None


def _find_entry_by_topic(
    entries: list[dict[str, Any]],
    *,
    lang: str,
    topic: str,
    sensitivity: str = "",
    recipient: str = "",
) -> dict[str, Any] | None:
    matches = [
        entry
        for entry in entries
        if str(entry.get("lang") or "") == lang
        and str(entry.get("topic") or "") == topic
    ]
    if not matches:
        return None
    if sensitivity:
        same_sens = [
            entry for entry in matches if str(entry.get("sensitivity") or "") == sensitivity
        ]
        if same_sens:
            matches = same_sens
    if recipient:
        same_recipient = [
            entry
            for entry in matches
            if recipient in [str(a) for a in (entry.get("recipient_aliases") or [])]
        ]
        if same_recipient:
            matches = same_recipient
    matches.sort(
        key=lambda entry: (
            -(
                parse_timestamp(entry.get("last_used")).timestamp()
                if parse_timestamp(entry.get("last_used"))
                else float("-inf")
            ),
            str(entry.get("id") or ""),
        )
    )
    return matches[0]


def _find_value(entry: dict[str, Any], value: str) -> dict[str, Any] | None:
    key = _value_key(value)
    for item in entry.get("values_seen") or []:
        if isinstance(item, dict) and _value_key(item.get("value")) == key:
            return item
    return None


def _value_time_sort(item: dict[str, Any]) -> tuple:
    last_dt = parse_timestamp(item.get("last_used"))
    first_dt = parse_timestamp(item.get("first_used"))
    return (
        -(last_dt.timestamp() if last_dt else float("-inf")),
        -(first_dt.timestamp() if first_dt else float("-inf")),
        -int(item.get("count") or 0),
        str(item.get("value") or ""),
    )


def _most_recent_value(
    entry: dict[str, Any], recipient: str = ""
) -> dict[str, Any] | None:
    values = [
        item
        for item in (entry.get("values_seen") or [])
        if isinstance(item, dict) and str(item.get("value") or "")
    ]
    if not values:
        return None
    if recipient:
        scoped = [
            item
            for item in values
            if recipient in [str(a) for a in (item.get("recipient_aliases") or [])]
        ]
        if scoped:
            values = scoped
    values.sort(key=_value_time_sort)
    return values[0]


def _add_unique(items: list[Any], value: str) -> None:
    if value and value not in items:
        items.append(value)


def _merge_redacted_facts(
    *,
    entry_id: str,
    value: str,
    recipient: str,
    count: int,
    first_used: str,
    last_used: str,
    facts: dict[str, Any],
    placeholder_map: dict[str, Any],
) -> int:
    """Write MASKED real values only into data/private/facts.json."""
    tokens = common.placeholder_tokens(value)
    if not tokens:
        return 0
    written = 0
    answer_bank_facts = facts.get("answerBank")
    if not isinstance(answer_bank_facts, dict):
        answer_bank_facts = {}
        facts["answerBank"] = answer_bank_facts
    custom_facts = facts.get("customSuggestions")
    if not isinstance(custom_facts, dict):
        custom_facts = {}
    for token in tokens:
        if token == "<ME>":
            continue
        if common.is_never_store_token(token, placeholder_map):
            continue
        if not common.is_masked_token(token, placeholder_map):
            continue
        real: str | None = None
        mapped = placeholder_map.get(token)
        if isinstance(mapped, dict):
            raw_real = mapped.get("real")
            if isinstance(raw_real, str) and raw_real:
                real = raw_real
            elif isinstance(raw_real, list):
                joined = ", ".join(str(item) for item in raw_real if item)
                if joined:
                    real = joined
        if real is None:
            custom_entry = custom_facts.get(entry_id)
            if isinstance(custom_entry, dict):
                per_alias = custom_entry.get(recipient)
                if isinstance(per_alias, dict):
                    fact = per_alias.get(token)
                    if isinstance(fact, dict) and isinstance(fact.get("value"), str):
                        real = fact["value"]
        if not real:
            continue
        kind = common.placeholder_kind(token, placeholder_map) or "value"
        per_alias = answer_bank_facts.setdefault(entry_id, {}).setdefault(recipient, {})
        per_alias[token] = {
            "value": real,
            "kind": kind,
            "count": max(1, int(count)),
            "firstUsed": first_used,
            "lastUsed": last_used,
            "source": "custom" if token in custom_facts.get(entry_id, {}).get(recipient, {}) else "feedback",
        }
        written += 1
    return written


def _record_change(entry: dict[str, Any], previous: str, new: str, now: str) -> dict[str, Any] | None:
    if not previous or previous == new:
        return None
    change = {"from": previous, "to": new, "date": now}
    history = entry.get("valueChanges")
    if not isinstance(history, list):
        history = []
    if not any(
        isinstance(item, dict)
        and item.get("from") == previous
        and item.get("to") == new
        and item.get("date") == now
        for item in history
    ):
        history.append(dict(change))
    entry["valueChanges"] = history
    entry["change"] = dict(change)
    return change


def _ensure_custom_entry(
    entries: list[dict[str, Any]],
    *,
    entry_id: str,
    language: str,
    topic: str,
    sensitivity: str,
    value: str,
    now: str,
    recipient: str,
    category: str,
) -> dict[str, Any]:
    if not entry_id:
        entry_id = common.entry_id_for(
            language, topic or "general", sensitivity, _value_key(value)
        )
    existing = _find_entry(entries, entry_id)
    if existing is not None:
        return existing
    entry = {
        "id": entry_id,
        "topic": topic or "general",
        "lang": language,
        "answer_pattern": value,
        "values_seen": [],
        "last_used": "",
        "first_used": "",
        "recipient_categories": [],
        "recipient_aliases": [],
        "source_ids": [],
        "sensitivity": sensitivity,
        "count": 0,
        "occurrences": [],
        "classSource": "custom",
        "sensitivityHistory": [],
        "origin": "feedback",
        "createdAt": now,
        "rejectionCount": 0,
        "rankPenalty": 0.0,
        "rankLowered": False,
    }
    entries.append(entry)
    return entry


def _apply_value_event(
    entries: list[dict[str, Any]],
    *,
    entry: dict[str, Any],
    kind: str,
    value: str,
    sensitivity: str,
    language: str,
    topic: str,
    recipient: str,
    category: str,
    now: str,
    counter: list[int],
    facts: dict[str, Any],
    placeholder_map: dict[str, Any],
    explicit_from: str | None = None,
) -> dict[str, Any]:
    previous_value = _most_recent_value(entry, recipient)
    previous_text = str(previous_value.get("value") or "") if previous_value else ""
    value_item = _find_value(entry, value)
    if value_item is None:
        value_item = {
            "value": value,
            "count": 0,
            "first_used": "",
            "last_used": "",
            "recipient_aliases": [],
            "recipient_categories": [],
            "source_ids": [],
            "feedbackCount": 0,
            "feedbackAdded": True,
        }
        if kind == "custom_answer":
            value_item["source"] = "custom"
        elif kind == "value_change":
            value_item["source"] = "change"
        entry.setdefault("values_seen", []).append(value_item)
    value_item["count"] = int(value_item.get("count") or 0) + 1
    value_item["feedbackCount"] = int(value_item.get("feedbackCount") or 0) + 1
    value_item["lastFeedbackAt"] = now
    value_item["first_used"] = common.iso_min(str(value_item.get("first_used") or ""), now) or now
    value_item["last_used"] = common.iso_max(str(value_item.get("last_used") or ""), now) or now
    recipient_aliases = value_item.get("recipient_aliases")
    if not isinstance(recipient_aliases, list):
        recipient_aliases = []
        value_item["recipient_aliases"] = recipient_aliases
    if recipient:
        _add_unique(recipient_aliases, recipient)
        value_item["recipient_aliases"] = sorted(recipient_aliases)
    categories = value_item.get("recipient_categories")
    if not isinstance(categories, list):
        categories = []
        value_item["recipient_categories"] = categories
    if category:
        _add_unique(categories, category)
        value_item["recipient_categories"] = sorted(categories)
    sources = value_item.get("source_ids")
    if not isinstance(sources, list):
        sources = []
        value_item["source_ids"] = sources
    _add_unique(sources, FEEDBACK_SOURCE_ID)
    value_item["source_ids"] = sorted(sources)

    counter[0] += 1
    occurrence = {
        "email_id": f"fb_{_compact_timestamp(now)}_{counter[0]}",
        "date": now,
        "recipient_alias": recipient or "unknown",
        "recipient_category": category or "uncategorized",
        "source_id": FEEDBACK_SOURCE_ID,
        "value": value,
    }
    occurrences = entry.get("occurrences")
    if not isinstance(occurrences, list):
        occurrences = []
        entry["occurrences"] = occurrences
    occurrences.append(occurrence)
    entry.setdefault("recipient_aliases", [])
    if recipient:
        _add_unique(entry["recipient_aliases"], recipient)
    entry["recipient_aliases"] = sorted(str(a) for a in entry["recipient_aliases"] if a)
    entry.setdefault("recipient_categories", [])
    if category:
        _add_unique(entry["recipient_categories"], category)
    entry["recipient_categories"] = sorted(
        str(c) for c in entry["recipient_categories"] if c
    )
    entry.setdefault("source_ids", [])
    _add_unique(entry["source_ids"], FEEDBACK_SOURCE_ID)
    entry["source_ids"] = sorted(str(s) for s in entry["source_ids"] if s)

    answer_bank_lib.recalculate_entry(entry)
    # Newest value first in the stored bank as well as in suggestions.
    values = [
        item
        for item in (entry.get("values_seen") or [])
        if isinstance(item, dict) and str(item.get("value") or "")
    ]
    values.sort(key=_value_time_sort)
    entry["values_seen"] = values

    change = None
    if kind == "value_change":
        from_text = explicit_from if explicit_from is not None else previous_text
        change = _record_change(entry, from_text, value, now)
        if change is None and not from_text:
            change = _record_change(entry, previous_text, value, now)
    elif previous_text and previous_text != value:
        change = _record_change(entry, previous_text, value, now)

    facts_written = 0
    if sensitivity == MASKED:
        facts_written = _merge_redacted_facts(
            entry_id=str(entry.get("id") or ""),
            value=value,
            recipient=recipient or "unknown",
            count=int(value_item.get("count") or 1),
            first_used=str(value_item.get("first_used") or now),
            last_used=str(value_item.get("last_used") or now),
            facts=facts,
            placeholder_map=placeholder_map,
        )
    return {
        "entryId": str(entry.get("id") or ""),
        "topic": str(entry.get("topic") or topic),
        "lang": str(entry.get("lang") or language),
        "kind": kind,
        "sensitivity": sensitivity,
        "value": value,
        "count": int(value_item.get("count") or 0),
        "lastUsed": str(value_item.get("last_used") or ""),
        "change": change,
        "factsWritten": facts_written,
    }


def _record_rejection(
    entries: list[dict[str, Any]],
    topic_rejections: dict[str, Any],
    *,
    item: dict[str, Any],
    default_lang: str,
    now: str,
) -> dict[str, Any] | None:
    entry_id = _text(item.get("entryId") or item.get("entry_id"))
    entry = _find_entry(entries, entry_id)
    topic = _clean_topic(item.get("topic") or (entry.get("topic") if entry else ""))
    language = _clean_language(item.get("lang") or item.get("language")) or (
        str(entry.get("lang") or "") if entry else default_lang
    )
    if not topic:
        if entry is not None:
            topic = str(entry.get("topic") or "")
    if not topic:
        return None
    if not language:
        return None
    key = f"{language}|{topic}"
    existing = topic_rejections.get(key)
    try:
        count = int(existing.get("count") or 0) if isinstance(existing, dict) else 0
    except (TypeError, ValueError):
        count = 0
    count += 1
    lowered = count >= 3
    penalty = min(0.75, 0.25 * (count - 2)) if lowered else 0.0
    record = {
        "topic": topic,
        "lang": language,
        "count": count,
        "lastRejectedAt": now,
        "rankPenalty": round(penalty, 4),
        "rankLowered": lowered,
    }
    topic_rejections[key] = record
    for entry in entries:
        if (
            str(entry.get("lang") or "") == language
            and str(entry.get("topic") or "") == topic
        ):
            entry["rejectionCount"] = count
            entry["rankPenalty"] = record["rankPenalty"]
            entry["rankLowered"] = lowered
            entry["lastRejectedAt"] = now
    return record


def _reject_never_store(
    value: str, placeholder_map: dict[str, Any]
) -> bool:
    if not value:
        return False
    if common.has_secret_text(value):
        return True
    if common.clause_has_never_store(value, placeholder_map):
        return True
    for token in common.placeholder_tokens(value):
        if common.is_never_store_token(token, placeholder_map):
            return True
    return False


def apply_feedback(
    workspace: Path, payload: Any, *, now: str, write: bool = True
) -> dict[str, Any]:
    if not workspace.is_dir():
        return _error("workspace_missing")
    if not isinstance(payload, dict):
        return _error("invalid_payload")
    entries = common.load_answer_bank(workspace)
    if entries is None:
        return _error("answer_bank_missing")

    raw_events = payload.get("events")
    if raw_events is None:
        raw_events = []
    if not isinstance(raw_events, list):
        return _error("invalid_payload")
    raw_custom = payload.get("custom")
    if raw_custom is None:
        raw_custom = []
    if not isinstance(raw_custom, list):
        return _error("invalid_payload")
    raw_rejections = payload.get("rejections")
    if raw_rejections is None:
        raw_rejections = payload.get("rejected")
    if raw_rejections is None:
        raw_rejections = []
    if not isinstance(raw_rejections, list):
        return _error("invalid_payload")
    raw_changes = payload.get("changes")
    if raw_changes is None:
        raw_changes = []
    if not isinstance(raw_changes, list):
        return _error("invalid_payload")

    top_language = _clean_language(payload.get("language"))
    if payload.get("language") not in (None, "") and top_language is None:
        return _error("invalid_language")
    top_recipient = _text(payload.get("recipient"))
    category_map = common.load_category_map(workspace)
    top_category = _text(payload.get("recipientCategory")) or category_map.get(
        top_recipient, ""
    ) or "uncategorized"
    if not top_language:
        for item in raw_events:
            if isinstance(item, dict):
                language = _clean_language(item.get("language") or item.get("lang"))
                if language:
                    top_language = language
                    break
        if not top_language:
            for item in list(raw_custom) + list(raw_changes) + list(raw_rejections):
                if isinstance(item, dict):
                    language = _clean_language(item.get("language") or item.get("lang"))
                    if language:
                        top_language = language
                        break
        top_language = top_language or "mixed"

    # Normalize/validate pre-redacted events from the ticket 15 seam.
    prepared_events: list[dict[str, Any]] = []
    for item in raw_events:
        if not isinstance(item, dict):
            return _error("invalid_payload")
        kind = _text(item.get("kind")) or "suggestion_accepted"
        if kind not in ("suggestion_accepted", "custom_answer", "value_change"):
            return _error("invalid_payload")
        sensitivity = _text(item.get("sensitivity")).upper()
        if sensitivity not in (LOW, MASKED):
            return _error("invalid_payload")
        value = _text(item.get("value"))
        if len(value) > MAX_VALUE_CHARS:
            return _error("invalid_payload")
        if not value:
            continue
        recipient = _text(item.get("recipient")) or top_recipient
        language = _clean_language(item.get("language") or item.get("lang")) or top_language
        topic = _clean_topic(item.get("topic"))
        prepared_events.append(
            {
                "kind": kind,
                "entryId": _text(item.get("entryId") or item.get("entry_id")),
                "topic": topic,
                "language": language,
                "sensitivity": sensitivity,
                "value": value,
                "source": _text(item.get("source")) or kind,
                "recipient": recipient,
                "category": _text(item.get("recipientCategory")) or (
                    category_map.get(recipient, "") if recipient else ""
                ) or "uncategorized",
                "from": _text(item.get("replaces") or item.get("from")),
            }
        )

    # Validate raw custom answers / changes and raw rejection shapes before
    # snapshotting; redaction itself runs after the snapshot.
    need_recipient = bool(raw_custom or raw_changes)
    if need_recipient and not top_recipient:
        return _error("invalid_recipient")
    if raw_custom or raw_changes:
        if top_language not in common.LANGUAGE_ORDER:
            return _error("invalid_language")
    for item in raw_custom:
        if not isinstance(item, dict):
            return _error("invalid_payload")
        text = item.get("text")
        if not isinstance(text, str):
            return _error("invalid_payload")
        if len(text) > MAX_TEXT_CHARS:
            return _error("invalid_payload")
    for item in raw_changes:
        if not isinstance(item, dict):
            return _error("invalid_payload")
        if not _text(item.get("entryId") or item.get("entry_id")):
            return _error("invalid_payload")
        to_text = item.get("toText")
        if to_text is None:
            to_text = item.get("to")
        if not isinstance(to_text, str) or len(to_text) > MAX_TEXT_CHARS:
            return _error("invalid_payload")
        if len(_text(item.get("from"))) > MAX_VALUE_CHARS:
            return _error("invalid_payload")
    for item in raw_rejections:
        if isinstance(item, str):
            if not _clean_topic(item):
                return _error("invalid_payload")
            continue
        if not isinstance(item, dict):
            return _error("invalid_payload")
        if not _clean_topic(item.get("topic")) and not _text(
            item.get("entryId") or item.get("entry_id")
        ):
            return _error("invalid_payload")

    # Pre-validate entry references so invalid requests do not leave snapshots.
    entry_index_after = list(entries)
    for event in prepared_events:
        if event["kind"] in ("suggestion_accepted", "value_change"):
            if event["entryId"]:
                target = _find_entry(entry_index_after, event["entryId"])
            else:
                target = _find_entry_by_topic(
                    entry_index_after,
                    lang=event["language"],
                    topic=event["topic"],
                    sensitivity=event["sensitivity"],
                    recipient=event["recipient"],
                )
            if target is None:
                return _error("unknown_entry")
            if not event["topic"]:
                event["topic"] = str(target.get("topic") or "")
            if not event["entryId"]:
                event["entryId"] = str(target.get("id") or "")
    for item in raw_changes:
        entry_id = _text(item.get("entryId") or item.get("entry_id"))
        if _find_entry(entry_index_after, entry_id) is None:
            return _error("unknown_entry")

    snapshot_path = ""
    if write:
        snapshot_path = learning_lib._snapshot_profile(workspace, now)  # noqa: SLF001

    # Classify raw custom answers + change new values through ticket 15 logic.
    classify_inputs: list[tuple[str, dict[str, Any]]] = []
    for item in raw_custom:
        classify_inputs.append(("custom", item))
    for item in raw_changes:
        to_text = item.get("toText")
        if to_text is None:
            to_text = item.get("to")
        classify_inputs.append(
            ("change", {"topic": item.get("topic"), "text": to_text, "_change": item})
        )

    classified_results: list[dict[str, Any]] = []
    if classify_inputs:
        classify_payload = {
            "language": top_language,
            "recipient": top_recipient,
            "answers": [
                {
                    "topic": str(item.get("topic") or ""),
                    "text": str(item.get("text") or ""),
                }
                for _kind, item in classify_inputs
            ],
        }
        classify_result = suggestion_answers_lib.classify_answers(
            workspace, classify_payload, now=now, write=write
        )
        if classify_result.get("status") != "ok":
            return _error(str(classify_result.get("code") or "invalid_payload"))
        classified_results = list(classify_result.get("answers") or [])

    # Reload facts/map after classification persisted private facts/map entries.
    facts = common.read_json(workspace / common.FACTS_REL, {})
    if not isinstance(facts, dict):
        facts = {}
    if "schema" not in facts:
        facts["schema"] = common.SCHEMA_VERSION
    placeholder_map = common.load_placeholder_map(workspace)
    state_path = workspace / common.STATE_REL
    state = common.read_json(state_path, {})
    if not isinstance(state, dict):
        state = {}
    topic_rejections = answer_bank_lib._normalize_topic_rejections(  # noqa: SLF001
        state.get("topicRejections")
    )

    counter = [0]
    accepted_results: list[dict[str, Any]] = []
    change_results: list[dict[str, Any]] = []
    rejected_custom: list[dict[str, Any]] = []
    never_store_rejected = 0
    accepted_count = 0
    selected_count = 0
    custom_count = 0
    changes_count = 0
    touched_entry_ids: list[str] = []
    change_records: list[dict[str, Any]] = []

    def remember(entry_id: str) -> None:
        if entry_id and entry_id not in touched_entry_ids:
            touched_entry_ids.append(entry_id)

    # 1. Ticket 15 seam events (accepted suggestions / pre-redacted customs).
    for event in prepared_events:
        entry_id = event["entryId"]
        topic = event["topic"] or "general"
        language = event["language"]
        recipient = event["recipient"] or top_recipient
        sensitivity = event["sensitivity"]
        value = event["value"]
        if _reject_never_store(value, placeholder_map):
            never_store_rejected += 1
            rejected_custom.append(
                {"topic": topic, "reason": "never_store", "source": event["kind"]}
            )
            continue
        if sensitivity == MASKED and not [t for t in common.placeholder_tokens(value) if t != "<ME>"]:
            # MASKED values may only be placeholders; never store raw MASKED text.
            rejected_custom.append(
                {"topic": topic, "reason": "masked_requires_placeholder", "source": event["kind"]}
            )
            continue
        if event["kind"] == "custom_answer":
            entry = _ensure_custom_entry(
                entries,
                entry_id=entry_id,
                language=language,
                topic=topic,
                sensitivity=sensitivity,
                value=value,
                now=now,
                recipient=recipient,
                category=event["category"] or top_category,
            )
            result = _apply_value_event(
                entries,
                entry=entry,
                kind="custom_answer",
                value=value,
                sensitivity=sensitivity,
                language=language,
                topic=topic,
                recipient=recipient,
                category=event["category"] or top_category,
                now=now,
                counter=counter,
                facts=facts,
                placeholder_map=placeholder_map,
            )
            accepted_results.append(result)
            accepted_count += 1
            custom_count += 1
            remember(str(entry.get("id") or ""))
            continue
        if event["kind"] == "value_change":
            if entry_id:
                target = _find_entry(entries, entry_id)
            else:
                target = _find_entry_by_topic(
                    entries,
                    lang=language,
                    topic=topic,
                    sensitivity=sensitivity,
                    recipient=recipient,
                )
            if target is None:
                return _error("unknown_entry")
            result = _apply_value_event(
                entries,
                entry=target,
                kind="value_change",
                value=value,
                sensitivity=sensitivity,
                language=language,
                topic=str(target.get("topic") or topic),
                recipient=recipient,
                category=event["category"] or top_category,
                now=now,
                counter=counter,
                facts=facts,
                placeholder_map=placeholder_map,
                explicit_from=event["from"] or None,
            )
            change_results.append(result)
            if result.get("change"):
                change_records.append(
                    {
                        "entryId": result["entryId"],
                        "topic": result["topic"],
                        "from": result["change"]["from"],
                        "to": result["change"]["to"],
                        "date": result["change"]["date"],
                    }
                )
            accepted_count += 1
            changes_count += 1
            remember(str(target.get("id") or ""))
            continue
        # suggestion_accepted
        if entry_id:
            target = _find_entry(entries, entry_id)
        else:
            target = _find_entry_by_topic(
                entries,
                lang=language,
                topic=topic,
                sensitivity=sensitivity,
                recipient=recipient,
            )
        if target is None:
            return _error("unknown_entry")
        entry_sensitivity = str(target.get("sensitivity") or sensitivity)
        if entry_sensitivity == MASKED and sensitivity != MASKED:
            # Accepting a MASKED entry requires placeholder-only values.
            if not [t for t in common.placeholder_tokens(value) if t != "<ME>"]:
                rejected_custom.append(
                    {"topic": topic, "reason": "masked_requires_placeholder", "source": "suggestion_accepted"}
                )
                continue
        result = _apply_value_event(
            entries,
            entry=target,
            kind="suggestion_accepted",
            value=value,
            sensitivity=entry_sensitivity,
            language=language,
            topic=str(target.get("topic") or topic),
            recipient=recipient,
            category=event["category"] or top_category,
            now=now,
            counter=counter,
            facts=facts,
            placeholder_map=placeholder_map,
        )
        accepted_results.append(result)
        if result.get("change"):
            change_records.append(
                {
                    "entryId": result["entryId"],
                    "topic": result["topic"],
                    "from": result["change"]["from"],
                    "to": result["change"]["to"],
                    "date": result["change"]["date"],
                }
            )
        accepted_count += 1
        selected_count += 1
        remember(str(target.get("id") or ""))

    # 2. Raw custom answers classified above.
    for index, (_kind, item) in enumerate(classify_inputs):
        result = classified_results[index] if index < len(classified_results) else {}
        if result.get("status") == "rejected":
            reason = str(result.get("reason") or "rejected")
            if reason == "never_store":
                never_store_rejected += 1
            rejected_custom.append(
                {
                    "topic": str(result.get("topic") or _clean_topic(item.get("topic"))),
                    "reason": reason,
                    "source": "change" if item.get("_change") is not None else "custom",
                }
            )
            continue
        if result.get("status") != "accepted":
            continue
        value = str(result.get("value") or "").strip()
        sensitivity = str(result.get("sensitivity") or LOW).upper()
        topic = str(result.get("topic") or _clean_topic(item.get("topic")) or "general")
        entry_id = str(result.get("entryId") or "")
        if not value:
            continue
        if item.get("_change") is not None:
            change_input = item["_change"]
            target_id = _text(change_input.get("entryId") or change_input.get("entry_id"))
            target = _find_entry(entries, target_id)
            if target is None:
                return _error("unknown_entry")
            from_value = _text(change_input.get("from"))
            if _reject_never_store(from_value, placeholder_map):
                from_value = ""
            new_result = _apply_value_event(
                entries,
                entry=target,
                kind="value_change",
                value=value,
                sensitivity=sensitivity,
                language=top_language,
                topic=str(target.get("topic") or topic),
                recipient=top_recipient,
                category=top_category,
                now=now,
                counter=counter,
                facts=facts,
                placeholder_map=placeholder_map,
                explicit_from=from_value or None,
            )
            change_results.append(new_result)
            if new_result.get("change"):
                change_records.append(
                    {
                        "entryId": new_result["entryId"],
                        "topic": new_result["topic"],
                        "from": new_result["change"]["from"],
                        "to": new_result["change"]["to"],
                        "date": new_result["change"]["date"],
                    }
                )
            accepted_count += 1
            changes_count += 1
            remember(str(target.get("id") or ""))
            continue
        entry = _ensure_custom_entry(
            entries,
            entry_id=entry_id,
            language=top_language,
            topic=topic,
            sensitivity=sensitivity,
            value=value,
            now=now,
            recipient=top_recipient,
            category=top_category,
        )
        new_result = _apply_value_event(
            entries,
            entry=entry,
            kind="custom_answer",
            value=value,
            sensitivity=sensitivity,
            language=top_language,
            topic=topic,
            recipient=top_recipient,
            category=top_category,
            now=now,
            counter=counter,
            facts=facts,
            placeholder_map=placeholder_map,
        )
        accepted_results.append(new_result)
        accepted_count += 1
        custom_count += 1
        remember(str(entry.get("id") or ""))

    # 3. Topic rejections.
    rejection_results: list[dict[str, Any]] = []
    for item in raw_rejections:
        normalized_item = {"topic": item} if isinstance(item, str) else item
        record = _record_rejection(
            entries,
            topic_rejections,
            item=normalized_item,
            default_lang=top_language,
            now=now,
        )
        if record is not None:
            rejection_results.append(record)

    entries.sort(
        key=lambda entry: (
            common.language_sort_key(str(entry.get("lang") or "")),
            common.topic_sort_key(str(entry.get("topic") or "")),
            str(entry.get("sensitivity") or ""),
            str(entry.get("id") or ""),
        )
    )

    counts = {
        "accepted": selected_count,
        "custom": custom_count,
        "changes": changes_count,
        "totalAccepted": accepted_count,
        "rejections": len(rejection_results),
        "neverStoreRejected": never_store_rejected,
        "rejectedCustom": len(rejected_custom),
        "entriesUpdated": len(touched_entry_ids),
    }

    parts: list[str] = []
    if selected_count:
        parts.append(
            f"accepted {selected_count} value(s) (count/recency raised)"
        )
    if custom_count:
        parts.append(f"added {custom_count} custom value(s)")
    if changes_count:
        parts.append(f"recorded {changes_count} value change(s)")
    if rejection_results:
        lowered_topics = [
            item["topic"] for item in rejection_results if item.get("rankLowered")
        ]
        detail = f"rejected {len(rejection_results)} topic rejection(s)"
        if lowered_topics:
            detail += f"; rank lowered for {', '.join(sorted(set(lowered_topics)))}"
        parts.append(detail)
    if never_store_rejected:
        parts.append(f"dropped {never_store_rejected} NEVER STORE value(s)")
    if not parts:
        parts.append("no Answer Bank changes")
    summary = learning_lib._one_line(  # noqa: SLF001
        "Suggestion feedback: " + " · ".join(parts) + "."
    )

    updated_entries = []
    for entry_id in touched_entry_ids:
        entry = _find_entry(entries, entry_id)
        if entry is None:
            continue
        updated_entries.append(
            {
                "entryId": str(entry.get("id") or ""),
                "topic": str(entry.get("topic") or ""),
                "lang": str(entry.get("lang") or ""),
                "sensitivity": str(entry.get("sensitivity") or ""),
                "count": int(entry.get("count") or 0),
                "lastUsed": str(entry.get("last_used") or ""),
                "values": [
                    {
                        "value": str(item.get("value") or ""),
                        "count": int(item.get("count") or 0),
                        "lastUsed": str(item.get("last_used") or ""),
                    }
                    for item in (entry.get("values_seen") or [])
                    if isinstance(item, dict)
                ],
                "change": entry.get("change"),
                "rejectionCount": int(entry.get("rejectionCount") or 0),
                "rankPenalty": float(entry.get("rankPenalty") or 0.0),
                "rankLowered": bool(entry.get("rankLowered")),
            }
        )

    result = {
        "action": "suggestion_feedback",
        "summary": summary,
        "snapshotPath": snapshot_path,
        "changelogPath": CHANGELOG_REL,
        "feedbackPath": FEEDBACK_LOG_REL,
        "language": top_language,
        "recipient": top_recipient,
        "counts": counts,
        "acceptedValues": accepted_results,
        "changes": change_records,
        "rejections": rejection_results,
        "rejectedCustom": rejected_custom,
        "updatedEntries": updated_entries,
    }

    if write:
        generated_at = str(state.get("generatedAt") or now)
        never_store_skipped = int(state.get("neverStoreSkipped") or 0)
        new_state = answer_bank_lib._state_payload(  # noqa: SLF001
            generated_at=generated_at,
            updated_at=now,
            entries=entries,
            never_store_skipped=never_store_skipped,
            extra={
                "topicRejections": topic_rejections,
                "lastSuggestionFeedback": {
                    "at": now,
                    "language": top_language,
                    "recipient": top_recipient,
                    "counts": counts,
                },
            },
        )
        if facts.get("answerBank") == {}:
            facts.pop("answerBank", None)
        try:
            common.write_jsonl(workspace / common.ANSWER_BANK_REL, entries)
            common.write_json(state_path, new_state)
            common.write_json(workspace / common.FACTS_REL, facts)
            learning_lib._append_jsonl(  # noqa: SLF001
                workspace / FEEDBACK_LOG_REL,
                {
                    "schema": 1,
                    "timestamp": now,
                    "language": top_language,
                    "recipient": top_recipient,
                    "counts": counts,
                    "acceptedValues": [
                        {
                            "entryId": item["entryId"],
                            "topic": item["topic"],
                            "sensitivity": item["sensitivity"],
                            "value": item["value"],
                            "count": item["count"],
                        }
                        for item in accepted_results
                    ],
                    "changes": change_records,
                    "rejections": rejection_results,
                    "rejectedCustom": rejected_custom,
                    "snapshotPath": snapshot_path,
                    "summary": summary,
                },
            )
            learning_lib._append_changelog(  # noqa: SLF001
                workspace, now, summary
            )
        except OSError:
            return _error("write_failed")
    return {"status": "ok", "result": result}


def parse_args(argv: list[str] | None) -> dict[str, Any]:
    args = list(sys.argv[1:] if argv is None else argv)
    options: dict[str, Any] = {"workspace": None, "input_file": None, "now": None}
    value_flags = {
        "--workspace": "workspace",
        "--input-file": "input_file",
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
    if not options["input_file"]:
        raise ValueError("input file required")
    if not options["now"]:
        options["now"] = common.now_iso()
    return options


def main(argv: list[str] | None) -> int:
    options = parse_args(argv)
    try:
        payload = json.loads(
            Path(options["input_file"]).read_text(encoding="utf-8-sig")
        )
    except (OSError, ValueError):
        result = _error("invalid_payload")
    else:
        result = apply_feedback(
            Path(str(options["workspace"])),
            payload,
            now=str(options["now"]),
        )
    safe_print(json.dumps(result, ensure_ascii=False, sort_keys=True))
    return 0 if result.get("status") == "ok" else 1


if __name__ == "__main__":
    raise SystemExit(run_safely(main))
