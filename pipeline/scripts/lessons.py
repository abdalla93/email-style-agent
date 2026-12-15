"""Stage 8 Lessons derivation + confirmation (ticket 20).

Derives Lessons from redacted Edit pairs (Draft and Reply) into
``profile/lessons.md``:

- A lasting rule is generalized ONLY when (a) the user explicitly says
  always/never/from now on, or (b) the same pattern appears 2+ times.
- Otherwise the edit is logged only; a clear first-time pattern creates a
  pending confirmation question ("Should I remember this as a general
  preference?") that the user can accept (rule) or decline (log only).
- Newer rules win over conflicting older ones; the conflict and supersession are
  noted in ``profile/CHANGELOG.md``.
- Every state change snapshots ``profile/`` to ``profile/history/<timestamp>/``
  BEFORE changing anything and appends one line to ``profile/CHANGELOG.md``.
- Log-only edits/declines never alter ``profile/lessons.md``.

Usage:
    python scripts/lessons.py --workspace <dir> --action confirm \
        --input-file <json> [--now ISO]
    python scripts/lessons.py --workspace <dir> --action show
"""

from __future__ import annotations

import json
import re
import sys
from datetime import datetime, timezone
from pathlib import Path
from typing import Any

SCRIPTS_DIR = Path(__file__).resolve().parent
if str(SCRIPTS_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPTS_DIR))

from safe_print import run_safely, safe_print  # noqa: E402
import hybrid_common  # noqa: E402

LESSONS_REL = "profile/lessons.md"
STATE_REL = "profile/lessons_state.json"
CHANGELOG_REL = "profile/CHANGELOG.md"
QUESTION_TEXT = "Should I remember this as a general preference?"
MAX_RULE_CHARS = 240
MAX_LOG_ENTRIES = 500

_EXPLICIT_RE = re.compile(
    r"\b(?:always|never|from\s+now\s+on)\b|"
    r"دائما|دائمًا|دائمًا|دائماً|أبدا|أبدًا|أبداً|"
    r"من\s+الآن\s+(?:فصاعدا|فصاعدًا|وصاعدا|وصاعدًا)|"
    r"من\s+الآن",
    re.IGNORECASE,
)
_NEVER_MIND_RE = re.compile(r"\bnever\s+mind\b", re.IGNORECASE)
_SENTENCE_SPLIT_RE = re.compile(r"(?<=[.!?؟])\s+|\n+")
_WHITESPACE_RE = re.compile(r"\s+")
_NORMALIZE_STRIP_RE = re.compile(r"[^\w\u0600-\u06ff]+", re.UNICODE)


def _error(code: str, **extra: Any) -> dict[str, Any]:
    return {"status": "error", "code": code, **extra}


def _text(value: Any) -> str:
    return value.strip() if isinstance(value, str) else ""


def _clean_text(value: Any, limit: int = MAX_RULE_CHARS) -> str:
    text = _WHITESPACE_RE.sub(" ", str(value or "")).strip()
    text = text.strip(" \t\r\n")
    if len(text) > limit:
        text = text[: limit - 1].rstrip() + "…"
    return text


def _norm(value: Any) -> str:
    text = hybrid_common.normalize_arabic_search(str(value or ""))
    text = _NORMALIZE_STRIP_RE.sub(" ", text)
    return " ".join(text.split()).strip()


def _compact_timestamp(now: str) -> str:
    value = "".join(ch for ch in now if ch.isalnum())
    return value or "lesson"


def _empty_state() -> dict[str, Any]:
    return {
        "schema": 1,
        "updatedAt": "",
        "rules": [],
        "pending": [],
        "patterns": {},
        "log": [],
        "resolvedQuestions": [],
    }


def _load_state(workspace: Path) -> dict[str, Any]:
    path = workspace / STATE_REL
    if not path.is_file():
        return _empty_state()
    try:
        raw = json.loads(path.read_text(encoding="utf-8-sig"))
    except (OSError, ValueError):
        raise ValueError("state_invalid") from None
    if not isinstance(raw, dict):
        raise ValueError("state_invalid")
    state = _empty_state()
    state["updatedAt"] = str(raw.get("updatedAt") or "")
    for key in ("rules", "pending", "log", "resolvedQuestions"):
        value = raw.get(key)
        if isinstance(value, list):
            state[key] = [item for item in value if isinstance(item, dict)]
    patterns = raw.get("patterns")
    if isinstance(patterns, dict):
        state["patterns"] = {
            str(key): value for key, value in patterns.items() if isinstance(value, dict)
        }
    return state


def _write_state(workspace: Path, state: dict[str, Any]) -> None:
    path = workspace / STATE_REL
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(
        json.dumps(state, ensure_ascii=False, indent=2, sort_keys=True) + "\n",
        encoding="utf-8",
        newline="\n",
    )


def _manual_lessons_lines(workspace: Path) -> list[str]:
    path = workspace / LESSONS_REL
    if not path.is_file():
        return []
    try:
        text = path.read_text(encoding="utf-8")
    except OSError:
        return []
    lines: list[str] = []
    for line in text.splitlines():
        stripped = line.strip()
        if not stripped:
            continue
        if stripped.startswith("# Lessons"):
            continue
        if stripped.startswith("- [lesson_"):
            continue
        if stripped in (
            "_No lasting rules yet. Logged-only edits and pending questions live in profile/lessons_state.json._",
        ):
            continue
        lines.append(stripped)
    return lines


def _write_lessons_md(workspace: Path, state: dict[str, Any]) -> None:
    manual = _manual_lessons_lines(workspace)
    active = [rule for rule in state.get("rules") or [] if rule.get("active")]
    lines: list[str] = ["# Lessons", ""]
    if manual:
        lines.extend(manual)
        lines.append("")
    if active:
        for rule in active:
            provenance = rule.get("provenance") if isinstance(rule.get("provenance"), dict) else {}
            bits = [
                f"source: {provenance.get('source', 'edit')} `{provenance.get('editId', '')}` ({provenance.get('mode', 'draft')})",
                f"kind: {rule.get('kind', '')}",
                f"language: {rule.get('lang', '')}",
                f"reason: {provenance.get('reason', '')}",
                f"occurrences: {provenance.get('occurrences', 1)}",
                f"updated: {rule.get('updatedAt', '')}",
            ]
            if rule.get("supersedes"):
                bits.append("supersedes: " + ", ".join(str(item) for item in rule["supersedes"]))
            lines.append(f"- [{rule.get('id', '')}] {rule.get('text', '')} — " + " · ".join(bits))
    else:
        lines.append(
            "_No lasting rules yet. Logged-only edits and pending questions live in profile/lessons_state.json._"
        )
    lines.append("")
    path = workspace / LESSONS_REL
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text("\n".join(lines), encoding="utf-8", newline="\n")


def _append_changelog(workspace: Path, now: str, message: str) -> None:
    import learning as learning_lib

    learning_lib._append_changelog(workspace, now, message)  # noqa: SLF001


def _unique_id(existing: set[str], prefix: str, now: str) -> str:
    base = f"{prefix}_{_compact_timestamp(now)}"
    candidate = base
    suffix = 1
    while candidate in existing:
        candidate = f"{base}_{suffix}"
        suffix += 1
    existing.add(candidate)
    return candidate


def _all_ids(state: dict[str, Any]) -> set[str]:
    ids: set[str] = set()
    for collection in ("rules", "pending", "resolvedQuestions"):
        for item in state.get(collection) or []:
            if isinstance(item, dict) and item.get("id"):
                ids.add(str(item["id"]))
    return ids


# ---------------------------------------------------------------------------
# Candidate extraction
# ---------------------------------------------------------------------------


def detect_explicit_marker(raw_critique: Any) -> str | None:
    """Return the explicit marker family found in a critique, if any.

    Only the marker family (always/never/from_now_on) is returned; raw text is
    never persisted or printed by callers.
    """
    critique = _clean_text(raw_critique, 4000)
    if not critique:
        return None
    cleaned = _NEVER_MIND_RE.sub(" ", critique)
    if re.search(
        r"from\s+now\s+on|من\s+الآن\s+(?:فصاعدا|فصاعدًا|وصاعدا|وصاعدًا)|من\s+الآن",
        cleaned,
        re.IGNORECASE,
    ):
        return "from_now_on"
    if re.search(r"\bnever\b|أبدا|أبدًا|أبداً", cleaned, re.IGNORECASE):
        return "never"
    if re.search(r"\balways\b|دائما|دائمًا|دائمًا|دائماً", cleaned, re.IGNORECASE):
        return "always"
    return None


def _explicit_marker(critique: str, marker_kind: str | None = None) -> bool:
    if marker_kind:
        return True
    if not critique:
        return False
    cleaned = _NEVER_MIND_RE.sub(" ", critique)
    return bool(_EXPLICIT_RE.search(cleaned))


def _sentence_with_marker(critique: str) -> str:
    for part in _SENTENCE_SPLIT_RE.split(critique):
        candidate = _clean_text(part)
        if candidate and _EXPLICIT_RE.search(_NEVER_MIND_RE.sub(" ", candidate)):
            return candidate
    return _clean_text(critique)


def _explicit_subject(rule_text: str) -> str:
    text = rule_text
    text = re.sub(
        r"^\s*(?:please\s+)?(?:from\s+now\s+on[,;:]?\s*)?(?:always|never)\s+",
        "",
        text,
        flags=re.IGNORECASE,
    )
    text = re.sub(
        r"^\s*(?:من\s+الآن\s+(?:فصاعدا|فصاعدًا|وصاعدا|وصاعدًا)[,;:]?\s*)?(?:دائما|دائمًا|دائماً|أبدا|أبدًا|أبداً)\s*",
        "",
        text,
    )
    normalized = _norm(text)
    return normalized if normalized else _norm(rule_text)


def _canonical_explicit_text(text: str, marker_kind: str | None) -> str:
    """Restore a redacted leading marker placeholder to a readable marker."""
    if not text:
        return text
    if _EXPLICIT_RE.search(_NEVER_MIND_RE.sub(" ", text)):
        return text
    marker_word = {
        "always": "Always",
        "never": "Never",
        "from_now_on": "From now on",
    }.get(str(marker_kind or ""), "Always")
    match = re.match(r"^\s*(?:<[^>]+>|\[[^\]]+\])\s*", text)
    if match:
        rest = text[match.end():]
        separator = ", " if marker_word == "From now on" else " "
        return _clean_text(f"{marker_word}{separator}{rest}", 600)
    if marker_word == "From now on":
        return _clean_text(f"From now on, {text}", 600)
    return _clean_text(f"{marker_word} {text}", 600)


def extract_candidate(
    *,
    critique: str,
    diff: dict[str, Any],
    language: str,
    marker_kind: str | None = None,
) -> dict[str, Any] | None:
    language = language if language in ("en", "ar", "mixed") else "mixed"
    critique_text = _clean_text(critique, 600)
    if marker_kind is None:
        marker_kind = detect_explicit_marker(critique_text)
    explicit = _explicit_marker(critique_text, marker_kind)
    signoff_before = _clean_text(diff.get("signoffBefore"), 80)
    signoff_after = _clean_text(diff.get("signoffAfter"), 80)
    greeting_before = _clean_text(diff.get("greetingBefore"), 80)
    greeting_after = _clean_text(diff.get("greetingAfter"), 80)
    signoff_changed = bool(diff.get("signoffChanged")) and bool(
        signoff_before or signoff_after
    )
    greeting_changed = bool(diff.get("greetingChanged")) and bool(
        greeting_before or greeting_after
    )
    if explicit:
        rule_text = _sentence_with_marker(critique_text)
        rule_text = _canonical_explicit_text(rule_text, marker_kind)
        if not rule_text:
            return None
        if signoff_changed:
            kind = "signoff"
            topic_key = f"signoff:{language}"
        elif greeting_changed:
            kind = "greeting"
            topic_key = f"greeting:{language}"
        else:
            kind = "explicit"
            subject = _explicit_subject(rule_text)
            topic_key = f"explicit:{language}:{subject}"
        return {
            "kind": kind,
            "lang": language,
            "topicKey": topic_key,
            "proposedRule": rule_text,
            "explicit": True,
            "patternKey": f"explicit|{language}|{topic_key}|{_norm(rule_text)}",
            "explicitMarker": True,
            "explicitKind": marker_kind,
        }
    if signoff_changed:
        before = signoff_before or "(none)"
        after = signoff_after or "(none)"
        proposed = f'Use sign-off "{after}" instead of "{before}"'
        return {
            "kind": "signoff",
            "lang": language,
            "topicKey": f"signoff:{language}",
            "proposedRule": proposed,
            "explicit": False,
            "patternKey": f"signoff|{language}|{_norm(signoff_after)}|{_norm(signoff_before)}",
            "explicitMarker": False,
        }
    if greeting_changed:
        before = greeting_before or "(none)"
        after = greeting_after or "(none)"
        proposed = f'Use greeting "{after}" instead of "{before}"'
        return {
            "kind": "greeting",
            "lang": language,
            "topicKey": f"greeting:{language}",
            "proposedRule": proposed,
            "explicit": False,
            "patternKey": f"greeting|{language}|{_norm(greeting_after)}|{_norm(greeting_before)}",
            "explicitMarker": False,
        }
    removed_raw = diff.get("removedPhrases") if isinstance(diff.get("removedPhrases"), list) else []
    added_raw = diff.get("addedPhrases") if isinstance(diff.get("addedPhrases"), list) else []
    removed = next(
        (_clean_text(item, 160) for item in removed_raw if _clean_text(item, 160)), ""
    )
    added = next((_clean_text(item, 160) for item in added_raw if _clean_text(item, 160)), "")
    if removed or added:
        if removed and added:
            kind = "phrase_replace"
            topic_key = f"phrase:{language}:{_norm(removed)}"
            proposed = f'Replace "{removed}" with "{added}"'
            pattern_key = f"phrase_replace|{language}|{_norm(removed)}|{_norm(added)}"
        elif removed:
            kind = "phrase_avoid"
            topic_key = f"phrase:{language}:{_norm(removed)}"
            proposed = f'Avoid "{removed}"'
            pattern_key = f"phrase_avoid|{language}|{_norm(removed)}"
        else:
            kind = "phrase_prefer"
            topic_key = f"phrase:{language}:{_norm(added)}"
            proposed = f'Prefer "{added}"'
            pattern_key = f"phrase_prefer|{language}|{_norm(added)}"
        return {
            "kind": kind,
            "lang": language,
            "topicKey": topic_key,
            "proposedRule": _clean_text(proposed),
            "explicit": False,
            "patternKey": pattern_key,
            "explicitMarker": False,
        }
    return None


# ---------------------------------------------------------------------------
# Rule creation / conflicts
# ---------------------------------------------------------------------------


def _add_rule(
    workspace: Path,
    state: dict[str, Any],
    *,
    pattern: dict[str, Any],
    reason: str,
    edit_id: str,
    mode: str,
    now: str,
    occurrences: int,
    edit_ids: list[str],
    first_seen: str,
    last_seen: str,
    explicit_marker: bool,
) -> tuple[dict[str, Any], list[dict[str, Any]], list[str]]:
    """Create an active rule, supersede conflicting older rules, write docs."""
    ids = _all_ids(state)
    rule_id = _unique_id(ids, "lesson", now)
    rules = state.setdefault("rules", [])
    conflicts: list[dict[str, Any]] = []
    topic_key = str(pattern.get("topicKey") or "")
    lang = str(pattern.get("lang") or "")
    pattern_key = str(pattern.get("patternKey") or pattern.get("key") or "")
    for existing in rules:
        if not isinstance(existing, dict) or not existing.get("active"):
            continue
        if str(existing.get("topicKey") or "") != topic_key:
            continue
        if str(existing.get("lang") or "") != lang and existing.get("lang") not in ("", "any"):
            continue
        if str(existing.get("patternKey") or "") == pattern_key:
            # Same pattern already active is handled by caller; avoid duplicate.
            continue
        existing["active"] = False
        existing["supersededBy"] = rule_id
        existing["supersededAt"] = now
        conflicts.append(
            {"id": str(existing.get("id") or ""), "text": str(existing.get("text") or "")}
        )
    conflict_ids = [item["id"] for item in conflicts]
    provenance = {
        "source": "edit",
        "editId": edit_id,
        "mode": mode or "draft",
        "reason": reason,
        "occurrences": max(1, int(occurrences)),
        "firstSeenAt": first_seen or now,
        "lastSeenAt": last_seen or now,
        "explicitMarker": bool(explicit_marker),
        "editIds": edit_ids[-10:],
    }
    rule = {
        "id": rule_id,
        "text": str(pattern.get("proposedRule") or ""),
        "kind": str(pattern.get("kind") or "explicit"),
        "lang": lang,
        "topicKey": topic_key,
        "patternKey": pattern_key,
        "active": True,
        "createdAt": now,
        "updatedAt": now,
        "provenance": provenance,
        "supersedes": conflict_ids,
        "supersededBy": None,
        "supersededAt": None,
    }
    rules.append(rule)
    patterns = state.setdefault("patterns", {})
    if pattern_key and isinstance(patterns.get(pattern_key), dict):
        patterns[pattern_key]["status"] = "rule"
        patterns[pattern_key]["ruleId"] = rule_id
        patterns[pattern_key]["updatedAt"] = now
    # Resolve any open pending question for the same pattern.
    remaining_pending: list[dict[str, Any]] = []
    for question in state.get("pending") or []:
        if isinstance(question, dict) and str(question.get("patternKey") or "") == pattern_key:
            resolved = dict(question)
            resolved["status"] = "generalized_by_rule"
            resolved["resolvedAt"] = now
            resolved["ruleId"] = rule_id
            state.setdefault("resolvedQuestions", []).append(resolved)
        else:
            remaining_pending.append(question)
    state["pending"] = remaining_pending
    conflict_messages: list[str] = []
    for old in conflicts:
        conflict_messages.append(
            f'Lesson conflict: "{old["text"]}" superseded by "{rule["text"]}" (newer rule wins).'
        )
    return rule, conflicts, conflict_messages


def _update_existing_rule(
    state: dict[str, Any],
    *,
    rule: dict[str, Any],
    occurrences: int,
    edit_id: str,
    now: str,
) -> dict[str, Any]:
    provenance = rule.get("provenance")
    if not isinstance(provenance, dict):
        provenance = {}
        rule["provenance"] = provenance
    provenance["occurrences"] = max(int(provenance.get("occurrences") or 1), int(occurrences))
    provenance["lastSeenAt"] = now
    edit_ids = provenance.get("editIds")
    if not isinstance(edit_ids, list):
        edit_ids = []
    if edit_id and edit_id not in edit_ids:
        edit_ids.append(edit_id)
    provenance["editIds"] = edit_ids[-10:]
    rule["updatedAt"] = now
    state["updatedAt"] = now
    return rule


def _find_active_rule(state: dict[str, Any], pattern_key: str) -> dict[str, Any] | None:
    for rule in state.get("rules") or []:
        if (
            isinstance(rule, dict)
            and rule.get("active")
            and str(rule.get("patternKey") or "") == pattern_key
        ):
            return rule
    return None


def _append_log(state: dict[str, Any], entry: dict[str, Any]) -> None:
    log = state.setdefault("log", [])
    log.append(entry)
    if len(log) > MAX_LOG_ENTRIES:
        del log[: len(log) - MAX_LOG_ENTRIES]


def _rule_summary(rule: dict[str, Any], *, reason_label: str, conflicts: list[dict[str, Any]]) -> str:
    summary = f"Lesson added: {rule.get('text', '')} ({reason_label})."
    if conflicts:
        summary += f" Superseded {len(conflicts)} older conflicting rule(s); newer rule wins."
    return _clean_text(summary, 500)


# ---------------------------------------------------------------------------
# Edit hook
# ---------------------------------------------------------------------------


def derive_from_edit(
    workspace: Path,
    context: dict[str, Any],
    *,
    now: str,
) -> dict[str, Any]:
    edit_id = _text(context.get("editId"))
    mode = _text(context.get("mode")) or "draft"
    language = _text(context.get("language")) or "en"
    critique = _text(context.get("critique"))
    diff = context.get("diff") if isinstance(context.get("diff"), dict) else {}
    snapshot_path = _text(context.get("snapshotPath"))
    try:
        state = _load_state(workspace)
    except ValueError:
        return {
            "action": "lesson",
            "outcome": "logged_only",
            "summary": "Lesson not recorded: profile/lessons_state.json could not be read.",
            "rule": None,
            "pendingQuestion": None,
            "conflict": None,
            "loggedOnly": True,
            "snapshotPath": snapshot_path,
            "logPath": STATE_REL,
            "lessonsPath": LESSONS_REL,
            "stateError": True,
        }
    state["updatedAt"] = now
    marker_kind = _text(context.get("explicitMarkerKind")) or None
    candidate = extract_candidate(
        critique=critique,
        diff=diff,
        language=language,
        marker_kind=marker_kind,
    )
    if candidate is None:
        summary = "Lesson logged only: no general pattern extracted from this edit."
        _append_log(
            state,
            {
                "at": now,
                "editId": edit_id,
                "mode": mode,
                "outcome": "logged_only",
                "reason": "no_pattern",
                "summary": summary,
            },
        )
        _write_state(workspace, state)
        _append_changelog(workspace, now, summary)
        return {
            "action": "lesson",
            "outcome": "logged_only",
            "summary": summary,
            "rule": None,
            "pendingQuestion": None,
            "conflict": None,
            "loggedOnly": True,
            "snapshotPath": snapshot_path,
            "logPath": STATE_REL,
            "lessonsPath": LESSONS_REL,
        }

    pattern_key = str(candidate["patternKey"])
    patterns = state.setdefault("patterns", {})
    pattern = patterns.get(pattern_key)
    if not isinstance(pattern, dict):
        pattern = {
            "key": pattern_key,
            "patternKey": pattern_key,
            "kind": candidate["kind"],
            "lang": candidate["lang"],
            "topicKey": candidate["topicKey"],
            "proposedRule": candidate["proposedRule"],
            "occurrences": 0,
            "editIds": [],
            "firstSeenAt": now,
            "lastSeenAt": now,
            "status": "logged",
        }
    pattern["occurrences"] = int(pattern.get("occurrences") or 0) + 1
    pattern["patternKey"] = pattern_key
    pattern["lastSeenAt"] = now
    pattern["proposedRule"] = candidate["proposedRule"]
    edit_ids = pattern.get("editIds")
    if not isinstance(edit_ids, list):
        edit_ids = []
    if edit_id and edit_id not in edit_ids:
        edit_ids.append(edit_id)
    pattern["editIds"] = edit_ids[-20:]
    patterns[pattern_key] = pattern
    occurrences = int(pattern["occurrences"])

    existing_rule = _find_active_rule(state, pattern_key)
    if existing_rule is not None:
        _update_existing_rule(
            state, rule=existing_rule, occurrences=occurrences, edit_id=edit_id, now=now
        )
        summary = _clean_text(
            f"Lesson already active: {existing_rule.get('text', '')} ({occurrences} occurrence(s)).",
            500,
        )
        _append_log(
            state,
            {
                "at": now,
                "editId": edit_id,
                "mode": mode,
                "outcome": "rule_unchanged",
                "patternKey": pattern_key,
                "proposedRule": candidate["proposedRule"],
                "ruleId": existing_rule.get("id"),
                "summary": summary,
            },
        )
        _write_state(workspace, state)
        _append_changelog(workspace, now, f"Lesson: {summary}")
        return {
            "action": "lesson",
            "outcome": "rule_unchanged",
            "summary": summary,
            "rule": existing_rule,
            "pendingQuestion": None,
            "conflict": None,
            "loggedOnly": False,
            "snapshotPath": snapshot_path,
            "logPath": STATE_REL,
            "lessonsPath": LESSONS_REL,
        }

    generalize = bool(candidate.get("explicit")) or occurrences >= 2
    if generalize:
        reason = (
            "explicit_always_never_from_now_on"
            if candidate.get("explicit")
            else "repeated_pattern"
        )
        reason_label = (
            "explicit always/never/from now on"
            if candidate.get("explicit")
            else f"same pattern {occurrences} times"
        )
        rule, conflicts, conflict_messages = _add_rule(
            workspace,
            state,
            pattern=pattern,
            reason=reason,
            edit_id=edit_id,
            mode=mode,
            now=now,
            occurrences=occurrences,
            edit_ids=list(pattern.get("editIds") or []),
            first_seen=str(pattern.get("firstSeenAt") or now),
            last_seen=str(pattern.get("lastSeenAt") or now),
            explicit_marker=bool(candidate.get("explicit")),
        )
        summary = _rule_summary(rule, reason_label=reason_label, conflicts=conflicts)
        _append_log(
            state,
            {
                "at": now,
                "editId": edit_id,
                "mode": mode,
                "outcome": "rule_added",
                "patternKey": pattern_key,
                "proposedRule": candidate["proposedRule"],
                "ruleId": rule.get("id"),
                "conflicts": conflict_messages,
                "summary": summary,
            },
        )
        _write_state(workspace, state)
        _write_lessons_md(workspace, state)
        _append_changelog(workspace, now, f"Lesson: {summary}")
        for message in conflict_messages:
            _append_changelog(workspace, now, message)
        return {
            "action": "lesson",
            "outcome": "rule_added",
            "summary": summary,
            "rule": rule,
            "pendingQuestion": None,
            "conflict": (
                {"superseded": conflicts, "newerWins": True} if conflicts else None
            ),
            "loggedOnly": False,
            "snapshotPath": snapshot_path,
            "logPath": STATE_REL,
            "lessonsPath": LESSONS_REL,
        }

    # First occurrence without an explicit marker: log only + ask the user.
    pending_list = state.setdefault("pending", [])
    existing_pending = next(
        (
            item
            for item in pending_list
            if isinstance(item, dict)
            and str(item.get("patternKey") or "") == pattern_key
        ),
        None,
    )
    if existing_pending is not None:
        question = existing_pending
        question["occurrences"] = occurrences
        question["proposedRule"] = candidate["proposedRule"]
    else:
        ids = _all_ids(state)
        question_id = _unique_id(ids, "lesson_q", now)
        question = {
            "id": question_id,
            "question": QUESTION_TEXT,
            "proposedRule": candidate["proposedRule"],
            "kind": candidate["kind"],
            "lang": candidate["lang"],
            "topicKey": candidate["topicKey"],
            "patternKey": pattern_key,
            "editId": edit_id,
            "mode": mode,
            "createdAt": now,
            "occurrences": occurrences,
            "status": "pending",
        }
        pending_list.append(question)
    pattern["status"] = "pending"
    pattern["questionId"] = question.get("id")
    summary = _clean_text(
        f'Lesson pending confirmation: "{QUESTION_TEXT}" (proposed: {candidate["proposedRule"]}).',
        500,
    )
    _append_log(
        state,
        {
            "at": now,
            "editId": edit_id,
            "mode": mode,
            "outcome": "pending_confirmation",
            "patternKey": pattern_key,
            "proposedRule": candidate["proposedRule"],
            "questionId": question.get("id"),
            "summary": summary,
        },
    )
    _write_state(workspace, state)
    # Log-only pending edits do NOT alter profile/lessons.md.
    _append_changelog(workspace, now, f"Lesson: {summary}")
    return {
        "action": "lesson",
        "outcome": "pending_confirmation",
        "summary": summary,
        "rule": None,
        "pendingQuestion": question,
        "conflict": None,
        "loggedOnly": True,
        "snapshotPath": snapshot_path,
        "logPath": STATE_REL,
        "lessonsPath": LESSONS_REL,
    }


# ---------------------------------------------------------------------------
# Confirmation
# ---------------------------------------------------------------------------


def confirm_decision(
    workspace: Path, payload: Any, *, now: str
) -> dict[str, Any]:
    if not workspace.is_dir():
        return _error("workspace_missing")
    if not isinstance(payload, dict):
        return _error("invalid_payload")
    question_id = _text(payload.get("questionId") or payload.get("question_id"))
    decision = _text(payload.get("decision")).lower()
    if not question_id:
        return _error("invalid_payload")
    if decision not in ("accept", "decline"):
        return _error("invalid_decision")
    try:
        state = _load_state(workspace)
    except ValueError:
        return _error("state_invalid")
    pending_list = state.get("pending") or []
    pending_index = next(
        (
            index
            for index, item in enumerate(pending_list)
            if isinstance(item, dict) and str(item.get("id") or "") == question_id
        ),
        None,
    )
    if pending_index is None:
        return _error("unknown_question")
    question = pending_list[pending_index]
    import learning as learning_lib

    snapshot_path = learning_lib._snapshot_profile(workspace, now)  # noqa: SLF001
    state["updatedAt"] = now
    patterns = state.setdefault("patterns", {})
    pattern_key = str(question.get("patternKey") or "")
    pattern = patterns.get(pattern_key)
    if not isinstance(pattern, dict):
        pattern = {
            "key": pattern_key,
            "kind": question.get("kind"),
            "lang": question.get("lang"),
            "topicKey": question.get("topicKey"),
            "proposedRule": question.get("proposedRule"),
            "occurrences": int(question.get("occurrences") or 1),
            "editIds": [str(question.get("editId") or "")],
            "firstSeenAt": question.get("createdAt") or now,
            "lastSeenAt": now,
            "status": "pending",
        }
    patterns[pattern_key] = pattern
    pending_list.pop(pending_index)
    state["pending"] = pending_list

    if decision == "accept":
        rule, conflicts, conflict_messages = _add_rule(
            workspace,
            state,
            pattern={
                "kind": question.get("kind"),
                "lang": question.get("lang"),
                "topicKey": question.get("topicKey"),
                "proposedRule": question.get("proposedRule"),
                "patternKey": pattern_key,
            },
            reason="user_confirmed",
            edit_id=str(question.get("editId") or ""),
            mode=str(question.get("mode") or "draft"),
            now=now,
            occurrences=int(question.get("occurrences") or 1),
            edit_ids=list(pattern.get("editIds") or []),
            first_seen=str(pattern.get("firstSeenAt") or now),
            last_seen=str(pattern.get("lastSeenAt") or now),
            explicit_marker=False,
        )
        resolved = dict(question)
        resolved["status"] = "confirmed"
        resolved["resolvedAt"] = now
        resolved["ruleId"] = rule.get("id")
        state.setdefault("resolvedQuestions", []).append(resolved)
        summary = _clean_text(
            f"Lesson remembered as a general preference: {rule.get('text', '')} "
            f"(confirmed by you; {int(question.get('occurrences') or 1)} occurrence(s))."
            + (
                f" Superseded {len(conflicts)} older conflicting rule(s); newer rule wins."
                if conflicts
                else ""
            ),
            500,
        )
        _append_log(
            state,
            {
                "at": now,
                "editId": question.get("editId"),
                "mode": question.get("mode"),
                "outcome": "rule_added",
                "patternKey": pattern_key,
                "proposedRule": question.get("proposedRule"),
                "ruleId": rule.get("id"),
                "questionId": question_id,
                "reason": "user_confirmed",
                "conflicts": conflict_messages,
                "summary": summary,
            },
        )
        _write_state(workspace, state)
        _write_lessons_md(workspace, state)
        _append_changelog(workspace, now, f"Lesson: {summary}")
        for message in conflict_messages:
            _append_changelog(workspace, now, message)
        return {
            "status": "ok",
            "result": {
                "action": "lesson_confirm",
                "decision": "accept",
                "outcome": "rule_added",
                "summary": summary,
                "rule": rule,
                "pendingQuestion": None,
                "conflict": (
                    {"superseded": conflicts, "newerWins": True} if conflicts else None
                ),
                "snapshotPath": snapshot_path,
                "changelogPath": CHANGELOG_REL,
                "lessonsPath": LESSONS_REL,
                "logPath": STATE_REL,
            },
        }

    # Decline -> log only, never alter lessons.md.
    resolved = dict(question)
    resolved["status"] = "declined"
    resolved["resolvedAt"] = now
    state.setdefault("resolvedQuestions", []).append(resolved)
    pattern["status"] = "declined"
    pattern["updatedAt"] = now
    summary = "Lesson logged only: kept out of profile/lessons.md (you declined the general preference prompt)."
    _append_log(
        state,
        {
            "at": now,
            "editId": question.get("editId"),
            "mode": question.get("mode"),
            "outcome": "logged_only",
            "reason": "declined",
            "patternKey": pattern_key,
            "proposedRule": question.get("proposedRule"),
            "questionId": question_id,
            "summary": summary,
        },
    )
    _write_state(workspace, state)
    _append_changelog(workspace, now, f"Lesson: {summary}")
    return {
        "status": "ok",
        "result": {
            "action": "lesson_confirm",
            "decision": "decline",
            "outcome": "logged_only",
            "summary": summary,
            "rule": None,
            "pendingQuestion": None,
            "conflict": None,
            "snapshotPath": snapshot_path,
            "changelogPath": CHANGELOG_REL,
            "lessonsPath": LESSONS_REL,
            "logPath": STATE_REL,
        },
    }


# ---------------------------------------------------------------------------
# View
# ---------------------------------------------------------------------------


def show_view(workspace: Path) -> dict[str, Any]:
    if not workspace.is_dir():
        return _error("workspace_missing")
    state_path = workspace / STATE_REL
    has_state = state_path.is_file()
    try:
        state = _load_state(workspace)
    except ValueError:
        return _error("state_invalid")
    markdown = ""
    lessons_path = workspace / LESSONS_REL
    if lessons_path.is_file():
        try:
            markdown = lessons_path.read_text(encoding="utf-8")
        except OSError:
            markdown = ""
    rules = [rule for rule in state.get("rules") or [] if rule.get("active")]
    inactive = [rule for rule in state.get("rules") or [] if not rule.get("active")]
    pending = [
        item for item in state.get("pending") or [] if item.get("status", "pending") == "pending"
    ]
    return {
        "status": "ok",
        "action": "show",
        "view": {
            "hasState": has_state,
            "updatedAt": str(state.get("updatedAt") or ""),
            "rules": rules,
            "inactiveRules": inactive,
            "pending": pending,
            "log": (state.get("log") or [])[-50:],
            "resolvedQuestions": state.get("resolvedQuestions") or [],
            "markdown": markdown,
            "questionText": QUESTION_TEXT,
            "counts": {
                "activeRules": len(rules),
                "pending": len(pending),
                "logged": len(state.get("log") or []),
            },
            "paths": {
                "lessons": LESSONS_REL,
                "state": STATE_REL,
                "changelog": CHANGELOG_REL,
            },
        },
    }


# ---------------------------------------------------------------------------
# CLI
# ---------------------------------------------------------------------------


def parse_args(argv: list[str] | None) -> dict[str, Any]:
    args = list(sys.argv[1:] if argv is None else argv)
    options: dict[str, Any] = {
        "workspace": None,
        "action": "show",
        "input_file": None,
        "now": None,
    }
    value_flags = {
        "--workspace": "workspace",
        "--action": "action",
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
    if options["action"] not in ("show", "confirm"):
        raise ValueError("unknown action")
    if options["action"] == "confirm" and not options["input_file"]:
        raise ValueError("input file required")
    if not options["now"]:
        options["now"] = datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    return options


def main(argv: list[str] | None) -> int:
    options = parse_args(argv)
    workspace = Path(str(options["workspace"]))
    action = str(options["action"])
    if action == "show":
        result = show_view(workspace)
    else:
        try:
            payload = json.loads(
                Path(str(options["input_file"])).read_text(encoding="utf-8-sig")
            )
        except (OSError, ValueError):
            result = _error("invalid_payload")
        else:
            result = confirm_decision(workspace, payload, now=str(options["now"]))
    safe_print(json.dumps(result, ensure_ascii=False, sort_keys=True))
    return 0 if result.get("status") == "ok" else 1


if __name__ == "__main__":
    raise SystemExit(run_safely(main))
