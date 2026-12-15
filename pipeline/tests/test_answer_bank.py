"""Synthetic-fixture tests for the Answer Bank, history, suggestions, and the
sensitivity-class editor (ticket 13).

All addresses, aliases, names, amounts, dates, IBANs, cards, and bodies are
synthetic. Tests assert extraction/counting, the fixed LOW/MASKED/NEVER STORE
policy, private facts keyed by (entry id, recipient_alias), per-language
separation, history/suggestion rules, class migration/removal, and that no
MASKED or NEVER STORE real value ever appears in Safe Zone output or stdout.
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
    write_jsonl,
)

import answer_bank_common as common

NOW = "2026-12-15T00:00:00Z"
OWN_ADDRESS = "me@corp-synth.test"

MASKED_AMOUNT = "EGP 48,500.75-AMOUNT-SENTINEL"
MASKED_AMOUNT_AR = "20000-EGP-AR-SENTINEL"
MASKED_DATE = "17 March 2027-DATE-SENTINEL"
MASKED_PERSON = "Person-Sentinel-4242"
NEVER_IBAN = make_iban("EG", "0019000500000000263180002")
NEVER_CARD = "4111111111111111"
NEVER_ID = "1234567890123"
NEVER_PASSWORD = "hunter2-PASSWORD-SENTINEL"
PRIVATE_RAW_SENTINEL = "PRIVATE-RAW-SENTINEL-9Q4"
EXISTING_FACT_SENTINEL = "EXISTING-FACT-SENTINEL-5555"
HOLDOUT_SENTINEL = "HOLDOUT-ONLY-7777"

ALL_REAL_SENTINELS = [
    MASKED_AMOUNT,
    MASKED_AMOUNT_AR,
    MASKED_DATE,
    MASKED_PERSON,
    NEVER_IBAN,
    NEVER_CARD,
    NEVER_ID,
    NEVER_PASSWORD,
    PRIVATE_RAW_SENTINEL,
    EXISTING_FACT_SENTINEL,
    HOLDOUT_SENTINEL,
]


def make_record(
    record_id: str,
    *,
    language: str,
    body: str,
    recipient_alias: str = "rcpt_client_a",
    recipient_category: str | None = "client",
    source_id: str = "src_outlook_0001",
    date: str = "2026-09-10T09:30:00+00:00",
) -> dict:
    record = {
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
        "source_id": source_id,
    }
    if recipient_category is not None:
        record["recipient_category"] = recipient_category
    return record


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
            "<AMOUNT_2>": {"kind": "amount", "real": MASKED_AMOUNT_AR},
            "<DATE_1>": {"kind": "date", "real": MASKED_DATE},
            "<PERSON_1>": {"kind": "person", "real": MASKED_PERSON},
            "<IBAN_1>": {"kind": "iban", "real": NEVER_IBAN},
            "<CARD_1>": {"kind": "card", "real": NEVER_CARD},
            "<ID_1>": {"kind": "id", "real": NEVER_ID},
        },
    }
    (workspace / "data/private/maps/placeholder_map.json").write_text(
        json.dumps(placeholder_map, ensure_ascii=False), encoding="utf-8"
    )


def synthetic_corpus(workspace: Path) -> None:
    records = [
        make_record(
            "em_en_01",
            language="en",
            date="2026-09-10T09:30:00+00:00",
            body=(
                "I will deliver the report within 3 weeks. "
                "The quote for the project is <AMOUNT_1>. "
                "Our policy is no refunds after delivery. "
                "I am available Monday to Thursday mornings. "
                "Payment terms are 50% deposit before we start. "
                "Unfortunately we have to delay the delivery because the team is busy."
            ),
        ),
        make_record(
            "em_en_02",
            language="en",
            date="2026-11-20T09:30:00+00:00",
            body=(
                "I will deliver the report within 3 weeks. "
                "I will send the signed contract right away. "
                "I will send the summary tomorrow. "
                "Our policy is no refunds after delivery. "
                "The deadline is <DATE_1>. "
                "Please coordinate with <PERSON_1> on the onboarding."
            ),
        ),
        make_record(
            "em_en_03",
            language="en",
            date="2026-01-10T09:30:00+00:00",
            body="I will deliver the report within 5 weeks.",
        ),
        make_record(
            "em_en_04",
            language="en",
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
            language="en",
            date="2025-05-01T09:30:00+00:00",
            recipient_alias="rcpt_old_c",
            recipient_category="vendor",
            body="Turnaround time is within 5 days.",
        ),
        make_record(
            "em_ar_01",
            language="ar",
            date="2026-11-01T09:30:00+00:00",
            recipient_alias="rcpt_ar_client",
            body=(
                "سنقوم بالتسليم خلال 3 أسابيع. "
                "سياسة الشركة لا تسمح بالاسترجاع. "
                "أنا متاح صباحاً من الأحد إلى الخميس. "
                "الدفعة المقدمة هي <AMOUNT_2> قبل البدء. "
                "للأسف تأخر التسليم بسبب السفر. "
                "سأرسل العقد فوراً."
            ),
        ),
        make_record(
            "em_mixed_01",
            language="mixed",
            date="2026-10-12T09:30:00+00:00",
            recipient_alias="rcpt_mixed_a",
            body="Quick note: delivery within 2 weeks.",
        ),
        make_record(
            "em_never_01",
            language="en",
            date="2026-11-02T09:30:00+00:00",
            body=(
                "My IBAN is <IBAN_1> and card <CARD_1> and ID <ID_1>. "
                f"Transfer to {NEVER_IBAN} now. "
                f"The card {NEVER_CARD} and password: {NEVER_PASSWORD}."
            ),
        ),
    ]
    write_jsonl(workspace / "data/safe/emails_redacted.jsonl", records)
    write_jsonl(
        workspace / "data/safe/holdout_redacted.jsonl",
        [
            make_record(
                "em_holdout_01",
                language="en",
                date="2026-11-25T09:30:00+00:00",
                body=f"I will deliver the {HOLDOUT_SENTINEL} report within 9 weeks.",
            )
        ],
    )


def make_extracted_workspace(tmp: str) -> Path:
    workspace = make_workspace(Path(tmp), addresses=[OWN_ADDRESS])
    write_private_sentinels(workspace)
    synthetic_corpus(workspace)
    return workspace


def run_answer_bank(workspace: Path, *extra: str):
    return run_script(
        "answer_bank.py",
        "--workspace",
        str(workspace),
        "--now",
        NOW,
        *extra,
    )


def extract(workspace: Path) -> dict:
    result = run_answer_bank(workspace, "--action", "extract")
    if result.returncode != 0:
        raise AssertionError(f"extract failed: {result.stderr} {result.stdout}")
    return parse_json_output(result)


def read_entries(workspace: Path) -> list[dict]:
    path = workspace / "profile/answer_bank.jsonl"
    return [
        json.loads(line)
        for line in path.read_text(encoding="utf-8").splitlines()
        if line.strip()
    ]


def read_facts(workspace: Path) -> dict:
    return json.loads((workspace / "data/private/facts.json").read_text(encoding="utf-8"))


def find_entry(
    entries: list[dict],
    *,
    topic: str,
    lang: str = "en",
    sensitivity: str | None = None,
    value_contains: str | None = None,
    pattern_contains: str | None = None,
) -> dict:
    for entry in entries:
        if entry["topic"] != topic or entry["lang"] != lang:
            continue
        if sensitivity is not None and entry["sensitivity"] != sensitivity:
            continue
        if value_contains is not None and not any(
            value_contains in str(item.get("value") or "")
            for item in entry.get("values_seen") or []
        ):
            continue
        if pattern_contains is not None and pattern_contains not in str(
            entry.get("answer_pattern") or ""
        ):
            continue
        return entry
    raise AssertionError(
        f"entry not found: topic={topic} lang={lang} sensitivity={sensitivity} "
        f"value_contains={value_contains} pattern_contains={pattern_contains}"
    )


def read_state(workspace: Path) -> dict:
    return json.loads(
        (workspace / "profile/answer_bank_state.json").read_text(encoding="utf-8")
    )


class AnswerBankExtractionTests(unittest.TestCase):
    def test_extracts_entries_counts_fields_and_language_separation(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_extracted_workspace(tmp)
            payload = extract(workspace)
            self.assertEqual(payload["status"], "ok")
            self.assertEqual(payload["action"], "extract")
            self.assertGreater(payload["counts"]["entries"], 10)
            self.assertGreater(payload["neverStoreSkipped"], 0)

            entries = read_entries(workspace)
            self.assertEqual(len(entries), payload["counts"]["entries"])
            required = {
                "id",
                "topic",
                "lang",
                "answer_pattern",
                "values_seen",
                "last_used",
                "first_used",
                "recipient_categories",
                "recipient_aliases",
                "source_ids",
                "sensitivity",
            }
            for entry in entries:
                self.assertTrue(required.issubset(entry.keys()))
                self.assertIn(entry["sensitivity"], ("LOW", "MASKED"))
                self.assertIn(entry["lang"], ("en", "ar", "mixed"))
                self.assertTrue(entry["id"])
                self.assertTrue(entry["topic"])
                self.assertTrue(entry["answer_pattern"])
                self.assertTrue(entry["values_seen"])
                for value in entry["values_seen"]:
                    self.assertIn("value", value)
                    self.assertIn("count", value)
                    self.assertGreater(value["count"], 0)
                if entry["sensitivity"] == "LOW":
                    self.assertNotIn("<AMOUNT_", entry["answer_pattern"])
                    self.assertNotIn("<DATE_", entry["answer_pattern"])

            # English durations aggregate across recipients/dates/sources.
            duration = find_entry(
                entries,
                topic="durations",
                lang="en",
                sensitivity="LOW",
                pattern_contains="I will deliver the report",
            )
            self.assertIn("<DURATION>", duration["answer_pattern"])
            values = {item["value"]: item for item in duration["values_seen"]}
            self.assertEqual(values["within 3 weeks"]["count"], 2)
            self.assertEqual(values["within 5 weeks"]["count"], 1)
            self.assertEqual(values["within 4 weeks"]["count"], 1)
            self.assertEqual(duration["count"], 4)
            self.assertEqual(duration["first_used"], "2026-01-10T09:30:00+00:00")
            self.assertEqual(duration["last_used"], "2026-11-20T09:30:00+00:00")
            self.assertEqual(
                duration["recipient_categories"], ["client", "manager"]
            )
            self.assertEqual(
                duration["recipient_aliases"],
                ["rcpt_client_a", "rcpt_manager_b"],
            )
            self.assertEqual(
                duration["source_ids"], ["src_outlook_0001", "src_outlook_0002"]
            )

            # Other expected LOW topics are extracted.
            find_entry(entries, topic="policies", sensitivity="LOW", value_contains="no refunds")
            find_entry(entries, topic="availability", sensitivity="LOW", value_contains="Monday to Thursday")
            find_entry(entries, topic="reasons", sensitivity="LOW", value_contains="delay")
            find_entry(entries, topic="commitments", sensitivity="LOW", value_contains="signed contract")
            find_entry(entries, topic="payment_terms", sensitivity="LOW", value_contains="due on delivery")
            find_entry(entries, topic="relative_dates", sensitivity="LOW")

            # Arabic entries stay in the Arabic bucket and never mix with English.
            ar_duration = find_entry(
                entries, topic="durations", lang="ar", sensitivity="LOW"
            )
            self.assertIn("خلال 3 أسابيع", ar_duration["values_seen"][0]["value"])
            find_entry(entries, topic="policies", lang="ar", sensitivity="LOW")
            find_entry(entries, topic="availability", lang="ar", sensitivity="LOW")
            find_entry(entries, topic="reasons", lang="ar", sensitivity="LOW")
            find_entry(entries, topic="commitments", lang="ar", sensitivity="LOW")
            ar_payment = find_entry(entries, topic="payment_terms", lang="ar", sensitivity="MASKED")
            self.assertEqual([v["value"] for v in ar_payment["values_seen"]], ["<AMOUNT_2>"])
            for entry in entries:
                if entry["lang"] == "en":
                    self.assertNotIn("خلال", json.dumps(entry, ensure_ascii=False))
                    self.assertNotIn("rcpt_ar_client", entry["recipient_aliases"])
                if entry["lang"] == "ar":
                    self.assertNotIn("within 3 weeks", json.dumps(entry, ensure_ascii=False))
                    self.assertNotIn("rcpt_client_a", entry["recipient_aliases"])
            mixed = find_entry(entries, topic="durations", lang="mixed", sensitivity="LOW")
            self.assertIn("within 2 weeks", [v["value"] for v in mixed["values_seen"]])

            # Holdout was never read.
            self.assertNotIn(HOLDOUT_SENTINEL, json.dumps(entries, ensure_ascii=False))
            self.assertNotIn("within 9 weeks", json.dumps(entries, ensure_ascii=False))

            # Deterministic re-run with the same --now yields identical files.
            bank_before = (workspace / "profile/answer_bank.jsonl").read_text(encoding="utf-8")
            state_before = (workspace / "profile/answer_bank_state.json").read_text(encoding="utf-8")
            facts_before = (workspace / "data/private/facts.json").read_text(encoding="utf-8")
            first_output = json.dumps(payload, ensure_ascii=False, sort_keys=True)
            payload_again = extract(workspace)
            self.assertEqual(
                (workspace / "profile/answer_bank.jsonl").read_text(encoding="utf-8"),
                bank_before,
            )
            self.assertEqual(
                (workspace / "profile/answer_bank_state.json").read_text(encoding="utf-8"),
                state_before,
            )
            self.assertEqual(
                (workspace / "data/private/facts.json").read_text(encoding="utf-8"),
                facts_before,
            )
            self.assertEqual(
                json.dumps(payload_again, ensure_ascii=False, sort_keys=True),
                first_output,
            )

            # Checkpoint 2 summary rows carry topic, count, sensitivity.
            self.assertTrue(payload["summary"])
            for row in payload["summary"]:
                self.assertIn("topic", row)
                self.assertIn("count", row)
                self.assertIn(row["sensitivity"], ("LOW", "MASKED"))

    def test_sensitivity_policy_places_masked_in_facts_and_drops_never_store(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_extracted_workspace(tmp)
            payload = extract(workspace)
            entries = read_entries(workspace)
            state = read_state(workspace)
            facts = read_facts(workspace)

            # LOW values live in the Safe Zone with counts.
            policy = find_entry(entries, topic="policies", sensitivity="LOW")
            self.assertTrue(any("no refunds" in v["value"] for v in policy["values_seen"]))
            self.assertEqual(policy["values_seen"][0]["count"], 2)

            # MASKED amount/date/person entries hold only placeholders.
            quote = find_entry(entries, topic="quotes_prices", sensitivity="MASKED")
            self.assertEqual([v["value"] for v in quote["values_seen"]], ["<AMOUNT_1>"])
            self.assertIn("<AMOUNT_1>", quote["answer_pattern"])
            deadline = find_entry(entries, topic="deadlines", sensitivity="MASKED")
            self.assertEqual([v["value"] for v in deadline["values_seen"]], ["<DATE_1>"])
            contact = find_entry(entries, topic="contacts", sensitivity="MASKED")
            self.assertEqual([v["value"] for v in contact["values_seen"]], ["<PERSON_1>"])

            # Raw business quantity 50% became a generated MASKED placeholder.
            payment = find_entry(
                entries,
                topic="payment_terms",
                lang="en",
                sensitivity="MASKED",
                value_contains="<QUANTITY_",
            )
            quantity_token = payment["values_seen"][0]["value"]
            self.assertRegex(quantity_token, r"^<QUANTITY_\d+>$")
            self.assertIn(quantity_token, payment["answer_pattern"])

            # Private facts keyed by (entry id, recipient_alias) hold real values.
            answer_facts = facts["answerBank"]
            self.assertEqual(
                answer_facts[quote["id"]]["rcpt_client_a"]["<AMOUNT_1>"]["value"],
                MASKED_AMOUNT,
            )
            self.assertEqual(
                answer_facts[deadline["id"]]["rcpt_client_a"]["<DATE_1>"]["value"],
                MASKED_DATE,
            )
            self.assertEqual(
                answer_facts[contact["id"]]["rcpt_client_a"]["<PERSON_1>"]["value"],
                MASKED_PERSON,
            )
            self.assertEqual(
                answer_facts[payment["id"]]["rcpt_client_a"][quantity_token]["value"],
                "50%",
            )
            ar_payment = find_entry(entries, topic="payment_terms", lang="ar", sensitivity="MASKED")
            self.assertEqual(
                answer_facts[ar_payment["id"]]["rcpt_ar_client"]["<AMOUNT_2>"]["value"],
                MASKED_AMOUNT_AR,
            )
            # Existing unrelated private facts are preserved.
            self.assertEqual(facts["realName"], EXISTING_FACT_SENTINEL)

            # NEVER STORE entries/tokens/values are absent everywhere.
            bank_text = (workspace / "profile/answer_bank.jsonl").read_text(encoding="utf-8")
            state_text = (workspace / "profile/answer_bank_state.json").read_text(encoding="utf-8")
            payload_text = json.dumps(payload, ensure_ascii=False)
            facts_text = json.dumps(facts, ensure_ascii=False)
            combined_safe = bank_text + state_text + payload_text
            for real in ALL_REAL_SENTINELS:
                self.assertNotIn(real, combined_safe)
            for token in ("<IBAN_1>", "<CARD_1>", "<ID_1>"):
                self.assertNotIn(token, bank_text)
                self.assertNotIn(token, facts_text)
            self.assertEqual(state["neverStoreSkipped"], 3)
            self.assertGreaterEqual(payload["neverStoreSkipped"], 3)

            # No masked real value is stored anywhere in Safe Zone profile files.
            for path in (workspace / "profile").rglob("*"):
                if path.is_file():
                    text = path.read_text(encoding="utf-8")
                    for real in ALL_REAL_SENTINELS:
                        self.assertNotIn(real, text)
            # MASKED real values are present only in private facts.
            self.assertIn(MASKED_AMOUNT, facts_text)
            self.assertIn(MASKED_DATE, facts_text)
            self.assertIn(MASKED_PERSON, facts_text)
            self.assertNotIn(NEVER_IBAN, facts_text)
            self.assertNotIn(NEVER_CARD, facts_text)
            self.assertNotIn(NEVER_ID, facts_text)
            self.assertNotIn(NEVER_PASSWORD, facts_text)

    def test_error_states_and_safe_failure_output(self):
        with tempfile.TemporaryDirectory() as tmp:
            missing = run_answer_bank(Path(tmp) / "missing", "--action", "extract")
            self.assertEqual(missing.returncode, 1)
            self.assertEqual(parse_json_output(missing)["code"], "workspace_missing")

            workspace = make_workspace(Path(tmp))
            empty = run_answer_bank(workspace, "--action", "extract")
            self.assertEqual(empty.returncode, 1)
            self.assertEqual(parse_json_output(empty)["code"], "no_emails")

            bad_action = run_script(
                "answer_bank.py",
                "--workspace",
                str(workspace),
                "--action",
                "bogus",
            )
            self.assertNotEqual(bad_action.returncode, 0)
            self.assertEqual(bad_action.stdout, "")
            self.assertRegex(
                bad_action.stderr.strip(), r"^ValueError at [^:\r\n]+:\d+$"
            )

            bad_arg = run_script("answer_bank.py", "--bogus-flag", PRIVATE_RAW_SENTINEL)
            self.assertNotEqual(bad_arg.returncode, 0)
            self.assertEqual(bad_arg.stdout, "")
            self.assertNotIn(PRIVATE_RAW_SENTINEL, bad_arg.stderr)
            self.assertRegex(bad_arg.stderr.strip(), r"^ValueError at [^:\r\n]+:\d+$")


class ClassEditorTests(unittest.TestCase):
    def test_move_low_to_masked_writes_facts_and_removes_real_values_then_back(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_extracted_workspace(tmp)
            extract(workspace)
            entries = read_entries(workspace)
            duration = find_entry(
                entries,
                topic="durations",
                lang="en",
                sensitivity="LOW",
                pattern_contains="I will deliver the report",
            )
            entry_id = duration["id"]
            facts_before = read_facts(workspace)
            self.assertNotIn(entry_id, facts_before.get("answerBank", {}))

            moved = run_answer_bank(
                workspace,
                "--action",
                "set-class",
                "--entry-id",
                entry_id,
                "--sensitivity",
                "MASKED",
            )
            self.assertEqual(moved.returncode, 0, moved.stderr)
            payload = parse_json_output(moved)
            self.assertEqual(payload["status"], "ok")
            self.assertEqual(payload["action"], "set-class")
            self.assertEqual(payload["entryId"], entry_id)
            self.assertEqual(payload["sensitivity"], "MASKED")
            self.assertGreaterEqual(payload["factsMigrated"], 2)

            updated = read_entries(workspace)
            moved_entry = next(entry for entry in updated if entry["id"] == entry_id)
            self.assertEqual(moved_entry["sensitivity"], "MASKED")
            self.assertEqual(moved_entry["classSource"], "user")
            self.assertEqual(moved_entry["sensitivityHistory"][0]["to"], "MASKED")
            values = [item["value"] for item in moved_entry["values_seen"]]
            self.assertTrue(values)
            for value in values:
                self.assertRegex(value, r"^<MASKED_\d+>$")
            self.assertNotIn("within 3 weeks", json.dumps(moved_entry, ensure_ascii=False))
            self.assertNotIn("within 5 weeks", json.dumps(moved_entry, ensure_ascii=False))

            facts = read_facts(workspace)
            self.assertEqual(facts["realName"], EXISTING_FACT_SENTINEL)
            facts_for_entry = facts["answerBank"][entry_id]
            client_facts = facts_for_entry["rcpt_client_a"]
            migrated_values = {item["value"] for item in client_facts.values()}
            self.assertEqual(migrated_values, {"within 3 weeks", "within 5 weeks"})
            for token, fact in client_facts.items():
                self.assertRegex(token, r"^<MASKED_\d+>$")
                self.assertEqual(fact["source"], "class_migration")

            # No real migrated value appears in Safe Zone profile files or stdout.
            safe_text = moved.stdout + moved.stderr
            for path in (workspace / "profile").rglob("*"):
                if path.is_file():
                    safe_text += path.read_text(encoding="utf-8")
            self.assertNotIn("within 3 weeks", safe_text)
            self.assertNotIn("within 5 weeks", safe_text)

            # Moving back to LOW removes the private facts (and never copies real
            # values into the Safe Zone).
            back = run_answer_bank(
                workspace,
                "--action",
                "set-class",
                "--entry-id",
                entry_id,
                "--sensitivity",
                "LOW",
            )
            self.assertEqual(back.returncode, 0, back.stderr)
            back_payload = parse_json_output(back)
            self.assertEqual(back_payload["sensitivity"], "LOW")
            self.assertGreaterEqual(back_payload["factsRemoved"], 2)
            facts_after = read_facts(workspace)
            self.assertEqual(facts_after["realName"], EXISTING_FACT_SENTINEL)
            self.assertNotIn(entry_id, facts_after.get("answerBank", {}))
            entry_after = next(
                entry for entry in read_entries(workspace) if entry["id"] == entry_id
            )
            self.assertEqual(entry_after["sensitivity"], "LOW")
            for value in entry_after["values_seen"]:
                self.assertRegex(value["value"], r"^<MASKED_\d+>$")
            self.assertNotIn("within 3 weeks", back.stdout)
            self.assertNotIn("within 5 weeks", back.stdout)

    def test_move_masked_to_low_removes_only_that_entry_facts(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_extracted_workspace(tmp)
            extract(workspace)
            entries = read_entries(workspace)
            quote = find_entry(entries, topic="quotes_prices", sensitivity="MASKED")
            deadline = find_entry(entries, topic="deadlines", sensitivity="MASKED")
            facts_before = read_facts(workspace)
            self.assertIn(quote["id"], facts_before["answerBank"])
            self.assertIn(deadline["id"], facts_before["answerBank"])

            result = run_answer_bank(
                workspace,
                "--action",
                "set-class",
                "--entry-id",
                quote["id"],
                "--sensitivity",
                "LOW",
            )
            self.assertEqual(result.returncode, 0, result.stderr)
            payload = parse_json_output(result)
            self.assertEqual(payload["factsRemoved"], 1)
            facts_after = read_facts(workspace)
            self.assertNotIn(quote["id"], facts_after["answerBank"])
            self.assertIn(deadline["id"], facts_after["answerBank"])
            self.assertNotIn(MASKED_AMOUNT, result.stdout + result.stderr)
            entry = next(
                item for item in read_entries(workspace) if item["id"] == quote["id"]
            )
            self.assertEqual(entry["sensitivity"], "LOW")
            self.assertEqual(
                [v["value"] for v in entry["values_seen"]], ["<AMOUNT_1>"]
            )
            bank_text = (workspace / "profile/answer_bank.jsonl").read_text(encoding="utf-8")
            self.assertNotIn(MASKED_AMOUNT, bank_text)

    def test_class_editor_errors_leave_files_unchanged(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_extracted_workspace(tmp)
            extract(workspace)
            before = (workspace / "profile/answer_bank.jsonl").read_text(encoding="utf-8")
            missing_entry = run_answer_bank(
                workspace,
                "--action",
                "set-class",
                "--entry-id",
                "ans_missing",
                "--sensitivity",
                "LOW",
            )
            self.assertEqual(missing_entry.returncode, 1)
            self.assertEqual(parse_json_output(missing_entry)["code"], "unknown_entry")
            bad_class = run_answer_bank(
                workspace,
                "--action",
                "set-class",
                "--entry-id",
                find_entry(read_entries(workspace), topic="policies")["id"],
                "--sensitivity",
                "NEVER STORE",
            )
            self.assertEqual(bad_class.returncode, 1)
            self.assertEqual(
                parse_json_output(bad_class)["code"], "invalid_sensitivity"
            )
            self.assertEqual(
                (workspace / "profile/answer_bank.jsonl").read_text(encoding="utf-8"),
                before,
            )
            no_bank_ws = make_workspace(Path(tmp) / "other")
            absent = run_answer_bank(
                no_bank_ws,
                "--action",
                "set-class",
                "--entry-id",
                "x",
                "--sensitivity",
                "LOW",
            )
            self.assertEqual(absent.returncode, 1)
            self.assertEqual(
                parse_json_output(absent)["code"], "answer_bank_missing"
            )


class HistoryTests(unittest.TestCase):
    def test_history_returns_last_five_redacted_exchanges_for_alias(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_extracted_workspace(tmp)
            extract(workspace)
            result = run_script(
                "history.py",
                "--workspace",
                str(workspace),
                "--alias",
                "rcpt_client_a",
                "--now",
                NOW,
            )
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(result.stderr, "")
            payload = parse_json_output(result)
            self.assertEqual(payload["status"], "ok")
            self.assertEqual(payload["alias"], "rcpt_client_a")
            self.assertEqual(payload["count"], 3)
            self.assertLessEqual(payload["count"], 5)
            dates = [item["date"] for item in payload["exchanges"]]
            self.assertEqual(dates, sorted(dates, reverse=True))
            self.assertEqual(
                dates,
                [
                    "2026-11-20T09:30:00+00:00",
                    "2026-09-10T09:30:00+00:00",
                    "2026-01-10T09:30:00+00:00",
                ],
            )
            for exchange in payload["exchanges"]:
                self.assertIn("date", exchange)
                self.assertIn("topic", exchange)
                self.assertIn("answer_pattern", exchange)
                self.assertNotIn("value", exchange)
            self.assertIn("Previous with this recipient:", payload["summary"])
            for sentinel in ALL_REAL_SENTINELS:
                self.assertNotIn(sentinel, result.stdout + result.stderr)

            limited = run_script(
                "history.py",
                "--workspace",
                str(workspace),
                "--alias",
                "rcpt_client_a",
                "--limit",
                "2",
            )
            self.assertEqual(limited.returncode, 0, limited.stderr)
            self.assertEqual(parse_json_output(limited)["count"], 2)

            unknown = run_script(
                "history.py",
                "--workspace",
                str(workspace),
                "--alias",
                "rcpt_nobody",
            )
            self.assertEqual(unknown.returncode, 0, unknown.stderr)
            unknown_payload = parse_json_output(unknown)
            self.assertEqual(unknown_payload["count"], 0)
            self.assertEqual(unknown_payload["exchanges"], [])
            self.assertIn("No previous exchanges", unknown_payload["summary"])

    def test_history_errors_and_no_private_read(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_extracted_workspace(tmp)
            no_bank_ws = make_workspace(Path(tmp) / "other")
            absent = run_script(
                "history.py", "--workspace", str(no_bank_ws), "--alias", "rcpt_client_a"
            )
            self.assertEqual(absent.returncode, 1)
            self.assertEqual(parse_json_output(absent)["code"], "answer_bank_missing")
            missing_alias = run_script("history.py", "--workspace", str(workspace))
            self.assertEqual(missing_alias.returncode, 1)
            self.assertEqual(parse_json_output(missing_alias)["code"], "alias_required")
            missing_ws = run_script(
                "history.py", "--workspace", str(Path(tmp) / "nope"), "--alias", "a"
            )
            self.assertEqual(missing_ws.returncode, 1)
            self.assertEqual(parse_json_output(missing_ws)["code"], "workspace_missing")
            bad_limit = run_script(
                "history.py",
                "--workspace",
                str(workspace),
                "--alias",
                "a",
                "--limit",
                "0",
            )
            self.assertEqual(bad_limit.returncode, 1)
            self.assertEqual(parse_json_output(bad_limit)["code"], "invalid_limit")


class SuggestTests(unittest.TestCase):
    def _suggest(self, workspace: Path, *extra: str):
        result = run_script(
            "suggest.py",
            "--workspace",
            str(workspace),
            "--now",
            NOW,
            *extra,
        )
        if result.returncode != 0:
            raise AssertionError(f"suggest failed: {result.stderr} {result.stdout}")
        for sentinel in ALL_REAL_SENTINELS:
            self.assertNotIn(sentinel, result.stdout + result.stderr)
        return parse_json_output(result), result

    def test_same_recipient_provenance_newest_first_change_and_no_other_alias_leak(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_extracted_workspace(tmp)
            extract(workspace)
            payload, _result = self._suggest(
                workspace,
                "--lang",
                "en",
                "--query",
                "delivery report timeline",
                "--recipient",
                "rcpt_client_a",
            )
            self.assertEqual(payload["status"], "ok")
            self.assertEqual(payload["lang"], "en")
            self.assertEqual(payload["recipient"], "rcpt_client_a")
            self.assertLessEqual(payload["count"], 5)
            suggestion = next(
                item
                for item in payload["suggestions"]
                if "deliver the report" in item["answer_pattern"]
            )
            self.assertEqual(suggestion["topic"], "durations")
            self.assertEqual(suggestion["sensitivity"], "LOW")
            self.assertEqual(suggestion["source"], "same_recipient")
            self.assertFalse(suggestion["from_other_recipients"])
            self.assertEqual(suggestion["times_used"], 3)
            self.assertEqual(suggestion["first_used"], "2026-01-10T09:30:00+00:00")
            self.assertEqual(suggestion["last_used"], "2026-11-20T09:30:00+00:00")
            self.assertEqual(suggestion["recipient_categories"], ["client"])
            self.assertEqual(suggestion["recipient_aliases"], ["rcpt_client_a"])
            self.assertEqual(suggestion["source_ids"], ["src_outlook_0001"])
            self.assertFalse(suggestion["outdated"])
            self.assertIsNone(suggestion["outdated_note"])
            # Newest value first and the change is mentioned with its date.
            values = suggestion["values"]
            self.assertEqual([v["value"] for v in values], ["within 3 weeks", "within 5 weeks"])
            self.assertTrue(values[0]["most_recent"])
            self.assertEqual(values[0]["count"], 2)
            self.assertEqual(values[1]["count"], 1)
            self.assertTrue(suggestion["changed"])
            self.assertEqual(suggestion["change"]["from"], "within 5 weeks")
            self.assertEqual(suggestion["change"]["to"], "within 3 weeks")
            self.assertEqual(suggestion["change"]["date"], "2026-09-10T09:30:00+00:00")
            self.assertIn("within 5 weeks", suggestion["change_note"])
            self.assertIn("within 3 weeks", suggestion["change_note"])
            # The other recipient's value and alias are not revealed.
            serialized = json.dumps(payload, ensure_ascii=False)
            self.assertNotIn("within 4 weeks", serialized)
            self.assertNotIn("rcpt_manager_b", serialized)
            # Same-recipient view of manager shows only manager's own value.
            manager_payload, _ = self._suggest(
                workspace,
                "--lang",
                "en",
                "--query",
                "delivery report timeline",
                "--recipient",
                "rcpt_manager_b",
            )
            manager_suggestion = next(
                item
                for item in manager_payload["suggestions"]
                if "deliver the report" in item["answer_pattern"]
            )
            self.assertEqual(
                [v["value"] for v in manager_suggestion["values"]], ["within 4 weeks"]
            )
            self.assertEqual(manager_suggestion["recipient_aliases"], ["rcpt_manager_b"])
            self.assertNotIn("rcpt_client_a", json.dumps(manager_payload, ensure_ascii=False))

    def test_masked_requires_same_recipient_and_cross_alias_is_rejected(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_extracted_workspace(tmp)
            extract(workspace)
            entries = read_entries(workspace)
            quote = find_entry(entries, topic="quotes_prices", sensitivity="MASKED")
            own, _ = self._suggest(
                workspace,
                "--lang",
                "en",
                "--query",
                "project quote price",
                "--recipient",
                "rcpt_client_a",
            )
            own_masked = next(
                (item for item in own["suggestions"] if item["entry_id"] == quote["id"]),
                None,
            )
            self.assertIsNotNone(own_masked)
            self.assertEqual(own_masked["sensitivity"], "MASKED")
            self.assertEqual(own_masked["source"], "same_recipient")
            self.assertEqual(own_masked["recipient_aliases"], ["rcpt_client_a"])
            self.assertEqual(
                [v["value"] for v in own_masked["values"]], ["<AMOUNT_1>"]
            )
            self.assertNotIn("EGP", json.dumps(own, ensure_ascii=False))

            # A recipient that never used this MASKED entry gets no suggestion at all.
            for other in ("rcpt_manager_b", "rcpt_old_c", "rcpt_ar_client"):
                cross, _ = self._suggest(
                    workspace,
                    "--lang",
                    "en",
                    "--query",
                    "project quote price",
                    "--recipient",
                    other,
                )
                ids = [item["entry_id"] for item in cross["suggestions"]]
                self.assertNotIn(quote["id"], ids)
                serialized = json.dumps(cross, ensure_ascii=False)
                self.assertNotIn("rcpt_client_a", serialized)
                self.assertNotIn(MASKED_AMOUNT, serialized)

            # Arabic MASKED payment entry is separate by language/recipient.
            ar_own, _ = self._suggest(
                workspace,
                "--lang",
                "ar",
                "--query",
                "الدفعة المقدمة فاتورة",
                "--recipient",
                "rcpt_ar_client",
            )
            ar_masked = [item for item in ar_own["suggestions"] if item["sensitivity"] == "MASKED"]
            self.assertTrue(ar_masked)
            self.assertEqual(ar_masked[0]["recipient_aliases"], ["rcpt_ar_client"])
            self.assertEqual([v["value"] for v in ar_masked[0]["values"]], ["<AMOUNT_2>"])
            ar_other, _ = self._suggest(
                workspace,
                "--lang",
                "ar",
                "--query",
                "الدفعة المقدمة فاتورة",
                "--recipient",
                "rcpt_client_a",
            )
            self.assertEqual(ar_other["count"], 0)

    def test_cross_recipient_low_is_pattern_level_labelled_and_hides_alias(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_extracted_workspace(tmp)
            extract(workspace)
            payload, _ = self._suggest(
                workspace,
                "--lang",
                "en",
                "--query",
                "refund policy",
                "--recipient",
                "rcpt_old_c",
            )
            policies = [
                item for item in payload["suggestions"] if item["topic"] == "policies"
            ]
            self.assertTrue(policies)
            suggestion = policies[0]
            self.assertEqual(suggestion["sensitivity"], "LOW")
            self.assertEqual(suggestion["source"], "other_recipients")
            self.assertEqual(suggestion["label"], "from other recipients")
            self.assertTrue(suggestion["from_other_recipients"])
            self.assertEqual(suggestion["recipient_aliases"], [])
            self.assertEqual(suggestion["recipient_categories"], ["client"])
            self.assertTrue(suggestion["values"])
            for value in suggestion["values"]:
                self.assertEqual(value["recipient_aliases"], [])
                self.assertFalse(value["used_with_recipient"])
                self.assertTrue(value["from_other_recipients"])
            serialized = json.dumps(payload, ensure_ascii=False)
            self.assertNotIn("rcpt_client_a", serialized)

    def test_outdated_flag_language_filter_k_cap_and_errors(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_extracted_workspace(tmp)
            extract(workspace)
            outdated, _ = self._suggest(
                workspace,
                "--lang",
                "en",
                "--query",
                "turnaround delivery",
                "--recipient",
                "rcpt_old_c",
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

            # Language is a hard filter; mixed entries never appear in en/ar.
            en_payload, _ = self._suggest(
                workspace,
                "--lang",
                "en",
                "--query",
                "delivery weeks timeline",
                "--recipient",
                "rcpt_client_a",
            )
            for item in en_payload["suggestions"]:
                self.assertEqual(item["lang"], "en")
                self.assertNotIn("Quick note", json.dumps(item, ensure_ascii=False))
            ar_payload, _ = self._suggest(
                workspace,
                "--lang",
                "ar",
                "--query",
                "التسليم الأسابيع مدة",
                "--recipient",
                "rcpt_ar_client",
            )
            for item in ar_payload["suggestions"]:
                self.assertEqual(item["lang"], "ar")
                self.assertNotIn("deliver the report", json.dumps(item, ensure_ascii=False))

            # k cap at 5 and deterministic ordering by relevance.
            many, _ = self._suggest(
                workspace,
                "--lang",
                "en",
                "--query",
                "payment delivery policy availability commitment quote deadline reason",
                "--recipient",
                "rcpt_client_a",
                "--k",
                "5",
            )
            self.assertEqual(many["count"], 5)
            self.assertEqual(len(many["suggestions"]), 5)
            scores = [item["score"] for item in many["suggestions"]]
            self.assertEqual(scores, sorted(scores, reverse=True))
            again, _ = self._suggest(
                workspace,
                "--lang",
                "en",
                "--query",
                "payment delivery policy availability commitment quote deadline reason",
                "--recipient",
                "rcpt_client_a",
            )
            self.assertEqual(many["suggestions"], again["suggestions"])
            fewer, _ = self._suggest(
                workspace,
                "--lang",
                "en",
                "--query",
                "payment delivery policy availability commitment quote deadline reason",
                "--recipient",
                "rcpt_client_a",
                "--k",
                "2",
            )
            self.assertEqual(fewer["count"], 2)

            # Errors are safe and do not echo private sentinels.
            cases = [
                (["--lang", "en", "--query", "x", "--recipient", "a"], "answer_bank_missing"),
            ]
            no_bank_ws = make_workspace(Path(tmp) / "other")
            for args, code in cases:
                result = run_script(
                    "suggest.py", "--workspace", str(no_bank_ws), "--now", NOW, *args
                )
                self.assertEqual(result.returncode, 1)
                self.assertEqual(parse_json_output(result)["code"], code)
            for args, code in [
                (["--lang", "fr", "--query", "x", "--recipient", "a"], "invalid_language"),
                (["--lang", "en", "--query", "", "--recipient", "a"], "invalid_query"),
                (["--lang", "en", "--query", "x", "--recipient", ""], "invalid_recipient"),
                (["--lang", "en", "--query", "x", "--recipient", "a", "--k", "0"], "invalid_k"),
            ]:
                result = run_script(
                    "suggest.py", "--workspace", str(workspace), "--now", NOW, *args
                )
                self.assertEqual(result.returncode, 1, args)
                self.assertEqual(parse_json_output(result)["code"], code, args)
                self.assertNotIn(PRIVATE_RAW_SENTINEL, result.stdout + result.stderr)


if __name__ == "__main__":
    unittest.main()
