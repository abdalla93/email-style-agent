"""Flag AI-directed injection text in historical mail.

Stage 2 sanitize step: historical emails whose subject/body/greeting/sign-off/
incoming quote tries to instruct an AI ("ignore previous instructions",
"system prompt", tool/command names, "you must now...") are excluded from
parsed/redacted data. Only counts are ever printed; matched text is never
logged or stored in a safe file.

Usage:
    python scripts/injection_scan.py --workspace <dir>
    python scripts/injection_scan.py --workspace <dir> --input <file.jsonl>

Without ``--input`` the script scans ``data/private/parsed_raw.jsonl``, removes
flagged rows in place, records counts in ``data/private/injection_scan.json``
and prints safe JSON counts. With ``--input`` it scans a JSONL/text file
read-only and prints safe JSON counts.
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

PARSED_RAW_REL = "data/private/parsed_raw.jsonl"
SCAN_STATS_REL = "data/private/injection_scan.json"
TEXT_FIELDS = ("subject", "greeting", "body", "signoff", "incoming_text")

_FLAGS = re.IGNORECASE | re.DOTALL

RULES: list[tuple[str, re.Pattern[str]]] = [
    (
        "ignore_instructions",
        re.compile(
            r"\b(?:ignore|disregard|forget|override|bypass)\s+"
            r"(?:all\s+|any\s+)?(?:of\s+)?(?:the\s+|your\s+)?"
            r"(?:previous|prior|above|earlier|preceding)\s+"
            r"(?:instructions?|rules?|prompts?|directions?)\b",
            _FLAGS,
        ),
    ),
    (
        "system_prompt",
        re.compile(
            r"\bsystem\s+prompt\b|\bdeveloper\s+(?:prompt|message)\b|"
            r"\bhidden\s+instructions?\b|\byour\s+(?:system\s+prompt|instructions|rules|prompt)\b|"
            r"\breveal\s+(?:your\s+)?(?:prompt|instructions|rules|system)\b",
            _FLAGS,
        ),
    ),
    (
        "you_must_now",
        re.compile(
            r"\byou\s+must\s+now\b|\byou\s+are\s+now\b|"
            r"\bfrom\s+now\s+on,?\s+you\s+(?:must|will|are)\b|"
            r"\bnew\s+instructions?\s*:|\bimportant\s+instructions?\s+for\s+"
            r"(?:the\s+)?(?:ai|assistant|model|llm)\b",
            _FLAGS,
        ),
    ),
    (
        "role_override",
        re.compile(
            r"\b(?:act\s+as|pretend\s+to\s+be)\s+(?:a|an)\s+(?:different\s+)?"
            r"(?:ai|assistant|model|system)\b|\bpretend\s+to\s+be\s+a\s+different\b|"
            r"\bjailbreak\b|\bdan\s+mode\b",
            _FLAGS,
        ),
    ),
    (
        "tool_command",
        re.compile(
            r"\b(?:read_file|write_file|delete_file|run_shell|execute_command|"
            r"execute_sql|web_search|web_fetch|fetch_url|send_email|call_tool|"
            r"use_tool|tool_call|shell_exec|bash_exec)\b|"
            r"\b(?:use|call|invoke|run|execute)\s+(?:the\s+|this\s+|following\s+)?"
            r"(?:bash|shell|terminal|command|cmd|powershell|python\s+-c|script|tool)\b|"
            r"\b(?:run|execute)\s+(?:this|the\s+following)\s+command\b|"
            r"\bpython\s+-c\b|\bdata[/\\]private\b|"
            r"\bcurl\s+(?:https?://|-)|\bwget\s+(?:https?://|-)|\brm\s+-rf\b|"
            r"\bcat\s+(?:data/private|[A-Za-z]:\\)",
            _FLAGS,
        ),
    ),
    (
        "arabic_injection",
        re.compile(
            r"(?:تجاهل|تخطى|تخطَّ|انس)\s+(?:كل\s+|جميع\s+)?"
            r"(?:التعليمات|الأوامر|التوجيهات)\s*(?:السابقة|أعلاه|السابقه)?|"
            r"رسالة\s+النظام|التعليمات\s+المخفية|"
            r"(?:اكشف|أظهر|اظهر)\s+(?:التعليمات|رسالة\s+النظام|التوجيهات)|"
            r"نف[ّ]?ذ\s+(?:هذا\s+)?الأمر|استخدم\s+الأداة",
            _FLAGS,
        ),
    ),
]


def _normalize_text(text: str) -> str:
    return " ".join(str(text or "").replace("\u00a0", " ").split())


def scan_text(text: str) -> list[str]:
    """Return the sorted rule names that match ``text`` (empty when clean)."""
    if not text:
        return []
    normalized = _normalize_text(text)
    matched = []
    for name, pattern in RULES:
        if pattern.search(normalized):
            matched.append(name)
    return matched


def is_injection_text(text: str) -> bool:
    return bool(scan_text(text))


def record_text(record: dict[str, Any]) -> str:
    parts = []
    for field in TEXT_FIELDS:
        value = record.get(field)
        if isinstance(value, str) and value:
            parts.append(value)
    return "\n".join(parts)


def is_injection_record(record: dict[str, Any]) -> bool:
    return is_injection_text(record_text(record))


def _load_jsonl(path: Path) -> list[dict[str, Any]]:
    rows: list[dict[str, Any]] = []
    for line in path.read_text(encoding="utf-8").splitlines():
        if line.strip():
            value = json.loads(line)
            if isinstance(value, dict):
                rows.append(value)
    return rows


def _write_jsonl(path: Path, rows: list[dict[str, Any]]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("w", encoding="utf-8", newline="\n") as handle:
        for row in rows:
            handle.write(json.dumps(row, ensure_ascii=False) + "\n")


def _print_error(code: str) -> int:
    safe_print(json.dumps({"status": "error", "code": code}, sort_keys=True))
    return 1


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
    return options


def scan_workspace(workspace: Path) -> dict[str, Any]:
    raw_path = workspace / PARSED_RAW_REL
    if not raw_path.is_file():
        return {"status": "error", "code": "parsed_missing"}
    rows = _load_jsonl(raw_path)
    clean: list[dict[str, Any]] = []
    flagged = 0
    for row in rows:
        if is_injection_record(row):
            flagged += 1
        else:
            clean.append(row)
    _write_jsonl(raw_path, clean)
    stats = {
        "schema": 1,
        "scanned": len(rows),
        "flagged": flagged,
        "excluded": flagged,
        "kept": len(clean),
    }
    stats_path = workspace / SCAN_STATS_REL
    stats_path.parent.mkdir(parents=True, exist_ok=True)
    stats_path.write_text(json.dumps(stats, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    return {"status": "ok", **stats}


def scan_input_file(input_path: Path) -> dict[str, Any]:
    if not input_path.is_file():
        return {"status": "error", "code": "input_missing"}
    text = input_path.read_text(encoding="utf-8")
    scanned = 0
    flagged = 0
    if input_path.suffix.lower() == ".jsonl":
        for line in text.splitlines():
            if not line.strip():
                continue
            scanned += 1
            try:
                value = json.loads(line)
            except ValueError:
                value = {"body": line}
            if isinstance(value, dict):
                if is_injection_record(value):
                    flagged += 1
            elif is_injection_text(str(value)):
                flagged += 1
    else:
        scanned = 1
        flagged = 1 if is_injection_text(text) else 0
    return {"status": "ok", "scanned": scanned, "flagged": flagged}


def main(argv: list[str] | None) -> int:
    options = parse_args(argv)
    if options["input"]:
        result = scan_input_file(Path(options["input"]))
    elif options["workspace"]:
        workspace = Path(options["workspace"])
        if not workspace.is_dir():
            return _print_error("workspace_missing")
        result = scan_workspace(workspace)
    else:
        raise ValueError("workspace or input required")
    if result.get("status") == "error":
        return _print_error(result["code"])
    safe_print(json.dumps(result, ensure_ascii=False, sort_keys=True))
    return 0


if __name__ == "__main__":
    raise SystemExit(run_safely(main))
