"""Stage 3 hybrid retrieval (BM25 + vector) with deterministic RRF fusion.

Reads ``data/safe/index.sqlite`` (Safe Zone only), applies the hard language
filter, optional type/recipient filters, and always excludes holdout rows.
BM25 and vector ranks are fused with Reciprocal Rank Fusion (k=60), then
multiplied by a recency weight (half-life ~12 months) and the stored source
weight. Selection caps ``approved_draft`` at 40% of selected exemplars, stays
within the ~2,000-token context budget, and wraps every exemplar in
``<untrusted_email id="...">`` tags.

Usage:
    python scripts/retrieve.py --workspace <dir> --lang en
        [--type X] [--recipient Y] [--tone Z] [--query "..."] [--k 8]
        [--exclude-holdout] [--embedder real|fake|keyword-only]
        [--cache-dir <dir>] [--now <ISO>] [--token-budget 2000]
        [--half-life-days 365.25]
"""

from __future__ import annotations

import json
import math
import sqlite3
import sys
from datetime import datetime, timezone
from pathlib import Path
from typing import Any, Callable, Mapping

import numpy as np

SCRIPTS_DIR = Path(__file__).resolve().parent
if str(SCRIPTS_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPTS_DIR))

from safe_print import run_safely, safe_print  # noqa: E402
import embedding_models as models_lib  # noqa: E402
import hybrid_common as common_lib  # noqa: E402
from hybrid_common import (  # noqa: E402
    APPROVED_DRAFT_SOURCE,
    DEFAULT_HALF_LIFE_DAYS,
    DEFAULT_TOKEN_BUDGET,
    RRF_K,
    approved_cap_allows,
    estimate_tokens,
    normalize_arabic_search,
    parse_timestamp,
    recency_weight,
    rrf_fuse,
    search_tokens,
    wrap_exemplar,
)

INDEX_REL = "data/safe/index.sqlite"
SUPPORTED_LANGUAGES = ("en", "ar", "mixed")
MAX_FTS_QUERY_TOKENS = 32
MAX_K = 100

ProgressCallback = Callable[[dict[str, Any]], None]


def _error(code: str) -> dict[str, Any]:
    return {"status": "error", "code": code}


def _read_meta(connection: sqlite3.Connection) -> dict[str, str]:
    rows = connection.execute("SELECT key, value FROM meta").fetchall()
    return {str(row[0]): str(row[1]) for row in rows}


def _filter_clause(
    lang: str,
    email_type: str | None,
    recipient: str | None,
    tone: str | None = None,
) -> tuple[str, list[Any]]:
    clauses = ["is_holdout = 0", "lang = ?"]
    params: list[Any] = [lang]
    if email_type:
        clauses.append('"type" = ?')
        params.append(email_type)
    if recipient:
        clauses.append("(recipient_alias = ? OR recipient_category = ?)")
        params.extend([recipient, recipient])
    if tone:
        clauses.append("tone = ?")
        params.append(tone)
    return " AND ".join(clauses), params


def _empty_response(
    *,
    query: str,
    lang: str,
    email_type: str | None,
    recipient: str | None,
    tone: str | None = None,
    k: int,
    rrf_k: int,
    token_budget: int,
    half_life_days: float,
    embedder_meta: dict[str, Any],
    candidates: int,
    vector_used: bool,
    vector_skipped: str | None,
) -> dict[str, Any]:
    response: dict[str, Any] = {
        "status": "ok",
        "query": query,
        "filters": {"lang": lang, "type": email_type, "recipient": recipient, "tone": tone},
        "k": k,
        "excludeHoldout": True,
        "rrfK": rrf_k,
        "tokenBudget": token_budget,
        "halfLifeDays": half_life_days,
        "vectorUsed": vector_used,
        "embedder": embedder_meta,
        "counts": {
            "candidates": candidates,
            "bm25": 0,
            "vector": 0,
            "selected": 0,
        },
        "results": [],
        "context": "",
        "estimatedTokens": 0,
    }
    if vector_skipped:
        response["vectorSkipped"] = vector_skipped
    return response


def _resolve_embedder(
    *,
    meta_model_id: str,
    meta_dimensions: int,
    keyword_only_meta: bool,
    embedder: Any,
    force_keyword_only: bool,
    cache_dir: Path | str | None,
) -> tuple[Any | None, str | None, str | None]:
    """Return (embedder, modelId, skippedReason)."""
    if keyword_only_meta or meta_model_id == models_lib.KEYWORD_ONLY_MODEL_ID:
        return None, meta_model_id, "keyword_only_index"
    if force_keyword_only:
        return None, meta_model_id, "keyword_only_mode"
    if embedder is not None:
        if (
            str(getattr(embedder, "model_id", "")) != meta_model_id
            or int(getattr(embedder, "dimensions", 0) or 0) != meta_dimensions
        ):
            return None, meta_model_id, "model_mismatch"
        return embedder, meta_model_id, None
    spec = models_lib.get_model_spec_by_id(meta_model_id)
    if spec is None or cache_dir is None:
        return None, meta_model_id, "model_unavailable"
    if not models_lib.model_files_ready(spec, cache_dir):
        return None, meta_model_id, "model_unavailable"
    try:
        loaded = models_lib.RealEmbedder(spec, cache_dir)
    except Exception:  # noqa: BLE001 - keyword-only fallback stays usable
        return None, meta_model_id, "model_unavailable"
    return loaded, meta_model_id, None


def _vector_rank(
    rows: list[sqlite3.Row],
    embedder: Any,
    query: str,
    dimensions: int,
) -> tuple[list[str], list[str]]:
    candidates: list[tuple[str, np.ndarray]] = []
    for row in rows:
        blob = row["embedding"]
        if blob is None or row["embedding_dim"] != dimensions:
            continue
        if not isinstance(blob, (bytes, bytearray)) or len(blob) != dimensions * 4:
            continue
        vector = np.frombuffer(blob, dtype="<f4").astype(np.float32, copy=True)
        norm = float(np.linalg.norm(vector))
        if norm == 0 or not math.isfinite(norm):
            continue
        candidates.append((str(row["id"]), vector / norm))
    if not candidates:
        return [], []
    query_vector = np.asarray(embedder.embed_query(query), dtype=np.float32)
    if query_vector.shape != (dimensions,) or not np.all(np.isfinite(query_vector)):
        return [], []
    q_norm = float(np.linalg.norm(query_vector))
    if q_norm == 0:
        return [], []
    query_vector = query_vector / q_norm
    matrix = np.vstack([vector for _, vector in candidates])
    scores = matrix @ query_vector
    scored = [
        (candidate_id, float(score))
        for (candidate_id, _), score in zip(candidates, scores)
        if float(score) > 0.0
    ]
    scored.sort(key=lambda item: (-item[1], item[0]))
    return [item[0] for item in scored], [item[0] for item in scored]


def retrieve(
    workspace: Path,
    *,
    lang: str,
    query: str = "",
    email_type: str | None = None,
    recipient: str | None = None,
    tone: str | None = None,
    k: int = 8,
    exclude_holdout: bool = True,
    embedder: Any = None,
    keyword_only: bool = False,
    cache_dir: Path | str | None = None,
    now: Any = None,
    token_budget: int = DEFAULT_TOKEN_BUDGET,
    half_life_days: float = DEFAULT_HALF_LIFE_DAYS,
    rrf_k: int = RRF_K,
) -> dict[str, Any]:
    """Run hybrid retrieval in-process and return a safe response dict."""
    if not workspace.is_dir():
        return _error("workspace_missing")
    normalized_lang = str(lang or "").strip().lower()
    if normalized_lang not in SUPPORTED_LANGUAGES:
        return _error("invalid_language")
    try:
        k_value = int(k)
    except (TypeError, ValueError):
        return _error("invalid_k")
    if k_value < 1 or k_value > MAX_K:
        return _error("invalid_k")
    try:
        budget = int(token_budget)
    except (TypeError, ValueError):
        return _error("invalid_budget")
    if budget < 1:
        return _error("invalid_budget")
    try:
        half_life = float(half_life_days)
    except (TypeError, ValueError):
        return _error("invalid_half_life")
    if half_life <= 0:
        return _error("invalid_half_life")
    if int(rrf_k) <= 0:
        return _error("invalid_rrf_k")

    index_path = workspace / INDEX_REL
    if not index_path.is_file():
        return _error("index_missing")

    type_filter = str(email_type).strip() if email_type is not None else ""
    type_filter = type_filter or None
    recipient_filter = str(recipient).strip() if recipient is not None else ""
    recipient_filter = recipient_filter or None
    tone_filter = str(tone).strip().lower() if tone is not None else ""
    tone_filter = tone_filter or None
    query_text = "" if query is None else str(query)

    try:
        connection = sqlite3.connect(str(index_path))
        connection.row_factory = sqlite3.Row
    except sqlite3.Error:
        return _error("index_corrupt")
    try:
        try:
            meta_raw = _read_meta(connection)
        except sqlite3.Error:
            return _error("index_corrupt")
        meta_model_id = meta_raw.get("embedderModelId", "")
        try:
            meta_dimensions = int(meta_raw.get("embedderDimensions", "0"))
        except ValueError:
            meta_dimensions = 0
        keyword_only_meta = meta_raw.get("keywordOnly", "0") == "1"
        embedder_meta = {
            "modelId": meta_model_id,
            "modelName": meta_raw.get("embedderModelName", ""),
            "dimensions": meta_dimensions,
            "keywordOnly": keyword_only_meta,
        }
        where_sql, filter_params = _filter_clause(
            normalized_lang, type_filter, recipient_filter, tone_filter
        )
        try:
            candidate_rows = connection.execute(
                f"SELECT * FROM emails WHERE {where_sql} ORDER BY rowid ASC",
                filter_params,
            ).fetchall()
        except sqlite3.Error:
            return _error("index_corrupt")

        if not query_text.strip() or not candidate_rows:
            return _empty_response(
                query=query_text,
                lang=normalized_lang,
                email_type=type_filter,
                recipient=recipient_filter,
                tone=tone_filter,
                k=k_value,
                rrf_k=int(rrf_k),
                token_budget=budget,
                half_life_days=half_life,
                embedder_meta=embedder_meta,
                candidates=len(candidate_rows),
                vector_used=False,
                vector_skipped="empty_query" if not query_text.strip() else "no_candidates",
            )

        # --- BM25 keyword ranking (FTS5) ---
        normalized_query = normalize_arabic_search(query_text)
        tokens = search_tokens(normalized_query)[:MAX_FTS_QUERY_TOKENS]
        bm25_ids: list[str] = []
        bm25_ranks: dict[str, int] = {}
        if tokens:
            fts_query = " OR ".join(f'"{token}"' for token in tokens)
            try:
                fts_rows = connection.execute(
                    "SELECT e.id AS id, bm25(emails_fts) AS rank_score "
                    "FROM emails_fts JOIN emails AS e ON e.rowid = emails_fts.rowid "
                    f"WHERE emails_fts MATCH ? AND {where_sql} "
                    "ORDER BY rank_score ASC, e.id ASC",
                    [fts_query, *filter_params],
                ).fetchall()
            except sqlite3.Error:
                return _error("index_corrupt")
            for row in fts_rows:
                item_id = str(row["id"])
                if item_id not in bm25_ranks:
                    bm25_ranks[item_id] = len(bm25_ids) + 1
                    bm25_ids.append(item_id)
    finally:
        connection.close()

    # --- Vector ranking ---
    selected_embedder, _, vector_skipped = _resolve_embedder(
        meta_model_id=meta_model_id,
        meta_dimensions=meta_dimensions,
        keyword_only_meta=keyword_only_meta,
        embedder=embedder,
        force_keyword_only=keyword_only,
        cache_dir=cache_dir,
    )
    vector_ids: list[str] = []
    vector_ranks: dict[str, int] = {}
    vector_used = False
    if selected_embedder is not None and meta_dimensions > 0:
        try:
            vector_candidates, _ = _vector_rank(
                candidate_rows, selected_embedder, query_text, meta_dimensions
            )
        except Exception:  # noqa: BLE001 - fall back to BM25 only
            vector_candidates = []
            vector_skipped = "embedding_failed"
        if vector_candidates:
            vector_used = True
            vector_ids = vector_candidates
            vector_ranks = {
                item_id: index + 1 for index, item_id in enumerate(vector_ids)
            }
        elif vector_skipped is None:
            vector_skipped = "no_embeddings"
    elif vector_skipped is None:
        vector_skipped = "model_unavailable"

    # --- RRF fusion, recency + source weight, cap, token budget ---
    rrf_scores = rrf_fuse([bm25_ids, vector_ids], k=int(rrf_k))
    if not rrf_scores:
        return _empty_response(
            query=query_text,
            lang=normalized_lang,
            email_type=type_filter,
            recipient=recipient_filter,
            tone=tone_filter,
            k=k_value,
            rrf_k=int(rrf_k),
            token_budget=budget,
            half_life_days=half_life,
            embedder_meta=embedder_meta,
            candidates=len(candidate_rows),
            vector_used=vector_used,
            vector_skipped=vector_skipped,
        )

    now_dt = parse_timestamp(now) or datetime.now(timezone.utc)
    rows_by_id = {str(row["id"]): row for row in candidate_rows}
    enriched: dict[str, dict[str, Any]] = {}
    for item_id, rrf_score in rrf_scores.items():
        row = rows_by_id.get(item_id)
        if row is None:
            continue
        raw_weight = row["weight"]
        try:
            source_weight = float(raw_weight) if raw_weight is not None else 1.0
        except (TypeError, ValueError):
            source_weight = 1.0
        recency = recency_weight(row["date"], now_dt, half_life)
        enriched[item_id] = {
            "row": row,
            "rrfScore": float(rrf_score),
            "recencyWeight": float(recency),
            "sourceWeight": float(source_weight),
            "finalScore": float(rrf_score * recency * source_weight),
        }
    ordered_ids = sorted(
        enriched.keys(),
        key=lambda item_id: (-enriched[item_id]["finalScore"], item_id),
    )

    selected_ids: list[str] = []
    wrapped_by_id: dict[str, str] = {}
    used_tokens = 0
    approved_count = 0
    eligible = list(ordered_ids)
    while len(selected_ids) < k_value and eligible:
        deferred: list[str] = []
        progressed = False
        for item_id in eligible:
            if len(selected_ids) >= k_value:
                break
            row = enriched[item_id]["row"]
            is_approved = str(row["source"]) == APPROVED_DRAFT_SOURCE
            if is_approved and not approved_cap_allows(
                len(selected_ids), approved_count
            ):
                deferred.append(item_id)
                continue
            wrapped = wrap_exemplar(
                {
                    "id": row["id"],
                    "subject": row["subject"],
                    "greeting": row["greeting"],
                    "body": row["body"],
                    "signoff": row["signoff"],
                }
            )
            cost = estimate_tokens(wrapped)
            if selected_ids:
                cost += estimate_tokens("\n\n")
            if used_tokens + cost > budget:
                continue
            selected_ids.append(item_id)
            wrapped_by_id[item_id] = wrapped
            used_tokens += cost
            if is_approved:
                approved_count += 1
            progressed = True
        if not progressed:
            break
        eligible = deferred

    results: list[dict[str, Any]] = []
    for item_id in selected_ids:
        row = enriched[item_id]["row"]
        results.append(
            {
                "id": item_id,
                "lang": row["lang"],
                "type": row["type"],
                "recipientCategory": row["recipient_category"],
                "recipientAlias": row["recipient_alias"],
                "tone": row["tone"],
                "date": row["date"],
                "source": row["source"],
                "weight": enriched[item_id]["sourceWeight"],
                "threadId": row["thread_id"],
                "sourceId": row["source_id"],
                "isHoldout": bool(row["is_holdout"]),
                "bm25Rank": bm25_ranks.get(item_id),
                "vectorRank": vector_ranks.get(item_id),
                "rrfScore": enriched[item_id]["rrfScore"],
                "recencyWeight": enriched[item_id]["recencyWeight"],
                "sourceWeight": enriched[item_id]["sourceWeight"],
                "finalScore": enriched[item_id]["finalScore"],
                "subject": row["subject"],
                "greeting": row["greeting"],
                "body": row["body"],
                "signoff": row["signoff"],
                "wrapped": wrapped_by_id[item_id],
            }
        )
    context = "\n\n".join(wrapped_by_id[item_id] for item_id in selected_ids)
    response: dict[str, Any] = {
        "status": "ok",
        "query": query_text,
        "filters": {
            "lang": normalized_lang,
            "type": type_filter,
            "recipient": recipient_filter,
            "tone": tone_filter,
        },
        "k": k_value,
        "excludeHoldout": True,
        "rrfK": int(rrf_k),
        "tokenBudget": budget,
        "halfLifeDays": half_life,
        "vectorUsed": vector_used,
        "embedder": embedder_meta,
        "counts": {
            "candidates": len(candidate_rows),
            "bm25": len(bm25_ids),
            "vector": len(vector_ids),
            "selected": len(results),
        },
        "results": results,
        "context": context,
        "estimatedTokens": estimate_tokens(context),
    }
    if vector_skipped:
        response["vectorSkipped"] = vector_skipped
    return response


def parse_args(argv: list[str] | None) -> dict[str, Any]:
    args = list(sys.argv[1:] if argv is None else argv)
    options: dict[str, Any] = {
        "workspace": None,
        "lang": None,
        "type": None,
        "recipient": None,
        "tone": None,
        "query": "",
        "k": 8,
        "exclude_holdout": True,
        "embedder": "real",
        "cache_dir": None,
        "now": None,
        "token_budget": DEFAULT_TOKEN_BUDGET,
        "half_life_days": DEFAULT_HALF_LIFE_DAYS,
    }
    value_options = {
        "--workspace": "workspace",
        "--lang": "lang",
        "--type": "type",
        "--recipient": "recipient",
        "--tone": "tone",
        "--query": "query",
        "--k": "k",
        "--embedder": "embedder",
        "--cache-dir": "cache_dir",
        "--now": "now",
        "--token-budget": "token_budget",
        "--half-life-days": "half_life_days",
    }
    index = 0
    while index < len(args):
        token = args[index]
        if token == "--exclude-holdout":
            options["exclude_holdout"] = True
            index += 1
            continue
        if token in value_options and index + 1 < len(args):
            key = value_options[token]
            options[key] = args[index + 1]
            index += 2
            continue
        matched = False
        for prefix, key in value_options.items():
            if token.startswith(prefix + "="):
                options[key] = token.split("=", 1)[1]
                index += 1
                matched = True
                break
        if matched:
            continue
        raise ValueError("unknown argument")
    if not options["workspace"]:
        raise ValueError("workspace required")
    if not options["lang"]:
        raise ValueError("lang required")
    if options["embedder"] not in ("real", "fake", "keyword-only"):
        raise ValueError("unknown embedder")
    options["k"] = int(options["k"])
    options["token_budget"] = int(options["token_budget"])
    options["half_life_days"] = float(options["half_life_days"])
    return options


def main(argv: list[str] | None) -> int:
    options = parse_args(argv)
    mode = options["embedder"]
    embedder = None
    force_keyword_only = False
    if mode == "fake":
        embedder = models_lib.FakeEmbedder()
    elif mode == "keyword-only":
        force_keyword_only = True
    response = retrieve(
        Path(options["workspace"]),
        lang=options["lang"],
        query=options["query"],
        email_type=options["type"],
        recipient=options["recipient"],
        tone=options["tone"],
        k=options["k"],
        exclude_holdout=options["exclude_holdout"],
        embedder=embedder,
        keyword_only=force_keyword_only,
        cache_dir=options["cache_dir"],
        now=options["now"],
        token_budget=options["token_budget"],
        half_life_days=options["half_life_days"],
    )
    safe_print(json.dumps(response, ensure_ascii=False, sort_keys=True))
    return 0 if response.get("status") == "ok" else 1


if __name__ == "__main__":
    raise SystemExit(run_safely(main))
