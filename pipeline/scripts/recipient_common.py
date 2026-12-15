"""Shared deterministic helpers for Recipient Category inference and people notes.

Ticket 11 (Stage 4.2/4.3). All helpers are pure functions over Safe Zone
redacted email records plus a coarse domain TYPE derived locally from the
Private Zone address map. Display names, local-part semantics, addresses and
domains are never accepted or emitted here: callers pass only aggregate style
features and a domain type label, and every evidence string built here is
generic (aliases, categories, counts, percentages, type labels only).
"""

from __future__ import annotations

import base64
import hashlib
import re
from typing import Any, Iterable

STANDARD_CATEGORIES: tuple[str, ...] = (
    "manager",
    "colleague",
    "client",
    "vendor",
    "friend",
    "official",
)
UNKNOWN_CATEGORY = "unknown"
MIN_EMAILS_FOR_CATEGORY = 3
MIN_EMAILS_WITHOUT_DOMAIN = 5
MAX_CATEGORY_LABEL_LENGTH = 40
AMBIGUOUS_LOW = 0.45
AMBIGUOUS_HIGH = 0.55

_LABEL_RE = re.compile(r"^[\w][\w \-&'.]{0,39}$", re.UNICODE)
_PLACEHOLDER_RE = re.compile(r"<[A-Z][A-Z0-9_]*(?:_\d+)?>")
_PERSON_PLACEHOLDER_RE = re.compile(r"<PERSON_\d+>")
_ORG_PLACEHOLDER_RE = re.compile(r"<ORG_\d+>")
_EMOJI_RE = re.compile("[\U0001f000-\U0001faff\u2600-\u27bf]")

# Free / public mailbox providers. Used ONLY to classify a domain TYPE; the
# concrete domain never appears in any output.
FREE_MAIL_DOMAINS = frozenset(
    {
        "gmail.com",
        "googlemail.com",
        "yahoo.com",
        "ymail.com",
        "rocketmail.com",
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
        "pm.me",
        "zoho.com",
        "mail.com",
        "gmx.com",
        "gmx.net",
        "yandex.com",
        "yandex.ru",
    }
)

FORMAL_GREETING_RE = re.compile(
    r"^\s*(?:dear\b|to\s+whom\s+it\s+may\s+concern\b|good\s+(?:morning|afternoon|evening)\b|"
    r"greetings\b|تحية\s+طيبة|السلام\s+عليكم|السيد\b|السيدة\b|حضرة\b)",
    re.IGNORECASE,
)
CASUAL_GREETING_RE = re.compile(
    r"^\s*(?:hi\b|hello\b|hey\b|مرحب|أهلا|اهلا|عزيزي|عزيزتي|صباح\s+الخير|مساء\s+الخير)",
    re.IGNORECASE,
)
FORMAL_SIGNOFF_RE = re.compile(
    r"^\s*(?:best\s+regards|kind\s+regards|warm\s+regards|warmest\s+regards|regards\b|"
    r"sincerely|yours\s+(?:truly|faithfully|sincerely)|respectfully|"
    r"مع\s+التحية|مع\s+خالص\s+التحية|أطيب\s+التحيات|مع\s+أطيب\s+التمنيات|"
    r"مع\s+الشكر\s+والتقدير|وتقبلوا\s+تحياتي|كل\s+التقدير|والسلام\s+عليكم)",
    re.IGNORECASE,
)
CASUAL_SIGNOFF_RE = re.compile(
    r"^\s*(?:thanks\b|thank\s+you|many\s+thanks|cheers\b|best\b|talk\s+soon|"
    r"شكرا|شكراً|تحياتي|سلام|مخلصك)",
    re.IGNORECASE,
)
HONORIFIC_RE = re.compile(
    r"(?:\b(?:Dr|Mr|Mrs|Ms|Miss|Prof|Eng)\.)|"
    r"(?:(?:^|[\s،,.:])(?:أستاذة|أستاذ|دكتورة|دكتور|د\.|م\.|السيد|السيدة|حضرتك|"
    r"مهندسة|مهندس|سعادة|معالي|الشيخ)(?=\s|[،,.:]|$))",
    re.IGNORECASE,
)
VENDOR_KEYWORD_RE = re.compile(
    r"\b(?:invoice|invoices|payment|payments|quote|quotation|delivery|shipment|"
    r"shipments|order|orders|purchase|supplier|suppliers|receipt|billing|dispatch)\b|"
    r"فاتورة|فواتير|دفع|عرض\s+سعر|توريد|شحن|طلب|مشتريات|إيصال",
    re.IGNORECASE,
)
CLIENT_KEYWORD_RE = re.compile(
    r"\b(?:proposal|proposals|project|projects|requirements|scope|deliverable|"
    r"deliverables|client|clients|contract|contracts|approval|feedback|meeting|"
    r"meetings|onboarding|engagement)\b|"
    r"مشروع|متطلبات|تسليم|عميل|عقد|موافقة|اجتماع",
    re.IGNORECASE,
)


class CategoryValidationError(ValueError):
    """Raised when a category label fails validation; carries a safe code."""

    def __init__(self, code: str = "invalid_category") -> None:
        super().__init__(code)
        self.code = code


def recipient_alias_for(address: str) -> str:
    """Stable Recipient Alias for one address (same rule as parse.py)."""
    normalized = (address or "").strip().lower()
    digest = hashlib.sha256(normalized.encode("utf-8")).digest()
    encoded = base64.b32encode(digest).decode("ascii").rstrip("=").lower()
    return "rcpt_" + encoded[:10]


def classify_domain(domain: str, own_domains: Iterable[str] = ()) -> str:
    """Classify a recipient domain into a coarse TYPE label (never emitted)."""
    value = (domain or "").strip().lower().strip(".")
    if not value or "." not in value:
        return "unknown"
    own = {str(item).strip().lower().strip(".") for item in own_domains if item}
    if value in own:
        return "internal"
    if value in FREE_MAIL_DOMAINS:
        return "free"
    parts = value.split(".")
    tld = parts[-1]
    second = parts[-2] if len(parts) >= 3 else ""
    if tld in ("gov", "mil") or second in ("gov", "mil"):
        return "government"
    if tld == "edu" or second in ("edu", "ac"):
        return "education"
    if tld == "org" or second == "org":
        return "nonprofit"
    return "corporate"


def validate_category_label(
    raw: Any, *, allow_unknown: bool = False
) -> str:
    """Validate and normalize a user-facing Recipient Category label.

    Returns the normalized label or raises CategoryValidationError with a safe
    code (``invalid_category``). Labels are trimmed, single-line, <= 40 chars,
    start with a word character, and contain only word characters, spaces,
    ``-``, ``&``, ``'`` or ``.``. ``unknown`` stays reserved unless explicitly
    allowed (alias assignment to unknown).
    """
    if not isinstance(raw, str):
        raise CategoryValidationError("invalid_category")
    label = " ".join(raw.split())
    if not label or len(label) > MAX_CATEGORY_LABEL_LENGTH:
        raise CategoryValidationError("invalid_category")
    if not any(ch.isalnum() for ch in label):
        raise CategoryValidationError("invalid_category")
    if not _LABEL_RE.match(label):
        raise CategoryValidationError("invalid_category")
    if label.lower() in ("unknown", "uncategorized") and not allow_unknown:
        raise CategoryValidationError("invalid_category")
    if allow_unknown and label.lower() == "uncategorized":
        raise CategoryValidationError("invalid_category")
    return label


def _share(count: float, total: float) -> float:
    if total <= 0:
        return 0.0
    return round(float(count) / float(total), 4)


def _record_words(record: dict[str, Any]) -> int:
    try:
        stored = int(record.get("length_words") or 0)
    except (TypeError, ValueError):
        stored = 0
    if stored > 0:
        return stored
    return len(str(record.get("body") or "").split())


def compute_formality(style: dict[str, Any]) -> float:
    """Deterministic formality score in [0, 1] from aggregate style cues."""
    score = 0.5
    formal_greeting = float(style.get("formalGreetingShare") or 0.0)
    casual_greeting = float(style.get("casualGreetingShare") or 0.0)
    if formal_greeting > casual_greeting:
        score += 0.2
    elif casual_greeting > formal_greeting:
        score -= 0.2
    formal_signoff = float(style.get("formalSignoffShare") or 0.0)
    casual_signoff = float(style.get("casualSignoffShare") or 0.0)
    if formal_signoff > casual_signoff:
        score += 0.15
    elif casual_signoff > formal_signoff:
        score -= 0.15
    if float(style.get("honorificEmailShare") or 0.0) >= 0.3:
        score += 0.1
    mean_words = float(style.get("meanWords") or 0.0)
    if mean_words >= 60:
        score += 0.1
    elif mean_words < 25:
        score -= 0.1
    if (
        float(style.get("exclamationPerEmail") or 0.0) >= 0.5
        or float(style.get("emojiPerEmail") or 0.0) >= 0.3
    ):
        score -= 0.15
    return round(max(0.0, min(1.0, score)), 4)


def extract_style(records: list[dict[str, Any]]) -> dict[str, Any]:
    """Aggregate style features for one Recipient Alias (Safe Zone only)."""
    total = len(records)
    languages: dict[str, int] = {}
    words_total = 0
    formal_greeting = 0
    casual_greeting = 0
    formal_signoff = 0
    casual_signoff = 0
    honorific_emails = 0
    exclamation = 0
    emoji = 0
    questions = 0
    replies = 0
    cc_emails = 0
    vendor_emails = 0
    client_emails = 0
    for record in records:
        language = str(record.get("language") or "en").strip() or "en"
        languages[language] = languages.get(language, 0) + 1
        body = str(record.get("body") or "")
        greeting = str(record.get("greeting") or "").strip()
        signoff = str(record.get("signoff") or "").strip()
        words_total += _record_words(record)
        if greeting:
            if FORMAL_GREETING_RE.match(greeting):
                formal_greeting += 1
            elif CASUAL_GREETING_RE.match(greeting):
                casual_greeting += 1
        if signoff:
            if FORMAL_SIGNOFF_RE.match(signoff):
                formal_signoff += 1
            elif CASUAL_SIGNOFF_RE.match(signoff):
                casual_signoff += 1
        if HONORIFIC_RE.search("\n".join((greeting, body, signoff))):
            honorific_emails += 1
        exclamation += body.count("!") + greeting.count("!") + signoff.count("!")
        emoji += len(_EMOJI_RE.findall(body))
        if "?" in body or "؟" in body:
            questions += 1
        if record.get("is_reply"):
            replies += 1
        try:
            if int(record.get("cc_count") or 0) > 0:
                cc_emails += 1
        except (TypeError, ValueError):
            pass
        if VENDOR_KEYWORD_RE.search(body):
            vendor_emails += 1
        if CLIENT_KEYWORD_RE.search(body):
            client_emails += 1

    ordered_languages = sorted(languages.items(), key=lambda item: (-item[1], item[0]))
    dominant_language = ordered_languages[0][0] if ordered_languages else "unknown"
    style: dict[str, Any] = {
        "emailCount": total,
        "languages": dict(sorted(languages.items())),
        "dominantLanguage": dominant_language,
        "meanWords": round(words_total / total, 2) if total else 0.0,
        "formalGreetingShare": _share(formal_greeting, total),
        "casualGreetingShare": _share(casual_greeting, total),
        "formalSignoffShare": _share(formal_signoff, total),
        "casualSignoffShare": _share(casual_signoff, total),
        "honorificEmailShare": _share(honorific_emails, total),
        "exclamationPerEmail": _share(exclamation, total),
        "emojiPerEmail": _share(emoji, total),
        "questionRate": _share(questions, total),
        "replyShare": _share(replies, total),
        "ccShare": _share(cc_emails, total),
        "vendorSignalShare": _share(vendor_emails, total),
        "clientSignalShare": _share(client_emails, total),
    }
    formality = compute_formality(style)
    style["formalityScore"] = formality
    style["informalityScore"] = round(1.0 - formality, 4)
    return style


def register_for_formality(score: float) -> str:
    if score >= 0.65:
        return "formal"
    if score <= 0.35:
        return "casual"
    return "semi-formal"


def normalize_pattern(text: Any) -> str:
    """Normalize a redacted greeting/sign-off into a placeholder pattern."""
    value = " ".join(str(text or "").split())
    value = _PERSON_PLACEHOLDER_RE.sub("<PERSON>", value)
    value = _ORG_PLACEHOLDER_RE.sub("<ORG>", value)
    value = _PLACEHOLDER_RE.sub(lambda match: match.group(0), value)
    return value[:160]


def formality_value(style: dict[str, Any], default: float = 0.5) -> float:
    value = style.get("formalityScore")
    if value is None:
        return default
    try:
        return float(value)
    except (TypeError, ValueError):
        return default


def _tone_evidence(style: dict[str, Any]) -> list[str]:
    formality = formality_value(style)
    lines: list[str] = []
    if formality >= 0.65:
        lines.append("Tone: mostly formal (formal greetings/sign-offs, longer messages).")
    elif formality <= 0.35:
        lines.append(
            "Tone: mostly casual (casual greetings/sign-offs, shorter messages, emoji/exclamation)."
        )
    else:
        lines.append("Tone: mixed formality.")
    greeting_share = float(style.get("formalGreetingShare") or 0.0) + float(
        style.get("casualGreetingShare") or 0.0
    )
    if greeting_share > 0:
        lines.append(
            f"Formal greetings in {_percent(style.get('formalGreetingShare', 0.0))} of emails; "
            f"casual greetings in {_percent(style.get('casualGreetingShare', 0.0))}."
        )
    signoff_share = float(style.get("formalSignoffShare") or 0.0) + float(
        style.get("casualSignoffShare") or 0.0
    )
    if signoff_share > 0:
        lines.append(
            f"Formal sign-offs in {_percent(style.get('formalSignoffShare', 0.0))} of emails; "
            f"casual sign-offs in {_percent(style.get('casualSignoffShare', 0.0))}."
        )
    if float(style.get("honorificEmailShare") or 0.0) >= 0.3:
        lines.append(
            f"Honorifics/titles in {_percent(style.get('honorificEmailShare', 0.0))} of emails."
        )
    if float(style.get("exclamationPerEmail") or 0.0) >= 0.5 or float(
        style.get("emojiPerEmail") or 0.0
    ) >= 0.3:
        lines.append("Frequent exclamation marks or emoji.")
    return lines


def _percent(value: Any) -> str:
    return f"{round(float(value or 0.0) * 100)}%"


def _confidence_for(count: int, clear: bool, cap: str = "high") -> str:
    if count >= 5 and clear:
        level = "high"
    elif count >= 5 or clear:
        level = "medium"
    else:
        level = "low"
    if cap == "medium" and level == "high":
        return "medium"
    if cap == "low" and level in ("high", "medium"):
        return "low"
    return level


def _domain_evidence(domain_type: str) -> str:
    return {
        "internal": "Domain type: internal (same organization as the sender).",
        "free": "Domain type: free-mail provider.",
        "corporate": "Domain type: corporate/custom domain.",
        "government": "Domain type: government domain.",
        "education": "Domain type: education domain.",
        "nonprofit": "Domain type: organization (.org) domain.",
        "unknown": "Domain type: unknown (no private domain metadata).",
    }.get(domain_type, "Domain type: unknown (no private domain metadata).")


def infer_category(style: dict[str, Any], domain_type: str) -> dict[str, Any]:
    """Infer one Recipient Category from counts, tone and domain TYPE only.

    Returns ``{"category", "status", "confidence", "evidence"}``. Insufficient
    history (fewer than 3 emails, unknown domain with fewer than 5 emails) and
    conflicting/ambiguous cues yield category ``unknown`` with status ``thin``
    or ``unknown`` rather than a guess.
    """
    count = int(style.get("emailCount") or 0)
    formality = formality_value(style)
    vendor = float(style.get("vendorSignalShare") or 0.0)
    client = float(style.get("clientSignalShare") or 0.0)
    evidence: list[str] = [
        _domain_evidence(domain_type),
        f"History: {count} email(s) with this Recipient Alias.",
    ]
    evidence.extend(_tone_evidence(style))
    if vendor >= 0.4:
        evidence.append(f"Vendor-related wording in {_percent(vendor)} of emails.")
    if client >= 0.3:
        evidence.append(f"Client/project wording in {_percent(client)} of emails.")

    def result(
        category: str, status: str, confidence: str, extra: str | None = None
    ) -> dict[str, Any]:
        lines = list(evidence)
        if extra:
            lines.append(extra)
        return {
            "category": category,
            "status": status,
            "confidence": confidence,
            "evidence": lines,
        }

    if count < MIN_EMAILS_FOR_CATEGORY:
        return result(
            UNKNOWN_CATEGORY,
            "thin",
            "low",
            f"Thin history: fewer than {MIN_EMAILS_FOR_CATEGORY} emails; category marked unknown rather than guessed.",
        )

    ambiguous = AMBIGUOUS_LOW <= formality <= AMBIGUOUS_HIGH

    if domain_type == "internal":
        if ambiguous:
            return result(
                UNKNOWN_CATEGORY,
                "unknown",
                "low",
                "Conflicting formality cues on an internal domain; category marked unknown rather than guessed.",
            )
        if formality > AMBIGUOUS_HIGH:
            confidence = _confidence_for(count, formality >= 0.75)
            return result(
                "manager",
                "ok",
                confidence,
                "Internal domain plus formal tone suggests a manager.",
            )
        confidence = _confidence_for(count, formality <= 0.35)
        return result(
            "colleague",
            "ok",
            confidence,
            "Internal domain plus casual tone suggests a colleague.",
        )

    if domain_type in ("government", "education"):
        confidence = _confidence_for(count, formality >= 0.7 or formality <= 0.3)
        return result(
            "official",
            "ok",
            confidence,
            "Institutional domain suggests an official contact.",
        )

    if domain_type == "free":
        if vendor >= 0.4:
            confidence = _confidence_for(count, vendor >= 0.5, cap="medium")
            return result(
                "vendor",
                "ok",
                confidence,
                "Free-mail domain with vendor-related wording suggests a vendor contact.",
            )
        if formality > AMBIGUOUS_HIGH:
            confidence = _confidence_for(count, formality >= 0.7, cap="medium")
            return result(
                "client",
                "ok",
                confidence,
                "Free-mail domain with formal tone suggests a client contact.",
            )
        if formality < AMBIGUOUS_LOW:
            confidence = _confidence_for(count, formality <= 0.3)
            return result(
                "friend",
                "ok",
                confidence,
                "Free-mail domain with casual tone suggests a friend.",
            )
        return result(
            UNKNOWN_CATEGORY,
            "unknown",
            "low",
            "Conflicting formality cues on a free-mail domain; category marked unknown rather than guessed.",
        )

    if domain_type in ("corporate", "nonprofit"):
        if vendor >= 0.4:
            confidence = _confidence_for(count, vendor >= 0.5)
            return result(
                "vendor",
                "ok",
                confidence,
                "External organization domain with vendor-related wording suggests a vendor.",
            )
        if formality > AMBIGUOUS_HIGH or client >= 0.3:
            confidence = _confidence_for(count, formality >= 0.7 or client >= 0.4)
            return result(
                "client",
                "ok",
                confidence,
                "External organization domain with formal/project tone suggests a client.",
            )
        if formality < AMBIGUOUS_LOW:
            confidence = _confidence_for(count, formality <= 0.3, cap="medium")
            return result(
                "colleague",
                "ok",
                confidence,
                "External organization domain with casual tone suggests a collaborator/colleague.",
            )
        return result(
            UNKNOWN_CATEGORY,
            "unknown",
            "low",
            "Conflicting formality cues on an external domain; category marked unknown rather than guessed.",
        )

    # Unknown domain type (no Private Zone domain metadata mapped to this alias).
    if count < MIN_EMAILS_WITHOUT_DOMAIN:
        return result(
            UNKNOWN_CATEGORY,
            "thin",
            "low",
            f"No domain type metadata and fewer than {MIN_EMAILS_WITHOUT_DOMAIN} emails; category marked unknown rather than guessed.",
        )
    if vendor >= 0.4:
        return result(
            "vendor",
            "ok",
            _confidence_for(count, vendor >= 0.5, cap="medium"),
            "No domain type metadata; vendor-related wording suggests a vendor (low-certainty).",
        )
    if formality > AMBIGUOUS_HIGH:
        return result(
            "client",
            "ok",
            _confidence_for(count, formality >= 0.7, cap="medium"),
            "No domain type metadata; formal tone suggests a client (low-certainty).",
        )
    if formality < AMBIGUOUS_LOW:
        return result(
            "friend",
            "ok",
            _confidence_for(count, formality <= 0.3, cap="medium"),
            "No domain type metadata; casual tone suggests a friend (low-certainty).",
        )
    return result(
        UNKNOWN_CATEGORY,
        "unknown",
        "low",
        "No domain type metadata and conflicting tone cues; category marked unknown rather than guessed.",
    )


def is_placeholder_only(text: str) -> bool:
    return bool(_PLACEHOLDER_RE.fullmatch((text or "").strip()))
