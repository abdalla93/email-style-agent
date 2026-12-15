"""Stage 3 hybrid index builder (Safe Zone only).

Builds ``data/safe/index.sqlite`` from the Safe Zone redacted datasets
(``emails_redacted.jsonl`` and ``holdout_redacted.jsonl``):

- metadata columns ``id, lang, type, recipient_category, recipient_alias,
  tone, date, source, weight, thread_id, is_holdout, source_id`` (newer
  analysis columns stay NULL until later tickets fill them);
- FTS5/BM25 over a search-normalized column (Arabic diacritics/tatweel
  stripped, أإآ→ا, ى→ي, ة→ه);
- L2-normalized float32 embeddings as BLOBs, with the embedder/model id and
  dimensions stored in the ``meta`` table and ``data/safe/stats/index_meta.json``.

Holdout rows are stored with ``is_holdout = 1`` but retrieval always excludes
them. Private Zone files are never read. The index builder never downloads a
model: it only loads verified cache files prepared after explicit approval, or
the deterministic fake embedder in tests, or builds keyword-only.

Usage:
    python scripts/build_index.py --workspace <dir> --embedder fake|real|keyword-only
        [--model <catalog id>] [--cache-dir <dir>] [--now <ISO>] [--progress]
"""

from __future__ import annotations

import json
import os
import re
import sqlite3
import sys
from collections import Counter
from datetime import datetime, timezone
from pathlib import Path
from typing import Any, Callable, Iterable

import numpy as np

SCRIPTS_DIR = Path(__file__).resolve().parent
if str(SCRIPTS_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPTS_DIR))

from safe_print import run_safely, safe_print  # noqa: E402
import embedding_models as models_lib  # noqa: E402
import hybrid_common as common_lib  # noqa: E402
from hybrid_common import (  # noqa: E402,F401 - re-exported for tests/tools
    normalize_arabic_search,
    passage_text,
    search_text_for,
)

INDEX_REL = "data/safe/index.sqlite"
META_REL = "data/safe/stats/index_meta.json"
LEARNING_REL = "data/safe/emails_redacted.jsonl"
APPROVED_DRAFTS_REL = "data/safe/approved_drafts.jsonl"
HOLDOUT_REL = "data/safe/holdout_redacted.jsonl"
RECIPIENTS_STATE_REL = "profile/recipients_state.json"
EMAIL_TYPES_STATE_REL = "profile/email_types_state.json"
SCHEMA_VERSION = 1
EMBED_BATCH_SIZE = 16

ProgressCallback = Callable[[dict[str, Any]], None]

_SCHEMA_SQL = """
CREATE TABLE meta (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
CREATE TABLE emails (
    rowid INTEGER PRIMARY KEY,
    id TEXT NOT NULL UNIQUE,
    lang TEXT NOT NULL,
    type TEXT,
    recipient_category TEXT,
    recipient_alias TEXT,
    tone TEXT,
    date TEXT,
    source TEXT NOT NULL DEFAULT 'email',
    weight REAL NOT NULL DEFAULT 1.0,
    thread_id TEXT,
    is_holdout INTEGER NOT NULL DEFAULT 0,
    source_id TEXT,
    subject TEXT NOT NULL DEFAULT '',
    greeting TEXT NOT NULL DEFAULT '',
    body TEXT NOT NULL DEFAULT '',
    signoff TEXT NOT NULL DEFAULT '',
    incoming_text TEXT NOT NULL DEFAULT '',
    search_text TEXT NOT NULL,
    embedding BLOB,
    embedding_dim INTEGER
);
CREATE VIRTUAL TABLE emails_fts USING fts5(search_text, tokenize='unicode61');
"""


def _error(code: str, **extra: Any) -> dict[str, Any]:
    payload: dict[str, Any] = {"status": "error", "code": code}
    payload.update(extra)
    return payload


def _emit(progress: ProgressCallback | None, payload: dict[str, Any]) -> None:
    if progress is not None:
        event = {"status": "progress"}
        event.update(payload)
        progress(event)


def _optional_text(value: Any) -> str | None:
    if value is None:
        return None
    text = str(value).strip()
    return text or None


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


def _load_safe_rows(workspace: Path) -> tuple[list[tuple[dict[str, Any], int]], int]:
    """Load Safe Zone redacted rows only; never reads the Private Zone."""
    source_files = [
        (workspace / LEARNING_REL, 0),
        # Approved Drafts promoted by the Stage 8 Final action are Safe Zone
        # learning rows with source="approved_draft"; rebuilds preserve them.
        (workspace / APPROVED_DRAFTS_REL, 0),
        (workspace / HOLDOUT_REL, 1),
    ]
    seen: set[str] = set()
    rows: list[tuple[dict[str, Any], int]] = []
    skipped = 0
    for path, is_holdout in source_files:
        for record in _read_jsonl(path):
            record_id = str(record.get("id") or "").strip()
            if not record_id or record_id in seen:
                skipped += 1
                continue
            seen.add(record_id)
            rows.append((record, is_holdout))
    return rows, skipped


def _load_category_map(workspace: Path) -> dict[str, str]:
    """Read the canonical Recipient Category map from profile/recipients_state.json.

    The profile state is Safe Zone data (aliases + categories only). A missing
    or unreadable state file simply yields an empty map so rebuilds preserve any
    explicit recipient_category already on the redacted records.
    """
    path = workspace / RECIPIENTS_STATE_REL
    if not path.is_file():
        return {}
    try:
        state = json.loads(path.read_text(encoding="utf-8-sig"))
    except (OSError, ValueError):
        return {}
    if not isinstance(state, dict):
        return {}
    aliases = state.get("aliases")
    if not isinstance(aliases, dict):
        return {}
    mapping: dict[str, str] = {}
    for alias, entry in aliases.items():
        if not isinstance(alias, str) or not isinstance(entry, dict):
            continue
        category = entry.get("category")
        if isinstance(category, str) and category.strip():
            mapping[alias] = category.strip()
    return mapping


def _load_email_tags(workspace: Path) -> dict[str, dict[str, str | None]]:
    """Read canonical type/tone tags from profile/email_types_state.json.

    The state file is Safe Zone data (ids + type/tone tags only). Missing or
    unreadable state simply yields no overrides so existing callers/tests keep
    working with record-level fields.
    """
    path = workspace / EMAIL_TYPES_STATE_REL
    if not path.is_file():
        return {}
    try:
        state = json.loads(path.read_text(encoding="utf-8-sig"))
    except (OSError, ValueError):
        return {}
    if not isinstance(state, dict):
        return {}
    raw_tags = state.get("emailTags")
    if not isinstance(raw_tags, dict):
        return {}
    tags: dict[str, dict[str, str | None]] = {}
    for record_id, entry in raw_tags.items():
        if not isinstance(record_id, str) or not isinstance(entry, dict):
            continue
        tags[record_id] = {
            "type": _optional_text(entry.get("type")),
            "tone": _optional_text(entry.get("tone")),
        }
    return tags


def _normalize_record(
    record: dict[str, Any],
    is_holdout: int,
    category_map: dict[str, str] | None = None,
    email_tags: dict[str, dict[str, str | None]] | None = None,
) -> dict[str, Any]:
    lang = str(
        record.get("language") or record.get("lang") or "unknown"
    ).strip().lower() or "unknown"
    email_type = _optional_text(
        record.get("type") if "type" in record else record.get("email_type")
    )
    recipient_category = _optional_text(record.get("recipient_category"))
    recipient_alias = _optional_text(record.get("recipient_alias"))
    if category_map and recipient_alias and recipient_alias in category_map:
        recipient_category = category_map[recipient_alias]
    tone = _optional_text(record.get("tone"))
    record_id = str(record.get("id") or "").strip()
    tag = (email_tags or {}).get(record_id)
    if tag:
        if tag.get("type"):
            email_type = tag["type"]
        if tag.get("tone"):
            tone = tag["tone"]
    date = _optional_text(record.get("date"))
    source = _optional_text(record.get("source")) or "email"
    raw_weight = record.get("weight", 1.0)
    try:
        weight = float(raw_weight) if raw_weight is not None else 1.0
    except (TypeError, ValueError):
        weight = 1.0
    text_fields = {
        "subject": str(record.get("subject") or ""),
        "greeting": str(record.get("greeting") or ""),
        "body": str(record.get("body") or ""),
        "signoff": str(record.get("signoff") or ""),
        "incoming_text": str(record.get("incoming_text") or ""),
    }
    return {
        "id": str(record.get("id") or "").strip(),
        "lang": lang,
        "email_type": email_type,
        "recipient_category": recipient_category,
        "recipient_alias": recipient_alias,
        "tone": tone,
        "date": date,
        "source": source,
        "weight": weight,
        "thread_id": _optional_text(record.get("thread_id")),
        "is_holdout": 1 if is_holdout else 0,
        "source_id": _optional_text(record.get("source_id")),
        **text_fields,
        "search_text": search_text_for(text_fields),
        "passage": passage_text(text_fields),
    }


def _normalize_rows(matrix: np.ndarray) -> np.ndarray:
    array = np.asarray(matrix, dtype=np.float32)
    if array.ndim == 1:
        array = array.reshape(1, -1)
    norms = np.linalg.norm(array, axis=1, keepdims=True)
    safe = np.where(norms > 0, norms, 1.0)
    return (array / safe).astype(np.float32, copy=False)


def _embed_rows(
    rows: list[dict[str, Any]],
    embedder: Any,
    progress: ProgressCallback | None,
) -> np.ndarray | None:
    if embedder is None:
        return None
    dimensions = int(getattr(embedder, "dimensions", 0) or 0)
    if dimensions <= 0:
        raise ValueError("embedder dimensions must be positive")
    total = len(rows)
    chunks: list[np.ndarray] = []
    _emit(progress, {"stage": "embedding", "done": 0, "total": total})
    for start in range(0, total, EMBED_BATCH_SIZE):
        batch = rows[start : start + EMBED_BATCH_SIZE]
        vectors = np.asarray(
            embedder.embed_passages([row["passage"] for row in batch]),
            dtype=np.float32,
        )
        if vectors.ndim != 2 or vectors.shape[0] != len(batch) or vectors.shape[1] != dimensions:
            raise ValueError("embedding shape did not match embedder dimensions")
        if not np.all(np.isfinite(vectors)):
            raise ValueError("embedding contained non-finite values")
        chunks.append(_normalize_rows(vectors))
        done = min(start + len(batch), total)
        _emit(progress, {"stage": "embedding", "done": done, "total": total})
    if not chunks:
        return np.zeros((0, dimensions), dtype=np.float32)
    return np.vstack(chunks)


def _build_meta_payload(
    *,
    built_at: str,
    total: int,
    learning: int,
    holdout: int,
    embedding_rows: int,
    language_counts: dict[str, int],
    source_counts: dict[str, int],
    embedder_info: dict[str, Any],
    skipped: int,
    index_rel: str,
    meta_rel: str,
) -> dict[str, Any]:
    return {
        "schema": SCHEMA_VERSION,
        "builtAt": built_at,
        "index": index_rel,
        "indexMeta": meta_rel,
        "totalEmails": total,
        "learningEmails": learning,
        "holdoutEmails": holdout,
        "ftsRows": total,
        "embeddingRows": embedding_rows,
        "skipped": skipped,
        "languageCounts": language_counts,
        "sourceCounts": source_counts,
        "embedder": embedder_info,
    }


def build_index(
    workspace: Path,
    *,
    embedder: Any = None,
    keyword_only: bool = False,
    model_spec: dict[str, Any] | None = None,
    cache_dir: Path | str | None = None,
    now: Any = None,
    progress: ProgressCallback | None = None,
    write: bool = True,
) -> dict[str, Any]:
    """Build the hybrid index in-process and return a safe report dict."""
    if not workspace.is_dir():
        return _error("workspace_missing")

    raw_rows, skipped = _load_safe_rows(workspace)
    if not raw_rows:
        return _error("no_emails")

    now_dt = common_lib.parse_timestamp(now) or datetime.now(timezone.utc)
    built_at = now_dt.astimezone(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")

    category_map = _load_category_map(workspace)
    email_tags = _load_email_tags(workspace)
    rows = [
        _normalize_record(record, holdout, category_map, email_tags)
        for record, holdout in raw_rows
    ]
    learning_count = sum(1 for row in rows if row["is_holdout"] == 0)
    holdout_count = sum(1 for row in rows if row["is_holdout"] == 1)

    selected_embedder = embedder
    if selected_embedder is None and not keyword_only:
        spec = model_spec
        if spec is None:
            try:
                spec = models_lib.get_model_spec("primary")
            except Exception:  # noqa: BLE001
                return _error("invalid_model")
        if cache_dir is None or not models_lib.verify_model_files(
            spec, cache_dir, verify_hashes=True
        ):
            return _error("model_not_downloaded")
        try:
            selected_embedder = models_lib.RealEmbedder(spec, cache_dir)
        except Exception:  # noqa: BLE001
            return _error("embedding_failed")

    if selected_embedder is None:
        embedder_info = {
            "modelId": models_lib.KEYWORD_ONLY_MODEL_ID,
            "modelName": models_lib.KEYWORD_ONLY_MODEL_NAME,
            "dimensions": 0,
            "keywordOnly": True,
        }
    else:
        embedder_info = {
            "modelId": str(getattr(selected_embedder, "model_id", "")),
            "modelName": str(getattr(selected_embedder, "model_name", "")),
            "dimensions": int(getattr(selected_embedder, "dimensions", 0) or 0),
            "keywordOnly": False,
        }
        if not embedder_info["modelId"] or embedder_info["dimensions"] <= 0:
            return _error("invalid_embedder")

    _emit(
        progress,
        {
            "stage": "loading",
            "done": 0,
            "total": len(rows),
            "holdout": holdout_count,
        },
    )
    try:
        matrix = _embed_rows(rows, selected_embedder, progress)
    except Exception:  # noqa: BLE001 - safe code only
        return _error("embedding_failed")

    embedding_rows = 0
    if matrix is not None:
        embedding_rows = int(matrix.shape[0])
        if embedding_rows != len(rows):
            return _error("embedding_failed")

    language_counts = dict(sorted(Counter(row["lang"] for row in rows).items()))
    source_counts = dict(sorted(Counter(row["source"] for row in rows).items()))

    if not write:
        return {
            "status": "ok",
            "schema": SCHEMA_VERSION,
            "index": INDEX_REL,
            "indexMeta": META_REL,
            "builtAt": built_at,
            "totalEmails": len(rows),
            "learningEmails": learning_count,
            "holdoutEmails": holdout_count,
            "ftsRows": len(rows),
            "embeddingRows": embedding_rows,
            "skipped": skipped,
            "languageCounts": language_counts,
            "sourceCounts": source_counts,
            "embedder": embedder_info,
        }

    _emit(progress, {"stage": "writing", "done": 0, "total": len(rows)})
    index_path = workspace / INDEX_REL
    meta_path = workspace / META_REL
    temp_path = index_path.with_name(index_path.name + ".tmp")
    try:
        index_path.parent.mkdir(parents=True, exist_ok=True)
        meta_path.parent.mkdir(parents=True, exist_ok=True)
        temp_path.unlink(missing_ok=True)
        connection = sqlite3.connect(str(temp_path))
        try:
            connection.executescript(_SCHEMA_SQL)
            for rowid, row in enumerate(rows, start=1):
                embedding_blob: bytes | None = None
                embedding_dim: int | None = None
                if matrix is not None:
                    vector = np.asarray(matrix[rowid - 1], dtype="<f4")
                    embedding_blob = vector.tobytes()
                    embedding_dim = int(vector.shape[0])
                connection.execute(
                    """
                    INSERT INTO emails (
                        rowid, id, lang, "type", recipient_category,
                        recipient_alias, tone, date, source, weight, thread_id,
                        is_holdout, source_id, subject, greeting, body, signoff,
                        incoming_text, search_text, embedding, embedding_dim
                    ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
                    """,
                    (
                        rowid,
                        row["id"],
                        row["lang"],
                        row["email_type"],
                        row["recipient_category"],
                        row["recipient_alias"],
                        row["tone"],
                        row["date"],
                        row["source"],
                        row["weight"],
                        row["thread_id"],
                        row["is_holdout"],
                        row["source_id"],
                        row["subject"],
                        row["greeting"],
                        row["body"],
                        row["signoff"],
                        row["incoming_text"],
                        row["search_text"],
                        embedding_blob,
                        embedding_dim,
                    ),
                )
                connection.execute(
                    "INSERT INTO emails_fts (rowid, search_text) VALUES (?, ?)",
                    (rowid, row["search_text"]),
                )
            meta_payload = _build_meta_payload(
                built_at=built_at,
                total=len(rows),
                learning=learning_count,
                holdout=holdout_count,
                embedding_rows=embedding_rows,
                language_counts=language_counts,
                source_counts=source_counts,
                embedder_info=embedder_info,
                skipped=skipped,
                index_rel=INDEX_REL,
                meta_rel=META_REL,
            )
            meta_values = {
                "schema": str(SCHEMA_VERSION),
                "builtAt": built_at,
                "embedderModelId": embedder_info["modelId"],
                "embedderModelName": embedder_info["modelName"],
                "embedderDimensions": str(embedder_info["dimensions"]),
                "keywordOnly": "1" if embedder_info["keywordOnly"] else "0",
                "totalEmails": str(len(rows)),
                "learningEmails": str(learning_count),
                "holdoutEmails": str(holdout_count),
                "embeddingRows": str(embedding_rows),
            }
            connection.executemany(
                "INSERT INTO meta (key, value) VALUES (?, ?)",
                sorted(meta_values.items()),
            )
            connection.commit()
        finally:
            connection.close()
        os.replace(temp_path, index_path)
        meta_path.write_text(
            json.dumps(meta_payload, ensure_ascii=False, indent=2, sort_keys=True) + "\n",
            encoding="utf-8",
        )
    except OSError:
        try:
            temp_path.unlink(missing_ok=True)
        except OSError:
            pass
        return _error("write_failed")
    except sqlite3.Error:
        try:
            temp_path.unlink(missing_ok=True)
        except OSError:
            pass
        return _error("write_failed")

    _emit(progress, {"stage": "writing", "done": len(rows), "total": len(rows)})
    return {
        "status": "ok",
        "schema": SCHEMA_VERSION,
        "index": INDEX_REL,
        "indexMeta": META_REL,
        "builtAt": built_at,
        "totalEmails": len(rows),
        "learningEmails": learning_count,
        "holdoutEmails": holdout_count,
        "ftsRows": len(rows),
        "embeddingRows": embedding_rows,
        "skipped": skipped,
        "languageCounts": language_counts,
        "sourceCounts": source_counts,
        "embedder": embedder_info,
    }


def parse_args(argv: list[str] | None) -> dict[str, Any]:
    args = list(sys.argv[1:] if argv is None else argv)
    options: dict[str, Any] = {
        "workspace": None,
        "embedder": "real",
        "model": None,
        "cache_dir": None,
        "now": None,
        "progress": False,
    }
    index = 0
    while index < len(args):
        token = args[index]
        if token in (
            "--workspace",
            "--embedder",
            "--model",
            "--cache-dir",
            "--now",
        ) and index + 1 < len(args):
            key = token[2:].replace("-", "_")
            options[key] = args[index + 1]
            index += 2
            continue
        if token == "--progress":
            options["progress"] = True
            index += 1
            continue
        matched = False
        for name, key in (
            ("--workspace=", "workspace"),
            ("--embedder=", "embedder"),
            ("--model=", "model"),
            ("--cache-dir=", "cache_dir"),
            ("--now=", "now"),
        ):
            if token.startswith(name):
                options[key] = token.split("=", 1)[1]
                index += 1
                matched = True
                break
        if matched:
            continue
        raise ValueError("unknown argument")
    if not options["workspace"]:
        raise ValueError("workspace required")
    if options["embedder"] not in ("real", "fake", "keyword-only"):
        raise ValueError("unknown embedder")
    return options


def main(argv: list[str] | None) -> int:
    options = parse_args(argv)
    workspace = Path(options["workspace"])
    progress = None
    if options["progress"]:
        def progress(event: dict[str, Any]) -> None:
            safe_print(json.dumps(event, ensure_ascii=False, sort_keys=True))

    mode = options["embedder"]
    result: dict[str, Any]
    if mode == "fake":
        result = build_index(
            workspace,
            embedder=models_lib.FakeEmbedder(),
            now=options["now"],
            progress=progress,
        )
    elif mode == "keyword-only":
        result = build_index(
            workspace,
            keyword_only=True,
            now=options["now"],
            progress=progress,
        )
    else:
        catalog = models_lib.load_catalog()
        model_id = options["model"] or catalog["primary"]["id"]
        spec = models_lib.get_model_spec_by_id(model_id, catalog)
        if spec is None:
            result = _error("invalid_model")
        else:
            result = build_index(
                workspace,
                model_spec=spec,
                cache_dir=options["cache_dir"],
                now=options["now"],
                progress=progress,
            )
    safe_print(json.dumps(result, ensure_ascii=False, sort_keys=True))
    return 0 if result.get("status") == "ok" else 1


if __name__ == "__main__":
    raise SystemExit(run_safely(main))
