"""Synthetic-fixture tests for the deterministic Fact Check (ticket 14).

Every number, duration, date, and commitment in an Option must trace to the
Draft Request or to an accepted Suggestion; anything else is removed or turned
into a placeholder and returned in the unresolved list. Placeholders already in
the Option are listed but do not fail the check.
"""

from __future__ import annotations

import json
import tempfile
import unittest
from pathlib import Path

from stage2_helpers import make_workspace, parse_json_output, run_script

import fact_check as fact_lib

SIG_EN = "Best regards,\n<ME>\n<ORG_1>"


def make_payload(
    options: list[dict],
    *,
    request: str,
    suggestions: list[str] | None = None,
) -> dict:
    return {
        "language": "en",
        "request": request,
        "acceptedSuggestions": suggestions or [],
        "options": options,
    }


def make_option(index: int, subject: str, body: str, *, signature: str = SIG_EN) -> dict:
    return {
        "index": index,
        "subject": subject,
        "body": body,
        "signature": signature,
    }


def issue_codes(result: dict, option_index: int) -> set[str]:
    option = next(o for o in result["options"] if o["index"] == option_index)
    return {issue["kind"] for issue in option["issues"]}


class FactCheckTests(unittest.TestCase):
    def test_accepts_facts_traced_to_request(self):
        request = (
            "Tell the client the invoice for 5,000 EGP is due 12 March 2026. "
            "I can send the receipt within 3 weeks and I will confirm the payment."
        )
        good = make_option(
            1,
            "Invoice 5,000 EGP due 12 March 2026",
            "Hi <PERSON_1>,\n\nThe invoice for 5,000 EGP is due on 12 March 2026. "
            "I will send the receipt within 3 weeks and I will confirm the payment.\n\n"
            + SIG_EN,
        )
        payload = make_payload([good], request=request)
        result = fact_lib.check_payload(payload)
        self.assertEqual(result["status"], "ok")
        self.assertTrue(result["passed"], result)
        option = result["options"][0]
        self.assertTrue(option["passed"])
        self.assertEqual(option["issues"], [])
        self.assertEqual(option["sanitizedSubject"], good["subject"])
        self.assertIn("<PERSON_1>", result["unresolvedPlaceholders"])
        # No invented or untraced facts.
        self.assertTrue(
            any(
                item["kind"] == "number" and item["source"] == "request"
                for item in option["traced"]
            )
        )

    def test_untraced_number_date_duration_and_commitment_become_placeholders(self):
        request = "Say hello to the client and keep it short."
        body = (
            "Hi <PERSON_1>,\n\n"
            "I will call you tomorrow about the 7,500 EGP invoice due 2026-04-01 "
            "within 5 days. I will arrange a meeting next week.\n\n"
            + SIG_EN
        )
        option = make_option(1, "About the 7,500 EGP invoice", body)
        # Give predictable first option but include an additional standalone fact.
        payload = make_payload([option], request=request)
        result = fact_lib.check_payload(payload)
        self.assertEqual(result["status"], "ok")
        self.assertFalse(result["passed"])
        item = result["options"][0]
        self.assertFalse(item["passed"])
        kinds = issue_codes(result, 1)
        self.assertIn("number", kinds)
        self.assertIn("commitment", kinds)
        sanitized = item["sanitizedSubject"] + "\n" + item["sanitizedBody"]
        for raw_fact in ["7,500", "2026-04-01", "5 days", "tomorrow", "call you"]:
            self.assertNotIn(raw_fact, sanitized)
        self.assertRegex(sanitized, r"\[NUMBER_\d+\]")
        self.assertRegex(sanitized, r"\[COMMITMENT_\d+\]")
        # Signature template is preserved verbatim.
        self.assertIn(SIG_EN, item["sanitizedBody"])
        for placeholder in item["issues"]:
            self.assertIn(placeholder["placeholder"], item["unresolvedPlaceholders"])

    def test_standalone_untraced_duration_and_date_are_replaced(self):
        request = "Ask for an update on the project."
        body = (
            "Hi <PERSON_1>,\n\n"
            "Please send the update during 7 days. The review is on 2026-04-01 "
            "and the delivery is due 12 April 2026.\n\n"
            + SIG_EN
        )
        option = make_option(1, "Project update", body)
        result = fact_lib.check_payload(make_payload([option], request=request))
        self.assertFalse(result["passed"])
        item = result["options"][0]
        kinds = issue_codes(result, 1)
        self.assertIn("duration", kinds)
        self.assertIn("date", kinds)
        sanitized = item["sanitizedSubject"] + "\n" + item["sanitizedBody"]
        self.assertIn("[DURATION_1]", sanitized)
        self.assertIn("[DATE_1]", sanitized)
        self.assertIn("[DATE_2]", sanitized)
        self.assertNotIn("7 days", sanitized)
        self.assertNotIn("2026-04-01", sanitized)
        self.assertNotIn("12 April 2026", sanitized)
        # Signature untouched.
        self.assertTrue(item["sanitizedBody"].endswith(SIG_EN))

    def test_accepts_accepted_suggestions_as_sources(self):
        request = "Reply to the client about the new quote."
        suggestions = [
            "within 2 weeks",
            "5,000 EGP",
            "12 April 2026",
            "I will send the signed receipt within 2 weeks",
            "<AMOUNT_1>",
        ]
        body = (
            "Hi <PERSON_1>,\n\nThe new quote is 5,000 EGP for delivery within 2 weeks. "
            "I will send the signed receipt within 2 weeks, dated 12 April 2026. "
            "The remaining balance is <AMOUNT_1>.\n\n" + SIG_EN
        )
        option = make_option(1, "Updated quote", body)
        result = fact_lib.check_payload(
            make_payload([option], request=request, suggestions=suggestions)
        )
        self.assertTrue(result["passed"], result)
        item = result["options"][0]
        self.assertEqual(item["issues"], [])
        self.assertTrue(
            any(
                entry["kind"] == "number" and entry["source"] == "suggestion"
                for entry in item["traced"]
            )
        )

    def test_arabic_numbers_dates_durations_and_commitments(self):
        request = (
            "أرسل للعميل أن الفاتورة ٥٠٠٠ جنيه ومستحقة ١٢ مارس ٢٠٢٦، "
            "وسأرسل الإيصال خلال أسبوعين."
        )
        good = make_option(
            1,
            "الفاتورة ٥٠٠٠ جنيه",
            "مرحبا <PERSON_1>،\n\nالفاتورة ٥٠٠٠ جنيه ومستحقة في ١٢ مارس ٢٠٢٦، "
            "وسأرسل الإيصال خلال أسبوعين.\n\nمع التحية،\n<ME>\n<ORG_1>",
            signature="مع التحية،\n<ME>\n<ORG_1>",
        )
        bad = make_option(
            2,
            "تحديث",
            "مرحبا <PERSON_1>،\n\nسوف أرسل التقرير خلال ٧ أيام.\n\n"
            "مع التحية،\n<ME>\n<ORG_1>",
            signature="مع التحية،\n<ME>\n<ORG_1>",
        )
        payload = make_payload([good, bad], request=request)
        payload["language"] = "ar"
        result = fact_lib.check_payload(payload)
        self.assertEqual(result["status"], "ok")
        self.assertTrue(result["options"][0]["passed"], result["options"][0])
        self.assertFalse(result["options"][1]["passed"])
        bad_codes = issue_codes(result, 2)
        self.assertIn("commitment", bad_codes)
        sanitized = result["options"][1]["sanitizedBody"]
        self.assertNotIn("التقرير", sanitized)
        self.assertRegex(sanitized, r"\[COMMITMENT_\d+\]")
        # Arabic-Indic digits in the good option trace to the request.
        traced = result["options"][0]["traced"]
        self.assertTrue(any(entry["kind"] == "number" for entry in traced))
        self.assertTrue(any(entry["kind"] == "date" for entry in traced))
        self.assertTrue(any(entry["kind"] == "duration" for entry in traced))

    def test_untraced_arabic_duration_is_replaced(self):
        request = "أرسل للعميل أن الإيصال سيصل خلال أسبوعين."
        option = make_option(
            1,
            "الإيصال",
            "مرحبا <PERSON_1>،\n\nسيصل الإيصال خلال ٧ أيام.\n\nمع التحية،\n<ME>\n<ORG_1>",
            signature="مع التحية،\n<ME>\n<ORG_1>",
        )
        payload = make_payload([option], request=request)
        payload["language"] = "ar"
        result = fact_lib.check_payload(payload)
        self.assertFalse(result["passed"])
        item = result["options"][0]
        self.assertIn("duration", issue_codes(result, 1))
        self.assertIn("[DURATION_1]", item["sanitizedBody"])
        self.assertNotIn("٧ أيام", item["sanitizedBody"])

    def test_placeholders_are_listed_but_do_not_fail(self):
        request = "Tell the client 5,000 EGP is due 12 March 2026."
        body = (
            "Hi <PERSON_1>,\n\nThe invoice for 5,000 EGP is due 12 March 2026. "
            "Please confirm the account <ACCOUNT_1> and attachment [AMOUNT].\n\n"
            + SIG_EN
        )
        option = make_option(1, "Invoice reminder", body)
        result = fact_lib.check_payload(make_payload([option], request=request))
        self.assertTrue(result["passed"], result)
        item = result["options"][0]
        self.assertTrue(item["passed"])
        self.assertEqual(item["issues"], [])
        self.assertEqual(
            set(result["unresolvedPlaceholders"]),
            {"<PERSON_1>", "<ACCOUNT_1>", "[AMOUNT]", "<ME>", "<ORG_1>"},
        )

    def test_commitment_with_traced_date_but_untraced_action_is_replaced(self):
        request = "Tell the client the invoice is due 12 March 2026."
        body = (
            "Hi <PERSON_1>,\n\nI will waive the late fee by 12 March 2026.\n\n"
            + SIG_EN
        )
        option = make_option(1, "Invoice update", body)
        result = fact_lib.check_payload(make_payload([option], request=request))
        self.assertFalse(result["passed"])
        item = result["options"][0]
        self.assertIn("commitment", issue_codes(result, 1))
        self.assertNotIn("waive", item["sanitizedBody"])
        self.assertNotIn("late fee", item["sanitizedBody"])

    def test_cli_errors_and_no_request_echo(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp))
            payload_path = Path(tmp) / "payload.json"
            sentinel = "PRIVATE-REQUEST-SENTINEL-4477"
            payload = make_payload(
                [
                    make_option(
                        1,
                        "Update",
                        f"Hi <PERSON_1>,\n\nI will send {sentinel} next week.\n\n" + SIG_EN,
                    )
                ],
                request=f"Request containing {sentinel} but not next week.",
            )
            payload_path.write_text(json.dumps(payload), encoding="utf-8")
            proc = run_script(
                "fact_check.py",
                "--workspace",
                str(workspace),
                "--input",
                str(payload_path),
            )
            self.assertEqual(proc.returncode, 0, proc.stderr)
            output = parse_json_output(proc)
            self.assertEqual(output["status"], "ok")
            # The script never echoes the request text; option text is sanitized.
            self.assertNotIn(sentinel, proc.stdout)
            self.assertNotIn(sentinel, proc.stderr)
            self.assertNotIn(sentinel, output["options"][0]["sanitizedBody"])

            missing = run_script("fact_check.py", "--workspace", str(workspace))
            self.assertEqual(missing.returncode, 1)
            self.assertNotIn("Traceback", missing.stderr)
            self.assertRegex(missing.stderr.strip(), r"^ValueError at fact_check\.py:\d+$")


if __name__ == "__main__":
    unittest.main()
