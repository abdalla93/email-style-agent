"""Deterministic Fact Check for Draft Options (ticket 14, Stage 6 step 4b).

Every number, duration, date, and commitment in an Option must trace to the
Draft Request or to an accepted Suggestion. Anything else is removed and
replaced with a typed placeholder (``[NUMBER_n]``, ``[DATE_n]``,
``[DURATION_n]``, ``[COMMITMENT_n]``) and returned in the unresolved list.
Existing placeholders (``<PERSON_1>``, ``[AMOUNT]``) are listed but do not fail
the check.

Never prints the request text or option contents to stderr; output contains only
the sanitized Options, placeholder tokens, and aggregate diagnostics.

Usage:
    python scripts/fact_check.py --workspace <dir> --input <payload.json>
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
import hybrid_common  # noqa: E402
import redact as redact_lib  # noqa: E402

_PLACEHOLDER_RE = re.compile(r"<[A-Z][A-Z0-9_]*(?:_\d+)?>|\[[A-Z][A-Z0-9_]*(?:_\d+)?\]")
_DIGIT_TRANSLATION = {ord(ch): str(index) for index, ch in enumerate("٠١٢٣٤٥٦٧٨٩")}
_DIGIT_TRANSLATION.update(
    {ord(ch): str(index) for index, ch in enumerate("۰۱۲۳۴۵۶۷۸۹")}
)
_TOKEN_RE = re.compile(r"[A-Za-z0-9\u0600-\u06FF]+")
_LATIN_TOKEN_RE = re.compile(r"[A-Za-z]+")

# Relative dates / deadlines.
_REL_DATE_EN_RE = re.compile(
    r"\b(?:today|tomorrow|tonight|"
    r"this\s+(?:morning|afternoon|evening|week|month|weekend)|"
    r"next\s+(?:week|month|weekend|monday|tuesday|wednesday|thursday|friday|saturday|sunday)|"
    r"(?:the\s+)?end\s+of\s+(?:the\s+)?(?:day|week|month)|"
    r"(?:by|before|due|on|until)\s+(?:monday|tuesday|wednesday|thursday|friday|saturday|sunday))\b",
    re.IGNORECASE,
)
_REL_DATE_AR_RE = re.compile(
    r"(?:اليوم|غدا|غداً|غدًا|الليلة|هذا\s+الأسبوع|الأسبوع\s+(?:القادم|المقبل)|"
    r"الشهر\s+(?:القادم|المقبل)|نهاية\s+(?:الأسبوع|الشهر)|بعد\s+غد|صباح\s+الغد|مساء\s+اليوم|"
    r"(?:قبل|بحلول|يوم)\s+(?:السبت|الأحد|الاثنين|الإثنين|الثلاثاء|الأربعاء|الخميس|الجمعة))"
)

# Durations.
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
_DURATION_EN_RE = re.compile(
    r"(?<![\w])(?:\d+(?:\.\d+)?|couple\s+of|one|two|three|four|five|six|seven|eight|nine|ten|a|an|few)"
    r"(?:\s+|-)"
    r"(?:business\s+)?(?:minutes?|hours?|days?|weeks?|months?|years?)(?![\w])",
    re.IGNORECASE,
)
_DURATION_AR_RE = re.compile(
    r"(?<![\w])(?:\d+\s*(?:يوم|أيام|ايام|أسبوع|أسابيع|اسبوع|اسابيع|شهر|أشهر|اشهر|"
    r"سنة|سنوات|عام|أعوام|اعوام|ساعة|ساعات|دقيقة|دقائق)|"
    r"أسبوعين|اسبوعين|يومين|شهرين|سنتين|عامين|ساعتين|دقيقتين|"
    r"أسبوعًا|أسبوعا|شهرًا|شهرا|عامًا|عاما)"
)
_AR_DUAL_DURATIONS = {
    "أسبوعين": (2, "week"),
    "اسبوعين": (2, "week"),
    "يومين": (2, "day"),
    "شهرين": (2, "month"),
    "سنتين": (2, "year"),
    "عامين": (2, "year"),
    "ساعتين": (2, "hour"),
    "دقيقتين": (2, "minute"),
    "أسبوعًا": (1, "week"),
    "أسبوعا": (1, "week"),
    "شهرًا": (1, "month"),
    "شهرا": (1, "month"),
    "عامًا": (1, "year"),
    "عاما": (1, "year"),
}
_AR_UNITS = {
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

_NUMBER_RE = re.compile(
    r"(?<![\w.])(?:\d{1,3}(?:,\d{3})+|\d+)(?:\.\d+)?(?![\w])"
)

# Commitments (promises / future actions / deadlines phrased as commitments).
_COMMITMENT_EN_RE = re.compile(
    r"(?<![\w])(?:(?:I|we)\s+(?:will|shall|can|promise(?:\s+to)?|commit(?:\s+to)?|"
    r"(?:am|are)\s+going\s+to)|(?:I|we)['’]ll|"
    r"(?:will|shall)\s+(?:send|share|deliver|confirm|provide|arrange|meet|call|review|"
    r"prepare|finish|complete|follow\s+up|check|pay|submit|reschedule))"
    r"\b[^.!?\n]*(?:[.!?](?=\s|$)|\n|$)",
    re.IGNORECASE,
)
_COMMITMENT_AR_RE = re.compile(
    r"(?<![\u0600-\u06FF])[وف]?(?:سوف|سأ|سن|هبعتلك|هبعت|هسوي|هعمل|هكلم|هجهز|هرد|"
    r"هأكد|أعدك|التزم)[^.!?\n]*(?:[.!?](?=\s|$)|\n|$)"
)

_STOPWORDS = {
    "a", "an", "the", "and", "or", "but", "if", "then", "so", "to", "of", "in",
    "on", "at", "by", "for", "from", "with", "about", "as", "is", "are", "was",
    "were", "be", "been", "being", "am", "do", "does", "did", "can", "could",
    "should", "would", "will", "shall", "may", "might", "must", "i", "me", "my",
    "we", "our", "you", "your", "he", "she", "it", "they", "them", "their",
    "this", "that", "these", "those", "what", "when", "where", "who", "how",
    "why", "which", "please", "hi", "hello", "dear", "thanks", "thank", "have",
    "has", "had", "just", "also", "very", "really", "some", "any", "all",
    "promise", "commit", "going", "shall", "soon", "here", "there", "now",
    "dated", "within", "during", "until", "before", "after", "next", "this",
    "في", "من", "على", "الى", "إلى", "عن", "مع", "أن", "ان", "ما", "ماذا", "هل",
    "كيف", "متى", "أين", "هذا", "هذه", "ذلك", "التي", "الذي", "و", "أو", "ثم",
    "يا", "سوف", "سأ", "سن", "قد", "لقد", "كل", "بعد", "قبل", "خلال", "عند",
}

_MONTH_NAMES = {
    "january": 1, "jan": 1, "فبراير": 2,
    "february": 2, "feb": 2,
    "march": 3, "mar": 3, "مارس": 3, "اذار": 3, "آذار": 3,
    "april": 4, "apr": 4, "ابريل": 4, "أبريل": 4, "نيسان": 4,
    "may": 5, "مايو": 5, "ايار": 5, "أيار": 5,
    "june": 6, "jun": 6, "يونيو": 6, "حزيران": 6,
    "july": 7, "jul": 7, "يوليو": 7, "تموز": 7,
    "august": 8, "aug": 8, "اغسطس": 8, "أغسطس": 8, "اب": 8, "آب": 8,
    "september": 9, "sept": 9, "sep": 9, "سبتمبر": 9, "ايلول": 9, "أيلول": 9,
    "october": 10, "oct": 10, "اكتوبر": 10, "أكتوبر": 10,
    "november": 11, "nov": 11, "نوفمبر": 11,
    "december": 12, "dec": 12, "ديسمبر": 12,
    "كانون الثاني": 1, "شباط": 2, "كانون الاول": 1, "تشرين الاول": 10,
    "تشرين الثاني": 11,
}


def _error(code: str) -> dict[str, Any]:
    return {"status": "error", "code": code}


def ascii_digits(text: str) -> str:
    return (text or "").translate(_DIGIT_TRANSLATION)


def _overlaps(span: tuple[int, int], spans: list[tuple[int, int]]) -> bool:
    start, end = span
    return any(start < other_end and end > other_start for other_start, other_end in spans)


def _merge_spans(spans: list[tuple[int, int]]) -> list[tuple[int, int]]:
    if not spans:
        return []
    ordered = sorted(spans)
    merged = [ordered[0]]
    for start, end in ordered[1:]:
        last_start, last_end = merged[-1]
        if start <= last_end:
            merged[-1] = (last_start, max(last_end, end))
        else:
            merged.append((start, end))
    return merged


def _canonical_number(raw: str) -> str:
    value = ascii_digits(raw).replace(",", "").strip()
    if "." in value:
        value = value.rstrip("0").rstrip(".")
    value = value.lstrip("0") or "0"
    return value


def _canonical_duration(raw: str) -> str:
    text = ascii_digits(raw).strip()
    lower = re.sub(r"\s+", " ", text.lower())
    match = _DURATION_EN_RE.search(lower)
    if match:
        found = match.group(0)
        num_part = re.match(r"(.+?)(?:\s+|-)(?:business\s+)?(minutes?|hours?|days?|weeks?|months?|years?)", found)
        if num_part:
            num_raw = num_part.group(1).strip()
            unit = num_part.group(2)
            if num_raw.isdigit() or re.fullmatch(r"\d+(?:\.\d+)?", num_raw):
                number = num_raw
            else:
                number = str(_EN_NUMBER_WORDS.get(num_raw, num_raw))
            unit_singular = unit.rstrip("s") if unit not in ("days", "y") else unit
            if unit == "days":
                unit_singular = "day"
            elif unit == "hours":
                unit_singular = "hour"
            elif unit == "weeks":
                unit_singular = "week"
            elif unit == "months":
                unit_singular = "month"
            elif unit == "years":
                unit_singular = "year"
            elif unit == "minutes":
                unit_singular = "minute"
            return f"{_canonical_number(number)} {unit_singular}"
    for dual, (number, unit) in _AR_DUAL_DURATIONS.items():
        if dual in text:
            return f"{number} {unit}"
    match = re.search(
        r"(\d+)\s*(يوم|أيام|ايام|أسبوع|أسابيع|اسبوع|اسابيع|شهر|أشهر|اشهر|"
        r"سنة|سنوات|عام|أعوام|اعوام|ساعة|ساعات|دقيقة|دقائق)",
        text,
    )
    if match:
        unit = _AR_UNITS.get(match.group(2), match.group(2))
        return f"{_canonical_number(match.group(1))} {unit}"
    return re.sub(r"\s+", " ", text)


def _normalized_arabic(text: str) -> str:
    return hybrid_common.normalize_arabic_search(ascii_digits(text))


def _canonical_date(raw: str) -> dict[str, Any]:
    original = ascii_digits(raw).strip()
    normalized = _normalized_arabic(original)
    numeric = re.search(r"(\d{4})[-/.](\d{1,2})[-/.](\d{1,2})", normalized)
    if numeric:
        year, month, day = int(numeric.group(1)), int(numeric.group(2)), int(numeric.group(3))
        if 1 <= month <= 12 and 1 <= day <= 31:
            return {"year": year, "month": month, "day": day, "norm": normalized}
    numeric = re.search(r"(\d{1,2})[-/.](\d{1,2})[-/.](\d{2,4})", normalized)
    if numeric:
        day, month, year_raw = int(numeric.group(1)), int(numeric.group(2)), numeric.group(3)
        year = int(year_raw)
        if len(year_raw) == 2:
            year += 2000
        if 1 <= month <= 12 and 1 <= day <= 31:
            return {"year": year, "month": month, "day": day, "norm": normalized}
    month: int | None = None
    for name in sorted(_MONTH_NAMES, key=len, reverse=True):
        normalized_name = _normalized_arabic(name)
        if not normalized_name:
            continue
        if normalized_name.isascii():
            if re.search(rf"(?<![a-z]){re.escape(normalized_name)}(?![a-z])", normalized):
                month = _MONTH_NAMES[name]
                break
        elif normalized_name in normalized:
            month = _MONTH_NAMES[name]
            break
    numbers = [int(value) for value in re.findall(r"\d+", normalized)]
    year = next((value for value in numbers if value >= 1000), None)
    day = None
    month_value = month
    if month_value is not None:
        for value in numbers:
            if value == year:
                continue
            if 1 <= value <= 31:
                day = value
                break
    if month_value is None and len(numbers) == 2 and year is not None:
        # e.g. "March 2026" not resolved by name; leave unparsed
        pass
    return {"year": year, "month": month_value, "day": day, "norm": normalized}


def _date_matches(option_date: dict[str, Any], request_dates: list[dict[str, Any]]) -> bool:
    for request_date in request_dates:
        opt_month, req_month = option_date.get("month"), request_date.get("month")
        opt_day, req_day = option_date.get("day"), request_date.get("day")
        opt_year, req_year = option_date.get("year"), request_date.get("year")
        if opt_month is not None and req_month is not None:
            if opt_month != req_month:
                continue
            if opt_day is not None and req_day is not None:
                if opt_day != req_day:
                    continue
                if opt_year is not None and req_year is not None and opt_year != req_year:
                    continue
                return True
            if opt_day is None and req_day is None:
                if opt_year is not None and req_year is not None and opt_year != req_year:
                    continue
                return True
            continue
        opt_norm = str(option_date.get("norm") or "")
        req_norm = str(request_date.get("norm") or "")
        if opt_norm and req_norm and (opt_norm in req_norm or req_norm in opt_norm):
            return True
    return False


def _placeholder_spans(text: str) -> list[tuple[int, int]]:
    return [(match.start(), match.end()) for match in _PLACEHOLDER_RE.finditer(text or "")]


def _date_spans(ascii_text: str) -> list[tuple[int, int]]:
    spans = list(redact_lib._find_date_spans(ascii_text))  # noqa: SLF001
    for pattern in (_REL_DATE_EN_RE, _REL_DATE_AR_RE):
        spans.extend(
            (match.start(), match.end()) for match in pattern.finditer(ascii_text)
        )
    return _merge_spans(spans)


def _duration_spans(ascii_text: str) -> list[tuple[int, int]]:
    spans: list[tuple[int, int]] = []
    for pattern in (_DURATION_EN_RE, _DURATION_AR_RE):
        spans.extend(
            (match.start(), match.end()) for match in pattern.finditer(ascii_text)
        )
    return _merge_spans(spans)


def _number_spans(ascii_text: str) -> list[tuple[int, int]]:
    return [
        (match.start(), match.end())
        for match in _NUMBER_RE.finditer(ascii_text)
    ]


def _scan_field(text: str) -> dict[str, Any]:
    """Extract fact candidates from one text field (indices match original)."""
    ascii_text = ascii_digits(text or "")
    placeholder_spans = _merge_spans(_placeholder_spans(text or ""))
    date_spans = [
        span for span in _date_spans(ascii_text) if not _overlaps(span, placeholder_spans)
    ]
    blocked = placeholder_spans + date_spans
    duration_spans = [
        span
        for span in _duration_spans(ascii_text)
        if not _overlaps(span, blocked)
    ]
    blocked = blocked + duration_spans
    number_spans = [
        span for span in _number_spans(ascii_text) if not _overlaps(span, blocked)
    ]
    facts: list[dict[str, Any]] = []
    for start, end in date_spans:
        raw = text[start:end]
        facts.append(
            {
                "kind": "date",
                "start": start,
                "end": end,
                "raw": raw,
                "canonical": _canonical_date(raw),
            }
        )
    for start, end in duration_spans:
        raw = text[start:end]
        facts.append(
            {
                "kind": "duration",
                "start": start,
                "end": end,
                "raw": raw,
                "canonical": _canonical_duration(raw),
            }
        )
    for start, end in number_spans:
        raw = text[start:end]
        facts.append(
            {
                "kind": "number",
                "start": start,
                "end": end,
                "raw": raw,
                "canonical": _canonical_number(raw),
            }
        )
    fact_spans = _merge_spans(
        placeholder_spans
        + date_spans
        + duration_spans
        + number_spans
    )
    commitments: list[dict[str, Any]] = []
    for pattern in (_COMMITMENT_EN_RE, _COMMITMENT_AR_RE):
        for match in pattern.finditer(ascii_text):
            start, end = match.start(), match.end()
            while start < end and text[start] in " \t\r\n":
                start += 1
            while end > start and text[end - 1] in " \t\r\n.!?:؛،":
                end -= 1
            if end <= start:
                continue
            if _overlaps((start, end), date_spans) or _overlaps((start, end), duration_spans):
                # Date/duration phrases are never commitments on their own.
                if not re.search(r"[A-Za-z\u0600-\u06FF]", text[start:end]):
                    continue
            if any(
                start >= existing["start"] and end <= existing["end"]
                for existing in commitments
            ):
                continue
            commitments.append({"kind": "commitment", "start": start, "end": end, "raw": text[start:end]})
    facts.extend(commitments)
    return {
        "facts": facts,
        "placeholderSpans": placeholder_spans,
        "dateSpans": date_spans,
        "durationSpans": duration_spans,
        "numberSpans": number_spans,
        "commitmentSpans": [(item["start"], item["end"]) for item in commitments],
        "factSpans": fact_spans,
    }


def _norm_token(raw: str) -> str:
    token = ascii_digits(raw).strip()
    if not token:
        return ""
    if any("\u0600" <= ch <= "\u06FF" for ch in token):
        value = hybrid_common.normalize_arabic_search(token)
        if len(value) > 2 and value[0] in ("و", "ف"):
            value = value[1:]
        if len(value) > 3 and value.startswith("سا"):
            value = value[1:]
        elif len(value) > 3 and value.startswith("سن"):
            value = value[1:]
        if len(value) > 3 and value.startswith("ال"):
            value = value[2:]
        return value
    value = token.lower().replace("’", "'")
    if value.endswith("'s") and len(value) > 3:
        value = value[:-2]
    if len(value) > 6 and value.endswith("ing"):
        value = value[:-3]
    elif len(value) > 5 and value.endswith("ed"):
        value = value[:-2]
    elif len(value) > 4 and value.endswith("es"):
        value = value[:-2]
    elif len(value) > 4 and value.endswith("s"):
        value = value[:-1]
    return value


def _content_tokens(text: str) -> list[str]:
    tokens: list[str] = []
    for raw in _TOKEN_RE.findall(text or ""):
        normalized = _norm_token(raw)
        if not normalized or normalized.isdigit():
            continue
        if normalized in _STOPWORDS:
            continue
        tokens.append(normalized)
    return tokens


def _masked_text(text: str, spans: list[tuple[int, int]]) -> str:
    if not spans:
        return text
    chars = list(text)
    for start, end in spans:
        for index in range(max(0, start), min(len(chars), end)):
            chars[index] = " "
    return "".join(chars)


def _collect_allowed(
    request: str, suggestions: list[str]
) -> dict[str, Any]:
    texts = [request or ""] + [item for item in suggestions if isinstance(item, str)]
    dates: list[dict[str, Any]] = []
    durations: set[str] = set()
    numbers: set[str] = set()
    for text in texts:
        scan = _scan_field(text)
        for fact in scan["facts"]:
            if fact["kind"] == "date":
                dates.append(fact["canonical"])
            elif fact["kind"] == "duration":
                durations.add(str(fact["canonical"]))
            elif fact["kind"] == "number":
                numbers.add(str(fact["canonical"]))
    allowed_tokens: set[str] = set()
    for text in texts:
        without_placeholders = _PLACEHOLDER_RE.sub(" ", text)
        allowed_tokens.update(_content_tokens(without_placeholders))
    return {
        "dates": dates,
        "durations": durations,
        "numbers": numbers,
        "tokens": allowed_tokens,
    }


def _fact_traced(
    kind: str,
    canonical: Any,
    allowed: dict[str, Any],
    request_allowed: dict[str, Any] | None = None,
    suggestions_allowed: dict[str, Any] | None = None,
) -> tuple[bool, str | None]:
    if kind == "date":
        if request_allowed is not None and _date_matches(canonical, request_allowed["dates"]):
            return True, "request"
        if suggestions_allowed is not None and _date_matches(canonical, suggestions_allowed["dates"]):
            return True, "suggestion"
        return False, None
    if kind == "duration":
        value = str(canonical)
        if request_allowed is not None and value in request_allowed["durations"]:
            return True, "request"
        if suggestions_allowed is not None and value in suggestions_allowed["durations"]:
            return True, "suggestion"
        return False, None
    if kind == "number":
        value = str(canonical)
        if request_allowed is not None and value in request_allowed["numbers"]:
            return True, "request"
        if suggestions_allowed is not None and value in suggestions_allowed["numbers"]:
            return True, "suggestion"
        return False, None
    return False, None


def _split_body_signature(body: str, signature: str) -> tuple[str, str]:
    body_lf = (body or "").replace("\r\n", "\n")
    sig_lf = (signature or "").replace("\r\n", "\n").strip()
    if sig_lf:
        stripped = body_lf.rstrip()
        if stripped.endswith(sig_lf):
            return stripped[: len(stripped) - len(sig_lf)].rstrip(), sig_lf
    return body_lf, ""


def _check_option(
    option: dict[str, Any],
    *,
    allowed: dict[str, Any],
    request_allowed: dict[str, Any],
    suggestions_allowed: dict[str, Any],
) -> dict[str, Any]:
    subject = str(option.get("subject") or "")
    body = str(option.get("body") or "")
    signature = str(option.get("signature") or "")
    content_body, body_signature = _split_body_signature(body, signature)

    field_scans = [
        ("subject", subject, _scan_field(subject)),
        ("body", content_body, _scan_field(content_body)),
    ]
    raw_issues: list[dict[str, Any]] = []
    traced: list[dict[str, str]] = []

    for field, text, scan in field_scans:
        untraced_commitments = []
        for fact in scan["facts"]:
            kind = fact["kind"]
            if kind == "commitment":
                # Remove nested fact spans from the clause before checking
                # content words against the request/suggestions vocabulary.
                nested_spans = [
                    (max(0, start - fact["start"]), min(fact["end"] - fact["start"], end - fact["start"]))
                    for start, end in scan["factSpans"]
                    if start >= fact["start"] and end <= fact["end"]
                ]
                clause_masked = _masked_text(fact["raw"], nested_spans)
                clause_clean = _PLACEHOLDER_RE.sub(" ", clause_masked)
                tokens = _content_tokens(clause_clean)
                missing = [token for token in tokens if token not in allowed["tokens"]]
                if tokens and missing:
                    untraced_commitments.append(fact)
                continue
            is_traced, source = _fact_traced(
                kind,
                fact["canonical"],
                allowed,
                request_allowed,
                suggestions_allowed,
            )
            if is_traced:
                if kind == "date":
                    label = str(fact["raw"])
                else:
                    label = str(fact["canonical"])
                traced.append({"kind": kind, "text": label, "source": source or "request"})
                continue
            raw_issues.append(
                {
                    "field": field,
                    "start": fact["start"],
                    "end": fact["end"],
                    "kind": kind,
                    "code": f"untraced_{kind}",
                }
            )
        for fact in untraced_commitments:
            # Drop nested untraced facts that will be removed with the clause.
            raw_issues = [
                issue
                for issue in raw_issues
                if not (
                    issue["field"] == field
                    and issue["start"] >= fact["start"]
                    and issue["end"] <= fact["end"]
                )
            ]
            raw_issues.append(
                {
                    "field": field,
                    "start": fact["start"],
                    "end": fact["end"],
                    "kind": "commitment",
                    "code": "untraced_commitment",
                }
            )

    # Stable ordering: subject then body, then position.
    field_order = {"subject": 0, "body": 1}
    raw_issues.sort(key=lambda item: (field_order[item["field"]], item["start"]))

    counters: dict[str, int] = {}
    issues: list[dict[str, Any]] = []
    replacements: dict[str, list[tuple[int, int, str]]] = {"subject": [], "body": []}
    for item in raw_issues:
        kind = item["kind"]
        counters[kind] = counters.get(kind, 0) + 1
        placeholder = f"[{kind.upper()}_{counters[kind]}]"
        item["placeholder"] = placeholder
        replacements[item["field"]].append(
            (item["start"], item["end"], placeholder)
        )
        issues.append(
            {
                "code": item["code"],
                "kind": kind,
                "placeholder": placeholder,
                "message": (
                    f"{kind.capitalize()} does not trace to the Draft Request or accepted "
                    f"suggestions; replaced with {placeholder}."
                ),
            }
        )

    def apply_replacements(text: str, spans: list[tuple[int, int, str]]) -> str:
        result = text
        for start, end, placeholder in sorted(spans, key=lambda item: item[0], reverse=True):
            result = result[:start] + placeholder + result[end:]
        return result

    sanitized_subject = apply_replacements(subject, replacements["subject"])
    sanitized_content = apply_replacements(content_body, replacements["body"])
    if body_signature:
        sanitized_body = (
            f"{sanitized_content}\n\n{body_signature}"
            if sanitized_content.strip()
            else body_signature
        )
    else:
        sanitized_body = sanitized_content

    unresolved: list[str] = []
    for text in (sanitized_subject, sanitized_body):
        for match in _PLACEHOLDER_RE.finditer(text):
            token = match.group(0)
            if token not in unresolved:
                unresolved.append(token)

    return {
        "index": int(option.get("index") or 1),
        "passed": not issues,
        "issues": issues,
        "traced": traced,
        "sanitizedSubject": sanitized_subject,
        "sanitizedBody": sanitized_body,
        "unresolvedPlaceholders": unresolved,
    }


def check_payload(payload: dict[str, Any]) -> dict[str, Any]:
    if not isinstance(payload, dict):
        return _error("invalid_payload")
    options_raw = payload.get("options")
    if not isinstance(options_raw, list) or not options_raw:
        return _error("invalid_options")
    request = str(payload.get("request") or "")
    suggestions_raw = payload.get("acceptedSuggestions") or []
    if not isinstance(suggestions_raw, list):
        return _error("invalid_suggestions")
    suggestions: list[str] = []
    for item in suggestions_raw:
        if isinstance(item, str):
            suggestions.append(item)
        elif isinstance(item, dict):
            for key in ("value", "text", "answerPattern", "customAnswer", "label"):
                value = item.get(key)
                if isinstance(value, str) and value.strip():
                    suggestions.append(value)
    request_allowed = _collect_allowed(request, [])
    suggestions_allowed = _collect_allowed("\n".join(suggestions), [])
    allowed = _collect_allowed(request, suggestions)

    option_results: list[dict[str, Any]] = []
    for position, raw_option in enumerate(options_raw, start=1):
        if not isinstance(raw_option, dict):
            return _error("invalid_options")
        option = dict(raw_option)
        option["index"] = int(raw_option.get("index") or position)
        option_results.append(
            _check_option(
                option,
                allowed=allowed,
                request_allowed=request_allowed,
                suggestions_allowed=suggestions_allowed,
            )
        )
    unresolved: list[str] = []
    for option in option_results:
        for token in option["unresolvedPlaceholders"]:
            if token not in unresolved:
                unresolved.append(token)
    passed = all(option["passed"] for option in option_results)
    issue_count = sum(len(option["issues"]) for option in option_results)
    summary = (
        f"Fact Check passed for all {len(option_results)} Options."
        if passed
        else f"Fact Check found {issue_count} untraced fact(s) across {len(option_results)} Options."
    )
    return {
        "status": "ok",
        "passed": passed,
        "optionCount": len(option_results),
        "options": option_results,
        "unresolvedPlaceholders": unresolved,
        "summary": summary,
    }


def parse_args(argv: list[str] | None) -> dict[str, Any]:
    args = list(sys.argv[1:] if argv is None else argv)
    options: dict[str, Any] = {"workspace": None, "input": None}
    index = 0
    while index < len(args):
        token = args[index]
        if token in ("--workspace", "--input") and index + 1 < len(args):
            options[token[2:]] = args[index + 1]
            index += 2
            continue
        if token.startswith("--workspace="):
            options["workspace"] = token.split("=", 1)[1]
            index += 1
            continue
        if token.startswith("--input="):
            options["input"] = token.split("=", 1)[1]
            index += 1
            continue
        raise ValueError("unknown argument")
    if not options["input"]:
        raise ValueError("input required")
    return options


def main(argv: list[str] | None) -> int:
    options = parse_args(argv)
    try:
        payload = json.loads(
            Path(options["input"]).read_text(encoding="utf-8-sig")
        )
    except (OSError, ValueError):
        result = _error("invalid_payload")
    else:
        result = check_payload(payload)
    safe_print(json.dumps(result, ensure_ascii=False, sort_keys=True))
    return 0 if result.get("status") == "ok" else 1


if __name__ == "__main__":
    raise SystemExit(run_safely(main))
