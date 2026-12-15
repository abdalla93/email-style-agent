"""Synthetic-fixture tests for ticket 20: suggestion feedback loop + Lessons.

Covers Answer Bank count/recency updates on accepted Suggestions, custom answer
redaction/classification (LOW Safe Zone, MASKED private facts only, NEVER STORE
never persisted), rank drop after 3+ topic rejections, value-change dates and
newest-first ordering, re-extraction reconciliation, Lesson generalization
rules (explicit always/never/from now on or 2+ pattern), pending confirmation
accept/decline, conflict supersession + CHANGELOG, snapshots, one-line
summaries, and no-leak assertions.
"""

from __future__ import annotations

import json
import tempfile
import unittest
from pathlib import Path

from stage2_helpers import (
    make_iban,
    make_workspace,
    parse_json_output,
    run_script,
    write_identity_sources,
    write_jsonl,
)

import test_learning as learning_tests

NOW = "2026-12-15T00:00:00Z"
LATER = "2026-12-20T10:00:00Z"
LATER2 = "2026-12-21T10:00:00Z"
OWN_ADDRESS = "me@corp-synth.test"

MASKED_AMOUNT = "EGP 48,500.75-AMOUNT-SENTINEL"
MASKED_AMOUNT_CUSTOM = "48,500 EGP"
MASKED_DATE = "17 March 2027-DATE-SENTINEL"
MASKED_DATE_CUSTOM = "12 March 2026"
MASKED_PERSON = "Person-Sentinel-4242"
CUSTOM_PERSON = "Karim Zylophone"
CUSTOM_EMAIL = "karim.private@example.org"
CUSTOM_PASSWORD = "hunter2-PASSWORD-SENTINEL"
PRIVATE_RAW_SENTINEL = "PRIVATE-RAW-SENTINEL-9Q4"
EXISTING_FACT_SENTINEL = "EXISTING-FACT-SENTINEL-5555"
NEVER_IBAN = make_iban("EG", "0019000500000000263180002")
NEVER_CARD = "4111111111111111"
NEVER_ID = "1234567890123"

ALL_REAL_SENTINELS = [
    MASKED_AMOUNT,
    MASKED_DATE,
    MASKED_PERSON,
    CUSTOM_PERSON,
    "Zylophone",
    CUSTOM_EMAIL,
    CUSTOM_PASSWORD,
    PRIVATE_RAW_SENTINEL,
    EXISTING_FACT_SENTINEL,
    NEVER_IBAN,
    NEVER_CARD,
    NEVER_ID,
    MASKED_AMOUNT_CUSTOM,
    MASKED_DATE_CUSTOM,
]


def make_record(
    record_id: str,
    *,
    language: str = "en",
    body: str,
    recipient_alias: str = "rcpt_client_a",
    recipient_category: str = "client",
    source_id: str = "src_outlook_0001",
    date: str = "2026-09-10T09:30:00+00:00",
) -> dict:
    return {
        "id": record_id,
        "thread_id": f"thr_{record_id}",
        "date": date,
        "language": language,
        "to_count": 1,
        "cc_count": 0,
        "subject": "Synthetic subject",
        "greeting": "Dear <PERSON_1>,",
        "body": body,
        "signoff": "Best regards,",
        "is_reply": False,
        "incoming_text": "",
        "length_words": len(body.split()),
        "recipient_alias": recipient_alias,
        "recipient_category": recipient_category,
        "source_id": source_id,
    }


def write_private_sentinels(workspace: Path) -> None:
    (workspace / "data/private/raw/secret.eml").write_text(
        f"Subject: {PRIVATE_RAW_SENTINEL}\n\n{PRIVATE_RAW_SENTINEL}\n",
        encoding="utf-8",
    )
    (workspace / "data/private/facts.json").write_text(
        json.dumps({"realName": EXISTING_FACT_SENTINEL}), encoding="utf-8"
    )
    placeholder_map = {
        "schema": 1,
        "placeholders": {
            "<AMOUNT_1>": {"kind": "amount", "real": MASKED_AMOUNT},
            "<DATE_1>": {"kind": "date", "real": MASKED_DATE},
            "<PERSON_1>": {"kind": "person", "real": MASKED_PERSON},
        },
    }
    (workspace / "data/private/maps/placeholder_map.json").write_text(
        json.dumps(placeholder_map, ensure_ascii=False), encoding="utf-8"
    )
    write_identity_sources(
        workspace,
        my_names=["Mira Hanna"],
        display_names=["Mira Hanna"],
        own_addresses=[OWN_ADDRESS],
    )


def synthetic_corpus(workspace: Path) -> None:
    records = [
        make_record(
            "em_en_01",
            date="2026-09-10T09:30:00+00:00",
            body=(
                "I will deliver the report within 3 weeks. "
                "Our policy is no refunds after delivery. "
                "The quote for the project is <AMOUNT_1>. "
                "The deadline is <DATE_1>. "
                "I will send the signed contract right away."
            ),
        ),
        make_record(
            "em_en_02",
            date="2026-01-10T09:30:00+00:00",
            body="I will deliver the report within 5 weeks.",
        ),
        make_record(
            "em_en_03",
            date="2026-10-05T09:30:00+00:00",
            recipient_alias="rcpt_manager_b",
            recipient_category="manager",
            source_id="src_outlook_0002",
            body=(
                "I will deliver the report within 4 weeks. "
                "Payment is due on delivery."
            ),
        ),
        make_record(
            "em_ar_01",
            language="ar",
            date="2026-11-01T09:30:00+00:00",
            recipient_alias="rcpt_ar_client",
            body="سنقوم بالتسليم خلال 3 أسابيع.",
        ),
    ]
    write_jsonl(workspace / "data/safe/emails_redacted.jsonl", records)
    write_jsonl(workspace / "data/safe/holdout_redacted.jsonl", [])


def extract(workspace: Path, now: str = NOW) -> None:
    result = run_script(
        "answer_bank.py",
        "--workspace",
        str(workspace),
        "--action",
        "extract",
        "--now",
        now,
    )
    if result.returncode != 0:
        raise AssertionError(f"extract failed: {result.stderr} {result.stdout}")


def make_extracted_workspace(tmp: str, *, now: str = NOW) -> Path:
    workspace = make_workspace(Path(tmp), addresses=[OWN_ADDRESS])
    write_private_sentinels(workspace)
    synthetic_corpus(workspace)
    extract(workspace, now=now)
    return workspace


def run_feedback(workspace: Path, payload: dict, *, now: str = LATER, private_name: str = "sf-input.json"):
    input_path = workspace / "data/private" / private_name
    input_path.parent.mkdir(parents=True, exist_ok=True)
    input_path.write_text(json.dumps(payload, ensure_ascii=False), encoding="utf-8")
    result = run_script(
        "suggestion_feedback.py",
        "--workspace",
        str(workspace),
        "--input-file",
        str(input_path),
        "--now",
        now,
    )
    input_path.unlink(missing_ok=True)
    return result, parse_json_output(result)


def suggest(workspace: Path, *, query: str, recipient: str = "rcpt_client_a", lang: str = "en", now: str = LATER):
    result = run_script(
        "suggest.py",
        "--workspace",
        str(workspace),
        "--lang",
        lang,
        "--query",
        query,
        "--recipient",
        recipient,
        "--now",
        now,
    )
    if result.returncode != 0:
        raise AssertionError(f"suggest failed: {result.stderr} {result.stdout}")
    return parse_json_output(result)


def load_bank(workspace: Path) -> list[dict]:
    rows = []
    for line in (workspace / "profile/answer_bank.jsonl").read_text(encoding="utf-8").splitlines():
        if line.strip():
            rows.append(json.loads(line))
    return rows


def walk_text(root: Path, *, skip_private: bool = False) -> str:
    parts: list[str] = []
    private_root = root / "data" / "private"
    for path in sorted(root.rglob("*")):
        if not path.is_file():
            continue
        if skip_private and path.is_relative_to(private_root):
            continue
        if path.suffix.lower() in {".sqlite", ".pyc"}:
            continue
        try:
            parts.append(path.read_text(encoding="utf-8"))
        except (OSError, UnicodeDecodeError):
            continue
    return "\n".join(parts)


def find_entry(entries: list[dict], entry_id: str) -> dict:
    return next(entry for entry in entries if entry.get("id") == entry_id)


def find_topic_entry(entries: list[dict], topic: str, *, lang: str = "en", sensitivity: str | None = None) -> dict:
    matches = [
        entry
        for entry in entries
        if entry.get("topic") == topic
        and entry.get("lang") == lang
        and (sensitivity is None or entry.get("sensitivity") == sensitivity)
    ]
    if not matches:
        raise AssertionError(f"no entry for {topic}/{lang}")
    return matches[0]


class SuggestionFeedbackTests(unittest.TestCase):
    def test_accept_raises_count_and_recency_with_change_date_snapshot_and_changelog(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_extracted_workspace(tmp)
            entries = load_bank(workspace)
            duration = find_topic_entry(entries, "durations")
            before_value = next(
                value for value in duration["values_seen"] if value["value"] == "within 5 weeks"
            )
            before_count = before_value["count"]
            before_last = before_value["last_used"]
            bank_before = (workspace / "profile/answer_bank.jsonl").read_text(encoding="utf-8")

            proc, output = run_feedback(
                workspace,
                {
                    "language": "en",
                    "recipient": "rcpt_client_a",
                    "events": [
                        {
                            "kind": "suggestion_accepted",
                            "entryId": duration["id"],
                            "topic": "durations",
                            "sensitivity": "LOW",
                            "value": "within 5 weeks",
                            "source": "same_recipient",
                            "recipient": "rcpt_client_a",
                        }
                    ],
                },
            )
            self.assertEqual(proc.returncode, 0, proc.stderr + proc.stdout)
            self.assertEqual(output["status"], "ok")
            result = output["result"]
            self.assertEqual(result["action"], "suggestion_feedback")
            self.assertNotIn("\n", result["summary"])
            self.assertTrue(result["summary"].startswith("Suggestion feedback:"))
            self.assertEqual(result["counts"]["accepted"], 1)
            self.assertIn("accepted 1 value", result["summary"])

            # Snapshot predates the change; CHANGELOG shows the one-line summary.
            snapshot_dir = workspace / result["snapshotPath"]
            self.assertTrue(snapshot_dir.is_dir())
            self.assertEqual(
                (snapshot_dir / "answer_bank.jsonl").read_text(encoding="utf-8"),
                bank_before,
            )
            changelog = (workspace / "profile/CHANGELOG.md").read_text(encoding="utf-8")
            self.assertIn(result["summary"], changelog)
            feedback_rows = [
                json.loads(line)
                for line in (workspace / "feedback/suggestion_feedback.jsonl")
                .read_text(encoding="utf-8")
                .splitlines()
                if line.strip()
            ]
            self.assertEqual(len(feedback_rows), 1)
            self.assertEqual(feedback_rows[0]["summary"], result["summary"])
            self.assertNotIn(
                "\n", feedback_rows[0]["summary"]
            )

            # Value count + recency raised, entry count/recency updated.
            entries = load_bank(workspace)
            updated = find_entry(entries, duration["id"])
            value = next(v for v in updated["values_seen"] if v["value"] == "within 5 weeks")
            self.assertEqual(value["count"], before_count + 1)
            self.assertEqual(value["last_used"], LATER)
            self.assertEqual(value["first_used"], before_value["first_used"])
            self.assertEqual(updated["last_used"], LATER)
            self.assertEqual(updated["count"], duration["count"] + 1)
            self.assertEqual(value["feedbackCount"], 1)
            self.assertIn("app_feedback", value["source_ids"])
            # Newest value first in the stored bank + recorded change date.
            self.assertEqual(updated["values_seen"][0]["value"], "within 5 weeks")
            self.assertEqual(updated["change"]["from"], "within 3 weeks")
            self.assertEqual(updated["change"]["to"], "within 5 weeks")
            self.assertEqual(updated["change"]["date"], LATER)
            self.assertEqual(updated["valueChanges"][-1]["date"], LATER)
            state = json.loads(
                (workspace / "profile/answer_bank_state.json").read_text(encoding="utf-8")
            )
            self.assertEqual(state["updatedAt"], LATER)
            self.assertEqual(state["counts"]["entries"], len(entries))

            # suggest.py shows the new value newest-first with change date.
            suggested = suggest(
                workspace, query="delivery report timeline", now=LATER
            )
            duration_suggestion = next(
                item
                for item in suggested["suggestions"]
                if item["topic"] == "durations"
                and "deliver the report" in item["answer_pattern"]
            )
            self.assertEqual(duration_suggestion["values"][0]["value"], "within 5 weeks")
            self.assertEqual(duration_suggestion["values"][0]["count"], before_count + 1)
            self.assertNotEqual(before_last, value["last_used"])
            self.assertTrue(duration_suggestion["changed"])
            self.assertEqual(duration_suggestion["change"]["from"], "within 3 weeks")
            self.assertEqual(duration_suggestion["change"]["to"], "within 5 weeks")
            self.assertEqual(duration_suggestion["change"]["date"], LATER)
            self.assertIn("Value changed", duration_suggestion["change_note"])

    def test_custom_answers_low_masked_never_store_and_no_leak(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_extracted_workspace(tmp)
            payload = {
                "language": "en",
                "recipient": "rcpt_client_a",
                "custom": [
                    {"topic": "durations", "text": "within 6 weeks"},
                    {
                        "topic": "quotes_prices",
                        "text": f"The quote is {MASKED_AMOUNT_CUSTOM} for the project.",
                    },
                    {
                        "topic": "contacts",
                        "text": f"Please coordinate with {CUSTOM_PERSON} at {CUSTOM_EMAIL}.",
                    },
                    {
                        "topic": "deadlines",
                        "text": f"The deadline is {MASKED_DATE_CUSTOM}.",
                    },
                    {"topic": "payment_terms", "text": f"IBAN {NEVER_IBAN}"},
                    {"topic": "contacts", "text": f"Card {NEVER_CARD} on file."},
                    {"topic": "quotes_prices", "text": f"password: {CUSTOM_PASSWORD}"},
                    {"topic": "quotes_prices", "text": f"ID {NEVER_ID}"},
                ],
            }
            proc, output = run_feedback(workspace, payload)
            self.assertEqual(proc.returncode, 0, proc.stderr + proc.stdout)
            result = output["result"]
            self.assertEqual(result["counts"]["custom"], 4)
            self.assertEqual(result["counts"]["neverStoreRejected"], 4)
            self.assertEqual(result["counts"]["rejectedCustom"], 4)
            self.assertTrue(all(item["reason"] == "never_store" for item in result["rejectedCustom"]))
            self.assertNotIn("\n", result["summary"])
            for sentinel in ALL_REAL_SENTINELS:
                self.assertNotIn(sentinel, proc.stdout + proc.stderr)
                self.assertNotIn(sentinel, json.dumps(output, ensure_ascii=False))

            entries = load_bank(workspace)
            # LOW custom answer lives in Safe Zone with the value visible.
            low_entry = next(
                entry
                for entry in entries
                if entry.get("classSource") == "custom"
                and any(v["value"] == "within 6 weeks" for v in entry["values_seen"])
            )
            self.assertEqual(low_entry["sensitivity"], "LOW")
            self.assertEqual(low_entry["topic"], "durations")
            self.assertEqual(low_entry["origin"], "feedback")
            self.assertEqual(low_entry["recipient_aliases"], ["rcpt_client_a"])

            # MASKED custom answers store placeholders only in the Safe Zone;
            # real values live only in Private Zone data/private/facts.json.
            masked_entries = [
                entry
                for entry in entries
                if entry.get("classSource") == "custom" and entry["sensitivity"] == "MASKED"
            ]
            self.assertEqual(len(masked_entries), 3)
            bank_text = (workspace / "profile/answer_bank.jsonl").read_text(encoding="utf-8")
            for sentinel in (
                MASKED_AMOUNT_CUSTOM,
                MASKED_DATE_CUSTOM,
                CUSTOM_PERSON,
                CUSTOM_EMAIL,
            ):
                self.assertNotIn(sentinel, bank_text)
                self.assertNotIn(sentinel, walk_text(workspace, skip_private=True))
            for entry in masked_entries:
                for value in entry["values_seen"]:
                    self.assertRegex(value["value"], r"<[A-Z]+_\d+>")

            facts = json.loads(
                (workspace / "data/private/facts.json").read_text(encoding="utf-8")
            )
            self.assertEqual(facts["realName"], EXISTING_FACT_SENTINEL)
            answer_bank_facts = facts["answerBank"]
            amount_entry = next(
                entry for entry in masked_entries if entry["topic"] == "quotes_prices"
            )
            amount_facts = answer_bank_facts[amount_entry["id"]]["rcpt_client_a"]
            self.assertIn(MASKED_AMOUNT_CUSTOM, [item["value"] for item in amount_facts.values()])
            contact_entry = next(
                entry for entry in masked_entries if entry["topic"] == "contacts"
            )
            contact_values = [
                item["value"]
                for item in answer_bank_facts[contact_entry["id"]]["rcpt_client_a"].values()
            ]
            self.assertIn(CUSTOM_PERSON, contact_values)
            self.assertIn(CUSTOM_EMAIL, contact_values)
            # LOW custom entry has no private facts.
            self.assertNotIn(low_entry["id"], answer_bank_facts)
            self.assertIn("customSuggestions", facts)

            # NEVER STORE values appear in no private file either.
            facts_text = json.dumps(facts, ensure_ascii=False)
            map_text = (workspace / "data/private/maps/placeholder_map.json").read_text(
                encoding="utf-8"
            )
            for never in (NEVER_IBAN, NEVER_CARD, NEVER_ID, CUSTOM_PASSWORD):
                self.assertNotIn(never, facts_text)
                self.assertNotIn(never, map_text)
                self.assertNotIn(never, walk_text(workspace))

            # Snapshot holds the pre-change bank (none of the custom entries).
            snapshot_dir = workspace / result["snapshotPath"]
            snap_text = (snapshot_dir / "answer_bank.jsonl").read_text(encoding="utf-8")
            self.assertNotIn("within 6 weeks", snap_text)
            changelog = (workspace / "profile/CHANGELOG.md").read_text(encoding="utf-8")
            self.assertIn("added 4 custom value(s)", changelog)
            self.assertIn("dropped 4 NEVER STORE value(s)", changelog)

    def test_rejecting_topic_three_times_lowers_rank(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp), addresses=[OWN_ADDRESS])
            entries = [
                {
                    "id": "ans_en_policies_a",
                    "topic": "policies",
                    "lang": "en",
                    "answer_pattern": "Note alpha policy text",
                    "values_seen": [
                        {
                            "value": "Note alpha",
                            "count": 1,
                            "first_used": "2026-09-10T09:30:00+00:00",
                            "last_used": "2026-09-10T09:30:00+00:00",
                            "recipient_aliases": ["rcpt_client_a"],
                            "recipient_categories": ["client"],
                            "source_ids": ["src_outlook_0001"],
                        }
                    ],
                    "last_used": "2026-09-10T09:30:00+00:00",
                    "first_used": "2026-09-10T09:30:00+00:00",
                    "recipient_categories": ["client"],
                    "recipient_aliases": ["rcpt_client_a"],
                    "source_ids": ["src_outlook_0001"],
                    "sensitivity": "LOW",
                    "count": 1,
                    "occurrences": [],
                    "classSource": "policy",
                    "sensitivityHistory": [],
                },
                {
                    "id": "ans_en_z_reasons_b",
                    "topic": "reasons",
                    "lang": "en",
                    "answer_pattern": "Note alpha reason text",
                    "values_seen": [
                        {
                            "value": "Note alpha",
                            "count": 1,
                            "first_used": "2026-09-10T09:30:00+00:00",
                            "last_used": "2026-09-10T09:30:00+00:00",
                            "recipient_aliases": ["rcpt_client_a"],
                            "recipient_categories": ["client"],
                            "source_ids": ["src_outlook_0001"],
                        }
                    ],
                    "last_used": "2026-09-10T09:30:00+00:00",
                    "first_used": "2026-09-10T09:30:00+00:00",
                    "recipient_categories": ["client"],
                    "recipient_aliases": ["rcpt_client_a"],
                    "source_ids": ["src_outlook_0001"],
                    "sensitivity": "LOW",
                    "count": 1,
                    "occurrences": [],
                    "classSource": "policy",
                    "sensitivityHistory": [],
                },
            ]
            write_jsonl(workspace / "profile/answer_bank.jsonl", entries)
            (workspace / "profile/answer_bank_state.json").write_text(
                json.dumps({"schema": 1, "generatedAt": NOW, "updatedAt": NOW}),
                encoding="utf-8",
            )
            before = suggest(workspace, query="note alpha", now=LATER)
            self.assertEqual(
                [item["entry_id"] for item in before["suggestions"]],
                ["ans_en_policies_a", "ans_en_z_reasons_b"],
            )
            self.assertEqual(before["suggestions"][0]["score"], before["suggestions"][1]["score"])

            # Two rejections: no rank penalty yet.
            for attempt in range(2):
                proc, output = run_feedback(
                    workspace,
                    {
                        "language": "en",
                        "recipient": "rcpt_client_a",
                        "rejections": [{"entryId": "ans_en_policies_a", "topic": "policies"}],
                    },
                    now=f"2026-12-2{attempt}T10:00:00Z",
                )
                self.assertEqual(proc.returncode, 0, proc.stderr + proc.stdout)
                rejection = output["result"]["rejections"][0]
                self.assertEqual(rejection["count"], attempt + 1)
                self.assertFalse(rejection["rankLowered"])
                self.assertEqual(rejection["rankPenalty"], 0.0)
            two = suggest(workspace, query="note alpha", now=LATER2)
            self.assertEqual(
                [item["entry_id"] for item in two["suggestions"]],
                ["ans_en_policies_a", "ans_en_z_reasons_b"],
            )

            # Third rejection lowers the rank by 0.25; reasons now ranks first.
            proc, output = run_feedback(
                workspace,
                {
                    "language": "en",
                    "recipient": "rcpt_client_a",
                    "rejections": [{"entryId": "ans_en_policies_a", "topic": "policies"}],
                },
                now=LATER2,
            )
            self.assertEqual(proc.returncode, 0, proc.stderr + proc.stdout)
            rejection = output["result"]["rejections"][0]
            self.assertEqual(rejection["count"], 3)
            self.assertTrue(rejection["rankLowered"])
            self.assertEqual(rejection["rankPenalty"], 0.25)
            self.assertIn("rank lowered", output["result"]["summary"])
            after = suggest(workspace, query="note alpha", now=LATER2)
            self.assertEqual(
                [item["entry_id"] for item in after["suggestions"]],
                ["ans_en_z_reasons_b", "ans_en_policies_a"],
            )
            lowered = next(
                item for item in after["suggestions"] if item["entry_id"] == "ans_en_policies_a"
            )
            self.assertTrue(lowered["rank_lowered"])
            self.assertEqual(lowered["rank_penalty"], 0.25)
            self.assertEqual(lowered["rejection_count"], 3)
            self.assertLess(lowered["score"], after["suggestions"][0]["score"])
            state = json.loads(
                (workspace / "profile/answer_bank_state.json").read_text(encoding="utf-8")
            )
            self.assertEqual(state["topicRejections"]["en|policies"]["count"], 3)
            self.assertTrue(state["topicRejections"]["en|policies"]["rankLowered"])

    def test_change_records_date_redacts_new_value_and_masked_facts_only_private(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_extracted_workspace(tmp)
            entries = load_bank(workspace)
            duration = find_topic_entry(entries, "durations")
            quote = find_topic_entry(entries, "quotes_prices")
            proc, output = run_feedback(
                workspace,
                {
                    "language": "en",
                    "recipient": "rcpt_client_a",
                    "changes": [
                        {
                            "entryId": duration["id"],
                            "topic": "durations",
                            "from": "within 3 weeks",
                            "toText": "within 10 days",
                        },
                        {
                            "entryId": quote["id"],
                            "topic": "quotes_prices",
                            "from": "<AMOUNT_1>",
                            "toText": "The revised quote is 52,000 EGP.",
                        },
                    ],
                },
                now=LATER,
            )
            self.assertEqual(proc.returncode, 0, proc.stderr + proc.stdout)
            result = output["result"]
            self.assertEqual(result["counts"]["changes"], 2)
            self.assertEqual(len(result["changes"]), 2)
            duration_change = next(
                item for item in result["changes"] if item["entryId"] == duration["id"]
            )
            self.assertEqual(duration_change["from"], "within 3 weeks")
            self.assertEqual(duration_change["to"], "within 10 days")
            self.assertEqual(duration_change["date"], LATER)

            entries = load_bank(workspace)
            updated_duration = find_entry(entries, duration["id"])
            self.assertEqual(updated_duration["values_seen"][0]["value"], "within 10 days")
            self.assertEqual(updated_duration["values_seen"][0]["last_used"], LATER)
            self.assertEqual(updated_duration["change"]["date"], LATER)
            self.assertEqual(updated_duration["last_used"], LATER)

            updated_quote = find_entry(entries, quote["id"])
            self.assertEqual(updated_quote["sensitivity"], "MASKED")
            new_quote_value = updated_quote["values_seen"][0]["value"]
            self.assertRegex(new_quote_value, r"<AMOUNT_\d+>")
            self.assertNotIn("52,000", new_quote_value)
            self.assertEqual(updated_quote["change"]["to"], new_quote_value)
            self.assertEqual(updated_quote["change"]["date"], LATER)
            facts_text = (workspace / "data/private/facts.json").read_text(encoding="utf-8")
            self.assertIn("52,000 EGP", facts_text)
            self.assertNotIn("52,000 EGP", walk_text(workspace, skip_private=True))
            self.assertNotIn("52,000 EGP", proc.stdout + proc.stderr)

            # Newest-first + change date via suggest.py.
            suggested = suggest(workspace, query="quote price project", now=LATER)
            quote_suggestion = next(
                item for item in suggested["suggestions"] if item["topic"] == "quotes_prices"
            )
            self.assertEqual(quote_suggestion["values"][0]["value"], new_quote_value)
            self.assertTrue(quote_suggestion["changed"])
            self.assertEqual(quote_suggestion["change"]["to"], new_quote_value)
            self.assertEqual(quote_suggestion["change"]["date"], LATER)
            self.assertNotIn("52,000", json.dumps(suggested, ensure_ascii=False))

    def test_reextraction_preserves_user_overrides_and_feedback_values(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_extracted_workspace(tmp)
            entries = load_bank(workspace)
            duration = find_topic_entry(entries, "durations")
            policy = find_topic_entry(entries, "policies")

            # User class override LOW -> MASKED must survive re-extraction.
            result = run_script(
                "answer_bank.py",
                "--workspace",
                str(workspace),
                "--action",
                "set-class",
                "--entry-id",
                policy["id"],
                "--sensitivity",
                "MASKED",
                "--now",
                LATER,
            )
            self.assertEqual(result.returncode, 0, result.stderr + result.stdout)
            # Accept a value and add a custom value before re-extraction.
            proc, output = run_feedback(
                workspace,
                {
                    "language": "en",
                    "recipient": "rcpt_client_a",
                    "events": [
                        {
                            "kind": "suggestion_accepted",
                            "entryId": duration["id"],
                            "topic": "durations",
                            "sensitivity": "LOW",
                            "value": "within 5 weeks",
                            "source": "same_recipient",
                            "recipient": "rcpt_client_a",
                        }
                    ],
                    "custom": [{"topic": "durations", "text": "within 6 weeks"}],
                },
                now=LATER,
            )
            self.assertEqual(proc.returncode, 0, proc.stderr + proc.stdout)
            custom_id = next(
                entry["id"]
                for entry in load_bank(workspace)
                if entry.get("classSource") == "custom"
            )
            accepted_before = next(
                value
                for value in find_entry(load_bank(workspace), duration["id"])["values_seen"]
                if value["value"] == "within 5 weeks"
            )

            # Re-extract from the same corpus.
            extract(workspace, now=LATER2)
            entries = load_bank(workspace)
            policy_after = find_entry(entries, policy["id"])
            self.assertEqual(policy_after["sensitivity"], "MASKED")
            self.assertEqual(policy_after["classSource"], "user")
            facts = json.loads(
                (workspace / "data/private/facts.json").read_text(encoding="utf-8")
            )
            self.assertIn(policy["id"], facts["answerBank"])
            self.assertNotIn(
                "Our policy is no refunds after delivery",
                (workspace / "profile/answer_bank.jsonl").read_text(encoding="utf-8"),
            )
            duration_after = find_entry(entries, duration["id"])
            accepted_after = next(
                value
                for value in duration_after["values_seen"]
                if value["value"] == "within 5 weeks"
            )
            self.assertEqual(accepted_after["count"], accepted_before["count"])
            self.assertEqual(accepted_after["last_used"], LATER)
            self.assertEqual(accepted_after["feedbackCount"], 1)
            custom_after = find_entry(entries, custom_id)
            self.assertTrue(
                any(v["value"] == "within 6 weeks" for v in custom_after["values_seen"])
            )
            self.assertEqual(custom_after["classSource"], "custom")

    def test_error_states_are_safe_and_leave_files_unchanged(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp), addresses=[OWN_ADDRESS])
            proc, output = run_feedback(
                workspace,
                {"language": "en", "recipient": "rcpt_client_a", "events": []},
            )
            self.assertEqual(proc.returncode, 1)
            self.assertEqual(output["code"], "answer_bank_missing")
            missing = run_script(
                "suggestion_feedback.py",
                "--workspace",
                str(Path(tmp) / "missing"),
                "--input-file",
                str(workspace / "data/private/missing.json"),
            )
            self.assertEqual(parse_json_output(missing)["code"], "invalid_payload")
            bad_arg = run_script("suggestion_feedback.py", "--bogus")
            self.assertNotEqual(bad_arg.returncode, 0)
            self.assertRegex(
                bad_arg.stderr.strip(),
                r"^ValueError at suggestion_feedback\.py:\d+$",
            )
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_extracted_workspace(tmp)
            proc, output = run_feedback(
                workspace,
                {
                    "language": "fr",
                    "recipient": "rcpt_client_a",
                    "custom": [{"topic": "durations", "text": "within 6 weeks"}],
                },
            )
            self.assertEqual(proc.returncode, 1)
            self.assertEqual(output["code"], "invalid_language")
            self.assertNotIn("data/private", proc.stderr)
            proc, output = run_feedback(
                workspace,
                {
                    "language": "en",
                    "recipient": "rcpt_client_a",
                    "events": [
                        {
                            "kind": "suggestion_accepted",
                            "entryId": "ans_missing",
                            "topic": "durations",
                            "sensitivity": "LOW",
                            "value": "within 6 weeks",
                        }
                    ],
                },
            )
            self.assertEqual(proc.returncode, 1)
            self.assertEqual(output["code"], "unknown_entry")
            self.assertEqual(
                sorted(p.name for p in (workspace / "profile/history").iterdir())
                if (workspace / "profile/history").exists()
                else [],
                [],
            )


class LessonsTests(unittest.TestCase):
    def _workspace(self, tmp: str) -> Path:
        workspace = learning_tests.seed_workspace(tmp)
        lessons_path = workspace / "profile/lessons.md"
        if not lessons_path.exists():
            lessons_path.write_text(
                "# Lessons\n\n- Manual note stays in lessons.md.\n", encoding="utf-8"
            )
        return workspace

    def _edit(self, workspace: Path, payload: dict, now: str):
        return learning_tests.run_learning(workspace, "edit", payload, now=now)

    def _confirm(self, workspace: Path, payload: dict, *, now: str = LATER2):
        input_path = workspace / "data/private/lesson-confirm.json"
        input_path.parent.mkdir(parents=True, exist_ok=True)
        input_path.write_text(json.dumps(payload, ensure_ascii=False), encoding="utf-8")
        result = run_script(
            "lessons.py",
            "--workspace",
            str(workspace),
            "--action",
            "confirm",
            "--input-file",
            str(input_path),
            "--now",
            now,
        )
        return result, parse_json_output(result)

    def _show(self, workspace: Path) -> dict:
        result = run_script(
            "lessons.py",
            "--workspace",
            str(workspace),
            "--action",
            "show",
        )
        self.assertEqual(result.returncode, 0, result.stderr + result.stdout)
        return parse_json_output(result)

    def test_explicit_always_never_from_now_on_creates_rule_with_snapshot_provenance(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = self._workspace(tmp)
            payload = learning_tests.base_payload(chosen_index=1)
            payload["final"] = {
                "subject": learning_tests.FINAL_SUBJECT,
                "body": learning_tests.EDITED_BODY,
            }
            payload["critique"] = "From now on, always use 'Thanks,' as the sign-off."
            result, output = self._edit(workspace, payload, NOW)
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
            info = output["result"]
            lesson = info["lesson"]
            self.assertEqual(lesson["outcome"], "rule_added")
            self.assertNotIn("\n", lesson["summary"])
            self.assertTrue(lesson["summary"].startswith("Lesson added:"))
            rule = lesson["rule"]
            self.assertIn("always use 'Thanks,' as the sign-off", rule["text"])
            self.assertEqual(rule["lang"], "en")
            self.assertEqual(rule["active"], True)
            self.assertEqual(rule["provenance"]["reason"], "explicit_always_never_from_now_on")
            self.assertEqual(rule["provenance"]["editId"], info["edit"]["editId"])
            self.assertEqual(rule["provenance"]["mode"], "draft")
            lessons_md = (workspace / "profile/lessons.md").read_text(encoding="utf-8")
            self.assertIn(rule["id"], lessons_md)
            self.assertIn("always use 'Thanks,' as the sign-off", lessons_md)
            self.assertIn("explicit_always_never_from_now_on", lessons_md)
            # Snapshot precedes the lesson change.
            snapshot_dir = workspace / info["snapshotPath"]
            self.assertTrue(snapshot_dir.is_dir())
            self.assertFalse((snapshot_dir / "lessons_state.json").exists())
            self.assertNotIn(rule["text"], (snapshot_dir / "lessons.md").read_text(encoding="utf-8"))
            changelog = (workspace / "profile/CHANGELOG.md").read_text(encoding="utf-8")
            self.assertIn(lesson["summary"], changelog)
            self.assertIn("Edit:", changelog)

    def test_same_pattern_twice_generalizes_after_pending_first_occurrence(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = self._workspace(tmp)
            payload = learning_tests.base_payload(chosen_index=1)
            payload["final"] = {
                "subject": learning_tests.FINAL_SUBJECT,
                "body": learning_tests.EDITED_BODY,
            }
            before_md = (workspace / "profile/lessons.md").read_text(encoding="utf-8")
            result, output = self._edit(workspace, payload, NOW)
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
            first = output["result"]["lesson"]
            self.assertEqual(first["outcome"], "pending_confirmation")
            self.assertIsNone(first["rule"])
            question = first["pendingQuestion"]
            self.assertEqual(
                question["question"], "Should I remember this as a general preference?"
            )
            self.assertIn("Thanks", question["proposedRule"])
            self.assertEqual(question["occurrences"], 1)
            self.assertTrue(first["loggedOnly"])
            # Log-only/pending edit does not alter lessons.md.
            self.assertEqual(
                (workspace / "profile/lessons.md").read_text(encoding="utf-8"), before_md
            )
            state = json.loads(
                (workspace / "profile/lessons_state.json").read_text(encoding="utf-8")
            )
            self.assertEqual(len(state["pending"]), 1)
            self.assertEqual(state["log"][-1]["outcome"], "pending_confirmation")

            # Second identical pattern generalizes into a lasting rule.
            result, output = self._edit(workspace, payload, LATER)
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
            second = output["result"]["lesson"]
            self.assertEqual(second["outcome"], "rule_added")
            rule = second["rule"]
            self.assertEqual(rule["provenance"]["reason"], "repeated_pattern")
            self.assertEqual(rule["provenance"]["occurrences"], 2)
            lessons_md = (workspace / "profile/lessons.md").read_text(encoding="utf-8")
            self.assertIn(rule["text"], lessons_md)
            self.assertEqual(len(self._show(workspace)["view"]["pending"]), 0)
            state = json.loads(
                (workspace / "profile/lessons_state.json").read_text(encoding="utf-8")
            )
            self.assertEqual(len(state["pending"]), 0)
            self.assertEqual(state["patterns"][rule["patternKey"]]["status"], "rule")
            self.assertIn("same pattern 2 times", second["summary"])

    def test_pending_confirmation_accept_and_decline_flow_and_log_only(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = self._workspace(tmp)
            payload = learning_tests.base_payload(chosen_index=1)
            payload["final"] = {
                "subject": learning_tests.FINAL_SUBJECT,
                "body": learning_tests.EDITED_BODY,
            }
            result, output = self._edit(workspace, payload, NOW)
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
            question = output["result"]["lesson"]["pendingQuestion"]
            lessons_before = (workspace / "profile/lessons.md").read_text(encoding="utf-8")

            # Decline -> log only, lessons.md unchanged, snapshot + CHANGELOG.
            proc, declined = self._confirm(
                workspace, {"questionId": question["id"], "decision": "decline"}, now=LATER
            )
            self.assertEqual(proc.returncode, 0, proc.stderr + proc.stdout)
            declined_result = declined["result"]
            self.assertEqual(declined_result["outcome"], "logged_only")
            self.assertEqual(declined_result["decision"], "decline")
            self.assertIsNone(declined_result["rule"])
            self.assertTrue(declined_result["snapshotPath"])
            self.assertTrue((workspace / declined_result["snapshotPath"]).is_dir())
            self.assertEqual(
                (workspace / "profile/lessons.md").read_text(encoding="utf-8"), lessons_before
            )
            changelog = (workspace / "profile/CHANGELOG.md").read_text(encoding="utf-8")
            self.assertIn(declined_result["summary"], changelog)
            self.assertEqual(self._show(workspace)["view"]["pending"], [])
            state = json.loads(
                (workspace / "profile/lessons_state.json").read_text(encoding="utf-8")
            )
            self.assertEqual(state["log"][-1]["outcome"], "logged_only")
            self.assertEqual(state["log"][-1]["reason"], "declined")

            # Second pending question (different pattern), accepted -> rule.
            reverse_payload = learning_tests.base_payload(chosen_index=1)
            reverse_payload["chosen"] = {
                "index": 1,
                "variationId": "payment__en__v1",
                "variationLabel": "Short casual note",
                "subject": "Invoice update",
                "body": "Hi <PERSON_1>,\n\nPlease confirm the invoice payment for <AMOUNT_1>.\n\nThanks,",
            }
            reverse_payload["final"] = {
                "subject": "Invoice update",
                "body": "Hi <PERSON_1>,\n\nPlease confirm the invoice payment for <AMOUNT_1>.\n\nBest,",
            }
            result, output = self._edit(workspace, reverse_payload, LATER)
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
            question2 = output["result"]["lesson"]["pendingQuestion"]
            self.assertIsNotNone(question2)
            proc, accepted = self._confirm(
                workspace, {"questionId": question2["id"], "decision": "accept"}, now=LATER2
            )
            self.assertEqual(proc.returncode, 0, proc.stderr + proc.stdout)
            accepted_result = accepted["result"]
            self.assertEqual(accepted_result["outcome"], "rule_added")
            rule = accepted_result["rule"]
            self.assertEqual(rule["provenance"]["reason"], "user_confirmed")
            self.assertIn(rule["text"], (workspace / "profile/lessons.md").read_text(encoding="utf-8"))
            view = self._show(workspace)["view"]
            self.assertEqual(len(view["rules"]), 1)
            self.assertEqual(view["rules"][0]["id"], rule["id"])
            self.assertEqual(view["pending"], [])
            self.assertIn("Lessons", view["markdown"])

            # Unknown question / bad decision errors are safe.
            proc, unknown = self._confirm(
                workspace, {"questionId": "lesson_q_missing", "decision": "accept"}
            )
            self.assertEqual(proc.returncode, 1)
            self.assertEqual(unknown["code"], "unknown_question")
            proc, invalid = self._confirm(
                workspace, {"questionId": question2["id"], "decision": "maybe"}
            )
            self.assertEqual(invalid["code"], "invalid_decision")

    def test_newer_conflicting_rule_wins_and_changelog_notes_conflict(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = self._workspace(tmp)
            payload = learning_tests.base_payload(chosen_index=1)
            payload["final"] = {
                "subject": learning_tests.FINAL_SUBJECT,
                "body": learning_tests.EDITED_BODY,
            }
            payload["critique"] = "Always use 'Thanks,' as the sign-off."
            result, output = self._edit(workspace, payload, NOW)
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
            old_rule = output["result"]["lesson"]["rule"]
            self.assertTrue(old_rule["active"])

            conflicting = learning_tests.base_payload(chosen_index=1)
            conflicting["chosen"] = {
                "index": 1,
                "variationId": "payment__en__v1",
                "variationLabel": "Short casual note",
                "subject": "Invoice update",
                "body": "Hi <PERSON_1>,\n\nPlease confirm the invoice payment for <AMOUNT_1>.\n\nThanks,",
            }
            conflicting["final"] = {
                "subject": "Invoice update",
                "body": "Hi <PERSON_1>,\n\nPlease confirm the invoice payment for <AMOUNT_1>.\n\nBest,",
            }
            conflicting["critique"] = "From now on, never use 'Thanks,' as the sign-off; use 'Best,'."
            result, output = self._edit(workspace, conflicting, LATER)
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
            lesson = output["result"]["lesson"]
            self.assertEqual(lesson["outcome"], "rule_added")
            new_rule = lesson["rule"]
            self.assertEqual(new_rule["topicKey"], old_rule["topicKey"])
            self.assertIn(old_rule["id"], new_rule["supersedes"])
            self.assertEqual(len(lesson["conflict"]["superseded"]), 1)
            self.assertEqual(lesson["conflict"]["superseded"][0]["id"], old_rule["id"])
            self.assertTrue(lesson["conflict"]["newerWins"])
            state = json.loads(
                (workspace / "profile/lessons_state.json").read_text(encoding="utf-8")
            )
            old_after = next(rule for rule in state["rules"] if rule["id"] == old_rule["id"])
            self.assertFalse(old_after["active"])
            self.assertEqual(old_after["supersededBy"], new_rule["id"])
            self.assertEqual(old_after["supersededAt"], LATER)
            lessons_md = (workspace / "profile/lessons.md").read_text(encoding="utf-8")
            self.assertIn(new_rule["text"], lessons_md)
            self.assertNotIn(f"[{old_rule['id']}]", lessons_md)
            changelog = (workspace / "profile/CHANGELOG.md").read_text(encoding="utf-8")
            self.assertIn("Lesson conflict:", changelog)
            self.assertIn(f'"{old_rule["text"]}" superseded by "{new_rule["text"]}"', changelog)
            self.assertIn("newer rule wins", changelog)
            view = self._show(workspace)["view"]
            self.assertEqual([rule["id"] for rule in view["rules"]], [new_rule["id"]])
            self.assertIn("Lesson conflict:", (workspace / "profile/CHANGELOG.md").read_text(encoding="utf-8"))

    def test_log_only_edit_no_pattern_does_not_alter_lessons_and_reply_mode_provenance(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = self._workspace(tmp)
            payload = learning_tests.base_payload(chosen_index=2)
            payload["final"] = {
                "subject": "Invoice confirmation",
                "body": payload["chosen"]["body"],
            }
            before_md = (workspace / "profile/lessons.md").read_text(encoding="utf-8")
            result, output = self._edit(workspace, payload, NOW)
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
            lesson = output["result"]["lesson"]
            self.assertEqual(lesson["outcome"], "logged_only")
            self.assertTrue(lesson["loggedOnly"])
            self.assertIsNone(lesson["pendingQuestion"])
            self.assertEqual(
                (workspace / "profile/lessons.md").read_text(encoding="utf-8"), before_md
            )
            changelog = (workspace / "profile/CHANGELOG.md").read_text(encoding="utf-8")
            self.assertIn("logged only", changelog.lower())
            state = json.loads(
                (workspace / "profile/lessons_state.json").read_text(encoding="utf-8")
            )
            self.assertEqual(state["log"][-1]["outcome"], "logged_only")

            # Reply-mode edit also derives lessons with reply provenance.
            reply_payload = learning_tests.base_payload(chosen_index=1, mode="reply")
            reply_payload["final"] = {
                "subject": learning_tests.FINAL_SUBJECT,
                "body": learning_tests.EDITED_BODY,
            }
            reply_payload["critique"] = "From now on, always use 'Thanks,' as the sign-off."
            result, output = self._edit(workspace, reply_payload, LATER)
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
            rule = output["result"]["lesson"]["rule"]
            self.assertEqual(rule["provenance"]["mode"], "reply")
            self.assertEqual(output["result"]["lesson"]["outcome"], "rule_added")

    def test_lessons_no_leak_and_error_states(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = self._workspace(tmp)
            payload = learning_tests.base_payload(chosen_index=1)
            payload["final"] = {
                "subject": learning_tests.FINAL_SUBJECT,
                "body": learning_tests.EDITED_BODY,
            }
            payload["critique"] = (
                f"From now on, always contact {learning_tests.PRIVATE_NAME} at "
                f"{learning_tests.PRIVATE_EMAIL} as the sign-off."
            )
            result, output = self._edit(workspace, payload, NOW)
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
            for sentinel in learning_tests.SENTINELS:
                self.assertNotIn(sentinel, result.stdout + result.stderr)
                self.assertNotIn(sentinel, json.dumps(output, ensure_ascii=False))
            non_private = learning_tests.walk_text(workspace, skip_private=True)
            for sentinel in learning_tests.SENTINELS:
                self.assertNotIn(sentinel, non_private)
            self.assertTrue(output["result"]["lesson"]["rule"]["text"])

            # Show works on an empty state and errors safely.
            empty_root = Path(tmp) / "empty-workspace"
            empty_root.mkdir(parents=True, exist_ok=True)
            empty = make_workspace(empty_root, addresses=[OWN_ADDRESS])
            (empty / "profile/lessons_state.json").unlink(missing_ok=True)
            view = self._show(empty)["view"]
            self.assertFalse(view["hasState"])
            self.assertEqual(view["rules"], [])
            self.assertEqual(view["pending"], [])
            (empty / "profile/lessons_state.json").write_text("{not json", encoding="utf-8")
            invalid = run_script(
                "lessons.py", "--workspace", str(empty), "--action", "show"
            )
            self.assertEqual(invalid.returncode, 1)
            self.assertEqual(parse_json_output(invalid)["code"], "state_invalid")
            bad = run_script("lessons.py", "--bogus")
            self.assertNotEqual(bad.returncode, 0)
            self.assertRegex(bad.stderr.strip(), r"^ValueError at lessons\.py:\d+$")


if __name__ == "__main__":
    unittest.main()
