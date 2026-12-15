"""Stage 7 reply every-question coverage verification (ticket 18).

Deterministically checks whether each reply Option answers every question or
request from the incoming email analysis. The helper is pure Safe Zone logic:
it reads only the JSON payload passed with ``--input`` (redacted question text
plus Option subjects/bodies), never reads the Private Zone, and never echoes
question text in its output. Missing questions are reported by 1-based index so
the App can map them back to the redacted intake analysis.

Matching rules (deterministic, EN + AR):

- Questions containing only stopwords / NONE markers are skipped.
- Placeholder tokens in a question must appear (same placeholder kind) in the
  Option, e.g. ``<AMOUNT_1>`` or ``[AMOUNT_1]`` satisfies amount.
- Remaining content tokens are lightly stemmed (English suffixes/irregular
  verbs, Arabic normalization with common prefixes removed) and matched by
  exact token or shared prefix (length >= 3).
- An Option answers a question when at least half of its content tokens match
  and all required question placeholder kinds are present.

Usage:
    python scripts/reply_coverage.py --workspace <dir> --input <payload.json>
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

COVERAGE_THRESHOLD = 0.5
MIN_PREFIX = 3
MAX_OPTIONS = 20
MAX_QUESTIONS = 200
MAX_TEXT_CHARS = 20_000

_PLACEHOLDER_RE = re.compile(r"<([A-Za-z][A-Za-z0-9_]*?)(?:_\d+)?>|\[([A-Za-z][A-Za-z0-9_]*?)(?:_\d+)?\]")
_TOKEN_RE = re.compile(
    r"<[A-Z][A-Z0-9_]*(?:_\d+)?>|\[[A-Z][A-Z0-9_]*(?:_\d+)?\]|[A-Za-z0-9\u0600-\u06FF]+"
)
_ARABIC_RE = re.compile(r"[\u0600-\u06FF]")

_STOPWORDS = {
    "a", "an", "the", "and", "or", "but", "if", "then", "than", "so", "to",
    "of", "in", "on", "at", "by", "for", "from", "with", "about", "as", "is",
    "are", "was", "were", "be", "been", "being", "am", "do", "does", "did",
    "can", "could", "should", "would", "will", "shall", "may", "might",
    "must", "i", "me", "my", "we", "our", "you", "your", "yours", "he",
    "she", "it", "its", "they", "them", "their", "this", "that", "these",
    "those", "what", "when", "where", "who", "how", "why", "which", "please",
    "kindly", "hi", "hello", "dear", "thanks", "thank", "have", "has", "had",
    "also", "just", "now", "very", "much", "many", "any", "all", "some",
    "none", "n/a", "na", "ok", "okay",
    "في", "من", "على", "الى", "إلى", "عن", "مع", "أن", "ان", "ما", "ماذا",
    "هل", "كيف", "متى", "أين", "هذا", "هذه", "ذلك", "التي", "الذي", "و",
    "أو", "ثم", "يا", "لو", "سمحت", "فضلك", "يرجى", "رجاء", "برجاء", "يمكنك",
    "أنت", "انت", "انا", "أنا", "نحن", "هو", "هي", "هم", "كان", "كانت",
}

_IRREGULAR = {
    "sent": "send",
    "sending": "send",
    "resend": "send",
    "forwarded": "send",
    "forwarding": "send",
    "attached": "attach",
    "attaching": "attach",
    "copies": "copy",
    "paid": "pay",
    "paying": "pay",
    "approved": "approve",
    "approving": "approve",
    "confirming": "confirm",
    "confirmed": "confirm",
    "delivered": "deliver",
    "delivering": "deliver",
    "signed": "sign",
    "signing": "sign",
    "received": "receive",
    "receiving": "receive",
}


def _error(code: str) -> dict[str, Any]:
    return {"status": "error", "code": code}


# Small bilingual concept map so coverage verification still works when the
# user overrides the reply language (e.g. Arabic incoming questions answered
# by English Options, or vice versa). Keys are already normalized/stemmed forms.
_CONCEPT_MAP = {
    # English stems
    "invoice": "invoice",
    "invoices": "invoice",
    "payment": "payment",
    "pay": "payment",
    "paid": "payment",
    "confirm": "confirm",
    "approve": "confirm",
    "approval": "confirm",
    "approv": "confirm",
    "send": "send",
    "share": "send",
    "provide": "send",
    "submit": "send",
    "attach": "send",
    "copy": "copy",
    "sign": "sign",
    "signature": "sign",
    "amount": "amount",
    "price": "amount",
    "quote": "amount",
    "cost": "amount",
    "budget": "amount",
    "fee": "amount",
    "deadline": "deadline",
    "date": "deadline",
    "due": "deadline",
    "deliver": "delivery",
    "delivery": "delivery",
    "report": "report",
    "meeting": "meeting",
    "meet": "meeting",
    "schedule": "meeting",
    "call": "contact",
    "phone": "contact",
    "contact": "contact",
    "address": "contact",
    "available": "available",
    "availability": "available",
    "document": "document",
    "file": "document",
    "attachment": "document",
    "policy": "policy",
    "refund": "refund",
    "order": "order",
    "quantity": "quantity",
    "discount": "discount",
    "time": "time",
    "timeline": "time",
    # Arabic normalized/stripped forms
    "فاتوره": "invoice",
    "فواتير": "invoice",
    "دفع": "payment",
    "سداد": "payment",
    "مدفوع": "payment",
    "مدفوعه": "payment",
    "تاكيد": "confirm",
    "اكد": "confirm",
    "موافقه": "confirm",
    "موافق": "confirm",
    "معتمد": "confirm",
    "معتمده": "confirm",
    "وافق": "confirm",
    "رسال": "send",
    "رسلت": "send",
    "رسل": "send",
    "ارسال": "send",
    "ارسل": "send",
    "نسخه": "copy",
    "نسخ": "copy",
    "موقع": "sign",
    "موقعه": "sign",
    "توقيع": "sign",
    "مبلغ": "amount",
    "بمبلغ": "amount",
    "قيمه": "amount",
    "سعر": "amount",
    "تاريخ": "deadline",
    "موعد": "deadline",
    "مهله": "deadline",
    "تقرير": "report",
    "تسليم": "delivery",
    "توصيل": "delivery",
    "اجتماع": "meeting",
    "لقاء": "meeting",
    "متاح": "available",
    "متاحه": "available",
    "متوفر": "available",
    "ملف": "document",
    "مستند": "document",
    "تواصل": "contact",
    "هاتف": "contact",
    "اتصال": "contact",
    "سياسه": "policy",
    "استرداد": "refund",
    "طلب": "order",
    "كميه": "quantity",
    "خصم": "discount",
    "وقت": "time",
}


def _placeholder_kind(token: str) -> str:
    inner = token.strip("<>[]")
    inner = inner.split("_", 1)[0]
    return f"ph:{inner.lower()}"


def _stem_english(value: str) -> str:
    if value in _IRREGULAR:
        return _IRREGULAR[value]
    if len(value) > 4 and value.endswith("ies"):
        value = value[:-3] + "y"
    elif len(value) > 5 and value.endswith("ing"):
        value = value[:-3]
    elif len(value) > 4 and value.endswith("ed"):
        value = value[:-2]
    elif len(value) > 4 and value.endswith("es"):
        value = value[:-2]
    elif len(value) > 3 and value.endswith("s"):
        value = value[:-1]
    if value in _IRREGULAR:
        return _IRREGULAR[value]
    # Common nominalizations so payment/pay and confirmation/confirm share a
    # matchable stem.
    for suffix, replacement in (
        ("ation", ""),
        ("ment", ""),
        ("ness", ""),
    ):
        if len(value) > len(suffix) + 3 and value.endswith(suffix):
            value = value[: -len(suffix)] + replacement
            break
    return value


def _norm_word(raw: str) -> str:
    value = raw.strip()
    if not value:
        return ""
    if _ARABIC_RE.search(value):
        value = hybrid_common.normalize_arabic_search(value)
        if len(value) > 2 and value[0] in ("و", "ف"):
            value = value[1:]
        if len(value) > 3 and value.startswith("ال"):
            value = value[2:]
        # Future/verb prefix س / سا (e.g. سأرسل -> ارسل -> رسل).
        if len(value) > 4 and value.startswith("سا"):
            value = value[1:]
        if len(value) > 3 and value.startswith("س"):
            value = value[1:]
        if len(value) > 3 and value.startswith("ا"):
            value = value[1:]
        return _CONCEPT_MAP.get(value, value)
    value = value.lower().replace("’", "'")
    if value.endswith("'s") and len(value) > 3:
        value = value[:-2]
    value = _stem_english(value)
    return _CONCEPT_MAP.get(value, value)


def _tokenize(text: str) -> tuple[set[str], set[str]]:
    """Return (content_normalized_tokens, placeholder_kinds)."""
    tokens: set[str] = set()
    placeholders: set[str] = set()
    for raw in _TOKEN_RE.findall(text or ""):
        if raw.startswith("<") or raw.startswith("["):
            placeholders.add(_placeholder_kind(raw))
            continue
        if raw.isdigit():
            tokens.add(raw)
            continue
        normalized = _norm_word(raw)
        if not normalized or normalized in _STOPWORDS:
            continue
        if len(normalized) == 1 and not normalized.isdigit():
            continue
        tokens.add(normalized)
    return tokens, placeholders


def _token_matches(question_token: str, option_tokens: set[str]) -> bool:
    if question_token in option_tokens:
        return True
    if question_token.startswith("ph:") or question_token.isdigit():
        return False
    if len(question_token) < MIN_PREFIX:
        return False
    for candidate in option_tokens:
        if candidate.startswith("ph:") or candidate.isdigit():
            continue
        if len(candidate) < MIN_PREFIX:
            continue
        if candidate.startswith(question_token) or question_token.startswith(candidate):
            return True
    return False


def _question_is_empty(question: str) -> bool:
    cleaned = (question or "").strip().strip("*_-. :").lower()
    if not cleaned:
        return True
    if cleaned in ("none", "n/a", "na", "nil", "no questions", "no requests"):
        return True
    tokens, placeholders = _tokenize(question)
    return not tokens and not placeholders


def _check_option(
    option: dict[str, Any],
    index: int,
    questions: list[tuple[int, str]],
) -> dict[str, Any]:
    option_tokens, option_placeholders = _tokenize(
        f"{option.get('subject') or ''}\n{option.get('body') or ''}"
    )
    unanswered: list[int] = []
    issues: list[dict[str, str]] = []
    for question_index, question in questions:
        q_tokens, q_placeholders = _tokenize(question)
        missing_placeholders = sorted(q_placeholders - option_placeholders)
        matched = sum(1 for token in q_tokens if _token_matches(token, option_tokens))
        ratio = 1.0 if not q_tokens else matched / len(q_tokens)
        answered = not missing_placeholders and ratio >= COVERAGE_THRESHOLD
        if not answered:
            unanswered.append(question_index)
            issues.append(
                {
                    "code": "unanswered_question",
                    "message": f"Option {index} does not answer question {question_index}.",
                }
            )
    total = len(questions)
    return {
        "index": index,
        "passed": not unanswered,
        "answeredCount": total - len(unanswered),
        "totalQuestions": total,
        "unanswered": unanswered,
        "issues": issues,
    }


def check_payload(workspace: Path, payload: Any) -> dict[str, Any]:
    if not workspace.is_dir():
        return _error("workspace_missing")
    if not isinstance(payload, dict):
        return _error("invalid_payload")
    raw_questions = payload.get("questions")
    if raw_questions is None:
        raw_questions = []
    if not isinstance(raw_questions, list) or len(raw_questions) > MAX_QUESTIONS:
        return _error("invalid_questions")
    questions: list[tuple[int, str]] = []
    for position, item in enumerate(raw_questions, start=1):
        if not isinstance(item, str):
            return _error("invalid_questions")
        if len(item) > MAX_TEXT_CHARS:
            return _error("invalid_questions")
        if _question_is_empty(item):
            continue
        questions.append((position, item))

    raw_options = payload.get("options")
    if not isinstance(raw_options, list) or not raw_options or len(raw_options) > MAX_OPTIONS:
        return _error("invalid_options")

    option_results: list[dict[str, Any]] = []
    seen_indexes: set[int] = set()
    for position, raw_option in enumerate(raw_options, start=1):
        if not isinstance(raw_option, dict):
            return _error("invalid_options")
        index = position
        raw_index = raw_option.get("index")
        if isinstance(raw_index, int) and raw_index > 0:
            index = raw_index
        if index in seen_indexes:
            return _error("invalid_options")
        seen_indexes.add(index)
        subject = raw_option.get("subject")
        body = raw_option.get("body")
        if subject is not None and not isinstance(subject, str):
            return _error("invalid_options")
        if body is not None and not isinstance(body, str):
            return _error("invalid_options")
        if len(subject or "") > MAX_TEXT_CHARS or len(body or "") > MAX_TEXT_CHARS:
            return _error("invalid_options")
        option_results.append(_check_option(raw_option, index, questions))

    question_results: list[dict[str, Any]] = []
    for question_index, _question in questions:
        answered_by = [
            result["index"]
            for result in option_results
            if question_index not in result["unanswered"]
        ]
        missing_from = [
            result["index"]
            for result in option_results
            if question_index in result["unanswered"]
        ]
        question_results.append(
            {
                "index": question_index,
                "answeredBy": answered_by,
                "missingFrom": missing_from,
            }
        )

    passed = all(result["passed"] for result in option_results)
    total = len(questions)
    if passed:
        summary = (
            f"Coverage Check passed: all {len(option_results)} Options answer every "
            f"one of {total} question(s)/request(s)."
        )
    else:
        missed = sum(len(result["unanswered"]) for result in option_results)
        summary = (
            f"Coverage Check found {missed} unanswered question(s)/request(s) across "
            f"{len(option_results)} Options ({total} total question(s)/request(s))."
        )
    return {
        "status": "ok",
        "passed": passed,
        "totalQuestions": total,
        "options": option_results,
        "questions": question_results,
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
    if not options["workspace"]:
        raise ValueError("workspace required")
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
        result = check_payload(Path(options["workspace"]), payload)
    safe_print(json.dumps(result, ensure_ascii=False, sort_keys=True))
    return 0 if result.get("status") == "ok" else 1


if __name__ == "__main__":
    raise SystemExit(run_safely(main))
