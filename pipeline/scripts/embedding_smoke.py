"""One-time embedding model smoke test (manual, downloads models).

Not part of ``run_tests.py``: unit and contract tests always use the
deterministic fake embedder and never download models. Run this manually with
a model cache outside the repository, for example::

    pipeline/vendor/python/python.exe pipeline/scripts/embedding_smoke.py ^
        --cache-dir H:\\work\\email-target\\model-cache --compare

It downloads/verifies the primary custom ``intfloat/multilingual-e5-small``
int8 ONNX model (falling back to built-in MiniLM if needed), checks that the
model loads and embeds, and scores synthetic retrieval queries (English,
Arabic, mixed) with top-1 accuracy and MRR. With ``--compare`` it also
downloads the fallback MiniLM model and reports its scores for comparison.
"""

from __future__ import annotations

import json
import sys
from pathlib import Path
from typing import Any

import numpy as np

SCRIPTS_DIR = Path(__file__).resolve().parent
if str(SCRIPTS_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPTS_DIR))

from safe_print import run_safely, safe_print  # noqa: E402
import embedding_models as models_lib  # noqa: E402
from hybrid_common import passage_text  # noqa: E402

SAMPLE_EMAILS: list[dict[str, str]] = [
    {
        "id": "em_invoice_en",
        "language": "en",
        "subject": "Quarterly invoice for <ORG_1>",
        "greeting": "Dear <PERSON_1>,",
        "body": (
            "Please find attached the quarterly invoice for the client account. "
            "Payment is due within thirty days; let me know if you need a receipt."
        ),
        "signoff": "Best,\n<ME>",
    },
    {
        "id": "em_meeting_en",
        "language": "en",
        "subject": "Meeting next week",
        "greeting": "Hello <PERSON_1>,",
        "body": (
            "Can we schedule a short meeting next week to review the project "
            "timeline and agree on the next steps?"
        ),
        "signoff": "Thanks,\n<ME>",
    },
    {
        "id": "em_vacation_en",
        "language": "en",
        "subject": "Annual leave plans",
        "greeting": "Hi <PERSON_1>,",
        "body": (
            "I will be on annual leave for two weeks and away from email. "
            "Please contact the team if anything urgent comes up."
        ),
        "signoff": "Best,\n<ME>",
    },
    {
        "id": "em_invoice_ar",
        "language": "ar",
        "subject": "فاتورة الربع السنوي",
        "greeting": "تحية طيبة <PERSON_1>،",
        "body": (
            "مرفق لكم فاتورة الربع السنوي لحساب العميل. يرجى سداد المبلغ خلال "
            "ثلاثين يوما وإبلاغنا في حال الحاجة إلى إيصال."
        ),
        "signoff": "مع التحية،\n<ME>",
    },
    {
        "id": "em_meeting_ar",
        "language": "ar",
        "subject": "موعد اجتماع الأسبوع القادم",
        "greeting": "مرحبا <PERSON_1>،",
        "body": (
            "هل يمكن تحديد موعد اجتماع قصير الأسبوع القادم لمراجعة الجدول "
            "الزمني للمشروع والاتفاق على الخطوات القادمة؟"
        ),
        "signoff": "شكرا،\n<ME>",
    },
    {
        "id": "em_delivery_mixed",
        "language": "mixed",
        "subject": "Delivery address update",
        "greeting": "Hello <PERSON_1>,",
        "body": (
            "تم تحديث عنوان التسليم delivery address for the order and the "
            "courier will confirm the new delivery window."
        ),
        "signoff": "Best,\n<ME>",
    },
]

SAMPLE_QUERIES: list[dict[str, str]] = [
    {
        "query": "overdue invoice payment receipt for the client account",
        "expectedId": "em_invoice_en",
    },
    {
        "query": "schedule a meeting next week about the project timeline",
        "expectedId": "em_meeting_en",
    },
    {
        "query": "going on annual leave away from email",
        "expectedId": "em_vacation_en",
    },
    {
        "query": "فاتورة متأخرة وسداد المبلغ لحساب العميل",
        "expectedId": "em_invoice_ar",
    },
    {
        "query": "تحديد موعد اجتماع الأسبوع القادم للمشروع",
        "expectedId": "em_meeting_ar",
    },
    {
        "query": "changing the delivery address for an order",
        "expectedId": "em_delivery_mixed",
    },
]


def evaluate_embedder(embedder: Any) -> dict[str, Any]:
    passages = [passage_text(sample) for sample in SAMPLE_EMAILS]
    passage_vectors = np.asarray(embedder.embed_passages(passages), dtype=np.float32)
    if passage_vectors.ndim != 2 or passage_vectors.shape != (
        len(SAMPLE_EMAILS),
        embedder.dimensions,
    ):
        raise ValueError("unexpected passage embedding shape")
    rows: list[dict[str, Any]] = []
    reciprocal_ranks: list[float] = []
    top1_hits = 0
    for item in SAMPLE_QUERIES:
        query_vector = np.asarray(embedder.embed_query(item["query"]), dtype=np.float32)
        norms = np.linalg.norm(passage_vectors, axis=1)
        q_norm = float(np.linalg.norm(query_vector))
        if q_norm > 0:
            query_vector = query_vector / q_norm
        safe_norms = np.where(norms > 0, norms, 1.0)
        scores = (passage_vectors / safe_norms[:, None]) @ query_vector
        ranked_indices = sorted(
            range(len(SAMPLE_EMAILS)),
            key=lambda index: (-float(scores[index]), SAMPLE_EMAILS[index]["id"]),
        )
        ranked_ids = [SAMPLE_EMAILS[index]["id"] for index in ranked_indices]
        expected_id = item["expectedId"]
        rank = ranked_ids.index(expected_id) + 1 if expected_id in ranked_ids else None
        top1 = rank == 1
        if top1:
            top1_hits += 1
        reciprocal_ranks.append(1.0 / rank if rank else 0.0)
        rows.append(
            {
                "query": item["query"],
                "expectedId": expected_id,
                "rank": rank,
                "top1Hit": top1,
                "topIds": ranked_ids[:3],
            }
        )
    total = len(SAMPLE_QUERIES)
    return {
        "modelId": embedder.model_id,
        "dimensions": embedder.dimensions,
        "queryCount": total,
        "top1Hits": top1_hits,
        "top1Accuracy": round(top1_hits / total, 4),
        "mrr": round(sum(reciprocal_ranks) / total, 4),
        "queries": rows,
    }


def _load_and_evaluate(spec: dict[str, Any], cache_dir: Path) -> dict[str, Any]:
    models_lib.download_model_files(spec, cache_dir)
    embedder = models_lib.RealEmbedder(spec, cache_dir)
    return evaluate_embedder(embedder)


def run_smoke(
    cache_dir: Path | str,
    *,
    compare: bool = False,
    progress: Any = None,
) -> dict[str, Any]:
    catalog = models_lib.load_catalog()
    primary_spec = catalog["primary"]
    fallback_spec = catalog["fallback"]
    cache_root = Path(cache_dir)
    preparation = models_lib.prepare_embedding_model(
        cache_root, progress, catalog=catalog
    )
    result: dict[str, Any] = {
        "status": "ok" if preparation.get("status") == "ok" else "error",
        "cacheDir": str(cache_root),
        "preparation": preparation,
        "evaluation": {},
    }
    if preparation.get("status") != "ok":
        result["code"] = "model_prepare_failed"
        return result

    selected_spec = models_lib.get_model_spec_by_id(
        str(preparation["selectedModelId"]), catalog
    )
    evaluations: dict[str, Any] = {}
    if selected_spec is not None:
        embedder = models_lib.RealEmbedder(selected_spec, cache_root)
        evaluations["selected"] = evaluate_embedder(embedder)
        evaluations["selected"]["modelName"] = selected_spec["name"]
        evaluations["selected"]["checksumSha256"] = selected_spec["checksumSha256"]
        evaluations["selected"]["sizeBytes"] = selected_spec["sizeBytes"]
    result["evaluation"] = evaluations

    if compare:
        comparison: dict[str, Any] = {}
        for key in ("primary", "fallback"):
            spec = catalog[key]
            if spec["id"] == preparation["selectedModelId"]:
                comparison[key] = evaluations.get("selected", {})
                continue
            try:
                comparison[key] = _load_and_evaluate(spec, cache_root)
                comparison[key]["modelName"] = spec["name"]
                comparison[key]["checksumSha256"] = spec["checksumSha256"]
                comparison[key]["sizeBytes"] = spec["sizeBytes"]
            except Exception:  # noqa: BLE001 - safe error code only
                comparison[key] = {
                    "modelId": spec["id"],
                    "modelName": spec["name"],
                    "error": "model_load_failed",
                }
        result["comparison"] = comparison
    return result


def parse_args(argv: list[str] | None) -> dict[str, Any]:
    args = list(sys.argv[1:] if argv is None else argv)
    options: dict[str, Any] = {
        "cache_dir": None,
        "compare": False,
        "progress": False,
    }
    index = 0
    while index < len(args):
        token = args[index]
        if token == "--cache-dir" and index + 1 < len(args):
            options["cache_dir"] = args[index + 1]
            index += 2
            continue
        if token.startswith("--cache-dir="):
            options["cache_dir"] = token.split("=", 1)[1]
            index += 1
            continue
        if token == "--compare":
            options["compare"] = True
            index += 1
            continue
        if token == "--progress":
            options["progress"] = True
            index += 1
            continue
        raise ValueError("unknown argument")
    if not options["cache_dir"]:
        raise ValueError("cache dir required")
    return options


def main(argv: list[str] | None) -> int:
    options = parse_args(argv)
    progress = None
    if options["progress"]:
        def progress(event: dict[str, Any]) -> None:
            safe_print(json.dumps(event, ensure_ascii=False, sort_keys=True))
    result = run_smoke(options["cache_dir"], compare=options["compare"], progress=progress)
    safe_print(json.dumps(result, ensure_ascii=False, sort_keys=True))
    return 0 if result.get("status") == "ok" else 1


if __name__ == "__main__":
    raise SystemExit(run_safely(main))
