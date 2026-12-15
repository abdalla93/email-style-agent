"""Shared deterministic rules for email types, variations, tone, and seeds.

Ticket 12 (Stage 4.4/4.5). Pure helpers over Safe Zone redacted email fields
plus the seeded avoid-phrase list and the reply-type alignment map. No file or
network access happens here; ``email_types.py`` owns Workspace reads/writes.
"""

from __future__ import annotations

import re
from typing import Any

import hybrid_common
import recipient_common as recipient_common_lib

THIN_BELOW_EMAILS = 8
PROFILE_LANGUAGES = ("en", "ar", "mixed")
SHORT_WORDS = 40
MEDIUM_WORDS = 150

# Canonical email-type taxonomy. Order is the deterministic tie-break priority
# and mirrors reply.rs's classifier precedence so reply types map cleanly.
EMAIL_TYPE_DEFS: tuple[dict[str, Any], ...] = (
    {
        "id": "payment",
        "label": "Payment / invoice",
        "keywords_en": (
            "invoice",
            "invoices",
            "payment",
            "payments",
            "pay",
            "paid",
            "quote",
            "quotation",
            "receipt",
            "refund",
            "billing",
            "bank transfer",
            "amount due",
            "price",
            "fee",
            "fees",
        ),
        "keywords_ar": (
            "فاتورة",
            "فواتير",
            "دفع",
            "سداد",
            "سعر",
            "أسعار",
            "ثمن",
            "مبلغ",
            "تحويل",
            "إيصال",
            "استرداد",
            "رسوم",
        ),
    },
    {
        "id": "scheduling",
        "label": "Scheduling / meeting",
        "keywords_en": (
            "meeting",
            "meetings",
            "schedule",
            "reschedule",
            "appointment",
            "calendar",
            "availability",
            "available",
            "time slot",
            "call",
            "zoom",
            "teams",
        ),
        "keywords_ar": (
            "اجتماع",
            "اجتماعات",
            "موعد",
            "ميعاد",
            "مواعيد",
            "جدول",
            "متاح",
            "لقاء",
            "مكالمة",
        ),
    },
    {
        "id": "follow_up",
        "label": "Follow-up / status",
        "keywords_en": (
            "follow up",
            "follow-up",
            "followup",
            "following up",
            "reminder",
            "status update",
            "checking in",
            "any update",
            "any news",
            "progress",
        ),
        "keywords_ar": (
            "متابعة",
            "تذكير",
            "تحديث",
            "استفسار",
            "تذكرة",
        ),
    },
    {
        "id": "request",
        "label": "Request / information",
        "keywords_en": (
            "please",
            "kindly",
            "could you",
            "can you",
            "would you",
            "confirm",
            "send",
            "provide",
            "review",
            "approve",
            "share",
            "request",
            "require",
            "attach",
            "attached",
            "need",
        ),
        "keywords_ar": (
            "يرجى",
            "من فضلك",
            "برجاء",
            "ممكن",
            "أرسل",
            "ارسل",
            "أكد",
            "اكد",
            "راجع",
            "وافق",
            "نحتاج",
            "مطلوب",
            "نرجو",
            "أرفق",
            "ارفق",
        ),
    },
    {
        "id": "acknowledgement",
        "label": "Acknowledgement / thanks",
        "keywords_en": (
            "thank you",
            "thanks",
            "thank",
            "acknowledge",
            "acknowledged",
            "appreciate",
            "appreciated",
            "received",
            "well received",
            "noted",
        ),
        "keywords_ar": (
            "شكرا",
            "شكراً",
            "مشكور",
            "جزاك",
            "تم الاستلام",
            "استلمت",
            "تقديري",
        ),
    },
    {
        "id": "general",
        "label": "General",
        "keywords_en": (),
        "keywords_ar": (),
    },
)

EMAIL_TYPE_ORDER: tuple[str, ...] = tuple(entry["id"] for entry in EMAIL_TYPE_DEFS)
EMAIL_TYPE_LABELS: dict[str, str] = {
    entry["id"]: str(entry["label"]) for entry in EMAIL_TYPE_DEFS
}

# Ticket 17 reply.rs reply_* ids -> canonical email type ids. Both sides can
# reuse the same canonical taxonomy in ticket 18.
REPLY_TYPE_TO_EMAIL_TYPE: dict[str, str] = {
    "reply_payment": "payment",
    "reply_schedule": "scheduling",
    "reply_followup": "follow_up",
    "reply_request": "request",
    "reply_acknowledgement": "acknowledgement",
    "reply_general": "general",
}
EMAIL_TYPE_TO_REPLY_TYPE: dict[str, str] = {
    canonical: reply for reply, canonical in REPLY_TYPE_TO_EMAIL_TYPE.items()
}

TONE_VALUES: tuple[str, ...] = ("friendly", "neutral", "urgent", "angry")

_ANGRY_EN = (
    "angry",
    "unacceptable",
    "disappointed",
    "frustrated",
    "upset",
    "complaint",
    "escalate",
    "not acceptable",
    "this is ridiculous",
)
_ANGRY_AR = (
    "غير مقبول",
    "مخيب",
    "شكوى",
    "استياء",
    "احتجاج",
    "زعلان",
    "غاضب",
    "سيء",
)
_URGENT_EN = (
    "urgent",
    "asap",
    "immediately",
    "right away",
    "overdue",
    "emergency",
    "time sensitive",
    "time-sensitive",
    "due today",
    "by end of day",
)
_URGENT_AR = ("عاجل", "فورا", "فوراً", "ضروري", "بسرعة", "سرعة", "هام")
_FRIENDLY_EN = (
    "thanks",
    "thank you",
    "appreciate",
    "hope you",
    "happy to",
    "glad",
    "great",
    "lovely",
    "cheers",
    "best wishes",
    "warm regards",
)
_FRIENDLY_AR = (
    "شكرا",
    "شكراً",
    "يسعدني",
    "تقديري",
    "تحياتي",
    "أهلا",
    "مرحبا",
    "عزيزي",
    "عزيزتي",
    "ممتاز",
    "رائع",
)

_EMOJI_RE = re.compile("[\U0001f000-\U0001faff\u2600-\u27bf]")
_BULLET_LINE_RE = re.compile(r"^\s*(?:[-*•]|\d+[.)])\s+")
_PERSON_NUMBER_RE = re.compile(r"<PERSON_\d+>")
_ORG_NUMBER_RE = re.compile(r"<ORG_\d+>")
_WHITESPACE_RE = re.compile(r"\s+")

# Generic AI-sounding openers and closers, English and Arabic. Any phrase that
# appears in the user's Safe Zone learning mail is removed by email_types.py.
AVOID_PHRASES: tuple[str, ...] = (
    "I hope this email finds you well",
    "I hope this message finds you well",
    "I hope you are doing well",
    "Hope this email finds you well",
    "I hope this finds you well",
    "I trust this email finds you well",
    "I hope you're having a great week",
    "I am reaching out to",
    "I wanted to reach out",
    "I am writing to inform you",
    "In today's fast-paced world",
    "I hope this helps",
    "I look forward to hearing from you",
    "I look forward to your response",
    "Please do not hesitate to reach out",
    "Do not hesitate to reach out",
    "Please feel free to reach out",
    "Should you have any questions, please feel free to contact me",
    "Let me know if you need anything else",
    "Thank you for your time and consideration",
    "Thank you for your understanding",
    "I would be happy to assist",
    "أتمنى أن تكون بخير",
    "أتمنى أن تكونوا بأفضل حال",
    "أتمنى أن يصلك هذا البريد وأنت بخير",
    "آمل أن تجدك هذه الرسالة بخير",
    "آمل أن تكون رسالتي تجدك في أفضل حال",
    "يسعدني أن أتواصل معك بخصوص",
    "في عالمنا سريع الخطى اليوم",
    "لا تتردد في التواصل معي",
    "لا تترددوا في التواصل معنا",
    "إذا كان لديك أي استفسارات، فلا تتردد في التواصل معي",
    "أتطلع إلى ردكم الكريم",
    "أتطلع إلى سماع ردكم",
    "شكرًا مقدمًا على تفهمك",
    "شكرًا لك على وقتك واهتمامك",
    "أتمنى أن يكون هذا مفيدًا",
    "يسعدني مساعدتكم في أي وقت",
    "نحن هنا لخدمتكم",
    "أتمنى لك يومًا سعيدًا",
)


def normalize_text(text: Any) -> str:
    """Normalize for matching: Arabic search normalization + lowercase + spaces."""
    value = hybrid_common.normalize_arabic_search(str(text or ""))
    return _WHITESPACE_RE.sub(" ", value).strip().lower()


def normalize_phrase(phrase: str) -> str:
    return normalize_text(phrase)


def normalize_language(value: Any) -> str:
    language = str(value or "").strip().lower()
    if language in PROFILE_LANGUAGES:
        return language
    return "mixed"


def language_label(language: str) -> str:
    return {"en": "English", "ar": "Arabic", "mixed": "Mixed"}.get(language, language)


def _compile_keywords() -> dict[str, list[tuple[re.Pattern[str], str]]]:
    compiled: dict[str, list[tuple[re.Pattern[str], str]]] = {}
    for entry in EMAIL_TYPE_DEFS:
        patterns: list[tuple[re.Pattern[str], str]] = []
        for keyword in tuple(entry["keywords_en"]) + tuple(entry["keywords_ar"]):
            normalized = normalize_text(keyword)
            if not normalized:
                continue
            if re.fullmatch(r"[a-z0-9'\- ]+", normalized):
                escaped = re.escape(normalized)
                escaped = escaped.replace(r"\ ", r"\s+")
                pattern = re.compile(rf"(?<![a-z0-9]){escaped}(?![a-z0-9])")
            else:
                pattern = re.compile(re.escape(normalized))
            patterns.append((pattern, normalized))
        compiled[str(entry["id"])] = patterns
    return compiled


_TYPE_KEYWORDS = _compile_keywords()


def _contains_any(text: str, needles: tuple[str, ...]) -> bool:
    lowered = normalize_text(text)
    return any(normalize_text(needle) in lowered for needle in needles)


def classify_type(record: dict[str, Any]) -> str:
    """Deterministic email-type classification with fixed priority tie-break."""
    subject = normalize_text(record.get("subject"))
    body = normalize_text(record.get("body"))
    best_id = "general"
    best_score = 0
    for type_id in EMAIL_TYPE_ORDER:
        if type_id == "general":
            continue
        score = 0
        for pattern, _keyword in _TYPE_KEYWORDS[type_id]:
            score += 2 * len(pattern.findall(subject))
            score += len(pattern.findall(body))
        if score > best_score:
            best_score = score
            best_id = type_id
    return best_id


def classify_tone(record: dict[str, Any]) -> str:
    """Deterministic tone: angry > urgent > friendly > neutral."""
    text = "\n".join(
        str(record.get(field) or "")
        for field in ("subject", "greeting", "body", "signoff")
    )
    lowered = normalize_text(text)
    if _contains_any(lowered, _ANGRY_AR) or _contains_any(lowered, _ANGRY_EN):
        return "angry"
    if _contains_any(lowered, _URGENT_AR) or _contains_any(lowered, _URGENT_EN):
        return "urgent"
    if (
        _contains_any(lowered, _FRIENDLY_AR)
        or _contains_any(lowered, _FRIENDLY_EN)
        or "!" in text
        or _EMOJI_RE.search(text)
    ):
        return "friendly"
    return "neutral"


def word_count(record: dict[str, Any]) -> int:
    try:
        stored = int(record.get("length_words") or 0)
    except (TypeError, ValueError):
        stored = 0
    if stored > 0:
        return stored
    return len(str(record.get("body") or "").split())


def length_bucket(words: int) -> str:
    if words < SHORT_WORDS:
        return "short"
    if words < MEDIUM_WORDS:
        return "medium"
    return "long"


def greeting_kind(greeting: str) -> str:
    value = str(greeting or "").strip()
    if not value:
        return "none"
    if recipient_common_lib.FORMAL_GREETING_RE.match(value):
        return "formal"
    if recipient_common_lib.CASUAL_GREETING_RE.match(value):
        return "casual"
    return "plain"


def signoff_kind(signoff: str) -> str:
    value = str(signoff or "").strip()
    if not value:
        return "none"
    if recipient_common_lib.FORMAL_SIGNOFF_RE.match(value):
        return "formal"
    if recipient_common_lib.CASUAL_SIGNOFF_RE.match(value):
        return "casual"
    return "plain"


def has_bullets(body: str) -> bool:
    return any(_BULLET_LINE_RE.match(line) for line in str(body or "").splitlines())


def has_question(body: str) -> bool:
    value = str(body or "")
    return "?" in value or "\u061f" in value


def paragraph_count(body: str) -> int:
    value = str(body or "").strip()
    if not value:
        return 0
    parts = [part for part in re.split(r"\n\s*\n", value) if part.strip()]
    return max(1, len(parts))


def variation_key(record: dict[str, Any]) -> tuple[str, str, str, str, str]:
    return (
        length_bucket(word_count(record)),
        greeting_kind(str(record.get("greeting") or "")),
        signoff_kind(str(record.get("signoff") or "")),
        "q" if has_question(str(record.get("body") or "")) else "s",
        "list" if has_bullets(str(record.get("body") or "")) else "prose",
    )


def key_slug(key: tuple[str, str, str, str, str]) -> str:
    return "-".join(key)


def key_distance(
    left: tuple[str, str, str, str, str], right: tuple[str, str, str, str, str]
) -> int:
    return sum(1 for a, b in zip(left, right) if a != b)


def _percentile(ordered: list[float], percent: float) -> float:
    if not ordered:
        return 0.0
    if len(ordered) == 1:
        return float(ordered[0])
    rank = (len(ordered) - 1) * percent / 100.0
    low = int(rank)
    high = min(low + 1, len(ordered) - 1)
    if low == high:
        return float(ordered[low])
    return ordered[low] + (rank - low) * (ordered[high] - ordered[low])


def length_range(records: list[dict[str, Any]]) -> tuple[float, float]:
    values = sorted(float(word_count(record)) for record in records)
    return (
        round(_percentile(values, 10), 1),
        round(_percentile(values, 90), 1),
    )


def _pattern(text: str, limit: int = 140) -> str:
    value = _WHITESPACE_RE.sub(" ", str(text or "")).strip()
    value = _PERSON_NUMBER_RE.sub("<PERSON>", value)
    value = _ORG_NUMBER_RE.sub("<ORG>", value)
    return value[:limit]


def _most_common_pattern(values: list[str]) -> str:
    counts: dict[str, int] = {}
    for value in values:
        normalized = _pattern(value)
        if normalized:
            counts[normalized] = counts.get(normalized, 0) + 1
    if not counts:
        return "none"
    return sorted(counts.items(), key=lambda item: (-item[1], item[0]))[0][0]


def variation_name(key: tuple[str, str, str, str, str]) -> str:
    length, greeting, signoff, question, bullets = key
    length_word = {"short": "Short", "medium": "Standard", "long": "Detailed"}[length]
    greeting_word = {
        "formal": "formal",
        "casual": "casual",
        "plain": "plain",
        "none": "no-greeting",
    }[greeting]
    if question == "q" and bullets == "list":
        shape = "bulleted question"
    elif question == "q":
        shape = "question"
    elif bullets == "list":
        shape = "bulleted note"
    else:
        shape = "note"
    signoff_phrase = {
        "formal": "formal sign-off",
        "casual": "casual sign-off",
        "plain": "plain sign-off",
        "none": "no sign-off",
    }[signoff]
    return f"{length_word} {greeting_word} {shape}, {signoff_phrase}"


def variation_description(key: tuple[str, str, str, str, str]) -> str:
    length, greeting, signoff, question, bullets = key
    length_adj = {"short": "Short", "medium": "Standard-length", "long": "Detailed"}[length]
    greeting_phrase = {
        "formal": "a formal greeting",
        "casual": "a casual greeting",
        "plain": "a plain greeting",
        "none": "no greeting",
    }[greeting]
    body_bits = []
    if question == "q":
        body_bits.append("a direct question")
    if bullets == "list":
        body_bits.append("a bulleted list")
    if not body_bits:
        body_bits.append("plain prose")
    signoff_phrase = {
        "formal": "a formal sign-off",
        "casual": "a casual sign-off",
        "plain": "a plain sign-off",
        "none": "no sign-off",
    }[signoff]
    return (
        f"{length_adj} email with {greeting_phrase}, "
        f"{' and '.join(body_bits)}, closing with {signoff_phrase}."
    )


def variation_skeleton(key: tuple[str, str, str, str, str], records: list[dict[str, Any]]) -> str:
    length, greeting, signoff, question, bullets = key
    greet_pattern = _most_common_pattern(
        [str(record.get("greeting") or "") for record in records]
    )
    if greet_pattern == "none":
        greet_pattern = "no greeting"
    signoff_pattern = _most_common_pattern(
        [str(record.get("signoff") or "") for record in records]
    )
    if signoff_pattern == "none":
        signoff_pattern = "no sign-off"
    paragraphs = sorted(paragraph_count(str(record.get("body") or "")) for record in records)
    median_paragraphs = paragraphs[len(paragraphs) // 2] if paragraphs else 1
    para_word = "paragraph" if median_paragraphs == 1 else "paragraphs"
    body_bits = [f"{median_paragraphs} {para_word}"]
    if question == "q":
        body_bits.append("direct question")
    if bullets == "list":
        body_bits.append("bulleted list")
    if question != "q" and bullets != "list":
        body_bits.append("plain statement")
    length_words = {"short": "short", "medium": "standard length", "long": "detailed"}[length]
    body_bits.append(length_words)
    return (
        f"Greeting: {greet_pattern} \u2192 "
        f"Body: {', '.join(body_bits)} \u2192 "
        f"Sign-off: {signoff_pattern}"
    )


def select_example_ids(records: list[dict[str, Any]], limit: int = 3) -> list[str]:
    if not records:
        return []
    lengths = sorted(float(word_count(record)) for record in records)
    mid = lengths[len(lengths) // 2] if len(lengths) % 2 == 1 else (
        lengths[len(lengths) // 2 - 1] + lengths[len(lengths) // 2]
    ) / 2.0
    ordered = sorted(
        records,
        key=lambda record: (
            abs(float(word_count(record)) - mid),
            str(record.get("id") or ""),
        ),
    )
    chosen = sorted(str(record.get("id") or "") for record in ordered[:limit])
    return [item for item in chosen if item]


def phrase_used(phrase: str, corpus_normalized: str) -> bool:
    normalized = normalize_phrase(phrase)
    return bool(normalized) and normalized in corpus_normalized
