"""Shared deterministic helpers for the Stage 3 hybrid index and retrieval.

Search normalization, Reciprocal Rank Fusion, recency weighting, token
estimation, and ``<untrusted_email>`` wrapping all live here so the index
builder, retriever, and tests use exactly the same rules.
"""

from __future__ import annotations

import math
import re
from datetime import datetime, timezone
from typing import Any, Mapping, Sequence

RRF_K = 60
DEFAULT_TOKEN_BUDGET = 2000
DEFAULT_HALF_LIFE_DAYS = 365.25
APPROVED_DRAFT_SOURCE = "approved_draft"
APPROVED_DRAFT_CAP = 0.40
MISSING_DATE_RECENCY = 0.5
CHARS_PER_TOKEN = 4

# Arabic harakat / diacritics (including superscript alef and Quranic marks)
# plus tatweel are stripped for the search column only.
_ARABIC_DIACRITICS_RE = re.compile(r"[\u0610-\u061a\u064b-\u065f\u0670\u06d6-\u06ed]")
_TATWEEL = "\u0640"
_LETTER_FOLD = str.maketrans(
    {
        "\u0623": "\u0627",  # أ -> ا
        "\u0625": "\u0627",  # إ -> ا
        "\u0622": "\u0627",  # آ -> ا
        "\u0671": "\u0627",  # ٱ -> ا
        "\u0649": "\u064a",  # ى -> ي
        "\u0629": "\u0647",  # ة -> ه
    }
)
_WHITESPACE_RE = re.compile(r"\s+")
_SEARCH_TOKEN_RE = re.compile(r"[0-9a-z_]+|[\u0600-\u06ff]+")


def normalize_arabic_search(text: str) -> str:
    """Normalize text for the FTS5 search column.

    Strips Arabic diacritics and tatweel, folds أ/إ/آ (and ٱ) to ا, ى to ي,
    and ة to ه, lowercases Latin text, and collapses whitespace. This is used
    for the keyword search column only; display text keeps its original form.
    """
    if not text:
        return ""
    value = str(text)
    value = _ARABIC_DIACRITICS_RE.sub("", value)
    value = value.replace(_TATWEEL, "")
    value = value.translate(_LETTER_FOLD)
    value = value.lower()
    value = _WHITESPACE_RE.sub(" ", value).strip()
    return value


def search_tokens(normalized_text: str) -> list[str]:
    """Extract unique FTS query tokens from already-normalized text."""
    seen: set[str] = set()
    tokens: list[str] = []
    for token in _SEARCH_TOKEN_RE.findall(normalized_text or ""):
        if token not in seen:
            seen.add(token)
            tokens.append(token)
    return tokens


def parse_timestamp(value: Any) -> datetime | None:
    """Parse an ISO-8601 date/timestamp (or datetime) into aware UTC."""
    if value is None:
        return None
    if isinstance(value, datetime):
        parsed = value
    else:
        text = str(value).strip()
        if not text:
            return None
        if text.endswith(("Z", "z")):
            text = text[:-1] + "+00:00"
        try:
            parsed = datetime.fromisoformat(text)
        except ValueError:
            return None
    if parsed.tzinfo is None:
        parsed = parsed.replace(tzinfo=timezone.utc)
    return parsed.astimezone(timezone.utc)


def recency_weight(
    date_value: Any,
    now: Any,
    half_life_days: float = DEFAULT_HALF_LIFE_DAYS,
) -> float:
    """Exponential recency weight with the given half-life.

    Age is clamped at zero (future dates weigh 1.0). Missing or unparseable
    dates get a neutral 0.5 weight so they neither dominate nor disappear.
    """
    if half_life_days <= 0:
        raise ValueError("half-life must be positive")
    now_dt = parse_timestamp(now)
    if now_dt is None:
        now_dt = datetime.now(timezone.utc)
    date_dt = parse_timestamp(date_value)
    if date_dt is None:
        return MISSING_DATE_RECENCY
    age_days = (now_dt - date_dt).total_seconds() / 86400.0
    if age_days <= 0:
        return 1.0
    return 0.5 ** (age_days / float(half_life_days))


def rrf_fuse(rankings: Sequence[Sequence[str]], k: int = RRF_K) -> dict[str, float]:
    """Reciprocal Rank Fusion: sum of 1 / (k + rank) over ranked id lists."""
    if k <= 0:
        raise ValueError("RRF k must be positive")
    scores: dict[str, float] = {}
    for ranking in rankings:
        seen: set[str] = set()
        for rank, item_id in enumerate(ranking, start=1):
            if item_id in seen:
                continue
            seen.add(item_id)
            scores[item_id] = scores.get(item_id, 0.0) + 1.0 / (k + rank)
    return scores


def order_ids(scores: Mapping[str, float]) -> list[str]:
    """Order ids by score descending, then id ascending for determinism."""
    return sorted(scores.keys(), key=lambda item_id: (-scores[item_id], item_id))


def estimate_tokens(text: str) -> int:
    """Deterministic ~4-characters-per-token estimate for the token budget."""
    if not text:
        return 0
    return max(1, (len(text) + CHARS_PER_TOKEN - 1) // CHARS_PER_TOKEN)


def _safe_id(value: Any) -> str:
    text = str(value or "")
    text = "".join(ch for ch in text if ch not in "\r\n\t" and ord(ch) >= 32)
    return text.replace('"', "&quot;").replace("<", "&lt;").replace(">", "&gt;")


def wrap_exemplar(row: Mapping[str, Any]) -> str:
    """Wrap one redacted exemplar in <untrusted_email id="..."> tags."""
    lines = [f'<untrusted_email id="{_safe_id(row.get("id"))}">']
    subject = str(row.get("subject") or "")
    greeting = str(row.get("greeting") or "")
    body = str(row.get("body") or "")
    signoff = str(row.get("signoff") or "")
    if subject:
        lines.append(f"Subject: {subject}")
    if greeting:
        lines.append(f"Greeting: {greeting}")
    lines.append(f"Body: {body}")
    if signoff:
        lines.append(f"Sign-off: {signoff}")
    lines.append("</untrusted_email>")
    return "\n".join(lines)


def passage_text(row: Mapping[str, Any]) -> str:
    """Text embedded for an exemplar (redacted fields only)."""
    parts = [
        str(row.get("subject") or ""),
        str(row.get("greeting") or ""),
        str(row.get("body") or ""),
        str(row.get("signoff") or ""),
    ]
    return " ".join(part for part in parts if part).strip()


def search_text_for(row: Mapping[str, Any]) -> str:
    """Search-normalized text stored in the FTS5 column."""
    parts = [
        str(row.get("subject") or ""),
        str(row.get("greeting") or ""),
        str(row.get("body") or ""),
        str(row.get("signoff") or ""),
        str(row.get("incoming_text") or ""),
    ]
    return normalize_arabic_search(" ".join(part for part in parts if part))


def approved_cap_allows(selected_count: int, approved_count: int) -> bool:
    """True if adding one more approved_draft stays under the 40% cap."""
    return (approved_count + 1) <= math.floor(
        APPROVED_DRAFT_CAP * (selected_count + 1)
    )
