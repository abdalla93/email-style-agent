"""Synthetic-fixture tests for ticket 15: undetermined-only Suggestions,
custom-answer redaction/classification, and no-leak behavior."""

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

NOW = "2026-12-15T00:00:00Z"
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
        json.dumps({"realName": EXISTING_FACT_SENTINEL}),
        encoding="utf-8",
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
            "em_en_old",
            date="2025-05-01T09:30:00+00:00",
            recipient_alias="rcpt_old_c",
            recipient_category="vendor",
            body="Turnaround time is within 5 days.",
        ),
    ]
    write_jsonl(workspace / "data/safe/emails_redacted.jsonl", records)
    write_jsonl(workspace / "data/safe/holdout_redacted.jsonl", [])


def make_extracted_workspace(tmp: str) -> Path:
    workspace = make_workspace(Path(tmp), addresses=[OWN_ADDRESS])
    write_private_sentinels(workspace)
    synthetic_corpus(workspace)
    result = run_script(
        "answer_bank.py",
        "--workspace",
        str(workspace),
        "--action",
        "extract",
        "--now",
        NOW,
    )
    if result.returncode != 0:
        raise AssertionError(f"extract failed: {result.stderr} {result.stdout}")
    return workspace


def suggest(
    workspace: Path,
    *,
    query: str,
    recipient: str = "rcpt_client_a",
    lang: str = "en",
    request: str | None = None,
    k: int | None = None,
):
    args = [
        "--workspace",
        str(workspace),
        "--now",
        NOW,
        "--lang",
        lang,
        "--query",
        query,
        "--recipient",
        recipient,
    ]
    if request is not None:
        args += ["--request", request]
    if k is not None:
        args += ["--k", str(k)]
    result = run_script("suggest.py", *args)
    if result.returncode != 0:
        raise AssertionError(f"suggest failed: {result.stderr} {result.stdout}")
    for sentinel in ALL_REAL_SENTINELS:
        if sentinel in result.stdout + result.stderr:
            raise AssertionError(f"suggest leaked private value: {sentinel}")
    return parse_json_output(result)


class SuggestionRuleTests(unittest.TestCase):
    def test_undetermined_only_and_request_values_suppress_facts(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_extracted_workspace(tmp)

            # Without a request the duration fact is undetermined and offered
            # with newest-first values + change note.
            base = suggest(
                workspace,
                query="delivery report timeline",
                recipient="rcpt_client_a",
            )
            duration = next(
                item
                for item in base["suggestions"]
                if "deliver the report" in item["answer_pattern"]
            )
            self.assertEqual(duration["topic"], "durations")
            self.assertEqual(
                [value["value"] for value in duration["values"]],
                ["within 3 weeks", "within 5 weeks"],
            )
            self.assertTrue(duration["values"][0]["most_recent"])
            self.assertTrue(duration["changed"])
            self.assertEqual(duration["change"]["from"], "within 5 weeks")
            self.assertEqual(duration["change"]["to"], "within 3 weeks")
            self.assertIn("Value changed", duration["change_note"])
            self.assertIn("within 3 weeks", duration["change_note"])

            # Request already gives a duration -> duration suggestion suppressed.
            given_duration = suggest(
                workspace,
                query="delivery report timeline",
                recipient="rcpt_client_a",
                request="Tell the client we will deliver the report within 3 weeks.",
            )
            self.assertNotIn(
                "durations",
                [item["topic"] for item in given_duration["suggestions"]],
            )
            self.assertGreaterEqual(given_duration["suppressed"], 1)
            # A request with a different duration still counts as determined.
            other_duration = suggest(
                workspace,
                query="delivery report timeline",
                recipient="rcpt_client_a",
                request="Please confirm delivery takes 10 days.",
            )
            self.assertNotIn(
                "durations",
                [item["topic"] for item in other_duration["suggestions"]],
            )

            # MASKED quote: same recipient only, placeholder only; request
            # with a placeholder or literal amount suppresses the suggestion.
            quote_ok = suggest(
                workspace,
                query="project quote price",
                recipient="rcpt_client_a",
                request="Reply to the client about the project quote.",
            )
            quote = next(
                item
                for item in quote_ok["suggestions"]
                if item["topic"] == "quotes_prices"
            )
            self.assertEqual(quote["sensitivity"], "MASKED")
            self.assertEqual([value["value"] for value in quote["values"]], ["<AMOUNT_1>"])
            self.assertNotIn("EGP", json.dumps(quote_ok, ensure_ascii=False))
            for request_text in (
                "The quote is <AMOUNT_1> for the project.",
                "The quote is 48,500 EGP for the project.",
            ):
                quote_given = suggest(
                    workspace,
                    query="project quote price",
                    recipient="rcpt_client_a",
                    request=request_text,
                )
                self.assertNotIn(
                    "quotes_prices",
                    [item["topic"] for item in quote_given["suggestions"]],
                    request_text,
                )

            # LOW policy value given in the request suppresses that suggestion,
            # while asking about the policy keeps it.
            policy_asked = suggest(
                workspace,
                query="refund policy",
                recipient="rcpt_client_a",
                request="Please confirm our refund policy in the reply.",
            )
            self.assertIn(
                "policies", [item["topic"] for item in policy_asked["suggestions"]]
            )
            policy_given = suggest(
                workspace,
                query="refund policy",
                recipient="rcpt_client_a",
                request="Say no refunds after delivery.",
            )
            self.assertNotIn(
                "policies", [item["topic"] for item in policy_given["suggestions"]]
            )

    def test_masked_same_alias_cross_recipient_low_outdated_and_cap(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_extracted_workspace(tmp)

            # MASKED never crosses Recipient Aliases.
            for other in ("rcpt_manager_b", "rcpt_old_c"):
                cross = suggest(
                    workspace,
                    query="project quote price",
                    recipient=other,
                )
                self.assertNotIn(
                    "quotes_prices", [item["topic"] for item in cross["suggestions"]]
                )
                serialized = json.dumps(cross, ensure_ascii=False)
                self.assertNotIn("rcpt_client_a", serialized)
                self.assertNotIn(MASKED_AMOUNT, serialized)
                self.assertNotIn("EGP 48,500", serialized)

            # Cross-recipient LOW is pattern-level, labeled, and hides aliases.
            cross_low = suggest(
                workspace,
                query="refund policy",
                recipient="rcpt_old_c",
            )
            policies = [
                item for item in cross_low["suggestions"] if item["topic"] == "policies"
            ]
            self.assertTrue(policies)
            suggestion = policies[0]
            self.assertEqual(suggestion["sensitivity"], "LOW")
            self.assertEqual(suggestion["source"], "other_recipients")
            self.assertEqual(suggestion["label"], "from other recipients")
            self.assertTrue(suggestion["from_other_recipients"])
            self.assertTrue(suggestion["pattern_level"])
            self.assertEqual(suggestion["recipient_aliases"], [])
            for value in suggestion["values"]:
                self.assertEqual(value["recipient_aliases"], [])
                self.assertTrue(value["from_other_recipients"])
                self.assertFalse(value["used_with_recipient"])
            self.assertNotIn("rcpt_client_a", json.dumps(cross_low, ensure_ascii=False))

            # Older than 12 months is flagged "may be outdated".
            outdated = suggest(
                workspace,
                query="turnaround delivery",
                recipient="rcpt_old_c",
            )
            old_entry = next(
                item
                for item in outdated["suggestions"]
                if "Turnaround" in item["answer_pattern"]
            )
            self.assertTrue(old_entry["outdated"])
            self.assertEqual(old_entry["outdated_note"], "may be outdated")
            self.assertTrue(old_entry["values"][0]["outdated"])
            self.assertEqual(old_entry["values"][0]["outdated_note"], "may be outdated")

            # At most 5 suggestions even when more match.
            many = suggest(
                workspace,
                query=(
                    "payment delivery report policy refund quote price deadline "
                    "signed contract payment terms turnaround"
                ),
                recipient="rcpt_client_a",
                k=9,
            )
            self.assertLessEqual(len(many["suggestions"]), 5)
            self.assertEqual(many["count"], len(many["suggestions"]))
            self.assertEqual(many["k"], 5)
            scores = [item["score"] for item in many["suggestions"]]
            self.assertEqual(scores, sorted(scores, reverse=True))

    def test_request_undetermined_only_does_not_suppress_other_languages(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_extracted_workspace(tmp)
            ar = suggest(
                workspace,
                query="الفاتورة الدفع",
                recipient="rcpt_client_a",
                lang="ar",
                request="Tell them the delivery is within 3 weeks.",
            )
            self.assertEqual(ar["status"], "ok")
            self.assertEqual(ar["lang"], "ar")
            # English request facts never suppress Arabic entries.
            self.assertNotIn("within 3 weeks", json.dumps(ar, ensure_ascii=False))


class CustomAnswerTests(unittest.TestCase):
    def _classify(self, workspace: Path, answers: list[dict], language: str = "en"):
        payload_path = workspace / "data/private/custom-answers-input.json"
        payload_path.write_text(
            json.dumps(
                {
                    "language": language,
                    "recipient": "rcpt_client_a",
                    "answers": answers,
                },
                ensure_ascii=False,
            ),
            encoding="utf-8",
        )
        result = run_script(
            "suggestion_answers.py",
            "--workspace",
            str(workspace),
            "--input-file",
            str(payload_path),
            "--now",
            NOW,
        )
        payload_path.unlink(missing_ok=True)
        return result

    def test_custom_answers_redacted_classified_and_never_store_dropped(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_extracted_workspace(tmp)
            answers = [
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
                {"topic": "durations", "text": "   "},
            ]
            proc = self._classify(workspace, answers)
            self.assertEqual(proc.returncode, 0, proc.stderr)
            output = parse_json_output(proc)
            self.assertEqual(output["status"], "ok")
            self.assertEqual(output["count"], len(answers))
            self.assertEqual(output["accepted"], 4)
            self.assertEqual(output["rejected"], 5)
            for sentinel in ALL_REAL_SENTINELS:
                self.assertNotIn(sentinel, proc.stdout + proc.stderr)
            combined = json.dumps(output, ensure_ascii=False)
            for sentinel in ALL_REAL_SENTINELS:
                self.assertNotIn(sentinel, combined)

            by_index = {item["index"]: item for item in output["answers"]}
            low = by_index[0]
            self.assertEqual(low["status"], "accepted")
            self.assertEqual(low["sensitivity"], "LOW")
            self.assertEqual(low["value"], "within 6 weeks")
            self.assertEqual(low["topic"], "durations")
            self.assertEqual(low["source"], "custom")
            self.assertEqual(low["learningEvent"]["kind"], "custom_answer")
            self.assertEqual(low["learningEvent"]["sensitivity"], "LOW")

            amount = by_index[1]
            self.assertEqual(amount["status"], "accepted")
            self.assertEqual(amount["sensitivity"], "MASKED")
            self.assertRegex(amount["value"], r"^The quote is <AMOUNT_\d+> for the project\.$")
            self.assertNotIn("48,500", amount["value"])
            self.assertEqual(amount["learningEvent"]["sensitivity"], "MASKED")
            self.assertNotIn("48,500", json.dumps(amount["learningEvent"]))

            contact = by_index[2]
            self.assertEqual(contact["status"], "accepted")
            self.assertEqual(contact["sensitivity"], "MASKED")
            self.assertNotIn("Karim", contact["value"])
            self.assertNotIn("Zylophone", contact["value"])
            self.assertNotIn("karim.private", contact["value"])
            self.assertRegex(contact["value"], r"<PERSON_\d+>")
            self.assertRegex(contact["value"], r"<EMAIL_\d+>")

            date = by_index[3]
            self.assertEqual(date["status"], "accepted")
            self.assertEqual(date["sensitivity"], "MASKED")
            self.assertRegex(date["value"], r"^The deadline is <DATE_\d+>\.$")

            for rejected_index, expected_topic in ((4, "payment_terms"), (5, "contacts"), (6, "quotes_prices"), (7, "quotes_prices")):
                rejected = by_index[rejected_index]
                self.assertEqual(rejected["status"], "rejected")
                self.assertEqual(rejected["reason"], "never_store")
                self.assertEqual(rejected["topic"], expected_topic)
                self.assertNotIn("value", rejected)
            self.assertEqual(by_index[8]["reason"], "empty_text")

            # Private facts hold MASKED real values keyed per custom entry/recipient.
            facts = json.loads(
                (workspace / "data/private/facts.json").read_text(encoding="utf-8")
            )
            self.assertEqual(facts["realName"], EXISTING_FACT_SENTINEL)
            custom_facts = facts["customSuggestions"]
            self.assertIn(amount["entryId"], custom_facts)
            amount_facts = custom_facts[amount["entryId"]]["rcpt_client_a"]
            self.assertEqual(
                sorted(item["value"] for item in amount_facts.values()),
                [MASKED_AMOUNT_CUSTOM],
            )
            contact_values = [
                item["value"]
                for item in custom_facts[contact["entryId"]]["rcpt_client_a"].values()
            ]
            self.assertIn(CUSTOM_PERSON, contact_values)
            self.assertIn(CUSTOM_EMAIL, contact_values)
            date_values = [
                item["value"]
                for item in custom_facts[date["entryId"]]["rcpt_client_a"].values()
            ]
            self.assertEqual(date_values, [MASKED_DATE_CUSTOM])
            # LOW custom answer has no private facts entry.
            self.assertNotIn(low["entryId"], custom_facts)

            # Never-store material appears in no facts, map, candidate file, or
            # Safe Zone file anywhere.
            facts_text = json.dumps(facts, ensure_ascii=False)
            map_text = (workspace / "data/private/maps/placeholder_map.json").read_text(
                encoding="utf-8"
            )
            for never in (NEVER_IBAN, NEVER_CARD, NEVER_ID, CUSTOM_PASSWORD):
                self.assertNotIn(never, facts_text)
                self.assertNotIn(never, map_text)
            for path in (workspace / "data/safe").rglob("*"):
                if path.is_file():
                    text = path.read_text(encoding="utf-8", errors="ignore")
                    for sentinel in ALL_REAL_SENTINELS:
                        self.assertNotIn(sentinel, text)
            self.assertNotIn("never_store", map_text)

            # Resubmitting the same MASKED answer keeps the stable id and bumps counts.
            again = self._classify(
                workspace,
                [{"topic": "quotes_prices", "text": f"The quote is {MASKED_AMOUNT_CUSTOM} for the project."}],
            )
            self.assertEqual(again.returncode, 0, again.stderr)
            again_output = parse_json_output(again)
            self.assertEqual(again_output["answers"][0]["entryId"], amount["entryId"])
            facts_again = json.loads(
                (workspace / "data/private/facts.json").read_text(encoding="utf-8")
            )
            fact_value = next(
                iter(
                    facts_again["customSuggestions"][amount["entryId"]]["rcpt_client_a"].values()
                )
            )
            self.assertEqual(fact_value["count"], 2)

    def test_arabic_custom_answers_and_error_states(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_extracted_workspace(tmp)
            proc = self._classify(
                workspace,
                [
                    {"topic": "durations", "text": "خلال أسبوعين"},
                    {"topic": "quotes_prices", "text": "السعر 48,500 EGP للمشروع"},
                ],
                language="ar",
            )
            self.assertEqual(proc.returncode, 0, proc.stderr)
            output = parse_json_output(proc)
            self.assertEqual(output["status"], "ok")
            answers = output["answers"]
            self.assertEqual(answers[0]["sensitivity"], "LOW")
            self.assertIn("خلال أسبوعين", answers[0]["value"])
            self.assertEqual(answers[1]["sensitivity"], "MASKED")
            self.assertRegex(answers[1]["value"], r"<AMOUNT_\d+>")
            self.assertNotIn("48,500", proc.stdout + proc.stderr)

            input_path = Path(tmp) / "missing-ws-input.json"
            input_path.write_text(
                json.dumps(
                    {
                        "language": "en",
                        "recipient": "rcpt_client_a",
                        "answers": [{"topic": "durations", "text": "within 6 weeks"}],
                    }
                ),
                encoding="utf-8",
            )
            missing = run_script(
                "suggestion_answers.py",
                "--workspace",
                str(Path(tmp) / "missing"),
                "--input-file",
                str(input_path),
            )
            self.assertEqual(missing.returncode, 1)
            self.assertEqual(parse_json_output(missing)["code"], "workspace_missing")

            bad_arg = run_script(
                "suggestion_answers.py", "--bogus", CUSTOM_EMAIL
            )
            self.assertNotEqual(bad_arg.returncode, 0)
            self.assertNotIn(CUSTOM_EMAIL, bad_arg.stderr)
            self.assertRegex(bad_arg.stderr.strip(), r"^ValueError at suggestion_answers\.py:\d+$")


if __name__ == "__main__":
    unittest.main()
