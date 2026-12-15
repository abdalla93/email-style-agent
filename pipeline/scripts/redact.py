"""Stage 2 local redaction: raw parsed records -> Safe Zone redacted records.

Reads ``data/private/parsed_raw.jsonl`` and the identity harvest from
``data/private/maps/``, replaces identifiers with numbered thread-consistent
placeholders, strips secret sentences, writes mappings ONLY under
``data/private/maps/`` and unknown-name candidates ONLY under
``data/private/review/``, and writes redacted records to
``data/safe/emails_redacted.jsonl``.

Usage:
    python scripts/redact.py --workspace <dir>
"""

from __future__ import annotations

import json
import re
import sys
from collections import defaultdict
from dataclasses import dataclass
from pathlib import Path
from typing import Any, Callable

SCRIPTS_DIR = Path(__file__).resolve().parent
if str(SCRIPTS_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPTS_DIR))

from safe_print import run_safely, safe_print  # noqa: E402

PARSED_RAW_REL = "data/private/parsed_raw.jsonl"
REDACTED_REL = "data/safe/emails_redacted.jsonl"
MAPS_DIR_REL = "data/private/maps"
IDENTITY_SOURCES_REL = "data/private/maps/identity_sources.json"
NAMES_REL = "data/private/maps/names.txt"
MY_NAMES_REL = "data/private/maps/my_names.txt"
PLACEHOLDER_MAP_REL = "data/private/maps/placeholder_map.json"
CANDIDATES_REL = "data/private/review/unredacted_candidates.txt"
REDACT_STATS_REL = "data/private/redact_stats.json"
SETUP_STATE_REL = "profile/setup_state.json"

TEXT_FIELDS = ("subject", "greeting", "body", "signoff", "incoming_text")
PLACEHOLDER_TOKEN_RE = re.compile(r"<[A-Z][A-Z0-9_]*(?:_\d+)?>")

# ---------------------------------------------------------------------------
# Digit normalization / validators
# ---------------------------------------------------------------------------

_DIGIT_TRANSLATION = {ord(ch): str(index) for index, ch in enumerate("٠١٢٣٤٥٦٧٨٩")}
_DIGIT_TRANSLATION.update(
    {ord(ch): str(index) for index, ch in enumerate("۰۱۲۳۴۵۶۷۸۹")}
)
_DETECTION_TRANSLATION = dict(_DIGIT_TRANSLATION)
# Fold Persian letter variants for detection only (same string length, so
# match spans map 1:1 back onto the original text).
_DETECTION_TRANSLATION.update({ord("ی"): "ي", ord("ک"): "ك", ord("ى"): "ي"})


def ascii_digits(text: str) -> str:
    """Translate Arabic-Indic and Persian digits to ASCII for detection only."""
    if not text:
        return ""
    return text.translate(_DIGIT_TRANSLATION)


def normalize_for_detection(text: str) -> str:
    if not text:
        return ""
    return text.translate(_DETECTION_TRANSLATION)


def normalize_digits_for_detection(text: str) -> str:
    return normalize_for_detection(text)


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


def _canonical_phone_digits(real: str) -> str:
    digits = "".join(char for char in ascii_digits(real) if char.isdigit())
    if digits.startswith("00"):
        digits = digits[2:]
    if re.fullmatch(r"01[0125]\d{8}", digits):
        digits = "20" + digits[1:]
    return digits


# ---------------------------------------------------------------------------
# Secret sentence removal
# ---------------------------------------------------------------------------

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
    r"Bearer\s+[A-Za-z0-9._\-]{10,}|-----BEGIN [A-Z ]*PRIVATE KEY-----)",
)
_SENTENCE_SPLIT_RE = re.compile(r"(?:[.!?؟。]+[\"'”’)]*)(?=\s|$)|\n+")


def has_secret(text: str) -> bool:
    if not text:
        return False
    return bool(_SECRET_KEYWORD_RE.search(text) or _SECRET_VALUE_RE.search(text))


def remove_secret_sentences(text: str) -> str:
    if not text or not (_SECRET_KEYWORD_RE.search(text) or _SECRET_VALUE_RE.search(text)):
        return text
    chunks: list[str] = []
    start = 0
    for match in _SENTENCE_SPLIT_RE.finditer(text):
        end = match.end()
        chunks.append(text[start:end])
        start = end
    if start < len(text):
        chunks.append(text[start:])
    kept: list[str] = []
    for chunk in chunks:
        if chunk.strip() and has_secret(chunk):
            continue
        kept.append(chunk)
    result = "".join(kept)
    result = re.sub(r"[ \t]{2,}", " ", result)
    result = re.sub(r"[ \t]+\n", "\n", result)
    result = re.sub(r"\n[ \t]+", "\n", result)
    result = re.sub(r"\n{3,}", "\n\n", result)
    return result.strip()


# ---------------------------------------------------------------------------
# Detection patterns
# ---------------------------------------------------------------------------

_EMAIL_RE = re.compile(
    r"(?<![\w.+\-])[A-Za-z0-9._%+\-]+@[A-Za-z0-9\-]+(?:\.[A-Za-z0-9\-]+)+"
)

_IBAN_CANDIDATE_RE = re.compile(
    r"(?<![A-Za-z0-9])[A-Za-z]{2}\d{2}(?:[ -]?[A-Za-z0-9]{4}){2,7}(?:[ -]?[A-Za-z0-9]{1,4})?(?![A-Za-z0-9])"
)

_CARD_CANDIDATE_RE = re.compile(r"(?<![\d])(?:\d[ -]?){12,18}\d(?!\d)")

_PHONE_PATTERNS: list[tuple[str, re.Pattern[str]]] = [
    (
        "intl",
        re.compile(r"(?<![\w])(?:\+|00)\d{1,3}(?:[ \t.\-()]*\d){6,13}(?!\d)"),
    ),
    (
        "eg_mobile",
        re.compile(r"(?<![\d])\(?01[0125]\)?(?:[ \t.\-]?\d){8}(?!\d)"),
    ),
    (
        "local",
        re.compile(r"(?<![\d])0\d{1,3}(?:[ \t.\-]\d{2,4}){2,4}(?!\d)"),
    ),
]

_URL_RE = re.compile(
    r"(?i)(?:\b(?:https?://|ftp://|www\.)[^\s<>\"'()\[\]{}]+|"
    r"\b(?:[a-z0-9\-]+\.)+(?:com|org|net|io|gov|eg|ae|sa|co|uk|de|fr|edu|info|me|app|dev|ai)"
    r"(?:/[^\s<>\"'()\[\]{}]*)?)"
)

_CUR_SYMBOL = r"[$€£¥₹﷼]"
_CUR_WORD = (
    r"(?:EGP|USD|EUR|GBP|SAR|AED|KWD|QAR|OMR|BHD|JOD|ILS|TRY|CAD|AUD|CHF|INR|JPY|CNY|RUB|"
    r"MAD|TND|DZD|LBP|IQD|SYP|ج\.?\s?م\.?|جنيه(?:ًا|اً|ات)?|ريال(?:ات)?|دولار(?:ات)?|"
    r"درهم(?:ات)?|دينار(?:ات)?|ليرة|يورو|ر\.?\s?س\.?|د\.?\s?إ\.?)"
)
_NUMBER = r"\d+(?:[,٬]\d{3})*(?:[.٫]\d+)?"
_MULT = r"(?:\s*(?:k|m|mn|bn|billion|million|thousand|ألف|آلاف|مليون|مليار))?"
_MONEY_RE = re.compile(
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
    r"يناير|فبراير|مارس|أبريل|ابريل|مايو|يونيو|يوليو|أغسطس|اغسطس|سبتمبر|"
    r"أكتوبر|اكتوبر|نوفمبر|ديسمبر|شباط|آذار|اذار|نيسان|أيار|ايار|حزيران|"
    r"تموز|آب|أيلول|ايلول)"
)
_MONTH = rf"(?:{_EN_MONTH}|{_AR_MONTH})"
_EN_WEEKDAY = r"(?:Monday|Tuesday|Wednesday|Thursday|Friday|Saturday|Sunday|Mon|Tue|Tues|Wed|Thu|Thur|Thurs|Fri|Sat|Sun)"
_AR_WEEKDAY = r"(?:السبت|الأحد|الاثنين|الإثنين|الثلاثاء|الأربعاء|الخميس|الجمعة)"
_DAY = r"(?:0?[1-9]|[12]\d|3[01])"

_NUMERIC_DATE_RE = re.compile(
    r"(?<!\d)(?:\d{4}[-/.]\d{1,2}[-/.]\d{1,2}(?:[T ]\d{1,2}:\d{2}(?::\d{2})?)?|"
    r"\d{1,2}[-/.]\d{1,2}[-/.]\d{2,4})(?!\d)"
)
_DAY_MONTH_RE = re.compile(
    rf"(?<![\w])(?:(?:{_EN_WEEKDAY}|{_AR_WEEKDAY})\s*,?\s+)?(?:the\s+)?{_DAY}(?:st|nd|rd|th)?"
    rf"(?:\s+of)?[\s,.\-/]+{_MONTH}(?:\s*,?\s*\d{{4}})?(?![\w])",
    re.IGNORECASE,
)
_MONTH_DAY_RE = re.compile(
    rf"(?<![\w]){_MONTH}\s+(?:the\s+)?{_DAY}(?:st|nd|rd|th)?(?:\s*,?\s*\d{{4}})?(?![\w])",
    re.IGNORECASE,
)
_MONTH_YEAR_RE = re.compile(
    rf"(?<![\w]){_MONTH}\s*,?\s*\d{{4}}(?![\w])",
    re.IGNORECASE,
)
_ID_RE = re.compile(r"(?<!\d)\d{9,14}(?!\d)")

_DATE_PATTERNS = [_NUMERIC_DATE_RE, _DAY_MONTH_RE, _MONTH_DAY_RE, _MONTH_YEAR_RE]


def _find_email_spans(text: str) -> list[tuple[int, int]]:
    return [(m.start(), m.end()) for m in _EMAIL_RE.finditer(text)]


def _find_iban_spans(text: str) -> list[tuple[int, int]]:
    spans: list[tuple[int, int]] = []
    for match in _IBAN_CANDIDATE_RE.finditer(text):
        candidate = match.group(0)
        # Trim trailing words consumed by the optional final group.
        group_ends = [m.end() for m in re.finditer(r"[A-Za-z0-9]+", candidate)]
        for end in reversed(group_ends):
            prefix = candidate[:end]
            if iban_valid(prefix):
                spans.append((match.start(), match.start() + end))
                break
    return spans


def _find_card_spans(text: str) -> list[tuple[int, int]]:
    spans: list[tuple[int, int]] = []
    for match in _CARD_CANDIDATE_RE.finditer(text):
        candidate = match.group(0)
        digits = "".join(char for char in candidate if char.isdigit())
        if 13 <= len(digits) <= 19 and luhn_valid(digits):
            spans.append((match.start(), match.end()))
    return spans


def _find_phone_spans(text: str) -> list[tuple[int, int]]:
    spans: list[tuple[int, int, int]] = []
    for priority, (_kind, pattern) in enumerate(_PHONE_PATTERNS):
        for match in pattern.finditer(text):
            candidate = match.group(0)
            digits = "".join(char for char in candidate if char.isdigit())
            if digits.startswith("00"):
                effective = len(digits) - 2
            else:
                effective = len(digits)
            if 8 <= effective <= 15:
                spans.append((match.start(), match.end(), priority))
    # Prefer the longest/earliest non-overlapping spans.
    spans.sort(key=lambda item: (item[0], -(item[1] - item[0]), item[2]))
    selected: list[tuple[int, int]] = []
    for start, end, _priority in spans:
        if selected and start < selected[-1][1]:
            prev_start, prev_end = selected[-1]
            if end - start > prev_end - prev_start:
                selected[-1] = (start, end)
            continue
        selected.append((start, end))
    return selected


def _find_url_spans(text: str) -> list[tuple[int, int]]:
    spans: list[tuple[int, int]] = []
    for match in _URL_RE.finditer(text):
        start, end = match.start(), match.end()
        while end > start and text[end - 1] in ".,;:!?)]}\"'":
            end -= 1
        if end > start:
            spans.append((start, end))
    return spans


def _find_money_spans(text: str) -> list[tuple[int, int]]:
    spans: list[tuple[int, int]] = []
    for match in _MONEY_RE.finditer(text):
        start, end = match.start(), match.end()
        while end > start and text[end - 1].isspace():
            end -= 1
        if end > start:
            spans.append((start, end))
    return spans


def _numeric_date_valid(candidate: str) -> bool:
    head = re.split(r"[T ]", candidate, maxsplit=1)[0]
    parts = re.split(r"[-/.]", head)
    try:
        if len(parts) == 3 and len(parts[0]) == 4:
            year, month, day = int(parts[0]), int(parts[1]), int(parts[2])
            return 1900 <= year <= 2100 and 1 <= month <= 12 and 1 <= day <= 31
        if len(parts) == 3:
            first, second, year = int(parts[0]), int(parts[1]), int(parts[2])
            if len(parts[2]) == 2:
                year += 2000
            return (
                1900 <= year <= 2100
                and 1 <= second <= 12
                and 1 <= first <= 31
            )
    except ValueError:
        return False
    return False


def _find_date_spans(text: str) -> list[tuple[int, int]]:
    spans: list[tuple[int, int]] = []
    for pattern in _DATE_PATTERNS:
        for match in pattern.finditer(text):
            candidate = match.group(0)
            if pattern is _NUMERIC_DATE_RE and not _numeric_date_valid(candidate):
                continue
            spans.append((match.start(), match.end()))
    spans.sort(key=lambda item: (item[0], -(item[1] - item[0])))
    selected: list[tuple[int, int]] = []
    for start, end in spans:
        if selected and start < selected[-1][1]:
            if end > selected[-1][1]:
                selected[-1] = (selected[-1][0], end)
            continue
        selected.append((start, end))
    return selected


def _find_id_spans(text: str) -> list[tuple[int, int]]:
    return [(m.start(), m.end()) for m in _ID_RE.finditer(text)]


# ---------------------------------------------------------------------------
# Known-name / organization context
# ---------------------------------------------------------------------------

_PUBLIC_DOMAINS = {
    "gmail.com",
    "googlemail.com",
    "yahoo.com",
    "ymail.com",
    "hotmail.com",
    "outlook.com",
    "live.com",
    "msn.com",
    "icloud.com",
    "me.com",
    "mac.com",
    "aol.com",
    "protonmail.com",
    "proton.me",
    "zoho.com",
    "mail.com",
    "gmx.com",
    "yandex.com",
    "example.com",
    "example.net",
    "example.org",
}
_SECOND_LEVEL_SUFFIXES = {
    "co.uk",
    "org.uk",
    "ac.uk",
    "com.eg",
    "co.eg",
    "org.eg",
    "com.sa",
    "com.ae",
    "co.ae",
    "com.au",
    "co.jp",
    "com.br",
    "com.tr",
    "com.kw",
    "com.qa",
    "com.bh",
    "com.jo",
    "com.lb",
    "com.sy",
    "com.iq",
    "co.in",
}
_ORG_KEYWORD_RE = re.compile(
    r"\b(?:inc|llc|ltd|limited|corp|corporation|company|co\.?|group|holdings|"
    r"foundation|university|college|institute|bank|hospital|clinic|ministry|"
    r"authority|agency|studio|solutions|technologies|technology|systems|services|"
    r"consulting|partners|llp|plc|gmbh|s\.?a\.?|sarl)\b|"
    r"شركة|مؤسسة|مؤسسه|جمعية|جمعيه|بنك|جامعة|جامعه|مستشفى|وزارة|وزاره|هيئة|هيئه|معهد|مركز",
    re.IGNORECASE,
)
_TITLE_WORDS_RE = re.compile(
    r"\b(?:manager|director|engineer|lead|developer|designer|consultant|specialist|"
    r"officer|head|founder|ceo|cto|president|coordinator|supervisor|accountant|"
    r"lawyer|professor|doctor|assistant|associate|analyst|architect|scientist)\b|"
    r"مدير|مهندس|مطور|محاسب|منسق|أستاذ|استاذ|دكتور|طبيب|محامي|باحث",
    re.IGNORECASE,
)
_SIGNOFF_PREFIX_RE = re.compile(
    r"^(?:best|best\s+regards|best\s+wishes|kind\s+regards|warm\s+regards|"
    r"warmest\s+regards|regards|sincerely|sincerely\s+yours|thanks|thank\s+you|"
    r"thanks\s+again|many\s+thanks|cheers|talk\s+soon|all\s+the\s+best|"
    r"respectfully|yours\s+faithfully|yours\s+truly|thanks\s+and\s+regards|"
    r"thanks\s+&?\s*regards|مع\s+التحية|مع\s+خالص\s+التحية|أطيب\s+التحيات|"
    r"تحياتي|تحياتي\s+الحارة|شكراً|شكرا|شكراً\s+جزيلاً|شكرا\s+جزيلا|"
    r"مع\s+أطيب\s+التمنيات|والسلام\s+عليكم|سلام|كل\s+التقدير|"
    r"مع\s+الشكر\s+والتقدير|مخلصك|وتقبلوا\s+تحياتي)"
    r"(?:\s*[،,!.ـ\-–—:]|\s+|$)",
    re.IGNORECASE,
)
_GREETING_PREFIX_RE = re.compile(
    r"^(?:dear|hi|hello|hey|good\s+(?:morning|afternoon|evening|day)|greetings|"
    r"salam|assalamu\s+alaikum|مرحب(?:اً|ًا|ا)?|أهلاً|أهلا|اهلا|عزيزي|عزيزتي|"
    r"تحية\s+طيبة|تحياتي|السلام\s+عليكم|صباح\s+الخير|مساء\s+الخير|"
    r"السيد|السيدة|حضرة)"
    r"(?:\s*[،,:：]|\s+|$)",
    re.IGNORECASE,
)

_COMMON_WORDS = {
    "a", "about", "after", "again", "against", "all", "also", "although", "am", "an",
    "and", "another", "any", "are", "as", "at", "attached", "be", "because", "been",
    "before", "being", "below", "best", "between", "both", "but", "by", "call", "can",
    "cannot", "cc", "cheers", "could", "dear", "did", "do", "does", "doing", "done",
    "down", "during", "each", "email", "emails", "few", "first", "for", "forward",
    "from", "further", "good", "greetings", "had", "has", "have", "having", "he",
    "hello", "her", "here", "hers", "herself", "hey", "hi", "him", "himself", "his",
    "hope", "how", "however", "i", "if", "in", "into", "is", "it", "its", "itself",
    "just", "keep", "kind", "kindly", "known", "last", "let", "like", "looking", "made",
    "make", "many", "may", "me", "meanwhile", "more", "most", "much", "must", "my",
    "myself", "need", "next", "no", "nor", "not", "note", "notes", "now", "of", "off",
    "on", "once", "one", "only", "or", "other", "our", "ours", "ourselves", "out",
    "over", "own", "please", "pls", "regards", "re", "fwd", "fw", "said", "same", "see",
    "send", "sent", "she", "should", "since", "so", "some", "soon", "still", "subject",
    "such", "sure", "thank", "thanks", "that", "the", "their", "theirs", "them",
    "themselves", "then", "there", "these", "they", "this", "those", "through", "to",
    "today", "together", "tomorrow", "too", "under", "until", "up", "us", "use", "very",
    "visit", "was", "we", "well", "were", "what", "when", "where", "which", "while",
    "who", "whom", "why", "will", "with", "within", "without", "would", "yes", "yet",
    "you", "your", "yours", "yourself", "yourselves", "amounts", "dates", "reference",
    "references", "iban", "ids", "id", "per", "via", "etc", "eg", "ie",
    "january", "february", "march", "april", "may", "june", "july", "august",
    "september", "october", "november", "december", "jan", "feb", "mar", "apr", "jun",
    "jul", "aug", "sep", "sept", "oct", "nov", "dec", "monday", "tuesday", "wednesday",
    "thursday", "friday", "saturday", "sunday", "mon", "tue", "wed", "thu", "fri",
    "sat", "sun", "egp", "usd", "eur", "gbp", "sar", "aed",
    "sincerely", "respectfully", "warm", "warmest", "regarding", "following", "new",
    "old", "find", "attached", "copy", "draft", "update", "project", "message",
    "approved", "rejected", "pending", "invoice", "meeting", "schedule", "report",
    "dr", "mr", "mrs", "ms", "miss", "prof", "eng", "sr", "jr", "reply", "contact",
    "arabic", "english", "html", "rtl", "ltr", "latin", "visible", "hidden",
    "synthetic", "mixed", "language", "update", "subject",
}


@dataclass
class RedactionContext:
    registry: "PlaceholderRegistry"
    my_names: list[str]
    known_names: dict[str, str]
    orgs: dict[str, str]
    candidates: set[str]
    names_lookup: set[str]


class PlaceholderRegistry:
    """Stable numbered placeholders, thread-consistent and reusable across runs."""

    def __init__(self, existing: dict[str, Any] | None = None) -> None:
        self.placeholders: dict[str, dict[str, Any]] = {}
        self.reverse: dict[tuple[str, str], str] = {}
        self.counters: dict[str, int] = defaultdict(int)
        if existing:
            placeholders = existing.get("placeholders") if isinstance(existing, dict) else None
            if isinstance(placeholders, dict):
                for placeholder, entry in placeholders.items():
                    if not isinstance(entry, dict):
                        continue
                    kind = str(entry.get("kind") or "")
                    real = entry.get("real")
                    if not kind or real is None:
                        continue
                    self.placeholders[placeholder] = {"kind": kind, "real": real}
                    match = re.fullmatch(r"<([A-Z]+)_(\d+)>", placeholder)
                    if match:
                        self.counters[match.group(1)] = max(
                            self.counters[match.group(1)], int(match.group(2))
                        )
                    if placeholder == "<ME>":
                        continue
                    if isinstance(real, str):
                        self.reverse[(kind, _real_key(kind, real))] = placeholder
                    elif isinstance(real, list):
                        for item in real:
                            self.reverse[(kind, _real_key(kind, str(item)))] = placeholder

    def placeholder_for(self, kind: str, real: str) -> str:
        key = _real_key(kind, real)
        existing = self.reverse.get((kind, key))
        if existing:
            return existing
        prefix = kind.upper()
        number = self.counters[prefix] + 1
        while f"<{prefix}_{number}>" in self.placeholders:
            number += 1
        placeholder = f"<{prefix}_{number}>"
        self.counters[prefix] = number
        self.placeholders[placeholder] = {"kind": kind, "real": real}
        self.reverse[(kind, key)] = placeholder
        return placeholder

    def register_me(self, names: list[str]) -> None:
        clean = sorted({name for name in names if name and name.strip()}, key=str.casefold)
        self.placeholders["<ME>"] = {"kind": "person", "real": clean}

    def to_payload(self) -> dict[str, Any]:
        return {
            "schema": 1,
            "placeholders": {
                placeholder: {"kind": entry["kind"], "real": entry["real"]}
                for placeholder, entry in sorted(self.placeholders.items())
            },
        }

    def counts(self) -> dict[str, int]:
        counts: dict[str, int] = defaultdict(int)
        for placeholder, entry in self.placeholders.items():
            if placeholder == "<ME>":
                counts["me"] = 1
            else:
                counts[str(entry["kind"])] += 1
        return dict(sorted(counts.items()))


def _real_key(kind: str, real: str) -> str:
    if kind in ("email", "person", "org"):
        return " ".join(str(real).split()).casefold()
    if kind == "phone":
        return _canonical_phone_digits(str(real))
    if kind == "card":
        return "".join(ch for ch in ascii_digits(str(real)) if ch.isdigit())
    if kind == "iban":
        return re.sub(r"[\s\-]", "", ascii_digits(str(real))).upper()
    if kind == "id":
        return "".join(ch for ch in ascii_digits(str(real)) if ch.isdigit())
    if kind in ("amount", "date"):
        return " ".join(ascii_digits(str(real)).split()).casefold()
    if kind == "url":
        return str(real).strip().casefold()
    return str(real).strip().casefold()


def load_json(path: Path, default: Any = None) -> Any:
    if not path.is_file():
        return default
    return json.loads(path.read_text(encoding="utf-8-sig"))


def read_setup(workspace: Path) -> tuple[dict[str, str], list[str]]:
    setup_path = workspace / SETUP_STATE_REL
    if not setup_path.is_file():
        return {}, []
    try:
        state = json.loads(setup_path.read_text(encoding="utf-8-sig"))
    except Exception:
        return {}, []
    if not isinstance(state, dict):
        return {}, []
    raw_names = state.get("displayNames") or {}
    display = {
        "latin": str(raw_names.get("latin") or "").strip() if isinstance(raw_names, dict) else "",
        "arabic": str(raw_names.get("arabic") or "").strip() if isinstance(raw_names, dict) else "",
    }
    addresses: list[str] = []
    for item in state.get("addresses") or []:
        if isinstance(item, str) and "@" in item:
            address = item.strip().lower()
            if address and address not in addresses:
                addresses.append(address)
    return display, addresses


def _read_lines(path: Path) -> list[str]:
    if not path.is_file():
        return []
    result: list[str] = []
    for line in path.read_text(encoding="utf-8").splitlines():
        stripped = line.strip()
        if not stripped or stripped.startswith("#"):
            continue
        if stripped not in result:
            result.append(stripped)
    return result


def _write_lines(path: Path, lines: list[str], header: str | None = None) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    unique = sorted({line.strip() for line in lines if line and line.strip()}, key=str.casefold)
    content = []
    if header:
        for header_line in header.splitlines():
            content.append(f"# {header_line}")
    content.extend(unique)
    path.write_text("\n".join(content) + ("\n" if content else ""), encoding="utf-8")


def _name_tokens(name: str) -> list[str]:
    return [
        token.strip(".,;:()[]")
        for token in re.split(r"[\s._\-]+", name.strip())
        if len(token.strip(".,;:()[]")) >= 2
    ]


def _derive_org_from_domain(domain: str) -> list[str]:
    domain = domain.strip().lower().strip(".")
    if not domain or "." not in domain or domain in _PUBLIC_DOMAINS:
        return []
    if any(domain.endswith("." + public) for public in _PUBLIC_DOMAINS):
        return []
    parts = domain.split(".")
    if len(parts) < 2:
        return []
    last_two = ".".join(parts[-2:])
    if last_two in _SECOND_LEVEL_SUFFIXES and len(parts) >= 3:
        base = parts[-3]
    else:
        base = parts[-2]
    variants = [domain]
    if len(base) >= 3:
        spaced = base.replace("-", " ").replace("_", " ").strip()
        variants.append(base)
        variants.append(spaced)
        variants.append(" ".join(word.capitalize() for word in spaced.split()))
    seen: list[str] = []
    for variant in variants:
        variant = variant.strip()
        if len(variant) >= 3 and variant.lower() not in _COMMON_WORDS and variant not in seen:
            seen.append(variant)
    return seen


def _looks_like_person_signature(line: str) -> bool:
    stripped = line.strip()
    if not stripped or len(stripped) > 60:
        return False
    if any(char.isdigit() for char in stripped) or "@" in stripped or "http" in stripped.lower():
        return False
    if "|" in stripped or "www." in stripped.lower():
        return False
    if _ORG_KEYWORD_RE.search(stripped) or _TITLE_WORDS_RE.search(stripped):
        return False
    if _SIGNOFF_PREFIX_RE.match(stripped):
        return False
    words = stripped.split()
    if not 1 <= len(words) <= 4:
        return False
    letters = sum(1 for char in stripped if char.isalpha())
    return letters >= 2 and len(stripped) <= 40


def build_context(workspace: Path, existing_map: dict[str, Any] | None) -> RedactionContext:
    display_names, own_addresses = read_setup(workspace)
    identity = load_json(workspace / IDENTITY_SOURCES_REL, {}) or {}
    if not isinstance(identity, dict):
        identity = {}
    existing_names = _read_lines(workspace / NAMES_REL)
    existing_my_names = _read_lines(workspace / MY_NAMES_REL)

    my_names: list[str] = []
    contact_names: list[str] = []
    local_parts: list[str] = []
    signature_lines: list[str] = []
    domains: list[str] = []

    def add(target: list[str], value: Any) -> None:
        if not isinstance(value, str):
            return
        cleaned = " ".join(value.split()).strip()
        if cleaned and cleaned.casefold() not in {item.casefold() for item in target}:
            target.append(cleaned)

    for value in identity.get("my_names") or []:
        add(my_names, value)
    for value in identity.get("display_names") or []:
        add(contact_names, value)
    for value in identity.get("local_parts") or []:
        add(local_parts, value)
    for value in identity.get("signature_lines") or []:
        add(signature_lines, value)
    for value in identity.get("domains") or []:
        add(domains, value)
    for value in existing_my_names:
        add(my_names, value)
    for value in existing_names:
        add(contact_names, value)

    for value in (display_names.get("latin"), display_names.get("arabic")):
        if value:
            add(my_names, value)
            for token in _name_tokens(value):
                add(my_names, token)
    for address in own_addresses:
        local = address.split("@", 1)[0] if "@" in address else ""
        if local:
            add(my_names, local)
            for token in re.split(r"[._\-]+", local):
                if len(token) >= 3:
                    add(my_names, token)
        domain = address.split("@", 1)[1] if "@" in address else ""
        if domain:
            add(domains, domain)
    for domain in identity.get("domains") or []:
        if isinstance(domain, str):
            add(domains, domain)

    # Signature lines: person names go to names.txt, organization-like lines to orgs.
    signature_people: list[str] = []
    signature_orgs: list[str] = []
    for line in signature_lines:
        if _ORG_KEYWORD_RE.search(line):
            add(signature_orgs, line)
        elif _looks_like_person_signature(line):
            add(signature_people, line)

    for name in signature_people:
        if name.casefold() in {item.casefold() for item in my_names}:
            continue
        add(contact_names, name)

    # Existing names.txt entries are always preserved for the user's manual review.
    my_names_fold = {name.casefold() for name in my_names}
    known_names: dict[str, str] = {}
    for name in contact_names + local_parts + existing_names:
        folded = name.casefold()
        if not name or folded in my_names_fold:
            continue
        known_names.setdefault(folded, name)
    for name in my_names:
        known_names.pop(name.casefold(), None)

    orgs: dict[str, str] = {}
    for org in signature_orgs:
        orgs.setdefault(org.casefold(), org)
    for domain in domains:
        for variant in _derive_org_from_domain(domain):
            folded = variant.casefold()
            if folded in my_names_fold or folded in known_names:
                continue
            orgs.setdefault(folded, variant)
    # Remove org entries that are already own/known names.
    for folded in list(orgs):
        if folded in my_names_fold:
            orgs.pop(folded, None)

    names_for_lookup = set(known_names) | my_names_fold | set(orgs)
    registry = PlaceholderRegistry(existing_map)
    registry.register_me(my_names)
    return RedactionContext(
        registry=registry,
        my_names=my_names,
        known_names=known_names,
        orgs=orgs,
        candidates=set(),
        names_lookup=names_for_lookup,
    )


# ---------------------------------------------------------------------------
# Redaction engine
# ---------------------------------------------------------------------------

def _apply_spans(
    text: str,
    spans: list[tuple[int, int]],
    repl: Callable[[str], str],
) -> str:
    if not spans:
        return text
    pieces: list[str] = []
    last = 0
    for start, end in sorted(spans):
        if start < last:
            continue
        pieces.append(text[last:start])
        pieces.append(repl(text[start:end]))
        last = end
    pieces.append(text[last:])
    return "".join(pieces)


def _transform_outside_placeholders(text: str, transform: Callable[[str], str]) -> str:
    if not text:
        return text
    pieces: list[str] = []
    last = 0
    for match in PLACEHOLDER_TOKEN_RE.finditer(text):
        pieces.append(transform(text[last : match.start()]))
        pieces.append(match.group(0))
        last = match.end()
    pieces.append(transform(text[last:]))
    return "".join(pieces)


def _phrase_regex(phrase: str) -> re.Pattern[str]:
    escaped = re.escape(phrase.strip())
    escaped = re.sub(r"\\\s+", r"\\s+", escaped)
    return re.compile(
        rf"(?<![\w]){escaped}(?![\w])",
        re.IGNORECASE,
    )


def _replace_known_entities(text: str, ctx: RedactionContext) -> str:
    entries: list[tuple[str, str, str | None]] = []
    for name in ctx.my_names:
        entries.append(("person", name, None))
    for folded, canonical in ctx.known_names.items():
        entries.append(("person", canonical, canonical))
    for folded, canonical in ctx.orgs.items():
        entries.append(("org", canonical, canonical))
    entries.sort(key=lambda item: len(item[1]), reverse=True)
    seen_patterns: set[tuple[str, str]] = set()
    for kind, real, map_real in entries:
        key = (kind, real.casefold())
        if key in seen_patterns:
            continue
        seen_patterns.add(key)
        try:
            pattern = _phrase_regex(real)
        except re.error:
            continue

        def replace_segment(segment: str, kind=kind, real=real, map_real=map_real, pattern=pattern) -> str:
            def repl(match: re.Match[str]) -> str:
                if kind == "person" and map_real is None:
                    return "<ME>"
                return ctx.registry.placeholder_for(kind, real if map_real is None else map_real)

            return pattern.sub(repl, segment)

        text = _transform_outside_placeholders(text, replace_segment)
    return text


def _is_placeholder_only(value: str) -> bool:
    stripped = value.strip()
    return bool(stripped) and PLACEHOLDER_TOKEN_RE.fullmatch(stripped) is not None


def _mask_person(ctx: RedactionContext, real: str, candidate: bool = True) -> str:
    cleaned = " ".join(real.split()).strip()
    if not cleaned:
        return ""
    if cleaned.casefold() in {name.casefold() for name in ctx.my_names}:
        return "<ME>"
    if candidate:
        ctx.candidates.add(cleaned)
    return ctx.registry.placeholder_for("person", cleaned)


def _mask_honorifics(text: str, ctx: RedactionContext) -> str:
    latin = re.compile(
        r"(?P<prefix>\b(?:Dr|Mr|Mrs|Ms|Miss|Prof|Eng|Sr|Jr)\.?\s+)"
        r"(?P<name>[A-Z][A-Za-z'\-]+(?:\s+[A-Z][A-Za-z'\-]+){0,2})"
    )
    arabic = re.compile(
        r"(?P<prefix>(?:^|[\s،,.:])(?:أستاذة|أستاذ|دكتورة|دكتور|المهندسة|المهندس|"
        r"السيدة|السيد|الحاج|الشيخ|د\.|م\.)\s+)"
        r"(?P<name>[\u0621-\u064A\u066E-\u06D3]{2,}(?:\s+[\u0621-\u064A\u066E-\u06D3]{2,})?)"
    )

    def replace_segment(segment: str) -> str:
        def repl(match: re.Match[str]) -> str:
            name = match.group("name").strip()
            if _is_placeholder_only(name) or PLACEHOLDER_TOKEN_RE.search(name):
                return match.group(0)
            # Do not consume a following common Arabic word as part of a name.
            words = name.split()
            while len(words) > 1 and words[-1].casefold() in _COMMON_WORDS:
                words.pop()
            name = " ".join(words)
            if not name:
                return match.group(0)
            return match.group("prefix") + _mask_person(ctx, name)

        segment = latin.sub(repl, segment)
        segment = arabic.sub(repl, segment)
        return segment

    return _transform_outside_placeholders(text, replace_segment)


def _mask_greeting_or_signoff(text: str, ctx: RedactionContext, prefix_re: re.Pattern[str]) -> str:
    match = prefix_re.match(text)
    if not match:
        return text
    prefix = text[: match.end()]
    rest = text[match.end() :]

    def replace_segment(segment: str) -> str:
        if not segment.strip():
            return segment
        # Split on punctuation separators while preserving them; spaces inside
        # a name phrase stay together ("Unknown Person").
        parts = re.split(r"([،,;:!؟]+)", segment)
        out: list[str] = []
        for part in parts:
            if not part or re.fullmatch(r"[،,;:!؟]+", part):
                out.append(part)
                continue
            stripped = part.strip()
            if not stripped or PLACEHOLDER_TOKEN_RE.fullmatch(stripped):
                out.append(part)
                continue
            if PLACEHOLDER_TOKEN_RE.search(stripped):
                out.append(part)
                continue
            folded = stripped.casefold()
            if folded in ctx.names_lookup or folded in _COMMON_WORDS:
                out.append(part)
                continue
            lead = part[: len(part) - len(part.lstrip())]
            trail = part[len(part.rstrip()) :]
            if re.search(r"[\u0621-\u064A\u066E-\u06D3]", stripped):
                out.append(lead + _mask_person(ctx, stripped) + trail)
            elif stripped[0].isupper():
                out.append(lead + _mask_person(ctx, stripped) + trail)
            else:
                out.append(part)
        return "".join(out)

    return prefix + _transform_outside_placeholders(rest, replace_segment)


def _mask_capitalized(text: str, ctx: RedactionContext) -> str:
    pattern = re.compile(
        r"(?<![A-Za-z0-9_<])([A-Z][a-z]+(?:[ \t]+[A-Z][a-z]+){0,3})(?![A-Za-z0-9_>])"
    )

    def replace_segment(segment: str) -> str:
        def repl(match: re.Match[str]) -> str:
            original = match.group(1)
            tokens = original.split()
            positions: list[tuple[int, int]] = []
            offset = 0
            for token in tokens:
                start = original.find(token, offset)
                offset = start + len(token)
                positions.append((start, offset))
            my_names_fold = {name.casefold() for name in ctx.my_names}
            excluded = [
                token.casefold() in _COMMON_WORDS
                or token.casefold() in my_names_fold
                for token in tokens
            ]
            if all(excluded):
                return original
            pieces: list[str] = []
            last_pos = 0
            index = 0
            while index < len(tokens):
                if excluded[index]:
                    index += 1
                    continue
                start_index = index
                while index < len(tokens) and not excluded[index]:
                    index += 1
                phrase = " ".join(tokens[start_index:index])
                phrase_start = positions[start_index][0]
                phrase_end = positions[index - 1][1]
                pieces.append(original[last_pos:phrase_start])
                pieces.append(_mask_person(ctx, phrase))
                last_pos = phrase_end
            pieces.append(original[last_pos:])
            return "".join(pieces)

        return pattern.sub(repl, segment)

    return _transform_outside_placeholders(text, replace_segment)


def redact_text(
    text: str,
    ctx: RedactionContext,
    *,
    field_name: str | None = None,
) -> str:
    if not text:
        return ""
    work = remove_secret_sentences(text)
    if not work:
        return ""
    detect = normalize_for_detection(work)

    # 1. Emails.
    email_spans = _find_email_spans(detect)
    work = _apply_spans(
        work,
        email_spans,
        lambda real: ctx.registry.placeholder_for("email", real),
    )

    # 2. IBAN mod-97.
    detect = normalize_for_detection(work)
    work = _apply_spans(
        work,
        _find_iban_spans(detect),
        lambda real: ctx.registry.placeholder_for("iban", real),
    )

    # 3. Phones (international + local, incl. Egyptian 01x/+20). Phones are
    # checked before cards so a Luhn-valid 14-digit 00-prefixed phone is a phone.
    detect = normalize_for_detection(work)
    work = _apply_spans(
        work,
        _find_phone_spans(detect),
        lambda real: ctx.registry.placeholder_for("phone", real),
    )

    # 4. Cards (Luhn).
    detect = normalize_for_detection(work)
    work = _apply_spans(
        work,
        _find_card_spans(detect),
        lambda real: ctx.registry.placeholder_for("card", real),
    )

    # 5. URLs.
    detect = normalize_for_detection(work)
    work = _apply_spans(
        work,
        _find_url_spans(detect),
        lambda real: ctx.registry.placeholder_for("url", real),
    )

    # 6. Money amounts.
    detect = normalize_for_detection(work)
    work = _apply_spans(
        work,
        _find_money_spans(detect),
        lambda real: ctx.registry.placeholder_for("amount", real),
    )

    # 7. Absolute dates (English + Arabic, digits normalized for detection).
    detect = normalize_for_detection(work)
    work = _apply_spans(
        work,
        _find_date_spans(detect),
        lambda real: ctx.registry.placeholder_for("date", real),
    )

    # 8. Long ID-like digit runs (9-14 digits).
    detect = normalize_for_detection(work)
    work = _apply_spans(
        work,
        _find_id_spans(detect),
        lambda real: ctx.registry.placeholder_for("id", real),
    )

    # 9. Known names (<ME> for own names), organizations, honorifics.
    work = _replace_known_entities(work, ctx)
    work = _mask_honorifics(work, ctx)
    if field_name == "greeting":
        work = _mask_greeting_or_signoff(work, ctx, _GREETING_PREFIX_RE)
    elif field_name == "signoff":
        work = _mask_greeting_or_signoff(work, ctx, _SIGNOFF_PREFIX_RE)

    # 10. Unknown capitalized tokens masked by default and recorded as candidates.
    work = _mask_capitalized(work, ctx)
    return work


def _error_code(code: str) -> dict[str, Any]:
    return {"status": "error", "code": code}


def redact_workspace(workspace: Path, *, write: bool = True) -> dict[str, Any]:
    if not workspace.is_dir():
        return _error_code("workspace_missing")
    parsed_path = workspace / PARSED_RAW_REL
    if not parsed_path.is_file():
        return _error_code("parsed_missing")
    raw_records: list[dict[str, Any]] = []
    for line in parsed_path.read_text(encoding="utf-8").splitlines():
        if line.strip():
            value = json.loads(line)
            if isinstance(value, dict):
                raw_records.append(value)

    existing_map: dict[str, Any] | None = None
    map_path = workspace / PLACEHOLDER_MAP_REL
    if map_path.is_file():
        try:
            loaded = load_json(map_path, None)
            if isinstance(loaded, dict):
                existing_map = loaded
        except ValueError:
            existing_map = None
    ctx = build_context(workspace, existing_map)

    safe_records: list[dict[str, Any]] = []
    for record in raw_records:
        redacted_fields = {
            field: redact_text(
                str(record.get(field) or ""), ctx, field_name=field
            )
            for field in TEXT_FIELDS
        }
        safe_records.append(
            {
                "id": str(record.get("id") or ""),
                "thread_id": str(record.get("thread_id") or ""),
                "date": record.get("date"),
                "language": record.get("language") or "en",
                "to_count": int(record.get("to_count") or 0),
                "cc_count": int(record.get("cc_count") or 0),
                "subject": redacted_fields["subject"],
                "greeting": redacted_fields["greeting"],
                "body": redacted_fields["body"],
                "signoff": redacted_fields["signoff"],
                "is_reply": bool(record.get("is_reply")),
                "incoming_text": redacted_fields["incoming_text"],
                "length_words": int(record.get("length_words") or 0),
                "recipient_alias": str(record.get("recipient_alias") or ""),
                "source_id": str(record.get("source_id") or ""),
            }
        )

    candidate_lines = sorted(
        ctx.candidates, key=lambda value: (value.casefold(), value)
    )
    stats = {
        "schema": 1,
        "redacted": len(safe_records),
        "placeholders": ctx.registry.counts(),
        "candidates": len(candidate_lines),
        "paths": {
            "emailsRedacted": REDACTED_REL,
            "names": NAMES_REL,
            "myNames": MY_NAMES_REL,
            "placeholderMap": PLACEHOLDER_MAP_REL,
            "candidates": CANDIDATES_REL,
            "stats": REDACT_STATS_REL,
        },
    }
    if write:
        safe_path = workspace / REDACTED_REL
        safe_path.parent.mkdir(parents=True, exist_ok=True)
        with safe_path.open("w", encoding="utf-8", newline="\n") as handle:
            for record in safe_records:
                handle.write(json.dumps(record, ensure_ascii=False) + "\n")

        names_path = workspace / NAMES_REL
        all_names = (
            list(ctx.my_names)
            + list(ctx.known_names.values())
        )
        _write_lines(
            names_path,
            all_names,
            header=(
                "Known names map (Private Zone only). One name or alias per line.\n"
                "Add names from unredacted_candidates.txt here, then re-run redaction."
            ),
        )
        _write_lines(
            workspace / MY_NAMES_REL,
            ctx.my_names,
            header="My own names / aliases (Private Zone only). Replaced with <ME>.",
        )
        map_path = workspace / PLACEHOLDER_MAP_REL
        map_path.parent.mkdir(parents=True, exist_ok=True)
        map_path.write_text(
            json.dumps(ctx.registry.to_payload(), ensure_ascii=False, indent=2, sort_keys=True)
            + "\n",
            encoding="utf-8",
        )
        candidates_path = workspace / CANDIDATES_REL
        candidates_path.parent.mkdir(parents=True, exist_ok=True)
        candidates_path.write_text(
            ("\n".join(candidate_lines) + "\n") if candidate_lines else "",
            encoding="utf-8",
        )
        stats_path = workspace / REDACT_STATS_REL
        stats_path.parent.mkdir(parents=True, exist_ok=True)
        stats_path.write_text(
            json.dumps(stats, ensure_ascii=False, indent=2, sort_keys=True) + "\n",
            encoding="utf-8",
        )
    return {
        "status": "ok",
        "records": safe_records,
        "stats": stats,
        "candidates": candidate_lines,
        "context": ctx,
    }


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
    outcome = redact_workspace(Path(options["workspace"]))
    if outcome.get("status") == "error":
        safe_print(json.dumps(outcome, sort_keys=True))
        return 1
    stats = outcome["stats"]
    safe_print(
        json.dumps(
            {
                "status": "ok",
                "redacted": stats["redacted"],
                "placeholders": stats["placeholders"],
                "candidates": stats["candidates"],
                "paths": stats["paths"],
            },
            ensure_ascii=False,
            sort_keys=True,
        )
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(run_safely(main))
