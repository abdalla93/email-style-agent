"""Synthetic-fixture tests for Stage 4 stats, thin-data rules, and sampling (ticket 10).

All records are synthetic redacted Safe Zone records. No real mail, addresses,
names, or private values are involved.
"""

from __future__ import annotations

import json
import tempfile
import unittest
from pathlib import Path

from stage2_helpers import (
    make_workspace,
    parse_json_output,
    read_jsonl,
    run_script,
    write_jsonl,
)

import hybrid_common as common_lib  # noqa: E402

NOW = "2026-12-15T00:00:00Z"
PRIVATE_SENTINEL = "PRIVATE-RAW-SENTINEL-9Q4"


def make_record(
    record_id: str,
    body: str,
    *,
    language: str = "en",
    greeting: str = "",
    signoff: str = "",
    subject: str = "Synthetic subject",
    date: str = "2026-11-15T09:30:00+00:00",
    recipient_alias: str = "rcpt_test0001",
    recipient_category: str | None = None,
    source_id: str = "src_outlook_0001",
    incoming_text: str = "",
) -> dict:
    row = {
        "id": record_id,
        "thread_id": f"thr_{record_id}",
        "date": date,
        "language": language,
        "to_count": 1,
        "cc_count": 0,
        "subject": subject,
        "greeting": greeting,
        "body": body,
        "signoff": signoff,
        "is_reply": False,
        "incoming_text": incoming_text,
        "length_words": len(body.split()),
        "recipient_alias": recipient_alias,
        "source_id": source_id,
    }
    if recipient_category is not None:
        row["recipient_category"] = recipient_category
    return row


def write_redacted(workspace: Path, rows: list[dict]) -> None:
    write_jsonl(workspace / "data" / "safe" / "emails_redacted.jsonl", rows)


def run_stats(workspace: Path, *extra: str):
    args = [
        "stats.py",
        "--workspace",
        str(workspace),
        "--now",
        NOW,
        "--seed",
        "7",
    ]
    args.extend(extra)
    return run_script(*args)


def write_private_sentinels(workspace: Path) -> None:
    raw = workspace / "data" / "private" / "raw" / "secret.eml"
    raw.parent.mkdir(parents=True, exist_ok=True)
    raw.write_text(f"Subject: {PRIVATE_SENTINEL}\n\n{PRIVATE_SENTINEL}\n", encoding="utf-8")
    (workspace / "data" / "private" / "facts.json").write_text(
        json.dumps({"name": PRIVATE_SENTINEL}), encoding="utf-8"
    )
    (workspace / "data" / "private" / "maps").mkdir(parents=True, exist_ok=True)
    (workspace / "data" / "private" / "maps" / "names.txt").write_text(
        PRIVATE_SENTINEL + "\n", encoding="utf-8"
    )


class EnglishStatsFixtureTests(unittest.TestCase):
    def test_stats_aggregates_known_english_fixture(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp))
            write_private_sentinels(workspace)
            rows = [
                make_record(
                    "em_en_1",
                    "Hello <PERSON_1>, please review the attached plan.\n\n"
                    "Can we meet on Sunday? Thanks!",
                    greeting="Dear <PERSON_1>,",
                    signoff="Best regards,\n<ME>",
                    date="2026-12-01T09:00:00+00:00",
                ),
                make_record(
                    "em_en_2",
                    "Quick note about the report. No questions here.",
                    greeting="Hi <PERSON_1>,",
                    signoff="Thanks,\n<ME>",
                    date="2020-01-01T09:00:00+00:00",
                ),
                make_record(
                    "em_en_3",
                    "Following up on the invoice 😊\n\n"
                    "Is payment ready? Let me know!\n\nThanks.",
                    greeting="Dear <PERSON_1>,",
                    signoff="Best regards,\n<ME>",
                    date="2025-06-15T09:00:00+00:00",
                ),
                make_record(
                    "em_en_4",
                    " ".join(["word"] * 159 + ["word?"]),
                    date="2024-03-01T09:00:00+00:00",
                ),
            ]
            write_redacted(workspace, rows)
            result = run_stats(workspace, "--mode", "full")
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(result.stderr, "")
            payload = parse_json_output(result)
            self.assertEqual(payload["status"], "ok")
            self.assertEqual(payload["schema"], 1)
            self.assertEqual(payload["seed"], 7)
            self.assertEqual(payload["mode"], "full")
            self.assertTrue(payload["holdoutExcluded"])
            self.assertEqual(
                payload["thresholds"],
                {
                    "thinBelowEmails": 150,
                    "tooThinBelowEmails": 40,
                    "shortEmailWords": 150,
                    "sampleTargetFull": 150,
                    "sampleTargetQuick": 40,
                    "recencyHalfLifeDays": 365.25,
                },
            )

            en = payload["languages"]["en"]
            self.assertEqual(en["emailCount"], 4)
            self.assertEqual(en["dateRange"], {"from": "2020-01-01", "to": "2026-12-01"})
            self.assertTrue(en["thin"])
            self.assertTrue(en["tooThin"])
            self.assertEqual(en["thinState"], "too_thin")
            self.assertTrue(any("40" in note for note in en["notes"]))

            words = en["length"]["wordCount"]
            self.assertEqual(words["min"], 8)
            self.assertEqual(words["p10"], 9.5)
            self.assertEqual(words["p50"], 13)
            self.assertEqual(words["p90"], 115.9)
            self.assertEqual(words["max"], 160)
            self.assertEqual(words["mean"], 48.5)
            paragraphs = en["length"]["paragraphCount"]
            self.assertEqual(paragraphs["p50"], 1.5)
            self.assertEqual(paragraphs["max"], 3)
            self.assertEqual(paragraphs["mean"], 1.75)

            self.assertEqual(en["greetings"]["withGreeting"], 3)
            self.assertEqual(en["greetings"]["share"], 0.75)
            self.assertEqual(
                en["greetings"]["top"][0],
                {"text": "Dear <PERSON_1>,", "count": 2, "share": 0.5},
            )
            self.assertEqual(
                en["greetings"]["top"][1],
                {"text": "Hi <PERSON_1>,", "count": 1, "share": 0.25},
            )
            self.assertEqual(en["signoffs"]["withSignoff"], 3)
            self.assertEqual(
                en["signoffs"]["top"][0],
                {"text": "Best regards, <ME>", "count": 2, "share": 0.5},
            )

            self.assertEqual(en["questions"]["emailsWithQuestion"], 3)
            self.assertEqual(en["questions"]["rate"], 0.75)
            self.assertEqual(en["questions"]["questionMarks"], 3)
            self.assertEqual(en["questions"]["marksPerEmail"], 0.75)

            self.assertEqual(en["punctuation"]["exclamation"]["count"], 2)
            self.assertEqual(en["punctuation"]["exclamation"]["perEmail"], 0.5)
            self.assertEqual(en["punctuation"]["comma"]["count"], 1)
            self.assertEqual(en["punctuation"]["question"]["count"], 3)
            self.assertEqual(en["punctuation"]["period"]["count"], 4)
            self.assertEqual(en["punctuation"]["arabicComma"]["count"], 0)
            self.assertEqual(en["punctuation"]["ellipsis"]["count"], 0)

            self.assertEqual(en["emoji"]["count"], 1)
            self.assertEqual(en["emoji"]["emails"], 1)
            self.assertEqual(en["emoji"]["share"], 0.25)
            self.assertEqual(en["emoji"]["top"], [{"emoji": "😊", "count": 1}])

            noise = en["noise"]
            self.assertEqual(noise["shortEmailThresholdWords"], 150)
            self.assertEqual(noise["shortEmails"], 3)
            self.assertEqual(noise["shortShare"], 0.75)
            self.assertTrue(noise["noisy"])
            self.assertTrue(noise["notes"])

            weights = [
                common_lib.recency_weight(row["date"], NOW) for row in rows
            ]
            total_weight = sum(weights)
            expected_mean = sum(
                weight * len(row["body"].split())
                for weight, row in zip(weights, rows)
            ) / total_weight
            recency = en["recencyWeighted"]
            self.assertEqual(recency["halfLifeDays"], 365.25)
            self.assertEqual(recency["now"], NOW)
            self.assertAlmostEqual(recency["totalWeight"], round(total_weight, 4), places=4)
            self.assertAlmostEqual(
                recency["meanWords"], round(expected_mean, 2), places=2
            )
            self.assertEqual(recency["topGreeting"], "Dear <PERSON_1>,")
            self.assertEqual(recency["topSignoff"], "Best regards, <ME>")
            self.assertGreater(recency["recent12MonthsShare"], 0.0)
            self.assertLess(recency["recent12MonthsShare"], 1.0)

            # Only English records belong to the English bucket; empty buckets
            # still expose the stable shape.
            ar = payload["languages"]["ar"]
            self.assertEqual(ar["emailCount"], 0)
            self.assertEqual(ar["length"]["wordCount"]["p50"], 0)
            self.assertEqual(ar["greetings"]["top"], [])
            self.assertEqual(ar["thinState"], "too_thin")

            # Only aggregates go to data/safe/stats/; no body text and no
            # Private Zone values appear anywhere.
            stats_dir = workspace / "data" / "safe" / "stats"
            stats_files = sorted(p.name for p in stats_dir.iterdir() if p.is_file())
            self.assertEqual(stats_files, ["stats.json"])
            saved = (stats_dir / "stats.json").read_text(encoding="utf-8")
            self.assertNotIn("Following up on the invoice", saved)
            self.assertNotIn("please review the attached plan", saved)
            self.assertNotIn(PRIVATE_SENTINEL, saved)
            self.assertNotIn(PRIVATE_SENTINEL, result.stdout + result.stderr)
            parsed_saved = json.loads(saved)
            self.assertEqual(parsed_saved["languages"]["en"]["emailCount"], 4)

            # The stratified sample lives outside stats/ in the Safe Zone and
            # contains only redacted fields of the chosen language.
            sample_path = workspace / "data" / "safe" / "samples" / "en.jsonl"
            self.assertTrue(sample_path.is_file())
            sample_rows = read_jsonl(sample_path)
            self.assertEqual([row["id"] for row in sample_rows], [r["id"] for r in rows])
            for row in sample_rows:
                self.assertEqual(row["language"], "en")
                self.assertNotIn("incoming_text", row)
                self.assertNotIn("recipient_alias", row)
                self.assertNotIn(PRIVATE_SENTINEL, json.dumps(row, ensure_ascii=False))
            self.assertFalse(
                any(PRIVATE_SENTINEL in p.read_text(encoding="utf-8")
                    for p in (workspace / "data" / "safe").rglob("*")
                    if p.is_file())
            )
            self.assertEqual(payload["samples"]["en"]["count"], 4)
            self.assertEqual(payload["samples"]["en"]["target"], 150)
            self.assertFalse(payload["samples"]["en"]["provisional"])
            self.assertEqual(payload["samples"]["en"]["seed"], 7)
            self.assertEqual(payload["samples"]["en"]["path"], "data/safe/samples/en.jsonl")


class ArabicHabitFixtureTests(unittest.TestCase):
    def test_stats_arabic_script_habits_fixture(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp))
            write_private_sentinels(workspace)
            arabic_body = (
                "تحية طيبة أستاذ <PERSON_1>،\n\n"
                "مَرْحَبًا مـــرحبا، عندنا ٣ بنود في الفاتورة؟ "
                "د. <PERSON_1> راجع meeting و email و PDF، "
                "وكتب ميتنج وإيميل يا 7abibi 5alas."
            )
            english_body = "Plain English body without any Arabic habits."
            rows = [
                make_record(
                    "em_ar_1",
                    arabic_body,
                    language="ar",
                    greeting="تحية طيبة <PERSON_1>،",
                    signoff="مع التحية،\n<ME>",
                    date="2026-10-01T09:00:00+00:00",
                ),
                make_record(
                    "em_en_1",
                    english_body,
                    language="en",
                    date="2026-10-02T09:00:00+00:00",
                ),
            ]
            write_redacted(workspace, rows)
            result = run_stats(workspace, "--mode", "full")
            self.assertEqual(result.returncode, 0, result.stderr)
            payload = parse_json_output(result)
            ar = payload["languages"]["ar"]
            self.assertEqual(ar["emailCount"], 1)
            self.assertEqual(
                ar["greetings"]["top"][0]["text"], "تحية طيبة <PERSON_1>،"
            )
            habits = ar["arabicHabits"]
            self.assertIsNotNone(habits)
            self.assertNotIn("arabicHabits", payload["languages"]["en"])

            digits = habits["digits"]
            self.assertEqual(digits["arabicIndic"], 1)
            self.assertEqual(digits["persian"], 0)
            # Placeholder <PERSON_1> digits must be stripped before counting.
            self.assertEqual(digits["ascii"], 0)
            self.assertEqual(digits["dominant"], "arabic_indic")
            self.assertEqual(digits["emailsWithArabicIndic"], 1)

            punctuation = habits["punctuation"]
            self.assertGreaterEqual(punctuation["arabicComma"], 2)
            self.assertEqual(punctuation["asciiComma"], 0)
            self.assertEqual(punctuation["arabicQuestion"], 1)
            self.assertEqual(punctuation["asciiQuestion"], 0)
            self.assertEqual(punctuation["commaStyle"], "arabic")
            self.assertEqual(punctuation["questionStyle"], "arabic")

            honorifics = habits["honorifics"]
            self.assertGreaterEqual(honorifics["count"], 2)
            self.assertEqual(honorifics["emails"], 1)
            tokens = {entry["text"]: entry["count"] for entry in honorifics["tokens"]}
            self.assertEqual(tokens.get("أستاذ"), 1)
            self.assertEqual(tokens.get("د."), 1)

            self.assertGreaterEqual(habits["tashkeel"]["marks"], 4)
            self.assertEqual(habits["tashkeel"]["emails"], 1)
            self.assertEqual(habits["tatweel"]["marks"], 3)
            self.assertEqual(habits["tatweel"]["emails"], 1)

            arabizi = habits["arabizi"]
            self.assertEqual(arabizi["tokens"], 2)
            self.assertEqual(arabizi["emails"], 1)
            self.assertEqual(arabizi["share"], 1.0)
            arabizi_tokens = {entry["token"]: entry["count"] for entry in arabizi["topTokens"]}
            self.assertEqual(arabizi_tokens.get("7abibi"), 1)
            self.assertEqual(arabizi_tokens.get("5alas"), 1)

            code = habits["codeSwitching"]
            self.assertEqual(code["emailsWithLatin"], 1)
            self.assertEqual(code["share"], 1.0)
            self.assertEqual(code["latinTokens"], 3)
            self.assertEqual(code["byKind"]["business"], 1)
            self.assertEqual(code["byKind"]["technical"], 1)
            self.assertEqual(code["byKind"]["abbreviations"], 1)
            self.assertEqual(code["byKind"]["general"], 0)
            terms = {entry["term"]: entry["kind"] for entry in code["topTerms"]}
            self.assertEqual(terms.get("meeting"), "business")
            self.assertEqual(terms.get("email"), "technical")
            self.assertEqual(terms.get("pdf"), "abbreviations")
            self.assertEqual(code["latinScript"]["tokens"], 3)
            self.assertEqual(code["transliterated"]["tokens"], 2)
            self.assertEqual(code["transliterated"]["emails"], 1)
            transliterated = {
                entry["term"]: entry["count"]
                for entry in code["transliterated"]["topTerms"]
            }
            self.assertEqual(transliterated.get("ميتنج"), 1)
            self.assertEqual(transliterated.get("إيميل"), 1)

            # Arabic sample contains only the Arabic language record.
            sample_rows = read_jsonl(workspace / "data" / "safe" / "samples" / "ar.jsonl")
            self.assertEqual([row["id"] for row in sample_rows], ["em_ar_1"])
            self.assertEqual(sample_rows[0]["language"], "ar")
            self.assertNotIn("Plain English body", json.dumps(sample_rows, ensure_ascii=False))


class ThinDataTests(unittest.TestCase):
    def _rows(self, language: str, count: int, prefix: str) -> list[dict]:
        rows = []
        for index in range(count):
            year = 2021 + (index % 5)
            rows.append(
                make_record(
                    f"{prefix}_{index:04d}",
                    f"Synthetic body number {index} with a short note.",
                    language=language,
                    greeting="Hello <PERSON_1>," if language == "en" else "مرحبا <PERSON_1>،",
                    signoff="Thanks,\n<ME>" if language == "en" else "شكرا،\n<ME>",
                    date=f"{year}-06-01T09:00:00+00:00",
                    recipient_category="client" if index % 2 == 0 else "manager",
                )
            )
        return rows

    def test_thin_thresholds_at_39_40_149_150(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp))
            rows = (
                self._rows("en", 39, "em_en")
                + self._rows("ar", 149, "em_ar")
                + self._rows("mixed", 1, "em_mx")
            )
            write_redacted(workspace, rows)
            result = run_stats(workspace)
            self.assertEqual(result.returncode, 0, result.stderr)
            payload = parse_json_output(result)
            en = payload["languages"]["en"]
            self.assertEqual(en["emailCount"], 39)
            self.assertTrue(en["thin"])
            self.assertTrue(en["tooThin"])
            self.assertEqual(en["thinState"], "too_thin")
            self.assertTrue(any("defaults" in note.lower() for note in en["notes"]))
            self.assertTrue(any("feedback" in note.lower() for note in en["notes"]))

            ar = payload["languages"]["ar"]
            self.assertEqual(ar["emailCount"], 149)
            self.assertTrue(ar["thin"])
            self.assertFalse(ar["tooThin"])
            self.assertEqual(ar["thinState"], "thin")
            self.assertTrue(any("150" in note for note in ar["notes"]))
            self.assertTrue(any("more" in note.lower() for note in ar["notes"]))

        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp))
            rows = self._rows("en", 150, "em_en") + self._rows("ar", 40, "em_ar")
            write_redacted(workspace, rows)
            result = run_stats(workspace)
            self.assertEqual(result.returncode, 0, result.stderr)
            payload = parse_json_output(result)
            en = payload["languages"]["en"]
            self.assertEqual(en["emailCount"], 150)
            self.assertFalse(en["thin"])
            self.assertFalse(en["tooThin"])
            self.assertEqual(en["thinState"], "ok")
            self.assertEqual(en["notes"], [])
            ar = payload["languages"]["ar"]
            self.assertEqual(ar["emailCount"], 40)
            self.assertTrue(ar["thin"])
            self.assertFalse(ar["tooThin"])
            self.assertEqual(ar["thinState"], "thin")
            # Synthetic short bodies (all < 150 words) are flagged as noisy.
            self.assertTrue(en["noise"]["noisy"])
            self.assertEqual(en["noise"]["shortEmails"], 150)

    def test_noise_flag_clears_when_all_emails_are_long(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp))
            long_body = " ".join(["word"] * 155)
            rows = [
                make_record(f"em_en_{index}", long_body, language="en")
                for index in range(3)
            ]
            write_redacted(workspace, rows)
            result = run_stats(workspace)
            self.assertEqual(result.returncode, 0, result.stderr)
            payload = parse_json_output(result)
            noise = payload["languages"]["en"]["noise"]
            self.assertEqual(noise["shortEmails"], 0)
            self.assertFalse(noise["noisy"])
            self.assertEqual(noise["notes"], [])


class SamplingTests(unittest.TestCase):
    def _corpus(self) -> list[dict]:
        rows: list[dict] = []
        years = [2021, 2022, 2023, 2024, 2025, 2026]
        categories = ["client", "manager", None]
        lengths = [
            ("short", "Synthetic short body with few words."),
            ("medium", " ".join(["Synthetic"] * 80)),
            ("long", " ".join(["Synthetic"] * 170)),
        ]
        counter = 0
        for year in years:
            for category in categories:
                for length_name, body in lengths:
                    for repeat in range(4):
                        counter += 1
                        rows.append(
                            make_record(
                                f"em_en_{counter:04d}",
                                f"{body} EN-SAMPLE-SENTINEL-{counter}",
                                language="en",
                                greeting="Hello <PERSON_1>,",
                                signoff="Best regards,\n<ME>",
                                date=f"{year}-03-{1 + (repeat % 20):02d}T09:00:00+00:00",
                                recipient_category=category,
                            )
                        )
        for index in range(5):
            rows.append(
                make_record(
                    f"em_ar_{index:04d}",
                    f"نص عربي تجريبي AR-SAMPLE-SENTINEL-{index}",
                    language="ar",
                    greeting="مرحبا <PERSON_1>،",
                    signoff="مع التحية،\n<ME>",
                    date=f"{2022 + index}-04-01T09:00:00+00:00",
                    recipient_category="client",
                )
            )
        for index in range(3):
            rows.append(
                make_record(
                    f"em_mx_{index:04d}",
                    f"Mixed body EN-AR-SAMPLE-SENTINEL-{index}",
                    language="mixed",
                    date="2024-05-01T09:00:00+00:00",
                )
            )
        return rows

    def test_stratified_sample_is_seeded_language_separated_and_redacted_only(self):
        rows = self._corpus()
        en_ids = {row["id"] for row in rows if row["language"] == "en"}
        ar_ids = {row["id"] for row in rows if row["language"] == "ar"}
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp))
            write_private_sentinels(workspace)
            write_redacted(workspace, rows)

            first = run_stats(workspace, "--seed", "123", "--mode", "full")
            self.assertEqual(first.returncode, 0, first.stderr)
            payload_one = parse_json_output(first)
            self.assertEqual(payload_one["seed"], 123)
            self.assertEqual(payload_one["samples"]["en"]["count"], 150)
            self.assertEqual(payload_one["samples"]["en"]["target"], 150)
            self.assertFalse(payload_one["samples"]["en"]["provisional"])
            self.assertEqual(payload_one["samples"]["ar"]["count"], 5)
            self.assertEqual(payload_one["samples"]["ar"]["target"], 150)

            sample_en_path = workspace / "data" / "safe" / "samples" / "en.jsonl"
            sample_ar_path = workspace / "data" / "safe" / "samples" / "ar.jsonl"
            en_sample = read_jsonl(sample_en_path)
            ar_sample = read_jsonl(sample_ar_path)
            self.assertEqual(len(en_sample), 150)
            self.assertTrue(all(row["id"] in en_ids for row in en_sample))
            self.assertTrue(all(row["language"] == "en" for row in en_sample))
            self.assertEqual({row["id"] for row in ar_sample}, ar_ids)
            self.assertTrue(all(row["language"] == "ar" for row in ar_sample))
            en_text = sample_en_path.read_text(encoding="utf-8")
            self.assertIn("EN-SAMPLE-SENTINEL", en_text)
            self.assertNotIn("AR-SAMPLE-SENTINEL", en_text)
            self.assertNotIn("Mixed body", en_text)
            self.assertNotIn("em_ar_", en_text)
            self.assertNotIn("em_mx_", en_text)
            self.assertNotIn(PRIVATE_SENTINEL, en_text)
            ar_text = sample_ar_path.read_text(encoding="utf-8")
            self.assertNotIn("EN-SAMPLE-SENTINEL", ar_text)
            self.assertNotIn(PRIVATE_SENTINEL, ar_text)

            # Selection covers years, categories, and length buckets.
            self.assertEqual(
                {row["year"] for row in en_sample},
                {"2021", "2022", "2023", "2024", "2025", "2026"},
            )
            self.assertEqual(
                {row["recipient_category"] for row in en_sample},
                {"client", "manager", "uncategorized"},
            )
            self.assertEqual(
                {row["length_bucket"] for row in en_sample},
                {"short", "medium", "long"},
            )
            allowed_fields = {
                "id",
                "date",
                "year",
                "recipient_category",
                "length_bucket",
                "length_words",
                "language",
                "subject",
                "greeting",
                "body",
                "signoff",
            }
            for row in en_sample:
                self.assertTrue(set(row.keys()) <= allowed_fields)
                self.assertNotIn("incoming_text", row)
                self.assertNotIn("recipient_alias", row)

            # Same seed reproduces the same sample even when records are written
            # in a different input order; another seed selects a different set.
            first_ids = [row["id"] for row in en_sample]
            write_redacted(workspace, list(reversed(rows)))
            second = run_stats(workspace, "--seed", "123", "--mode", "full")
            self.assertEqual(second.returncode, 0, second.stderr)
            second_ids = [row["id"] for row in read_jsonl(sample_en_path)]
            self.assertEqual(first_ids, second_ids)
            third = run_stats(workspace, "--seed", "999", "--mode", "full")
            self.assertEqual(third.returncode, 0, third.stderr)
            third_ids = [row["id"] for row in read_jsonl(sample_en_path)]
            self.assertNotEqual(first_ids, third_ids)
            self.assertEqual(len(third_ids), 150)

    def test_quick_mode_marks_samples_provisional_and_keeps_small_samples_whole(self):
        rows = self._corpus()
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp))
            write_redacted(workspace, rows)
            result = run_stats(workspace, "--seed", "55", "--mode", "quick")
            self.assertEqual(result.returncode, 0, result.stderr)
            payload = parse_json_output(result)
            self.assertEqual(payload["mode"], "quick")
            self.assertEqual(payload["samples"]["en"]["count"], 40)
            self.assertEqual(payload["samples"]["en"]["target"], 40)
            self.assertTrue(payload["samples"]["en"]["provisional"])
            self.assertEqual(payload["samples"]["ar"]["count"], 5)
            self.assertTrue(payload["samples"]["ar"]["provisional"])
            sample_en = read_jsonl(workspace / "data" / "safe" / "samples" / "en.jsonl")
            self.assertEqual(len(sample_en), 40)
            self.assertTrue(all(row["language"] == "en" for row in sample_en))
            self.assertEqual(
                payload["samples"]["en"]["path"], "data/safe/samples/en.jsonl"
            )


class StatsErrorsAndNoLeakTests(unittest.TestCase):
    def test_missing_workspace_and_no_emails_errors(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp))
            result = run_script(
                "stats.py",
                "--workspace",
                str(Path(tmp) / "missing"),
                "--now",
                NOW,
            )
            self.assertEqual(result.returncode, 1)
            payload = parse_json_output(result)
            self.assertEqual(payload["status"], "error")
            self.assertEqual(payload["code"], "workspace_missing")

            empty = run_stats(workspace)
            self.assertEqual(empty.returncode, 1)
            payload = parse_json_output(empty)
            self.assertEqual(payload["status"], "error")
            self.assertEqual(payload["code"], "no_emails")

            write_redacted(workspace, [])
            empty_rows = run_stats(workspace)
            self.assertEqual(empty_rows.returncode, 1)
            self.assertEqual(parse_json_output(empty_rows)["code"], "no_emails")

    def test_invalid_arguments_emit_safe_failure_line(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp))
            write_redacted(workspace, [make_record("em_en_1", "Hello world.")])
            result = run_script(
                "stats.py",
                "--workspace",
                str(workspace),
                "--bogus-flag",
                PRIVATE_SENTINEL,
            )
            self.assertNotEqual(result.returncode, 0)
            self.assertNotIn(PRIVATE_SENTINEL, result.stdout + result.stderr)
            self.assertRegex(
                result.stderr.strip(),
                r"^[A-Za-z_][A-Za-z0-9_]* at [^:\r\n]+:\d+$",
            )


if __name__ == "__main__":
    unittest.main()
