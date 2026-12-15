"""Local redaction of a typed Draft Request freeform field (ticket 14).

Reads a JSON payload ``{"text": "<typed context>"}`` from a Private Zone file,
sanitizes invisible/bidi characters, redacts the text with the shared Stage 2
redactor (same Private Zone placeholder map and candidate list), audits the
result against known private values, and prints only the redacted text,
placeholder tokens, and aggregate counts. Raw text is never printed, logged, or
written to the Safe Zone.

Usage:
    python scripts/redact_field.py --workspace <dir> --input-file <json>
"""

from __future__ import annotations

import json
import re
import sys
from collections import Counter
from pathlib import Path
from typing import Any

SCRIPTS_DIR = Path(__file__).resolve().parent
if str(SCRIPTS_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPTS_DIR))

from safe_print import run_safely, safe_print  # noqa: E402
import parse as parse_lib  # noqa: E402
import redact as redact_lib  # noqa: E402
import redact_audit  # noqa: E402

PLACEHOLDER_MAP_REL = "data/private/maps/placeholder_map.json"
CANDIDATES_REL = "data/private/review/draft_candidates.txt"
_PLACEHOLDER_TOKEN_RE = re.compile(r"<[A-Z][A-Z0-9_]*(?:_\d+)?>")


def _error(code: str, **extra: Any) -> dict[str, Any]:
    payload: dict[str, Any] = {"status": "error", "code": code}
    payload.update(extra)
    return payload


def _audit_names(workspace: Path, ctx: redact_lib.RedactionContext) -> list[str]:
    names: list[str] = []

    def add(value: Any) -> None:
        if not isinstance(value, str):
            return
        cleaned = " ".join(value.split()).strip()
        if cleaned and cleaned not in names:
            names.append(cleaned)

    for name in redact_audit._read_names(workspace):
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


def redact_field(workspace: Path, raw_text: str, *, write: bool = True) -> dict[str, Any]:
    if not workspace.is_dir():
        return _error("workspace_missing")
    if not isinstance(raw_text, str):
        return _error("invalid_text")
    sanitized = parse_lib._normalize_layout(raw_text).strip()  # noqa: SLF001
    if not sanitized:
        return _error("empty_text")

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
    redacted = redact_lib.redact_text(sanitized, ctx, field_name="context")

    audit_names = _audit_names(workspace, ctx)
    categories = redact_audit.scan_text(redacted, audit_names)
    hits = sum(categories.values())
    if hits > 0:
        return _error(
            "audit_hits",
            audit={"hits": hits, "categories": {k: v for k, v in categories.items() if v}},
        )

    placeholders: list[str] = []
    counts: Counter[str] = Counter()
    for match in _PLACEHOLDER_TOKEN_RE.finditer(redacted):
        token = match.group(0)
        if token not in placeholders:
            placeholders.append(token)
        inner = token[1:-1]
        kind = inner.split("_", 1)[0].lower() if inner != "ME" else "me"
        counts[kind] += 1

    if write:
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

    return {
        "status": "ok",
        "redacted": redacted,
        "placeholders": placeholders,
        "placeholderCounts": dict(sorted(counts.items())),
        "audit": {
            "hits": hits,
            "categories": {key: value for key, value in categories.items() if value},
        },
        "paths": {
            "placeholderMap": PLACEHOLDER_MAP_REL,
            "candidates": CANDIDATES_REL,
        },
    }


def parse_args(argv: list[str] | None) -> dict[str, Any]:
    args = list(sys.argv[1:] if argv is None else argv)
    options: dict[str, Any] = {"workspace": None, "input_file": None}
    index = 0
    while index < len(args):
        token = args[index]
        if token in ("--workspace", "--input-file") and index + 1 < len(args):
            key = "workspace" if token == "--workspace" else "input_file"
            options[key] = args[index + 1]
            index += 2
            continue
        if token.startswith("--workspace="):
            options["workspace"] = token.split("=", 1)[1]
            index += 1
            continue
        if token.startswith("--input-file="):
            options["input_file"] = token.split("=", 1)[1]
            index += 1
            continue
        raise ValueError("unknown argument")
    if not options["workspace"]:
        raise ValueError("workspace required")
    if not options["input_file"]:
        raise ValueError("input file required")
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
        raw_text = payload.get("text") if isinstance(payload, dict) else None
        result = redact_field(Path(options["workspace"]), raw_text)
    safe_print(json.dumps(result, ensure_ascii=False, sort_keys=True))
    return 0 if result.get("status") == "ok" else 1


if __name__ == "__main__":
    raise SystemExit(run_safely(main))
