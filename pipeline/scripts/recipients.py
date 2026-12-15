"""Stage 4 recipient category inference, confirm/rename state, and Markdown.

Ticket 11 (Stage 4.2). Infers Recipient Categories for each Recipient Alias
from email counts, tone/style aggregates, and a coarse domain TYPE (derived
locally from the Private Zone address map). Display names and local-part
semantics are never read for inference, and no output artifact contains names,
addresses, domains or raw email text — only aliases, categories, aggregate
evidence, and short generic labels.

Writes:
- ``profile/recipients_state.json``: canonical category map + per-alias state
  (generated timestamp, renames, confirmations, user assignments, evidence).
- ``profile/recipients.md``: how style shifts per category.
- updates ``recipient_category`` tags in an existing ``data/safe/index.sqlite``
  (and ``build_index.py`` re-applies the canonical map on rebuilds).

Actions:
    python scripts/recipients.py --workspace <dir> --action infer [--now ISO]
    python scripts/recipients.py --workspace <dir> --action confirm --category <label> [--now ISO]
    python scripts/recipients.py --workspace <dir> --action rename --from <old> --to <new> [--now ISO]
    python scripts/recipients.py --workspace <dir> --action assign --alias <alias> --category <label> [--now ISO]
"""

from __future__ import annotations

import email.utils
import json
import sqlite3
import sys
from datetime import datetime, timezone
from pathlib import Path
from typing import Any

SCRIPTS_DIR = Path(__file__).resolve().parent
if str(SCRIPTS_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPTS_DIR))

from safe_print import run_safely, safe_print  # noqa: E402
import recipient_common as common  # noqa: E402

REDACTED_REL = "data/safe/emails_redacted.jsonl"
STATE_REL = "profile/recipients_state.json"
MARKDOWN_REL = "profile/recipients.md"
INDEX_REL = "data/safe/index.sqlite"
PEOPLE_REL = "profile/people.json"
IDENTITY_REL = "data/private/maps/identity_sources.json"
SETUP_REL = "profile/setup_state.json"

SCHEMA_VERSION = 1


def _error(code: str) -> dict[str, Any]:
    return {"status": "error", "code": code}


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


def _load_redacted(workspace: Path) -> list[dict[str, Any]] | None:
    path = workspace / REDACTED_REL
    if not path.is_file():
        return None
    records: list[dict[str, Any]] = []
    try:
        text = path.read_text(encoding="utf-8")
    except OSError:
        return None
    for line in text.splitlines():
        if not line.strip():
            continue
        try:
            value = json.loads(line)
        except ValueError:
            continue
        if isinstance(value, dict):
            records.append(value)
    return records


def _normalize_address(raw: Any) -> str:
    if not isinstance(raw, str):
        return ""
    text = raw.strip()
    if not text:
        return ""
    _, parsed = email.utils.parseaddr(text)
    address = (parsed or text).strip().lower()
    if "@" not in address:
        return ""
    local, domain = address.rsplit("@", 1)
    if not local or not domain:
        return ""
    return address


def _domain_of(address: str) -> str:
    return address.rsplit("@", 1)[1].strip().lower().strip(".") if "@" in address else ""


def load_domain_metadata(workspace: Path) -> dict[str, str]:
    """Return alias -> domain TYPE, reading only allowed Private Zone fields.

    Only addresses/own addresses (identity_sources.json ``addresses`` /
    ``own_addresses`` and setup_state ``addresses``) are read. Display names,
    local parts, signatures, and my_names are deliberately never accessed, and
    the concrete domain is discarded after classification.
    """
    identity: dict[str, Any] = {}
    identity_path = workspace / IDENTITY_REL
    if identity_path.is_file():
        try:
            loaded = _read_json(identity_path)
            if isinstance(loaded, dict):
                identity = loaded
        except (OSError, ValueError):
            identity = {}
    setup: dict[str, Any] = {}
    setup_path = workspace / SETUP_REL
    if setup_path.is_file():
        try:
            loaded = _read_json(setup_path)
            if isinstance(loaded, dict):
                setup = loaded
        except (OSError, ValueError):
            setup = {}

    own_addresses: list[str] = []
    for raw in list(identity.get("own_addresses") or []) + list(setup.get("addresses") or []):
        address = _normalize_address(raw)
        if address and address not in own_addresses:
            own_addresses.append(address)
    own_set = set(own_addresses)
    own_domains = {_domain_of(address) for address in own_addresses if _domain_of(address)}

    alias_types: dict[str, str] = {}
    candidates: list[Any] = list(identity.get("addresses") or [])
    candidates.extend(own_addresses)
    for raw in candidates:
        address = _normalize_address(raw)
        if not address or address in own_set:
            continue
        alias = common.recipient_alias_for(address)
        if alias in alias_types:
            continue
        alias_types[alias] = common.classify_domain(_domain_of(address), own_domains)
    return alias_types


def group_records_by_alias(records: list[dict[str, Any]]) -> dict[str, list[dict[str, Any]]]:
    grouped: dict[str, list[dict[str, Any]]] = {}
    for record in records:
        alias = str(record.get("recipient_alias") or "").strip()
        if not alias:
            continue
        grouped.setdefault(alias, []).append(record)
    return {alias: grouped[alias] for alias in sorted(grouped)}


def category_sort_key(label: str) -> tuple[int, int, str]:
    if label in common.STANDARD_CATEGORIES:
        return (0, common.STANDARD_CATEGORIES.index(label), "")
    if label == common.UNKNOWN_CATEGORY:
        return (2, 0, "")
    return (1, 0, label.casefold())


def _confidence_rank(value: str) -> int:
    return {"high": 3, "medium": 2, "low": 1}.get(value, 0)


def _aggregate_style(entries: list[dict[str, Any]]) -> dict[str, Any]:
    total = sum(int(entry.get("emailCount") or 0) for entry in entries)
    if total <= 0:
        return {
            "meanWords": 0.0,
            "formalityScore": 0.5,
            "formalGreetingShare": 0.0,
            "casualGreetingShare": 0.0,
            "formalSignoffShare": 0.0,
            "casualSignoffShare": 0.0,
            "honorificEmailShare": 0.0,
            "questionRate": 0.0,
            "exclamationPerEmail": 0.0,
            "emojiPerEmail": 0.0,
            "vendorSignalShare": 0.0,
            "clientSignalShare": 0.0,
            "replyShare": 0.0,
            "ccShare": 0.0,
        }
    keys = (
        "meanWords",
        "formalityScore",
        "formalGreetingShare",
        "casualGreetingShare",
        "formalSignoffShare",
        "casualSignoffShare",
        "honorificEmailShare",
        "questionRate",
        "exclamationPerEmail",
        "emojiPerEmail",
        "vendorSignalShare",
        "clientSignalShare",
        "replyShare",
        "ccShare",
    )
    aggregate: dict[str, Any] = {}
    for key in keys:
        weighted = 0.0
        for entry in entries:
            style = entry.get("style") or {}
            count = int(entry.get("emailCount") or 0)
            weighted += float(style.get(key) or 0.0) * count
        aggregate[key] = round(weighted / total, 4)
    return aggregate


def _aggregate_languages(entries: list[dict[str, Any]]) -> dict[str, int]:
    totals: dict[str, int] = {}
    for entry in entries:
        languages = entry.get("languages") or {}
        if isinstance(languages, dict):
            for language, count in languages.items():
                try:
                    totals[str(language)] = totals.get(str(language), 0) + int(count)
                except (TypeError, ValueError):
                    continue
    return dict(sorted(totals.items()))


def build_categories(aliases: dict[str, dict[str, Any]]) -> list[dict[str, Any]]:
    grouped: dict[str, list[dict[str, Any]]] = {}
    for alias, entry in aliases.items():
        grouped.setdefault(str(entry.get("category") or common.UNKNOWN_CATEGORY), []).append(
            entry
        )
    categories: list[dict[str, Any]] = []
    for label in sorted(grouped, key=category_sort_key):
        entries = sorted(grouped[label], key=lambda item: str(item.get("alias") or ""))
        email_count = sum(int(entry.get("emailCount") or 0) for entry in entries)
        confidence = "low"
        for entry in entries:
            if _confidence_rank(str(entry.get("confidence") or "")) > _confidence_rank(
                confidence
            ):
                confidence = str(entry.get("confidence"))
        statuses = [str(entry.get("status") or "unknown") for entry in entries]
        if any(status == "ok" for status in statuses):
            status = "ok"
        elif any(status == "thin" for status in statuses):
            status = "thin"
        else:
            status = "unknown"
        confirmed = all(bool(entry.get("confirmed")) for entry in entries)
        style = _aggregate_style(entries)
        languages = _aggregate_languages(entries)
        domain_counts: dict[str, int] = {}
        for entry in entries:
            domain_type = str(entry.get("domainType") or "unknown")
            domain_counts[domain_type] = domain_counts.get(domain_type, 0) + 1
        domain_text = ", ".join(
            f"{name} ({count})"
            for name, count in sorted(domain_counts.items(), key=lambda item: (-item[1], item[0]))
        )
        language_text = ", ".join(
            f"{name} ({count})" for name, count in languages.items()
        ) or "unknown"
        weak_count = sum(
            1 for entry in entries if str(entry.get("status") or "") != "ok"
        )
        evidence = [
            f"{len(entries)} Recipient Alias(es) · {email_count} email(s).",
            f"Domain types: {domain_text}.",
            f"Languages: {language_text}.",
            f"Average formality: {style['formalityScore']:.2f} "
            f"({_tone_word(float(style['formalityScore']))}).",
        ]
        if weak_count:
            evidence.append(
                f"Thin/unknown history for {weak_count} alias(es) — marked unknown/thin rather than guessed."
            )
        categories.append(
            {
                "label": label,
                "aliases": [str(entry.get("alias") or "") for entry in entries],
                "aliasCount": len(entries),
                "emailCount": email_count,
                "confidence": confidence,
                "status": status,
                "confirmed": confirmed,
                "evidence": evidence,
                "languages": languages,
                "style": style,
            }
        )
    return categories


def _tone_word(score: float) -> str:
    if score >= 0.65:
        return "formal"
    if score <= 0.35:
        return "casual"
    return "mixed"


def _fmt_signed(value: float) -> str:
    if abs(value) < 0.05:
        return "0.0"
    return f"{value:+.1f}"


def render_markdown(state: dict[str, Any]) -> str:
    aliases = state.get("aliases") or {}
    categories = state.get("categories") or []
    all_entries = list(aliases.values())
    overall = _aggregate_style(all_entries)
    overall_languages = _aggregate_languages(all_entries)
    overall_words = float(overall.get("meanWords") or 0.0)
    overall_formality = common.formality_value(overall)
    total_emails = sum(int(entry.get("emailCount") or 0) for entry in all_entries)
    confirmed_categories = sum(1 for category in categories if category.get("confirmed"))
    weak_aliases = sum(
        1 for entry in all_entries if str(entry.get("status") or "") != "ok"
    )
    lines: list[str] = [
        "# Recipient Categories",
        "",
        "> Generated by Email Style Agent · Safe Zone only · aliases, categories, and aggregate",
        "> evidence only (no names, addresses, or raw email text).",
        f"> Generated: {state.get('generatedAt', '')} · Updated: {state.get('updatedAt', '')}",
        "",
        "## Overview",
        f"- Recipient Aliases: {len(all_entries)} · Emails: {total_emails}",
        f"- Categories: {len(categories)} · Confirmed: {confirmed_categories} of {len(categories)}",
        f"- Overall formality: {overall_formality:.2f} ({_tone_word(overall_formality)}) · "
        f"mean {overall_words:.1f} words",
        "- Overall languages: "
        + (", ".join(f"{name} ({count})" for name, count in overall_languages.items()) or "unknown"),
    ]
    if weak_aliases:
        lines.append(
            f"- Thin/unknown history: {weak_aliases} alias(es) marked unknown/thin because history is insufficient."
        )
    lines.append("")

    for category in categories:
        label = str(category.get("label") or common.UNKNOWN_CATEGORY)
        entries = [aliases[alias] for alias in category.get("aliases", []) if alias in aliases]
        style = category.get("style") or {}
        mean_words = float(style.get("meanWords") or 0.0)
        formality = common.formality_value(style)
        lines.append(f"## {label}")
        lines.append(
            f"- Status: {category.get('status', 'unknown')} · Confidence: {category.get('confidence', 'low')} · "
            f"Confirmed: {'yes' if category.get('confirmed') else 'no'}"
        )
        lines.append(
            f"- Aliases: {category.get('aliasCount', len(entries))} · Emails: {category.get('emailCount', 0)}"
        )
        if label == common.UNKNOWN_CATEGORY or category.get("status") != "ok":
            lines.append(
                "- History is thin or ambiguous; this category is marked unknown/thin rather than guessed."
            )
        lines.append("- Evidence:")
        for item in category.get("evidence") or []:
            lines.append(f"  - {item}")
        lines.append("### How your style shifts")
        lines.append(
            f"- Length: mean {mean_words:.1f} words (overall {overall_words:.1f}; "
            f"{_fmt_signed(mean_words - overall_words)})."
        )
        lines.append(
            f"- Formality: {formality:.2f} ({_tone_word(formality)}; overall {overall_formality:.2f})."
        )
        lines.append(
            f"- Greetings: formal in {round(float(style.get('formalGreetingShare') or 0.0) * 100)}% of emails · "
            f"casual in {round(float(style.get('casualGreetingShare') or 0.0) * 100)}%."
        )
        lines.append(
            f"- Sign-offs: formal in {round(float(style.get('formalSignoffShare') or 0.0) * 100)}% of emails · "
            f"casual in {round(float(style.get('casualSignoffShare') or 0.0) * 100)}%."
        )
        lines.append(
            f"- Questions in {round(float(style.get('questionRate') or 0.0) * 100)}% of emails · "
            f"exclamation {float(style.get('exclamationPerEmail') or 0.0):.2f}/email · "
            f"emoji {float(style.get('emojiPerEmail') or 0.0):.2f}/email."
        )
        lines.append(
            "- Languages: "
            + (
                ", ".join(
                    f"{name} ({count})"
                    for name, count in (category.get("languages") or {}).items()
                )
                or "unknown"
            )
        )
        alias_bits = []
        for entry in entries:
            alias_bits.append(
                f"{entry.get('alias')} ({entry.get('emailCount', 0)} emails, "
                f"confidence {entry.get('confidence', 'low')}, status {entry.get('status', 'unknown')})"
            )
        lines.append("- Recipient Aliases: " + ("; ".join(alias_bits) if alias_bits else "none"))
        lines.append("")

    return "\n".join(lines).rstrip() + "\n"


def update_index_categories(workspace: Path, aliases: dict[str, dict[str, Any]]) -> tuple[int, str | None]:
    """Update recipient_category tags in an existing Safe Zone index in place."""
    path = workspace / INDEX_REL
    if not path.is_file():
        return 0, None
    mapping = {
        alias: str(entry.get("category"))
        for alias, entry in aliases.items()
        if entry.get("category")
    }
    updated = 0
    try:
        connection = sqlite3.connect(str(path))
        try:
            for alias, category in mapping.items():
                cursor = connection.execute(
                    "UPDATE emails SET recipient_category = ? WHERE recipient_alias = ?",
                    (category, alias),
                )
                if cursor.rowcount and cursor.rowcount > 0:
                    updated += int(cursor.rowcount)
            connection.commit()
        finally:
            connection.close()
    except sqlite3.Error:
        return 0, "index_update_failed"
    return updated, None


def _load_state(workspace: Path) -> tuple[dict[str, Any] | None, str | None]:
    path = workspace / STATE_REL
    if not path.is_file():
        return None, "state_missing"
    try:
        state = _read_json(path)
    except (OSError, ValueError):
        return None, "state_invalid"
    if not isinstance(state, dict) or not isinstance(state.get("aliases"), dict):
        return None, "state_invalid"
    return state, None


def _state_payload(
    *,
    generated_at: str,
    updated_at: str,
    category_map: dict[str, str],
    aliases: dict[str, dict[str, Any]],
) -> dict[str, Any]:
    ordered_aliases = {alias: aliases[alias] for alias in sorted(aliases)}
    return {
        "schema": SCHEMA_VERSION,
        "generatedAt": generated_at,
        "updatedAt": updated_at,
        "categoryMap": {key: category_map[key] for key in sorted(category_map)},
        "aliases": ordered_aliases,
        "categories": build_categories(ordered_aliases),
    }


def _payload(
    action: str,
    state: dict[str, Any],
    *,
    index_updated: int = 0,
    index_error: str | None = None,
) -> dict[str, Any]:
    aliases = state.get("aliases") or {}
    payload: dict[str, Any] = {
        "status": "ok",
        "action": action,
        "schema": SCHEMA_VERSION,
        "generatedAt": state.get("generatedAt", ""),
        "updatedAt": state.get("updatedAt", ""),
        "paths": {
            "state": STATE_REL,
            "markdown": MARKDOWN_REL,
            "index": INDEX_REL,
            "people": PEOPLE_REL,
        },
        "totalAliases": len(aliases),
        "totalEmails": sum(int(entry.get("emailCount") or 0) for entry in aliases.values()),
        "categories": state.get("categories") or [],
        "aliases": [aliases[alias] for alias in sorted(aliases)],
        "indexUpdated": index_updated,
    }
    if index_error:
        payload["indexError"] = index_error
    return payload


def _persist(
    workspace: Path,
    state: dict[str, Any],
    action: str,
) -> dict[str, Any]:
    _write_json(workspace / STATE_REL, state)
    markdown_path = workspace / MARKDOWN_REL
    markdown_path.parent.mkdir(parents=True, exist_ok=True)
    markdown_path.write_text(render_markdown(state), encoding="utf-8")
    updated, index_error = update_index_categories(workspace, state.get("aliases") or {})
    return _payload(action, state, index_updated=updated, index_error=index_error)


def infer_workspace(workspace: Path, *, now: str, write: bool = True) -> dict[str, Any]:
    if not workspace.is_dir():
        return _error("workspace_missing")
    records = _load_redacted(workspace)
    if not records:
        return _error("no_emails")
    grouped = group_records_by_alias(records)
    if not grouped:
        return _error("no_recipients")

    existing_state: dict[str, Any] | None = None
    state_path = workspace / STATE_REL
    if state_path.is_file():
        try:
            loaded = _read_json(state_path)
            if not isinstance(loaded, dict) or not isinstance(loaded.get("aliases"), dict):
                return _error("state_invalid")
            existing_state = loaded
        except (OSError, ValueError):
            return _error("state_invalid")
    existing_aliases = (existing_state or {}).get("aliases") or {}
    raw_map = (existing_state or {}).get("categoryMap") or {}
    category_map: dict[str, str] = {
        str(key): str(value)
        for key, value in (raw_map.items() if isinstance(raw_map, dict) else [])
        if isinstance(key, str) and isinstance(value, str) and key and value
    }
    generated_at = str((existing_state or {}).get("generatedAt") or now)
    domain_types = load_domain_metadata(workspace)

    aliases: dict[str, dict[str, Any]] = {}
    for alias in sorted(grouped):
        style = common.extract_style(grouped[alias])
        domain_type = domain_types.get(alias, "unknown")
        inference = common.infer_category(style, domain_type)
        inferred = str(inference["category"])
        entry: dict[str, Any] = {
            "alias": alias,
            "inferredCategory": inferred,
            "category": inferred,
            "source": "inferred",
            "confirmed": False,
            "confidence": str(inference["confidence"]),
            "status": str(inference["status"]),
            "emailCount": int(style.get("emailCount") or len(grouped[alias])),
            "domainType": domain_type,
            "languages": style.get("languages") or {},
            "style": style,
            "evidence": list(inference["evidence"]),
        }
        previous = existing_aliases.get(alias)
        if isinstance(previous, dict):
            prev_category = previous.get("category")
            prev_source = str(previous.get("source") or "inferred")
            if prev_source in ("user", "confirmed") and isinstance(prev_category, str) and prev_category.strip():
                entry["category"] = prev_category
                entry["source"] = prev_source
                entry["confirmed"] = bool(previous.get("confirmed"))
            else:
                mapped = category_map.get(inferred)
                entry["category"] = mapped if mapped else inferred
        else:
            mapped = category_map.get(inferred)
            entry["category"] = mapped if mapped else inferred
        aliases[alias] = entry

    state = _state_payload(
        generated_at=generated_at,
        updated_at=now,
        category_map=category_map,
        aliases=aliases,
    )
    if not write:
        return _payload("infer", state)
    try:
        payload = _persist(workspace, state, "infer")
    except OSError:
        return _error("write_failed")
    return payload


def confirm_category_workspace(
    workspace: Path, category: str, *, now: str
) -> dict[str, Any]:
    if not workspace.is_dir():
        return _error("workspace_missing")
    state, error = _load_state(workspace)
    if error:
        return _error(error)
    assert state is not None
    label = str(category or "").strip()
    aliases = state.get("aliases") or {}
    matched = [entry for entry in aliases.values() if entry.get("category") == label]
    if not matched:
        return _error("unknown_category")
    for entry in matched:
        entry["confirmed"] = True
        if entry.get("source") != "user":
            entry["source"] = "confirmed"
    state["updatedAt"] = now
    state["categories"] = build_categories(aliases)
    try:
        return _persist(workspace, state, "confirm")
    except OSError:
        return _error("write_failed")


def rename_category_workspace(
    workspace: Path, old_label: str, new_label: str, *, now: str
) -> dict[str, Any]:
    if not workspace.is_dir():
        return _error("workspace_missing")
    state, error = _load_state(workspace)
    if error:
        return _error(error)
    assert state is not None
    old = str(old_label or "").strip()
    if old == common.UNKNOWN_CATEGORY:
        return _error("invalid_category")
    try:
        new = common.validate_category_label(new_label, allow_unknown=False)
    except common.CategoryValidationError as exc:
        return _error(exc.code)
    aliases = state.get("aliases") or {}
    existing_labels = {str(entry.get("category") or "") for entry in aliases.values()}
    if old not in existing_labels:
        return _error("unknown_category")
    if new == old:
        return _payload("rename", state)
    if any(label.casefold() == new.casefold() and label != old for label in existing_labels):
        return _error("category_exists")
    raw_map = state.get("categoryMap") or {}
    category_map: dict[str, str] = {
        str(key): str(value)
        for key, value in (raw_map.items() if isinstance(raw_map, dict) else [])
        if isinstance(key, str) and isinstance(value, str) and key and value
    }
    for key, value in list(category_map.items()):
        if value == old:
            category_map[key] = new
    if old in common.STANDARD_CATEGORIES and old not in category_map:
        category_map[old] = new
    for entry in aliases.values():
        if entry.get("category") == old:
            entry["category"] = new
    state["categoryMap"] = {key: category_map[key] for key in sorted(category_map)}
    state["aliases"] = aliases
    state["updatedAt"] = now
    state["categories"] = build_categories(aliases)
    try:
        return _persist(workspace, state, "rename")
    except OSError:
        return _error("write_failed")


def assign_alias_workspace(
    workspace: Path, alias: str, category: str, *, now: str
) -> dict[str, Any]:
    if not workspace.is_dir():
        return _error("workspace_missing")
    state, error = _load_state(workspace)
    if error:
        return _error(error)
    assert state is not None
    target_alias = str(alias or "").strip()
    aliases = state.get("aliases") or {}
    if target_alias not in aliases:
        return _error("unknown_alias")
    try:
        label = common.validate_category_label(category, allow_unknown=True)
    except common.CategoryValidationError as exc:
        return _error(exc.code)
    entry = aliases[target_alias]
    entry["category"] = label
    entry["source"] = "user"
    entry["confirmed"] = True
    state["aliases"] = aliases
    state["updatedAt"] = now
    state["categories"] = build_categories(aliases)
    try:
        return _persist(workspace, state, "assign")
    except OSError:
        return _error("write_failed")


def parse_args(argv: list[str] | None) -> dict[str, Any]:
    args = list(sys.argv[1:] if argv is None else argv)
    options: dict[str, Any] = {
        "workspace": None,
        "action": "infer",
        "category": None,
        "from": None,
        "to": None,
        "alias": None,
        "now": None,
    }
    value_flags = {
        "--workspace": "workspace",
        "--action": "action",
        "--category": "category",
        "--from": "from",
        "--to": "to",
        "--alias": "alias",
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
    if options["action"] not in ("infer", "confirm", "rename", "assign"):
        raise ValueError("unknown action")
    if options["action"] == "confirm" and options["category"] is None:
        raise ValueError("category required")
    if options["action"] == "rename" and (
        options["from"] is None or options["to"] is None
    ):
        raise ValueError("from and to required")
    if options["action"] == "assign" and (
        options["alias"] is None or options["category"] is None
    ):
        raise ValueError("alias and category required")
    if not options["now"]:
        options["now"] = _now_iso()
    return options


def main(argv: list[str] | None) -> int:
    options = parse_args(argv)
    workspace = Path(options["workspace"])
    action = str(options["action"])
    now = str(options["now"])
    if action == "infer":
        payload = infer_workspace(workspace, now=now)
    elif action == "confirm":
        payload = confirm_category_workspace(workspace, str(options["category"]), now=now)
    elif action == "rename":
        payload = rename_category_workspace(
            workspace, str(options["from"]), str(options["to"]), now=now
        )
    else:
        payload = assign_alias_workspace(
            workspace, str(options["alias"]), str(options["category"]), now=now
        )
    safe_print(json.dumps(payload, ensure_ascii=False, sort_keys=True))
    return 0 if payload.get("status") == "ok" else 1


if __name__ == "__main__":
    raise SystemExit(run_safely(main))
