"""Synthetic-fixture tests for email types, variations, weights, avoid phrases,
signature templates, and index tagging (ticket 12).

All addresses, aliases, names, signatures, and bodies are synthetic. Tests
assert per-language separation, thin flags at <8 emails, weights initialized
from observed Variation shares, avoid seeding minus user-used phrases,
verbatim redacted signature templates, index tagging that survives rebuilds,
and no Private Zone sentinel leakage into Safe Zone artifacts or output.
"""

from __future__ import annotations

import json
import sqlite3
import tempfile
import unittest
from pathlib import Path

from stage2_helpers import (
    make_workspace,
    parse_json_output,
    run_script,
    write_jsonl,
)

import build_index as build_lib
import email_types as email_types_lib
import email_types_common as common
import embedding_models as models_lib

NOW = "2026-12-15T00:00:00Z"
PRIVATE_SENTINEL = "PRIVATE-RAW-SENTINEL-9Q4"
NAME_SENTINEL = "Private-Name-Sentinel-7331"
LOCAL_SENTINEL = "localpart-sentinel-8822"
OWN_ADDRESS = "me@corp-synth.test"
EN_SENTINEL = "EN-ONLY-SENTINEL-1111"
AR_SENTINEL = "AR-ONLY-SENTINEL-2222"
MIXED_SENTINEL = "MIXED-ONLY-SENTINEL-3333"


def alias_for(name: str) -> str:
    return f"rcpt_{name}"


def make_record(
    record_id: str,
    *,
    language: str,
    subject: str,
    body: str,
    greeting: str,
    signoff: str,
    recipient_alias: str = "rcpt_client_a",
    recipient_category: str | None = None,
    signature_lines: list[str] | None = None,
    date: str = "2026-11-15T09:30:00+00:00",
    is_reply: bool = False,
    incoming_text: str = "",
) -> dict:
    record = {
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
        "is_reply": is_reply,
        "incoming_text": incoming_text,
        "length_words": len(body.split()),
        "recipient_alias": recipient_alias,
        "source_id": "src_outlook_0001",
    }
    if recipient_category is not None:
        record["recipient_category"] = recipient_category
    if signature_lines is not None:
        record["signature_lines"] = signature_lines
    return record


def short_payment_body(index: int, *, tone: str = "neutral") -> tuple[str, str]:
    if tone == "urgent":
        body = (
            f"URGENT: please confirm the invoice payment <AMOUNT_1> immediately and send the "
            f"receipt today for invoice {index}."
        )
        subject = f"Urgent invoice payment {index}"
    elif tone == "angry":
        body = (
            f"This is unacceptable and I am very disappointed about invoice {index}. "
            "Please review the payment complaint and fix the billing error."
        )
        subject = f"Complaint about invoice {index}"
    elif tone == "friendly":
        body = (
            f"Thanks for the invoice {index}! I really appreciate the payment update "
            "and the receipt, let me know if you need anything else."
        )
        subject = f"Thanks for the invoice {index}"
    else:
        body = (
            f"Please confirm the invoice payment <AMOUNT_1> and send the receipt for "
            f"invoice {index} so billing can close it."
        )
        subject = f"Invoice payment {index}"
    return subject, body


def detailed_payment_body(index: int, *, urgent: bool = False) -> tuple[str, str]:
    lead = "Urgent: " if urgent else ""
    body = "\n".join(
        [
            f"{lead}Please review the invoice payment summary for vendor account {index} and confirm the billing details.",
            "- Payment amount: <AMOUNT_1>",
            "- Invoice reference and receipt attached for the finance team review",
            "- Bank transfer confirmation requested before the next billing cycle closes",
            "Could you approve the payment quote and share the receipt with the team after the review is complete?",
            "This helps us confirm the invoice total, the billing schedule, and the payment record.",
        ]
    )
    subject = f"{lead}Invoice payment summary {index}"
    return subject, body


def en_scheduling_body(index: int, *, detailed: bool, phrase: str = "") -> tuple[str, str]:
    if detailed:
        body = "\n".join(
            [
                "Please review the meeting schedule and confirm availability for the planning call.",
                "- Monday morning meeting slot",
                "- Tuesday afternoon calendar review",
                "We need to reschedule the team meeting and confirm which time slot works for everyone.",
                "The agenda covers the project review, the next meeting, and the schedule for the month.",
            ]
        )
        subject = f"Meeting schedule {index}"
    else:
        prefix = f"{phrase} " if phrase else ""
        body = (
            f"{prefix}Hi, are you available for a meeting call tomorrow? "
            f"Please confirm the schedule slot for our calendar {index}!"
        )
        subject = f"Quick meeting {index}"
    return subject, body


def ar_short_payment_body(index: int) -> tuple[str, str]:
    body = (
        f"يرجى تأكيد دفع الفاتورة <AMOUNT_1> رقم {index} وإرسال الإيصال قبل الموعد، "
        "هل يمكنك ذلك؟"
    )
    return f"الفاتورة {index}", body


def ar_detailed_payment_body(index: int) -> tuple[str, str]:
    body = "\n".join(
        [
            f"يرجى مراجعة تفاصيل الفاتورة رقم {index} وتأكيد عملية الدفع مع قسم الحسابات قبل نهاية الأسبوع.",
            "- مبلغ الفاتورة <AMOUNT_1> والتحويل البنكي المطلوب",
            "- إرسال إيصال الدفع وتأكيد السداد بعد المراجعة الكاملة للفواتير",
            "نرجو تأكيد الفاتورة وسعر الخدمة وإرسال الإيصال حتى نتمكن من إغلاق ملف التحويل المالي.",
            "هذا يساعد الفريق على مراجعة الفواتير وتأكيد الدفع في الوقت المحدد دون تأخير.",
        ]
    )
    return f"تفاصيل الفاتورة {index}", body


def ar_ack_body(index: int, *, phrase: str = "") -> str:
    prefix = f"{phrase} " if phrase else ""
    return f"{prefix}شكرا جزيلا على التوضيح، تم الاستلام بنجاح {index}."


EN_SIGNATURE = ["<ME>", "<ORG_1>"]
AR_SIGNATURE = ["<ME>", "<ORG_1>"]


def synthetic_corpus(workspace: Path) -> dict:
    records: list[dict] = []
    # English payment: 8 emails (not thin): 5 short + 3 detailed = 2 variations.
    for index in range(5):
        tone = ["urgent", "angry", "friendly", "neutral", "neutral"][index]
        subject, body = short_payment_body(index, tone=tone)
        records.append(
            make_record(
                f"em_en_pay_{index:02d}",
                language="en",
                subject=subject,
                body=body,
                greeting="Dear <PERSON_1>,",
                signoff="Best regards,",
                recipient_alias=alias_for("client_a"),
                recipient_category="client",
                signature_lines=EN_SIGNATURE,
            )
        )
    for index in range(5, 8):
        subject, body = detailed_payment_body(index)
        records.append(
            make_record(
                f"em_en_pay_{index:02d}",
                language="en",
                subject=subject,
                body=body,
                greeting="Dear <PERSON_1>,",
                signoff="Best regards,",
                recipient_alias=alias_for("client_a"),
                recipient_category="client",
                signature_lines=EN_SIGNATURE,
            )
        )
    # English scheduling: 7 emails (thin: <8): 4 short + 3 detailed.
    for index in range(3):
        subject, body = en_scheduling_body(
            index,
            detailed=False,
            phrase="I hope this email finds you well." if index == 0 else "",
        )
        records.append(
            make_record(
                f"em_en_sched_{index:02d}",
                language="en",
                subject=subject,
                body=body,
                greeting="Hi <PERSON_1>,",
                signoff="Thanks,",
                recipient_alias=alias_for("manager_a"),
                recipient_category="manager",
                signature_lines=EN_SIGNATURE,
            )
        )
    for index in range(3, 7):
        subject, body = en_scheduling_body(index, detailed=index < 6)
        # Force exactly 7 scheduling emails: one short body without "!" for variety.
        records.append(
            make_record(
                f"em_en_sched_{index:02d}",
                language="en",
                subject=subject,
                body=body,
                greeting="Dear <PERSON_1>," if index >= 4 else "Hi <PERSON_1>,",
                signoff="Best regards," if index >= 4 else "Thanks,",
                recipient_alias=alias_for("manager_a"),
                recipient_category="manager",
                signature_lines=EN_SIGNATURE,
            )
        )
    # Arabic payment: 8 emails (not thin): 5 short + 3 detailed.
    for index in range(5):
        subject, body = ar_short_payment_body(index)
        records.append(
            make_record(
                f"em_ar_pay_{index:02d}",
                language="ar",
                subject=subject,
                body=body,
                greeting="تحية طيبة <PERSON_1>،",
                signoff="مع التحية،",
                recipient_alias=alias_for("client_b"),
                recipient_category="client",
                signature_lines=AR_SIGNATURE,
            )
        )
    for index in range(5, 8):
        subject, body = ar_detailed_payment_body(index)
        records.append(
            make_record(
                f"em_ar_pay_{index:02d}",
                language="ar",
                subject=subject,
                body=body,
                greeting="تحية طيبة <PERSON_1>،",
                signoff="مع التحية،",
                recipient_alias=alias_for("client_b"),
                recipient_category="client",
                signature_lines=AR_SIGNATURE,
            )
        )
    # Arabic acknowledgement: 2 emails (thin).
    for index in range(2):
        records.append(
            make_record(
                f"em_ar_ack_{index:02d}",
                language="ar",
                subject="شكرا على التوضيح",
                body=ar_ack_body(
                    index,
                    phrase="أتمنى أن تكون بخير" if index == 0 else "",
                ),
                greeting="مرحبا <PERSON_1>،",
                signoff="شكرا،",
                recipient_alias=alias_for("peer_b"),
                recipient_category="colleague",
                signature_lines=AR_SIGNATURE,
            )
        )
    # Mixed language bucket must stay separate from both en and ar.
    records.append(
        make_record(
            "em_mixed_00",
            language="mixed",
            subject=f"invoice payment {MIXED_SENTINEL}",
            body=f"Please confirm invoice payment {MIXED_SENTINEL} receipt.",
            greeting="Hello <PERSON_1>,",
            signoff="Best,",
            recipient_alias=alias_for("mixed_a"),
            signature_lines=EN_SIGNATURE,
        )
    )
    write_jsonl(workspace / "data/safe/emails_redacted.jsonl", records)
    return {"records": records}


def write_private_sentinels(workspace: Path) -> None:
    (workspace / "data/private/raw/secret.eml").write_text(
        f"Subject: {PRIVATE_SENTINEL}\n\n{PRIVATE_SENTINEL}\n", encoding="utf-8"
    )
    (workspace / "data/private/facts.json").write_text(
        json.dumps({"realName": PRIVATE_SENTINEL}), encoding="utf-8"
    )
    (workspace / "data/private/maps/names.txt").write_text(
        "\n".join([PRIVATE_SENTINEL, NAME_SENTINEL, LOCAL_SENTINEL]) + "\n",
        encoding="utf-8",
    )
    (workspace / "data/private/maps/identity_sources.json").write_text(
        json.dumps(
            {
                "schema": 1,
                "my_names": ["Synthetic Owner"],
                "display_names": [NAME_SENTINEL],
                "local_parts": [LOCAL_SENTINEL],
                "signature_lines": [],
                "domains": ["corp-synth.test"],
                "addresses": [OWN_ADDRESS],
                "own_addresses": [OWN_ADDRESS],
            },
            ensure_ascii=False,
        ),
        encoding="utf-8",
    )


def run_email_types(workspace: Path, *extra: str):
    return run_script(
        "email_types.py",
        "--workspace",
        str(workspace),
        "--action",
        "analyze",
        "--now",
        NOW,
        *extra,
    )


def read_state(workspace: Path) -> dict:
    return json.loads(
        (workspace / "profile" / "email_types_state.json").read_text(encoding="utf-8")
    )


def find_type(state: dict, type_id: str) -> dict:
    return next(entry for entry in state["types"] if entry["id"] == type_id)


def index_rows(workspace: Path) -> dict[str, dict]:
    connection = sqlite3.connect(str(workspace / "data" / "safe" / "index.sqlite"))
    try:
        rows = connection.execute(
            'SELECT id, "type", recipient_category, tone FROM emails'
        ).fetchall()
    finally:
        connection.close()
    return {
        str(row[0]): {
            "type": row[1],
            "recipient_category": row[2],
            "tone": row[3],
        }
        for row in rows
    }


class EmailTypesClusteringTests(unittest.TestCase):
    def test_clusters_types_and_variations_per_language_with_required_fields(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp), addresses=[OWN_ADDRESS])
            write_private_sentinels(workspace)
            synthetic_corpus(workspace)

            result = run_email_types(workspace)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(result.stderr, "")
            payload = parse_json_output(result)
            self.assertEqual(payload["status"], "ok")
            self.assertEqual(payload["action"], "analyze")

            state = read_state(workspace)
            self.assertEqual(state["schema"], 1)
            self.assertEqual(state["thresholds"]["thinBelowEmails"], 8)
            self.assertEqual(state["generatedAt"], NOW)

            # Language buckets are separate and never mixed.
            self.assertEqual(state["languages"]["en"]["emailCount"], 15)
            self.assertEqual(state["languages"]["ar"]["emailCount"], 10)
            self.assertEqual(state["languages"]["mixed"]["emailCount"], 1)

            en_payment = find_type(state, "payment")["languages"]["en"]
            en_sched = find_type(state, "scheduling")["languages"]["en"]
            ar_payment = find_type(state, "payment")["languages"]["ar"]
            ar_ack = find_type(state, "acknowledgement")["languages"]["ar"]
            mixed_payment = find_type(state, "payment")["languages"]["mixed"]

            self.assertEqual(en_payment["count"], 8)
            self.assertAlmostEqual(en_payment["share"], 8 / 15, places=3)
            self.assertFalse(en_payment["thin"])
            self.assertEqual(en_sched["count"], 7)
            self.assertTrue(en_sched["thin"])  # < 8 emails
            self.assertEqual(ar_payment["count"], 8)
            self.assertFalse(ar_payment["thin"])
            self.assertEqual(ar_ack["count"], 2)
            self.assertTrue(ar_ack["thin"])
            self.assertEqual(mixed_payment["count"], 1)
            self.assertTrue(mixed_payment["thin"])

            # Variability: top <=3 variations, shares sum to 1, required fields.
            for lang_entry in (en_payment, en_sched, ar_payment, ar_ack, mixed_payment):
                variations = lang_entry["variations"]
                self.assertGreaterEqual(len(variations), 1)
                self.assertLessEqual(len(variations), 3)
                self.assertAlmostEqual(
                    sum(item["share"] for item in variations), 1.0, places=3
                )
                for item in variations:
                    self.assertAlmostEqual(item["share"], item["count"] / lang_entry["count"], places=3)
                    self.assertTrue(item["id"])
                    self.assertTrue(item["name"])
                    self.assertTrue(item["description"])
                    self.assertTrue(item["skeleton"])
                    self.assertIn("Greeting", item["skeleton"])
                    self.assertLessEqual(item["lengthP10"], item["lengthP90"])
                    self.assertLessEqual(len(item["exampleIds"]), 3)
                    self.assertGreaterEqual(len(item["exampleIds"]), 1)
            self.assertTrue(en_payment["whenUsed"])

            # Type files exist per type x language with all required fields.
            for rel in state["typeFiles"]:
                self.assertTrue((workspace / rel).is_file(), rel)
                self.assertRegex(rel, r"^profile/email_types/[a-z_]+_(en|ar|mixed)\.md$")

            pay_en = (workspace / "profile/email_types/payment_en.md").read_text(encoding="utf-8")
            self.assertIn("Payment / invoice", pay_en)
            self.assertIn("English (en)", pay_en)
            self.assertIn("When you use it:", pay_en)
            self.assertIn("8 of 15", pay_en)
            self.assertIn("53.3%", pay_en)
            self.assertIn("Thin: no", pay_en)
            self.assertIn("Description:", pay_en)
            self.assertIn("Share:", pay_en)
            self.assertIn("Skeleton:", pay_en)
            self.assertIn("Length range (p10–p90):", pay_en)
            self.assertIn("Example ids:", pay_en)
            for variation in en_payment["variations"]:
                self.assertIn(variation["name"], pay_en)
                for example_id in variation["exampleIds"]:
                    self.assertIn(example_id, pay_en)

            sched_en = (workspace / "profile/email_types/scheduling_en.md").read_text(encoding="utf-8")
            self.assertIn("Thin: yes", sched_en)
            self.assertIn("7 of 15", sched_en)

            pay_ar = (workspace / "profile/email_types/payment_ar.md").read_text(encoding="utf-8")
            self.assertIn("Arabic (ar)", pay_ar)
            self.assertIn("8 of 10", pay_ar)
            self.assertIn("Thin: no", pay_ar)
            ack_ar = (workspace / "profile/email_types/acknowledgement_ar.md").read_text(encoding="utf-8")
            self.assertIn("Thin: yes", ack_ar)
            self.assertIn("2 of 10", ack_ar)

            # Never mix languages: English file has no Arabic example ids or counts;
            # Arabic file has no English ids/content; mixed stays in its own bucket.
            en_ids = {
                item_id
                for item in en_payment["variations"]
                for item_id in item["exampleIds"]
            }
            ar_ids = {
                item_id
                for item in ar_payment["variations"]
                for item_id in item["exampleIds"]
            }
            self.assertTrue(all(not item_id.startswith("em_ar_") for item_id in en_ids))
            self.assertTrue(all(not item_id.startswith("em_en_") for item_id in ar_ids))
            self.assertTrue(all(not item_id.startswith("em_mixed_") for item_id in en_ids))
            self.assertNotIn("em_mixed_00", pay_en)
            self.assertNotIn("em_mixed_00", pay_ar)
            self.assertNotIn("Dear", pay_ar)
            self.assertNotIn("تحية", pay_en)
            mixed_file = (workspace / "profile/email_types/payment_mixed.md").read_text(
                encoding="utf-8"
            )
            self.assertIn("mixed", mixed_file.lower())
            self.assertNotIn("em_en_pay_", mixed_file)
            self.assertNotIn("em_ar_pay_", mixed_file)

            # Tone/type/language/variation tags per email in state.
            tags = state["emailTags"]
            self.assertEqual(len(tags), 26)
            self.assertEqual(tags["em_en_pay_00"]["type"], "payment")
            self.assertEqual(tags["em_en_pay_00"]["tone"], "urgent")
            self.assertEqual(tags["em_en_pay_01"]["tone"], "angry")
            self.assertEqual(tags["em_en_pay_02"]["tone"], "friendly")
            self.assertEqual(tags["em_en_pay_03"]["tone"], "neutral")
            self.assertEqual(tags["em_en_sched_00"]["type"], "scheduling")
            self.assertEqual(tags["em_ar_pay_00"]["type"], "payment")
            self.assertEqual(tags["em_ar_pay_00"]["language"], "ar")
            self.assertEqual(tags["em_ar_ack_00"]["type"], "acknowledgement")
            self.assertEqual(tags["em_mixed_00"]["language"], "mixed")
            self.assertIn(tags["em_en_pay_00"]["variationId"], {
                item["id"] for item in en_payment["variations"]
            })
            for tag in tags.values():
                self.assertIn(tag["tone"], ("friendly", "neutral", "urgent", "angry"))

            # Deterministic re-run: same state (same --now).
            again = run_email_types(workspace)
            self.assertEqual(again.returncode, 0, again.stderr)
            self.assertEqual(read_state(workspace), state)

            # Reply-type taxonomy alignment exposed for ticket 18.
            self.assertEqual(
                state["replyTypeMap"],
                {
                    "reply_payment": "payment",
                    "reply_schedule": "scheduling",
                    "reply_followup": "follow_up",
                    "reply_request": "request",
                    "reply_acknowledgement": "acknowledgement",
                    "reply_general": "general",
                },
            )
            self.assertIn("replyTypeMap", payload)

            # No private sentinel / address leakage in artifacts or stdout.
            combined = result.stdout + result.stderr
            for rel in (
                "profile/email_types_state.json",
                "profile/weights.json",
                "profile/avoid_phrases.txt",
                "profile/signature_en.txt",
                "profile/signature_ar.txt",
                "profile/email_types/payment_en.md",
                "profile/email_types/payment_ar.md",
                "profile/email_types/scheduling_en.md",
                "profile/email_types/acknowledgement_ar.md",
                "profile/email_types/payment_mixed.md",
            ):
                combined += (workspace / rel).read_text(encoding="utf-8")
            for forbidden in (
                PRIVATE_SENTINEL,
                NAME_SENTINEL,
                LOCAL_SENTINEL,
                OWN_ADDRESS,
                "corp-synth.test",
                "@",
            ):
                self.assertNotIn(forbidden, combined)

    def test_merges_extra_structural_clusters_into_top_three_variations(self):
        # Construct one type/language with 4 distinct structural groups.
        records = []
        specs = [
            # id, greeting, signoff, body, has_question
            ("a", "Dear <PERSON_1>,", "Best regards,", "Please confirm invoice payment short one?"),
            ("b", "Hi <PERSON_1>,", "Thanks,", "Please confirm invoice payment short two?"),
            ("c", "Dear <PERSON_1>,", "Best regards,", "Please confirm invoice payment " + " ".join(["detail"] * 60) + "?"),
            ("d", "Dear <PERSON_1>,", "Best regards,", "Please confirm invoice payment.\n- item one\n- item two"),
            ("e", "Dear <PERSON_1>,", "Best regards,", "Please confirm invoice payment.\n- item one\n- item two"),
            ("f", "Dear <PERSON_1>,", "Best regards,", "Please confirm invoice payment.\n- item one\n- item two"),
            ("g", "Dear <PERSON_1>,", "Best regards,", "Please confirm invoice payment " + " ".join(["detail"] * 60)),
            ("h", "Dear <PERSON_1>,", "Best regards,", "Please confirm invoice payment " + " ".join(["detail"] * 60)),
        ]
        for index, (key, greeting, signoff, body) in enumerate(specs):
            records.append(
                make_record(
                    f"em_{key}",
                    language="en",
                    subject="Invoice payment",
                    body=body,
                    greeting=greeting,
                    signoff=signoff,
                    signature_lines=["<ME>"],
                )
            )
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp), addresses=[OWN_ADDRESS])
            write_jsonl(workspace / "data/safe/emails_redacted.jsonl", records)
            result = run_email_types(workspace)
            self.assertEqual(result.returncode, 0, result.stderr)
            state = read_state(workspace)
            lang_entry = find_type(state, "payment")["languages"]["en"]
            self.assertEqual(lang_entry["count"], 8)
            # Top-3 cap: extra clusters merged into the nearest kept variation.
            self.assertLessEqual(len(lang_entry["variations"]), 3)
            self.assertAlmostEqual(
                sum(item["count"] for item in lang_entry["variations"]), 8
            )
            variant_ids = {item["id"] for item in lang_entry["variations"]}
            for tag in state["emailTags"].values():
                self.assertIn(tag["variationId"], variant_ids)


class WeightsAvoidAndSignatureTests(unittest.TestCase):
    def test_weights_initialize_from_observed_shares_and_are_learning_ready(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp), addresses=[OWN_ADDRESS])
            write_private_sentinels(workspace)
            synthetic_corpus(workspace)
            result = run_email_types(workspace)
            self.assertEqual(result.returncode, 0, result.stderr)
            state = read_state(workspace)

            weights_path = workspace / "profile/weights.json"
            self.assertTrue(weights_path.is_file())
            weights = json.loads(weights_path.read_text(encoding="utf-8"))
            self.assertEqual(weights["schema"], 1)
            self.assertEqual(weights["source"], "observed_shares")
            self.assertEqual(weights["updatedAt"], NOW)
            self.assertEqual(weights["defaults"]["minShare"], 0.1)
            self.assertEqual(weights["defaults"]["smoothing"], "laplace")

            for type_entry in state["types"]:
                for lang, lang_entry in type_entry["languages"].items():
                    bucket = weights["types"][type_entry["id"]][lang]
                    self.assertEqual(bucket["totalEmails"], lang_entry["count"])
                    variations = bucket["variations"]
                    self.assertEqual(
                        set(variations.keys()),
                        {item["id"] for item in lang_entry["variations"]},
                    )
                    self.assertAlmostEqual(
                        sum(item["weight"] for item in variations.values()), 1.0, places=3
                    )
                    for item in lang_entry["variations"]:
                        stored = variations[item["id"]]
                        self.assertAlmostEqual(stored["weight"], item["share"], places=4)
                        self.assertAlmostEqual(stored["observedShare"], item["share"], places=4)
                        self.assertEqual(stored["count"], item["count"])
                        self.assertEqual(stored["name"], item["name"])
                        self.assertEqual(stored["picks"], 0)
                        self.assertEqual(stored["recipientCategories"], {})
            # No language mixing in weight buckets.
            self.assertNotIn("ar", weights["types"]["scheduling"])
            self.assertEqual(set(weights["types"]["payment"].keys()), {"en", "ar", "mixed"})

    def test_avoid_phrases_seed_both_languages_minus_user_used(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp), addresses=[OWN_ADDRESS])
            synthetic_corpus(workspace)
            result = run_email_types(workspace)
            self.assertEqual(result.returncode, 0, result.stderr)
            state = read_state(workspace)

            avoid_text = (workspace / "profile/avoid_phrases.txt").read_text(encoding="utf-8")
            lines = [line for line in avoid_text.splitlines() if line.strip()]
            # The two seeded phrases present in the synthetic emails are removed.
            self.assertNotIn("I hope this email finds you well", lines)
            self.assertNotIn("أتمنى أن تكون بخير", lines)
            # Other seeded openers/closers remain, in both languages.
            self.assertIn("I hope this message finds you well", lines)
            self.assertIn("Please do not hesitate to reach out", lines)
            self.assertIn("I look forward to hearing from you", lines)
            self.assertIn("أتمنى أن تكونوا بأفضل حال", lines)
            self.assertIn("لا تتردد في التواصل معي", lines)
            self.assertIn("أتطلع إلى سماع ردكم", lines)
            has_arabic = any(any("\u0600" <= ch <= "\u06ff" for ch in line) for line in lines)
            has_latin = any(any(ch.isascii() and ch.isalpha() for ch in line) for line in lines)
            self.assertTrue(has_arabic)
            self.assertTrue(has_latin)
            self.assertEqual(state["avoidPhrases"]["path"], "profile/avoid_phrases.txt")
            self.assertEqual(state["avoidPhrases"]["phrases"], lines)
            self.assertIn("I hope this email finds you well", state["avoidPhrases"]["removed"])
            self.assertIn("أتمنى أن تكون بخير", state["avoidPhrases"]["removed"])
            for used in ("I hope this email finds you well", "أتمنى أن تكون بخير"):
                self.assertNotIn(used, lines)

    def test_avoid_matching_ignores_case_diacritics_and_whitespace(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp), addresses=[OWN_ADDRESS])
            records = [
                make_record(
                    "em_1",
                    language="en",
                    subject="Quick note",
                    body="i   HOPE this EMAIL finds you well. Let us meet.",
                    greeting="Hi <PERSON_1>,",
                    signoff="Thanks,",
                ),
                make_record(
                    "em_2",
                    language="ar",
                    subject="ملاحظة",
                    body="أَتمنى أن تكون بخير، شكرا على التوضيح",
                    greeting="مرحبا <PERSON_1>،",
                    signoff="شكرا،",
                ),
                make_record(
                    "em_3",
                    language="en",
                    subject="Invoice payment",
                    body="Please confirm the invoice payment and send the receipt.",
                    greeting="Dear <PERSON_1>,",
                    signoff="Best regards,",
                ),
                make_record(
                    "em_4",
                    language="en",
                    subject="Invoice payment",
                    body="Please confirm the invoice payment receipt.",
                    greeting="Dear <PERSON_1>,",
                    signoff="Best regards,",
                ),
            ]
            write_jsonl(workspace / "data/safe/emails_redacted.jsonl", records)
            result = run_email_types(workspace)
            self.assertEqual(result.returncode, 0, result.stderr)
            lines = [
                line
                for line in (workspace / "profile/avoid_phrases.txt")
                .read_text(encoding="utf-8")
                .splitlines()
                if line.strip()
            ]
            self.assertNotIn("I hope this email finds you well", lines)
            self.assertNotIn("أتمنى أن تكون بخير", lines)

    def test_signature_templates_are_extracted_verbatim_per_language(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp), addresses=[OWN_ADDRESS])
            write_private_sentinels(workspace)
            synthetic_corpus(workspace)
            result = run_email_types(workspace)
            self.assertEqual(result.returncode, 0, result.stderr)
            state = read_state(workspace)

            sig_en = (workspace / "profile/signature_en.txt").read_text(encoding="utf-8")
            sig_ar = (workspace / "profile/signature_ar.txt").read_text(encoding="utf-8")
            # Most frequent real closing block, with placeholders kept verbatim.
            self.assertEqual(sig_en, "Best regards,\n<ME>\n<ORG_1>\n")
            self.assertEqual(sig_ar, "مع التحية،\n<ME>\n<ORG_1>\n")
            self.assertTrue(state["signatures"]["en"]["found"])
            self.assertEqual(state["signatures"]["en"]["path"], "profile/signature_en.txt")
            self.assertEqual(state["signatures"]["en"]["template"], "Best regards,\n<ME>\n<ORG_1>")
            self.assertEqual(state["signatures"]["ar"]["template"], "مع التحية،\n<ME>\n<ORG_1>")
            # No mixed-language signature files.
            self.assertNotIn("مع التحية", sig_en)
            self.assertNotIn("Best regards", sig_ar)
            for forbidden in (PRIVATE_SENTINEL, NAME_SENTINEL, LOCAL_SENTINEL):
                self.assertNotIn(forbidden, sig_en + sig_ar + json.dumps(state, ensure_ascii=False))

    def test_signature_falls_back_to_private_identity_redacted_locally_never_generated(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(
                Path(tmp),
                addresses=[OWN_ADDRESS],
                display_names={
                    "latin": "Mira Sentinel",
                    "arabic": "ميرا سنتينل",
                },
            )
            identity_path = workspace / "data/private/maps/identity_sources.json"
            identity_path.write_text(
                json.dumps(
                    {
                        "schema": 1,
                        "my_names": ["Mira Sentinel", "ميرا سنتينل"],
                        "display_names": ["Private-Contact-Sentinel"],
                        "local_parts": ["private-local"],
                        "signature_lines": [
                            "Mira Sentinel",
                            "Private-Contact-Sentinel",
                            "ميرا سنتينل",
                        ],
                        "domains": ["corp-synth.test"],
                        "addresses": [OWN_ADDRESS],
                        "own_addresses": [OWN_ADDRESS],
                    },
                    ensure_ascii=False,
                ),
                encoding="utf-8",
            )
            (workspace / "data/private/maps/names.txt").write_text(
                "Mira Sentinel\nPrivate-Contact-Sentinel\nميرا سنتينل\n", encoding="utf-8"
            )
            (workspace / "data/private/maps/placeholder_map.json").write_text(
                json.dumps({"schema": 1, "placeholders": {}}), encoding="utf-8"
            )
            records = [
                make_record(
                    "em_1",
                    language="en",
                    subject="Invoice payment",
                    body="Please confirm the invoice payment and send the receipt.",
                    greeting="Dear <PERSON_1>,",
                    signoff="",
                ),
                make_record(
                    "em_2",
                    language="en",
                    subject="Invoice payment",
                    body="Please confirm the invoice payment receipt.",
                    greeting="Dear <PERSON_1>,",
                    signoff="",
                ),
                make_record(
                    "em_3",
                    language="ar",
                    subject="الفاتورة",
                    body="يرجى تأكيد دفع الفاتورة وإرسال الإيصال.",
                    greeting="تحية طيبة <PERSON_1>،",
                    signoff="",
                ),
            ]
            write_jsonl(workspace / "data/safe/emails_redacted.jsonl", records)
            result = run_email_types(workspace)
            self.assertEqual(result.returncode, 0, result.stderr)
            state = read_state(workspace)
            sig_en = (workspace / "profile/signature_en.txt").read_text(encoding="utf-8")
            sig_ar = (workspace / "profile/signature_ar.txt").read_text(encoding="utf-8")
            self.assertTrue(state["signatures"]["en"]["found"])
            self.assertEqual(state["signatures"]["en"]["source"], "private_redacted")
            self.assertTrue(state["signatures"]["ar"]["found"])
            self.assertEqual(state["signatures"]["ar"]["source"], "private_redacted")
            self.assertIn("<ME>", sig_en)
            self.assertIn("<ME>", sig_ar)
            combined = (
                result.stdout
                + result.stderr
                + sig_en
                + sig_ar
                + json.dumps(state, ensure_ascii=False)
                + "".join(
                    path.read_text(encoding="utf-8")
                    for path in (workspace / "profile/email_types").glob("*.md")
                )
            )
            for forbidden in (
                "Mira Sentinel",
                "ميرا سنتينل",
                "Private-Contact-Sentinel",
                "private-local",
                OWN_ADDRESS,
                "corp-synth.test",
            ):
                self.assertNotIn(forbidden, combined)

    def test_signatures_absent_are_left_empty_never_generated(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp), addresses=[OWN_ADDRESS])
            records = [
                make_record(
                    "em_1",
                    language="en",
                    subject="Invoice payment",
                    body="Please confirm the invoice payment and send the receipt.",
                    greeting="Dear <PERSON_1>,",
                    signoff="",
                )
            ]
            write_jsonl(workspace / "data/safe/emails_redacted.jsonl", records)
            result = run_email_types(workspace)
            self.assertEqual(result.returncode, 0, result.stderr)
            state = read_state(workspace)
            self.assertEqual(
                (workspace / "profile/signature_en.txt").read_text(encoding="utf-8"), ""
            )
            self.assertEqual(
                (workspace / "profile/signature_ar.txt").read_text(encoding="utf-8"), ""
            )
            self.assertFalse(state["signatures"]["en"]["found"])
            self.assertFalse(state["signatures"]["ar"]["found"])
            self.assertEqual(state["signatures"]["en"]["template"], "")


class IndexTaggingAndLabelsTests(unittest.TestCase):
    def test_index_tags_type_tone_and_preserves_categories_across_rebuilds(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp), addresses=[OWN_ADDRESS])
            write_private_sentinels(workspace)
            synthetic_corpus(workspace)

            # Build an index first, with pre-existing recipient_category tags.
            build = build_lib.build_index(
                workspace, embedder=models_lib.FakeEmbedder(), now=NOW
            )
            self.assertEqual(build["status"], "ok")
            connection = sqlite3.connect(str(workspace / "data/safe/index.sqlite"))
            try:
                connection.execute(
                    "UPDATE emails SET recipient_category = ? WHERE id = ?",
                    ("vip-custom", "em_en_pay_00"),
                )
                connection.execute(
                    "UPDATE emails SET recipient_category = ? WHERE id = ?",
                    ("client", "em_en_pay_01"),
                )
                connection.commit()
            finally:
                connection.close()
            self.assertIsNone(index_rows(workspace)["em_en_pay_00"]["type"])

            result = run_email_types(workspace)
            self.assertEqual(result.returncode, 0, result.stderr)
            rows = index_rows(workspace)
            self.assertEqual(rows["em_en_pay_00"]["type"], "payment")
            self.assertEqual(rows["em_en_pay_00"]["tone"], "urgent")
            # Existing recipient_category tags are preserved (not clobbered).
            self.assertEqual(rows["em_en_pay_00"]["recipient_category"], "vip-custom")
            self.assertEqual(rows["em_en_pay_01"]["recipient_category"], "client")
            self.assertEqual(rows["em_ar_ack_00"]["type"], "acknowledgement")
            self.assertEqual(rows["em_ar_ack_00"]["tone"], "friendly")
            self.assertEqual(rows["em_mixed_00"]["type"], "payment")

            # Tags survive an index rebuild even though the redacted dataset has
            # no type/tone fields.
            rebuild = build_lib.build_index(
                workspace, embedder=models_lib.FakeEmbedder(), now=NOW
            )
            self.assertEqual(rebuild["status"], "ok")
            rebuilt = index_rows(workspace)
            self.assertEqual(rebuilt["em_en_pay_00"]["type"], "payment")
            self.assertEqual(rebuilt["em_en_pay_00"]["tone"], "urgent")
            # Rebuilds restore recipient_category from the redacted record/canonical map.
            self.assertEqual(rebuilt["em_en_pay_00"]["recipient_category"], "client")
            self.assertEqual(rebuilt["em_en_sched_00"]["type"], "scheduling")
            self.assertEqual(rebuilt["em_ar_pay_03"]["type"], "payment")
            self.assertEqual(rebuilt["em_ar_pay_03"]["tone"], "neutral")
            self.assertEqual(rebuilt["em_mixed_00"]["type"], "payment")

    def test_apply_labels_updates_state_and_files_and_rejects_invalid_labels(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp), addresses=[OWN_ADDRESS])
            synthetic_corpus(workspace)
            first = run_email_types(workspace)
            self.assertEqual(first.returncode, 0, first.stderr)
            state = read_state(workspace)
            en_payment = find_type(state, "payment")["languages"]["en"]
            variation_id = en_payment["variations"][0]["id"]
            deterministic_md = (
                workspace / "profile/email_types/payment_en.md"
            ).read_text(encoding="utf-8")
            self.assertEqual(state["composerLabels"]["status"], "deterministic")

            labels_path = workspace / "data/safe/stats/email_type_labels.json"
            labels_path.parent.mkdir(parents=True, exist_ok=True)
            labels = {
                "languages": {
                    "en": {
                        "payment": {
                            "whenUsed": "Used when settling a client invoice and confirming payment.",
                            "variations": {
                                variation_id: {
                                    "name": "Swift invoice confirmation",
                                    "description": "Short, formal payment confirmation with a direct receipt request.",
                                }
                            },
                        }
                    }
                }
            }
            labels_path.write_text(json.dumps(labels), encoding="utf-8")
            applied = run_script(
                "email_types.py",
                "--workspace",
                str(workspace),
                "--action",
                "apply-labels",
                "--labels-file",
                str(labels_path),
                "--now",
                NOW,
                "--composer-status",
                "applied",
                "--calls",
                "2",
            )
            self.assertEqual(applied.returncode, 0, applied.stderr)
            payload = parse_json_output(applied)
            self.assertEqual(payload["status"], "ok")
            updated = read_state(workspace)
            self.assertEqual(updated["composerLabels"]["status"], "applied")
            self.assertEqual(updated["composerLabels"]["calls"], 2)
            en_after = find_type(updated, "payment")["languages"]["en"]
            self.assertEqual(
                en_after["whenUsed"],
                "Used when settling a client invoice and confirming payment.",
            )
            self.assertEqual(en_after["variations"][0]["name"], "Swift invoice confirmation")
            self.assertEqual(
                en_after["variations"][0]["description"],
                "Short, formal payment confirmation with a direct receipt request.",
            )
            md_after = (
                workspace / "profile/email_types/payment_en.md"
            ).read_text(encoding="utf-8")
            self.assertNotEqual(md_after, deterministic_md)
            self.assertIn("When you use it: Used when settling a client invoice", md_after)
            self.assertIn("Swift invoice confirmation", md_after)
            # Other languages untouched.
            self.assertEqual(
                find_type(updated, "payment")["languages"]["ar"],
                find_type(state, "payment")["languages"]["ar"],
            )

            # Invalid labels (unknown variation) are rejected without rewriting.
            bad_path = workspace / "data/safe/stats/email_type_labels_bad.json"
            bad_path.write_text(
                json.dumps(
                    {
                        "languages": {
                            "en": {
                                "payment": {
                                    "variations": {
                                        "payment__en__does-not-exist": {
                                            "name": "Nope",
                                            "description": "Nope",
                                        }
                                    }
                                }
                            }
                        }
                    }
                ),
                encoding="utf-8",
            )
            before_bad = read_state(workspace)
            bad = run_script(
                "email_types.py",
                "--workspace",
                str(workspace),
                "--action",
                "apply-labels",
                "--labels-file",
                str(bad_path),
                "--now",
                NOW,
                "--composer-status",
                "applied",
            )
            self.assertEqual(bad.returncode, 1)
            self.assertEqual(parse_json_output(bad)["code"], "invalid_labels")
            self.assertEqual(read_state(workspace), before_bad)

            # Fallback status records a safe note and keeps deterministic files.
            fallback = run_script(
                "email_types.py",
                "--workspace",
                str(workspace),
                "--action",
                "apply-labels",
                "--now",
                NOW,
                "--composer-status",
                "fallback",
                "--calls",
                "1",
                "--note",
                "Composer labeling was unavailable; deterministic labels were kept.",
            )
            self.assertEqual(fallback.returncode, 0, fallback.stderr)
            after_fallback = read_state(workspace)
            self.assertEqual(after_fallback["composerLabels"]["status"], "fallback")
            self.assertEqual(after_fallback["composerLabels"]["calls"], 1)
            self.assertIn("deterministic labels", after_fallback["composerLabels"]["note"])

    def test_error_states_and_safe_failure_output(self):
        with tempfile.TemporaryDirectory() as tmp:
            missing = run_email_types(Path(tmp) / "missing")
            self.assertEqual(missing.returncode, 1)
            self.assertEqual(parse_json_output(missing)["code"], "workspace_missing")

            workspace = make_workspace(Path(tmp))
            empty = run_email_types(workspace)
            self.assertEqual(empty.returncode, 1)
            self.assertEqual(parse_json_output(empty)["code"], "no_emails")

            write_jsonl(
                workspace / "data/safe/emails_redacted.jsonl",
                [
                    make_record(
                        "em_1",
                        language="en",
                        subject="Invoice payment",
                        body="Please confirm the invoice payment.",
                        greeting="Dear <PERSON_1>,",
                        signoff="Best regards,",
                    )
                ],
            )
            # apply-labels before analyze -> state_missing.
            no_state = run_script(
                "email_types.py",
                "--workspace",
                str(workspace),
                "--action",
                "apply-labels",
                "--now",
                NOW,
                "--composer-status",
                "fallback",
            )
            self.assertEqual(no_state.returncode, 1)
            self.assertEqual(parse_json_output(no_state)["code"], "state_missing")

            bad_arg = run_script("email_types.py", "--bogus-flag", PRIVATE_SENTINEL)
            self.assertNotEqual(bad_arg.returncode, 0)
            self.assertEqual(bad_arg.stdout, "")
            self.assertNotIn(PRIVATE_SENTINEL, bad_arg.stderr)
            self.assertRegex(bad_arg.stderr.strip(), r"^ValueError at [^:\r\n]+:\d+$")

    def test_does_not_read_holdout_for_clustering_or_tags(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp), addresses=[OWN_ADDRESS])
            records = [
                make_record(
                    "em_learn_1",
                    language="en",
                    subject="Invoice payment",
                    body="Please confirm the invoice payment and send the receipt.",
                    greeting="Dear <PERSON_1>,",
                    signoff="Best regards,",
                ),
                make_record(
                    "em_learn_2",
                    language="en",
                    subject="Invoice payment",
                    body="Please confirm the invoice payment receipt soon.",
                    greeting="Dear <PERSON_1>,",
                    signoff="Best regards,",
                ),
            ]
            write_jsonl(workspace / "data/safe/emails_redacted.jsonl", records)
            holdout = [
                make_record(
                    "em_holdout_1",
                    language="ar",
                    subject="الفاتورة",
                    body="يرجى تأكيد دفع الفاتورة وإرسال الإيصال.",
                    greeting="تحية طيبة <PERSON_1>،",
                    signoff="مع التحية،",
                )
            ]
            write_jsonl(workspace / "data/safe/holdout_redacted.jsonl", holdout)
            result = run_email_types(workspace)
            self.assertEqual(result.returncode, 0, result.stderr)
            state = read_state(workspace)
            self.assertNotIn("em_holdout_1", state["emailTags"])
            self.assertNotIn("ar", state["languages"])
            self.assertFalse(
                (workspace / "profile/email_types/payment_ar.md").exists()
            )


if __name__ == "__main__":
    unittest.main()
