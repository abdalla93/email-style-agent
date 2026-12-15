"""Shared deterministic helpers for the Stage 4 Answer Bank (ticket 13).

The Answer Bank extracts reusable answers/commitments from redacted Safe Zone
emails, classifies each entry with the fixed sensitivity policy, stores LOW
values in ``profile/answer_bank.jsonl``, keeps MASKED values as placeholders
only, writes MASKED real values from the private mappings to
``data/private/facts.json`` keyed by (entry id, recipient_alias), and drops
NEVER STORE material (IBAN, card numbers, IDs, passwords) entirely.

No helper in this module prints anything. Callers use ``safe_print.run_safely``
and only emit counts/ids/paths/redacted values.
"""

from __future__ import annotations

import hashlib
import json
import re
from datetime import datetime, timedelta, timezone
from pathlib import Path
from typing import Any

from hybrid_common import normalize_arabic_search, parse_timestamp, search_tokens

ANSWER_BANK_REL = "profile/answer_bank.jsonl"
STATE_REL = "profile/answer_bank_state.json"
FACTS_REL = "data/private/facts.json"
PLACEHOLDER_MAP_REL = "data/private/maps/placeholder_map.json"
REDACTED_REL = "data/safe/emails_redacted.jsonl"
HOLD_OUT_REL = "data/safe/holdout_redacted.jsonl"
RECIPIENTS_STATE_REL = "profile/recipients_state.json"

SCHEMA_VERSION = 1

SENSITIVITY_LOW = "LOW"
SENSITIVITY_MASKED = "MASKED"
SENSITIVITY_NEVER_STORE = "NEVER STORE"
EDITABLE_SENSITIVITIES = (SENSITIVITY_LOW, SENSITIVITY_MASKED)

# Fixed sensitivity policy (ORIGINAL_SPEC Stage 4.6).
SENSITIVITY_POLICY = {
    "LOW": [
        "durations",
        "policies",
        "availability habits",
        "standard reasons/phrases",
        "relative dates",
    ],
    "MASKED": [
        "money amounts",
        "absolute dates/deadlines",
        "quantities with business meaning",
        "people/org names",
    ],
    "NEVER STORE": ["IBAN", "card numbers", "IDs", "passwords"],
}

LANGUAGE_ORDER = ("en", "ar", "mixed")
TOPIC_ORDER = (
    "durations",
    "relative_dates",
    "availability",
    "policies",
    "payment_terms",
    "quotes_prices",
    "reasons",
    "commitments",
    "deadlines",
    "quantities",
    "contacts",
)
TOPIC_LABELS = {
    "durations": "Durations",
    "relative_dates": "Relative dates",
    "availability": "Availability habits",
    "policies": "Policies",
    "payment_terms": "Payment terms",
    "quotes_prices": "Quotes / prices",
    "reasons": "Reasons for declining or delaying",
    "commitments": "Standard commitments",
    "deadlines": "Deadlines / absolute dates",
    "quantities": "Business quantities",
    "contacts": "People / organization references",
}
TOPIC_KEYWORDS = {
    "durations": [
        "duration", "durations", "timeline", "time", "takes", "turnaround", "weeks",
        "week", "days", "day", "month", "months", "delivery", "deliver", "how long",
        "مدة", "المدة", "أسابيع", "أسبوع", "أيام", "يوم", "وقت", "تسليم",
    ],
    "relative_dates": [
        "tomorrow", "today", "tonight", "next week", "this week", "relative date",
        "غدا", "غداً", "اليوم", "الأسبوع القادم", "هذا الأسبوع", "نهاية الأسبوع",
    ],
    "availability": [
        "available", "availability", "free", "meeting", "call", "schedule", "office",
        "hours", "morning", "mornings", "afternoon", "evening", "weekday", "weekend",
        "work from home", "remote", "متاح", "متاحة", "أوقات", "موعد", "اجتماع", "صباح",
        "مساء", "من المنزل", "الدوام",
    ],
    "policies": [
        "policy", "policies", "refund", "refunds", "return", "returns", "cancellation",
        "cancel", "warranty", "terms", "allowed", "rule", "rules", "requires", "must",
        "سياسة", "السياسة", "استرجاع", "إلغاء", "شروط", "قواعد", "غير مسموح", "يجب",
    ],
    "payment_terms": [
        "payment", "pay", "paid", "invoice", "invoices", "deposit", "upfront", "installment",
        "installments", "transfer", "receipt", "due", "net", "billing", "سداد", "دفع",
        "فاتورة", "فواتير", "دفعة", "مقدمة", "تقسيط", "تحويل", "إيصال", "مستحق",
    ],
    "quotes_prices": [
        "quote", "quotation", "price", "prices", "pricing", "cost", "rate", "fee", "budget",
        "amount", "offer", "سعر", "أسعار", "عرض سعر", "تكلفة", "ميزانية", "مبلغ", "قيمة",
    ],
    "reasons": [
        "because", "reason", "unfortunately", "delay", "delayed", "postpone", "reschedule",
        "busy", "sick", "travel", "traveling", "unable", "can't", "cannot", "sorry",
        "بسبب", "للأسف", "تأجيل", "تأخر", "مشغول", "سفر", "مرض", "لا أستطيع", "ظروف", "عذر",
    ],
    "commitments": [
        "will", "promise", "commit", "commitment", "send", "share", "deliver", "confirm",
        "provide", "arrange", "follow up", "i'll", "we'll", "سوف", "سأ", "سن", "أعدك",
        "أرسل", "سأرسل", "سأقوم", "التزام", "أؤكد",
    ],
    "deadlines": [
        "deadline", "deadlines", "due", "date", "before", "by", "submit", "absolute date",
        "موعد", "نهائي", "تسليم", "قبل", "بحلول", "تاريخ", "آخر موعد",
    ],
    "quantities": [
        "quantity", "quantities", "units", "percent", "discount", "revisions", "seats",
        "licenses", "minimum", "order", "كمية", "وحدات", "قطع", "نسبة", "خصم", "مراجعات",
    ],
    "contacts": [
        "contact", "person", "team", "manager", "coordinator", "organization", "company",
        "تواصل", "شخص", "فريق", "شركة", "جهة", "منسق",
    ],
}

QUERY_STOPWORDS = {
    "a", "an", "the", "and", "or", "but", "if", "then", "than", "so", "to", "of", "in",
    "on", "at", "by", "for", "from", "with", "about", "as", "is", "are", "was", "were",
    "be", "been", "being", "am", "do", "does", "did", "can", "could", "should", "would",
    "will", "shall", "may", "might", "must", "i", "me", "my", "we", "our", "you", "your",
    "he", "she", "it", "they", "them", "their", "this", "that", "these", "those", "what",
    "when", "where", "who", "how", "why", "which", "please", "hi", "hello", "dear",
    "في", "من", "على", "إلى", "الى", "عن", "مع", "أن", "ان", "ما", "ماذا", "هل", "كيف",
    "متى", "أين", "هذا", "هذه", "ذلك", "التي", "الذي", "و", "أو", "ثم", "يا",
}

# ---------------------------------------------------------------------------
# Placeholder classification
# ---------------------------------------------------------------------------

PLACEHOLDER_RE = re.compile(r"<([A-Z][A-Z0-9_]*?)(?:_(\d+))?>")
_PLACEHOLDER_TOKEN_RE = re.compile(r"<[A-Z][A-Z0-9_]*(?:_\d+)?>")

NEVER_STORE_PLACEHOLDER_PREFIXES = {
    "IBAN",
    "CARD",
    "ID",
    "PASSWORD",
    "PASSCODE",
    "SECRET",
    "TOKEN",
    "OTP",
    "PIN",
}
NEVER_STORE_KINDS = {
    "iban",
    "card",
    "id",
    "password",
    "passcode",
    "secret",
    "token",
    "otp",
    "pin",
}
MASKED_PLACEHOLDER_PREFIXES = {
    "AMOUNT",
    "DATE",
    "PERSON",
    "ORG",
    "EMAIL",
    "PHONE",
    "URL",
    "QUANTITY",
    "MASKED",
}
MASKED_KINDS = {
    "amount",
    "date",
    "person",
    "org",
    "email",
    "phone",
    "url",
    "quantity",
    "masked",
}

# ---------------------------------------------------------------------------
# Raw NEVER STORE / MASKED detectors
# ---------------------------------------------------------------------------

_DIGIT_TRANSLATION = {ord(ch): str(index) for index, ch in enumerate("٠١٢٣٤٥٦٧٨٩")}
_DIGIT_TRANSLATION.update(
    {ord(ch): str(index) for index, ch in enumerate("۰۱۲۳۴۵۶۷۸۹")}
)

_IBAN_CANDIDATE_RE = re.compile(
    r"(?<![A-Za-z0-9])[A-Za-z]{2}\d{2}(?:[ -]?[A-Za-z0-9]{4}){2,7}(?:[ -]?[A-Za-z0-9]{1,4})?(?![A-Za-z0-9])"
)
_CARD_CANDIDATE_RE = re.compile(r"(?<![\d])(?:\d[ -]?){12,18}\d(?!\d)")
_LONG_ID_RE = re.compile(r"(?<![\d])\d{9,14}(?!\d)")

_SECRET_KEYWORD_RE = re.compile(
    r"(?:password|passwd|passcode|\bpwd\b|pass\s*phrase|one[\s-]?time\s+(?:code|password|pin)|"
    r"verification\s+code|\botp\b|api[\s_-]?key|access\s+token|auth(?:entication)?\s+token|"
    r"bearer\s+token|secret\s+key|private\s+key|token\s*[:=]|"
    r"كلمة\s+(?:المرور|السر)|رمز\s+(?:التحقق|الدخول|السري)|المفتاح\s+السري|الرمز\s+السري)",
    re.IGNORECASE,
)
_SECRET_VALUE_RE = re.compile(
    r"(?:sk-[A-Za-z0-9_\-]{8,}|ghp_[A-Za-z0-9]{16,}|gho_[A-Za-z0-9]{16,}|"
    r"github_pat_[A-Za-z0-9_]{20,}|nvapi-[A-Za-z0-9_\-]{10,}|AKIA[0-9A-Z]{16}|"
    r"xox[baprs]-[A-Za-z0-9\-]{10,}|"
    r"eyJ[A-Za-z0-9_\-]{10,}\.[A-Za-z0-9_\-]{10,}\.[A-Za-z0-9_\-]{10,}|"
    r"Bearer\s+[A-Za-z0-9._\-]{10,}|-----BEGIN [A-Z ]*PRIVATE KEY-----)"
)

_CUR_SYMBOL = r"[$€£¥₹﷼]"
_CUR_WORD = (
    r"(?:EGP|USD|EUR|GBP|SAR|AED|KWD|QAR|OMR|BHD|JOD|ILS|TRY|CAD|AUD|CHF|INR|JPY|CNY|RUB|"
    r"MAD|TND|DZD|LBP|IQD|SYP|ج\.?\s?م\.?|جنيه(?:ًا|اً|ات)?|ريال(?:ات)?|دولار(?:ات)?|"
    r"درهم(?:ات)?|دينار(?:ات)?|ليرة|يورو|ر\.?\s?س\.?|د\.?\s?إ\.?)"
)
_NUMBER = r"\d+(?:[,٬]\d{3})*(?:[.٫]\d+)?"
_MULT = r"(?:\s*(?:k|m|mn|bn|billion|million|thousand|ألف|آلاف|مليون|مليار))?"
MONEY_RE = re.compile(
    rf"(?:(?<![\w])(?:{_CUR_WORD})\s*{_NUMBER}{_MULT}(?![\w])|"
    rf"(?<![\w]){_CUR_SYMBOL}\s*{_NUMBER}{_MULT}(?![\w])|"
    rf"(?<![\w\d.]){_NUMBER}{_MULT}\s*(?:{_CUR_SYMBOL}|{_CUR_WORD})(?![\w]))",
    re.IGNORECASE,
)

_EN_MONTH = (
    r"(?:January|February|March|April|May|June|July|August|September|October|November|December|"
    r"Sept\.?|Jan\.?|Feb\.?|Mar\.?|Apr\.?|Jun\.?|Jul\.?|Aug\.?|Sep\.?|Oct\.?|Nov\.?|Dec\.?)"
)
_AR_MONTH = (
    r"(?:كانون\s+الثاني|كانون\s+الأول|تشرين\s+الثاني|تشرين\s+الأول|"
    r"يناير|فبراير|مارس|أبريل|ابريل|مايو|يونيو|يوليو|أغسطس|اغسطس|سبتمبر|أكتوبر|اكتوبر|نوفمبر|ديسمبر)"
)
ABSOLUTE_DATE_RE = re.compile(
    rf"(?:(?<!\d)\d{{4}}-\d{{2}}-\d{{2}}(?!\d)|"
    rf"(?<![\d/])\d{{1,2}}/\d{{1,2}}/\d{{2,4}}(?![\d/])|"
    rf"(?<![\w])\d{{1,2}}\s+(?:{_EN_MONTH}|{_AR_MONTH})(?:\s+\d{{2,4}})?(?![\w])|"
    rf"(?<![\w])(?:{_EN_MONTH})\s+\d{{1,2}}(?:,?\s+\d{{2,4}})?(?![\w])|"
    rf"(?<![\w])(?:{_AR_MONTH})\s+\d{{1,2}}(?![\w]))",
    re.IGNORECASE,
)

BUSINESS_QTY_RE = re.compile(
    r"(?:(?<![\w.])\d+(?:[.,]\d+)?\s*(?:%|٪|percent|units?|pieces?|items?|seats?|"
    r"licen[cs]es?|users?|revisions?|rounds?|pages?|deliverables?|milestones?)(?![\w])|"
    r"\bnet\s*\d+\b|"
    r"\b\d+\s+(?:hours?|days?)\s+of\s+(?:work|support|service)\b|"
    r"(?<![\w])\d+(?:[.,]\d+)?\s*(?:وحدات|قطع|مراجعات|مستخدمين|مقاعد|أيام\s+عمل|ساعات\s+عمل))",
    re.IGNORECASE,
)


def ascii_digits(text: str) -> str:
    return (text or "").translate(_DIGIT_TRANSLATION)


def iban_valid(value: str) -> bool:
    cleaned = re.sub(r"[\s\-]", "", ascii_digits(str(value))).upper()
    if not re.fullmatch(r"[A-Z]{2}\d{2}[A-Z0-9]{11,30}", cleaned):
        return False
    if not 15 <= len(cleaned) <= 34:
        return False
    rearranged = cleaned[4:] + cleaned[:4]
    try:
        numeric = "".join(
            str(ord(char) - 55) if char.isalpha() else char for char in rearranged
        )
        return int(numeric) % 97 == 1
    except ValueError:
        return False


def luhn_valid(number: str) -> bool:
    digits = [int(char) for char in ascii_digits(str(number)) if char.isdigit()]
    if len(digits) < 12:
        return False
    total = 0
    for index, digit in enumerate(reversed(digits)):
        if index % 2 == 1:
            digit *= 2
            if digit > 9:
                digit -= 9
        total += digit
    return total % 10 == 0


def has_secret_text(text: str) -> bool:
    if not text:
        return False
    return bool(_SECRET_KEYWORD_RE.search(text) or _SECRET_VALUE_RE.search(text))


# ---------------------------------------------------------------------------
# Files / JSON helpers
# ---------------------------------------------------------------------------


def now_iso() -> str:
    return datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")


def read_json(path: Path, default: Any = None) -> Any:
    if not path.is_file():
        return default
    try:
        return json.loads(path.read_text(encoding="utf-8-sig"))
    except (OSError, ValueError):
        return default


def write_json(path: Path, payload: Any) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    temp = path.with_suffix(path.suffix + ".tmp")
    temp.write_text(
        json.dumps(payload, ensure_ascii=False, indent=2, sort_keys=True) + "\n",
        encoding="utf-8",
    )
    temp.replace(path)


def write_jsonl(path: Path, rows: list[dict[str, Any]]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    temp = path.with_suffix(path.suffix + ".tmp")
    with temp.open("w", encoding="utf-8", newline="\n") as handle:
        for row in rows:
            handle.write(json.dumps(row, ensure_ascii=False, sort_keys=True) + "\n")
    temp.replace(path)


def write_text(path: Path, content: str) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(content, encoding="utf-8", newline="\n")


def load_placeholder_map(workspace: Path) -> dict[str, Any]:
    """Load private placeholder mappings locally; never return/print them."""
    payload = read_json(workspace / PLACEHOLDER_MAP_REL, {})
    if not isinstance(payload, dict):
        return {}
    placeholders = payload.get("placeholders")
    if not isinstance(placeholders, dict):
        return {}
    result: dict[str, Any] = {}
    for token, entry in placeholders.items():
        if isinstance(token, str) and isinstance(entry, dict):
            result[token] = entry
    return result


def load_redacted_records(workspace: Path) -> list[dict[str, Any]] | None:
    path = workspace / REDACTED_REL
    if not path.is_file():
        return None
    try:
        text = path.read_text(encoding="utf-8")
    except OSError:
        return None
    records: list[dict[str, Any]] = []
    for line in text.splitlines():
        if not line.strip():
            continue
        try:
            value = json.loads(line)
        except ValueError:
            continue
        if isinstance(value, dict):
            records.append(value)
    return records


def load_answer_bank(workspace: Path) -> list[dict[str, Any]] | None:
    path = workspace / ANSWER_BANK_REL
    if not path.is_file():
        return None
    try:
        text = path.read_text(encoding="utf-8")
    except OSError:
        return None
    entries: list[dict[str, Any]] = []
    for line in text.splitlines():
        if not line.strip():
            continue
        try:
            value = json.loads(line)
        except ValueError:
            continue
        if isinstance(value, dict) and isinstance(value.get("id"), str):
            entries.append(value)
    return entries


def load_category_map(workspace: Path) -> dict[str, str]:
    state = read_json(workspace / RECIPIENTS_STATE_REL, {})
    if not isinstance(state, dict):
        return {}
    aliases = state.get("aliases")
    if not isinstance(aliases, dict):
        return {}
    mapping: dict[str, str] = {}
    for alias, entry in aliases.items():
        if isinstance(alias, str) and isinstance(entry, dict):
            category = entry.get("category")
            if isinstance(category, str) and category.strip():
                mapping[alias.strip()] = category.strip()
    return mapping


def normalize_language(value: Any) -> str:
    text = str(value or "").strip().lower()
    if text in ("en", "ar", "mixed"):
        return text
    return "mixed"


def language_sort_key(language: str) -> tuple[int, str]:
    if language in LANGUAGE_ORDER:
        return (LANGUAGE_ORDER.index(language), language)
    return (len(LANGUAGE_ORDER), language)


def topic_sort_key(topic: str) -> tuple[int, str]:
    if topic in TOPIC_ORDER:
        return (TOPIC_ORDER.index(topic), topic)
    return (len(TOPIC_ORDER), topic)


# ---------------------------------------------------------------------------
# Placeholder helpers
# ---------------------------------------------------------------------------


def placeholder_tokens(text: str) -> list[str]:
    return _PLACEHOLDER_TOKEN_RE.findall(text or "")


def placeholder_prefix(token: str) -> str:
    match = PLACEHOLDER_RE.fullmatch(token.strip())
    if not match:
        inner = token.strip().strip("<>")
        return inner.split("_", 1)[0].upper()
    return match.group(1).upper()


def placeholder_kind(token: str, placeholder_map: dict[str, Any] | None = None) -> str:
    if placeholder_map:
        entry = placeholder_map.get(token)
        if isinstance(entry, dict):
            kind = str(entry.get("kind") or "").strip().lower()
            if kind:
                return kind
    return placeholder_prefix(token).lower()


def is_never_store_token(token: str, placeholder_map: dict[str, Any] | None = None) -> bool:
    if placeholder_prefix(token) in NEVER_STORE_PLACEHOLDER_PREFIXES:
        return True
    return placeholder_kind(token, placeholder_map) in NEVER_STORE_KINDS


def is_masked_token(token: str, placeholder_map: dict[str, Any] | None = None) -> bool:
    if placeholder_prefix(token) in MASKED_PLACEHOLDER_PREFIXES:
        return True
    return placeholder_kind(token, placeholder_map) in MASKED_KINDS


def raw_never_store_spans(text: str) -> list[tuple[int, int, str]]:
    """Return non-overlapping NEVER STORE spans found in raw text."""
    if not text:
        return []
    if has_secret_text(text):
        return [(0, len(text), "secret")]
    normalized = ascii_digits(text)
    spans: list[tuple[int, int, str]] = []
    for match in _IBAN_CANDIDATE_RE.finditer(normalized):
        if iban_valid(text[match.start() : match.end()]):
            spans.append((match.start(), match.end(), "iban"))
    for match in _CARD_CANDIDATE_RE.finditer(normalized):
        if luhn_valid(text[match.start() : match.end()]):
            spans.append((match.start(), match.end(), "card"))
    for match in _LONG_ID_RE.finditer(normalized):
        spans.append((match.start(), match.end(), "id"))
    spans.sort(key=lambda item: (item[0], -(item[1] - item[0])))
    result: list[tuple[int, int, str]] = []
    cursor = -1
    for start, end, kind in spans:
        if start < cursor:
            continue
        result.append((start, end, kind))
        cursor = end
    return result


def clause_has_never_store(clause: str, placeholder_map: dict[str, Any]) -> bool:
    if has_secret_text(clause):
        return True
    for token in placeholder_tokens(clause):
        if is_never_store_token(token, placeholder_map):
            return True
    if _IBAN_CANDIDATE_RE.search(ascii_digits(clause)):
        for match in _IBAN_CANDIDATE_RE.finditer(ascii_digits(clause)):
            if iban_valid(clause[match.start() : match.end()]):
                return True
    if _CARD_CANDIDATE_RE.search(ascii_digits(clause)):
        for match in _CARD_CANDIDATE_RE.finditer(ascii_digits(clause)):
            if luhn_valid(clause[match.start() : match.end()]):
                return True
    if _LONG_ID_RE.search(ascii_digits(clause)):
        return True
    return False


def raw_masked_spans(text: str) -> list[tuple[int, int, str, str]]:
    """Return non-overlapping raw MASKED spans (kind, raw text)."""
    if not text:
        return []
    spans: list[tuple[int, int, str]] = []
    for match in MONEY_RE.finditer(text):
        spans.append((match.start(), match.end(), "AMOUNT"))
    for match in ABSOLUTE_DATE_RE.finditer(text):
        spans.append((match.start(), match.end(), "DATE"))
    for match in BUSINESS_QTY_RE.finditer(text):
        spans.append((match.start(), match.end(), "QUANTITY"))
    spans.sort(key=lambda item: (item[0], -(item[1] - item[0])))
    result: list[tuple[int, int, str, str]] = []
    cursor = -1
    for start, end, prefix in spans:
        if start < cursor:
            continue
        raw = text[start:end].strip()
        if not raw:
            continue
        result.append((start, end, prefix, raw))
        cursor = end
    return result


def masked_tokens_in(clause: str, placeholder_map: dict[str, Any]) -> list[str]:
    result: list[str] = []
    for token in placeholder_tokens(clause):
        if token == "<ME>":
            continue
        if is_masked_token(token, placeholder_map) and token not in result:
            result.append(token)
    return result


# ---------------------------------------------------------------------------
# Date helpers
# ---------------------------------------------------------------------------


def iso_min(a: str, b: str) -> str:
    if not a:
        return b
    if not b:
        return a
    pa, pb = parse_timestamp(a), parse_timestamp(b)
    if pa is None or pb is None:
        return a if a <= b else b
    return a if pa <= pb else b


def iso_max(a: str, b: str) -> str:
    if not a:
        return b
    if not b:
        return a
    pa, pb = parse_timestamp(a), parse_timestamp(b)
    if pa is None or pb is None:
        return a if a >= b else b
    return a if pa >= pb else b


def is_outdated(last_used: Any, now: Any, days: float = 365.25) -> bool:
    last_dt = parse_timestamp(last_used)
    now_dt = parse_timestamp(now)
    if last_dt is None or now_dt is None:
        return False
    return (now_dt - last_dt) > timedelta(days=days)


def entry_id_for(lang: str, topic: str, sensitivity: str, pattern: str) -> str:
    digest = hashlib.sha256(
        f"{lang}|{topic}|{sensitivity}|{pattern}".encode("utf-8")
    ).hexdigest()[:10]
    safe_topic = re.sub(r"[^a-z_]", "_", topic.lower())[:24] or "topic"
    safe_lang = re.sub(r"[^a-z]", "_", lang.lower())[:8] or "xx"
    return f"ans_{safe_lang}_{safe_topic}_{digest}"


# ---------------------------------------------------------------------------
# Query relevance + provenance helpers (suggest.py / history.py)
# ---------------------------------------------------------------------------


def query_tokens(query: str) -> list[str]:
    normalized = normalize_arabic_search(query)
    tokens: list[str] = []
    for token in search_tokens(normalized):
        if token in QUERY_STOPWORDS:
            continue
        if len(token) <= 1:
            continue
        if token not in tokens:
            tokens.append(token)
    return tokens


def entry_search_text(entry: dict[str, Any]) -> str:
    topic = str(entry.get("topic") or "")
    parts: list[str] = [topic]
    parts.extend(TOPIC_KEYWORDS.get(topic, []))
    parts.append(str(entry.get("answer_pattern") or ""))
    if str(entry.get("sensitivity") or "") == SENSITIVITY_LOW:
        for value in entry.get("values_seen") or []:
            if isinstance(value, dict):
                parts.append(str(value.get("value") or ""))
    return normalize_arabic_search(" ".join(parts))


def relevance_score(entry: dict[str, Any], query: str) -> float:
    tokens = query_tokens(query)
    if not tokens:
        return 0.0
    doc_text = entry_search_text(entry)
    doc_tokens = set(search_tokens(doc_text))
    score = 0.0
    for token in tokens:
        if token in doc_tokens:
            score += 1.0
        elif len(token) >= 4 and token in doc_text:
            score += 0.75
        elif any(doc_token.startswith(token) or token.startswith(doc_token) for doc_token in doc_tokens if len(doc_token) >= 3):
            score += 0.5
    normalized_query = normalize_arabic_search(query)
    topic = str(entry.get("topic") or "")
    for keyword in TOPIC_KEYWORDS.get(topic, []):
        normalized_keyword = normalize_arabic_search(keyword)
        if normalized_keyword and len(normalized_keyword) >= 3 and normalized_keyword in normalized_query:
            score += 0.25
    return round(score, 4)


def safe_public_entry(entry: dict[str, Any]) -> dict[str, Any]:
    """Clone only Safe Zone fields (never reads private facts)."""
    return {
        "id": str(entry.get("id") or ""),
        "topic": str(entry.get("topic") or ""),
        "lang": str(entry.get("lang") or ""),
        "answer_pattern": str(entry.get("answer_pattern") or ""),
        "sensitivity": str(entry.get("sensitivity") or ""),
    }


def fact_kind_for_placeholder(token: str, placeholder_map: dict[str, Any]) -> str:
    return placeholder_kind(token, placeholder_map) or "value"


# ---------------------------------------------------------------------------
# Draft Request undetermined-fact helpers (ticket 15)
# ---------------------------------------------------------------------------

_BRACKET_PLACEHOLDER_RE = re.compile(r"\[([A-Z][A-Z0-9_]*(?:_\d+)?)\]")
_DURATION_EN_RE = re.compile(
    r"(?<![\w])(?:\d+(?:\.\d+)?|one|two|three|four|five|six|seven|eight|nine|ten|a|an|"
    r"couple(?:\s+of)?|few)(?:\s+|-)(?:business\s+)?"
    r"(?:minutes?|hours?|days?|weeks?|months?|years?)(?![\w])",
    re.IGNORECASE,
)
_DURATION_AR_RE = re.compile(
    r"(?<![\w])(?:\d+\s*(?:يوم|أيام|ايام|أسبوع|أسابيع|اسبوع|اسابيع|شهر|أشهر|اشهر|"
    r"سنة|سنوات|عام|أعوام|اعوام|ساعة|ساعات|دقيقة|دقائق)|"
    r"أسبوعين|اسبوعين|يومين|شهرين|سنتين|عامين|ساعتين|دقيقتين)"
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
_EN_NUMBER_WORDS = {
    "one": 1,
    "two": 2,
    "three": 3,
    "four": 4,
    "five": 5,
    "six": 6,
    "seven": 7,
    "eight": 8,
    "nine": 9,
    "ten": 10,
    "a": 1,
    "an": 1,
    "couple": 2,
    "couple of": 2,
    "few": 3,
}
_AR_DUAL_DURATIONS = {
    "أسبوعين": "2 week",
    "اسبوعين": "2 week",
    "يومين": "2 day",
    "شهرين": "2 month",
    "سنتين": "2 year",
    "عامين": "2 year",
    "ساعتين": "2 hour",
    "دقيقتين": "2 minute",
}
_AR_DURATION_UNITS = {
    "يوم": "day",
    "أيام": "day",
    "ايام": "day",
    "أسبوع": "week",
    "أسابيع": "week",
    "اسبوع": "week",
    "اسابيع": "week",
    "شهر": "month",
    "أشهر": "month",
    "اشهر": "month",
    "سنة": "year",
    "سنوات": "year",
    "عام": "year",
    "أعوام": "year",
    "اعوام": "year",
    "ساعة": "hour",
    "ساعات": "hour",
    "دقيقة": "minute",
    "دقائق": "minute",
}
PLACEHOLDER_FACT_KINDS = {
    "AMOUNT": "amount",
    "DATE": "date",
    "QUANTITY": "quantity",
    "DURATION": "duration",
    "RELATIVE_DATE": "relative_date",
    "PERSON": "contact",
    "ORG": "contact",
    "EMAIL": "contact",
    "PHONE": "contact",
    "URL": "contact",
}
TOPIC_FACT_KINDS = {
    "durations": ("duration",),
    "relative_dates": ("relative_date",),
    "deadlines": ("date",),
    "quotes_prices": ("amount",),
    "payment_terms": ("amount", "quantity"),
    "quantities": ("quantity",),
    "contacts": ("contact",),
}


def canonical_durations(text: str) -> set[str]:
    """Canonical ``<number> <unit>`` forms for every duration phrase in text."""
    source = ascii_digits(str(text or ""))
    values: set[str] = set()
    for match in _DURATION_EN_RE.finditer(source):
        found = " ".join(match.group(0).lower().split())
        parsed = re.match(
            r"(.+?)(?:\s+|-)(?:business\s+)?"
            r"(minutes?|hours?|days?|weeks?|months?|years?)",
            found,
        )
        if not parsed:
            continue
        raw_number = parsed.group(1).strip()
        unit = parsed.group(2).rstrip("s")
        if re.fullmatch(r"\d+(?:\.\d+)?", raw_number):
            number = raw_number
        else:
            number = str(_EN_NUMBER_WORDS.get(raw_number, raw_number))
        values.add(f"{ascii_digits(number)} {unit}")
    for dual, canonical in _AR_DUAL_DURATIONS.items():
        if dual in source:
            values.add(canonical)
    for match in re.finditer(
        r"(\d+)\s*(يوم|أيام|ايام|أسبوع|أسابيع|اسبوع|اسابيع|شهر|أشهر|اشهر|"
        r"سنة|سنوات|عام|أعوام|اعوام|ساعة|ساعات|دقيقة|دقائق)",
        source,
    ):
        unit = _AR_DURATION_UNITS.get(match.group(2), match.group(2))
        values.add(f"{int(match.group(1))} {unit}")
    return values


def request_fact_kinds(text: str) -> dict[str, Any]:
    """Concrete fact kinds already present in a Draft Request/context."""
    source = str(text or "")
    ascii_text = ascii_digits(source)
    kinds: dict[str, Any] = {
        "amount": False,
        "date": False,
        "quantity": False,
        "duration": False,
        "relative_date": False,
        "contact": False,
        "tokens": [],
    }
    tokens = kinds["tokens"]
    for token in _PLACEHOLDER_TOKEN_RE.findall(source):
        if token not in tokens:
            tokens.append(token)
    for inner in _BRACKET_PLACEHOLDER_RE.findall(source):
        token = f"[{inner}]"
        if token not in tokens:
            tokens.append(token)
    for token in tokens:
        prefix = token.strip("<>[]").split("_", 1)[0].upper()
        kind = PLACEHOLDER_FACT_KINDS.get(prefix, "")
        if kind == "contact":
            kinds["contact"] = True
        elif kind in ("amount", "date", "quantity", "duration", "relative_date"):
            kinds[kind] = True
    for _start, _end, prefix, _raw in raw_masked_spans(source):
        if prefix == "AMOUNT":
            kinds["amount"] = True
        elif prefix == "DATE":
            kinds["date"] = True
        elif prefix == "QUANTITY":
            kinds["quantity"] = True
    if _DURATION_EN_RE.search(ascii_text) or _DURATION_AR_RE.search(ascii_text):
        kinds["duration"] = True
    if _RELATIVE_EN_RE.search(ascii_text) or _RELATIVE_AR_RE.search(ascii_text):
        kinds["relative_date"] = True
    return kinds


def _placeholder_value_kind(value: str) -> str:
    text = value.strip()
    if _PLACEHOLDER_TOKEN_RE.fullmatch(text):
        inner = text[1:-1]
    else:
        match = _BRACKET_PLACEHOLDER_RE.fullmatch(text)
        if not match:
            return ""
        inner = match.group(1)
    prefix = inner.split("_", 1)[0].upper()
    return PLACEHOLDER_FACT_KINDS.get(prefix, "")


_VALUE_STOPWORDS = {
    "our", "the", "is", "are", "was", "were", "be", "a", "an", "and", "or",
    "to", "of", "in", "on", "at", "for", "from", "with", "about", "as", "this",
    "that", "these", "those", "we", "i", "you", "it", "they", "them", "their",
    "after", "before", "please", "will", "would", "can", "could", "should",
    "في", "من", "على", "إلى", "الى", "عن", "مع", "أن", "ان", "هذا", "هذه",
    "و", "أو", "ثم", "التي", "الذي",
}


def _value_content_tokens(text: str) -> list[str]:
    without_placeholders = _PLACEHOLDER_TOKEN_RE.sub(" ", str(text or ""))
    without_brackets = _BRACKET_PLACEHOLDER_RE.sub(" ", without_placeholders)
    normalized = normalize_arabic_search(without_brackets)
    tokens = re.findall(r"[a-z0-9\u0600-\u06ff]+", normalized)
    return [token for token in tokens if token not in _VALUE_STOPWORDS]


def value_determined_by_request(
    value: str,
    request: str,
    request_kinds: dict[str, Any],
) -> bool:
    """True when the request already states this specific value/fact."""
    raw_value = str(value or "").strip()
    if not raw_value:
        return True
    request_text = str(request or "")
    tokens = request_kinds.get("tokens") or []
    if raw_value in tokens:
        return True
    placeholder_kind_name = _placeholder_value_kind(raw_value)
    if placeholder_kind_name:
        return bool(request_kinds.get(placeholder_kind_name))
    normalized_value = normalize_arabic_search(raw_value)
    normalized_request = normalize_arabic_search(request_text)
    if normalized_value and normalized_value in normalized_request:
        return True
    value_durations = canonical_durations(raw_value)
    if value_durations and value_durations & canonical_durations(request_text):
        return True
    value_tokens = _value_content_tokens(raw_value)
    if value_tokens:
        request_tokens = set(_value_content_tokens(request_text))
        if request_tokens:
            matched = sum(1 for token in value_tokens if token in request_tokens)
            if matched / len(value_tokens) >= 0.6:
                return True
    return False


def filter_suggestion_values_for_request(
    suggestion: dict[str, Any],
    request: str,
    request_kinds: dict[str, Any],
) -> list[dict[str, Any]]:
    """Drop suggestion values already determined by the Draft Request."""
    text = str(request or "").strip()
    values = [
        value
        for value in (suggestion.get("values") or [])
        if isinstance(value, dict)
    ]
    if not text:
        return values
    topic = str(suggestion.get("topic") or "")
    sensitivity = str(suggestion.get("sensitivity") or "")
    kinds = TOPIC_FACT_KINDS.get(topic, ())
    if sensitivity == SENSITIVITY_MASKED and any(
        request_kinds.get(kind) for kind in kinds
    ):
        return []
    if sensitivity == SENSITIVITY_LOW and topic in (
        "durations",
        "relative_dates",
        "deadlines",
    ):
        if any(request_kinds.get(kind) for kind in kinds):
            return []
    return [
        value
        for value in values
        if not value_determined_by_request(
            str(value.get("value") or ""), text, request_kinds
        )
    ]
