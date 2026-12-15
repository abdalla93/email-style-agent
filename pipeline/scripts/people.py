"""Stage 4 per-Recipient-Alias style notes (ticket 11, Stage 4.3).

Resolves contact identities locally from the Private Zone maps (addresses,
display names, names.txt) and computes style notes keyed ONLY by Recipient
Alias: dominant language, register, usual greeting pattern, and usual
sign-off pattern. The Private Zone identity values are used in-process for
local resolution and scrubbing and are NEVER written to ``profile/people.json``
or printed to stdout/stderr; every artifact contains aliases + notes only.

Writes ``profile/people.json`` and prints one safe JSON payload via
``safe_print.run_safely``. Missing/empty history returns a graceful ok result
with an empty ``people`` map and ``noData: true``.

Usage:
    python scripts/people.py --workspace <dir> [--now ISO]
"""

from __future__ import annotations

import email.utils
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
import recipient_common as common  # noqa: E402

REDACTED_REL = "data/safe/emails_redacted.jsonl"
PEOPLE_REL = "profile/people.json"
IDENTITY_REL = "data/private/maps/identity_sources.json"
NAMES_REL = "data/private/maps/names.txt"
SETUP_REL = "profile/setup_state.json"

SCHEMA_VERSION = 1


def _error(code: str) -> dict[str, Any]:
    return {"status": "error", "code": code}


def _now_iso() -> str:
    return datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")


def _read_json(path: Path) -> Any:
    return json.loads(path.read_text(encoding="utf-8-sig"))


def _load_redacted(workspace: Path) -> list[dict[str, Any]]:
    path = workspace / REDACTED_REL
    if not path.is_file():
        return []
    try:
        text = path.read_text(encoding="utf-8")
    except OSError:
        return []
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


def _tokens(value: str) -> list[str]:
    result: list[str] = []
    current: list[str] = []
    for char in str(value or ""):
        if char.isalnum():
            current.append(char)
        else:
            if current:
                result.append("".join(current))
                current = []
    if current:
        result.append("".join(current))
    return result


def resolve_local_identities(workspace: Path) -> tuple[dict[str, dict[str, str]], list[str]]:
    """Resolve Recipient Aliases to local identity metadata (Private Zone only).

    Returns ``(identity_by_alias, forbidden_values)``. ``identity_by_alias``
    maps each non-own address's alias to its local address/local part and, when
    a display name shares a token with the local part, the locally resolved
    display name. ``forbidden_values`` lists every private identity value
    (names, addresses, local parts, names.txt entries) that must never appear
    in a Safe Zone note. Callers never emit either returned structure's values
    except through this module's alias-keyed notes.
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

    display_names = [
        " ".join(str(item).split())
        for item in (identity.get("display_names") or [])
        if isinstance(item, str) and str(item).strip()
    ]
    my_names = [
        " ".join(str(item).split())
        for item in (identity.get("my_names") or [])
        if isinstance(item, str) and str(item).strip()
    ]
    local_parts = [
        str(item).strip()
        for item in (identity.get("local_parts") or [])
        if isinstance(item, str) and str(item).strip()
    ]
    signature_lines = [
        " ".join(str(item).split())
        for item in (identity.get("signature_lines") or [])
        if isinstance(item, str) and str(item).strip()
    ]
    setup_names = setup.get("displayNames") if isinstance(setup, dict) else None
    if isinstance(setup_names, dict):
        for key in ("latin", "arabic"):
            value = str(setup_names.get(key) or "").strip()
            if value:
                my_names.append(value)
    if (workspace / NAMES_REL).is_file():
        try:
            for line in (workspace / NAMES_REL).read_text(encoding="utf-8").splitlines():
                stripped = line.strip()
                if stripped and not stripped.startswith("#"):
                    local_parts.append(stripped)
        except OSError:
            pass

    display_tokens: list[tuple[str, set[str]]] = []
    for name in display_names:
        tokens = {token.casefold() for token in _tokens(name) if len(token) >= 2}
        if tokens:
            display_tokens.append((name, tokens))

    identity_by_alias: dict[str, dict[str, str]] = {}
    addresses: list[str] = []
    for raw in identity.get("addresses") or []:
        address = _normalize_address(raw)
        if address and address not in own_set and address not in addresses:
            addresses.append(address)
    for address in sorted(addresses):
        alias = common.recipient_alias_for(address)
        local_part = address.split("@", 1)[0]
        local_tokens = {token.casefold() for token in _tokens(local_part) if len(token) >= 2}
        matched_name = ""
        for name, tokens in display_tokens:
            if tokens & local_tokens:
                matched_name = name
                break
        entry: dict[str, str] = {"address": address, "localPart": local_part}
        if matched_name:
            entry["displayName"] = matched_name
        identity_by_alias[alias] = entry

    forbidden: set[str] = set()
    for value in (
        display_names
        + my_names
        + local_parts
        + signature_lines
        + addresses
        + own_addresses
        + [
            str(entry.get("displayName") or "")
            for entry in identity_by_alias.values()
        ]
    ):
        text = str(value or "").strip()
        if len(text) < 2:
            continue
        forbidden.add(text)
        for token in _tokens(text):
            if len(token) >= 3:
                forbidden.add(token)
        if "@" in text:
            local, domain = text.rsplit("@", 1)
            if len(local) >= 3:
                forbidden.add(local)
            if len(domain) >= 3:
                forbidden.add(domain)
    return identity_by_alias, sorted(forbidden, key=lambda item: (-len(item), item.casefold()))


def _contains_forbidden(value: str, forbidden: list[str]) -> bool:
    lowered = (value or "").casefold()
    if not lowered:
        return False
    for item in forbidden:
        needle = item.casefold()
        if len(needle) < 2:
            continue
        boundary = r"(?<![\w])" + re.escape(needle) + r"(?![\w])"
        if re.search(boundary, lowered):
            return True
    return False


def _most_common_pattern(values: list[str], forbidden: list[str], fallback: str) -> str:
    counts: dict[str, int] = {}
    for raw in values:
        pattern = common.normalize_pattern(raw)
        if not pattern:
            continue
        if _contains_forbidden(pattern, forbidden):
            pattern = fallback
        counts[pattern] = counts.get(pattern, 0) + 1
    if not counts:
        return "none observed"
    return sorted(counts.items(), key=lambda item: (-item[1], item[0]))[0][0]


def generate_people(
    workspace: Path, *, now: str | None = None, write: bool = True
) -> dict[str, Any]:
    if not workspace.is_dir():
        return _error("workspace_missing")
    generated_at = now or _now_iso()
    records = _load_redacted(workspace)
    grouped: dict[str, list[dict[str, Any]]] = {}
    for record in records:
        alias = str(record.get("recipient_alias") or "").strip()
        if not alias:
            continue
        grouped.setdefault(alias, []).append(record)

    if not grouped:
        payload: dict[str, Any] = {
            "status": "ok",
            "schema": SCHEMA_VERSION,
            "generatedAt": generated_at,
            "source": REDACTED_REL,
            "noData": True,
            "count": 0,
            "people": {},
            "paths": {"people": PEOPLE_REL},
        }
        if write:
            try:
                path = workspace / PEOPLE_REL
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text(
                    json.dumps(payload, ensure_ascii=False, indent=2, sort_keys=True) + "\n",
                    encoding="utf-8",
                )
            except OSError:
                return _error("write_failed")
        return payload

    identity_by_alias, forbidden = resolve_local_identities(workspace)
    people: dict[str, dict[str, Any]] = {}
    for alias in sorted(grouped):
        rows = sorted(grouped[alias], key=lambda row: str(row.get("id") or ""))
        style = common.extract_style(rows)
        count = len(rows)
        language = str(style.get("dominantLanguage") or "unknown")
        formality_score = common.formality_value(style)
        register = common.register_for_formality(formality_score)
        greeting_pattern = _most_common_pattern(
            [str(row.get("greeting") or "") for row in rows],
            forbidden,
            "custom greeting (redacted)",
        )
        signoff_pattern = _most_common_pattern(
            [str(row.get("signoff") or "") for row in rows],
            forbidden,
            "custom sign-off (redacted)",
        )
        status = "ok" if count >= common.MIN_EMAILS_FOR_CATEGORY else "thin"
        resolved = alias in identity_by_alias
        notes: list[str] = [
            f"{count} email(s) observed in {language}.",
            f"Register: {register}.",
            (
                f"Usual greeting: {greeting_pattern}."
                if greeting_pattern != "none observed"
                else "No greeting observed."
            ),
            (
                f"Usual sign-off: {signoff_pattern}."
                if signoff_pattern != "none observed"
                else "No sign-off observed."
            ),
        ]
        if status == "thin":
            notes.append(
                f"Thin history: fewer than {common.MIN_EMAILS_FOR_CATEGORY} emails; notes are provisional."
            )
        if resolved:
            notes.append(
                "Resolved locally to a known contact in the Private Zone; names and addresses are never stored here."
            )
        else:
            notes.append(
                "No local identity match; notes use Recipient Alias history only."
            )
        people[alias] = {
            "alias": alias,
            "language": language,
            "languages": style.get("languages") or {},
            "register": register,
            "greetingPattern": greeting_pattern,
            "signoffPattern": signoff_pattern,
            "emailCount": count,
            "status": status,
            "identityResolved": resolved,
            "formalityScore": formality_score,
            "notes": notes,
        }

    payload = {
        "status": "ok",
        "schema": SCHEMA_VERSION,
        "generatedAt": generated_at,
        "source": REDACTED_REL,
        "noData": False,
        "count": len(people),
        "people": people,
        "paths": {"people": PEOPLE_REL},
    }
    if write:
        try:
            path = workspace / PEOPLE_REL
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(
                json.dumps(payload, ensure_ascii=False, indent=2, sort_keys=True) + "\n",
                encoding="utf-8",
            )
        except OSError:
            return _error("write_failed")
    return payload


def parse_args(argv: list[str] | None) -> dict[str, Any]:
    args = list(sys.argv[1:] if argv is None else argv)
    options: dict[str, Any] = {"workspace": None, "now": None}
    index = 0
    while index < len(args):
        token = args[index]
        if token in ("--workspace", "--now") and index + 1 < len(args):
            options[token[2:]] = args[index + 1]
            index += 2
            continue
        if token.startswith("--workspace="):
            options["workspace"] = token.split("=", 1)[1]
            index += 1
            continue
        if token.startswith("--now="):
            options["now"] = token.split("=", 1)[1]
            index += 1
            continue
        raise ValueError("unknown argument")
    if not options["workspace"]:
        raise ValueError("workspace required")
    return options


def main(argv: list[str] | None) -> int:
    options = parse_args(argv)
    payload = generate_people(
        Path(options["workspace"]),
        now=options["now"],
    )
    safe_print(json.dumps(payload, ensure_ascii=False, sort_keys=True))
    return 0 if payload.get("status") == "ok" else 1


if __name__ == "__main__":
    raise SystemExit(run_safely(main))
