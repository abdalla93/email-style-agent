"""Stage 4 deterministic stats aggregates and stratified sampling (ticket 10).

Reads ONLY the Safe Zone redacted dataset ``data/safe/emails_redacted.jsonl``
(learning records; holdout is never used), computes deterministic aggregates
per language (en, ar, mixed) including Arabic script habits, writes ONLY
aggregates to ``data/safe/stats/stats.json``, and builds seeded, stratified,
single-language samples of redacted Safe Zone text under
``data/safe/samples/<lang>.jsonl``.

No Private Zone file is read. Only aggregate numbers/frequencies are printed;
redacted sample text is written to the Safe Zone sample files, never printed.

Usage:
    python scripts/stats.py --workspace <dir> [--now ISO] [--seed N] [--mode full|quick]
"""

from __future__ import annotations

import hashlib
import json
import math
import random
import re
import sys
from datetime import datetime, timezone
from pathlib import Path
from typing import Any, Iterable

SCRIPTS_DIR = Path(__file__).resolve().parent
if str(SCRIPTS_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPTS_DIR))

from safe_print import run_safely, safe_print  # noqa: E402
import hybrid_common as common_lib  # noqa: E402

REDACTED_REL = "data/safe/emails_redacted.jsonl"
STATS_REL = "data/safe/stats/stats.json"
SAMPLE_DIR_REL = "data/safe/samples"
PROFILE_LANGUAGES = ("en", "ar")
LANGUAGE_KEYS = ("en", "ar", "mixed")

THIN_BELOW_EMAILS = 150
TOO_THIN_BELOW_EMAILS = 40
SHORT_EMAIL_WORDS = 150
SAMPLE_TARGET_FULL = 150
SAMPLE_TARGET_QUICK = 40
RECENCY_HALF_LIFE_DAYS = 365.25

_PLACEHOLDER_RE = re.compile(r"<[A-Z][A-Z0-9_]*>")
_WHITESPACE_RE = re.compile(r"\s+")
_PARAGRAPH_SPLIT_RE = re.compile(r"\n\s*\n")
_EMOJI_RE = re.compile("[\U0001f000-\U0001faff\u2600-\u27bf]")
_ARABIC_DIACRITICS_RE = re.compile(r"[\u0610-\u061a\u064b-\u065f\u0670\u06d6-\u06ed]")
_TATWEEL = "\u0640"
_DATE_YEAR_RE = re.compile(r"^(\d{4})-\d{2}-\d{2}")
_ABBREVIATION_AR_RE = re.compile(r"(?<![A-Za-z\u0600-\u06ff])(د|م|أ)\.")
_ABBREVIATION_EN_RE = re.compile(r"(?<![A-Za-z])(Dr|Prof|Mr|Mrs|Ms|Eng)\.", re.IGNORECASE)
_ARABIC_LETTERS = "\u0621-\u063a\u0641-\u064a\u0671-\u06d3"
_WORD_TOKEN_RE = re.compile(rf"[A-Za-z{_ARABIC_LETTERS}]+")
_ALNUM_TOKEN_RE = re.compile(rf"[A-Za-z0-9{_ARABIC_LETTERS}]+")
_ARABIC_TOKEN_RE = re.compile(rf"^[{_ARABIC_LETTERS}]+$")

# ---------------------------------------------------------------------------
# Habit dictionaries (deterministic, documented heuristics)
# ---------------------------------------------------------------------------

HONORIFIC_WORDS: dict[str, str] = {
    "أستاذ": "أستاذ",
    "استاذ": "أستاذ",
    "الأستاذ": "أستاذ",
    "الاستاذ": "أستاذ",
    "أستاذة": "أستاذة",
    "استاذة": "أستاذة",
    "الأستاذة": "أستاذة",
    "دكتور": "دكتور",
    "الدكتور": "دكتور",
    "دكتورة": "دكتورة",
    "الدكتورة": "دكتورة",
    "مهندس": "مهندس",
    "المهندس": "مهندس",
    "مهندسة": "مهندسة",
    "السيد": "السيد",
    "سيد": "السيد",
    "السيدة": "السيدة",
    "سيدة": "السيدة",
    "سعادة": "سعادة",
    "معالي": "معالي",
    "جناب": "جناب",
    "حضرتك": "حضرتك",
    "سيادة": "سيادة",
    "الشيخ": "الشيخ",
    "شيخ": "الشيخ",
    "dr": "Dr.",
    "prof": "Prof.",
    "mr": "Mr.",
    "mrs": "Mrs.",
    "ms": "Ms.",
    "eng": "Eng.",
}

ARABIZI_WORDS = {
    "ana",
    "enta",
    "enti",
    "anty",
    "mish",
    "mesh",
    "bas",
    "keda",
    "khalas",
    "khallas",
    "inshallah",
    "alhamdulillah",
    "hamdallah",
    "yalla",
    "habibi",
    "habibti",
    "wallahi",
    "ma3lesh",
    "tayeb",
    "ezayak",
    "ezayek",
    "mabrouk",
    "salam",
    "salamo",
    "shukran",
    "afwan",
    "sa7",
    "ba2a",
    "b2a",
    "walla",
    "ya3ni",
    "3ayez",
    "3ayza",
}

ENGLISH_BUSINESS_TERMS = {
    "invoice",
    "meeting",
    "attach",
    "attached",
    "attachment",
    "regards",
    "please",
    "thanks",
    "thank",
    "budget",
    "report",
    "deadline",
    "project",
    "client",
    "price",
    "quote",
    "quotation",
    "order",
    "delivery",
    "payment",
    "contract",
    "proposal",
    "schedule",
    "confirm",
    "confirmation",
    "manager",
    "team",
    "update",
    "request",
    "approval",
    "offer",
    "sales",
    "purchase",
    "agreement",
    "signature",
    "reminder",
    "follow",
    "call",
    "review",
}

ENGLISH_TECHNICAL_TERMS = {
    "email",
    "mail",
    "file",
    "files",
    "pdf",
    "excel",
    "word",
    "server",
    "system",
    "link",
    "online",
    "whatsapp",
    "zoom",
    "teams",
    "laptop",
    "app",
    "application",
    "website",
    "web",
    "api",
    "software",
    "hardware",
    "network",
    "database",
    "backup",
    "update",
    "password",
    "login",
    "account",
    "folder",
    "drive",
    "message",
    "chat",
    "video",
}

ENGLISH_ABBREVIATION_TERMS = {
    "pdf",
    "ok",
    "okay",
    "asap",
    "fyi",
    "cc",
    "bcc",
    "re",
    "fwd",
    "id",
    "vat",
    "kg",
    "km",
    "qty",
    "no",
    "vs",
    "etc",
    "doc",
    "docs",
    "hr",
    "it",
    "url",
    "sms",
}

ARABIC_TRANSLITERATIONS: dict[str, str] = {
    "ميتنج": "meeting",
    "ميتينج": "meeting",
    "مييتنج": "meeting",
    "إيميل": "email",
    "ايميل": "email",
    "لوجو": "logo",
    "أونلاين": "online",
    "اونلاين": "online",
    "أوفيس": "office",
    "اوفيس": "office",
    "إنترنت": "internet",
    "انترنت": "internet",
    "كمبيوتر": "computer",
    "موبايل": "mobile",
    "واتساب": "whatsapp",
    "زوم": "zoom",
    "تيمس": "teams",
    "لينك": "link",
    "شيك": "check",
    "بروجيكت": "project",
    "ريبورت": "report",
    "بريزنتيشن": "presentation",
    "أبلايكيشن": "application",
    "ابليكيشن": "application",
    "أكونت": "account",
    "اكونت": "account",
    "باسورد": "password",
    "فايل": "file",
    "فولدر": "folder",
    "سيرفر": "server",
    "سيستم": "system",
    "أوردر": "order",
    "اوردر": "order",
    "برايس": "price",
    "توتال": "total",
    "ديليفري": "delivery",
    "ديلفري": "delivery",
    "إنفويس": "invoice",
    "انفويس": "invoice",
    "كونتراكت": "contract",
    "كونفرم": "confirm",
    "أبروف": "approve",
    "ابروف": "approve",
}

SHORT_LENGTH_THRESHOLD = 40
MEDIUM_LENGTH_THRESHOLD = 150


# ---------------------------------------------------------------------------
# Small deterministic helpers
# ---------------------------------------------------------------------------


def _round(value: float, digits: int = 4) -> float:
    return round(float(value), digits)


def _share(count: float, total: float) -> float:
    if total <= 0:
        return 0.0
    return _round(count / total, 4)


def strip_placeholders(text: str) -> str:
    return _PLACEHOLDER_RE.sub(" ", text or "")


def normalize_whitespace(text: str) -> str:
    return _WHITESPACE_RE.sub(" ", text or "").strip()


def word_count(record: dict[str, Any]) -> int:
    body = str(record.get("body") or "")
    try:
        stored = int(record.get("length_words") or 0)
    except (TypeError, ValueError):
        stored = 0
    if stored > 0:
        return stored
    return len(body.split())


def paragraph_count(body: str) -> int:
    stripped = (body or "").strip()
    if not stripped:
        return 0
    parts = [part for part in _PARAGRAPH_SPLIT_RE.split(stripped) if part.strip()]
    return max(1, len(parts))


def percentiles(values: Iterable[float]) -> dict[str, float]:
    ordered = sorted(float(value) for value in values)
    if not ordered:
        return {
            "min": 0,
            "p10": 0,
            "p25": 0,
            "p50": 0,
            "p75": 0,
            "p90": 0,
            "max": 0,
            "mean": 0,
        }
    count = len(ordered)

    def at(percent: float) -> float:
        if count == 1:
            return ordered[0]
        rank = (count - 1) * percent / 100.0
        low = math.floor(rank)
        high = math.ceil(rank)
        if low == high:
            return ordered[low]
        return ordered[low] + (rank - low) * (ordered[high] - ordered[low])

    return {
        "min": _round(ordered[0], 2),
        "p10": _round(at(10), 2),
        "p25": _round(at(25), 2),
        "p50": _round(at(50), 2),
        "p75": _round(at(75), 2),
        "p90": _round(at(90), 2),
        "max": _round(ordered[-1], 2),
        "mean": _round(sum(ordered) / count, 2),
    }


def thin_state_for(count: int) -> str:
    if count < TOO_THIN_BELOW_EMAILS:
        return "too_thin"
    if count < THIN_BELOW_EMAILS:
        return "thin"
    return "ok"


def thin_notes(language: str, count: int, state: str) -> list[str]:
    label = {"en": "English", "ar": "Arabic", "mixed": "mixed"}.get(language, language)
    if state == "too_thin":
        return [
            f"Too thin for a full Style Profile: fewer than {TOO_THIN_BELOW_EMAILS} emails in {label} ({count} found).",
            "Draft with sensible defaults and learn mainly from feedback; add more samples (other accounts, older exports).",
        ]
    if state == "thin":
        return [
            f"Thin data: fewer than {THIN_BELOW_EMAILS} emails in {label} ({count} found). "
            "Rely on retrieval plus explicit rules; the profile is weaker \u2014 add more samples (other accounts, older exports).",
        ]
    return []


def _frequency_top(
    values: list[str], total: int, limit: int = 8
) -> tuple[int, list[dict[str, Any]]]:
    counts: dict[str, int] = {}
    for value in values:
        normalized = normalize_whitespace(value)
        if not normalized:
            continue
        counts[normalized] = counts.get(normalized, 0) + 1
    ordered = sorted(counts.items(), key=lambda item: (-item[1], item[0]))
    top = [
        {"text": text, "count": count, "share": _share(count, total)}
        for text, count in ordered[:limit]
    ]
    return sum(counts.values()), top


def _punctuation_block(bodies: list[str]) -> dict[str, dict[str, Any]]:
    definitions = {
        "exclamation": "!",
        "comma": ",",
        "arabicComma": "\u060c",
        "question": "?",
        "arabicQuestion": "\u061f",
        "period": ".",
        "ellipsis": "...",
        "semicolon": ";",
        "colon": ":",
    }
    total = len(bodies)
    result: dict[str, dict[str, Any]] = {}
    for key, token in definitions.items():
        count = sum(body.count(token) for body in bodies)
        result[key] = {"count": count, "perEmail": _share(count, total)}
    return result


def _emoji_block(bodies: list[str]) -> dict[str, Any]:
    total = len(bodies)
    counts: dict[str, int] = {}
    emails_with = 0
    for body in bodies:
        found = _EMOJI_RE.findall(body)
        if found:
            emails_with += 1
        for emoji in found:
            counts[emoji] = counts.get(emoji, 0) + 1
    ordered = sorted(counts.items(), key=lambda item: (-item[1], item[0]))
    count = sum(counts.values())
    return {
        "count": count,
        "emails": emails_with,
        "share": _share(emails_with, total),
        "perEmail": _share(count, total),
        "top": [{"emoji": emoji, "count": value} for emoji, value in ordered[:8]],
    }


def _recency_block(
    records: list[dict[str, Any]], now: str
) -> dict[str, Any]:
    if not records:
        return {
            "halfLifeDays": RECENCY_HALF_LIFE_DAYS,
            "now": now,
            "totalWeight": 0.0,
            "recent12MonthsShare": 0.0,
            "questionRate": 0.0,
            "meanWords": 0.0,
            "meanParagraphs": 0.0,
            "exclamationPerEmail": 0.0,
            "topGreeting": None,
            "topSignoff": None,
        }
    now_dt = common_lib.parse_timestamp(now) or datetime.now(timezone.utc)
    weights = [
        common_lib.recency_weight(record.get("date"), now, RECENCY_HALF_LIFE_DAYS)
        for record in records
    ]
    total_weight = sum(weights)
    recent_weight = 0.0
    for record, weight in zip(records, weights):
        date_dt = common_lib.parse_timestamp(record.get("date"))
        if date_dt is None:
            continue
        age_days = (now_dt - date_dt).total_seconds() / 86400.0
        if age_days <= RECENCY_HALF_LIFE_DAYS:
            recent_weight += weight
    weighted_questions = 0.0
    weighted_words = 0.0
    weighted_paragraphs = 0.0
    weighted_exclamations = 0.0
    greeting_weights: dict[str, float] = {}
    signoff_weights: dict[str, float] = {}
    for record, weight in zip(records, weights):
        body = str(record.get("body") or "")
        if body.count("?") + body.count("\u061f") > 0:
            weighted_questions += weight
        weighted_words += weight * word_count(record)
        weighted_paragraphs += weight * paragraph_count(body)
        weighted_exclamations += weight * body.count("!")
        greeting = normalize_whitespace(str(record.get("greeting") or ""))
        if greeting:
            greeting_weights[greeting] = greeting_weights.get(greeting, 0.0) + weight
        signoff = normalize_whitespace(str(record.get("signoff") or ""))
        if signoff:
            signoff_weights[signoff] = signoff_weights.get(signoff, 0.0) + weight

    def top_weighted(values: dict[str, float]) -> str | None:
        if not values:
            return None
        return sorted(values.items(), key=lambda item: (-item[1], item[0]))[0][0]

    return {
        "halfLifeDays": RECENCY_HALF_LIFE_DAYS,
        "now": now,
        "totalWeight": _round(total_weight, 4),
        "recent12MonthsShare": _share(recent_weight, total_weight),
        "questionRate": _share(weighted_questions, total_weight) if total_weight else 0.0,
        "meanWords": _round(weighted_words / total_weight, 2) if total_weight else 0.0,
        "meanParagraphs": _round(weighted_paragraphs / total_weight, 2)
        if total_weight
        else 0.0,
        "exclamationPerEmail": _round(weighted_exclamations / total_weight, 4)
        if total_weight
        else 0.0,
        "topGreeting": top_weighted(greeting_weights),
        "topSignoff": top_weighted(signoff_weights),
    }


def _digits_strip_arabizi(text: str) -> str:
    """Remove Latin+digit alphanumeric tokens (e.g. Arabizi 7abibi) before
    counting the digit system, so Arabizi digits are not read as ASCII digits."""

    def replace(match: re.Match[str]) -> str:
        token = match.group(0)
        has_latin = any(ch.isascii() and ch.isalpha() for ch in token)
        has_digit = any(ch.isdigit() for ch in token)
        return " " if has_latin and has_digit else token

    return re.sub(r"[A-Za-z0-9]+", replace, text)


def _digits_block(bodies_stripped: list[str]) -> dict[str, Any]:
    total = len(bodies_stripped)
    arabic_indic = 0
    persian = 0
    ascii_digits = 0
    emails_arabic = 0
    emails_ascii = 0
    emails_digits = 0
    for body in bodies_stripped:
        cleaned = _digits_strip_arabizi(body)
        ai = sum(1 for ch in cleaned if "\u0660" <= ch <= "\u0669")
        fa = sum(1 for ch in cleaned if "\u06f0" <= ch <= "\u06f9")
        asc = sum(1 for ch in cleaned if "0" <= ch <= "9")
        arabic_indic += ai
        persian += fa
        ascii_digits += asc
        if ai > 0:
            emails_arabic += 1
        if asc > 0:
            emails_ascii += 1
        if ai + fa + asc > 0:
            emails_digits += 1
    present = [
        name
        for name, value in (
            ("arabic_indic", arabic_indic),
            ("persian", persian),
            ("ascii", ascii_digits),
        )
        if value > 0
    ]
    if not present:
        dominant = "none"
    elif len(present) == 1:
        dominant = present[0]
    else:
        dominant = "mixed"
    return {
        "arabicIndic": arabic_indic,
        "persian": persian,
        "ascii": ascii_digits,
        "dominant": dominant,
        "emailsWithArabicIndic": emails_arabic,
        "emailsWithAsciiDigits": emails_ascii,
        "shareEmailsWithDigits": _share(emails_digits, total),
    }


def _style(count_arabic: int, count_ascii: int) -> str:
    if count_arabic > 0 and count_ascii > 0:
        return "mixed"
    if count_arabic > 0:
        return "arabic"
    if count_ascii > 0:
        return "ascii"
    return "none"


def _honorifics_in_text(text: str) -> dict[str, int]:
    counts: dict[str, int] = {}
    for match in _ABBREVIATION_AR_RE.finditer(text):
        token = match.group(0)
        counts[token] = counts.get(token, 0) + 1
    for match in _ABBREVIATION_EN_RE.finditer(text):
        raw = match.group(1)
        canonical = raw[0].upper() + raw[1:].lower() + "."
        counts[canonical] = counts.get(canonical, 0) + 1
    for token in _WORD_TOKEN_RE.findall(text):
        key = token.lower() if token.isascii() else token
        canonical = HONORIFIC_WORDS.get(key)
        if canonical is not None:
            counts[canonical] = counts.get(canonical, 0) + 1
    return counts


def _transliteration_candidates(token: str) -> list[str]:
    candidates = [token]
    if token.startswith("ال") and len(token) > 2:
        candidates.append(token[2:])
    if token.startswith("و") and len(token) > 1:
        rest = token[1:]
        candidates.append(rest)
        if rest.startswith("ال") and len(rest) > 2:
            candidates.append(rest[2:])
    return candidates


def _transliteral_match(token: str) -> tuple[str, str] | None:
    for candidate in _transliteration_candidates(token):
        english = ARABIC_TRANSLITERATIONS.get(candidate)
        if english is not None:
            return candidate, english
    return None


def _transliteral_lookup(token: str) -> str | None:
    match = _transliteral_match(token)
    return match[1] if match is not None else None


def _is_arabizi_token(token: str) -> bool:
    if not token or not any(ch.isascii() and ch.isalpha() for ch in token):
        return False
    if token.lower() in ARABIZI_WORDS:
        return True
    return bool(re.match(r"^[2-9][A-Za-z0-9]*$", token))


def _arabic_habits(records: list[dict[str, Any]]) -> dict[str, Any]:
    total = len(records)
    bodies = [str(record.get("body") or "") for record in records]
    stripped_bodies = [strip_placeholders(body) for body in bodies]

    # Digits
    digits = _digits_block(stripped_bodies)

    # Arabic vs ASCII punctuation
    arabic_comma = sum(body.count("\u060c") for body in bodies)
    ascii_comma = sum(body.count(",") for body in bodies)
    arabic_question = sum(body.count("\u061f") for body in bodies)
    ascii_question = sum(body.count("?") for body in bodies)
    arabic_semicolon = sum(body.count("\u061b") for body in bodies)
    ascii_semicolon = sum(body.count(";") for body in bodies)
    punctuation = {
        "arabicComma": arabic_comma,
        "asciiComma": ascii_comma,
        "arabicQuestion": arabic_question,
        "asciiQuestion": ascii_question,
        "arabicSemicolon": arabic_semicolon,
        "asciiSemicolon": ascii_semicolon,
        "commaStyle": _style(arabic_comma, ascii_comma),
        "questionStyle": _style(arabic_question, ascii_question),
    }

    # Honorifics
    honorific_counts: dict[str, int] = {}
    honorific_emails = 0
    honorific_total = 0
    for body in stripped_bodies:
        found = _honorifics_in_text(body)
        if found:
            honorific_emails += 1
        for token, count in found.items():
            honorific_total += count
            honorific_counts[token] = honorific_counts.get(token, 0) + count
    honorific_tokens = [
        {"text": token, "count": count}
        for token, count in sorted(
            honorific_counts.items(), key=lambda item: (-item[1], item[0])
        )[:12]
    ]

    # Tashkeel / tatweel
    tashkeel_marks = 0
    tashkeel_emails = 0
    tatweel_marks = 0
    tatweel_emails = 0
    for body in stripped_bodies:
        marks = len(_ARABIC_DIACRITICS_RE.findall(body))
        tashkeel_marks += marks
        if marks:
            tashkeel_emails += 1
        tatweel = body.count(_TATWEEL)
        tatweel_marks += tatweel
        if tatweel:
            tatweel_emails += 1

    # Arabizi
    arabizi_counts: dict[str, int] = {}
    arabizi_tokens_total = 0
    arabizi_emails = 0
    for body in stripped_bodies:
        tokens = [
            token
            for token in re.findall(r"[A-Za-z0-9]+", body)
            if _is_arabizi_token(token)
        ]
        if tokens:
            arabizi_emails += 1
        for token in tokens:
            arabizi_tokens_total += 1
            arabizi_counts[token] = arabizi_counts.get(token, 0) + 1
    arabizi_top = [
        {"token": token, "count": count}
        for token, count in sorted(
            arabizi_counts.items(), key=lambda item: (-item[1], item[0])
        )[:10]
    ]

    # Code-switching: Latin-script English terms and Arabic-script transliterations
    kind_counts = {"business": 0, "technical": 0, "abbreviations": 0, "general": 0}
    term_counts: dict[tuple[str, str], int] = {}
    latin_tokens_total = 0
    latin_emails = 0
    translit_counts: dict[str, tuple[str, int]] = {}
    translit_emails = 0
    for body in stripped_bodies:
        tokens = _ALNUM_TOKEN_RE.findall(body)
        latin_words: list[str] = []
        translit_words: list[str] = []
        for token in tokens:
            if re.fullmatch(r"[A-Za-z]{2,}", token):
                lower = token.lower()
                if lower in ARABIZI_WORDS:
                    continue
                latin_words.append(lower)
            elif _ARABIC_TOKEN_RE.match(token):
                if _transliteral_lookup(token) is not None:
                    translit_words.append(token)
        if latin_words:
            latin_emails += 1
        if translit_words:
            translit_emails += 1
        for word in latin_words:
            latin_tokens_total += 1
            if word in ENGLISH_ABBREVIATION_TERMS:
                kind = "abbreviations"
            elif word in ENGLISH_TECHNICAL_TERMS:
                kind = "technical"
            elif word in ENGLISH_BUSINESS_TERMS:
                kind = "business"
            else:
                kind = "general"
            kind_counts[kind] += 1
            key = (word, kind)
            term_counts[key] = term_counts.get(key, 0) + 1
        for token in translit_words:
            match = _transliteral_match(token)
            if match is None:
                continue
            matched, english = match
            existing = translit_counts.get(matched)
            if existing is None:
                translit_counts[matched] = (english, 1)
            else:
                translit_counts[matched] = (existing[0], existing[1] + 1)
    top_terms = [
        {"term": term, "kind": kind, "count": count}
        for (term, kind), count in sorted(
            term_counts.items(), key=lambda item: (-item[1], item[0][0], item[0][1])
        )[:10]
    ]
    translit_top = [
        {"term": token, "english": english, "count": count}
        for token, (english, count) in sorted(
            translit_counts.items(), key=lambda item: (-item[1][1], item[0])
        )[:10]
    ]
    return {
        "digits": digits,
        "punctuation": punctuation,
        "honorifics": {
            "count": honorific_total,
            "emails": honorific_emails,
            "share": _share(honorific_emails, total),
            "tokens": honorific_tokens,
        },
        "tashkeel": {
            "marks": tashkeel_marks,
            "emails": tashkeel_emails,
            "share": _share(tashkeel_emails, total),
        },
        "tatweel": {
            "marks": tatweel_marks,
            "emails": tatweel_emails,
            "share": _share(tatweel_emails, total),
        },
        "arabizi": {
            "tokens": arabizi_tokens_total,
            "emails": arabizi_emails,
            "share": _share(arabizi_emails, total),
            "topTokens": arabizi_top,
        },
        "codeSwitching": {
            "emailsWithLatin": latin_emails,
            "share": _share(latin_emails, total),
            "latinTokens": latin_tokens_total,
            "avgPerEmail": _share(latin_tokens_total, total),
            "byKind": kind_counts,
            "topTerms": top_terms,
            "latinScript": {"tokens": latin_tokens_total, "emails": latin_emails},
            "transliterated": {
                "tokens": sum(entry[1] for entry in translit_counts.values()),
                "emails": translit_emails,
                "share": _share(translit_emails, total),
                "topTerms": translit_top,
            },
        },
    }


def _bucket(language: str, records: list[dict[str, Any]], now: str) -> dict[str, Any]:
    total = len(records)
    bodies = [str(record.get("body") or "") for record in records]
    words = [word_count(record) for record in records]
    paragraphs = [paragraph_count(body) for body in bodies]

    dates = sorted(
        str(record.get("date"))[:10]
        for record in records
        if isinstance(record.get("date"), str)
        and _DATE_YEAR_RE.match(str(record.get("date")))
    )
    date_range = {
        "from": dates[0] if dates else None,
        "to": dates[-1] if dates else None,
    }
    state = thin_state_for(total)

    short_emails = sum(1 for value in words if value < SHORT_EMAIL_WORDS)
    noise = {
        "shortEmailThresholdWords": SHORT_EMAIL_WORDS,
        "shortEmails": short_emails,
        "shortShare": _share(short_emails, total),
        "noisy": short_emails > 0,
        "notes": (
            [
                f"Emails under {SHORT_EMAIL_WORDS} words are small samples; aggregates that include them are noisy \u2014 read medians and ranges."
            ]
            if short_emails > 0
            else []
        ),
    }

    with_greeting, greeting_top = _frequency_top(
        [str(record.get("greeting") or "") for record in records], total
    )
    with_signoff, signoff_top = _frequency_top(
        [str(record.get("signoff") or "") for record in records], total
    )
    question_emails = sum(
        1 for body in bodies if body.count("?") + body.count("\u061f") > 0
    )
    question_marks = sum(
        body.count("?") + body.count("\u061f") for body in bodies
    )

    bucket: dict[str, Any] = {
        "language": language,
        "emailCount": total,
        "dateRange": date_range,
        "thin": state != "ok",
        "tooThin": state == "too_thin",
        "thinState": state,
        "notes": thin_notes(language, total, state),
        "noise": noise,
        "length": {
            "wordCount": percentiles(words),
            "paragraphCount": percentiles(paragraphs),
        },
        "greetings": {
            "withGreeting": with_greeting,
            "share": _share(with_greeting, total),
            "top": greeting_top,
        },
        "signoffs": {
            "withSignoff": with_signoff,
            "share": _share(with_signoff, total),
            "top": signoff_top,
        },
        "questions": {
            "emailsWithQuestion": question_emails,
            "rate": _share(question_emails, total),
            "questionMarks": question_marks,
            "marksPerEmail": _share(question_marks, total),
        },
        "punctuation": _punctuation_block(bodies),
        "emoji": _emoji_block(bodies),
        "recencyWeighted": _recency_block(records, now),
    }
    if language == "ar":
        bucket["arabicHabits"] = _arabic_habits(records)
    return bucket


# ---------------------------------------------------------------------------
# Stratified sampling
# ---------------------------------------------------------------------------


def length_bucket_for(words: int) -> str:
    if words < SHORT_LENGTH_THRESHOLD:
        return "short"
    if words < MEDIUM_LENGTH_THRESHOLD:
        return "medium"
    return "long"


def _record_year(record: dict[str, Any]) -> str:
    date = record.get("date")
    if isinstance(date, str):
        match = _DATE_YEAR_RE.match(date)
        if match:
            return match.group(1)
    return "unknown"


def _record_category(record: dict[str, Any]) -> str:
    value = str(record.get("recipient_category") or "").strip()
    return value if value else "uncategorized"


def _sample_row(record: dict[str, Any], language: str) -> dict[str, Any]:
    words = word_count(record)
    year = _record_year(record)
    category = _record_category(record)
    return {
        "id": str(record.get("id") or ""),
        "date": record.get("date"),
        "year": year,
        "recipient_category": category,
        "length_bucket": length_bucket_for(words),
        "length_words": words,
        "language": language,
        "subject": str(record.get("subject") or ""),
        "greeting": str(record.get("greeting") or ""),
        "body": str(record.get("body") or ""),
        "signoff": str(record.get("signoff") or ""),
    }


def _seeded_rng(seed: int, language: str, stratum: tuple[str, str, str]) -> random.Random:
    material = f"{seed}:{language}:{stratum[0]}:{stratum[1]}:{stratum[2]}".encode("utf-8")
    digest = hashlib.sha256(material).hexdigest()
    return random.Random(int(digest[:16], 16))


def build_stratified_sample(
    records: Iterable[dict[str, Any]],
    language: str,
    target: int,
    seed: int,
) -> list[dict[str, Any]]:
    """Deterministically pick up to ``target`` single-language records,
    stratified by year, recipient category (if present), and length bucket.

    Records of other languages are ignored completely. The same record set,
    language, target, and seed always produce the same ordered sample.
    """
    candidates = [
        record
        for record in records
        if str(record.get("language") or "") == language
    ]
    candidates.sort(key=lambda record: str(record.get("id") or ""))
    if len(candidates) <= target:
        return [_sample_row(record, language) for record in candidates]

    strata: dict[tuple[str, str, str], list[dict[str, Any]]] = {}
    for record in candidates:
        key = (
            _record_year(record),
            _record_category(record),
            length_bucket_for(word_count(record)),
        )
        strata.setdefault(key, []).append(record)
    keys = sorted(strata.keys())
    total = len(candidates)

    quotas: dict[tuple[str, str, str], int] = {}
    remainders: list[tuple[float, tuple[str, str, str]]] = []
    assigned = 0
    for key in keys:
        exact = target * len(strata[key]) / total
        base = int(math.floor(exact))
        base = min(base, len(strata[key]))
        quotas[key] = base
        assigned += base
        remainders.append((exact - base, key))
    remaining = target - assigned
    if remaining > 0:
        ordered = sorted(remainders, key=lambda item: (-item[0], item[1]))
        index = 0
        while remaining > 0 and ordered:
            _, key = ordered[index % len(ordered)]
            if quotas[key] < len(strata[key]):
                quotas[key] += 1
                remaining -= 1
            index += 1
            if index > len(ordered) * (target + 1):
                break

    picked: list[dict[str, Any]] = []
    for key in keys:
        quota = quotas[key]
        if quota <= 0:
            continue
        group = sorted(strata[key], key=lambda record: str(record.get("id") or ""))
        rng = _seeded_rng(seed, language, key)
        indices = list(range(len(group)))
        rng.shuffle(indices)
        for selected_index in sorted(indices[:quota]):
            picked.append(_sample_row(group[selected_index], language))
    picked.sort(key=lambda row: row["id"])
    return picked


def _write_json(path: Path, payload: dict[str, Any]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(
        json.dumps(payload, ensure_ascii=False, indent=2, sort_keys=True) + "\n",
        encoding="utf-8",
    )


def _write_jsonl(path: Path, rows: list[dict[str, Any]]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("w", encoding="utf-8", newline="\n") as handle:
        for row in rows:
            handle.write(json.dumps(row, ensure_ascii=False) + "\n")


def _error(code: str) -> dict[str, Any]:
    return {"status": "error", "code": code}


def _load_redacted(workspace: Path) -> list[dict[str, Any]] | None:
    path = workspace / REDACTED_REL
    if not path.is_file():
        return None
    records: list[dict[str, Any]] = []
    for line in path.read_text(encoding="utf-8").splitlines():
        if not line.strip():
            continue
        try:
            value = json.loads(line)
        except ValueError:
            continue
        if isinstance(value, dict):
            records.append(value)
    return records


def compute_stats(
    workspace: Path,
    *,
    now: str,
    seed: int,
    mode: str,
    write: bool = True,
) -> dict[str, Any]:
    if not workspace.is_dir():
        return _error("workspace_missing")
    if mode not in ("full", "quick"):
        return _error("invalid_mode")
    records = _load_redacted(workspace)
    if not records:
        return _error("no_emails")

    by_language: dict[str, list[dict[str, Any]]] = {
        language: [] for language in LANGUAGE_KEYS
    }
    for record in records:
        language = str(record.get("language") or "en")
        by_language.setdefault(language, []).append(record)
    for language in LANGUAGE_KEYS:
        by_language.setdefault(language, [])

    languages = {
        language: _bucket(language, by_language.get(language, []), now)
        for language in LANGUAGE_KEYS
    }
    # Extra unknown language buckets (if any) stay separate and are never mixed.
    for language, rows in sorted(by_language.items()):
        if language not in languages:
            languages[language] = _bucket(language, rows, now)

    target = SAMPLE_TARGET_FULL if mode == "full" else SAMPLE_TARGET_QUICK
    provisional = mode == "quick"
    samples: dict[str, dict[str, Any]] = {}
    sample_paths: dict[str, str] = {}
    sample_rows_by_language: dict[str, list[dict[str, Any]]] = {}
    for language in PROFILE_LANGUAGES:
        rows = build_stratified_sample(
            by_language.get(language, []), language, target, seed
        )
        sample_rows_by_language[language] = rows
        relative = f"{SAMPLE_DIR_REL}/{language}.jsonl"
        sample_paths[language] = relative
        samples[language] = {
            "language": language,
            "mode": mode,
            "target": target,
            "provisional": provisional,
            "count": len(rows),
            "seed": seed,
            "path": relative,
        }

    payload = {
        "status": "ok",
        "schema": 1,
        "generatedAt": now,
        "seed": seed,
        "mode": mode,
        "source": REDACTED_REL,
        "holdoutExcluded": True,
        "thresholds": {
            "thinBelowEmails": THIN_BELOW_EMAILS,
            "tooThinBelowEmails": TOO_THIN_BELOW_EMAILS,
            "shortEmailWords": SHORT_EMAIL_WORDS,
            "sampleTargetFull": SAMPLE_TARGET_FULL,
            "sampleTargetQuick": SAMPLE_TARGET_QUICK,
            "recencyHalfLifeDays": RECENCY_HALF_LIFE_DAYS,
        },
        "languages": languages,
        "samples": samples,
        "paths": {
            "stats": STATS_REL,
            "samples": sample_paths,
        },
    }

    if write:
        for language in PROFILE_LANGUAGES:
            _write_jsonl(
                workspace / sample_paths[language],
                sample_rows_by_language[language],
            )
        _write_json(workspace / STATS_REL, payload)
    return payload


def parse_args(argv: list[str] | None) -> dict[str, Any]:
    args = list(sys.argv[1:] if argv is None else argv)
    options: dict[str, Any] = {
        "workspace": None,
        "now": datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
        "seed": None,
        "mode": "full",
    }
    index = 0
    while index < len(args):
        token = args[index]
        if token in ("--workspace", "--now", "--seed", "--mode") and index + 1 < len(args):
            value = args[index + 1]
            if token == "--workspace":
                options["workspace"] = value
            elif token == "--now":
                options["now"] = value
            elif token == "--seed":
                options["seed"] = int(value)
            else:
                options["mode"] = value
            index += 2
            continue
        if token.startswith("--workspace="):
            options["workspace"] = token.split("=", 1)[1]
            index += 1
            continue
        if token.startswith("--now="):
            options["now"] = token.split("=", 1)[1]
            index += 1
            continue
        if token.startswith("--seed="):
            options["seed"] = int(token.split("=", 1)[1])
            index += 1
            continue
        if token.startswith("--mode="):
            options["mode"] = token.split("=", 1)[1]
            index += 1
            continue
        raise ValueError("unknown argument")
    if not options["workspace"]:
        raise ValueError("workspace required")
    if options["seed"] is None:
        options["seed"] = random.SystemRandom().randrange(1, 2**31)
    return options


def main(argv: list[str] | None) -> int:
    options = parse_args(argv)
    payload = compute_stats(
        Path(options["workspace"]),
        now=str(options["now"]),
        seed=int(options["seed"]),
        mode=str(options["mode"]),
    )
    safe_print(json.dumps(payload, ensure_ascii=False, sort_keys=True))
    return 0 if payload.get("status") == "ok" else 1


if __name__ == "__main__":
    raise SystemExit(run_safely(main))
