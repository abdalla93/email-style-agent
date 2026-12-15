"""Synthetic tests for Stage 7 reply every-question coverage verification (ticket 18).

All question/option text here is synthetic. The helper is deterministic and
reads only the JSON payload passed with ``--input``; it never prints raw or
private data and only emits safe indices, counts, and pass/fail summaries.
"""

from __future__ import annotations

import json
import tempfile
import unittest
from pathlib import Path

from stage2_helpers import make_workspace, parse_json_output, run_script


def write_payload(tmp: str, payload: object) -> Path:
    path = Path(tmp) / "coverage-input.json"
    path.write_text(json.dumps(payload, ensure_ascii=False), encoding="utf-8")
    return path


def run_coverage(workspace: Path, payload_path: Path):
    return run_script(
        "reply_coverage.py",
        "--workspace",
        str(workspace),
        "--input",
        str(payload_path),
    )


def options(*bodies: str):
    subjects = ["Invoice confirmation", "Signed copy request", "Payment approval"]
    return [
        {"index": index + 1, "subject": subjects[index], "body": body}
        for index, body in enumerate(bodies)
    ]


class ReplyCoverageTests(unittest.TestCase):
    def test_all_options_answer_every_question(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp))
            payload = {
                "language": "en",
                "questions": [
                    "confirm the invoice payment for <AMOUNT_1> is approved",
                    "send the signed copy to <EMAIL_1>",
                ],
                "options": options(
                    "The invoice payment for <AMOUNT_1> is approved. I sent the signed copy to <EMAIL_1>.",
                    "Invoice payment approved: <AMOUNT_1>. Sending the signed copy to <EMAIL_1> today.",
                    "Yes, the invoice payment for <AMOUNT_1> is approved and the signed copy goes to <EMAIL_1>.",
                ),
            }
            path = write_payload(tmp, payload)
            result = run_coverage(workspace, path)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(result.stderr, "")
            data = parse_json_output(result)
            self.assertEqual(data["status"], "ok")
            self.assertTrue(data["passed"])
            self.assertEqual(data["totalQuestions"], 2)
            self.assertEqual(len(data["options"]), 3)
            for option in data["options"]:
                self.assertTrue(option["passed"])
                self.assertEqual(option["answeredCount"], 2)
                self.assertEqual(option["unanswered"], [])
                self.assertEqual(option["issues"], [])
            for question in data["questions"]:
                self.assertEqual(question["answeredBy"], [1, 2, 3])
                self.assertEqual(question["missingFrom"], [])
            self.assertIn("Coverage Check passed", data["summary"])

    def test_detects_missed_question_per_option_and_requires_question_placeholders(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp))
            payload = {
                "language": "en",
                "questions": [
                    "confirm the invoice payment for <AMOUNT_1> is approved",
                    "send the signed copy to <EMAIL_1>",
                ],
                "options": options(
                    "The invoice payment for <AMOUNT_1> is approved and I sent the signed copy to <EMAIL_1>.",
                    "The invoice payment is approved. I will send the signed copy.",
                    "I will follow up soon.",
                ),
            }
            path = write_payload(tmp, payload)
            result = run_coverage(workspace, path)
            self.assertEqual(result.returncode, 0, result.stderr)
            data = parse_json_output(result)
            self.assertEqual(data["status"], "ok")
            self.assertFalse(data["passed"])
            by_index = {item["index"]: item for item in data["options"]}
            self.assertTrue(by_index[1]["passed"])
            # Option 2 names the actions but omits both concrete placeholders.
            self.assertFalse(by_index[2]["passed"])
            self.assertEqual(by_index[2]["unanswered"], [1, 2])
            codes = [issue["code"] for issue in by_index[2]["issues"]]
            self.assertEqual(codes, ["unanswered_question", "unanswered_question"])
            self.assertIn("question 1", by_index[2]["issues"][0]["message"])
            # Option 3 answers neither question.
            self.assertFalse(by_index[3]["passed"])
            self.assertEqual(by_index[3]["unanswered"], [1, 2])
            self.assertEqual(by_index[3]["answeredCount"], 0)
            questions = {item["index"]: item for item in data["questions"]}
            self.assertEqual(questions[1]["answeredBy"], [1])
            self.assertEqual(questions[1]["missingFrom"], [2, 3])
            self.assertEqual(questions[2]["missingFrom"], [2, 3])
            self.assertNotIn("invoice", json.dumps(data).lower())

    def test_arabic_questions_use_arabic_normalization_and_placeholders(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp))
            payload = {
                "language": "ar",
                "questions": [
                    "تأكيد دفع الفاتورة بمبلغ <AMOUNT_1>",
                    "إرسال النسخة الموقعة إلى <EMAIL_1>",
                ],
                "options": options(
                    "تم تأكيد دفع الفاتورة بمبلغ <AMOUNT_1> وأرسلت النسخة الموقعة إلى <EMAIL_1>.",
                    "سأرسل النسخة الموقعة إلى <EMAIL_1> قريباً.",
                    "تم تأكيد الدفع وسأرسل النسخة الموقعة إلى <EMAIL_1>.",
                ),
            }
            path = write_payload(tmp, payload)
            result = run_coverage(workspace, path)
            self.assertEqual(result.returncode, 0, result.stderr)
            data = parse_json_output(result)
            self.assertEqual(data["status"], "ok")
            self.assertFalse(data["passed"])
            by_index = {item["index"]: item for item in data["options"]}
            self.assertTrue(by_index[1]["passed"])
            # Option 2 ignores the invoice payment question.
            self.assertEqual(by_index[2]["unanswered"], [1])
            # Option 3 omits the amount placeholder from question 1.
            self.assertEqual(by_index[3]["unanswered"], [1])

    def test_treats_inflected_verbs_and_different_placeholder_brackets_as_answers(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp))
            payload = {
                "language": "en",
                "questions": [
                    "send the signed copy to <EMAIL_1>",
                    "confirm the delivery timeline for the report",
                ],
                "options": options(
                    "Sending the signed copy to [EMAIL_1]; the delivery timeline is confirmed in this reply.",
                    "Sent the signed copy to <EMAIL_1> and confirming the delivery timeline.",
                    "I hope this email finds you well.",
                ),
            }
            path = write_payload(tmp, payload)
            result = run_coverage(workspace, path)
            self.assertEqual(result.returncode, 0, result.stderr)
            data = parse_json_output(result)
            self.assertEqual(data["status"], "ok")
            by_index = {item["index"]: item for item in data["options"]}
            self.assertTrue(by_index[1]["passed"])
            self.assertTrue(by_index[2]["passed"])
            self.assertFalse(by_index[3]["passed"])
            self.assertEqual(by_index[3]["unanswered"], [1, 2])

    def test_cross_language_override_questions_are_matched_by_bilingual_concepts(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp))
            payload = {
                "language": "ar",
                "questions": [
                    "confirm the invoice payment for <AMOUNT_1> is approved",
                    "send the signed copy to <EMAIL_1>",
                ],
                "options": options(
                    "تم تأكيد دفع الفاتورة بمبلغ <AMOUNT_1> وأرسلت النسخة الموقعة إلى <EMAIL_1>.",
                    "الفاتورة <AMOUNT_1> مدفوعة ومعتمدة، وسأرسل النسخة الموقعة إلى <EMAIL_1>.",
                    "سأرسل النسخة الموقعة إلى <EMAIL_1> فقط.",
                ),
            }
            path = write_payload(tmp, payload)
            result = run_coverage(workspace, path)
            self.assertEqual(result.returncode, 0, result.stderr)
            data = parse_json_output(result)
            self.assertEqual(data["status"], "ok")
            by_index = {item["index"]: item for item in data["options"]}
            self.assertTrue(by_index[1]["passed"])
            self.assertTrue(by_index[2]["passed"])
            # Option 3 omits the invoice payment answer in any language.
            self.assertEqual(by_index[3]["unanswered"], [1])

    def test_no_questions_passes_without_issues(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp))
            for questions in ([], ["NONE"]):
                payload = {
                    "language": "en",
                    "questions": questions,
                    "options": options(
                        "Thanks for the update.",
                        "Thank you, noted.",
                        "Received with thanks.",
                    ),
                }
                path = write_payload(tmp, payload)
                result = run_coverage(workspace, path)
                self.assertEqual(result.returncode, 0, result.stderr)
                data = parse_json_output(result)
                self.assertEqual(data["status"], "ok")
                self.assertTrue(data["passed"])
                self.assertEqual(data["totalQuestions"], 0)
                self.assertTrue(all(item["passed"] for item in data["options"]))

    def test_error_states_are_safe_and_do_not_echo_question_text(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp))
            missing = run_script("reply_coverage.py", "--input", str(workspace / "x.json"))
            self.assertNotEqual(missing.returncode, 0)
            self.assertEqual(missing.stdout.strip(), "")
            self.assertTrue(missing.stderr.startswith("ValueError at "))

            missing_ws = Path(tmp) / "missing-workspace"
            path = write_payload(
                tmp,
                {
                    "language": "en",
                    "questions": ["PRIVATE-SENTINEL-QUESTION"],
                    "options": options("a", "b", "c"),
                },
            )
            bad_ws = run_coverage(missing_ws, path)
            self.assertEqual(bad_ws.returncode, 1)
            self.assertEqual(bad_ws.stderr, "")
            data = parse_json_output(bad_ws)
            self.assertEqual(data, {"status": "error", "code": "workspace_missing"})
            self.assertNotIn("PRIVATE-SENTINEL", bad_ws.stdout)

            malformed = Path(tmp) / "bad.json"
            malformed.write_text("{not json", encoding="utf-8")
            bad_json = run_coverage(workspace, malformed)
            self.assertEqual(bad_json.returncode, 1)
            data = parse_json_output(bad_json)
            self.assertEqual(data["status"], "error")
            self.assertEqual(data["code"], "invalid_payload")

            bad_options = write_payload(
                tmp,
                {
                    "language": "en",
                    "questions": ["PRIVATE-SENTINEL-QUESTION"],
                    "options": [{"index": 1, "subject": "s", "body": "b"}],
                },
            )
            # A single option is still valid payload shape; the helper checks
            # whatever Options it is given and reports coverage per Option.
            single = run_coverage(workspace, bad_options)
            self.assertEqual(single.returncode, 0, single.stderr)
            self.assertNotIn("PRIVATE-SENTINEL", single.stdout)

            no_options = write_payload(
                tmp,
                {
                    "language": "en",
                    "questions": ["q"],
                    "options": [],
                },
            )
            bad = run_coverage(workspace, no_options)
            self.assertEqual(bad.returncode, 1)
            data = parse_json_output(bad)
            self.assertEqual(data, {"status": "error", "code": "invalid_options"})
