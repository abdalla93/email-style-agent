"""Stage 8 learning loop: Pick, Edit, and Final (ticket 19).

Deterministic, two-zone safe learning actions for Drafts and Reply Drafts:

- ``pick`` logs the chosen Option to ``feedback/choices.jsonl`` (redacted Safe
  Zone copy only), raises the chosen Variation's weight and lowers the others
  with Laplace smoothing and a ``minShare`` floor in ``profile/weights.json``,
  records a category-specific preference after consistent picks for one
  Recipient Category, and feeds any criticized/rejected phrases from an optional
  critique into ``profile/avoid_phrases.txt``.
- ``edit`` applies the user's edited subject/body, computes a deterministic
  draft -> final diff (length change, removed/added phrases, greeting/sign-off
  changes), stores the RAW pair only under ``data/private/edits/`` and a
  redacted copy plus diff in ``feedback/edits.jsonl``, and feeds criticized or
  removed phrases into ``profile/avoid_phrases.txt``.
- ``final`` locally redacts the final text first, saves the Final (raw copy in
  ``data/private/finals/``, redacted copy in ``feedback/finals.jsonl`` and
  ``data/safe/approved_drafts.jsonl``), promotes it into
  ``data/safe/index.sqlite`` as ``source=approved_draft`` (retrieval enforces
  the 40% approved-draft cap), and records the promotion.

Every action snapshots the profile learning state to
``profile/history/<timestamp>/`` BEFORE changing anything and appends a line to
``profile/CHANGELOG.md``. Only safe JSON (counts, ids, paths, redacted text, and
already-redacted phrases) is printed via ``safe_print.run_safely``.

Usage:
    python scripts/learning.py --workspace <dir> --action pick|edit|final \
        --input-file <private json> [--now ISO]
"""

from __future__ import annotations

import difflib
import json
import re
import shutil
import sqlite3
import sys
from datetime import datetime, timezone
from pathlib import Path
from typing import Any

SCRIPTS_DIR = Path(__file__).resolve().parent
if str(SCRIPTS_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPTS_DIR))

from safe_print import run_safely, safe_print  # noqa: E402
import email_types_common as type_common  # noqa: E402
import hybrid_common  # noqa: E402
import parse as parse_lib  # noqa: E402
import redact as redact_lib  # noqa: E402
import redact_audit  # noqa: E402

WEIGHTS_REL = "profile/weights.json"
AVOID_REL = "profile/avoid_phrases.txt"
CHANGELOG_REL = "profile/CHANGELOG.md"
HISTORY_REL = "profile/history"
TYPES_STATE_REL = "profile/email_types_state.json"
CHOICES_REL = "feedback/choices.jsonl"
EDITS_REL = "feedback/edits.jsonl"
FINALS_REL = "feedback/finals.jsonl"
APPROVED_REL = "data/safe/approved_drafts.jsonl"
PRIVATE_EDITS_REL = "data/private/edits"
PRIVATE_FINALS_REL = "data/private/finals"
PRIVATE_MAPS_REL = "data/private/maps"
PLACEHOLDER_MAP_REL = "data/private/maps/placeholder_map.json"
CANDIDATES_REL = "data/private/review/learning_candidates.txt"
INDEX_REL = "data/safe/index.sqlite"
INDEX_META_REL = "data/safe/stats/index_meta.json"

CATEGORY_CONSISTENCY_PICKS = 3
MAX_CONTEXT_SUMMARY_CHARS = 320
MAX_PHRASE_CHARS = 120
MAX_PHRASE_WORDS = 15
MIN_DIFF_PHRASE_WORDS = 2
APPROVED_DRAFT_SOURCE = hybrid_common.APPROVED_DRAFT_SOURCE
APPROVED_DRAFT_CAP = hybrid_common.APPROVED_DRAFT_CAP

_PLACEHOLDER_RE = re.compile(r"<[A-Z][A-Z0-9_]*(?:_\d+)?>|\[[A-Z][A-Z0-9_]*(?:_\d+)?\]")
_WORD_TOKEN_RE = re.compile(
    r"<[A-Z][A-Z0-9_]*(?:_\d+)?>|\[[A-Z][A-Z0-9_]*(?:_\d+)?\]|[A-Za-z0-9\u0600-\u06FF]+"
)
_WHITESPACE_RE = re.compile(r"\s+")
_QUOTE_PATTERNS = (
    re.compile(r'"([^"\n]{2,160})"'),
    re.compile(r"'([^'\n]{2,160})'"),
    re.compile(r"“([^”\n]{2,160})”"),
    re.compile(r"«([^»\n]{2,160})»"),
    re.compile(r"`([^`\n]{2,160})`"),
)
_CRITIQUE_CUE_RE = re.compile(
    r"(?:avoid|don'?t(?:\s+say|\s+use)?|do\s+not\s+(?:say|use)|never\s+(?:say|use)?|"
    r"stop\s+saying|remove|drop|delete|لا\s+تستخدم|لا\s+تقل|تجنب|احذف|احذفي)"
    r"(?:\s+(?:saying|using|the\s+phrase|phrase|word|the\s+wording))?"
    r"\s*[:\-]?\s*(.+?)(?:[.;\n!?]|$)",
    re.IGNORECASE,
)


def _error(code: str, **extra: Any) -> dict[str, Any]:
    payload: dict[str, Any] = {"status": "error", "code": code}
    payload.update(extra)
    return payload


def _now_iso() -> str:
    return datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")


def _read_json(path: Path) -> Any:
    return json.loads(path.read_text(encoding="utf-8-sig"))


def _write_json(path: Path, payload: Any) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(
        json.dumps(payload, ensure_ascii=False, indent=2, sort_keys=True) + "\n",
        encoding="utf-8",
    )


def _write_text(path: Path, content: str) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(content, encoding="utf-8", newline="\n")


def _append_jsonl(path: Path, row: dict[str, Any]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("a", encoding="utf-8", newline="\n") as handle:
        handle.write(json.dumps(row, ensure_ascii=False, sort_keys=True) + "\n")


def _read_jsonl(path: Path) -> list[dict[str, Any]]:
    if not path.is_file():
        return []
    rows: list[dict[str, Any]] = []
    for line in path.read_text(encoding="utf-8").splitlines():
        if not line.strip():
            continue
        try:
            value = json.loads(line)
        except ValueError:
            continue
        if isinstance(value, dict):
            rows.append(value)
    return rows


def _compact_timestamp(now: str) -> str:
    value = "".join(ch for ch in now if ch.isalnum())
    return value or "snapshot"


def _one_line(value: str, max_chars: int = 400) -> str:
    single = _WHITESPACE_RE.sub(" ", str(value or "")).strip()
    if len(single) <= max_chars:
        return single
    return single[: max_chars - 1].rstrip() + "…"


def _fmt_weight(value: float) -> str:
    return f"{float(value):.3f}"


# ---------------------------------------------------------------------------
# Snapshot + CHANGELOG
# ---------------------------------------------------------------------------


def _snapshot_profile(workspace: Path, now: str) -> str:
    """Copy profile learning state (and the index) before changing anything."""
    timestamp = _compact_timestamp(now)
    history_root = workspace / HISTORY_REL
    name = timestamp
    suffix = 1
    while (history_root / name).exists():
        name = f"{timestamp}-{suffix}"
        suffix += 1
    snapshot_dir = history_root / name
    snapshot_dir.mkdir(parents=True, exist_ok=True)
    profile_dir = workspace / "profile"
    if profile_dir.is_dir():
        for path in sorted(profile_dir.rglob("*")):
            if not path.is_file():
                continue
            relative = path.relative_to(profile_dir)
            if relative.parts and relative.parts[0] == "history":
                continue
            target = snapshot_dir / relative
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(path, target)
    index_path = workspace / INDEX_REL
    if index_path.is_file():
        shutil.copy2(index_path, snapshot_dir / "index.sqlite")
    return f"{HISTORY_REL}/{name}"


def _append_changelog(workspace: Path, now: str, message: str) -> None:
    path = workspace / CHANGELOG_REL
    path.parent.mkdir(parents=True, exist_ok=True)
    existing = path.read_text(encoding="utf-8") if path.is_file() else ""
    if not existing.strip():
        existing = "# Learning changelog\n\n"
    elif not existing.endswith("\n"):
        existing += "\n"
    line = f"- {now}: {_one_line(message, 500)}\n"
    path.write_text(existing + line, encoding="utf-8", newline="\n")


# ---------------------------------------------------------------------------
# Redaction helpers (two-zone boundary)
# ---------------------------------------------------------------------------


def _load_redaction_context(workspace: Path) -> redact_lib.RedactionContext:
    existing_map: dict[str, Any] | None = None
    map_path = workspace / PLACEHOLDER_MAP_REL
    if map_path.is_file():
        try:
            loaded = redact_lib.load_json(map_path, None)
            if isinstance(loaded, dict):
                existing_map = loaded
        except (OSError, ValueError):
            existing_map = None
    return redact_lib.build_context(workspace, existing_map)


def _redact(ctx: redact_lib.RedactionContext, text: Any) -> str:
    return redact_lib.redact_text(str(text or ""), ctx, field_name=None)


def _persist_redaction_state(workspace: Path, ctx: redact_lib.RedactionContext) -> None:
    map_path = workspace / PLACEHOLDER_MAP_REL
    map_path.parent.mkdir(parents=True, exist_ok=True)
    map_path.write_text(
        json.dumps(ctx.registry.to_payload(), ensure_ascii=False, indent=2, sort_keys=True)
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


def _audit_names(workspace: Path, ctx: redact_lib.RedactionContext) -> list[str]:
    names: list[str] = []

    def add(value: Any) -> None:
        if not isinstance(value, str):
            return
        cleaned = " ".join(value.split()).strip()
        if cleaned and cleaned not in names:
            names.append(cleaned)

    for name in redact_audit._read_names(workspace):  # noqa: SLF001 - shared audit
        add(name)
    for name in ctx.my_names:
        add(name)
    for name in ctx.known_names.values():
        add(name)
    for name in ctx.orgs.values():
        add(name)
    display_names, _addresses = redact_lib.read_setup(workspace)
    for value in display_names.values():
        add(value)
    return names


def _audit_hits(
    workspace: Path, ctx: redact_lib.RedactionContext, texts: list[str]
) -> int:
    names = _audit_names(workspace, ctx)
    hits = 0
    for text in texts:
        if not text:
            continue
        counts = redact_audit.scan_text(str(text), names)
        hits += sum(counts.values())
    return hits


# ---------------------------------------------------------------------------
# Input validation helpers
# ---------------------------------------------------------------------------


def _text_field(value: Any) -> str:
    return value if isinstance(value, str) else ""


def _parse_common(payload: dict[str, Any]) -> dict[str, Any]:
    draft_id = _text_field(payload.get("draftId")).strip()
    if not draft_id:
        raise ValueError("draftId required")
    mode = _text_field(payload.get("mode")).strip() or "draft"
    email_type = _text_field(payload.get("type")).strip()
    if not email_type:
        raise ValueError("type required")
    language = _text_field(payload.get("language")).strip().lower() or "en"
    if language not in ("en", "ar", "mixed"):
        language = "mixed"
    category = _text_field(payload.get("recipientCategory")).strip()
    alias_raw = payload.get("recipientAlias")
    alias = _text_field(alias_raw).strip() or None
    context_summary = _text_field(payload.get("contextSummary"))
    options_raw = payload.get("optionsShown")
    if not isinstance(options_raw, list) or not options_raw:
        raise ValueError("optionsShown required")
    options: list[dict[str, Any]] = []
    for position, item in enumerate(options_raw, start=1):
        if not isinstance(item, dict):
            continue
        try:
            index = int(item.get("index") or position)
        except (TypeError, ValueError):
            index = position
        variation_id = _text_field(item.get("variationId")).strip() or None
        variation_label = _text_field(item.get("variationLabel")).strip()
        options.append(
            {
                "index": index,
                "variationId": variation_id,
                "variationLabel": variation_label,
                "subject": _text_field(item.get("subject")),
                "body": _text_field(item.get("body")),
            }
        )
    if not options:
        raise ValueError("optionsShown required")
    chosen = payload.get("chosen")
    if not isinstance(chosen, dict):
        raise ValueError("chosen option required")
    try:
        chosen_index = int(chosen.get("index") or payload.get("optionIndex") or 0)
    except (TypeError, ValueError):
        chosen_index = 0
    if chosen_index <= 0:
        raise ValueError("chosen option required")
    chosen_option = {
        "index": chosen_index,
        "variationId": _text_field(chosen.get("variationId")).strip() or None,
        "variationLabel": _text_field(chosen.get("variationLabel")).strip(),
        "subject": _text_field(chosen.get("subject")),
        "body": _text_field(chosen.get("body")),
        "signature": _text_field(chosen.get("signature")),
    }
    matched = next((item for item in options if item["index"] == chosen_index), None)
    if matched is not None:
        if not chosen_option["variationLabel"]:
            chosen_option["variationLabel"] = matched["variationLabel"]
        if not chosen_option["subject"]:
            chosen_option["subject"] = matched["subject"]
        if not chosen_option["body"]:
            chosen_option["body"] = matched["body"]
    accepted_raw = payload.get("acceptedSuggestions")
    accepted: list[dict[str, Any]] = []
    if isinstance(accepted_raw, list):
        for item in accepted_raw:
            if not isinstance(item, dict):
                continue
            value = _text_field(item.get("value")).strip()
            if not value:
                continue
            accepted.append(
                {
                    "entryId": _text_field(item.get("entryId")),
                    "topic": _text_field(item.get("topic")),
                    "value": value,
                    "source": _text_field(item.get("source")) or None,
                    "sensitivity": _text_field(item.get("sensitivity")) or None,
                }
            )
    exemplars_raw = payload.get("exemplarIds")
    exemplar_ids = [
        str(item).strip() for item in (exemplars_raw or []) if isinstance(item, str) and item.strip()
    ]
    critique_raw = payload.get("critique")
    critique = _text_field(critique_raw).strip() if isinstance(critique_raw, str) else ""
    return {
        "draft_id": draft_id,
        "mode": mode,
        "type": email_type,
        "language": language,
        "category": category,
        "alias": alias,
        "context_summary": context_summary,
        "options": options,
        "chosen": chosen_option,
        "accepted": accepted,
        "exemplar_ids": exemplar_ids,
        "critique": critique,
    }


def _chosen_text(chosen: dict[str, Any]) -> str:
    return f"{chosen.get('subject') or ''}\n{chosen.get('body') or ''}".strip()


# ---------------------------------------------------------------------------
# Weight math (Laplace-smoothed + floor)
# ---------------------------------------------------------------------------


def _apply_floor(base: dict[str, float], min_share: float) -> dict[str, float]:
    ids = list(base)
    if not ids:
        return {}
    min_share = max(0.0, float(min_share))
    if len(ids) * min_share >= 1.0 - 1e-12:
        return {item: 1.0 / len(ids) for item in ids}
    fixed: set[str] = set()
    free: set[str] = set(ids)
    while True:
        remaining = 1.0 - len(fixed) * min_share
        total_free = sum(base[item] for item in free)
        if total_free <= 0:
            alloc = {item: remaining / len(free) for item in free}
        else:
            alloc = {item: base[item] / total_free * remaining for item in free}
        below = [item for item in free if alloc[item] < min_share - 1e-12]
        if not below:
            result = {item: min_share for item in fixed}
            result.update(alloc)
            return result
        fixed.update(below)
        free.difference_update(below)


def _round_weights(weights: dict[str, float], min_share: float) -> dict[str, float]:
    rounded = {
        key: round(max(float(value), min_share), 4) for key, value in weights.items()
    }
    if not rounded:
        return {}
    residual = round(1.0 - sum(rounded.values()), 4)
    if residual:
        key = sorted(rounded, key=lambda item: (-rounded[item], item))[0]
        rounded[key] = round(rounded[key] + residual, 4)
    return rounded


def _normalized_priors(
    prior: dict[str, float], fallback: dict[str, float]
) -> dict[str, float]:
    ids = sorted(set(prior) | set(fallback))
    if not ids:
        return {}
    raw = {item: max(0.0, float(prior.get(item, 0.0))) for item in ids}
    total = sum(raw.values())
    if total <= 0:
        raw = {item: max(0.0, float(fallback.get(item, 0.0))) for item in ids}
        total = sum(raw.values())
    if total <= 0:
        return {item: 1.0 / len(ids) for item in ids}
    return {item: raw[item] / total for item in ids}


def _laplace_weights(
    priors: dict[str, float],
    picks: dict[str, int],
    min_share: float,
) -> dict[str, float]:
    total_picks = sum(int(picks.get(item, 0)) for item in priors)
    base = {
        item: (int(picks.get(item, 0)) + priors[item]) / (total_picks + 1.0)
        for item in priors
    }
    floored = _apply_floor(base, min_share)
    return _round_weights(floored, min_share)


def _load_weights(workspace: Path) -> tuple[dict[str, Any] | None, str | None]:
    path = workspace / WEIGHTS_REL
    if not path.is_file():
        return None, "weights_missing"
    try:
        weights = _read_json(path)
    except (OSError, ValueError):
        return None, "weights_invalid"
    if not isinstance(weights, dict) or not isinstance(weights.get("types"), dict):
        return None, "weights_invalid"
    return weights, None


# ---------------------------------------------------------------------------
# Avoid phrase extraction
# ---------------------------------------------------------------------------


def _clean_phrase(raw: str) -> str:
    value = _WHITESPACE_RE.sub(" ", str(raw or "")).strip()
    value = value.strip(" \t\r\n\"'“”«»`.,;:!?؟،؛-–—")
    return value[:MAX_PHRASE_CHARS].strip()


def _normalized_phrase_tokens(text: str) -> list[str]:
    tokens: list[str] = []
    for token in _WORD_TOKEN_RE.findall(text or ""):
        if token.startswith("<") or token.startswith("["):
            tokens.append(token.lower())
        else:
            tokens.append(hybrid_common.normalize_arabic_search(token))
    return [token for token in tokens if token]


def _phrase_key(text: str) -> str:
    return " ".join(_normalized_phrase_tokens(text))


def _is_usable_phrase(phrase: str) -> bool:
    cleaned = _clean_phrase(phrase)
    if not cleaned:
        return False
    if cleaned.startswith("#"):
        return False
    tokens = _WORD_TOKEN_RE.findall(cleaned)
    non_placeholder = [token for token in tokens if not _PLACEHOLDER_RE.fullmatch(token)]
    if len(non_placeholder) < 2:
        return False
    if len(tokens) > MAX_PHRASE_WORDS:
        return False
    key = _phrase_key(cleaned)
    if not key or len(key) < 3:
        return False
    return True


def _extract_avoid_phrases(
    critique: str,
    source_texts: list[str],
    keep_texts: list[str],
    diff_removed: list[str] | None = None,
) -> list[str]:
    """Deterministic criticized/rejected phrases, already redacted.

    Sources: quoted/cued phrases in the critique, contiguous n-grams from the
    rejected/edited source text that the critique repeats, removed diff phrases,
    and seeded generic phrases present in the source when a critique is given.
    Phrases that remain in the kept/final text are never added.
    """
    normalized_keep = type_common.normalize_text("\n".join(keep_texts))
    source_joined = "\n".join(text for text in source_texts if text)
    normalized_source = type_common.normalize_text(source_joined)
    normalized_critique = type_common.normalize_text(critique)
    source_tokens = _WORD_TOKEN_RE.findall(source_joined)
    normalized_source_tokens = [
        hybrid_common.normalize_arabic_search(token) if not token.startswith(("<", "[")) else token.lower()
        for token in source_tokens
    ]

    candidates: list[str] = []

    def consider(raw: str) -> None:
        phrase = _clean_phrase(raw)
        if not _is_usable_phrase(phrase):
            return
        key = _phrase_key(phrase)
        if not key:
            return
        if key in normalized_keep:
            return
        if not any(_phrase_key(existing) == key for existing in candidates):
            candidates.append(phrase)

    if critique:
        # 1. Quoted phrases in the critique.
        for pattern in _QUOTE_PATTERNS:
            for match in pattern.finditer(critique):
                consider(match.group(1))
        # 2. Cue phrases ("avoid ...", "don't say ...").
        for match in _CRITIQUE_CUE_RE.finditer(critique):
            consider(match.group(1))
        # 3. Contiguous n-grams of the rejected/edited source repeated in the critique.
        for size in range(6, 1, -1):
            if len(source_tokens) < size:
                continue
            for start in range(len(source_tokens) - size + 1):
                raw_ngram = " ".join(source_tokens[start : start + size])
                ngram_key = " ".join(
                    normalized_source_tokens[start : start + size]
                )
                if not ngram_key or ngram_key not in normalized_critique:
                    continue
                consider(raw_ngram)
        # 4. Seeded generic avoid phrases present in the source when criticized.
        for phrase in type_common.AVOID_PHRASES:
            normalized = type_common.normalize_phrase(phrase)
            if normalized and normalized in normalized_source:
                consider(phrase)

    # 5. Phrases removed by the edit itself (already redacted diff).
    for phrase in diff_removed or []:
        if len(_WORD_TOKEN_RE.findall(phrase)) >= MIN_DIFF_PHRASE_WORDS:
            consider(phrase)

    return candidates


def _read_avoid_lines(workspace: Path) -> list[str]:
    path = workspace / AVOID_REL
    if not path.is_file():
        return []
    lines: list[str] = []
    for line in path.read_text(encoding="utf-8").splitlines():
        stripped = line.strip()
        if stripped and not stripped.startswith("#"):
            lines.append(stripped)
    return lines


def _apply_avoid_additions(workspace: Path, new_phrases: list[str]) -> list[str]:
    if not new_phrases:
        return []
    existing = _read_avoid_lines(workspace)
    seen = {type_common.normalize_phrase(line) for line in existing}
    added: list[str] = []
    for phrase in new_phrases:
        key = type_common.normalize_phrase(phrase)
        if not key or key in seen:
            continue
        seen.add(key)
        existing.append(phrase)
        added.append(phrase)
    if not added:
        return []
    _write_text(workspace / AVOID_REL, "\n".join(existing) + ("\n" if existing else ""))
    # Keep the email-types state summary in sync when it exists.
    state_path = workspace / TYPES_STATE_REL
    if state_path.is_file():
        try:
            state = _read_json(state_path)
        except (OSError, ValueError):
            state = None
        if isinstance(state, dict) and isinstance(state.get("avoidPhrases"), dict):
            avoid_state = state["avoidPhrases"]
            phrases = avoid_state.get("phrases")
            if not isinstance(phrases, list):
                phrases = []
            known = {type_common.normalize_phrase(str(item)) for item in phrases}
            changed = False
            for phrase in added:
                key = type_common.normalize_phrase(phrase)
                if key and key not in known:
                    phrases.append(phrase)
                    known.add(key)
                    changed = True
            if changed:
                avoid_state["phrases"] = phrases
                avoid_state.setdefault("path", AVOID_REL)
                _write_json(state_path, state)
    return added


# ---------------------------------------------------------------------------
# Diff computation
# ---------------------------------------------------------------------------


def _split_greeting_signoff(body: str, signature: str) -> tuple[str, str]:
    greeting, _core, signoff, _sig_lines = parse_lib.split_greeting_signoff(body or "")
    if not signoff and signature.strip():
        first_line = next(
            (line.strip() for line in signature.splitlines() if line.strip()), ""
        )
        if first_line and parse_lib._is_signoff_line(first_line):  # noqa: SLF001
            signoff = first_line
    if not greeting:
        lines = [line.strip() for line in (body or "").splitlines() if line.strip()]
        if lines:
            candidate = lines[0]
            if len(candidate.split()) <= 8 and (
                parse_lib._is_greeting_line(candidate)  # noqa: SLF001
                or candidate.endswith((",", "،", ":"))
            ):
                greeting = candidate
    return greeting.strip(), signoff.strip()


def _diff_tokens(text: str) -> tuple[list[str], list[str]]:
    raw_tokens = _WORD_TOKEN_RE.findall(text or "")
    normalized: list[str] = []
    for token in raw_tokens:
        if token.startswith("<") or token.startswith("["):
            normalized.append(token.lower())
        else:
            normalized.append(hybrid_common.normalize_arabic_search(token))
    return raw_tokens, normalized


def _clean_diff_phrase(tokens: list[str]) -> str:
    phrase = _WHITESPACE_RE.sub(" ", " ".join(tokens)).strip()
    phrase = phrase.strip(" \t\n\"'“”«»`.,;:!?؟،؛-–—")
    if len(phrase) > MAX_PHRASE_CHARS:
        phrase = phrase[: MAX_PHRASE_CHARS - 1].rstrip() + "…"
    return phrase


def compute_diff(
    original_subject: str,
    original_body: str,
    final_subject: str,
    final_body: str,
    signature: str = "",
) -> dict[str, Any]:
    orig_tokens, orig_norm = _diff_tokens(original_body)
    final_tokens, final_norm = _diff_tokens(final_body)
    matcher = difflib.SequenceMatcher(a=orig_norm, b=final_norm, autojunk=False)
    removed: list[str] = []
    added: list[str] = []

    def add_phrase(target: list[str], tokens: list[str]) -> None:
        if len(tokens) < MIN_DIFF_PHRASE_WORDS:
            return
        phrase = _clean_diff_phrase(tokens)
        if not phrase or _PLACEHOLDER_RE.fullmatch(phrase):
            return
        if _phrase_key(phrase) and not any(
            _phrase_key(existing) == _phrase_key(phrase) for existing in target
        ):
            target.append(phrase)

    for tag, i1, i2, j1, j2 in matcher.get_opcodes():
        if tag == "equal":
            continue
        if tag in ("delete", "replace"):
            add_phrase(removed, orig_tokens[i1:i2])
        if tag in ("insert", "replace"):
            add_phrase(added, final_tokens[j1:j2])

    greeting_before, signoff_before = _split_greeting_signoff(original_body, signature)
    greeting_after, signoff_after = _split_greeting_signoff(final_body, signature)
    return {
        "originalWords": len(orig_tokens),
        "finalWords": len(final_tokens),
        "wordDelta": len(final_tokens) - len(orig_tokens),
        "removedPhrases": removed,
        "addedPhrases": added,
        "greetingBefore": greeting_before,
        "greetingAfter": greeting_after,
        "greetingChanged": greeting_before != greeting_after,
        "signoffBefore": signoff_before,
        "signoffAfter": signoff_after,
        "signoffChanged": signoff_before != signoff_after,
        "subjectChanged": original_subject.strip() != final_subject.strip(),
    }


# ---------------------------------------------------------------------------
# Pick
# ---------------------------------------------------------------------------


def _pick_weights_update(
    workspace: Path,
    common: dict[str, Any],
    now: str,
    chosen: dict[str, Any],
    min_share_hint: float | None = None,
) -> tuple[dict[str, Any], str | None]:
    weights, error = _load_weights(workspace)
    if error:
        return {"updated": False, "minShare": 0.1, "changes": [], "categoryPreference": None}, error
    assert weights is not None
    defaults = weights.get("defaults") if isinstance(weights.get("defaults"), dict) else {}
    try:
        min_share = float(defaults.get("minShare", 0.1))
    except (TypeError, ValueError):
        min_share = 0.1
    min_share = max(0.0, min(0.95, min_share))
    bucket = (
        weights.get("types", {})
        .get(common["type"], {})
        .get(common["language"])
    )
    if not isinstance(bucket, dict) or not isinstance(bucket.get("variations"), dict):
        return {"updated": False, "minShare": min_share, "changes": [], "categoryPreference": None}, None
    variations = bucket["variations"]
    chosen_id = chosen.get("variationId")
    if not chosen_id or chosen_id not in variations:
        return {"updated": False, "minShare": min_share, "changes": [], "categoryPreference": None}, None

    variation_ids = sorted(variations)
    priors_raw: dict[str, float] = {}
    fallback_raw: dict[str, float] = {}
    before: dict[str, float] = {}
    picks: dict[str, int] = {}
    for vid in variation_ids:
        entry = variations.get(vid) if isinstance(variations.get(vid), dict) else {}
        observed = entry.get("observedShare")
        weight_value = entry.get("weight")
        try:
            observed_f = float(observed) if observed is not None else 0.0
        except (TypeError, ValueError):
            observed_f = 0.0
        try:
            weight_f = float(weight_value) if weight_value is not None else 0.0
        except (TypeError, ValueError):
            weight_f = 0.0
        priors_raw[vid] = observed_f
        fallback_raw[vid] = weight_f
        before[vid] = weight_f
        try:
            picks[vid] = int(entry.get("picks") or 0)
        except (TypeError, ValueError):
            picks[vid] = 0
    priors = _normalized_priors(priors_raw, fallback_raw)
    picks[chosen_id] = picks.get(chosen_id, 0) + 1
    new_weights = _laplace_weights(priors, picks, min_share)
    for vid in variation_ids:
        entry = variations[vid]
        if not isinstance(entry, dict):
            continue
        entry["weight"] = new_weights[vid]
        entry["picks"] = picks[vid]
    changes = [
        {
            "variationId": vid,
            "label": str(variations[vid].get("name") or vid),
            "before": round(before[vid], 4),
            "after": new_weights[vid],
            "picks": picks[vid],
        }
        for vid in variation_ids
    ]

    category_preference: dict[str, Any] | None = None
    category = common["category"]
    if category:
        tracking = bucket.get("categoryPicks")
        if not isinstance(tracking, dict):
            tracking = {}
        entry = tracking.get(category)
        if not isinstance(entry, dict):
            entry = {}
        counts_raw = entry.get("counts")
        counts: dict[str, int] = {}
        if isinstance(counts_raw, dict):
            for key, value in counts_raw.items():
                try:
                    counts[str(key)] = int(value)
                except (TypeError, ValueError):
                    continue
        counts[chosen_id] = counts.get(chosen_id, 0) + 1
        last = entry.get("lastVariationId")
        try:
            streak = int(entry.get("streak") or 0)
        except (TypeError, ValueError):
            streak = 0
        if last == chosen_id:
            streak += 1
        else:
            last = chosen_id
            streak = 1
        preferred = entry.get("preferredVariationId")
        if streak >= CATEGORY_CONSISTENCY_PICKS:
            category_weights = _laplace_weights(priors, counts, min_share)
            for vid in variation_ids:
                variation_entry = variations.get(vid)
                if not isinstance(variation_entry, dict):
                    continue
                per_category = variation_entry.get("recipientCategories")
                if not isinstance(per_category, dict):
                    per_category = {}
                per_category[category] = category_weights[vid]
                variation_entry["recipientCategories"] = per_category
            preferred = chosen_id
            category_preference = {
                "category": category,
                "variationId": chosen_id,
                "label": str(variations[chosen_id].get("name") or chosen_id),
                "streak": streak,
                "weights": category_weights,
            }
        tracking[category] = {
            "counts": counts,
            "lastVariationId": last,
            "streak": streak,
            "preferredVariationId": preferred,
            "updatedAt": now,
        }
        bucket["categoryPicks"] = tracking

    weights["updatedAt"] = now
    if not isinstance(weights.get("schema"), int):
        weights["schema"] = 1
    defaults.setdefault("minShare", min_share)
    defaults.setdefault("smoothing", "laplace")
    weights["defaults"] = defaults
    _write_json(workspace / WEIGHTS_REL, weights)
    return {
        "updated": True,
        "minShare": min_share,
        "changes": changes,
        "categoryPreference": category_preference,
    }, None


def run_pick(workspace: Path, payload: dict[str, Any], *, now: str) -> dict[str, Any]:
    common = _parse_common(payload)
    chosen = common["chosen"]
    ctx = _load_redaction_context(workspace)
    category = common["category"] or "uncategorized"

    context_summary_redacted = _one_line(
        _redact(ctx, common["context_summary"]), MAX_CONTEXT_SUMMARY_CHARS
    )
    options_redacted: list[dict[str, Any]] = []
    for option in common["options"]:
        options_redacted.append(
            {
                "index": option["index"],
                "variationId": option["variationId"],
                "variationLabel": option["variationLabel"],
                "subject": _redact(ctx, option["subject"]),
                "body": _redact(ctx, option["body"]),
            }
        )
    chosen_subject = _redact(ctx, chosen["subject"])
    chosen_body = _redact(ctx, chosen["body"])
    critique_redacted = (
        _redact(ctx, common["critique"]).strip() if common["critique"] else ""
    )

    diff_removed: list[str] = []
    source_texts = [
        f"{option['subject']}\n{option['body']}" for option in options_redacted
    ]
    keep_texts = [f"{chosen_subject}\n{chosen_body}"]
    avoid_candidates = (
        _extract_avoid_phrases(critique_redacted, source_texts, keep_texts)
        if critique_redacted
        else []
    )
    audit_texts = [
        context_summary_redacted,
        chosen_subject,
        chosen_body,
        critique_redacted,
        *avoid_candidates,
    ]
    for option in options_redacted:
        audit_texts.extend([option["subject"], option["body"]])
    if _audit_hits(workspace, ctx, audit_texts) > 0:
        return _error("audit_hits")

    # Validate weights before taking a snapshot so a missing weights file does
    # not leave a stray empty snapshot.
    weights_check, weight_error = _load_weights(workspace)
    if weight_error:
        return _error(weight_error)

    snapshot_path = _snapshot_profile(workspace, now)
    _persist_redaction_state(workspace, ctx)

    weights_result, error = _pick_weights_update(workspace, common, now, chosen)
    if error:
        return _error(error)

    avoided_added = _apply_avoid_additions(workspace, avoid_candidates)

    changes_by_id = {
        item["variationId"]: item for item in weights_result.get("changes") or []
    }
    chosen_variation_id = chosen.get("variationId")
    chosen_label = chosen.get("variationLabel") or (
        changes_by_id.get(chosen_variation_id, {}).get("label") if chosen_variation_id else ""
    ) or f"Option {chosen['index']}"
    category_preference = weights_result.get("categoryPreference")

    if weights_result.get("updated") and chosen_variation_id in changes_by_id:
        change = changes_by_id[chosen_variation_id]
        summary = (
            f"Picked Option {chosen['index']} ({chosen_label}) at {category} · weight "
            f"{_fmt_weight(change['before'])} → {_fmt_weight(change['after'])}; other "
            f"Variations lowered (floor {round(weights_result['minShare'] * 100)}%)."
        )
        if category_preference:
            summary += (
                f" {category_preference['category']} now prefers "
                f"{category_preference['label']} ({category_preference['streak']} consistent picks)."
            )
    else:
        summary = (
            f"Picked Option {chosen['index']} ({chosen_label}) at {category}; choice logged "
            "(no matching Variation weight to update)."
        )
    if avoided_added:
        summary += f" Added {len(avoided_added)} avoid phrase(s)."

    summary = _one_line(summary)
    choice_row = {
        "schema": 1,
        "timestamp": now,
        "mode": common["mode"],
        "type": common["type"],
        "language": common["language"],
        "recipientCategory": category,
        "recipientAlias": common["alias"],
        "contextSummary": context_summary_redacted,
        "optionsShown": options_redacted,
        "chosen": {
            "optionIndex": chosen["index"],
            "variationId": chosen_variation_id,
            "variationLabel": chosen_label,
            "subject": chosen_subject,
            "body": chosen_body,
        },
        "acceptedSuggestions": common["accepted"],
        "exemplarIds": common["exemplar_ids"],
        "critique": critique_redacted or None,
        "avoidedPhrasesAdded": avoided_added,
        "snapshotPath": snapshot_path,
        "summary": summary,
    }
    log_path = workspace / CHOICES_REL
    _append_jsonl(log_path, choice_row)
    _append_changelog(workspace, now, f"Pick: {summary}")

    result = {
        "action": "pick",
        "summary": summary,
        "draftId": common["draft_id"],
        "mode": common["mode"],
        "type": common["type"],
        "language": common["language"],
        "recipientCategory": category,
        "chosenOption": chosen["index"],
        "chosenVariationId": chosen_variation_id,
        "chosenVariationLabel": chosen_label,
        "snapshotPath": snapshot_path,
        "changelogPath": CHANGELOG_REL,
        "choicesPath": CHOICES_REL,
        "editsPath": None,
        "finalsPath": None,
        "avoidedPhrasesAdded": avoided_added,
        "weights": weights_result,
        "edit": None,
        "final": None,
    }
    return {"status": "ok", "result": result}


# ---------------------------------------------------------------------------
# Edit
# ---------------------------------------------------------------------------


def _unique_id(workspace: Path, prefix: str, now: str, existing: set[str]) -> str:
    base = f"{prefix}_{_compact_timestamp(now)}"
    candidate = base
    suffix = 1
    while candidate in existing or (
        workspace / PRIVATE_EDITS_REL / f"{candidate}.json"
    ).exists() or (workspace / PRIVATE_FINALS_REL / f"{candidate}.json").exists():
        candidate = f"{base}_{suffix}"
        suffix += 1
    return candidate


def run_edit(workspace: Path, payload: dict[str, Any], *, now: str) -> dict[str, Any]:
    common = _parse_common(payload)
    chosen = common["chosen"]
    final_raw = payload.get("final")
    if not isinstance(final_raw, dict):
        raise ValueError("final text required")
    final_subject_raw = _text_field(final_raw.get("subject"))
    final_body_raw = _text_field(final_raw.get("body"))
    if not final_body_raw.strip():
        raise ValueError("final body required")
    category = common["category"] or "uncategorized"

    ctx = _load_redaction_context(workspace)
    original_subject = _redact(ctx, chosen["subject"])
    original_body = _redact(ctx, chosen["body"])
    final_subject = _redact(ctx, final_subject_raw)
    final_body = _redact(ctx, final_body_raw)
    context_summary_redacted = _one_line(
        _redact(ctx, common["context_summary"]), MAX_CONTEXT_SUMMARY_CHARS
    )
    critique_redacted = (
        _redact(ctx, common["critique"]).strip() if common["critique"] else ""
    )
    diff = compute_diff(
        original_subject,
        original_body,
        final_subject,
        final_body,
        chosen.get("signature") or "",
    )
    avoid_candidates = _extract_avoid_phrases(
        critique_redacted,
        [f"{original_subject}\n{original_body}"],
        [f"{final_subject}\n{final_body}"],
        diff.get("removedPhrases") or [],
    )
    audit_texts = [
        context_summary_redacted,
        original_subject,
        original_body,
        final_subject,
        final_body,
        critique_redacted,
        *avoid_candidates,
    ]
    if _audit_hits(workspace, ctx, audit_texts) > 0:
        return _error("audit_hits")

    snapshot_path = _snapshot_profile(workspace, now)
    _persist_redaction_state(workspace, ctx)

    existing_ids = {
        str(row.get("editId"))
        for row in _read_jsonl(workspace / EDITS_REL)
        if row.get("editId")
    }
    edit_id = _unique_id(workspace, "edit", now, existing_ids)
    avoided_added = _apply_avoid_additions(workspace, avoid_candidates)

    edit_label = chosen.get("variationLabel") or f"Option {chosen['index']}"
    summary_parts = [
        f"Edited Option {chosen['index']} ({edit_label})",
        f"{diff['originalWords']} → {diff['finalWords']} words ({diff['wordDelta']:+d})",
        f"{len(diff['removedPhrases'])} removed / {len(diff['addedPhrases'])} added phrase(s)",
    ]
    if diff["greetingChanged"]:
        summary_parts.append("greeting changed")
    if diff["signoffChanged"]:
        summary_parts.append("sign-off changed")
    if avoided_added:
        summary_parts.append(f"added {len(avoided_added)} avoid phrase(s)")
    summary_parts.append(
        "raw pair saved in Private Zone; redacted copy in feedback/edits.jsonl"
    )
    summary = _one_line(" · ".join(summary_parts))

    private_rel = f"{PRIVATE_EDITS_REL}/{edit_id}.json"
    private_record = {
        "schema": 1,
        "editId": edit_id,
        "draftId": common["draft_id"],
        "timestamp": now,
        "mode": common["mode"],
        "type": common["type"],
        "language": common["language"],
        "recipientCategory": category,
        "recipientAlias": common["alias"],
        "chosenOption": chosen["index"],
        "variationId": chosen.get("variationId"),
        "variationLabel": chosen.get("variationLabel"),
        "raw": {
            "original": {
                "subject": chosen["subject"],
                "body": chosen["body"],
            },
            "final": {"subject": final_subject_raw, "body": final_body_raw},
            "critique": common["critique"] or None,
        },
        "redacted": {
            "original": {"subject": original_subject, "body": original_body},
            "final": {"subject": final_subject, "body": final_body},
            "critique": critique_redacted or None,
        },
        "diff": diff,
        "avoidedPhrasesAdded": avoided_added,
        "snapshotPath": snapshot_path,
        "feedbackPath": EDITS_REL,
    }
    _write_json(workspace / private_rel, private_record)

    feedback_row = {
        "schema": 1,
        "editId": edit_id,
        "timestamp": now,
        "draftId": common["draft_id"],
        "mode": common["mode"],
        "type": common["type"],
        "language": common["language"],
        "recipientCategory": category,
        "recipientAlias": common["alias"],
        "contextSummary": context_summary_redacted,
        "chosenOption": chosen["index"],
        "variationId": chosen.get("variationId"),
        "variationLabel": chosen.get("variationLabel"),
        "original": {"subject": original_subject, "body": original_body},
        "final": {"subject": final_subject, "body": final_body},
        "diff": diff,
        "critiqueProvided": bool(common["critique"]),
        "critique": critique_redacted or None,
        "avoidedPhrasesAdded": avoided_added,
        "snapshotPath": snapshot_path,
        "privatePath": private_rel,
        "summary": summary,
    }
    _append_jsonl(workspace / EDITS_REL, feedback_row)
    _append_changelog(workspace, now, f"Edit: {summary}")

    # Ticket 20: derive Lessons from this redacted Edit pair into
    # profile/lessons.md (or log only / ask the confirmation question).
    import lessons as lessons_lib  # local import avoids a module cycle

    explicit_marker_kind = lessons_lib.detect_explicit_marker(common["critique"])
    lesson_result = lessons_lib.derive_from_edit(
        workspace,
        {
            "editId": edit_id,
            "mode": common["mode"],
            "language": common["language"],
            "type": common["type"],
            "critique": critique_redacted,
            "explicitMarkerKind": explicit_marker_kind,
            "diff": diff,
            "original": {"subject": original_subject, "body": original_body},
            "final": {"subject": final_subject, "body": final_body},
            "snapshotPath": snapshot_path,
        },
        now=now,
    )

    result = {
        "action": "edit",
        "summary": summary,
        "draftId": common["draft_id"],
        "mode": common["mode"],
        "type": common["type"],
        "language": common["language"],
        "recipientCategory": category,
        "chosenOption": chosen["index"],
        "chosenVariationId": chosen.get("variationId"),
        "chosenVariationLabel": chosen.get("variationLabel") or "",
        "snapshotPath": snapshot_path,
        "changelogPath": CHANGELOG_REL,
        "choicesPath": None,
        "editsPath": EDITS_REL,
        "finalsPath": None,
        "avoidedPhrasesAdded": avoided_added,
        "weights": {
            "updated": False,
            "minShare": 0.1,
            "changes": [],
            "categoryPreference": None,
        },
        "lesson": lesson_result,
        "edit": {
            "editId": edit_id,
            "privatePath": private_rel,
            "feedbackPath": EDITS_REL,
            "original": {"subject": original_subject, "body": original_body},
            "final": {"subject": final_subject, "body": final_body},
            "diff": diff,
            "critiqueProvided": bool(common["critique"]),
            "critique": critique_redacted or None,
        },
        "final": None,
    }
    return {"status": "ok", "result": result}


# ---------------------------------------------------------------------------
# Final promotion
# ---------------------------------------------------------------------------


def _index_search_text(record: dict[str, Any]) -> str:
    return hybrid_common.search_text_for(record)


def _ensure_index(workspace: Path, now: str) -> sqlite3.Connection:
    index_path = workspace / INDEX_REL
    index_path.parent.mkdir(parents=True, exist_ok=True)
    fresh = not index_path.is_file()
    connection = sqlite3.connect(str(index_path))
    if fresh:
        import build_index

        connection.executescript(build_index._SCHEMA_SQL)  # noqa: SLF001
        meta_values = {
            "schema": "1",
            "builtAt": now,
            "embedderModelId": "keyword-only",
            "embedderModelName": "Keyword-only (BM25)",
            "embedderDimensions": "0",
            "keywordOnly": "1",
            "totalEmails": "0",
            "learningEmails": "0",
            "holdoutEmails": "0",
            "embeddingRows": "0",
        }
        connection.executemany(
            "INSERT OR REPLACE INTO meta (key, value) VALUES (?, ?)",
            sorted(meta_values.items()),
        )
        connection.commit()
    return connection


def _update_index_meta(workspace: Path, now: str, added_source: str) -> None:
    counts: dict[str, int] = {}
    total = 0
    learning = 0
    holdout = 0
    index_path = workspace / INDEX_REL
    try:
        connection = sqlite3.connect(str(index_path))
        try:
            row = connection.execute(
                "SELECT COUNT(*), SUM(CASE WHEN is_holdout = 0 THEN 1 ELSE 0 END), "
                "SUM(CASE WHEN is_holdout = 1 THEN 1 ELSE 0 END) FROM emails"
            ).fetchone()
            total = int(row[0] or 0) if row else 0
            learning = int(row[1] or 0) if row else 0
            holdout = int(row[2] or 0) if row else 0
            for source, count in connection.execute(
                "SELECT source, COUNT(*) FROM emails GROUP BY source"
            ).fetchall():
                counts[str(source)] = int(count)
            connection.execute(
                "INSERT OR REPLACE INTO meta (key, value) VALUES ('totalEmails', ?)",
                (str(total),),
            )
            connection.execute(
                "INSERT OR REPLACE INTO meta (key, value) VALUES ('learningEmails', ?)",
                (str(learning),),
            )
            connection.commit()
        finally:
            connection.close()
    except sqlite3.Error:
        return
    meta_path = workspace / INDEX_META_REL
    meta: dict[str, Any] = {}
    if meta_path.is_file():
        try:
            loaded = _read_json(meta_path)
            if isinstance(loaded, dict):
                meta = loaded
        except (OSError, ValueError):
            meta = {}
    embedder = meta.get("embedder") if isinstance(meta.get("embedder"), dict) else {
        "modelId": "keyword-only",
        "modelName": "Keyword-only (BM25)",
        "dimensions": 0,
        "keywordOnly": True,
    }
    embedding_rows = int(meta.get("embeddingRows") or 0)
    payload = {
        "schema": int(meta.get("schema") or 1),
        "builtAt": str(meta.get("builtAt") or now),
        "index": INDEX_REL,
        "indexMeta": INDEX_META_REL,
        "totalEmails": total,
        "learningEmails": learning,
        "holdoutEmails": holdout,
        "ftsRows": total,
        "embeddingRows": embedding_rows,
        "skipped": int(meta.get("skipped") or 0),
        "languageCounts": meta.get("languageCounts") or {},
        "sourceCounts": counts,
        "embedder": embedder,
    }
    _write_json(meta_path, payload)


def _promote_to_index(workspace: Path, record: dict[str, Any], now: str) -> bool:
    connection = _ensure_index(workspace, now)
    search_text = _index_search_text(record)
    try:
        existing = connection.execute(
            "SELECT id FROM emails WHERE id = ?", (record["id"],)
        ).fetchone()
        if existing is not None:
            connection.execute("DELETE FROM emails WHERE id = ?", (record["id"],))
        cursor = connection.execute(
            """
            INSERT INTO emails (
                id, lang, "type", recipient_category, recipient_alias,
                tone, date, source, weight, thread_id, is_holdout, source_id,
                subject, greeting, body, signoff, incoming_text, search_text,
                embedding, embedding_dim
            ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
            """,
            (
                record["id"],
                record["language"],
                record.get("type"),
                record.get("recipient_category"),
                record.get("recipient_alias"),
                record.get("tone"),
                record.get("date"),
                record.get("source") or APPROVED_DRAFT_SOURCE,
                float(record.get("weight") or 1.0),
                record.get("thread_id"),
                0,
                record.get("source_id"),
                record.get("subject") or "",
                record.get("greeting") or "",
                record.get("body") or "",
                record.get("signoff") or "",
                record.get("incoming_text") or "",
                search_text,
                None,
                None,
            ),
        )
        rowid = cursor.lastrowid
        connection.execute(
            "INSERT INTO emails_fts (rowid, search_text) VALUES (?, ?)",
            (rowid, search_text),
        )
        connection.commit()
    finally:
        connection.close()
    _update_index_meta(workspace, now, APPROVED_DRAFT_SOURCE)
    return True


def run_final(workspace: Path, payload: dict[str, Any], *, now: str) -> dict[str, Any]:
    common = _parse_common(payload)
    chosen = common["chosen"]
    final_raw = payload.get("final")
    if not isinstance(final_raw, dict):
        raise ValueError("final text required")
    final_subject_raw = _text_field(final_raw.get("subject"))
    final_body_raw = _text_field(final_raw.get("body"))
    if not final_body_raw.strip():
        raise ValueError("final body required")
    category = common["category"] or "uncategorized"
    edit_id_raw = payload.get("editId")
    edit_id = _text_field(edit_id_raw).strip() or None

    ctx = _load_redaction_context(workspace)
    redacted_subject = _redact(ctx, final_subject_raw)
    redacted_body = _redact(ctx, final_body_raw)
    audit_texts = [redacted_subject, redacted_body]
    if _audit_hits(workspace, ctx, audit_texts) > 0:
        return _error("audit_hits")

    existing_ids = {
        str(row.get("finalId"))
        for row in _read_jsonl(workspace / FINALS_REL)
        if row.get("finalId")
    }
    final_id = _unique_id(workspace, "final", now, existing_ids)
    index_id = final_id
    greeting, signoff = _split_greeting_signoff(redacted_body, chosen.get("signature") or "")
    tone = type_common.classify_tone(
        {
            "subject": redacted_subject,
            "greeting": greeting,
            "body": redacted_body,
            "signoff": signoff,
        }
    )

    snapshot_path = _snapshot_profile(workspace, now)
    _persist_redaction_state(workspace, ctx)

    approved_record = {
        "id": index_id,
        "thread_id": f"thr_{final_id}",
        "date": now,
        "language": common["language"],
        "type": common["type"],
        "recipient_category": category if category != "uncategorized" else None,
        "recipient_alias": common["alias"],
        "tone": tone,
        "source": APPROVED_DRAFT_SOURCE,
        "weight": 1.0,
        "source_id": "app_final",
        "subject": redacted_subject,
        "greeting": greeting,
        "body": redacted_body,
        "signoff": signoff,
        "incoming_text": "",
        "draft_id": common["draft_id"],
        "created_at": now,
    }
    _append_jsonl(workspace / APPROVED_REL, approved_record)
    promoted = False
    try:
        promoted = _promote_to_index(workspace, approved_record, now)
    except sqlite3.Error:
        return _error("index_invalid")

    private_rel = f"{PRIVATE_FINALS_REL}/{final_id}.json"
    private_record = {
        "schema": 1,
        "finalId": final_id,
        "draftId": common["draft_id"],
        "timestamp": now,
        "mode": common["mode"],
        "type": common["type"],
        "language": common["language"],
        "recipientCategory": category,
        "recipientAlias": common["alias"],
        "chosenOption": chosen["index"],
        "variationId": chosen.get("variationId"),
        "variationLabel": chosen.get("variationLabel"),
        "editId": edit_id,
        "raw": {"subject": final_subject_raw, "body": final_body_raw},
        "redacted": {
            "subject": redacted_subject,
            "body": redacted_body,
            "greeting": greeting,
            "signoff": signoff,
        },
        "indexId": index_id,
        "source": APPROVED_DRAFT_SOURCE,
        "snapshotPath": snapshot_path,
        "feedbackPath": FINALS_REL,
        "approvedDraftsPath": APPROVED_REL,
    }
    _write_json(workspace / private_rel, private_record)

    summary = _one_line(
        f"Final saved and promoted as approved_draft ({final_id}) · redacted locally before "
        f"promotion; retrieval caps approved drafts at {round(APPROVED_DRAFT_CAP * 100)}% · "
        f"snapshot {snapshot_path}."
    )
    feedback_row = {
        "schema": 1,
        "finalId": final_id,
        "indexId": index_id,
        "timestamp": now,
        "draftId": common["draft_id"],
        "mode": common["mode"],
        "type": common["type"],
        "language": common["language"],
        "recipientCategory": category,
        "recipientAlias": common["alias"],
        "chosenOption": chosen["index"],
        "variationId": chosen.get("variationId"),
        "variationLabel": chosen.get("variationLabel"),
        "editId": edit_id,
        "source": APPROVED_DRAFT_SOURCE,
        "subject": redacted_subject,
        "body": redacted_body,
        "greeting": greeting,
        "signoff": signoff,
        "tone": tone,
        "promoted": promoted,
        "capFraction": APPROVED_DRAFT_CAP,
        "privatePath": private_rel,
        "snapshotPath": snapshot_path,
        "summary": summary,
    }
    _append_jsonl(workspace / FINALS_REL, feedback_row)
    _append_changelog(workspace, now, f"Final: {summary}")

    result = {
        "action": "final",
        "summary": summary,
        "draftId": common["draft_id"],
        "mode": common["mode"],
        "type": common["type"],
        "language": common["language"],
        "recipientCategory": category,
        "chosenOption": chosen["index"],
        "chosenVariationId": chosen.get("variationId"),
        "chosenVariationLabel": chosen.get("variationLabel") or "",
        "snapshotPath": snapshot_path,
        "changelogPath": CHANGELOG_REL,
        "choicesPath": None,
        "editsPath": None,
        "finalsPath": FINALS_REL,
        "avoidedPhrasesAdded": [],
        "weights": {
            "updated": False,
            "minShare": 0.1,
            "changes": [],
            "categoryPreference": None,
        },
        "edit": None,
        "final": {
            "finalId": final_id,
            "indexId": index_id,
            "privatePath": private_rel,
            "feedbackPath": FINALS_REL,
            "approvedDraftsPath": APPROVED_REL,
            "indexPath": INDEX_REL,
            "promoted": promoted,
            "source": APPROVED_DRAFT_SOURCE,
            "subject": redacted_subject,
            "body": redacted_body,
            "greeting": greeting,
            "signoff": signoff,
            "capFraction": APPROVED_DRAFT_CAP,
        },
    }
    return {"status": "ok", "result": result}


# ---------------------------------------------------------------------------
# CLI
# ---------------------------------------------------------------------------


def parse_args(argv: list[str] | None) -> dict[str, Any]:
    args = list(sys.argv[1:] if argv is None else argv)
    options: dict[str, Any] = {
        "workspace": None,
        "action": None,
        "input_file": None,
        "now": None,
    }
    index = 0
    while index < len(args):
        token = args[index]
        if token in ("--workspace", "--action", "--input-file", "--input", "--now") and index + 1 < len(args):
            key = token[2:].replace("-", "_")
            if key == "input":
                key = "input_file"
            options[key] = args[index + 1]
            index += 2
            continue
        matched = False
        for flag in ("--workspace=", "--action=", "--input-file=", "--input=", "--now="):
            if token.startswith(flag):
                key = flag[2:-1].replace("-", "_")
                if key == "input":
                    key = "input_file"
                options[key] = token.split("=", 1)[1]
                index += 1
                matched = True
                break
        if matched:
            continue
        raise ValueError("unknown argument")
    if not options["workspace"]:
        raise ValueError("workspace required")
    if options["input_file"] is None:
        raise ValueError("input file required")
    if options["action"] not in ("pick", "edit", "final"):
        raise ValueError("unknown action")
    if not options["now"]:
        options["now"] = _now_iso()
    return options


def main(argv: list[str] | None) -> int:
    options = parse_args(argv)
    workspace = Path(str(options["workspace"]))
    action = str(options["action"])
    now = str(options["now"])
    try:
        payload = json.loads(
            Path(str(options["input_file"])).read_text(encoding="utf-8-sig")
        )
    except (OSError, ValueError):
        result = _error("invalid_payload")
    else:
        if not workspace.is_dir():
            result = _error("workspace_missing")
        elif not isinstance(payload, dict):
            result = _error("invalid_payload")
        else:
            try:
                if action == "pick":
                    result = run_pick(workspace, payload, now=now)
                elif action == "edit":
                    result = run_edit(workspace, payload, now=now)
                else:
                    result = run_final(workspace, payload, now=now)
            except ValueError:
                result = _error("invalid_payload")
            except OSError:
                result = _error("write_failed")
    safe_print(json.dumps(result, ensure_ascii=False, sort_keys=True))
    return 0 if result.get("status") == "ok" else 1


if __name__ == "__main__":
    raise SystemExit(run_safely(main))
