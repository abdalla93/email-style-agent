"""Stage 4 Answer Bank extraction and sensitivity-class editor (ticket 13).

Deterministic, Safe Zone driven:

- Extracts candidate answers/commitments from redacted Safe Zone learning
  emails (``data/safe/emails_redacted.jsonl``; holdout and Private Zone raw
  mail are never read as input).
- Classifies every entry with the fixed sensitivity policy: LOW values stay in
  the Safe Zone, MASKED entries hold only placeholders while real values are
  written to ``data/private/facts.json`` keyed by (entry id, recipient_alias)
  from the private placeholder mappings, and NEVER STORE material (IBAN, card
  numbers, IDs, passwords) is never persisted.
- Writes ``profile/answer_bank.jsonl`` and ``profile/answer_bank_state.json``.
- Supports ``--action set-class`` to move an entry between LOW and MASKED with
  fact migration/removal.

Usage:
    python scripts/answer_bank.py --workspace <dir> --action extract [--now ISO]
    python scripts/answer_bank.py --workspace <dir> --action set-class \
        --entry-id <id> --sensitivity LOW|MASKED [--now ISO]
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
import answer_bank_common as common  # noqa: E402
from hybrid_common import parse_timestamp  # noqa: E402

LOW = common.SENSITIVITY_LOW
MASKED = common.SENSITIVITY_MASKED

_BULLET_RE = re.compile(r"^\s*(?:[-*•·]|\d+[.)])\s+")
_PUNCT = " \t\r\n.,;:!?؟؛。"
_PLACEHOLDER_FULL_RE = re.compile(r"<[A-Z][A-Z0-9_]*(?:_\d+)?>")

# ---------------------------------------------------------------------------
# Cue patterns
# ---------------------------------------------------------------------------

_DURATION_PREP_EN_RE = re.compile(
    r"\b(?:within|in|after|for|takes?|needs?|about|around|approximately|up to)\s+"
    r"(?:\d+|one|two|three|four|five|six|seven|eight|nine|ten|a|an|couple(?:\s+of)?|few)\s+"
    r"(?:business\s+)?(?:minutes?|hours?|days?|weeks?|months?|years?)\b",
    re.IGNORECASE,
)
_DURATION_BARE_EN_RE = re.compile(
    r"\b(?:\d+|one|two|three|four|five|six|seven|eight|nine|ten|a|an|couple(?:\s+of)?|few)\s+"
    r"(?:business\s+)?(?:minutes?|hours?|days?|weeks?|months?|years?)\b",
    re.IGNORECASE,
)
_DURATION_AR_RE = re.compile(
    r"(?:(?:خلال|في\s+غضون|في|بعد|لمدة|مدة)\s+)?"
    r"(?:(?:[0-9٠-٩]+)\s*(?:يوم|أيام|أسبوع|أسابيع|شهر|أشهر|سنة|سنوات|ساعة|ساعات|دقيقة|دقائق)|"
    r"(?:أسبوعين|يومين|شهرين|سنتين|ساعتين|أسبوعًا|أسبوعا|شهرًا|شهرا|عامين))"
)
_RELATIVE_EN_RE = re.compile(
    r"\b(?:today|tomorrow|tonight|this\s+(?:morning|afternoon|evening|week|month|weekend)|"
    r"next\s+(?:week|month|weekend|monday|tuesday|wednesday|thursday|friday|saturday|sunday)|"
    r"(?:the\s+)?end\s+of\s+(?:the\s+)?(?:day|week|month)|"
    r"by\s+(?:tomorrow|tonight|next\s+week|(?:the\s+)?end\s+of\s+(?:the\s+)?(?:day|week|month)))\b",
    re.IGNORECASE,
)
_RELATIVE_AR_RE = re.compile(
    r"(?:اليوم|غدا|غداً|غدًا|الليلة|هذا\s+الأسبوع|الأسبوع\s+(?:القادم|المقبل)|"
    r"الشهر\s+(?:القادم|المقبل)|نهاية\s+(?:الأسبوع|الشهر)|بعد\s+غد|صباح\s+الغد|مساء\s+اليوم)"
)

_AVAILABILITY_WORDS = [
    "available", "availability", "i can meet", "can meet", "free on", "free at", "office hours",
    "work from home", "working from home", "afternoons", "mornings", "evenings", "weekdays",
    "weekends", "usually available", "متاح", "متاحة", "أوقات العمل", "أوقات", "من المنزل",
    "أعمل من المنزل", "صباحاً", "صباحا", "مساءً", "مساء", "اجتماع", "موعد",
]
_REASON_WORDS = [
    "because", "due to", "unfortunately", "we have to delay", "have to delay", "postpone",
    "postponed", "reschedule", "cannot", "can't", "can not", "not able", "unable", "sorry",
    "busy", "out of office", "sick", "traveling", "travelling", "travel", "بسبب", "للأسف",
    "لا أستطيع", "لا نستطيع", "تأجيل", "تأخر", "مشغول", "ظروف", "سفر", "مرض", "نعتذر", "عذر",
]
_POLICY_WORDS = [
    "policy", "policies", "refund", "refunds", "no refunds", "no refund", "returns",
    "cancellation", "cancel", "cancelled", "warranty", "terms", "not allowed", "we only",
    "we don't", "we do not", "requires", "must be", "must", "rule", "سياسة", "السياسة",
    "لا يمكن", "غير مسموح", "لا نسمح", "يجب", "شروط", "قواعد", "استرجاع", "إلغاء",
]
_PAYMENT_WORDS = [
    "payment", "pay", "paid", "invoice", "invoices", "deposit", "upfront", "installment",
    "installments", "bank transfer", "transfer", "receipt", "due", "net", "billing",
    "سداد", "دفع", "فاتورة", "فواتير", "دفعة", "مقدمة", "تقسيط", "تحويل", "إيصال", "مستحق",
]
_PRICE_WORDS = [
    "quote", "quotation", "price", "prices", "pricing", "cost", "rate", "fee", "budget",
    "offer", "سعر", "أسعار", "عرض سعر", "تكلفة", "ميزانية", "مبلغ", "قيمة",
    "amount", "total",
]
_COMMITMENT_WORDS = [
    "i will", "i'll", "we will", "we'll", "will send", "will share", "will deliver",
    "will confirm", "will provide", "will arrange", "promise", "commit", "shall",
    "سوف", "سأ", "سن", "أعدك", "سأرسل", "سأقوم", "التزام", "أؤكد", "سأشارك", "سنرسل",
]


def _keyword_match(text: str, keywords: list[str]) -> bool:
    folded = (text or "").casefold()
    for keyword in keywords:
        needle = keyword.casefold()
        if not needle:
            continue
        if all(ord(ch) < 128 for ch in needle):
            pattern = r"(?<![a-z0-9])" + re.escape(needle) + r"(?![a-z0-9])"
            if re.search(pattern, folded):
                return True
        elif needle in folded:
            return True
    return False


def _match_duration(text: str) -> tuple[int, int] | None:
    for pattern in (_DURATION_PREP_EN_RE, _DURATION_BARE_EN_RE, _DURATION_AR_RE):
        match = pattern.search(text or "")
        if match:
            return match.start(), match.end()
    return None


def _match_relative(text: str) -> tuple[int, int] | None:
    for pattern in (_RELATIVE_EN_RE, _RELATIVE_AR_RE):
        match = pattern.search(text or "")
        if match:
            return match.start(), match.end()
    return None


def _clean_clause(text: str) -> str:
    value = " ".join(str(text or "").split()).strip()
    value = value.rstrip(_PUNCT).strip()
    return value


def _canonical_value(text: str) -> str:
    value = _clean_clause(text)
    if value and all(ord(ch) < 128 for ch in value):
        value = value.lower()
    return value


def _value_key(value: str) -> str:
    return common.normalize_arabic_search(value)


def _raw_key(raw: str) -> str:
    return " ".join(str(raw or "").split()).casefold()


def split_clauses(text: str) -> list[str]:
    clauses: list[str] = []
    for line in str(text or "").replace("\r\n", "\n").split("\n"):
        line = _BULLET_RE.sub("", line.strip())
        if not line:
            continue
        for part in re.split(r"(?<=[.!?؟;؛])\s+", line):
            cleaned = " ".join(part.split()).strip()
            if len(cleaned) >= 3:
                clauses.append(cleaned)
    return clauses


# ---------------------------------------------------------------------------
# Topic detection
# ---------------------------------------------------------------------------


def detect_topic(
    clause: str,
    tokens: list[str],
    placeholder_map: dict[str, Any],
) -> str | None:
    kinds: dict[str, str] = {}
    for token in tokens:
        if token == "<ME>":
            continue
        kinds[token] = common.placeholder_kind(token, placeholder_map)
    kind_values = set(kinds.values())
    has_amount = "amount" in kind_values
    has_date = "date" in kind_values
    has_quantity = "quantity" in kind_values
    has_contact = bool(kind_values & {"person", "org", "email", "phone", "url"})

    if has_amount:
        if _keyword_match(clause, _PAYMENT_WORDS):
            return "payment_terms"
        return "quotes_prices"
    if has_date:
        return "deadlines"
    if has_quantity:
        if _keyword_match(clause, _PAYMENT_WORDS):
            return "payment_terms"
        if _keyword_match(clause, _PRICE_WORDS):
            return "quotes_prices"
        return "quantities"
    if has_contact:
        if _keyword_match(clause, _COMMITMENT_WORDS):
            return "commitments"
        if _keyword_match(clause, _POLICY_WORDS):
            return "policies"
        if _keyword_match(clause, _PAYMENT_WORDS):
            return "payment_terms"
        if _keyword_match(clause, _REASON_WORDS):
            return "reasons"
        if _keyword_match(clause, _AVAILABILITY_WORDS):
            return "availability"
        return "contacts"
    if _match_duration(clause):
        return "durations"
    if _match_relative(clause):
        return "relative_dates"
    if _keyword_match(clause, _AVAILABILITY_WORDS):
        return "availability"
    if _keyword_match(clause, _REASON_WORDS):
        return "reasons"
    if _keyword_match(clause, _PAYMENT_WORDS):
        return "payment_terms"
    if _keyword_match(clause, _PRICE_WORDS):
        return "quotes_prices"
    if _keyword_match(clause, _POLICY_WORDS):
        return "policies"
    if _keyword_match(clause, _COMMITMENT_WORDS):
        return "commitments"
    return None


# ---------------------------------------------------------------------------
# Extraction
# ---------------------------------------------------------------------------


def _collect_generated_placeholders(
    clauses: list[str], placeholder_map: dict[str, Any]
) -> tuple[dict[tuple[str, str], str], dict[str, str]]:
    """Deterministically map raw masked values to private generated placeholders."""
    raw_by_prefix: dict[str, dict[str, str]] = {}
    used: set[str] = set(placeholder_map.keys())
    for clause in clauses:
        for token in common.placeholder_tokens(clause):
            used.add(token)
        for _start, _end, prefix, raw in common.raw_masked_spans(clause):
            key = _raw_key(raw)
            if not key:
                continue
            raw_by_prefix.setdefault(prefix, {}).setdefault(key, raw)

    mapping: dict[tuple[str, str], str] = {}
    generated_real: dict[str, str] = {}
    for prefix in ("AMOUNT", "DATE", "QUANTITY"):
        bucket = raw_by_prefix.get(prefix, {})
        if not bucket:
            continue
        counters = [0]
        for token in used:
            match = re.fullmatch(r"<" + prefix + r"_(\d+)>", token)
            if match:
                counters.append(int(match.group(1)))
        number = max(counters)
        for key in sorted(bucket):
            number += 1
            while f"<{prefix}_{number}>" in used:
                number += 1
            token = f"<{prefix}_{number}>"
            used.add(token)
            mapping[(prefix, key)] = token
            generated_real[token] = " ".join(bucket[key].split())
    return mapping, generated_real


def _replace_raw_spans(
    clause: str, generated: dict[tuple[str, str], str]
) -> str:
    spans = common.raw_masked_spans(clause)
    if not spans:
        return clause
    result = clause
    for start, end, prefix, raw in reversed(spans):
        token = generated.get((prefix, _raw_key(raw)))
        if not token:
            continue
        result = result[:start] + token + result[end:]
    return result


def _entry_accumulator(
    lang: str,
    topic: str,
    sensitivity: str,
    pattern: str,
) -> dict[str, Any]:
    return {
        "id": common.entry_id_for(
            lang, topic, sensitivity, common.normalize_arabic_search(pattern)
        ),
        "topic": topic,
        "lang": lang,
        "sensitivity": sensitivity,
        "pattern": pattern,
        "values": {},
        "occurrences": {},
        "email_ids": set(),
    }


def _add_occurrence(
    acc: dict[str, Any],
    *,
    record: dict[str, Any],
    email_id: str,
    date: str,
    alias: str,
    category: str,
    source_id: str,
    value: str,
    value_key: str,
) -> bool:
    key = (email_id, value_key)
    if key in acc["occurrences"]:
        return False
    acc["occurrences"][key] = {
        "email_id": email_id,
        "date": date,
        "recipient_alias": alias,
        "recipient_category": category,
        "source_id": source_id,
        "value": value,
    }
    acc["email_ids"].add(email_id)
    entry = acc["values"].get(value_key)
    if entry is None:
        entry = {
            "value": value,
            "count": 0,
            "first_used": "",
            "last_used": "",
            "recipient_aliases": set(),
            "recipient_categories": set(),
            "source_ids": set(),
        }
        acc["values"][value_key] = entry
    entry["count"] += 1
    entry["first_used"] = common.iso_min(str(entry["first_used"]), date)
    entry["last_used"] = common.iso_max(str(entry["last_used"]), date)
    if alias:
        entry["recipient_aliases"].add(alias)
    if category:
        entry["recipient_categories"].add(category)
    if source_id:
        entry["source_ids"].add(source_id)
    return True


def _finalize_entry(acc: dict[str, Any]) -> dict[str, Any]:
    values = []
    total_count = 0
    aliases: set[str] = set()
    categories: set[str] = set()
    sources: set[str] = set()
    first_used = ""
    last_used = ""
    for key in sorted(
        acc["values"],
        key=lambda k: (-int(acc["values"][k]["count"]), k),
    ):
        item = acc["values"][key]
        value_aliases = sorted(item["recipient_aliases"])
        value_categories = sorted(item["recipient_categories"])
        value_sources = sorted(item["source_ids"])
        values.append(
            {
                "value": item["value"],
                "count": int(item["count"]),
                "first_used": str(item["first_used"]),
                "last_used": str(item["last_used"]),
                "recipient_aliases": value_aliases,
                "recipient_categories": value_categories,
                "source_ids": value_sources,
            }
        )
        total_count += int(item["count"])
        aliases.update(value_aliases)
        categories.update(value_categories)
        sources.update(value_sources)
        first_used = common.iso_min(first_used, str(item["first_used"]))
        last_used = common.iso_max(last_used, str(item["last_used"]))
    occurrences = sorted(
        acc["occurrences"].values(),
        key=lambda occ: (
            str(occ["date"]),
            str(occ["email_id"]),
            str(occ["value"]),
        ),
    )
    return {
        "id": acc["id"],
        "topic": acc["topic"],
        "lang": acc["lang"],
        "answer_pattern": acc["pattern"],
        "values_seen": values,
        "last_used": last_used,
        "first_used": first_used,
        "recipient_categories": sorted(categories),
        "recipient_aliases": sorted(aliases),
        "source_ids": sorted(sources),
        "sensitivity": acc["sensitivity"],
        "count": total_count,
        "occurrences": occurrences,
        "classSource": "policy",
        "sensitivityHistory": [],
    }


def extract_entries(
    workspace: Path,
) -> tuple[list[dict[str, Any]], dict[str, dict[str, Any]], int, dict[str, Any]]:
    """Return (safe entries, private fact candidates, never-store count, meta)."""
    records = common.load_redacted_records(workspace)
    if records is None:
        raise FileNotFoundError(common.REDACTED_REL)
    placeholder_map = common.load_placeholder_map(workspace)
    category_map = common.load_category_map(workspace)

    prepared: list[tuple[dict[str, Any], list[str]]] = []
    all_safe_clauses: list[str] = []
    never_store_skipped = 0
    for record in records:
        clauses = split_clauses(str(record.get("body") or ""))
        safe_clauses: list[str] = []
        for clause in clauses:
            if common.clause_has_never_store(clause, placeholder_map):
                never_store_skipped += 1
                continue
            safe_clauses.append(clause)
            all_safe_clauses.append(clause)
        prepared.append((record, safe_clauses))

    generated, generated_real = _collect_generated_placeholders(
        all_safe_clauses, placeholder_map
    )

    accumulators: dict[str, dict[str, Any]] = {}
    fact_candidates: dict[str, dict[str, dict[str, dict[str, Any]]]] = {}

    for record_index, (record, clauses) in enumerate(prepared):
        email_id = str(record.get("id") or "").strip() or f"em_{record_index:04d}"
        date = str(record.get("date") or "").strip()
        alias = str(record.get("recipient_alias") or "").strip() or "unknown"
        category = (
            str(record.get("recipient_category") or "").strip()
            or category_map.get(alias, "")
            or "uncategorized"
        )
        source_id = str(record.get("source_id") or "").strip()
        language = common.normalize_language(record.get("language") or record.get("lang"))

        for raw_clause in clauses:
            if common.clause_has_never_store(raw_clause, placeholder_map):
                continue
            clause = _replace_raw_spans(raw_clause, generated)
            base = _clean_clause(clause)
            if not base:
                continue
            tokens = common.placeholder_tokens(base)
            masked_tokens = common.masked_tokens_in(base, placeholder_map)
            sensitivity = MASKED if masked_tokens else LOW
            topic = detect_topic(base, tokens, placeholder_map)
            if topic is None:
                continue

            if sensitivity == MASKED:
                pattern = base
                values = masked_tokens
                if not values:
                    continue
            else:
                if topic == "durations":
                    span = _match_duration(base)
                    if not span:
                        continue
                    value = _canonical_value(base[span[0] : span[1]])
                    pattern = _clean_clause(base[: span[0]] + "<DURATION>" + base[span[1] :])
                elif topic == "relative_dates":
                    span = _match_relative(base)
                    if not span:
                        continue
                    value = _canonical_value(base[span[0] : span[1]])
                    pattern = _clean_clause(
                        base[: span[0]] + "<RELATIVE_DATE>" + base[span[1] :]
                    )
                else:
                    value = _clean_clause(base)
                    pattern = _clean_clause(base)
                if not value or not pattern:
                    continue
                values = [value]

            key = common.entry_id_for(
                language, topic, sensitivity, common.normalize_arabic_search(pattern)
            )
            acc = accumulators.get(key)
            if acc is None:
                acc = _entry_accumulator(language, topic, sensitivity, pattern)
                # Use the same id basis as the lookup key.
                acc["id"] = key
                accumulators[key] = acc

            for token_or_value in values:
                value_display = token_or_value
                value_key = _value_key(value_display)
                added = _add_occurrence(
                    acc,
                    record=record,
                    email_id=email_id,
                    date=date,
                    alias=alias,
                    category=category,
                    source_id=source_id,
                    value=value_display,
                    value_key=value_key,
                )
                if added and sensitivity == MASKED:
                    token = value_display
                    fact_real: str | None = None
                    if token in generated_real:
                        fact_real = generated_real[token]
                    else:
                        mapped = placeholder_map.get(token)
                        if isinstance(mapped, dict):
                            real = mapped.get("real")
                            if isinstance(real, str):
                                fact_real = real
                            elif isinstance(real, list):
                                fact_real = ", ".join(str(item) for item in real if item)
                    if fact_real:
                        kind = common.placeholder_kind(token, placeholder_map)
                        per_alias = fact_candidates.setdefault(key, {}).setdefault(alias, {})
                        fact = per_alias.get(token)
                        if fact is None:
                            fact = {
                                "value": fact_real,
                                "kind": kind or "value",
                                "count": 0,
                                "firstUsed": "",
                                "lastUsed": "",
                                "source": "policy",
                            }
                            per_alias[token] = fact
                        fact["count"] = int(fact["count"]) + 1
                        fact["firstUsed"] = common.iso_min(
                            str(fact["firstUsed"]), date
                        )
                        fact["lastUsed"] = common.iso_max(
                            str(fact["lastUsed"]), date
                        )

    entries = sorted(
        (_finalize_entry(acc) for acc in accumulators.values()),
        key=lambda entry: (
            common.language_sort_key(str(entry["lang"])),
            common.topic_sort_key(str(entry["topic"])),
            str(entry["sensitivity"]),
            str(entry["id"]),
        ),
    )
    meta = {
        "placeholderMap": placeholder_map,
        "languages": {},
        "records": len(records),
    }
    for entry in entries:
        lang = str(entry["lang"])
        meta["languages"][lang] = int(meta["languages"].get(lang, 0)) + 1
    return entries, fact_candidates, never_store_skipped, meta


def _counts_from_entries(entries: list[dict[str, Any]]) -> dict[str, int]:
    low = sum(1 for entry in entries if entry.get("sensitivity") == LOW)
    masked = sum(1 for entry in entries if entry.get("sensitivity") == MASKED)
    values = sum(len(entry.get("values_seen") or []) for entry in entries)
    return {"entries": len(entries), "low": low, "masked": masked, "values": values}


def _state_payload(
    *,
    generated_at: str,
    updated_at: str,
    entries: list[dict[str, Any]],
    never_store_skipped: int,
    extra: dict[str, Any] | None = None,
) -> dict[str, Any]:
    languages: dict[str, int] = {}
    for entry in entries:
        lang = str(entry.get("lang") or "")
        languages[lang] = int(languages.get(lang, 0)) + 1
    payload: dict[str, Any] = {
        "schema": common.SCHEMA_VERSION,
        "generatedAt": generated_at,
        "updatedAt": updated_at,
        "counts": _counts_from_entries(entries),
        "neverStoreSkipped": int(never_store_skipped),
        "languages": languages,
        "bankPath": common.ANSWER_BANK_REL,
        "factsPath": common.FACTS_REL,
        "policy": common.SENSITIVITY_POLICY,
    }
    if isinstance(extra, dict):
        for key, value in extra.items():
            if value is not None:
                payload[key] = value
    return payload


# ---------------------------------------------------------------------------
# Re-extraction reconciliation (ticket 20)
#
# User sensitivity overrides, suggestion-feedback counts/recency, custom
# values/entries, value-change history, and topic rejection rank penalties are
# preserved across re-extraction instead of being reset.
# ---------------------------------------------------------------------------


def _clone(value: Any) -> Any:
    return json.loads(json.dumps(value)) if value is not None else None


def _value_key_text(value: Any) -> str:
    return common.normalize_arabic_search(str(value or ""))


def _sort_entries(entries: list[dict[str, Any]]) -> list[dict[str, Any]]:
    return sorted(
        entries,
        key=lambda entry: (
            common.language_sort_key(str(entry.get("lang") or "")),
            common.topic_sort_key(str(entry.get("topic") or "")),
            str(entry.get("sensitivity") or ""),
            str(entry.get("id") or ""),
        ),
    )


def _normalize_topic_rejections(raw: Any) -> dict[str, Any]:
    result: dict[str, Any] = {}
    if not isinstance(raw, dict):
        return result
    for key, value in raw.items():
        if isinstance(value, dict) and str(key):
            result[str(key)] = _clone(value)
    return result


def _apply_rejection_fields(entry: dict[str, Any], topic_rejections: dict[str, Any]) -> None:
    key = f"{entry.get('lang')}|{entry.get('topic')}"
    record = topic_rejections.get(key)
    if not isinstance(record, dict):
        return
    try:
        count = int(record.get("count") or 0)
    except (TypeError, ValueError):
        count = 0
    if count <= 0:
        return
    lowered = count >= 3
    try:
        penalty = float(record.get("rankPenalty") or 0.0)
    except (TypeError, ValueError):
        penalty = 0.0
    if lowered and penalty <= 0:
        penalty = min(0.75, 0.25 * (count - 2))
    entry["rejectionCount"] = count
    entry["rankPenalty"] = round(penalty, 4) if lowered else 0.0
    entry["rankLowered"] = lowered
    entry["lastRejectedAt"] = str(record.get("lastRejectedAt") or "")


def recalculate_entry(entry: dict[str, Any]) -> None:
    """Recompute aggregate counts/recency/provenance from values_seen."""
    values = [value for value in (entry.get("values_seen") or []) if isinstance(value, dict)]
    total = 0
    aliases = {str(a) for a in (entry.get("recipient_aliases") or []) if isinstance(a, str) and a}
    categories = {
        str(c) for c in (entry.get("recipient_categories") or []) if isinstance(c, str) and c
    }
    sources = {str(s) for s in (entry.get("source_ids") or []) if isinstance(s, str) and s}
    first_used = ""
    last_used = ""
    for value in values:
        try:
            total += int(value.get("count") or 0)
        except (TypeError, ValueError):
            pass
        for alias in value.get("recipient_aliases") or []:
            if isinstance(alias, str) and alias:
                aliases.add(alias)
        for category in value.get("recipient_categories") or []:
            if isinstance(category, str) and category:
                categories.add(category)
        for source in value.get("source_ids") or []:
            if isinstance(source, str) and source:
                sources.add(source)
        first_used = common.iso_min(first_used, str(value.get("first_used") or ""))
        last_used = common.iso_max(last_used, str(value.get("last_used") or ""))
    entry["count"] = total
    entry["recipient_aliases"] = sorted(aliases)
    entry["recipient_categories"] = sorted(categories)
    entry["source_ids"] = sorted(sources)
    if first_used:
        entry["first_used"] = common.iso_min(str(entry.get("first_used") or ""), first_used)
    if last_used:
        entry["last_used"] = common.iso_max(str(entry.get("last_used") or ""), last_used)


def _merge_values(
    fresh_values: list[Any], existing_values: list[Any]
) -> list[dict[str, Any]]:
    existing_by_key = {
        _value_key_text(value.get("value")): value
        for value in existing_values
        if isinstance(value, dict) and str(value.get("value") or "")
    }
    fresh_keys: set[str] = set()
    merged: list[dict[str, Any]] = []
    for raw in fresh_values:
        if not isinstance(raw, dict):
            continue
        item = _clone(raw)
        key = _value_key_text(item.get("value"))
        fresh_keys.add(key)
        old = existing_by_key.get(key)
        if isinstance(old, dict):
            try:
                feedback_count = int(old.get("feedbackCount") or 0)
            except (TypeError, ValueError):
                feedback_count = 0
            if feedback_count > 0:
                item["feedbackCount"] = feedback_count
                item["count"] = int(item.get("count") or 0) + feedback_count
                item["first_used"] = common.iso_min(
                    str(item.get("first_used") or ""), str(old.get("first_used") or "")
                )
                item["last_used"] = common.iso_max(
                    common.iso_max(
                        str(item.get("last_used") or ""), str(old.get("last_used") or "")
                    ),
                    str(old.get("lastFeedbackAt") or ""),
                )
                if old.get("lastFeedbackAt"):
                    item["lastFeedbackAt"] = old.get("lastFeedbackAt")
                for field in ("recipient_aliases", "recipient_categories", "source_ids"):
                    current = [str(v) for v in (item.get(field) or []) if isinstance(v, str)]
                    for extra in old.get(field) or []:
                        if isinstance(extra, str) and extra and extra not in current:
                            current.append(extra)
                    item[field] = sorted(current)
            if old.get("source") in ("custom", "change"):
                item["source"] = old.get("source")
        merged.append(item)
    for raw in existing_values:
        if not isinstance(raw, dict):
            continue
        key = _value_key_text(raw.get("value"))
        if key in fresh_keys or not key:
            continue
        if (
            raw.get("feedbackAdded")
            or raw.get("source") in ("custom", "change")
            or int(raw.get("feedbackCount") or 0) > 0
        ):
            merged.append(_clone(raw))
    return merged


def _merge_occurrences(
    fresh_occurrences: list[Any], existing_occurrences: list[Any]
) -> list[dict[str, Any]]:
    seen: set[tuple[str, str]] = set()
    merged: list[dict[str, Any]] = []
    for raw in fresh_occurrences:
        if not isinstance(raw, dict):
            continue
        item = _clone(raw)
        key = (str(item.get("email_id") or ""), str(item.get("value") or ""))
        seen.add(key)
        merged.append(item)
    for raw in existing_occurrences:
        if not isinstance(raw, dict):
            continue
        item = _clone(raw)
        key = (str(item.get("email_id") or ""), str(item.get("value") or ""))
        if key in seen:
            continue
        is_feedback = str(item.get("email_id") or "").startswith("fb_") or str(
            item.get("source_id") or ""
        ) == "app_feedback"
        if is_feedback:
            merged.append(item)
    merged.sort(
        key=lambda occ: (
            str(occ.get("date") or ""),
            str(occ.get("email_id") or ""),
            str(occ.get("value") or ""),
        )
    )
    return merged


def reconcile_entries(
    fresh_entries: list[dict[str, Any]],
    existing_entries: list[dict[str, Any]],
    *,
    topic_rejections: dict[str, Any] | None = None,
) -> list[dict[str, Any]]:
    existing_by_id = {
        str(entry.get("id")): entry
        for entry in existing_entries
        if isinstance(entry, dict) and entry.get("id")
    }
    fresh_ids = {str(entry.get("id")) for entry in fresh_entries}
    result: list[dict[str, Any]] = []
    for fresh in fresh_entries:
        merged = _clone(fresh)
        old = existing_by_id.get(str(fresh.get("id") or ""))
        if not isinstance(old, dict):
            result.append(merged)
            continue
        old_sens = str(old.get("sensitivity") or "")
        new_sens = str(merged.get("sensitivity") or "")
        if old.get("classSource") == "user" and old_sens != new_sens:
            # Preserve the user's class override (and its placeholder values /
            # migrated facts) exactly across re-extraction.
            result.append(_clone(old))
            continue
        if old.get("classSource"):
            merged["classSource"] = old.get("classSource")
        if old.get("sensitivityHistory"):
            merged["sensitivityHistory"] = _clone(old.get("sensitivityHistory"))
        merged["values_seen"] = _merge_values(
            merged.get("values_seen") or [], old.get("values_seen") or []
        )
        merged["occurrences"] = _merge_occurrences(
            merged.get("occurrences") or [], old.get("occurrences") or []
        )
        for key in ("valueChanges", "change", "origin"):
            if old.get(key):
                merged[key] = _clone(old.get(key))
        if old.get("feedbackCount"):
            merged["feedbackCount"] = int(old.get("feedbackCount") or 0)
        recalculate_entry(merged)
        result.append(merged)
    for old in existing_entries:
        if not isinstance(old, dict):
            continue
        oid = str(old.get("id") or "")
        if oid in fresh_ids or not oid:
            continue
        preserve = (
            oid.startswith("custom_")
            or old.get("classSource") in ("user", "custom")
            or old.get("origin") == "feedback"
            or bool(old.get("feedbackCount"))
        )
        if preserve:
            result.append(_clone(old))
    rejections = topic_rejections or {}
    for entry in result:
        _apply_rejection_fields(entry, rejections)
    return _sort_entries(result)


def reconcile_answer_bank_facts(
    entries: list[dict[str, Any]],
    fresh_facts: dict[str, Any],
    existing_facts: dict[str, Any],
) -> dict[str, Any]:
    old_bank = existing_facts.get("answerBank") if isinstance(existing_facts, dict) else None
    if not isinstance(old_bank, dict):
        old_bank = {}
    result: dict[str, Any] = {}
    for entry in entries:
        if str(entry.get("sensitivity") or "") != MASKED:
            continue
        entry_id = str(entry.get("id") or "")
        if not entry_id:
            continue
        merged: dict[str, Any] = {}
        old_entry = old_bank.get(entry_id)
        if isinstance(old_entry, dict):
            for alias, per_alias in old_entry.items():
                if isinstance(per_alias, dict):
                    merged[str(alias)] = {
                        str(token): _clone(fact)
                        for token, fact in per_alias.items()
                        if isinstance(fact, dict)
                    }
        fresh_entry = fresh_facts.get(entry_id)
        if isinstance(fresh_entry, dict):
            for alias, per_alias in fresh_entry.items():
                if not isinstance(per_alias, dict):
                    continue
                target = merged.setdefault(str(alias), {})
                for token, fact in per_alias.items():
                    if not isinstance(fact, dict):
                        continue
                    previous = target.get(str(token))
                    combined = _clone(fact)
                    if isinstance(previous, dict):
                        if previous.get("source") == "custom" and previous.get("value") != fact.get("value"):
                            continue
                        try:
                            combined["count"] = max(
                                int(fact.get("count") or 0),
                                int(previous.get("count") or 0),
                            )
                        except (TypeError, ValueError):
                            pass
                        combined["firstUsed"] = common.iso_min(
                            str(fact.get("firstUsed") or ""),
                            str(previous.get("firstUsed") or ""),
                        )
                        combined["lastUsed"] = common.iso_max(
                            str(fact.get("lastUsed") or ""),
                            str(previous.get("lastUsed") or ""),
                        )
                    target[str(token)] = combined
        if merged:
            result[entry_id] = merged
    return result


def _merge_facts(existing: Any, answer_bank: dict[str, Any]) -> dict[str, Any]:
    facts: dict[str, Any] = dict(existing) if isinstance(existing, dict) else {}
    if "schema" not in facts:
        facts["schema"] = common.SCHEMA_VERSION
    if answer_bank:
        facts["answerBank"] = answer_bank
    else:
        facts.pop("answerBank", None)
    return facts


def _summary_rows(entries: list[dict[str, Any]]) -> list[dict[str, Any]]:
    return [
        {
            "id": str(entry.get("id") or ""),
            "topic": str(entry.get("topic") or ""),
            "lang": str(entry.get("lang") or ""),
            "count": int(entry.get("count") or 0),
            "sensitivity": str(entry.get("sensitivity") or ""),
        }
        for entry in entries
    ]


def _payload(
    *,
    action: str,
    entries: list[dict[str, Any]],
    generated_at: str,
    updated_at: str,
    never_store_skipped: int,
    extra: dict[str, Any] | None = None,
) -> dict[str, Any]:
    payload: dict[str, Any] = {
        "status": "ok",
        "action": action,
        "schema": common.SCHEMA_VERSION,
        "generatedAt": generated_at,
        "updatedAt": updated_at,
        "counts": _counts_from_entries(entries),
        "neverStoreSkipped": int(never_store_skipped),
        "languages": _state_payload(
            generated_at=generated_at,
            updated_at=updated_at,
            entries=entries,
            never_store_skipped=never_store_skipped,
        )["languages"],
        "summary": _summary_rows(entries),
        "paths": {
            "answerBank": common.ANSWER_BANK_REL,
            "state": common.STATE_REL,
            "facts": common.FACTS_REL,
        },
    }
    if extra:
        payload.update(extra)
    return payload


def extract_workspace(workspace: Path, *, now: str) -> dict[str, Any]:
    if not workspace.is_dir():
        return {"status": "error", "code": "workspace_missing"}
    if not (workspace / common.REDACTED_REL).is_file():
        return {"status": "error", "code": "no_emails"}
    try:
        fresh_entries, fact_candidates, never_store_skipped, _meta = extract_entries(workspace)
    except OSError:
        return {"status": "error", "code": "read_failed"}
    if not fresh_entries:
        # Still write empty state so the UI can show an explicit empty result.
        fresh_entries = []

    existing_entries = common.load_answer_bank(workspace) or []
    existing_state = common.read_json(workspace / common.STATE_REL, {})
    if not isinstance(existing_state, dict):
        existing_state = {}
    existing_facts = common.read_json(workspace / common.FACTS_REL, {})
    if not isinstance(existing_facts, dict):
        existing_facts = {}
    topic_rejections = _normalize_topic_rejections(existing_state.get("topicRejections"))
    entries = reconcile_entries(
        fresh_entries, existing_entries, topic_rejections=topic_rejections
    )

    state = _state_payload(
        generated_at=now,
        updated_at=now,
        entries=entries,
        never_store_skipped=never_store_skipped,
        extra={"topicRejections": topic_rejections},
    )
    reconciled_facts = reconcile_answer_bank_facts(
        entries, fact_candidates, dict(existing_facts)
    )
    facts = _merge_facts(existing_facts, reconciled_facts)
    try:
        common.write_jsonl(workspace / common.ANSWER_BANK_REL, entries)
        common.write_json(workspace / common.STATE_REL, state)
        common.write_json(workspace / common.FACTS_REL, facts)
    except OSError:
        return {"status": "error", "code": "write_failed"}
    return _payload(
        action="extract",
        entries=entries,
        generated_at=now,
        updated_at=now,
        never_store_skipped=never_store_skipped,
    )


# ---------------------------------------------------------------------------
# Sensitivity-class editor
# ---------------------------------------------------------------------------


def _replace_strings(value: Any, replacements: list[tuple[str, str]]) -> Any:
    if isinstance(value, str):
        result = value
        for old, new in replacements:
            if old and old in result:
                result = result.replace(old, new)
        return result
    if isinstance(value, list):
        return [_replace_strings(item, replacements) for item in value]
    if isinstance(value, dict):
        return {
            key: _replace_strings(item, replacements)
            for key, item in value.items()
        }
    return value


def _infer_masked_kind(value: str, placeholder_map: dict[str, Any]) -> str:
    if _PLACEHOLDER_FULL_RE.fullmatch(value):
        return common.placeholder_kind(value, placeholder_map) or "value"
    if common.MONEY_RE.search(value):
        return "amount"
    if common.ABSOLUTE_DATE_RE.search(value):
        return "date"
    if common.BUSINESS_QTY_RE.search(value):
        return "quantity"
    return "value"


def _resolve_real_value(
    value: str, placeholder_map: dict[str, Any]
) -> tuple[str | None, str]:
    if _PLACEHOLDER_FULL_RE.fullmatch(value):
        mapped = placeholder_map.get(value)
        if isinstance(mapped, dict):
            real = mapped.get("real")
            if isinstance(real, str):
                return real, common.placeholder_kind(value, placeholder_map) or "value"
            if isinstance(real, list):
                joined = ", ".join(str(item) for item in real if item)
                if joined:
                    return joined, common.placeholder_kind(value, placeholder_map) or "value"
        return None, common.placeholder_kind(value, placeholder_map) or "value"
    return value, _infer_masked_kind(value, placeholder_map)


def _next_masked_placeholder(used: set[str]) -> str:
    number = 1
    while f"<MASKED_{number}>" in used:
        number += 1
    token = f"<MASKED_{number}>"
    used.add(token)
    return token


def set_class_workspace(
    workspace: Path,
    *,
    entry_id: str,
    sensitivity: str,
    now: str,
) -> dict[str, Any]:
    if not workspace.is_dir():
        return {"status": "error", "code": "workspace_missing"}
    if sensitivity not in common.EDITABLE_SENSITIVITIES:
        return {"status": "error", "code": "invalid_sensitivity"}
    entries = common.load_answer_bank(workspace)
    if entries is None:
        return {"status": "error", "code": "answer_bank_missing"}
    state_path = workspace / common.STATE_REL
    state = common.read_json(state_path, {})
    if not isinstance(state, dict):
        state = {}

    target: dict[str, Any] | None = None
    for entry in entries:
        if str(entry.get("id") or "") == entry_id:
            target = entry
            break
    if target is None:
        return {"status": "error", "code": "unknown_entry"}

    current = str(target.get("sensitivity") or "")
    facts_path = workspace / common.FACTS_REL
    existing_facts = common.read_json(facts_path, {})
    facts: dict[str, Any] = dict(existing_facts) if isinstance(existing_facts, dict) else {}
    if "schema" not in facts:
        facts["schema"] = common.SCHEMA_VERSION
    answer_bank_facts = facts.get("answerBank")
    if not isinstance(answer_bank_facts, dict):
        answer_bank_facts = {}

    migrated = 0
    removed = 0

    if current != sensitivity:
        placeholder_map = common.load_placeholder_map(workspace)
        if current == LOW and sensitivity == MASKED:
            values = [
                value
                for value in (target.get("values_seen") or [])
                if isinstance(value, dict) and str(value.get("value") or "")
            ]
            used_tokens: set[str] = set(common.placeholder_tokens(json.dumps(target, ensure_ascii=False)))
            used_tokens.update(placeholder_map.keys())
            used_tokens.update(answer_bank_facts.get(entry_id, {}).keys() if isinstance(answer_bank_facts.get(entry_id), dict) else [])
            replacements: list[tuple[str, str]] = []
            facts_by_value: list[tuple[str, str, dict[str, Any]]] = []
            for value_entry in values:
                old = str(value_entry.get("value") or "")
                if _PLACEHOLDER_FULL_RE.fullmatch(old):
                    placeholder = old
                else:
                    placeholder = _next_masked_placeholder(used_tokens)
                    replacements.append((old, placeholder))
                facts_by_value.append((old, placeholder, value_entry))
            replacements.sort(key=lambda pair: (-len(pair[0]), pair[0]))
            if replacements:
                target = _replace_strings(target, replacements)
            target["sensitivity"] = MASKED
            target["classSource"] = "user"
            history = target.get("sensitivityHistory")
            if not isinstance(history, list):
                history = []
            history.append({"from": current, "to": MASKED, "at": now})
            target["sensitivityHistory"] = history

            occurrences = target.get("occurrences") or []
            for old, placeholder, value_entry in facts_by_value:
                aliases = [
                    str(item)
                    for item in (value_entry.get("recipient_aliases") or [])
                    if isinstance(item, str) and item
                ]
                if not aliases:
                    for occ in occurrences:
                        if isinstance(occ, dict) and str(occ.get("value") or "") in (old, placeholder):
                            alias = str(occ.get("recipient_alias") or "")
                            if alias and alias not in aliases:
                                aliases.append(alias)
                if not aliases:
                    aliases = [
                        str(item)
                        for item in (target.get("recipient_aliases") or [])
                        if isinstance(item, str) and item
                    ]
                real_value, kind = _resolve_real_value(old, placeholder_map)
                if real_value is None:
                    continue
                for alias in aliases:
                    per_alias = answer_bank_facts.setdefault(entry_id, {}).setdefault(alias, {})
                    per_alias[placeholder] = {
                        "value": real_value,
                        "kind": kind,
                        "count": int(value_entry.get("count") or 1),
                        "firstUsed": str(value_entry.get("first_used") or target.get("first_used") or ""),
                        "lastUsed": str(value_entry.get("last_used") or target.get("last_used") or ""),
                        "source": "class_migration",
                    }
                    migrated += 1
        elif current == MASKED and sensitivity == LOW:
            target_facts = answer_bank_facts.get(entry_id)
            if isinstance(target_facts, dict):
                removed = sum(
                    len(per_alias)
                    for per_alias in target_facts.values()
                    if isinstance(per_alias, dict)
                )
            answer_bank_facts.pop(entry_id, None)
            target["sensitivity"] = LOW
            target["classSource"] = "user"
            history = target.get("sensitivityHistory")
            if not isinstance(history, list):
                history = []
            history.append({"from": current, "to": LOW, "at": now})
            target["sensitivityHistory"] = history
    else:
        target["classSource"] = "user"

    # Replace the matching entry in the list.
    updated_entries: list[dict[str, Any]] = []
    for entry in entries:
        if str(entry.get("id") or "") == entry_id:
            updated_entries.append(target)
        else:
            updated_entries.append(entry)
    updated_entries.sort(key=lambda entry: str(entry.get("id") or ""))

    if answer_bank_facts:
        facts["answerBank"] = answer_bank_facts
    else:
        facts.pop("answerBank", None)

    generated_at = str(state.get("generatedAt") or now)
    never_store_skipped = int(state.get("neverStoreSkipped") or 0)
    new_state = _state_payload(
        generated_at=generated_at,
        updated_at=now,
        entries=updated_entries,
        never_store_skipped=never_store_skipped,
        extra={"topicRejections": _normalize_topic_rejections(state.get("topicRejections"))},
    )
    try:
        common.write_jsonl(workspace / common.ANSWER_BANK_REL, updated_entries)
        common.write_json(state_path, new_state)
        common.write_json(facts_path, facts)
    except OSError:
        return {"status": "error", "code": "write_failed"}

    return _payload(
        action="set-class",
        entries=updated_entries,
        generated_at=generated_at,
        updated_at=now,
        never_store_skipped=never_store_skipped,
        extra={
            "entryId": entry_id,
            "sensitivity": sensitivity,
            "factsMigrated": migrated,
            "factsRemoved": removed,
        },
    )


# ---------------------------------------------------------------------------
# CLI
# ---------------------------------------------------------------------------


def parse_args(argv: list[str] | None) -> dict[str, Any]:
    args = list(sys.argv[1:] if argv is None else argv)
    options: dict[str, Any] = {
        "workspace": None,
        "action": "extract",
        "entry_id": None,
        "sensitivity": None,
        "now": None,
    }
    value_flags = {
        "--workspace": "workspace",
        "--action": "action",
        "--entry-id": "entry_id",
        "--sensitivity": "sensitivity",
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
    if options["action"] not in ("extract", "set-class"):
        raise ValueError("unknown action")
    if options["action"] == "set-class":
        if not options["entry_id"]:
            raise ValueError("entry id required")
        if not options["sensitivity"]:
            raise ValueError("sensitivity required")
    if not options["now"]:
        options["now"] = common.now_iso()
    return options


def main(argv: list[str] | None) -> int:
    options = parse_args(argv)
    workspace = Path(str(options["workspace"]))
    action = str(options["action"])
    now = str(options["now"])
    if action == "extract":
        payload = extract_workspace(workspace, now=now)
    else:
        payload = set_class_workspace(
            workspace,
            entry_id=str(options["entry_id"]),
            sensitivity=str(options["sensitivity"]),
            now=now,
        )
    safe_print(json.dumps(payload, ensure_ascii=False, sort_keys=True))
    return 0 if payload.get("status") == "ok" else 1


if __name__ == "__main__":
    raise SystemExit(run_safely(main))
