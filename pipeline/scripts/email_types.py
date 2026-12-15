"""Stage 4 email types, variations, weights, avoid phrases, signatures (ticket 12).

Deterministic, Safe Zone driven:

- Clusters Safe Zone learning emails (``data/safe/emails_redacted.jsonl``;
  holdout and Private Zone raw mail are never read) into canonical email types
  and up to three Variations per type × language.
- Writes ``profile/email_types/<type>_<lang>.md`` per type and language with
  when-used, count/share, top-3 Variations (name, description, share, skeleton,
  p10-p90 length range, 2-3 example ids), and a thin flag (<8 emails).
- Initializes ``profile/weights.json`` from observed Variation shares (schema
  documented in pipeline/README.md; ready for learning updates).
- Tags the Safe Zone index (``type``, ``tone``, preserves/applies
  ``recipient_category``); ``build_index.py`` re-applies those tags on rebuild.
- Seeds ``profile/avoid_phrases.txt`` with generic AI-sounding openers/closers
  in English and Arabic and removes phrases the user demonstrably uses.
- Creates ``profile/signature_en.txt`` and ``profile/signature_ar.txt`` from the
  user's real signature blocks (verbatim, placeholders kept; locally redacted
  fallback from the Private Zone identity map; never generated).
- Exposes the reply-type -> canonical type map for ticket 18.

Usage:
    python scripts/email_types.py --workspace <dir> --action analyze [--now ISO]
    python scripts/email_types.py --workspace <dir> --action apply-labels \
        --labels-file <json> --composer-status applied|fallback [--calls N] [--note TEXT] [--now ISO]
"""

from __future__ import annotations

import json
import re
import sqlite3
import sys
from datetime import datetime, timezone
from pathlib import Path
from typing import Any

SCRIPTS_DIR = Path(__file__).resolve().parent
if str(SCRIPTS_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPTS_DIR))

from safe_print import run_safely, safe_print  # noqa: E402
import email_types_common as common  # noqa: E402

REDACTED_REL = "data/safe/emails_redacted.jsonl"
STATE_REL = "profile/email_types_state.json"
TYPES_DIR_REL = "profile/email_types"
WEIGHTS_REL = "profile/weights.json"
AVOID_REL = "profile/avoid_phrases.txt"
SIGNATURE_RELS = {
    "en": "profile/signature_en.txt",
    "ar": "profile/signature_ar.txt",
}
INDEX_REL = "data/safe/index.sqlite"
RECIPIENTS_STATE_REL = "profile/recipients_state.json"
IDENTITY_REL = "data/private/maps/identity_sources.json"
PLACEHOLDER_MAP_REL = "data/private/maps/placeholder_map.json"
LABELS_REL = "data/safe/stats/email_type_labels.json"
SCHEMA_VERSION = 1
LANGUAGE_ORDER = ("en", "ar", "mixed")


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


def _write_text(path: Path, content: str) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(content, encoding="utf-8", newline="\n")


def _load_redacted(workspace: Path) -> list[dict[str, Any]] | None:
    path = workspace / REDACTED_REL
    if not path.is_file():
        return None
    try:
        text = path.read_text(encoding="utf-8")
    except OSError:
        return None
    records: list[dict[str, Any]] = []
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


def _load_category_map(workspace: Path) -> dict[str, str]:
    path = workspace / RECIPIENTS_STATE_REL
    if not path.is_file():
        return {}
    try:
        state = _read_json(path)
    except (OSError, ValueError):
        return {}
    if not isinstance(state, dict):
        return {}
    aliases = state.get("aliases")
    if not isinstance(aliases, dict):
        return {}
    mapping: dict[str, str] = {}
    for alias, entry in aliases.items():
        if isinstance(alias, str) and isinstance(entry, dict):
            category = entry.get("category")
            if isinstance(category, str) and category.strip():
                mapping[alias] = category.strip()
    return mapping


def _category_for(record: dict[str, Any], category_map: dict[str, str]) -> str:
    raw = str(record.get("recipient_category") or "").strip()
    if raw:
        return raw
    alias = str(record.get("recipient_alias") or "").strip()
    return category_map.get(alias, "")


def _language_sort_key(language: str) -> tuple[int, str]:
    if language in LANGUAGE_ORDER:
        return (LANGUAGE_ORDER.index(language), language)
    return (len(LANGUAGE_ORDER), language)


def _fmt_num(value: Any) -> str:
    try:
        number = float(value)
    except (TypeError, ValueError):
        return "0"
    if number.is_integer():
        return str(int(number))
    return f"{number:.1f}"


def _pct(share: float) -> str:
    return f"{share * 100:.1f}%"


# ---------------------------------------------------------------------------
# Clustering
# ---------------------------------------------------------------------------


def _merge_variations(
    groups: dict[tuple[str, str, str, str, str], list[dict[str, Any]]]
) -> dict[tuple[str, str, str, str, str], list[dict[str, Any]]]:
    """Keep the top-3 structural groups; merge rarer groups into the nearest."""
    if len(groups) <= 3:
        return {key: list(groups[key]) for key in groups}
    ordered = sorted(groups.items(), key=lambda item: (-len(item[1]), common.key_slug(item[0])))
    kept: list[tuple[tuple[str, str, str, str, str], list[dict[str, Any]]]] = [
        (key, list(records)) for key, records in ordered[:3]
    ]
    for key, records in ordered[3:]:
        best_index = min(
            range(len(kept)),
            key=lambda index: (
                common.key_distance(key, kept[index][0]),
                common.key_slug(kept[index][0]),
            ),
        )
        kept[best_index][1].extend(records)
    return {key: records for key, records in kept}


def _build_variation(
    type_id: str,
    language: str,
    key: tuple[str, str, str, str, str],
    records: list[dict[str, Any]],
    type_count: int,
) -> dict[str, Any]:
    count = len(records)
    share = round(count / type_count, 4) if type_count else 0.0
    p10, p90 = common.length_range(records)
    slug = common.key_slug(key)
    return {
        "id": f"{type_id}__{language}__{slug}",
        "name": common.variation_name(key),
        "description": common.variation_description(key),
        "share": share,
        "count": count,
        "skeleton": common.variation_skeleton(key, records),
        "lengthP10": p10,
        "lengthP90": p90,
        "exampleIds": common.select_example_ids(records),
    }


def _when_used(
    type_id: str,
    language: str,
    records: list[dict[str, Any]],
    category_map: dict[str, str],
    variations: list[dict[str, Any]],
) -> str:
    label = common.EMAIL_TYPE_LABELS.get(type_id, type_id)
    category_counts: dict[str, int] = {}
    for record in records:
        category = _category_for(record, category_map) or "uncategorized"
        category_counts[category] = category_counts.get(category, 0) + 1
    ordered_categories = sorted(
        category_counts.items(), key=lambda item: (-item[1], item[0])
    )
    top_categories = [name for name, _count in ordered_categories[:2]]
    if top_categories == ["uncategorized"]:
        category_text = "recipients not yet categorized"
    else:
        clean = [name for name in top_categories if name != "uncategorized"]
        category_text = " and ".join(clean) + " recipients"
        if "uncategorized" in top_categories and len(top_categories) == 2 and clean:
            category_text = f"{clean[0]} and uncategorized recipients"
    variation_names = [f'"{item["name"]}"' for item in variations[:2]]
    variation_text = " or ".join(variation_names) if variation_names else "one variation"
    return (
        f"Used for {label} emails in {common.language_label(language)} — mostly with "
        f"{category_text}; most often {variation_text}."
    )


def _truncate(text: Any, limit: int) -> str:
    value = str(text or "").strip()
    if len(value) <= limit:
        return value
    return value[: limit - 1].rstrip() + "…"


def build_analysis(
    records: list[dict[str, Any]], category_map: dict[str, str]
) -> dict[str, Any]:
    prepared: list[dict[str, Any]] = []
    tags: dict[str, dict[str, Any]] = {}
    for record in records:
        record_id = str(record.get("id") or "").strip()
        if not record_id:
            continue
        language = common.normalize_language(record.get("language") or record.get("lang"))
        type_id = common.classify_type(record)
        tone = common.classify_tone(record)
        prepared.append(
            {
                "record": record,
                "id": record_id,
                "language": language,
                "type": type_id,
                "tone": tone,
            }
        )
        tags[record_id] = {
            "language": language,
            "type": type_id,
            "tone": tone,
            "variationId": "",
        }

    by_language: dict[str, list[dict[str, Any]]] = {}
    for item in prepared:
        by_language.setdefault(item["language"], []).append(item)

    languages_summary: dict[str, Any] = {}
    types_by_id: dict[str, dict[str, Any]] = {}
    labeling_context: dict[str, Any] = {}
    weights_types: dict[str, Any] = {}

    for language in sorted(by_language, key=_language_sort_key):
        items = by_language[language]
        language_total = len(items)
        by_type: dict[str, list[dict[str, Any]]] = {}
        for item in items:
            by_type.setdefault(item["type"], []).append(item)
        languages_summary[language] = {
            "emailCount": language_total,
            "typeCount": len(by_type),
            "types": [type_id for type_id in common.EMAIL_TYPE_ORDER if type_id in by_type],
        }
        labeling_context[language] = {}
        for type_id in common.EMAIL_TYPE_ORDER:
            if type_id not in by_type:
                continue
            type_items = by_type[type_id]
            type_count = len(type_items)
            groups: dict[tuple[str, str, str, str, str], list[dict[str, Any]]] = {}
            for item in type_items:
                key = common.variation_key(item["record"])
                groups.setdefault(key, []).append(item)
            merged = _merge_variations(groups)
            variation_entries: list[dict[str, Any]] = []
            variation_records: dict[str, list[dict[str, Any]]] = {}
            for key in sorted(
                merged, key=lambda k: (-len(merged[k]), common.key_slug(k))
            ):
                group_items = merged[key]
                group_records = [item["record"] for item in group_items]
                entry = _build_variation(
                    type_id, language, key, group_records, type_count
                )
                variation_entries.append(entry)
                variation_records[entry["id"]] = group_items
                for item in group_items:
                    tags[item["id"]]["variationId"] = entry["id"]
            share = round(type_count / language_total, 4) if language_total else 0.0
            thin = type_count < common.THIN_BELOW_EMAILS
            when_used = _when_used(
                type_id,
                language,
                [item["record"] for item in type_items],
                category_map,
                variation_entries,
            )
            lang_entry = {
                "language": language,
                "count": type_count,
                "share": share,
                "thin": thin,
                "whenUsed": when_used,
                "markdownPath": f"{TYPES_DIR_REL}/{type_id}_{language}.md",
                "variations": variation_entries,
            }
            type_entry = types_by_id.setdefault(
                type_id,
                {
                    "id": type_id,
                    "label": common.EMAIL_TYPE_LABELS.get(type_id, type_id),
                    "languages": {},
                },
            )
            type_entry["languages"][language] = lang_entry

            # Safe Zone labeling context: counts, skeletons, redacted examples only.
            examples: list[dict[str, Any]] = []
            for variation in variation_entries:
                for item in sorted(
                    variation_records[variation["id"]],
                    key=lambda value: value["id"],
                )[:2]:
                    record = item["record"]
                    examples.append(
                        {
                            "id": item["id"],
                            "variationId": variation["id"],
                            "subject": _truncate(record.get("subject"), 120),
                            "greeting": _truncate(record.get("greeting"), 120),
                            "body": _truncate(record.get("body"), 500),
                            "signoff": _truncate(record.get("signoff"), 120),
                        }
                    )
            labeling_context[language][type_id] = {
                "id": type_id,
                "label": common.EMAIL_TYPE_LABELS.get(type_id, type_id),
                "count": type_count,
                "share": share,
                "thin": thin,
                "whenUsed": when_used,
                "variations": [
                    {
                        "id": item["id"],
                        "name": item["name"],
                        "description": item["description"],
                        "share": item["share"],
                        "count": item["count"],
                        "skeleton": item["skeleton"],
                        "lengthP10": item["lengthP10"],
                        "lengthP90": item["lengthP90"],
                    }
                    for item in variation_entries
                ],
                "examples": examples,
            }
            weights_types.setdefault(type_id, {})[language] = {
                "totalEmails": type_count,
                "variations": {
                    item["id"]: {
                        "name": item["name"],
                        "weight": item["share"],
                        "observedShare": item["share"],
                        "count": item["count"],
                        "picks": 0,
                        "recipientCategories": {},
                    }
                    for item in variation_entries
                },
            }

    types_list = [
        types_by_id[type_id]
        for type_id in common.EMAIL_TYPE_ORDER
        if type_id in types_by_id
    ]
    type_files: list[str] = []
    for type_entry in types_list:
        for language in sorted(type_entry["languages"], key=_language_sort_key):
            type_files.append(type_entry["languages"][language]["markdownPath"])

    ordered_tags = {
        record_id: tags[record_id]
        for record_id in sorted(tags)
    }
    weights = {
        "schema": 1,
        "updatedAt": "",
        "source": "observed_shares",
        "defaults": {
            "minShare": 0.1,
            "smoothing": "laplace",
            "updateRule": (
                "Pick: raise the chosen Variation weight (Laplace-smoothed), lower the others, "
                "never below minShare; keep recipientCategories overrides per category."
            ),
        },
        "types": weights_types,
    }
    return {
        "languages": languages_summary,
        "types": types_list,
        "tags": ordered_tags,
        "typeFiles": type_files,
        "weights": weights,
        "labelingContext": labeling_context,
        "records": prepared,
    }


# ---------------------------------------------------------------------------
# Avoid phrases
# ---------------------------------------------------------------------------


def _avoid_phrases(
    workspace: Path, prepared: list[dict[str, Any]]
) -> dict[str, Any]:
    corpus = "\u2029".join(
        common.normalize_text(
            "\n".join(
                str(item["record"].get(field) or "")
                for field in ("subject", "greeting", "body", "signoff")
            )
        )
        for item in prepared
    )
    existing_lines: list[str] = []
    avoid_path = workspace / AVOID_REL
    if avoid_path.is_file():
        try:
            for line in avoid_path.read_text(encoding="utf-8").splitlines():
                stripped = line.strip()
                if stripped and not stripped.startswith("#"):
                    existing_lines.append(stripped)
        except OSError:
            existing_lines = []

    candidates: list[str] = []
    seen: set[str] = set()
    for phrase in list(common.AVOID_PHRASES) + existing_lines:
        key = common.normalize_phrase(phrase)
        if not key or key in seen:
            continue
        seen.add(key)
        candidates.append(phrase.strip())

    kept: list[str] = []
    removed: list[str] = []
    for phrase in candidates:
        if common.phrase_used(phrase, corpus):
            removed.append(phrase)
        else:
            kept.append(phrase)
    return {
        "path": AVOID_REL,
        "phrases": kept,
        "removed": removed,
        "seedCount": len(common.AVOID_PHRASES),
    }


# ---------------------------------------------------------------------------
# Signatures
# ---------------------------------------------------------------------------


def _signature_block(record: dict[str, Any]) -> tuple[str, str] | None:
    lines: list[str] = []
    signoff = str(record.get("signoff") or "")
    for line in signoff.splitlines():
        cleaned = line.strip()
        if cleaned and cleaned not in lines:
            lines.append(cleaned)
    signature_lines = record.get("signature_lines")
    if isinstance(signature_lines, list):
        for raw in signature_lines:
            if not isinstance(raw, str):
                continue
            cleaned = raw.strip()
            if cleaned and cleaned not in lines:
                lines.append(cleaned)
    if not lines:
        return None
    # Keep the template text verbatim; normalize only for frequency grouping.
    text = "\n".join(lines)
    key = "\n".join(" ".join(line.split()) for line in lines)
    return text, key


def _safe_zone_signatures(
    prepared: list[dict[str, Any]],
) -> dict[str, dict[str, Any]]:
    candidates: dict[str, dict[str, dict[str, Any]]] = {"en": {}, "ar": {}}
    for item in prepared:
        language = item["language"]
        if language not in candidates:
            continue
        block = _signature_block(item["record"])
        if block is None:
            continue
        text, key = block
        entry = candidates[language].setdefault(
            key, {"text": text, "key": key, "count": 0}
        )
        entry["count"] += 1
    result: dict[str, dict[str, Any]] = {}
    for language, entries in candidates.items():
        if not entries:
            continue
        ordered = sorted(
            entries.values(),
            key=lambda entry: (-int(entry["count"]), str(entry["key"])),
        )
        result[language] = ordered[0]
    return result


def _language_of_line(line: str) -> str:
    arabic = sum(1 for ch in line if "\u0600" <= ch <= "\u06ff")
    latin = sum(1 for ch in line if ch.isascii() and ch.isalpha())
    if arabic > 0 and arabic >= latin:
        return "ar"
    return "en"


def _private_signature_fallback(workspace: Path) -> dict[str, dict[str, Any]]:
    """Locally redact real Private Zone signature lines; never emit raw values."""
    identity_path = workspace / IDENTITY_REL
    if not identity_path.is_file():
        return {}
    try:
        identity = _read_json(identity_path)
    except (OSError, ValueError):
        return {}
    if not isinstance(identity, dict):
        return {}
    raw_lines = [
        str(line).strip()
        for line in (identity.get("signature_lines") or [])
        if isinstance(line, str) and str(line).strip()
    ]
    if not raw_lines:
        return {}
    try:
        import redact as redact_lib
    except Exception:  # noqa: BLE001
        return {}
    existing_map = None
    map_path = workspace / PLACEHOLDER_MAP_REL
    if map_path.is_file():
        try:
            loaded = _read_json(map_path)
            if isinstance(loaded, dict):
                existing_map = loaded
        except (OSError, ValueError):
            existing_map = None
    try:
        ctx = redact_lib.build_context(workspace, existing_map)
    except Exception:  # noqa: BLE001
        return {}
    grouped: dict[str, list[str]] = {"en": [], "ar": []}
    for raw in raw_lines:
        try:
            redacted = redact_lib.redact_text(raw, ctx, field_name="signature")
        except Exception:  # noqa: BLE001
            continue
        redacted = "\n".join(
            line.strip() for line in str(redacted or "").splitlines() if line.strip()
        )
        if not redacted:
            continue
        language = _language_of_line(raw)
        if redacted not in grouped[language]:
            grouped[language].append(redacted)
    result: dict[str, dict[str, Any]] = {}
    for language, lines in grouped.items():
        if lines:
            text = "\n".join(lines)
            result[language] = {
                "text": text,
                "key": text,
                "count": 0,
                "source": "private_redacted",
            }
    return result


def _build_signatures(
    workspace: Path, prepared: list[dict[str, Any]]
) -> dict[str, dict[str, Any]]:
    safe = _safe_zone_signatures(prepared)
    private: dict[str, dict[str, Any]] | None = None
    signatures: dict[str, dict[str, Any]] = {}
    for language in ("en", "ar"):
        rel = SIGNATURE_RELS[language]
        if language in safe:
            entry = safe[language]
            signatures[language] = {
                "language": language,
                "path": rel,
                "found": True,
                "template": str(entry["text"]),
                "count": int(entry["count"]),
                "source": "safe_zone",
            }
            continue
        if private is None:
            private = _private_signature_fallback(workspace)
        if language in private:
            entry = private[language]
            signatures[language] = {
                "language": language,
                "path": rel,
                "found": True,
                "template": str(entry["text"]),
                "count": int(entry.get("count") or 0),
                "source": "private_redacted",
            }
            continue
        signatures[language] = {
            "language": language,
            "path": rel,
            "found": False,
            "template": "",
            "count": 0,
            "source": "none",
        }
    return signatures


# ---------------------------------------------------------------------------
# Markdown rendering
# ---------------------------------------------------------------------------


def render_type_markdown(
    type_entry: dict[str, Any],
    lang_entry: dict[str, Any],
    language_total: int,
    generated_at: str,
) -> str:
    type_id = str(type_entry["id"])
    label = str(type_entry["label"])
    language = str(lang_entry["language"])
    count = int(lang_entry["count"])
    share = float(lang_entry["share"])
    thin = bool(lang_entry["thin"])
    thin_text = (
        f"yes (fewer than {common.THIN_BELOW_EMAILS} emails — variations are provisional)"
        if thin
        else f"no (threshold: fewer than {common.THIN_BELOW_EMAILS} emails)"
    )
    lines: list[str] = [
        f"# Email type: {label} — {common.language_label(language)} ({language})",
        "",
        "> Generated by Email Style Agent · Safe Zone only · language: "
        f"{language} · generated: {generated_at}",
        "",
        f"- When you use it: {lang_entry.get('whenUsed', '')}",
        f"- Emails: {count} of {language_total} in {common.language_label(language)} "
        f"({_pct(share)})",
        f"- Thin: {thin_text}",
        f"- Type id: {type_id}",
        f"- Language: {language}",
        "",
        "## Top variations (up to 3)",
        "",
    ]
    variations = lang_entry.get("variations") or []
    if not variations:
        lines.append("No variations were found for this type.")
        lines.append("")
    for index, variation in enumerate(variations, start=1):
        lines.extend(
            [
                f"### {index}. {variation.get('name', '')}",
                f"- Description: {variation.get('description', '')}",
                f"- Share: {_pct(float(variation.get('share') or 0.0))} "
                f"({variation.get('count', 0)} of {count} emails in this type)",
                f"- Skeleton: {variation.get('skeleton', '')}",
                "- Length range (p10–p90): "
                f"{_fmt_num(variation.get('lengthP10'))}–{_fmt_num(variation.get('lengthP90'))} words",
                "- Example ids: " + ", ".join(variation.get("exampleIds") or []),
                "",
            ]
        )
    return "\n".join(lines).rstrip() + "\n"


def _render_all_type_files(
    state: dict[str, Any], generated_at: str, workspace: Path
) -> None:
    for type_entry in state.get("types") or []:
        for language, lang_entry in (type_entry.get("languages") or {}).items():
            language_total = int(
                (((state.get("languages") or {}).get(language) or {}).get("emailCount")) or 0
            )
            markdown = render_type_markdown(
                type_entry, lang_entry, language_total, generated_at
            )
            _write_text(workspace / str(lang_entry["markdownPath"]), markdown)


def _cleanup_stale_type_files(
    workspace: Path, existing_state: dict[str, Any] | None, new_files: list[str]
) -> None:
    if not existing_state:
        return
    keep = set(new_files)
    for rel in existing_state.get("typeFiles") or []:
        if not isinstance(rel, str) or rel in keep:
            continue
        if not rel.startswith(TYPES_DIR_REL + "/") or not rel.endswith(".md"):
            continue
        path = workspace / rel
        if path.is_file():
            try:
                path.unlink()
            except OSError:
                pass


# ---------------------------------------------------------------------------
# Index tagging
# ---------------------------------------------------------------------------


def update_index_tags(
    workspace: Path,
    tags: dict[str, dict[str, Any]],
    category_map: dict[str, str],
) -> tuple[int, str | None]:
    path = workspace / INDEX_REL
    if not path.is_file():
        return 0, None
    updated = 0
    try:
        connection = sqlite3.connect(str(path))
        try:
            rows = connection.execute(
                "SELECT id, recipient_alias FROM emails"
            ).fetchall()
            for record_id, alias in rows:
                tag = tags.get(str(record_id))
                if not tag:
                    continue
                category = category_map.get(str(alias or "").strip())
                cursor = connection.execute(
                    'UPDATE emails SET "type" = ?, tone = ?, '
                    "recipient_category = COALESCE(?, recipient_category) WHERE id = ?",
                    (
                        tag.get("type"),
                        tag.get("tone"),
                        category,
                        record_id,
                    ),
                )
                if cursor.rowcount and cursor.rowcount > 0:
                    updated += int(cursor.rowcount)
            connection.commit()
        finally:
            connection.close()
    except sqlite3.Error:
        return 0, "index_update_failed"
    return updated, None


# ---------------------------------------------------------------------------
# Additive learned avoid phrases
# ---------------------------------------------------------------------------


def _payload_summary(
    state: dict[str, Any],
    *,
    action: str,
    labeling_context: dict[str, Any] | None = None,
    index_updated: int = 0,
    index_error: str | None = None,
) -> dict[str, Any]:
    types_summary = []
    for type_entry in state.get("types") or []:
        languages = {}
        for language, lang_entry in (type_entry.get("languages") or {}).items():
            languages[language] = {
                "count": lang_entry.get("count", 0),
                "share": lang_entry.get("share", 0.0),
                "thin": bool(lang_entry.get("thin")),
                "whenUsed": lang_entry.get("whenUsed", ""),
                "markdownPath": lang_entry.get("markdownPath", ""),
                "variations": [
                    {
                        "id": item.get("id", ""),
                        "name": item.get("name", ""),
                        "description": item.get("description", ""),
                        "share": item.get("share", 0.0),
                        "count": item.get("count", 0),
                        "skeleton": item.get("skeleton", ""),
                        "lengthP10": item.get("lengthP10", 0),
                        "lengthP90": item.get("lengthP90", 0),
                        "exampleIds": item.get("exampleIds", []),
                    }
                    for item in (lang_entry.get("variations") or [])
                ],
            }
        types_summary.append(
            {
                "id": type_entry.get("id", ""),
                "label": type_entry.get("label", ""),
                "languages": languages,
            }
        )
    avoid = state.get("avoidPhrases") or {}
    signatures = state.get("signatures") or {}
    payload: dict[str, Any] = {
        "status": "ok",
        "action": action,
        "schema": int(state.get("schema") or SCHEMA_VERSION),
        "generatedAt": state.get("generatedAt", ""),
        "updatedAt": state.get("updatedAt", ""),
        "totalEmails": sum(
            int(bucket.get("emailCount") or 0)
            for bucket in (state.get("languages") or {}).values()
        ),
        "languages": state.get("languages") or {},
        "types": types_summary,
        "typeFiles": state.get("typeFiles") or [],
        "paths": {
            "state": STATE_REL,
            "typesDir": TYPES_DIR_REL,
            "weights": WEIGHTS_REL,
            "avoidPhrases": AVOID_REL,
            "signatureEn": SIGNATURE_RELS["en"],
            "signatureAr": SIGNATURE_RELS["ar"],
            "index": INDEX_REL,
            "labels": LABELS_REL,
        },
        "replyTypeMap": dict(common.REPLY_TYPE_TO_EMAIL_TYPE),
        "avoidPhrases": {
            "path": avoid.get("path", AVOID_REL),
            "count": len(avoid.get("phrases") or []),
            "removed": list(avoid.get("removed") or []),
            "removedCount": len(avoid.get("removed") or []),
        },
        "signatures": {
            language: {
                "path": entry.get("path", SIGNATURE_RELS[language]),
                "found": bool(entry.get("found")),
                "source": entry.get("source", "none"),
                "count": entry.get("count", 0),
            }
            for language, entry in signatures.items()
        },
        "composerLabels": state.get("composerLabels") or {},
        "indexUpdated": index_updated,
    }
    if index_error:
        payload["indexError"] = index_error
    if labeling_context is not None:
        payload["labelingContext"] = labeling_context
    return payload


def _state_summary_for_log(state: dict[str, Any]) -> dict[str, Any]:
    return {
        "languages": state.get("languages") or {},
        "typeFiles": state.get("typeFiles") or [],
        "composerLabels": state.get("composerLabels") or {},
    }


# ---------------------------------------------------------------------------
# Workspace actions
# ---------------------------------------------------------------------------


def analyze_workspace(workspace: Path, *, now: str) -> dict[str, Any]:
    if not workspace.is_dir():
        return _error("workspace_missing")
    records = _load_redacted(workspace)
    if not records:
        return _error("no_emails")

    existing_state: dict[str, Any] | None = None
    state_path = workspace / STATE_REL
    if state_path.is_file():
        try:
            loaded = _read_json(state_path)
            if isinstance(loaded, dict):
                existing_state = loaded
        except (OSError, ValueError):
            existing_state = None

    category_map = _load_category_map(workspace)
    analysis = build_analysis(records, category_map)
    prepared = analysis["records"]
    weights = analysis["weights"]
    weights["updatedAt"] = now
    avoid = _avoid_phrases(workspace, prepared)
    signatures = _build_signatures(workspace, prepared)

    state: dict[str, Any] = {
        "schema": SCHEMA_VERSION,
        "generatedAt": now,
        "updatedAt": now,
        "thresholds": {"thinBelowEmails": common.THIN_BELOW_EMAILS},
        "languages": analysis["languages"],
        "types": analysis["types"],
        "emailTags": analysis["tags"],
        "typeFiles": analysis["typeFiles"],
        "weightsPath": WEIGHTS_REL,
        "replyTypeMap": dict(common.REPLY_TYPE_TO_EMAIL_TYPE),
        "composerLabels": {"status": "deterministic", "calls": 0, "note": None},
        "avoidPhrases": {"path": avoid["path"], "phrases": avoid["phrases"], "removed": avoid["removed"]},
        "signatures": signatures,
    }
    try:
        _cleanup_stale_type_files(workspace, existing_state, analysis["typeFiles"])
        _render_all_type_files(state, now, workspace)
        _write_json(workspace / WEIGHTS_REL, weights)
        _write_text(
            workspace / AVOID_REL,
            "\n".join(avoid["phrases"]) + ("\n" if avoid["phrases"] else ""),
        )
        for language, rel in SIGNATURE_RELS.items():
            template = str(signatures[language].get("template") or "")
            _write_text(workspace / rel, template + ("\n" if template else ""))
        _write_json(state_path, state)
    except OSError:
        return _error("write_failed")

    index_updated, index_error = update_index_tags(
        workspace, analysis["tags"], category_map
    )
    return _payload_summary(
        state,
        action="analyze",
        labeling_context=analysis["labelingContext"],
        index_updated=index_updated,
        index_error=index_error,
    )


def _clean_label(value: Any, max_length: int) -> str | None:
    if not isinstance(value, str):
        return None
    stripped = value.strip()
    if not stripped or len(stripped) > max_length:
        return None
    if "\n" in stripped or "\r" in stripped or "\x00" in stripped:
        return None
    return " ".join(stripped.split())


def _apply_labels_to_state(
    state: dict[str, Any], labels: Any
) -> tuple[int, str | None]:
    if not isinstance(labels, dict):
        return 0, "invalid_labels"
    languages = labels.get("languages")
    if not isinstance(languages, dict) or not languages:
        return 0, "invalid_labels"
    known_languages = set((state.get("languages") or {}).keys())
    types_by_id = {
        str(entry.get("id")): entry for entry in (state.get("types") or [])
    }
    applied = 0
    for language, language_labels in languages.items():
        if not isinstance(language, str) or language not in known_languages:
            return 0, "invalid_labels"
        if not isinstance(language_labels, dict) or not language_labels:
            return 0, "invalid_labels"
        for type_id, type_labels in language_labels.items():
            if not isinstance(type_id, str) or type_id not in types_by_id:
                return 0, "invalid_labels"
            type_entry = types_by_id[type_id]
            lang_entry = (type_entry.get("languages") or {}).get(language)
            if not isinstance(lang_entry, dict):
                return 0, "invalid_labels"
            if not isinstance(type_labels, dict):
                return 0, "invalid_labels"
            if set(type_labels.keys()) - {"whenUsed", "variations"}:
                return 0, "invalid_labels"
            if "whenUsed" in type_labels:
                when_used = _clean_label(type_labels["whenUsed"], 300)
                if when_used is None:
                    return 0, "invalid_labels"
                lang_entry["whenUsed"] = when_used
                applied += 1
            variations = type_labels.get("variations")
            if variations is None:
                continue
            if not isinstance(variations, dict):
                return 0, "invalid_labels"
            variation_by_id = {
                str(item.get("id")): item
                for item in (lang_entry.get("variations") or [])
            }
            for variation_id, variation_labels in variations.items():
                if not isinstance(variation_id, str) or variation_id not in variation_by_id:
                    return 0, "invalid_labels"
                if not isinstance(variation_labels, dict):
                    return 0, "invalid_labels"
                if set(variation_labels.keys()) - {"name", "description"}:
                    return 0, "invalid_labels"
                entry = variation_by_id[variation_id]
                if "name" in variation_labels:
                    name = _clean_label(variation_labels["name"], 60)
                    if name is None:
                        return 0, "invalid_labels"
                    entry["name"] = name
                    applied += 1
                if "description" in variation_labels:
                    description = _clean_label(variation_labels["description"], 200)
                    if description is None:
                        return 0, "invalid_labels"
                    entry["description"] = description
                    applied += 1
    if applied == 0:
        return 0, "invalid_labels"
    return applied, None


def _sync_weight_names(workspace: Path, state: dict[str, Any]) -> None:
    path = workspace / WEIGHTS_REL
    if not path.is_file():
        return
    try:
        weights = _read_json(path)
    except (OSError, ValueError):
        return
    if not isinstance(weights, dict) or not isinstance(weights.get("types"), dict):
        return
    names: dict[str, str] = {}
    for type_entry in state.get("types") or []:
        for lang_entry in (type_entry.get("languages") or {}).values():
            for variation in lang_entry.get("variations") or []:
                names[str(variation.get("id"))] = str(variation.get("name") or "")
    for type_bucket in weights["types"].values():
        if not isinstance(type_bucket, dict):
            continue
        for lang_bucket in type_bucket.values():
            if not isinstance(lang_bucket, dict):
                continue
            variations = lang_bucket.get("variations")
            if not isinstance(variations, dict):
                continue
            for variation_id, entry in variations.items():
                if isinstance(entry, dict) and variation_id in names:
                    entry["name"] = names[variation_id]
    try:
        _write_json(path, weights)
    except OSError:
        pass


def apply_labels_workspace(
    workspace: Path,
    *,
    now: str,
    labels_file: Path | None,
    composer_status: str,
    calls: int,
    note: str | None,
) -> dict[str, Any]:
    if not workspace.is_dir():
        return _error("workspace_missing")
    state_path = workspace / STATE_REL
    if not state_path.is_file():
        return _error("state_missing")
    try:
        state = _read_json(state_path)
    except (OSError, ValueError):
        return _error("state_invalid")
    if not isinstance(state, dict) or not isinstance(state.get("types"), list):
        return _error("state_invalid")
    if composer_status not in ("applied", "fallback"):
        raise ValueError("unknown composer status")
    if calls < 0:
        raise ValueError("calls must be non-negative")

    if composer_status == "fallback":
        safe_note = None
        if note is not None:
            cleaned = str(note).strip()
            if cleaned:
                safe_note = _truncate(_clean_label(cleaned, 300) or "Composer labeling was unavailable; deterministic labels were kept.", 300)
        state["composerLabels"] = {
            "status": "fallback",
            "calls": int(calls),
            "note": safe_note,
        }
        state["updatedAt"] = now
        try:
            _write_json(state_path, state)
        except OSError:
            return _error("write_failed")
        return _payload_summary(state, action="apply-labels")

    if labels_file is None:
        raise ValueError("labels file required")
    try:
        labels = json.loads(labels_file.read_text(encoding="utf-8-sig"))
    except (OSError, ValueError):
        return _error("invalid_labels")
    updated_state = json.loads(json.dumps(state, ensure_ascii=False))
    applied, error = _apply_labels_to_state(updated_state, labels)
    if error:
        return _error(error)
    updated_state["composerLabels"] = {
        "status": "applied",
        "calls": int(calls),
        "note": None,
    }
    updated_state["updatedAt"] = now
    try:
        _render_all_type_files(updated_state, str(updated_state.get("generatedAt") or now), workspace)
        _sync_weight_names(workspace, updated_state)
        _write_json(state_path, updated_state)
    except OSError:
        return _error("write_failed")
    payload = _payload_summary(updated_state, action="apply-labels")
    payload["labelsApplied"] = applied
    return payload


# ---------------------------------------------------------------------------
# CLI
# ---------------------------------------------------------------------------


def parse_args(argv: list[str] | None) -> dict[str, Any]:
    args = list(sys.argv[1:] if argv is None else argv)
    options: dict[str, Any] = {
        "workspace": None,
        "action": "analyze",
        "now": None,
        "labels_file": None,
        "composer_status": "applied",
        "calls": "0",
        "note": None,
    }
    value_flags = {
        "--workspace": "workspace",
        "--action": "action",
        "--now": "now",
        "--labels-file": "labels_file",
        "--composer-status": "composer_status",
        "--calls": "calls",
        "--note": "note",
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
    if options["action"] not in ("analyze", "apply-labels"):
        raise ValueError("unknown action")
    if options["composer_status"] not in ("applied", "fallback"):
        raise ValueError("unknown composer status")
    try:
        options["calls"] = int(options["calls"])
    except (TypeError, ValueError):
        raise ValueError("invalid calls") from None
    if not options["now"]:
        options["now"] = _now_iso()
    return options


def main(argv: list[str] | None) -> int:
    options = parse_args(argv)
    workspace = Path(options["workspace"])
    action = str(options["action"])
    now = str(options["now"])
    if action == "analyze":
        payload = analyze_workspace(workspace, now=now)
    else:
        labels_file = (
            Path(str(options["labels_file"])) if options["labels_file"] else None
        )
        payload = apply_labels_workspace(
            workspace,
            now=now,
            labels_file=labels_file,
            composer_status=str(options["composer_status"]),
            calls=int(options["calls"]),
            note=options["note"],
        )
    safe_print(json.dumps(payload, ensure_ascii=False, sort_keys=True))
    return 0 if payload.get("status") == "ok" else 1


if __name__ == "__main__":
    raise SystemExit(run_safely(main))
