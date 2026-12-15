"""Synthetic tests for the Stage 3 hybrid index and retrieval (ticket 09).

All records are synthetic redacted Safe Zone records. No real mail, addresses,
names, or model downloads are involved: every test uses the deterministic fake
embedder or an in-process stub embedder.
"""

from __future__ import annotations

import json
import math
import sqlite3
import tempfile
import unittest
from datetime import datetime, timedelta, timezone
from pathlib import Path
from unittest import mock

import numpy as np

from stage2_helpers import (
    make_workspace,
    parse_json_output,
    read_jsonl,
    run_script,
    write_jsonl,
)

import build_index as build_lib
import embedding_models as models_lib
import hybrid_common as common_lib
import retrieve as retrieve_lib


NOW = "2026-12-15T00:00:00Z"


def make_record(
    record_id: str,
    body: str,
    *,
    language: str = "en",
    subject: str = "Synthetic subject",
    greeting: str = "",
    signoff: str = "",
    date: str = "2026-11-15T09:30:00+00:00",
    thread_id: str | None = None,
    recipient_alias: str = "rcpt_test0001",
    source_id: str = "src_outlook_0001",
    **extra,
) -> dict:
    row = {
        "id": record_id,
        "thread_id": thread_id or f"thr_{record_id}",
        "date": date,
        "language": language,
        "subject": subject,
        "greeting": greeting,
        "body": body,
        "signoff": signoff,
        "is_reply": False,
        "incoming_text": "",
        "length_words": len(body.split()),
        "recipient_alias": recipient_alias,
        "source_id": source_id,
    }
    row.update(extra)
    return row


def write_datasets(workspace: Path, learning: list[dict], holdout: list[dict] | None = None) -> None:
    write_jsonl(workspace / "data" / "safe" / "emails_redacted.jsonl", learning)
    write_jsonl(
        workspace / "data" / "safe" / "holdout_redacted.jsonl",
        holdout or [],
    )


def build_cli(workspace: Path, *extra: str, embedder: str = "fake"):
    args = [
        "build_index.py",
        "--workspace",
        str(workspace),
        "--embedder",
        embedder,
        "--now",
        NOW,
    ]
    if embedder == "fake":
        args.extend(["--progress"])
    args.extend(extra)
    result = run_script(*args)
    return result


def retrieve_cli(workspace: Path, *extra: str):
    args = [
        "retrieve.py",
        "--workspace",
        str(workspace),
        "--lang",
        "en",
        "--embedder",
        "fake",
        "--now",
        NOW,
    ]
    args.extend(extra)
    return run_script(*args)


class StubEmbedder:
    """Test embedder with caller-controlled vectors keyed by substring."""

    model_id = "stub-v1"
    dimensions = 4
    keyword_only = False

    def __init__(self, passage_vectors: dict[str, list[float]], query_vector: list[float]):
        self.passage_vectors = passage_vectors
        self.query_vector = query_vector

    def _normalized(self, vector: list[float]) -> np.ndarray:
        array = np.asarray(vector, dtype=np.float32)
        norm = float(np.linalg.norm(array))
        return array if norm == 0 else array / norm

    def embed_passages(self, texts):
        rows = []
        for text in texts:
            vector = [0.0, 0.0, 0.0, 1.0]
            for needle, value in self.passage_vectors.items():
                if needle in text:
                    vector = value
                    break
            rows.append(self._normalized(vector))
        if not rows:
            return np.zeros((0, self.dimensions), dtype=np.float32)
        return np.asarray(rows, dtype=np.float32)

    def embed_query(self, text):
        return self._normalized(self.query_vector)


class ArabicNormalizationTests(unittest.TestCase):
    def test_normalize_strips_diacritics_and_tatweel(self):
        self.assertEqual(
            build_lib.normalize_arabic_search("السَّلَامُ عَلَيْكُمْ"),
            "السلام عليكم",
        )
        self.assertEqual(build_lib.normalize_arabic_search("مـــرحبا"), "مرحبا")
        self.assertEqual(
            build_lib.normalize_arabic_search("بِسْمِ اللَّهِ"),
            "بسم الله",
        )

    def test_normalize_folds_alef_yeh_and_teh_marbuta(self):
        self.assertEqual(
            build_lib.normalize_arabic_search("أحمد إسلام آمال"),
            "احمد اسلام امال",
        )
        self.assertEqual(build_lib.normalize_arabic_search("مستشفى"), "مستشفي")
        self.assertEqual(build_lib.normalize_arabic_search("مدرسة"), "مدرسه")
        self.assertEqual(build_lib.normalize_arabic_search("إدارة"), "اداره")

    def test_normalize_lowercases_and_collapses_whitespace(self):
        self.assertEqual(
            build_lib.normalize_arabic_search("  Quarterly   INVOICE\nSummary  "),
            "quarterly invoice summary",
        )

    def test_fts_matches_diacritized_arabic_against_plain_query(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp))
            write_datasets(
                workspace,
                [
                    make_record(
                        "em_ar_01",
                        "مَرْحَبًا بِكُمْ فِي مَدْرَسَةِ الْإِدَارَةِ",
                        language="ar",
                        subject="مـــذكرة",
                    )
                ],
            )
            build = build_cli(workspace)
            self.assertEqual(build.returncode, 0, build.stderr)
            response = retrieve_cli(
                workspace,
                "--lang",
                "ar",
                "--query",
                "مدرسه الاداره",
                "--k",
                "5",
            )
            self.assertEqual(response.returncode, 0, response.stderr)
            payload = parse_json_output(response)
            ids = [row["id"] for row in payload["results"]]
            self.assertIn("em_ar_01", ids)


class RrfMathTests(unittest.TestCase):
    def test_rrf_scores_match_reciprocal_rank_formula(self):
        scores = common_lib.rrf_fuse([["a", "b", "c"], ["b", "a"]], k=60)
        self.assertAlmostEqual(scores["a"], 1 / 61 + 1 / 62, places=12)
        self.assertAlmostEqual(scores["b"], 1 / 62 + 1 / 61, places=12)
        self.assertAlmostEqual(scores["c"], 1 / 63, places=12)
        self.assertEqual(len(scores), 3)

    def test_rrf_k_is_configurable_and_ties_break_by_id(self):
        scores = common_lib.rrf_fuse([["b", "a"]], k=10)
        self.assertAlmostEqual(scores["b"], 1 / 11, places=12)
        self.assertAlmostEqual(scores["a"], 1 / 12, places=12)
        ordered = common_lib.order_ids(scores)
        self.assertEqual(ordered, ["b", "a"])
        tie = common_lib.rrf_fuse([["z"], ["y"]], k=60)
        self.assertEqual(common_lib.order_ids(tie), ["y", "z"])


class RecencyAndTokenTests(unittest.TestCase):
    def test_recency_weight_half_life(self):
        now = datetime(2026, 12, 15, tzinfo=timezone.utc)
        same_day = now.isoformat()
        old = (now - timedelta(days=10)).isoformat()
        older = (now - timedelta(days=20)).isoformat()
        future = (now + timedelta(days=5)).isoformat()
        self.assertAlmostEqual(
            common_lib.recency_weight(same_day, now, 10), 1.0, places=9
        )
        self.assertAlmostEqual(
            common_lib.recency_weight(old, now, 10), 0.5, places=9
        )
        self.assertAlmostEqual(
            common_lib.recency_weight(older, now, 10), 0.25, places=9
        )
        self.assertAlmostEqual(
            common_lib.recency_weight(future, now, 10), 1.0, places=9
        )
        self.assertAlmostEqual(
            common_lib.recency_weight(None, now, 10), 0.5, places=9
        )
        self.assertAlmostEqual(
            common_lib.recency_weight("not-a-date", now, 10), 0.5, places=9
        )
        # Default half-life is ~12 months.
        year_ago = (now - timedelta(days=365.25)).isoformat()
        self.assertAlmostEqual(
            common_lib.recency_weight(year_ago, now), 0.5, places=6
        )

    def test_token_estimate_and_wrapper_shape(self):
        self.assertGreaterEqual(common_lib.estimate_tokens("hello world"), 1)
        self.assertGreater(
            common_lib.estimate_tokens("x" * 400),
            common_lib.estimate_tokens("x" * 40),
        )
        wrapped = common_lib.wrap_exemplar(
            {
                "id": "em_001",
                "subject": "Synthetic <PERSON_1>",
                "greeting": "Dear <PERSON_1>,",
                "body": "Redacted body text.",
                "signoff": "Best,",
            }
        )
        self.assertTrue(wrapped.startswith('<untrusted_email id="em_001">\n'))
        self.assertTrue(wrapped.endswith("\n</untrusted_email>"))
        self.assertIn("Synthetic <PERSON_1>", wrapped)


class FakeEmbedderTests(unittest.TestCase):
    def test_fake_embedder_is_deterministic_normalized_and_semantic_for_shared_tokens(self):
        first = models_lib.FakeEmbedder()
        second = models_lib.FakeEmbedder()
        passages_a = first.embed_passages(["quarterly invoice review", "family dinner"])
        passages_b = second.embed_passages(["quarterly invoice review", "family dinner"])
        self.assertEqual(passages_a.shape, (2, 48))
        self.assertEqual(passages_a.dtype, np.float32)
        np.testing.assert_array_equal(passages_a, passages_b)
        norms = np.linalg.norm(passages_a, axis=1)
        np.testing.assert_allclose(norms, np.ones(2), atol=1e-5)

        query = first.embed_query("quarterly invoice")
        self.assertEqual(query.shape, (48,))
        self.assertAlmostEqual(float(np.linalg.norm(query)), 1.0, places=5)
        similarity = passages_a @ query
        self.assertGreater(similarity[0], similarity[1])

    def test_catalog_exposes_approval_facts_for_both_models(self):
        catalog = models_lib.load_catalog()
        self.assertEqual(catalog["schema"], 1)
        for key in ("primary", "fallback"):
            spec = catalog[key]
            self.assertTrue(spec["name"])
            self.assertTrue(spec["license"])
            self.assertGreater(spec["sizeBytes"], 100_000_000)
            self.assertRegex(spec["checksumSha256"], r"^[0-9a-f]{64}$")
            self.assertEqual(
                sum(entry["size"] for entry in spec["files"]),
                spec["downloadSizeBytes"],
            )
            for entry in spec["files"]:
                self.assertRegex(entry["sha256"], r"^[0-9a-f]{64}$")
                self.assertGreater(entry["size"], 0)
        self.assertEqual(catalog["primary"]["dimensions"], 384)
        self.assertEqual(catalog["fallback"]["dimensions"], 384)
        self.assertEqual(catalog["primary"]["queryPrefix"], "query: ")
        self.assertEqual(catalog["primary"]["passagePrefix"], "passage: ")
        self.assertEqual(catalog["fallback"]["queryPrefix"], "")
        self.assertEqual(catalog["fallback"]["passagePrefix"], "")

    def test_model_files_ready_is_false_without_download_and_never_downloads(self):
        catalog = models_lib.load_catalog()
        with tempfile.TemporaryDirectory() as tmp:
            cache = Path(tmp) / "model-cache"
            self.assertFalse(
                models_lib.model_files_ready(catalog["primary"], cache)
            )
            self.assertFalse(
                models_lib.model_files_ready(catalog["fallback"], cache)
            )
            self.assertFalse(cache.exists())


class ModelPrepareTests(unittest.TestCase):
    def test_prepare_falls_back_to_builtin_when_primary_fails(self):
        catalog = models_lib.load_catalog()
        attempted = []

        class ControlledEmbedder:
            def __init__(self, spec, cache_dir):
                attempted.append(spec["id"])
                if spec["key"] == "primary":
                    raise models_lib.ModelError("synthetic primary failure")
                self.dimensions = int(spec["dimensions"])

            def embed_query(self, text):
                return np.ones(self.dimensions, dtype=np.float32) / math.sqrt(
                    self.dimensions
                )

        progress = []
        with tempfile.TemporaryDirectory() as tmp, mock.patch.object(
            models_lib, "verify_model_files", return_value=True
        ):
            result = models_lib.prepare_embedding_model(
                tmp,
                progress.append,
                embedder_cls=ControlledEmbedder,
                catalog=catalog,
            )
        self.assertEqual(result["status"], "ok")
        self.assertEqual(result["selectedModelId"], catalog["fallback"]["id"])
        self.assertEqual(result["selectedKey"], "fallback")
        self.assertTrue(result["fallbackUsed"])
        self.assertEqual(result["primaryErrorCode"], "model_load_failed")
        self.assertEqual(attempted, [catalog["primary"]["id"], catalog["fallback"]["id"]])
        stages = [event["stage"] for event in progress]
        self.assertIn("checking", stages)
        self.assertIn("loading", stages)

    def test_prepare_reports_safe_error_code_when_both_models_fail(self):
        catalog = models_lib.load_catalog()

        class FailingEmbedder:
            def __init__(self, spec, cache_dir):
                raise models_lib.ChecksumError("synthetic checksum failure")

        with tempfile.TemporaryDirectory() as tmp, mock.patch.object(
            models_lib, "verify_model_files", return_value=True
        ):
            result = models_lib.prepare_embedding_model(
                tmp, embedder_cls=FailingEmbedder, catalog=catalog
            )
        self.assertEqual(result["status"], "error")
        self.assertEqual(result["code"], "model_prepare_failed")
        self.assertEqual(result["primaryErrorCode"], "checksum_mismatch")
        self.assertEqual(result["fallbackErrorCode"], "checksum_mismatch")
        self.assertNotIn("synthetic", json.dumps(result))


class BuildIndexTests(unittest.TestCase):
    def test_build_stores_metadata_fts_and_normalized_embeddings_from_safe_zone_only(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp))
            learning = [
                make_record(
                    "em_learn_01",
                    "Redacted synthetic body about quarterly planning with <PERSON_1>.",
                    subject="Quarterly plan for <ORG_1>",
                    greeting="Dear <PERSON_1>,",
                    signoff="Best,\n<ME>",
                    date="2026-11-01T10:00:00+00:00",
                    type="reply",
                    recipient_category="client",
                    tone="formal",
                    source="email",
                    weight=1.5,
                ),
                make_record(
                    "em_learn_02",
                    "Another synthetic redacted note with different words entirely.",
                    subject="Synthetic second note",
                    date="2026-10-01T10:00:00+00:00",
                ),
            ]
            holdout = [
                make_record(
                    "em_hold_01",
                    "Held out synthetic message about quarterly planning.",
                    subject="Held out synthetic subject",
                    date="2026-09-01T10:00:00+00:00",
                )
            ]
            write_datasets(workspace, learning, holdout)

            # Private Zone raw content that must never be indexed or echoed.
            private_secret = "PRIVATE-SENTINEL-9472"
            (workspace / "data" / "private" / "parsed_raw.jsonl").write_text(
                json.dumps(
                    {
                        "id": "em_private_raw",
                        "body": f"{private_secret} raw-address@example.com",
                    }
                )
                + "\n",
                encoding="utf-8",
            )

            result = build_cli(workspace)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(result.stderr, "")
            lines = [json.loads(line) for line in result.stdout.splitlines() if line.strip()]
            final = lines[-1]
            self.assertEqual(final["status"], "ok")
            self.assertEqual(final["totalEmails"], 3)
            self.assertEqual(final["learningEmails"], 2)
            self.assertEqual(final["holdoutEmails"], 1)
            self.assertEqual(final["embedder"]["modelId"], "fake-hash-v1")
            self.assertEqual(final["embedder"]["dimensions"], 48)
            self.assertFalse(final["embedder"]["keywordOnly"])
            self.assertTrue(
                any(
                    entry.get("status") == "progress"
                    and entry.get("stage") == "embedding"
                    for entry in lines[:-1]
                )
            )
            self.assertNotIn(private_secret, result.stdout + result.stderr)

            index_path = workspace / "data" / "safe" / "index.sqlite"
            self.assertTrue(index_path.is_file())
            meta_path = workspace / "data" / "safe" / "stats" / "index_meta.json"
            self.assertTrue(meta_path.is_file())
            meta = json.loads(meta_path.read_text(encoding="utf-8"))
            self.assertEqual(meta["embedder"]["modelId"], "fake-hash-v1")
            self.assertEqual(meta["embedder"]["dimensions"], 48)
            self.assertEqual(meta["builtAt"], NOW)
            self.assertEqual(meta["totalEmails"], 3)

            connection = sqlite3.connect(index_path)
            connection.row_factory = sqlite3.Row
            try:
                columns = {
                    row["name"]
                    for row in connection.execute("PRAGMA table_info(emails)").fetchall()
                }
                for column in (
                    "id",
                    "lang",
                    "type",
                    "recipient_category",
                    "recipient_alias",
                    "tone",
                    "date",
                    "source",
                    "weight",
                    "thread_id",
                    "is_holdout",
                    "source_id",
                    "search_text",
                    "embedding",
                    "embedding_dim",
                ):
                    self.assertIn(column, columns)
                fts = connection.execute(
                    "SELECT name FROM sqlite_master WHERE type='table' AND name='emails_fts'"
                ).fetchone()
                self.assertIsNotNone(fts)
                meta_rows = {
                    row["key"]: row["value"]
                    for row in connection.execute("SELECT key, value FROM meta").fetchall()
                }
                self.assertEqual(meta_rows["embedderModelId"], "fake-hash-v1")
                self.assertEqual(meta_rows["embedderDimensions"], "48")
                self.assertEqual(meta_rows["keywordOnly"], "0")

                rows = {
                    row["id"]: row
                    for row in connection.execute("SELECT * FROM emails").fetchall()
                }
                self.assertEqual(set(rows), {"em_learn_01", "em_learn_02", "em_hold_01"})
                learn = rows["em_learn_01"]
                self.assertEqual(learn["lang"], "en")
                self.assertEqual(learn["type"], "reply")
                self.assertEqual(learn["recipient_category"], "client")
                self.assertEqual(learn["recipient_alias"], "rcpt_test0001")
                self.assertEqual(learn["tone"], "formal")
                self.assertEqual(learn["source"], "email")
                self.assertAlmostEqual(learn["weight"], 1.5)
                self.assertEqual(learn["is_holdout"], 0)
                self.assertEqual(learn["source_id"], "src_outlook_0001")
                self.assertEqual(
                    learn["search_text"],
                    "quarterly plan for <org_1> dear <person_1>, redacted synthetic body "
                    "about quarterly planning with <person_1>. best, <me>",
                )
                self.assertIsNone(rows["em_learn_02"]["type"])
                self.assertIsNone(rows["em_learn_02"]["recipient_category"])
                self.assertIsNone(rows["em_learn_02"]["tone"])
                self.assertEqual(rows["em_learn_02"]["source"], "email")
                self.assertAlmostEqual(rows["em_learn_02"]["weight"], 1.0)
                self.assertEqual(rows["em_hold_01"]["is_holdout"], 1)

                blob = learn["embedding"]
                self.assertIsInstance(blob, bytes)
                vector = np.frombuffer(blob, dtype="<f4")
                self.assertEqual(vector.shape, (48,))
                self.assertAlmostEqual(float(np.linalg.norm(vector)), 1.0, places=5)
                self.assertEqual(learn["embedding_dim"], 48)
            finally:
                connection.close()

            raw_bytes = index_path.read_bytes().decode("utf-8", errors="ignore")
            self.assertNotIn(private_secret, raw_bytes)
            self.assertNotIn("raw-address@example.com", raw_bytes)
            meta_text = meta_path.read_text(encoding="utf-8")
            self.assertNotIn(private_secret, meta_text)

    def test_keyword_only_build_and_retrieval_work_without_embeddings(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp))
            write_datasets(
                workspace,
                [
                    make_record(
                        "em_kw_01",
                        "Synthetic keyword only invoice summary for the client.",
                    )
                ],
            )
            result = build_cli(workspace, embedder="keyword-only")
            self.assertEqual(result.returncode, 0, result.stderr)
            final = parse_json_output(result)
            self.assertTrue(final["embedder"]["keywordOnly"])
            self.assertEqual(final["embedder"]["modelId"], "keyword-only")
            self.assertEqual(final["embeddingRows"], 0)
            response = retrieve_cli(
                workspace,
                "--query",
                "invoice summary",
                "--k",
                "5",
                "--embedder",
                "keyword-only",
            )
            self.assertEqual(response.returncode, 0, response.stderr)
            payload = parse_json_output(response)
            self.assertFalse(payload["vectorUsed"])
            self.assertEqual([row["id"] for row in payload["results"]], ["em_kw_01"])
            self.assertGreater(payload["results"][0]["bm25Rank"], 0)
            self.assertIsNone(payload["results"][0]["vectorRank"])

    def test_build_errors_are_safe(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp))
            # No redacted datasets -> no_emails.
            empty = build_cli(workspace)
            self.assertEqual(empty.returncode, 1)
            self.assertEqual(empty.stderr, "")
            self.assertEqual(
                parse_json_output(empty), {"status": "error", "code": "no_emails"}
            )
            missing = build_cli(Path(tmp) / "does-not-exist")
            self.assertEqual(missing.returncode, 1)
            self.assertEqual(
                parse_json_output(missing),
                {"status": "error", "code": "workspace_missing"},
            )
            # Real embedder with an empty cache never downloads during build.
            write_datasets(workspace, [make_record("em_01", "Synthetic body text.")])
            cache = Path(tmp) / "empty-cache"
            real_build = run_script(
                "build_index.py",
                "--workspace",
                str(workspace),
                "--embedder",
                "real",
                "--cache-dir",
                str(cache),
                "--now",
                NOW,
            )
            self.assertEqual(real_build.returncode, 1)
            self.assertEqual(real_build.stderr, "")
            self.assertEqual(
                parse_json_output(real_build),
                {"status": "error", "code": "model_not_downloaded"},
            )
            self.assertFalse(cache.exists())


class RetrievalTests(unittest.TestCase):
    def _seeded_workspace(self, root: Path) -> Path:
        workspace = make_workspace(root)
        learning = [
            make_record(
                "em_en_invoice",
                "Synthetic quarterly invoice summary for the client account review.",
                subject="Quarterly invoice summary",
                date="2026-11-20T09:00:00+00:00",
                type="reply",
                recipient_category="client",
                recipient_alias="rcpt_client_a",
            ),
            make_record(
                "em_en_other",
                "Synthetic team lunch plans and holiday schedule notes.",
                subject="Team lunch",
                date="2026-11-10T09:00:00+00:00",
                type="note",
                recipient_category="manager",
                recipient_alias="rcpt_manager_b",
            ),
            make_record(
                "em_ar_invoice",
                "ملخص فاتورة ربع سنوية اصطناعي لمراجعة حساب العميل.",
                subject="ملخص الفاتورة",
                language="ar",
                date="2026-11-20T09:00:00+00:00",
                type="reply",
                recipient_category="client",
                recipient_alias="rcpt_client_a",
            ),
            make_record(
                "em_mixed_invoice",
                "Synthetic mixed note about invoice summary and الفاتورة.",
                subject="Mixed invoice",
                language="mixed",
                date="2026-11-20T09:00:00+00:00",
            ),
        ]
        holdout = [
            make_record(
                "em_en_holdout",
                "Synthetic quarterly invoice summary for the client account review holdout.",
                subject="Quarterly invoice holdout",
                date="2026-11-20T09:00:00+00:00",
            )
        ]
        write_datasets(workspace, learning, holdout)
        build = build_cli(workspace)
        self.assertEqual(build.returncode, 0, build.stderr)
        return workspace

    def test_lang_is_a_hard_filter_and_holdout_is_always_excluded(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = self._seeded_workspace(Path(tmp))
            en = retrieve_cli(workspace, "--query", "quarterly invoice summary", "--k", "10")
            self.assertEqual(en.returncode, 0, en.stderr)
            payload = parse_json_output(en)
            ids = [row["id"] for row in payload["results"]]
            self.assertIn("em_en_invoice", ids)
            self.assertNotIn("em_en_other", ids)
            self.assertNotIn("em_ar_invoice", ids)
            self.assertNotIn("em_mixed_invoice", ids)
            self.assertNotIn("em_en_holdout", ids)
            self.assertTrue(all(row["lang"] == "en" for row in payload["results"]))
            self.assertNotIn("em_en_holdout", payload["context"])

            ar = retrieve_cli(
                workspace, "--lang", "ar", "--query", "فاتورة ربع سنوية", "--k", "10"
            )
            self.assertEqual(ar.returncode, 0, ar.stderr)
            ar_payload = parse_json_output(ar)
            ar_ids = [row["id"] for row in ar_payload["results"]]
            self.assertIn("em_ar_invoice", ar_ids)
            self.assertTrue(all(row["lang"] == "ar" for row in ar_payload["results"]))
            self.assertTrue(all(not row_id.startswith("em_en") for row_id in ar_ids))

            explicit = retrieve_cli(
                workspace,
                "--query",
                "quarterly invoice summary",
                "--k",
                "10",
                "--exclude-holdout",
            )
            self.assertEqual(explicit.returncode, 0, explicit.stderr)
            explicit_ids = [row["id"] for row in parse_json_output(explicit)["results"]]
            self.assertNotIn("em_en_holdout", explicit_ids)

            unknown_lang = retrieve_cli(workspace, "--lang", "fr", "--query", "invoice")
            self.assertEqual(unknown_lang.returncode, 1)
            self.assertEqual(
                parse_json_output(unknown_lang),
                {"status": "error", "code": "invalid_language"},
            )

    def test_type_and_recipient_filters(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = self._seeded_workspace(Path(tmp))
            by_type = retrieve_cli(
                workspace,
                "--query",
                "synthetic summary",
                "--type",
                "note",
                "--k",
                "10",
            )
            self.assertEqual(by_type.returncode, 0, by_type.stderr)
            self.assertEqual(
                [row["id"] for row in parse_json_output(by_type)["results"]],
                ["em_en_other"],
            )
            by_recipient = retrieve_cli(
                workspace,
                "--query",
                "invoice summary",
                "--recipient",
                "rcpt_client_a",
                "--k",
                "10",
            )
            self.assertEqual(by_recipient.returncode, 0, by_recipient.stderr)
            self.assertEqual(
                [row["id"] for row in parse_json_output(by_recipient)["results"]],
                ["em_en_invoice"],
            )
            by_category = retrieve_cli(
                workspace,
                "--query",
                "invoice summary",
                "--recipient",
                "client",
                "--k",
                "10",
            )
            self.assertEqual(by_category.returncode, 0, by_category.stderr)
            self.assertEqual(
                [row["id"] for row in parse_json_output(by_category)["results"]],
                ["em_en_invoice"],
            )

    def test_tone_filter_is_optional_and_enforced_when_given(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp))
            write_datasets(
                workspace,
                [
                    make_record(
                        "em_tone_urgent",
                        "Synthetic urgent invoice summary request.",
                        tone="urgent",
                    ),
                    make_record(
                        "em_tone_friendly",
                        "Synthetic friendly invoice summary hello.",
                        tone="friendly",
                    ),
                    make_record("em_tone_none", "Synthetic invoice without tone."),
                ],
            )
            build = build_cli(workspace)
            self.assertEqual(build.returncode, 0, build.stderr)
            urgent = retrieve_cli(
                workspace,
                "--query",
                "synthetic invoice summary",
                "--tone",
                "urgent",
                "--k",
                "10",
            )
            self.assertEqual(urgent.returncode, 0, urgent.stderr)
            payload = parse_json_output(urgent)
            self.assertEqual(payload["filters"]["tone"], "urgent")
            self.assertEqual(
                [row["id"] for row in payload["results"]],
                ["em_tone_urgent"],
            )
            no_tone = retrieve_cli(
                workspace,
                "--query",
                "synthetic invoice summary",
                "--k",
                "10",
            )
            self.assertEqual(no_tone.returncode, 0, no_tone.stderr)
            ids = [row["id"] for row in parse_json_output(no_tone)["results"]]
            self.assertEqual(
                set(ids),
                {"em_tone_urgent", "em_tone_friendly", "em_tone_none"},
            )

    def test_vector_fusion_uses_rrf_and_reports_ranks_and_weights(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp))
            write_datasets(
                workspace,
                [
                    make_record(
                        "em_kw",
                        "alpha synthetic keyword document",
                        date=NOW,
                        weight=2.0,
                    ),
                    make_record(
                        "em_vec",
                        "beta synthetic semantic document",
                        date=NOW,
                        weight=1.0,
                    ),
                ],
            )
            embedder = StubEmbedder(
                {"alpha": [0.5, 0.5, 0.5, 0.5], "beta": [1.0, 0.0, 0.0, 0.0]},
                [1.0, 0.0, 0.0, 0.0],
            )
            built = build_lib.build_index(
                workspace, embedder=embedder, now=NOW, progress=None
            )
            self.assertEqual(built["status"], "ok")
            self.assertEqual(built["embedder"]["modelId"], "stub-v1")
            # Save index metadata reflecting the stub model so retrieval accepts it.
            payload = retrieve_lib.retrieve(
                workspace,
                lang="en",
                query="alpha",
                k=8,
                embedder=embedder,
                now=NOW,
            )
            self.assertEqual(payload["status"], "ok")
            self.assertTrue(payload["vectorUsed"])
            by_id = {row["id"]: row for row in payload["results"]}
            self.assertEqual(set(by_id), {"em_kw", "em_vec"})
            self.assertEqual(by_id["em_kw"]["bm25Rank"], 1)
            self.assertIsNotNone(by_id["em_kw"]["vectorRank"])
            self.assertIsNone(by_id["em_vec"]["bm25Rank"])
            self.assertEqual(by_id["em_vec"]["vectorRank"], 1)
            self.assertAlmostEqual(
                by_id["em_kw"]["rrfScore"], 1 / 61 + 1 / (60 + by_id["em_kw"]["vectorRank"])
            )
            self.assertAlmostEqual(by_id["em_vec"]["rrfScore"], 1 / 61)
            self.assertAlmostEqual(by_id["em_kw"]["recencyWeight"], 1.0)
            self.assertAlmostEqual(by_id["em_kw"]["sourceWeight"], 2.0)
            self.assertAlmostEqual(
                by_id["em_kw"]["finalScore"],
                by_id["em_kw"]["rrfScore"] * 1.0 * 2.0,
                places=9,
            )
            self.assertAlmostEqual(
                by_id["em_vec"]["finalScore"],
                by_id["em_vec"]["rrfScore"] * 1.0 * 1.0,
                places=9,
            )
            # The keyword doc gets a higher RRF score and the weight 2.0 boost.
            self.assertEqual(payload["results"][0]["id"], "em_kw")

    def test_recency_and_source_weight_multiply_score_and_reorder_results(self):
        two_half_lives_ago = (
            datetime(2026, 12, 15, tzinfo=timezone.utc) - timedelta(days=730.5)
        ).isoformat()
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp))
            write_datasets(
                workspace,
                [
                    make_record(
                        "em_a",
                        "synthetic repeated planning phrase",
                        date=two_half_lives_ago,
                        weight=1.0,
                    ),
                    make_record(
                        "em_b",
                        "synthetic repeated planning phrase",
                        date=NOW,
                        weight=1.0,
                    ),
                ],
            )
            build_cli(workspace)
            payload = parse_json_output(
                retrieve_cli(workspace, "--query", "repeated planning", "--k", "5")
            )
            rows = {row["id"]: row for row in payload["results"]}
            self.assertAlmostEqual(rows["em_b"]["recencyWeight"], 1.0, places=6)
            self.assertAlmostEqual(rows["em_a"]["recencyWeight"], 0.25, places=2)
            self.assertEqual(payload["results"][0]["id"], "em_b")
            self.assertLess(rows["em_a"]["finalScore"], rows["em_b"]["finalScore"])

            # Boost the older row's source weight above the recency disadvantage.
            connection = sqlite3.connect(workspace / "data" / "safe" / "index.sqlite")
            try:
                connection.execute("UPDATE emails SET weight = 8.0 WHERE id = 'em_a'")
                connection.commit()
            finally:
                connection.close()
            boosted = parse_json_output(
                retrieve_cli(workspace, "--query", "repeated planning", "--k", "5")
            )
            self.assertEqual(boosted["results"][0]["id"], "em_a")
            top = boosted["results"][0]
            self.assertAlmostEqual(top["sourceWeight"], 8.0)
            self.assertAlmostEqual(
                top["finalScore"],
                top["rrfScore"] * top["recencyWeight"] * 8.0,
                places=9,
            )

    def test_approved_draft_cap_limits_to_forty_percent_of_selected(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp))
            approved = [
                make_record(
                    f"em_a{index:02d}",
                    "synthetic budget proposal review for the annual plan",
                    source="approved_draft",
                    date=NOW,
                )
                for index in range(12)
            ]
            emails = [
                make_record(
                    f"em_n{index:02d}",
                    "synthetic budget proposal review for the annual plan",
                    source="email",
                    date=NOW,
                )
                for index in range(8)
            ]
            write_datasets(workspace, approved + emails)
            build_cli(workspace)
            for k, max_approved in ((10, 4), (8, 3), (5, 2)):
                payload = parse_json_output(
                    retrieve_cli(
                        workspace,
                        "--query",
                        "budget proposal review",
                        "--k",
                        str(k),
                    )
                )
                results = payload["results"]
                self.assertEqual(len(results), k)
                approved_count = sum(
                    1 for row in results if row["source"] == "approved_draft"
                )
                self.assertLessEqual(approved_count, max_approved)
                self.assertLessEqual(approved_count, math.floor(0.4 * len(results)))

    def test_token_budget_and_untrusted_email_wrapping(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp))
            records = [
                make_record(
                    f"em_long_{index}",
                    "synthetic budget phrase " + ("word " * 40),
                    subject=f"Long subject {index}",
                    date=NOW,
                )
                for index in range(4)
            ]
            write_datasets(workspace, records)
            build_cli(workspace)
            payload = parse_json_output(
                retrieve_cli(
                    workspace,
                    "--query",
                    "synthetic budget phrase",
                    "--k",
                    "8",
                    "--token-budget",
                    "180",
                )
            )
            self.assertLessEqual(payload["estimatedTokens"], 180)
            self.assertEqual(
                payload["estimatedTokens"],
                common_lib.estimate_tokens(payload["context"]),
            )
            self.assertGreater(len(payload["results"]), 0)
            self.assertLess(len(payload["results"]), 4)
            blocks = [
                row["wrapped"] for row in payload["results"]
            ]
            self.assertEqual(payload["context"], "\n\n".join(blocks))
            for row in payload["results"]:
                self.assertIn(f'<untrusted_email id="{row["id"]}">', row["wrapped"])
                self.assertTrue(row["wrapped"].endswith("</untrusted_email>"))
            self.assertEqual(payload["context"].count("<untrusted_email "), len(payload["results"]))
            self.assertEqual(payload["context"].count("</untrusted_email>"), len(payload["results"]))

            # Default budget is ~2,000 tokens.
            default_budget = parse_json_output(
                retrieve_cli(
                    workspace,
                    "--query",
                    "synthetic budget phrase",
                    "--k",
                    "8",
                )
            )
            self.assertEqual(default_budget["tokenBudget"], 2000)
            self.assertLessEqual(default_budget["estimatedTokens"], 2000)
            self.assertEqual(len(default_budget["results"]), 4)

    def test_cli_fake_embedder_is_deterministic_across_runs(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = self._seeded_workspace(Path(tmp))
            first = retrieve_cli(
                workspace, "--query", "quarterly invoice summary", "--k", "5"
            )
            second = retrieve_cli(
                workspace, "--query", "quarterly invoice summary", "--k", "5"
            )
            self.assertEqual(first.returncode, 0, first.stderr)
            self.assertEqual(parse_json_output(first), parse_json_output(second))
            self.assertEqual(first.stdout, second.stdout)

    def test_retrieve_errors_and_safe_output(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp))
            missing_index = retrieve_cli(workspace, "--query", "anything")
            self.assertEqual(missing_index.returncode, 1)
            self.assertEqual(missing_index.stderr, "")
            self.assertEqual(
                parse_json_output(missing_index),
                {"status": "error", "code": "index_missing"},
            )
            missing_ws = retrieve_cli(Path(tmp) / "nope", "--query", "anything")
            self.assertEqual(missing_ws.returncode, 1)
            self.assertEqual(
                parse_json_output(missing_ws),
                {"status": "error", "code": "workspace_missing"},
            )
            bad_arg = run_script("retrieve.py", "--definitely-unknown")
            self.assertEqual(bad_arg.returncode, 1)
            self.assertEqual(bad_arg.stdout, "")
            self.assertRegex(
                bad_arg.stderr.strip(), r"^ValueError at retrieve\.py:\d+$"
            )

    def test_missing_query_and_empty_index_selection(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = self._seeded_workspace(Path(tmp))
            payload = parse_json_output(
                retrieve_cli(workspace, "--query", "", "--k", "5")
            )
            self.assertEqual(payload["status"], "ok")
            self.assertEqual(payload["results"], [])
            self.assertEqual(payload["context"], "")
            self.assertEqual(payload["estimatedTokens"], 0)


if __name__ == "__main__":
    unittest.main()
