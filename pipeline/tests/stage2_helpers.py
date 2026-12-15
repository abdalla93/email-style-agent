"""Shared helpers for synthetic Stage 2 pipeline tests.

All data written by these helpers is synthetic test data. No real mail,
addresses, names, or credentials are used.
"""

from __future__ import annotations

import json
import os
import shutil
import subprocess
import sys
from pathlib import Path
from typing import Iterable

PIPELINE_ROOT = Path(__file__).resolve().parent.parent
SCRIPTS_DIR = PIPELINE_ROOT / "scripts"
FIXTURES_DIR = Path(__file__).resolve().parent / "fixtures"
STAGE2_FIXTURES_DIR = FIXTURES_DIR / "stage2"

if str(SCRIPTS_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPTS_DIR))

DEFAULT_DISPLAY_NAMES = {"latin": "Mira Hanna", "arabic": "ميرا حنا"}
DEFAULT_ADDRESSES = ["mira@example.com", "mira.ar@example.org"]


def utf8_env() -> dict[str, str]:
    env = os.environ.copy()
    env["PYTHONUTF8"] = "1"
    env["PYTHONIOENCODING"] = "utf-8"
    env["PYTHONDONTWRITEBYTECODE"] = "1"
    return env


def make_workspace(
    root: Path,
    *,
    display_names: dict[str, str] | None = None,
    addresses: list[str] | None = None,
    create_setup: bool = True,
) -> Path:
    workspace = root / "Workspace"
    for relative in [
        "data/private/raw",
        "data/private/eml",
        "data/private/maps",
        "data/private/inbox",
        "data/private/restored",
        "data/private/review",
        "data/private/edits",
        "data/safe",
        "profile",
        "drafts",
        "feedback",
        "tests",
        "prompts",
    ]:
        (workspace / relative).mkdir(parents=True, exist_ok=True)
    if create_setup:
        state = {
            "stage": "complete",
            "status": "completed",
            "timestamp": "2026-12-15T09:00:00Z",
            "workspacePath": str(workspace),
            "displayNames": display_names or DEFAULT_DISPLAY_NAMES,
            "addresses": DEFAULT_ADDRESSES if addresses is None else addresses,
            "syncOverride": False,
            "syncRoot": None,
        }
        (workspace / "profile" / "setup_state.json").write_text(
            json.dumps(state, ensure_ascii=False), encoding="utf-8"
        )
    return workspace


def copy_stage2_fixtures(
    workspace: Path,
    *,
    source_id: str = "src_outlook_0001",
    names: Iterable[str] | None = None,
) -> list[Path]:
    eml_dir = workspace / "data" / "private" / "eml" / source_id
    eml_dir.mkdir(parents=True, exist_ok=True)
    wanted = sorted(p.name for p in STAGE2_FIXTURES_DIR.glob("*.eml"))
    if names is not None:
        wanted = [name for name in wanted if name in set(names)]
    written: list[Path] = []
    for index, name in enumerate(wanted, start=1):
        destination = eml_dir / f"msg-{index:04d}.eml"
        shutil.copyfile(STAGE2_FIXTURES_DIR / name, destination)
        written.append(destination)
    return written


def write_eml(
    workspace: Path,
    filename: str,
    content: str | bytes,
    *,
    source_id: str = "src_outlook_0001",
) -> Path:
    eml_dir = workspace / "data" / "private" / "eml" / source_id
    eml_dir.mkdir(parents=True, exist_ok=True)
    path = eml_dir / filename
    if isinstance(content, bytes):
        path.write_bytes(content)
    else:
        path.write_text(content, encoding="utf-8", newline="\n")
    return path


def run_script(
    script_name: str,
    *args: str,
    timeout: int = 120,
) -> subprocess.CompletedProcess[str]:
    script = SCRIPTS_DIR / script_name
    return subprocess.run(
        [sys.executable, str(script), *args],
        capture_output=True,
        text=True,
        encoding="utf-8",
        env=utf8_env(),
        timeout=timeout,
    )


def parse_json_output(result: subprocess.CompletedProcess[str]) -> dict:
    lines = [line for line in result.stdout.splitlines() if line.strip()]
    if not lines:
        raise AssertionError(
            f"expected JSON output; stdout={result.stdout!r} stderr={result.stderr!r}"
        )
    return json.loads(lines[-1])


def read_jsonl(path: Path) -> list[dict]:
    if not path.is_file():
        return []
    rows = []
    for line in path.read_text(encoding="utf-8").splitlines():
        if line.strip():
            rows.append(json.loads(line))
    return rows


def write_jsonl(path: Path, rows: Iterable[dict]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("w", encoding="utf-8", newline="\n") as handle:
        for row in rows:
            handle.write(json.dumps(row, ensure_ascii=False) + "\n")


def make_parsed_record(
    body: str,
    *,
    record_id: str = "em_test0001",
    thread_id: str = "thr_test0001",
    date: str = "2026-01-05T09:30:00+00:00",
    language: str = "en",
    subject: str = "Synthetic subject",
    greeting: str = "",
    signoff: str = "",
    is_reply: bool = False,
    incoming_text: str = "",
    to_count: int = 1,
    cc_count: int = 0,
    source_id: str = "src_outlook_0001",
    recipient_alias: str = "rcpt_test0001",
) -> dict:
    return {
        "id": record_id,
        "thread_id": thread_id,
        "date": date,
        "language": language,
        "to_count": to_count,
        "cc_count": cc_count,
        "subject": subject,
        "greeting": greeting,
        "body": body,
        "signoff": signoff,
        "is_reply": is_reply,
        "incoming_text": incoming_text,
        "length_words": len(body.split()),
        "recipient_alias": recipient_alias,
        "source_id": source_id,
    }


def write_parsed_raw(workspace: Path, records: list[dict]) -> Path:
    path = workspace / "data" / "private" / "parsed_raw.jsonl"
    write_jsonl(path, records)
    return path


def write_identity_sources(
    workspace: Path,
    *,
    my_names: list[str] | None = None,
    display_names: list[str] | None = None,
    local_parts: list[str] | None = None,
    signature_lines: list[str] | None = None,
    domains: list[str] | None = None,
    own_addresses: list[str] | None = None,
) -> Path:
    path = workspace / "data" / "private" / "maps" / "identity_sources.json"
    path.parent.mkdir(parents=True, exist_ok=True)
    payload = {
        "my_names": my_names or [],
        "display_names": display_names or [],
        "local_parts": local_parts or [],
        "signature_lines": signature_lines or [],
        "domains": domains or [],
        "own_addresses": own_addresses or ["mira@example.com", "mira.ar@example.org"],
    }
    path.write_text(json.dumps(payload, ensure_ascii=False, indent=2), encoding="utf-8")
    return path


def make_iban(country: str, bban: str) -> str:
    rearranged = bban + country + "00"
    digits = "".join(
        str(ord(char) - 55) if char.isalpha() else char for char in rearranged.upper()
    )
    remainder = int(digits) % 97
    check = 98 - remainder
    return f"{country.upper()}{check:02d}{bban}"


def luhn_valid(number: str) -> bool:
    digits = [int(char) for char in number if char.isdigit()]
    total = 0
    for index, digit in enumerate(reversed(digits)):
        if index % 2 == 1:
            digit *= 2
            if digit > 9:
                digit -= 9
        total += digit
    return total % 10 == 0 and bool(digits)
