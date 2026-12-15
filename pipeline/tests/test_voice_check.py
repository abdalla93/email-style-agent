"""Synthetic-fixture tests for the deterministic Voice Check (ticket 14).

Covers length range (no inflation), greeting/sign-off used for the language +
recipient category, avoid phrases, signature-phrase overuse, 8-word copy
rejection, language and Arabic script habits, option-difference check,
unresolved placeholder listing, non-generated signature templates, and safe
error/no-leak output.
"""

from __future__ import annotations

import json
import tempfile
import unittest
from pathlib import Path

from stage2_helpers import make_workspace, parse_json_output, run_script, write_jsonl

import voice_check as voice_lib

SIG_EN = "Best,\n<ME>\n<ORG_1>"
SIG_AR = "مع التحية،\n<ME>\n<ORG_1>"


def en_record(
    record_id: str,
    body: str,
    *,
    greeting: str = "Hi <PERSON_1>,",
    signoff: str = "Best,",
    category: str = "client",
    language: str = "en",
) -> dict:
    return {
        "id": record_id,
        "thread_id": f"thr_{record_id}",
        "date": "2026-11-15T09:30:00+00:00",
        "language": language,
        "subject": "Synthetic note",
        "greeting": greeting,
        "body": body,
        "signoff": signoff,
        "is_reply": False,
        "incoming_text": "",
        "length_words": len(body.split()),
        "recipient_alias": "rcpt_client_a",
        "recipient_category": category,
        "source_id": "src_outlook_0001",
    }


def seed_voice_workspace(workspace: Path, *, with_signature: bool = True) -> None:
    records = [
        en_record(
            f"em_en_{index}",
            "Please confirm the invoice for the client and share the updated "
            f"schedule for project phase {index} with the finance team today.",
        )
        for index in range(8)
    ]
    # Category-specific greeting/sign-off: official uses a different greeting.
    records.append(
        en_record(
            "em_en_official",
            "Please review the attached official letter and confirm receipt.",
            greeting="Dear <PERSON_1>,",
            signoff="Yours sincerely,",
            category="official",
        )
    )
    write_jsonl(workspace / "data/safe/emails_redacted.jsonl", records)
    (workspace / "profile/avoid_phrases.txt").write_text(
        "I hope this email finds you well\nPlease do not hesitate to reach out\n",
        encoding="utf-8",
    )
    if with_signature:
        (workspace / "profile/signature_en.txt").write_text(
            SIG_EN + "\n", encoding="utf-8"
        )
        (workspace / "profile/signature_ar.txt").write_text(
            SIG_AR + "\n", encoding="utf-8"
        )
    (workspace / "profile/recipients_state.json").write_text(
        json.dumps(
            {
                "aliases": {
                    "rcpt_client_a": {"category": "client"},
                    "rcpt_official_a": {"category": "official"},
                }
            }
        ),
        encoding="utf-8",
    )


def make_options(bodies: list[str], *, signature: str = SIG_EN) -> list[dict]:
    options = []
    for index, body_text in enumerate(bodies, start=1):
        options.append(
            {
                "index": index,
                "variationId": f"payment__en__v{index}",
                "variationLabel": f"Variation {index}",
                "description": f"Variation {index} description",
                "subject": f"Synthetic subject {index}",
                "body": body_text,
                "signature": signature,
            }
        )
    return options


GOOD_BODIES = [
    f"Hi <PERSON_1>,\n\nQuick update on the delivery schedule for next week. "
    f"I will share the revised plan with the team after review.\n\n{SIG_EN}",
    f"Hi <PERSON_1>,\n\nCould you send over the signed copy when you have a moment? "
    f"The finance team needs it for filing this quarter.\n\n{SIG_EN}",
    f"Hi <PERSON_1>,\n\nThank you for the update. The timeline works for us and "
    f"we can start on Monday with the agreed scope.\n\n{SIG_EN}",
]


def variation(index: int, *, p10: int = 8, p90: int = 30) -> dict:
    return {
        "id": f"payment__en__v{index}",
        "name": f"Variation {index}",
        "description": f"Variation {index} description",
        "skeleton": "Greeting: Hi <PERSON_1>, -> Body: plain statement -> Sign-off: Best,",
        "lengthP10": p10,
        "lengthP90": p90,
    }


def base_payload(options: list[dict], **overrides) -> dict:
    payload = {
        "language": "en",
        "type": "payment",
        "recipientCategory": "client",
        "recipientAlias": "rcpt_client_a",
        "variations": [variation(1), variation(2), variation(3)],
        "options": options,
        "exemplars": [
            {
                "id": "ex_1",
                "subject": "Quarterly ledger",
                "greeting": "Hello,",
                "body": "The quarterly ledger reconciled cleanly after the auditor signed every page of the final binder.",
                "signoff": "Regards,",
            },
            {
                "id": "ex_2",
                "subject": "Warehouse note",
                "greeting": "Hello,",
                "body": "Our warehouse team packed every carton and confirmed the courier pickup window yesterday morning.",
                "signoff": "Regards,",
            },
        ],
    }
    payload.update(overrides)
    return payload


def issue_codes(result: dict, option_index: int | None = None) -> set[str]:
    if option_index is None:
        options = result.get("options", [])
    else:
        options = [o for o in result.get("options", []) if o.get("index") == option_index]
    return {issue["code"] for option in options for issue in option.get("issues", [])}


class VoiceCheckTests(unittest.TestCase):
    def test_passes_clean_options_and_lists_unresolved_placeholders(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp))
            seed_voice_workspace(workspace)
            options = make_options(list(GOOD_BODIES))
            options[1]["body"] = options[1]["body"].replace(
                "the signed copy", "the signed copy <DATE_1>"
            )
            result = voice_lib.check_workspace(
                workspace, base_payload(options)
            )
            self.assertEqual(result["status"], "ok")
            self.assertTrue(result["passed"], result)
            self.assertEqual(result["optionCount"], 3)
            self.assertTrue(result["optionsDiffer"])
            for option in result["options"]:
                self.assertTrue(option["passed"], option)
                self.assertEqual(option["issues"], [])
                self.assertGreater(option["wordCount"], 0)
            self.assertIn("<DATE_1>", result["unresolvedPlaceholders"])
            self.assertIn("<DATE_1>", result["options"][1]["unresolvedPlaceholders"])
            self.assertNotIn("avoid_phrase", issue_codes(result))

    def test_rejects_length_inflation_and_short_options(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp))
            seed_voice_workspace(workspace)
            long_body = (
                "Hi <PERSON_1>,\n\nThis is an inflated option that goes on and on with "
                "extra padding words so that it clearly exceeds the observed variation "
                "length range by a wide margin because it keeps adding more filler "
                "phrases and additional sentences far beyond anything the user writes. "
                "It repeats several details about the schedule, the delivery, the team, "
                "the review, the plan, the scope, the budget, the timeline, and the "
                "follow up steps for good measure without any real need.\n\n" + SIG_EN
            )
            short_body = f"Hi <PERSON_1>,\n\nThanks.\n\n{SIG_EN}"
            options = make_options([GOOD_BODIES[0], short_body, long_body])
            payload = base_payload(
                options,
                variations=[variation(1, p10=10, p90=25), variation(2, p10=10, p90=25), variation(3, p10=10, p90=25)],
            )
            result = voice_lib.check_workspace(workspace, payload)
            self.assertEqual(result["status"], "ok")
            self.assertFalse(result["passed"])
            self.assertIn("length_too_long", issue_codes(result, 3))
            self.assertIn("length_too_short", issue_codes(result, 2))
            self.assertNotIn("length_too_long", issue_codes(result, 1))

    def test_greeting_and_signoff_must_be_used_for_language_and_recipient_category(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp))
            seed_voice_workspace(workspace, with_signature=False)
            bodies = [
                GOOD_BODIES[0].replace(SIG_EN, "Cheers,\n<ME>"),
                f"Dear <PERSON_1>,\n\nQuick update on the delivery schedule for next week. "
                f"I will share the revised plan with the team after review.\n\nBest,\n<ME>",
                f"Hi <PERSON_1>,\n\nThank you for the update. The timeline works for us and "
                f"we can start on Monday with the agreed scope.\n\nCheers,\n<ME>",
            ]
            options = make_options(bodies, signature="")
            result = voice_lib.check_workspace(workspace, base_payload(options))
            self.assertEqual(result["status"], "ok")
            self.assertFalse(result["passed"])
            # Official greeting "Dear" is not used for the client category.
            self.assertIn("greeting_not_used", issue_codes(result, 2))
            self.assertIn("signoff_not_used", issue_codes(result, 1))
            self.assertIn("signoff_not_used", issue_codes(result, 3))
            self.assertNotIn("greeting_not_used", issue_codes(result, 1))

    def test_rejects_avoid_phrase_and_signature_phrase_overuse(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp))
            seed_voice_workspace(workspace)
            # Recurring corpus signature phrase: "please confirm the invoice"
            # appears once per email in all 8 client emails (normal rate 1.0).
            overuse_body = (
                "Hi <PERSON_1>,\n\nI hope this email finds you well. Please confirm the "
                "invoice today. Please confirm the invoice again tomorrow. Please confirm "
                "the invoice one more time before the review.\n\n" + SIG_EN
            )
            options = make_options([GOOD_BODIES[0], GOOD_BODIES[1], overuse_body])
            result = voice_lib.check_workspace(workspace, base_payload(options))
            self.assertEqual(result["status"], "ok")
            self.assertFalse(result["passed"])
            codes = issue_codes(result, 3)
            self.assertIn("avoid_phrase", codes)
            self.assertIn("signature_phrase_overuse", codes)
            # Clean options pass the avoid/signature checks.
            self.assertNotIn("avoid_phrase", issue_codes(result, 1))
            self.assertNotIn("signature_phrase_overuse", issue_codes(result, 1))

    def test_rejects_eight_word_run_shared_with_a_single_exemplar_but_allows_seven(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp))
            seed_voice_workspace(workspace)
            shared = "the auditor signed every page of the final binder"
            seven = "auditor signed every page of the final"
            copied = (
                f"Hi <PERSON_1>,\n\nPlease note that {shared} after our review. "
                f"Let me know if anything needs changing.\n\n{SIG_EN}"
            )
            seven_body = (
                f"Hi <PERSON_1>,\n\nPlease note that {seven} review was completed "
                f"and the team will follow up on the remaining points.\n\n{SIG_EN}"
            )
            options = make_options([GOOD_BODIES[0], seven_body, copied])
            payload = base_payload(options)
            payload["exemplars"][0]["body"] = (
                "The quarterly ledger reconciled cleanly after "
                + shared
                + " was archived."
            )
            result = voice_lib.check_workspace(workspace, payload)
            self.assertEqual(result["status"], "ok")
            self.assertFalse(result["passed"])
            self.assertIn("copied_run_8_words", issue_codes(result, 3))
            self.assertNotIn("copied_run_8_words", issue_codes(result, 2))
            copied_issue = next(
                issue
                for issue in result["options"][2]["issues"]
                if issue["code"] == "copied_run_8_words"
            )
            self.assertIn("ex_1", copied_issue["message"])

    def test_option_difference_check_rejects_near_identical_options(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp))
            seed_voice_workspace(workspace)
            base = (
                "Hi <PERSON_1>,\n\nPlease review the delivery schedule for next week "
                "and confirm the revised plan with the team before Friday afternoon."
                f"\n\n{SIG_EN}"
            )
            near_dup = base.replace("Friday afternoon", "Friday morning")
            options = make_options([base, near_dup, GOOD_BODIES[2]])
            result = voice_lib.check_workspace(workspace, base_payload(options))
            self.assertEqual(result["status"], "ok")
            self.assertFalse(result["passed"])
            self.assertFalse(result["optionsDiffer"])
            self.assertIn("options_too_similar", issue_codes(result))
            self.assertTrue(any(not item["different"] for item in result["pairwise"]))

    def test_language_and_arabic_script_habits(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp))
            seed_voice_workspace(workspace)
            records = [
                {
                    "id": f"em_ar_{index}",
                    "thread_id": f"thr_ar_{index}",
                    "date": "2026-11-15T09:30:00+00:00",
                    "language": "ar",
                    "subject": "ملاحظة",
                    "greeting": "مرحبا <PERSON_1>،",
                    "body": "يرجى تأكيد الفاتورة وإرسال الإيصال خلال أسبوعين يا أستاذ.",
                    "signoff": "مع التحية،",
                    "length_words": 9,
                    "recipient_alias": "rcpt_client_a",
                    "recipient_category": "client",
                    "source_id": "src_outlook_0001",
                }
                for index in range(4)
            ]
            write_jsonl(workspace / "data/safe/emails_redacted.jsonl", records)
            stats = {
                "languages": {
                    "ar": {
                        "emailCount": 4,
                        "greetings": {
                            "withGreeting": 4,
                            "share": 1.0,
                            "top": [{"text": "مرحبا <PERSON_1>،", "count": 4, "share": 1.0}],
                        },
                        "signoffs": {
                            "withSignoff": 4,
                            "share": 1.0,
                            "top": [{"text": "مع التحية،", "count": 4, "share": 1.0}],
                        },
                        "arabicHabits": {
                            "digits": {
                                "arabicIndic": 0,
                                "persian": 0,
                                "ascii": 0,
                                "dominant": "arabic_indic",
                                "emailsWithArabicIndic": 4,
                                "emailsWithAsciiDigits": 0,
                                "shareEmailsWithDigits": 0.8,
                            },
                            "punctuation": {
                                "arabicComma": 4,
                                "asciiComma": 0,
                                "arabicQuestion": 2,
                                "asciiQuestion": 0,
                                "arabicSemicolon": 0,
                                "asciiSemicolon": 0,
                                "commaStyle": "arabic",
                                "questionStyle": "arabic",
                            },
                            "honorifics": {
                                "count": 4,
                                "emails": 4,
                                "share": 1.0,
                                "tokens": [{"text": "أستاذ", "count": 4}],
                            },
                            "tashkeel": {"marks": 0, "emails": 0, "share": 0.0},
                            "tatweel": {"marks": 0, "emails": 0, "share": 0.0},
                            "arabizi": {"tokens": 0, "emails": 0, "share": 0.0, "topTokens": []},
                            "codeSwitching": {
                                "emailsWithLatin": 3,
                                "share": 0.75,
                                "latinTokens": 4,
                                "avgPerEmail": 1.0,
                                "byKind": {
                                    "business": 4,
                                    "technical": 0,
                                    "abbreviations": 0,
                                    "general": 0,
                                },
                                "topTerms": [{"term": "invoice", "kind": "business", "count": 4}],
                                "latinScript": {"tokens": 4, "emails": 3},
                                "transliterated": {
                                    "tokens": 0,
                                    "emails": 0,
                                    "share": 0.0,
                                    "topTerms": [],
                                },
                            },
                        },
                    }
                }
            }
            (workspace / "data/safe/stats").mkdir(parents=True, exist_ok=True)
            (workspace / "data/safe/stats/stats.json").write_text(
                json.dumps(stats, ensure_ascii=False), encoding="utf-8"
            )
            (workspace / "profile/avoid_phrases.txt").write_text(
                "لا تتردد في التواصل معي\n", encoding="utf-8"
            )
            good_ar = (
                "مرحبا <PERSON_1>،\n\n"
                "أرسل الفاتورة خلال ٣ أيام يا أستاذ، هل تحتاج invoice إضافية؟\n\n"
                + SIG_AR
            )
            bad_ar = (
                "مرحبا <PERSON_1>،\n\n"
                "Send the invoice within 3 days please, with many extra English words "
                "for the team and the client and the schedule review.\n\n"
                + SIG_AR
            )
            wrong_lang = (
                "Hi <PERSON_1>,\n\n"
                "Please confirm the delivery schedule for the team next week and share "
                "the updated plan after review.\n\n"
                + SIG_AR
            )
            variations = [
                {
                    "id": "payment__ar__v1",
                    "name": "قصير",
                    "description": "قصير",
                    "skeleton": "Greeting -> Body -> Sign-off",
                    "lengthP10": 5,
                    "lengthP90": 25,
                },
                {
                    "id": "payment__ar__v2",
                    "name": "قصير ٢",
                    "description": "قصير ٢",
                    "skeleton": "Greeting -> Body -> Sign-off",
                    "lengthP10": 5,
                    "lengthP90": 25,
                },
                {
                    "id": "payment__ar__v3",
                    "name": "قصير ٣",
                    "description": "قصير ٣",
                    "skeleton": "Greeting -> Body -> Sign-off",
                    "lengthP10": 5,
                    "lengthP90": 25,
                },
            ]
            options = []
            for index, (body_text, vid) in enumerate(
                [(good_ar, "payment__ar__v1"), (bad_ar, "payment__ar__v2"), (wrong_lang, "payment__ar__v3")],
                start=1,
            ):
                options.append(
                    {
                        "index": index,
                        "variationId": vid,
                        "variationLabel": f"قصير {index}",
                        "description": "وصف",
                        "subject": "فاتورة",
                        "body": body_text,
                        "signature": SIG_AR,
                    }
                )
            payload = base_payload(
                options,
                language="ar",
                variations=variations,
                exemplars=[],
            )
            result = voice_lib.check_workspace(workspace, payload)
            self.assertEqual(result["status"], "ok")
            self.assertFalse(result["passed"])
            self.assertEqual(issue_codes(result, 1), set(), result["options"][0])
            bad_codes = issue_codes(result, 2)
            self.assertIn("digit_habit_mismatch", bad_codes)
            self.assertIn("punctuation_habit_mismatch", bad_codes)
            self.assertIn("honorific_missing", bad_codes)
            self.assertIn("code_switching_mismatch", bad_codes)
            self.assertIn("language_mismatch", issue_codes(result, 3))

            # ASCII digits and a non-observed honorific (Dr.) are flagged too.
            wrong_habits = (
                "مرحبا <PERSON_1>،\n\n"
                "أرسل الفاتورة خلال 3 أيام يا Dr. أنت تحتاج invoice و team و schedule "
                "و budget و report إضافية، هل تحتاج المزيد؟\n\n"
                + SIG_AR
            )
            options[1]["body"] = wrong_habits
            result2 = voice_lib.check_workspace(workspace, payload)
            codes2 = issue_codes(result2, 2)
            self.assertIn("digit_habit_mismatch", codes2)
            self.assertIn("honorific_not_observed", codes2)
            self.assertIn("code_switching_mismatch", codes2)

    def test_signature_template_must_be_appended_verbatim_and_never_generated(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp))
            seed_voice_workspace(workspace)
            missing = [
                GOOD_BODIES[0].replace(SIG_EN, ""),
                GOOD_BODIES[1],
                GOOD_BODIES[2],
            ]
            options = make_options(missing, signature="")
            result = voice_lib.check_workspace(workspace, base_payload(options))
            self.assertEqual(result["status"], "ok")
            self.assertIn("signature_not_appended", issue_codes(result, 1))
            self.assertNotIn("signature_generated", issue_codes(result, 2))

            # Empty signature file: any generated signature block fails.
            (workspace / "profile/signature_en.txt").write_text("", encoding="utf-8")
            options = make_options(
                [GOOD_BODIES[0], GOOD_BODIES[1], GOOD_BODIES[2]],
                signature="Generated Signature\n<ME>",
            )
            result = voice_lib.check_workspace(workspace, base_payload(options))
            self.assertIn("signature_generated", issue_codes(result, 1))

    def test_extrapolation_variation_skips_length_check(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp))
            seed_voice_workspace(workspace)
            options = make_options(list(GOOD_BODIES))
            options[2]["variationId"] = ""
            options[2]["variationLabel"] = "Extrapolation"
            payload = base_payload(options, variations=[variation(1), variation(2)])
            result = voice_lib.check_workspace(workspace, payload)
            self.assertEqual(result["status"], "ok")
            self.assertTrue(result["options"][2]["passed"], result["options"][2])

    def test_cli_errors_and_no_private_leak(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp))
            seed_voice_workspace(workspace)
            sentinel = "PRIVATE-VOICE-SENTINEL-9911"
            (workspace / "data/private/raw/secret.eml").write_text(
                f"Raw {sentinel}", encoding="utf-8"
            )
            payload_path = Path(tmp) / "payload.json"
            payload = base_payload(make_options(list(GOOD_BODIES)))
            payload_path.write_text(json.dumps(payload, ensure_ascii=False), encoding="utf-8")
            proc = run_script(
                "voice_check.py",
                "--workspace",
                str(workspace),
                "--input",
                str(payload_path),
            )
            self.assertEqual(proc.returncode, 0, proc.stderr)
            output = parse_json_output(proc)
            self.assertEqual(output["status"], "ok")
            self.assertNotIn(sentinel, proc.stdout)
            self.assertNotIn(sentinel, proc.stderr)

            missing = run_script(
                "voice_check.py",
                "--workspace",
                str(Path(tmp) / "Nope"),
                "--input",
                str(payload_path),
            )
            self.assertEqual(missing.returncode, 1)
            self.assertEqual(parse_json_output(missing)["code"], "workspace_missing")

            bad_args = run_script("voice_check.py", "--workspace", str(workspace), "--nope")
            self.assertEqual(bad_args.returncode, 1)
            self.assertNotIn("Traceback", bad_args.stderr)
            self.assertRegex(bad_args.stderr.strip(), r"^ValueError at voice_check\.py:\d+$")


if __name__ == "__main__":
    unittest.main()
