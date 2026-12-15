"""Custom Suggestion answer redaction + sensitivity classification (ticket 15).

Reads a Private Zone JSON payload with one or more typed custom answers:

    {
      "language": "en",
      "recipient": "rcpt_client_a",
      "answers": [{"topic": "durations", "text": "within 6 weeks"}]
    }

Runs the shared local redactor (same stable private placeholder map and
candidate list as Stage 2 / Draft Request redaction), classifies each answer
with the fixed sensitivity policy, and prints only safe results:

- NEVER STORE material (IBAN, card numbers, long IDs, passwords/tokens) is
  rejected before redaction and never persisted or echoed.
- MASKED answers (money amounts, absolute dates, business quantities,
  people/org/contact placeholders) stay in the Safe Zone only as placeholders;
  the real values identified by the redactor are written to the Private Zone
  facts file under ``customSuggestions[<entry id>][<recipient_alias>][<token>]``
  and remain in the private placeholder map.
- LOW answers keep the redacted text in the Safe Zone (no private facts entry),
  with duration/relative-date/policy-style values preserved as pattern-level
  LOW values.

Raw or real private values are never printed, logged, or written to the Safe
Zone. A ``learningEvent`` is returned per accepted answer as the clean seam for
ticket 20 (Answer Bank count/recency updates); this script does not modify the
Answer Bank.

Usage:
    python scripts/suggestion_answers.py --workspace <dir> \
        --input-file <private json> [--now ISO]
"""

from __future__ import annotations

import hashlib
import json
import re
import sys
from pathlib import Path
from typing import Any

SCRIPTS_DIR = Path(__file__).resolve().parent
if str(SCRIPTS_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPTS_DIR))

from safe_print import run_safely, safe_print  # noqa: E402
import answer_bank as answer_bank_lib  # noqa: E402
import answer_bank_common as common  # noqa: E402
import parse as parse_lib  # noqa: E402
import redact as redact_lib  # noqa: E402
import redact_audit  # noqa: E402
import redact_field as redact_field_lib  # noqa: E402

FACTS_REL = common.FACTS_REL
PLACEHOLDER_MAP_REL = common.PLACEHOLDER_MAP_REL
CANDIDATES_REL = redact_field_lib.CANDIDATES_REL
CUSTOM_FACTS_KEY = "customSuggestions"
MAX_ANSWER_CHARS = 1000
MAX_TOPIC_CHARS = 60
_TOPIC_CLEAN_RE = re.compile(r"[^a-z0-9_]+")


def _error(code: str) -> dict[str, Any]:
    return {"status": "error", "code": code}


def _clean_topic(raw: Any) -> str:
    topic = " ".join(str(raw or "").split()).strip().lower()
    topic = _TOPIC_CLEAN_RE.sub("_", topic).strip("_")
    return topic[:MAX_TOPIC_CHARS]


def _custom_entry_id(language: str, topic: str, redacted: str) -> str:
    basis = f"{language}|{topic}|{common.normalize_arabic_search(redacted)}"
    digest = hashlib.sha256(basis.encode("utf-8")).hexdigest()[:10]
    safe_topic = _TOPIC_CLEAN_RE.sub("_", topic.lower()).strip("_")[:24] or "topic"
    safe_lang = re.sub(r"[^a-z]", "_", language.lower())[:8] or "xx"
    return f"custom_{safe_lang}_{safe_topic}_{digest}"


def _mask_remaining_masked_spans(
    redacted: str, ctx: redact_lib.RedactionContext
) -> str:
    """Replace any raw masked spans the redactor left with stable placeholders."""
    spans = common.raw_masked_spans(redacted)
    if not spans:
        return redacted
    result = redacted
    for start, end, prefix, raw in reversed(spans):
        kind = prefix.lower()
        if kind not in ("amount", "date", "quantity"):
            kind = "masked"
        token = ctx.registry.placeholder_for(kind, raw)
        result = result[:start] + token + result[end:]
    return result


def _accepted_result(
    *,
    index: int,
    language: str,
    recipient: str,
    topic: str,
    redacted: str,
    sensitivity: str,
    entry_id: str,
    tokens: list[str],
) -> dict[str, Any]:
    return {
        "index": index,
        "status": "accepted",
        "entryId": entry_id,
        "topic": topic,
        "value": redacted,
        "sensitivity": sensitivity,
        "source": "custom",
        "placeholderTokens": tokens,
        "learningEvent": {
            "kind": "custom_answer",
            "entryId": entry_id,
            "topic": topic,
            "sensitivity": sensitivity,
            "value": redacted,
            "source": "custom",
            "language": language,
            "recipient": recipient,
        },
    }


def _rejected_result(index: int, topic: str, reason: str) -> dict[str, Any]:
    return {
        "index": index,
        "status": "rejected",
        "reason": reason,
        "topic": topic,
    }


def classify_answers(
    workspace: Path,
    payload: Any,
    *,
    now: str,
    write: bool = True,
) -> dict[str, Any]:
    if not workspace.is_dir():
        return _error("workspace_missing")
    if not isinstance(payload, dict):
        return _error("invalid_payload")
    language = str(payload.get("language") or "").strip().lower()
    if language not in common.LANGUAGE_ORDER:
        return _error("invalid_language")
    recipient = str(payload.get("recipient") or "").strip()
    if not recipient:
        return _error("invalid_recipient")
    raw_answers = payload.get("answers")
    if not isinstance(raw_answers, list):
        return _error("invalid_payload")

    existing_map: dict[str, Any] | None = None
    map_path = workspace / PLACEHOLDER_MAP_REL
    if map_path.is_file():
        try:
            loaded = redact_lib.load_json(map_path, None)
            if isinstance(loaded, dict):
                existing_map = loaded
        except ValueError:
            existing_map = None
    ctx = redact_lib.build_context(workspace, existing_map)
    # Registry snapshot for placeholder kind lookups (in-memory only).
    kind_map = ctx.registry.placeholders
    audit_names = redact_field_lib._audit_names(workspace, ctx)  # noqa: SLF001

    existing_facts = common.read_json(workspace / FACTS_REL, {})
    facts: dict[str, Any] = dict(existing_facts) if isinstance(existing_facts, dict) else {}
    if "schema" not in facts:
        facts["schema"] = common.SCHEMA_VERSION
    custom_facts = facts.get(CUSTOM_FACTS_KEY)
    if not isinstance(custom_facts, dict):
        custom_facts = {}

    results: list[dict[str, Any]] = []
    accepted_count = 0
    rejected_count = 0
    facts_changed = False

    for index, raw_answer in enumerate(raw_answers):
        raw_text = raw_answer.get("text") if isinstance(raw_answer, dict) else None
        raw_topic = raw_answer.get("topic") if isinstance(raw_answer, dict) else ""
        topic_input = _clean_topic(raw_topic)
        if not isinstance(raw_text, str) or not raw_text.strip():
            results.append(_rejected_result(index, topic_input, "empty_text"))
            rejected_count += 1
            continue
        if len(raw_text) > MAX_ANSWER_CHARS:
            results.append(_rejected_result(index, topic_input, "too_long"))
            rejected_count += 1
            continue
        sanitized = parse_lib._normalize_layout(raw_text).strip()  # noqa: SLF001
        if not sanitized:
            results.append(_rejected_result(index, topic_input, "empty_text"))
            rejected_count += 1
            continue
        # Fixed policy: NEVER STORE material is rejected before redaction and
        # never written to the placeholder map, facts, stdout, or stderr.
        if redact_lib.has_secret(sanitized) or common.clause_has_never_store(
            sanitized, {}
        ):
            results.append(_rejected_result(index, topic_input, "never_store"))
            rejected_count += 1
            continue

        redacted = redact_lib.redact_text(sanitized, ctx, field_name="custom_answer")
        redacted = _mask_remaining_masked_spans(redacted, ctx)
        redacted = " ".join(redacted.split()).strip()
        if not redacted:
            results.append(_rejected_result(index, topic_input, "empty_text"))
            rejected_count += 1
            continue
        categories = redact_audit.scan_text(redacted, audit_names)
        if sum(categories.values()) > 0:
            results.append(_rejected_result(index, topic_input, "audit_hits"))
            rejected_count += 1
            continue

        tokens = common.placeholder_tokens(redacted)
        if any(common.is_never_store_token(token, kind_map) for token in tokens):
            results.append(_rejected_result(index, topic_input, "never_store"))
            rejected_count += 1
            continue
        masked_tokens = [
            token
            for token in tokens
            if token != "<ME>" and common.is_masked_token(token, kind_map)
        ]
        sensitivity = (
            common.SENSITIVITY_MASKED if masked_tokens else common.SENSITIVITY_LOW
        )
        topic = topic_input or (
            answer_bank_lib.detect_topic(redacted, tokens, kind_map) or "general"
        )
        entry_id = _custom_entry_id(language, topic, redacted)

        if sensitivity == common.SENSITIVITY_MASKED:
            per_alias = custom_facts.setdefault(entry_id, {}).setdefault(
                recipient, {}
            )
            for token in masked_tokens:
                if token not in kind_map:
                    continue
                real = kind_map[token].get("real")
                if isinstance(real, list):
                    real = ", ".join(str(item) for item in real if item)
                if not isinstance(real, str) or not real:
                    continue
                kind = common.placeholder_kind(token, kind_map) or "value"
                existing = per_alias.get(token)
                if isinstance(existing, dict):
                    existing["count"] = int(existing.get("count") or 0) + 1
                    existing["lastUsed"] = common.iso_max(
                        str(existing.get("lastUsed") or ""), now
                    )
                else:
                    per_alias[token] = {
                        "value": real,
                        "kind": kind,
                        "count": 1,
                        "firstUsed": now,
                        "lastUsed": now,
                        "source": "custom",
                    }
                facts_changed = True

        results.append(
            _accepted_result(
                index=index,
                language=language,
                recipient=recipient,
                topic=topic,
                redacted=redacted,
                sensitivity=sensitivity,
                entry_id=entry_id,
                tokens=tokens,
            )
        )
        accepted_count += 1

    if write and accepted_count > 0:
        try:
            map_path.parent.mkdir(parents=True, exist_ok=True)
            map_path.write_text(
                json.dumps(
                    ctx.registry.to_payload(),
                    ensure_ascii=False,
                    indent=2,
                    sort_keys=True,
                )
                + "\n",
                encoding="utf-8",
            )
            candidates = sorted(ctx.candidates, key=lambda value: (value.casefold(), value))
            candidates_path = workspace / CANDIDATES_REL
            candidates_path.parent.mkdir(parents=True, exist_ok=True)
            candidates_path.write_text(
                ("\n".join(candidates) + "\n") if candidates else "",
                encoding="utf-8",
            )
            if facts_changed:
                facts[CUSTOM_FACTS_KEY] = custom_facts
                common.write_json(workspace / FACTS_REL, facts)
        except OSError:
            return _error("write_failed")

    return {
        "status": "ok",
        "language": language,
        "recipient": recipient,
        "count": len(raw_answers),
        "accepted": accepted_count,
        "rejected": rejected_count,
        "answers": results,
        "paths": {
            "placeholderMap": PLACEHOLDER_MAP_REL,
            "facts": FACTS_REL,
            "candidates": CANDIDATES_REL,
        },
    }


def parse_args(argv: list[str] | None) -> dict[str, Any]:
    args = list(sys.argv[1:] if argv is None else argv)
    options: dict[str, Any] = {
        "workspace": None,
        "input_file": None,
        "now": None,
    }
    value_flags = {
        "--workspace": "workspace",
        "--input-file": "input_file",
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
    if not options["input_file"]:
        raise ValueError("input file required")
    if not options["now"]:
        options["now"] = common.now_iso()
    return options


def main(argv: list[str] | None) -> int:
    options = parse_args(argv)
    try:
        payload = json.loads(
            Path(options["input_file"]).read_text(encoding="utf-8-sig")
        )
    except (OSError, ValueError):
        result = _error("invalid_payload")
    else:
        result = classify_answers(
            Path(options["workspace"]),
            payload,
            now=str(options["now"]),
        )
    safe_print(json.dumps(result, ensure_ascii=False, sort_keys=True))
    return 0 if result.get("status") == "ok" else 1


if __name__ == "__main__":
    raise SystemExit(run_safely(main))
