"""Deterministic Voice Check for Draft Options (ticket 14, Stage 6 step 4a).

Checks every Option before it is shown:

- stripped word count inside the Variation's p10-p90 range (no inflation),
- greeting and sign-off among the ones the user uses for that language and
  recipient category (Safe Zone learning mail, stats top lists, people notes),
- no phrase from ``profile/avoid_phrases.txt``,
- no overuse of the user's recurring signature phrases beyond the observed
  per-email rate,
- no 8-word run shared with a single Exemplar,
- correct language and script habits (Arabic digit system, punctuation,
  honorifics, code-switching level) from the Safe Zone stats/profile,
- three Options differ meaningfully from each other,
- unresolved placeholders listed per Option,
- signature template appended verbatim and never generated.

Reads only Safe Zone files (``data/safe/`` and ``profile/``); never prints raw
private data. Usage:
    python scripts/voice_check.py --workspace <dir> --input <payload.json>
"""

from __future__ import annotations

import json
import math
import re
import sys
from pathlib import Path
from typing import Any

SCRIPTS_DIR = Path(__file__).resolve().parent
if str(SCRIPTS_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPTS_DIR))

from safe_print import run_safely, safe_print  # noqa: E402
import hybrid_common  # noqa: E402
import parse as parse_lib  # noqa: E402
import stats as stats_lib  # noqa: E402
import email_types_common as type_common  # noqa: E402

REDACTED_REL = "data/safe/emails_redacted.jsonl"
STATS_REL = "data/safe/stats/stats.json"
AVOID_REL = "profile/avoid_phrases.txt"
SIGNATURE_REL = "profile/signature_{lang}.txt"
PEOPLE_REL = "profile/people.json"
RECIPIENTS_STATE_REL = "profile/recipients_state.json"
LANGUAGE_VALUES = ("en", "ar", "mixed")
COPY_RUN_WORDS = 8
SIMILARITY_THRESHOLD = 0.80
REQUIRED_SIGNATURE_PHRASE_EMAILS = 3

_PLACEHOLDER_RE = re.compile(r"<[A-Z][A-Z0-9_]*(?:_\d+)?>|\[[A-Z][A-Z0-9_]*(?:_\d+)?\]")
_TOKEN_RE = re.compile(
    r"<[A-Z][A-Z0-9_]*(?:_\d+)?>|\[[A-Z][A-Z0-9_]*(?:_\d+)?\]|[A-Za-z0-9\u0600-\u06FF]+"
)
_WORD_RE = re.compile(r"[A-Za-z0-9\u0600-\u06FF]+")
_LATIN_WORD_RE = re.compile(r"[A-Za-z]{2,}")
_EMPTY_GREETING = ""
_STOPWORDS = {
    "a", "an", "the", "and", "or", "but", "if", "then", "so", "to", "of", "in",
    "on", "at", "by", "for", "from", "with", "about", "as", "is", "are", "was",
    "were", "be", "been", "being", "am", "do", "does", "did", "can", "could",
    "should", "would", "will", "shall", "may", "might", "must", "i", "me", "my",
    "we", "our", "you", "your", "he", "she", "it", "they", "them", "their",
    "this", "that", "these", "those", "what", "when", "where", "who", "how",
    "why", "which", "please", "hi", "hello", "dear", "thanks", "thank",
    "في", "من", "على", "الى", "إلى", "عن", "مع", "أن", "ان", "ما", "ماذا", "هل",
    "كيف", "متى", "أين", "هذا", "هذه", "ذلك", "التي", "الذي", "و", "أو", "ثم", "يا",
}


def _error(code: str) -> dict[str, Any]:
    return {"status": "error", "code": code}


def _read_json(path: Path) -> Any:
    if not path.is_file():
        return None
    try:
        return json.loads(path.read_text(encoding="utf-8-sig"))
    except (OSError, ValueError):
        return None


def _load_redacted(workspace: Path) -> list[dict[str, Any]]:
    path = workspace / REDACTED_REL
    if not path.is_file():
        return []
    try:
        text = path.read_text(encoding="utf-8")
    except OSError:
        return []
    rows: list[dict[str, Any]] = []
    for line in text.splitlines():
        if not line.strip():
            continue
        try:
            value = json.loads(line)
        except ValueError:
            continue
        if isinstance(value, dict):
            rows.append(value)
    return rows


def _category_map(workspace: Path) -> dict[str, str]:
    state = _read_json(workspace / RECIPIENTS_STATE_REL)
    if not isinstance(state, dict):
        return {}
    aliases = state.get("aliases")
    if not isinstance(aliases, dict):
        return {}
    mapping: dict[str, str] = {}
    for alias, entry in aliases.items():
        if isinstance(alias, str) and isinstance(entry, dict):
            category = str(entry.get("category") or "").strip()
            if category:
                mapping[alias] = category
    return mapping


def _record_language(record: dict[str, Any]) -> str:
    return str(record.get("language") or record.get("lang") or "").strip().lower()


def _record_category(record: dict[str, Any], mapping: dict[str, str]) -> str:
    raw = str(record.get("recipient_category") or "").strip()
    if raw:
        return raw
    alias = str(record.get("recipient_alias") or "").strip()
    return mapping.get(alias, "")


def _normalize_shape(text: Any) -> str:
    value = str(text or "")
    value = _PLACEHOLDER_RE.sub(" <x> ", value)
    value = hybrid_common.normalize_arabic_search(value)
    value = re.sub(r"\s+", " ", value).strip()
    value = value.strip(" ,.:;،؛!?؟-–—")
    value = re.sub(r"\s+", " ", value).strip()
    return value


def _extract_placeholders(text: str) -> list[str]:
    found: list[str] = []
    for match in _PLACEHOLDER_RE.finditer(text or ""):
        token = match.group(0)
        if token not in found:
            found.append(token)
    return found


def _tokenize_normalized(text: str) -> list[str]:
    tokens: list[str] = []
    for token in _TOKEN_RE.findall(text or ""):
        if token.startswith("<") or token.startswith("["):
            tokens.append(token.lower())
        else:
            tokens.append(hybrid_common.normalize_arabic_search(token))
    return [token for token in tokens if token]


def _strip_placeholders(text: str) -> str:
    return _PLACEHOLDER_RE.sub(" ", text or "")


def _parse_option_body(body: str, signature: str) -> tuple[str, str, str]:
    """Return (greeting, core_body, signoff) from a display body."""
    greeting, core_body, signoff, _sig_lines = parse_lib.split_greeting_signoff(body or "")
    if not signoff and signature.strip():
        first_line = next(
            (line.strip() for line in signature.splitlines() if line.strip()), ""
        )
        if first_line and parse_lib._is_signoff_line(first_line):
            signoff = first_line
    if not greeting:
        lines = [line.strip() for line in (body or "").splitlines() if line.strip()]
        if lines:
            candidate = lines[0]
            if len(candidate.split()) <= 8 and (
                parse_lib._is_greeting_line(candidate)
                or candidate.endswith((",", "،", ":"))
            ):
                greeting = candidate
                remaining = (body or "").split(candidate, 1)[1]
                if signoff and remaining.rstrip().endswith(signoff):
                    remaining = remaining.rstrip()[: -len(signoff)]
                core_body = remaining.strip()
    return greeting, core_body, signoff


def _normal_phrase_rate(
    workspace: Path,
    language: str,
    category: str | None,
    alias: str | None,
    records: list[dict[str, Any]],
) -> tuple[set[str], set[str], set[str], set[str], bool]:
    """Return (greetings, signoffs, greeting_data, signoff_data, has_data)."""
    mapping = _category_map(workspace)
    language_records = [
        record for record in records if _record_language(record) == language
    ]
    category_records = [
        record
        for record in language_records
        if category and _record_category(record, mapping) == category
    ]
    scoped = category_records if category and category_records else language_records

    greetings: set[str] = set()
    signoffs: set[str] = set()
    for record in scoped:
        greetings.add(_normalize_shape(record.get("greeting")))
        signoffs.add(_normalize_shape(record.get("signoff")))
    has_data = bool(scoped)

    if not has_data:
        stats = _read_json(workspace / STATS_REL)
        bucket = (
            stats.get("languages", {}).get(language)
            if isinstance(stats, dict) and isinstance(stats.get("languages"), dict)
            else None
        )
        if isinstance(bucket, dict):
            greet_block = bucket.get("greetings")
            sign_block = bucket.get("signoffs")
            if isinstance(greet_block, dict):
                for entry in greet_block.get("top") or []:
                    if isinstance(entry, dict):
                        greetings.add(_normalize_shape(entry.get("text")))
                if int(greet_block.get("withGreeting") or 0) == 0:
                    greetings.add(_EMPTY_GREETING)
                has_data = True
            if isinstance(sign_block, dict):
                for entry in sign_block.get("top") or []:
                    if isinstance(entry, dict):
                        signoffs.add(_normalize_shape(entry.get("text")))
                if int(sign_block.get("withSignoff") or 0) == 0:
                    signoffs.add(_EMPTY_GREETING)
                has_data = True

    people = _read_json(workspace / PEOPLE_REL)
    if isinstance(people, dict) and alias:
        entries = people.get("people")
        entry = entries.get(alias) if isinstance(entries, dict) else None
        if isinstance(entry, dict):
            languages = entry.get("languages")
            language_match = (
                not isinstance(languages, dict)
                or language in languages
                or str(entry.get("language") or "") == language
                or not languages
            )
            if language_match:
                for field, target in (
                    ("greetingPattern", greetings),
                    ("signoffPattern", signoffs),
                ):
                    pattern = str(entry.get(field) or "").strip()
                    if not pattern or pattern in (
                        "custom greeting (redacted)",
                        "custom sign-off (redacted)",
                    ):
                        continue
                    if pattern.lower() == "none observed":
                        target.add(_EMPTY_GREETING)
                    else:
                        target.add(_normalize_shape(pattern))
                    has_data = True

    return greetings, signoffs, set(), set(), has_data


def _avoid_phrases(workspace: Path) -> list[str]:
    path = workspace / AVOID_REL
    if not path.is_file():
        return []
    phrases: list[str] = []
    try:
        for line in path.read_text(encoding="utf-8").splitlines():
            stripped = line.strip()
            if stripped and not stripped.startswith("#"):
                phrases.append(stripped)
    except OSError:
        return []
    return phrases


def _expected_signature(workspace: Path, language: str) -> tuple[bool, str]:
    path = workspace / SIGNATURE_REL.format(lang=language)
    if not path.is_file():
        return False, ""
    try:
        text = path.read_text(encoding="utf-8").replace("\r\n", "\n").strip()
    except OSError:
        return False, ""
    return True, text


def _stats_bucket(
    workspace: Path,
    language: str,
    language_records: list[dict[str, Any]],
) -> dict[str, Any] | None:
    stats = _read_json(workspace / STATS_REL)
    if isinstance(stats, dict) and isinstance(stats.get("languages"), dict):
        bucket = stats["languages"].get(language)
        if isinstance(bucket, dict):
            return bucket
    if language_records:
        try:
            return stats_lib._bucket(  # noqa: SLF001 - deterministic shared stats
                language, language_records, "2026-12-15T00:00:00Z"
            )
        except Exception:  # noqa: BLE001
            return None
    return None


def _signature_phrases(language_records: list[dict[str, Any]]) -> list[dict[str, Any]]:
    total_emails = len(language_records)
    if total_emails < 3:
        return []
    totals: dict[tuple[str, str, str], int] = {}
    emails_seen: dict[tuple[str, str, str], set[int]] = {}
    for index, record in enumerate(language_records):
        text = "\n".join(
            str(record.get(field) or "")
            for field in ("subject", "greeting", "body", "signoff")
        )
        words = [
            hybrid_common.normalize_arabic_search(token)
            for token in _WORD_RE.findall(_strip_placeholders(text))
        ]
        words = [word for word in words if word]
        for pos in range(len(words) - 2):
            gram = (words[pos], words[pos + 1], words[pos + 2])
            if not any(len(word) >= 2 for word in gram):
                continue
            totals[gram] = totals.get(gram, 0) + 1
            emails_seen.setdefault(gram, set()).add(index)
    min_emails = max(2, math.ceil(0.25 * total_emails))
    phrases: list[dict[str, Any]] = []
    for gram, count in totals.items():
        distinct = len(emails_seen.get(gram, set()))
        if distinct < min_emails:
            continue
        if all(word in _STOPWORDS for word in gram):
            continue
        rate = count / total_emails
        phrases.append(
            {
                "phrase": " ".join(gram),
                "tokens": list(gram),
                "normalRate": round(rate, 4),
                "allowedOccurrences": max(1, math.ceil(rate)),
                "emails": distinct,
            }
        )
    phrases.sort(key=lambda item: (-item["emails"], item["phrase"]))
    return phrases[:25]


def _count_phrase_occurrences(tokens: list[str], phrase_tokens: list[str]) -> int:
    length = len(phrase_tokens)
    if length == 0 or len(tokens) < length:
        return 0
    count = 0
    for index in range(len(tokens) - length + 1):
        if tokens[index : index + length] == phrase_tokens:
            count += 1
    return count


def _check_language_and_habits(
    option_text: str,
    subject: str,
    core_body: str,
    greeting: str,
    signoff: str,
    language: str,
    bucket: dict[str, Any] | None,
) -> list[dict[str, str]]:
    issues: list[dict[str, str]] = []
    detected = parse_lib.detect_language(option_text)
    if language in LANGUAGE_VALUES and detected != language:
        issues.append(
            {
                "code": "language_mismatch",
                "message": (
                    f"Option language looks like {detected} but the request asked for "
                    f"{language}; rewrite it only in the requested language."
                ),
            }
        )

    habits = bucket.get("arabicHabits") if isinstance(bucket, dict) else None
    if not isinstance(habits, dict):
        if language == "en":
            stripped = _strip_placeholders(option_text)
            if re.search(r"[\u0660-\u0669\u06f0-\u06f9]", stripped):
                issues.append(
                    {
                        "code": "digit_habit_mismatch",
                        "message": "English Option uses Arabic-Indic or Persian digits.",
                    }
                )
            if "،" in stripped or "؟" in stripped:
                issues.append(
                    {
                        "code": "punctuation_habit_mismatch",
                        "message": "English Option uses Arabic punctuation; use English punctuation.",
                    }
                )
        return issues

    stripped_body = _strip_placeholders(core_body)
    stripped_all = _strip_placeholders(option_text)

    # Digits
    digits = habits.get("digits") if isinstance(habits.get("digits"), dict) else {}
    dominant = str(digits.get("dominant") or "none")
    arabic_indic = sum(1 for ch in stripped_all if "\u0660" <= ch <= "\u0669")
    persian = sum(1 for ch in stripped_all if "\u06f0" <= ch <= "\u06f9")
    ascii_digits = sum(1 for ch in stripped_all if "0" <= ch <= "9")
    if dominant == "arabic_indic":
        if ascii_digits > 0:
            issues.append(
                {
                    "code": "digit_habit_mismatch",
                    "message": "Profile writes Arabic-Indic digits (٠–٩); replace ASCII digits.",
                }
            )
        if persian > 0:
            issues.append(
                {
                    "code": "digit_habit_mismatch",
                    "message": "Profile uses Arabic-Indic digits, not Persian digits.",
                }
            )
    elif dominant == "ascii":
        if arabic_indic > 0 or persian > 0:
            issues.append(
                {
                    "code": "digit_habit_mismatch",
                    "message": "Profile writes ASCII digits (0–9); replace Arabic-Indic/Persian digits.",
                }
            )
    elif dominant == "persian":
        if ascii_digits > 0 and persian == 0:
            issues.append(
                {
                    "code": "digit_habit_mismatch",
                    "message": "Profile writes Persian digits; match the observed digit system.",
                }
            )

    # Punctuation
    punctuation = (
        habits.get("punctuation") if isinstance(habits.get("punctuation"), dict) else {}
    )
    comma_style = str(punctuation.get("commaStyle") or "none")
    question_style = str(punctuation.get("questionStyle") or "none")
    if comma_style == "arabic" and "," in stripped_body:
        issues.append(
            {
                "code": "punctuation_habit_mismatch",
                "message": "Profile uses the Arabic comma (،); replace ASCII commas in the body.",
            }
        )
    if comma_style == "ascii" and "،" in stripped_body:
        issues.append(
            {
                "code": "punctuation_habit_mismatch",
                "message": "Profile uses the ASCII comma (,); avoid the Arabic comma in the body.",
            }
        )
    if question_style == "arabic" and "?" in stripped_body:
        issues.append(
            {
                "code": "punctuation_habit_mismatch",
                "message": "Profile uses the Arabic question mark (؟); replace ASCII question marks.",
            }
        )
    if question_style == "ascii" and "؟" in stripped_body:
        issues.append(
            {
                "code": "punctuation_habit_mismatch",
                "message": "Profile uses the ASCII question mark (?); avoid Arabic question marks.",
            }
        )

    # Honorifics
    honorifics = (
        habits.get("honorifics") if isinstance(habits.get("honorifics"), dict) else {}
    )
    observed_tokens = {
        str(item.get("text") or "")
        for item in (honorifics.get("tokens") or [])
        if isinstance(item, dict) and str(item.get("text") or "")
    }
    observed_share = float(honorifics.get("share") or 0.0)
    observed_count = int(honorifics.get("count") or 0)
    option_honorifics = stats_lib._honorifics_in_text(  # noqa: SLF001
        "\n".join((greeting, stripped_body, signoff))
    )
    if observed_share >= 0.30 and observed_count > 0 and not option_honorifics:
        issues.append(
            {
                "code": "honorific_missing",
                "message": (
                    f"Profile uses honorifics in {round(observed_share * 100)}% of emails; "
                    "add an honorific the user uses."
                ),
            }
        )
    for token in sorted(option_honorifics):
        if token not in observed_tokens:
            issues.append(
                {
                    "code": "honorific_not_observed",
                    "message": f"Honorific '{token}' is not one the profile uses; use an observed honorific or none.",
                }
            )

    # Code-switching level
    code_switching = (
        habits.get("codeSwitching")
        if isinstance(habits.get("codeSwitching"), dict)
        else {}
    )
    if code_switching:
        observed_share = float(code_switching.get("share") or 0.0)
        observed_avg = float(code_switching.get("avgPerEmail") or 0.0)
        latin_tokens = [
            token
            for token in _LATIN_WORD_RE.findall(stripped_body)
            if token.lower() not in stats_lib.ARABIZI_WORDS
        ]
        latin_count = len(latin_tokens)
        if observed_share <= 0.05:
            if latin_count > 0:
                issues.append(
                    {
                        "code": "code_switching_mismatch",
                        "message": "Profile does not code-switch into English; keep the body in Arabic.",
                    }
                )
        else:
            max_latin = max(2, math.ceil(observed_avg * 2 + 1))
            if latin_count > max_latin:
                issues.append(
                    {
                        "code": "code_switching_mismatch",
                        "message": (
                            f"Option code-switches {latin_count} English terms; profile uses about "
                            f"{round(observed_avg, 1)} per email. Reduce English terms."
                        ),
                    }
                )
            if observed_share >= 0.60 and observed_avg >= 1.0 and latin_count == 0:
                issues.append(
                    {
                        "code": "code_switching_mismatch",
                        "message": "Profile usually includes an English business term; include the typical level of code-switching.",
                    }
                )
    return issues


def check_workspace(workspace: Path, payload: dict[str, Any]) -> dict[str, Any]:
    if not workspace.is_dir():
        return _error("workspace_missing")
    if not isinstance(payload, dict):
        return _error("invalid_payload")
    language = str(payload.get("language") or "").strip().lower()
    if language not in LANGUAGE_VALUES:
        return _error("invalid_language")
    options_raw = payload.get("options")
    if not isinstance(options_raw, list) or not options_raw:
        return _error("invalid_options")
    variations_raw = payload.get("variations")
    variation_by_id: dict[str, dict[str, Any]] = {}
    variation_list: list[dict[str, Any]] = []
    if isinstance(variations_raw, list):
        for item in variations_raw:
            if isinstance(item, dict) and str(item.get("id") or ""):
                variation_by_id[str(item["id"])] = item
                variation_list.append(item)
    exemplars_raw = payload.get("exemplars")
    exemplars = [item for item in (exemplars_raw or []) if isinstance(item, dict)]
    category = str(payload.get("recipientCategory") or "").strip() or None
    alias = str(payload.get("recipientAlias") or "").strip() or None

    records = _load_redacted(workspace)
    mapping = _category_map(workspace)
    language_records = [
        record for record in records if _record_language(record) == language
    ]
    allowed_greetings, allowed_signoffs, _g, _s, has_contact_data = _normal_phrase_rate(
        workspace, language, category, alias, records
    )
    avoid_phrases = _avoid_phrases(workspace)
    normalized_avoid = [
        (phrase, type_common.normalize_phrase(phrase))
        for phrase in avoid_phrases
        if type_common.normalize_phrase(phrase)
    ]
    signature_phrases = _signature_phrases(language_records)
    has_signature_file, expected_signature = _expected_signature(workspace, language)
    bucket = _stats_bucket(workspace, language, language_records)

    exemplar_runs: list[tuple[str, set[tuple[str, ...]]]] = []
    for exemplar in exemplars:
        exemplar_id = str(exemplar.get("id") or f"exemplar_{len(exemplar_runs) + 1}")
        text = "\n".join(
            str(exemplar.get(field) or "")
            for field in ("subject", "greeting", "body", "signoff")
        )
        tokens = _tokenize_normalized(text)
        runs = {
            tuple(tokens[index : index + COPY_RUN_WORDS])
            for index in range(max(0, len(tokens) - COPY_RUN_WORDS + 1))
        }
        exemplar_runs.append((exemplar_id, runs))

    option_results: list[dict[str, Any]] = []
    option_tokens_for_diff: list[tuple[int, set[str], str]] = []

    for position, raw_option in enumerate(options_raw, start=1):
        if not isinstance(raw_option, dict):
            return _error("invalid_options")
        index = int(raw_option.get("index") or position)
        variation_id = str(raw_option.get("variationId") or "").strip()
        variation = variation_by_id.get(variation_id) if variation_id else None
        subject = str(raw_option.get("subject") or "")
        body = str(raw_option.get("body") or "")
        signature = str(raw_option.get("signature") or "").strip()
        option_text = f"{subject}\n{body}".strip()
        issues: list[dict[str, str]] = []
        checks: dict[str, Any] = {}

        if not body.strip():
            issues.append(
                {"code": "empty_body", "message": "Option body is empty."}
            )
        greeting, core_body, signoff = _parse_option_body(body, signature)
        word_count = parse_lib.count_words(core_body)

        # 1. Length range for the assigned Variation (extrapolations skip).
        if variation is not None:
            try:
                p10 = float(variation.get("lengthP10") or 0)
                p90 = float(variation.get("lengthP90") or 0)
            except (TypeError, ValueError):
                p10 = p90 = 0.0
            if p90 > 0:
                if word_count > p90:
                    issues.append(
                        {
                            "code": "length_too_long",
                            "message": (
                                f"Length {word_count} words is above the Variation range "
                                f"{p10:g}–{p90:g}; shorten it to match the user's usual length."
                            ),
                        }
                    )
                    checks["length"] = False
                elif word_count < p10:
                    issues.append(
                        {
                            "code": "length_too_short",
                            "message": (
                                f"Length {word_count} words is below the Variation range "
                                f"{p10:g}–{p90:g}; expand it to match the user's usual length."
                            ),
                        }
                    )
                    checks["length"] = False
                else:
                    checks["length"] = True
            else:
                checks["length"] = "skipped"
        else:
            checks["length"] = "skipped"

        # 2. Greeting and sign-off used for language + recipient category.
        greeting_shape = _normalize_shape(greeting)
        signoff_shape = _normalize_shape(signoff)
        if has_contact_data:
            if greeting_shape not in allowed_greetings:
                code = "greeting_missing" if not greeting_shape else "greeting_not_used"
                issues.append(
                    {
                        "code": code,
                        "message": (
                            "Greeting is not one the user uses for this language and recipient "
                            "category."
                        ),
                    }
                )
                checks["greeting"] = False
            else:
                checks["greeting"] = True
            if signoff_shape not in allowed_signoffs:
                code = "signoff_missing" if not signoff_shape else "signoff_not_used"
                issues.append(
                    {
                        "code": code,
                        "message": (
                            "Sign-off is not one the user uses for this language and recipient "
                            "category."
                        ),
                    }
                )
                checks["signoff"] = False
            else:
                checks["signoff"] = True
        else:
            checks["greeting"] = "skipped"
            checks["signoff"] = "skipped"

        # 3. Avoid phrases.
        normalized_text = type_common.normalize_text(option_text)
        avoid_hits = [
            phrase
            for phrase, key in normalized_avoid
            if key and key in normalized_text
        ]
        for phrase in avoid_hits:
            issues.append(
                {
                    "code": "avoid_phrase",
                    "message": f"Avoid phrase found: \"{phrase}\".",
                }
            )
        checks["avoidPhrases"] = not avoid_hits

        # 4. Signature-phrase overuse beyond the normal rate.
        option_tokens = _tokenize_normalized(option_text)
        overused = False
        for item in signature_phrases:
            occurrences = _count_phrase_occurrences(option_tokens, item["tokens"])
            if occurrences > item["allowedOccurrences"]:
                overused = True
                issues.append(
                    {
                        "code": "signature_phrase_overuse",
                        "message": (
                            f"Signature phrase \"{item['phrase']}\" appears {occurrences} times; "
                            f"normal rate allows {item['allowedOccurrences']} per email."
                        ),
                    }
                )
        checks["signaturePhrases"] = not overused

        # 5. 8-word run shared with a single exemplar.
        copied = False
        for exemplar_id, runs in exemplar_runs:
            if len(option_tokens) < COPY_RUN_WORDS:
                continue
            matched: tuple[str, ...] | None = None
            for start in range(len(option_tokens) - COPY_RUN_WORDS + 1):
                candidate = tuple(option_tokens[start : start + COPY_RUN_WORDS])
                if candidate in runs:
                    matched = candidate
                    break
            if matched is not None:
                copied = True
                issues.append(
                    {
                        "code": "copied_run_8_words",
                        "message": (
                            f"Shares an 8-word run with exemplar {exemplar_id}: "
                            f"\"{' '.join(matched)}\". Rewrite in fresh wording."
                        ),
                    }
                )
        checks["copy"] = not copied

        # 6. Language and script habits.
        habit_issues = _check_language_and_habits(
            option_text,
            subject,
            core_body,
            greeting,
            signoff,
            language,
            bucket,
        )
        issues.extend(habit_issues)
        checks["language"] = not any(
            issue["code"] == "language_mismatch" for issue in habit_issues
        )
        checks["scriptHabits"] = not any(
            issue["code"]
            in (
                "digit_habit_mismatch",
                "punctuation_habit_mismatch",
                "honorific_missing",
                "honorific_not_observed",
                "code_switching_mismatch",
            )
            for issue in habit_issues
        )

        # 7. Signature template appended verbatim, never generated.
        if has_signature_file:
            normalized_body = body.replace("\r\n", "\n")
            if expected_signature:
                if (
                    signature.replace("\r\n", "\n") != expected_signature
                    or expected_signature not in normalized_body
                ):
                    issues.append(
                        {
                            "code": "signature_not_appended",
                            "message": (
                                "The user's signature template must be appended verbatim; do not "
                                "rewrite or omit it."
                            ),
                        }
                    )
                    checks["signature"] = False
                else:
                    checks["signature"] = True
            else:
                if signature:
                    issues.append(
                        {
                            "code": "signature_generated",
                            "message": (
                                "No signature template exists; signatures are never generated."
                            ),
                        }
                    )
                    checks["signature"] = False
                else:
                    checks["signature"] = True

        placeholders = _extract_placeholders(option_text)
        option_results.append(
            {
                "index": index,
                "variationId": variation_id or None,
                "variationLabel": str(raw_option.get("variationLabel") or ""),
                "passed": not issues,
                "issues": issues,
                "checks": checks,
                "wordCount": word_count,
                "greeting": greeting,
                "signoff": signoff,
                "unresolvedPlaceholders": placeholders,
            }
        )
        option_tokens_for_diff.append((index, set(option_tokens), core_body))

    # 8. Options differ meaningfully from each other.
    pairwise: list[dict[str, Any]] = []
    for left in range(len(option_tokens_for_diff)):
        for right in range(left + 1, len(option_tokens_for_diff)):
            left_index, left_tokens, left_body = option_tokens_for_diff[left]
            right_index, right_tokens, right_body = option_tokens_for_diff[right]
            if not left_tokens and not right_tokens:
                similarity = 1.0
            else:
                union = left_tokens | right_tokens
                similarity = round(
                    len(left_tokens & right_tokens) / len(union), 4
                ) if union else 1.0
            same_body = " ".join(left_body.lower().split()) == " ".join(
                right_body.lower().split()
            )
            different = not same_body and similarity < SIMILARITY_THRESHOLD
            pairwise.append(
                {
                    "pair": [left_index, right_index],
                    "similarity": similarity,
                    "different": different,
                }
            )
            if not different:
                message = (
                    f"Options {left_index} and {right_index} are too similar "
                    f"(similarity {similarity}); rewrite one with meaningfully different wording "
                    "or structure."
                )
                for option in option_results:
                    if option["index"] in (left_index, right_index):
                        option["issues"].append(
                            {"code": "options_too_similar", "message": message}
                        )
                        option["passed"] = False
    options_differ = all(item["different"] for item in pairwise)
    top_level_issues: list[dict[str, str]] = []
    if len(option_results) != 3:
        top_level_issues.append(
            {
                "code": "option_count",
                "message": f"Exactly 3 Options are required; got {len(option_results)}.",
            }
        )
    passed = (
        not top_level_issues
        and options_differ
        and all(option["passed"] for option in option_results)
    )
    unresolved: list[str] = []
    for option in option_results:
        for token in option["unresolvedPlaceholders"]:
            if token not in unresolved:
                unresolved.append(token)
    issue_count = len(top_level_issues) + sum(
        len(option["issues"]) for option in option_results
    )
    summary = (
        f"Voice Check passed for all {len(option_results)} Options."
        if passed
        else f"Voice Check found {issue_count} issue(s) across {len(option_results)} Options."
    )
    return {
        "status": "ok",
        "passed": passed,
        "optionCount": len(option_results),
        "options": option_results,
        "optionsDiffer": options_differ,
        "pairwise": pairwise,
        "issues": top_level_issues,
        "unresolvedPlaceholders": unresolved,
        "summary": summary,
        "variationsConsidered": [str(item.get("id") or "") for item in variation_list],
        "signatureTemplateFound": has_signature_file and bool(expected_signature),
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
        result = check_workspace(Path(options["workspace"]), payload)
    safe_print(json.dumps(result, ensure_ascii=False, sort_keys=True))
    return 0 if result.get("status") == "ok" else 1


if __name__ == "__main__":
    raise SystemExit(run_safely(main))
