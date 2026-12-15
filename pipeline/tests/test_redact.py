"""Synthetic-fixture tests for Stage 2 redaction, candidates, and audit."""

from __future__ import annotations

import json
import re
import tempfile
import unittest
from pathlib import Path

from stage2_helpers import (
    copy_stage2_fixtures,
    make_iban,
    make_parsed_record,
    make_workspace,
    parse_json_output,
    read_jsonl,
    run_script,
    write_identity_sources,
    write_parsed_raw,
)

import redact as redact_module  # noqa: E402
import redact_audit as audit_module  # noqa: E402


PLACEHOLDER_RE = re.compile(r"<[A-Z_]+(?:_\d+)?>")


def _run_redact(workspace: Path):
    return run_script("redact.py", "--workspace", str(workspace))


def _run_audit(workspace: Path):
    return run_script("redact_audit.py", "--workspace", str(workspace))


class RedactionPatternTests(unittest.TestCase):
    def test_iban_and_luhn_validators(self):
        valid_iban = make_iban("EG", "0019000500000000123456789")
        self.assertTrue(redact_module.iban_valid(valid_iban))
        self.assertTrue(
            redact_module.iban_valid(" ".join(valid_iban[i : i + 4] for i in range(0, len(valid_iban), 4)))
        )
        self.assertFalse(redact_module.iban_valid(valid_iban[:-1] + "0"))
        self.assertFalse(redact_module.iban_valid("EG000000000000000000000000000"))
        self.assertTrue(redact_module.luhn_valid("4111111111111111"))
        self.assertTrue(redact_module.luhn_valid("4111 1111 1111 1111"))
        self.assertFalse(redact_module.luhn_valid("4111111111111112"))
        self.assertFalse(redact_module.luhn_valid("1234567890123456"))

    def test_full_redaction_pattern_set_en_and_ar(self):
        valid_iban = make_iban("EG", "0019000500000000123456789")
        spaced_iban = " ".join(
            valid_iban[i : i + 4] for i in range(0, len(valid_iban), 4)
        )
        body = (
            "Email alpha@example.com and beta@example.org twice alpha@example.com. "
            f"Call +20 10 1234 5678 or 01012345678 or ٠١٠١٢٣٤٥٦٧٨ or 00201012345678. "
            "Visit https://example.org/docs?q=1 for details. "
            f"IBAN {spaced_iban} and card 4111 1111 1111 1111 and invalid 4111111111111112. "
            "Reference IDs 123456789 and 12345678901234 and ۱۲۳۴۵۶۷۸۹ and short 12345678. "
            "Amounts: $1,250.50, € 99, 5000 EGP, 1200 جنيه, ٣٥٠٠ ج.م, 250 ريال, 75 دولار. "
            "Dates: 12 March, March 12 2026, 2026-03-12, 12/03/2026, ١٢ مارس, 12 مارس 2026, مارس 2026. "
            "Keep relative next Sunday and الأسبوع القادم within 3 weeks وخلال أسبوعين tomorrow غداً. "
            "My password is hunter2-secret and must not leak. Please review the attached file. "
            "Here is the token ghp_ABCDEFGHIJKLMNOPQRSTUVWXYZ1234567890 for access. "
            "Known Friend One and me Mira Hanna and Mira and ميرا حنا work with Acme Corporation at acme-corp.com. "
            "Unknown Dr. Tarek and Mrs. Salma met someone called Nour today. "
            "Another email alpha@example.com and same amount $1,250.50."
        )
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp))
            write_identity_sources(
                workspace,
                my_names=["Mira Hanna", "ميرا حنا", "Mira", "ميرا"],
                display_names=["Friend One"],
                local_parts=["friend"],
                signature_lines=["Mira Hanna", "Acme Corporation"],
                domains=["acme-corp.com"],
            )
            write_parsed_raw(
                workspace,
                [
                    make_parsed_record(
                        body,
                        subject="Subject for Friend One on 12 March at Acme Corporation",
                        greeting="Dear Friend One,",
                        signoff="Best,",
                        incoming_text=(
                            "My password is quoted-secret. Please call 010 1234 5678 about 500 EGP on 12 March."
                        ),
                    )
                ],
            )
            result = _run_redact(workspace)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(result.stderr, "")
            payload = parse_json_output(result)
            self.assertEqual(payload["status"], "ok")
            self.assertEqual(payload["redacted"], 1)
            self.assertNotIn("alpha@example.com", result.stdout + result.stderr)
            self.assertNotIn("hunter2-secret", result.stdout + result.stderr)

            records = read_jsonl(workspace / "data" / "safe" / "emails_redacted.jsonl")
            self.assertEqual(len(records), 1)
            safe = records[0]
            safe_body = safe["body"]
            self.assertIn("<EMAIL_1>", safe_body)
            self.assertIn("<EMAIL_2>", safe_body)
            self.assertEqual(safe_body.count("<EMAIL_1>"), 3)
            self.assertNotIn("@example", safe_body)

            self.assertRegex(safe_body, r"<PHONE_1>")
            self.assertNotIn("+20 10 1234 5678", safe_body)
            self.assertNotIn("01012345678", safe_body)
            self.assertNotIn("٠١٠١٢٣٤٥٦٧٨", safe_body)
            self.assertNotIn("00201012345678", safe_body)
            # Formatted and unformatted same digits share one placeholder.
            self.assertGreaterEqual(safe_body.count("<PHONE_1>"), 2)

            self.assertIn("<URL_1>", safe_body)
            self.assertNotIn("https://example.org", safe_body)
            self.assertIn("<IBAN_1>", safe_body)
            self.assertNotIn("00190005", safe_body)
            self.assertIn("<CARD_1>", safe_body)
            # Invalid Luhn card is not redacted as a card.
            self.assertNotIn("<CARD_2>", safe_body)
            self.assertIn("4111111111111112", safe_body)
            self.assertRegex(safe_body, r"<ID_1>")
            self.assertIn("12345678", safe_body)
            self.assertNotIn("۱۲۳۴۵۶۷۸۹", safe_body)
            self.assertRegex(safe_body, r"<ID_\d+>")

            self.assertRegex(safe_body, r"<AMOUNT_\d+>")
            self.assertGreaterEqual(len(re.findall(r"<AMOUNT_\d+>", safe_body)), 7)
            for amount in ["$1,250.50", "€ 99", "5000 EGP", "1200 جنيه", "٣٥٠٠ ج.م", "250 ريال", "75 دولار"]:
                self.assertNotIn(amount, safe_body)

            self.assertGreaterEqual(len(re.findall(r"<DATE_\d+>", safe_body)), 7)
            for date_text in ["12 March", "March 12 2026", "2026-03-12", "12/03/2026", "١٢ مارس", "12 مارس 2026", "مارس 2026"]:
                self.assertNotIn(date_text, safe_body)
            for relative in [
                "next Sunday",
                "الأسبوع القادم",
                "within 3 weeks",
                "وخلال أسبوعين",
                "tomorrow",
                "غداً",
            ]:
                self.assertIn(relative, safe_body)

            self.assertNotIn("hunter2-secret", safe_body)
            self.assertNotIn("My password is", safe_body)
            self.assertNotIn("ghp_ABCDEFGHIJKLMNOPQRSTUVWXYZ1234567890", safe_body)
            self.assertNotIn("Here is the token", safe_body)
            self.assertIn("Please review the attached file.", safe_body)
            self.assertEqual(safe_body.count("Please review the attached file."), 1)

            self.assertIn("Friend One", body)  # sanity on raw test input
            self.assertNotIn("Friend One", safe_body)
            self.assertNotIn("Mira", safe_body)
            self.assertNotIn("ميرا", safe_body)
            self.assertNotIn("Acme Corporation", safe_body)
            self.assertNotIn("acme-corp.com", safe_body)
            self.assertNotIn("Tarek", safe_body)
            self.assertNotIn("Salma", safe_body)
            self.assertNotIn("Nour", safe_body)
            self.assertIn("<ME>", safe_body)
            self.assertRegex(safe_body, r"<PERSON_\d+>")
            self.assertRegex(safe_body, r"<ORG_\d+>")

            self.assertEqual(safe["greeting"], "Dear <PERSON_1>,")
            self.assertNotIn("Friend One", safe["subject"])
            self.assertNotIn("12 March", safe["subject"])
            self.assertNotIn("Acme", safe["subject"])
            self.assertIn("<DATE_", safe["subject"])
            self.assertIn("<ORG_", safe["subject"])

            incoming = safe["incoming_text"]
            self.assertNotIn("quoted-secret", incoming)
            self.assertNotIn("010 1234 5678", incoming)
            self.assertNotIn("500 EGP", incoming)
            self.assertNotIn("12 March", incoming)
            self.assertRegex(incoming, r"<PHONE_\d+>")
            self.assertRegex(incoming, r"<AMOUNT_\d+>")
            self.assertRegex(incoming, r"<DATE_\d+>")

            # Candidates file is private and lists unknown capitalized/honorific tokens only.
            candidates_text = (
                workspace / "data" / "private" / "review" / "unredacted_candidates.txt"
            ).read_text(encoding="utf-8")
            for candidate in ["Tarek", "Salma", "Nour"]:
                self.assertIn(candidate, candidates_text)
            self.assertNotIn("Friend One", candidates_text)
            self.assertNotIn("Mira", candidates_text)
            self.assertNotIn("The", candidates_text)
            self.assertNotIn("Please", candidates_text)
            self.assertNotIn("Acme", candidates_text)

            # Maps live only in the Private Zone and hold the real values.
            map_path = workspace / "data" / "private" / "maps" / "placeholder_map.json"
            mapping = json.loads(map_path.read_text(encoding="utf-8"))
            placeholders = mapping["placeholders"]
            self.assertIn("<EMAIL_1>", placeholders)
            self.assertEqual(placeholders["<EMAIL_1>"]["real"], "alpha@example.com")
            self.assertIn("<ME>", placeholders)
            self.assertIn("Mira Hanna", placeholders["<ME>"]["real"])
            self.assertIn("<PERSON_1>", placeholders)
            self.assertNotIn("placeholder_map.json", " ".join(
                p.name for p in (workspace / "data" / "safe").iterdir()
            ))
            self.assertNotIn("alpha@example.com", json.dumps(
                read_jsonl(workspace / "data" / "safe" / "emails_redacted.jsonl"),
                ensure_ascii=False,
            ))
            self.assertIn("<ORG_1>", placeholders)
            self.assertTrue(
                any("Acme" in real for entry in placeholders.values() if isinstance(entry.get("real"), str) for real in [entry["real"]])
            )

    def test_unknown_names_masked_by_default_and_candidates_cover_greeting_signoff_honorifics(self):
        body = (
            "Dear Unknown Person,\n\n"
            "Please contact Dr. Tarek and Mrs. Salma about the Capitalizedtoken project. "
            "Othername will follow up next week with more details.\n\n"
            "Sincerely, Hiddenname"
        )
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp))
            write_identity_sources(workspace, my_names=["Mira Hanna", "ميرا حنا"])
            write_parsed_raw(
                workspace,
                [
                    make_parsed_record(
                        body,
                        greeting="Dear Unknown Person,",
                        signoff="Sincerely, Hiddenname",
                        language="en",
                    )
                ],
            )
            result = _run_redact(workspace)
            self.assertEqual(result.returncode, 0, result.stderr)
            safe = read_jsonl(workspace / "data" / "safe" / "emails_redacted.jsonl")[0]
            safe_all = " ".join(
                safe[field] for field in ["subject", "greeting", "body", "signoff", "incoming_text"]
            )
            for name in ["Unknown", "Person", "Tarek", "Salma", "Capitalizedtoken", "Othername", "Hiddenname"]:
                self.assertNotIn(name, safe_all)
            self.assertEqual(safe["greeting"], "Dear <PERSON_1>,")
            self.assertRegex(safe["signoff"], r"^Sincerely, <PERSON_\d+>$")
            self.assertRegex(safe["body"], r"Dr\. <PERSON_\d+>")
            self.assertRegex(safe["body"], r"Mrs\. <PERSON_\d+>")
            candidates = (
                workspace / "data" / "private" / "review" / "unredacted_candidates.txt"
            ).read_text(encoding="utf-8")
            for name in [
                "Unknown Person",
                "Tarek",
                "Salma",
                "Capitalizedtoken",
                "Othername",
                "Hiddenname",
            ]:
                self.assertIn(name, candidates)

    def test_persian_digits_and_domain_derived_org(self):
        body = (
            "مبلغ ۵۰۰۰ ریال يجب دفعه في ۱۲ مارس ۲۰۲۶. "
            "Please contact the Globex team at Globex today about the order reference ۱۲۳۴۵۶۷۸۹ and phone ۰۱۰۱۲۳۴۵۶۷۸."
        )
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp))
            write_identity_sources(
                workspace,
                my_names=["Mira Hanna", "ميرا حنا"],
                domains=["globex.com"],
            )
            write_parsed_raw(
                workspace,
                [make_parsed_record(body, language="ar", subject="تحديث")],
            )
            result = _run_redact(workspace)
            self.assertEqual(result.returncode, 0, result.stderr)
            safe = read_jsonl(workspace / "data" / "safe" / "emails_redacted.jsonl")[0]
            safe_body = safe["body"]
            self.assertRegex(safe_body, r"<AMOUNT_\d+>")
            self.assertRegex(safe_body, r"<DATE_\d+>")
            self.assertRegex(safe_body, r"<PHONE_\d+>")
            self.assertRegex(safe_body, r"<ID_\d+>")
            self.assertRegex(safe_body, r"<ORG_\d+>")
            for value in ["۵۰۰۰", "ریال", "۱۲ مارس", "۲۰۲۶", "۱۲۳۴۵۶۷۸۹", "۰۱۰۱۲۳۴۵۶۷۸", "Globex"]:
                self.assertNotIn(value, safe_body)
            map_text = (
                workspace / "data" / "private" / "maps" / "placeholder_map.json"
            ).read_text(encoding="utf-8")
            self.assertIn('"kind": "org"', map_text)
            self.assertIn("globex", map_text.lower())

    def test_adding_candidate_to_names_file_preserves_placeholder_and_clears_candidate(self):
        body = "Hello Friend One, please ask Dr. Tarek to review the attached report before next week."
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp))
            write_identity_sources(workspace, my_names=["Mira Hanna"], display_names=["Friend One"])
            write_parsed_raw(
                workspace,
                [make_parsed_record(body, greeting="Dear Friend One,", subject="Hello")],
            )
            first = _run_redact(workspace)
            self.assertEqual(first.returncode, 0, first.stderr)
            candidates_path = (
                workspace / "data" / "private" / "review" / "unredacted_candidates.txt"
            )
            self.assertIn("Tarek", candidates_path.read_text(encoding="utf-8"))
            safe_first = read_jsonl(workspace / "data" / "safe" / "emails_redacted.jsonl")[0]
            doctor_match = re.search(r"Dr\. (<PERSON_\d+>)", safe_first["body"])
            self.assertIsNotNone(doctor_match)
            placeholder = doctor_match.group(1)
            self.assertIn(f"Dr. {placeholder}", safe_first["body"])

            names_path = workspace / "data" / "private" / "maps" / "names.txt"
            names_path.write_text(
                names_path.read_text(encoding="utf-8") + "\nTarek\n", encoding="utf-8"
            )
            second = _run_redact(workspace)
            self.assertEqual(second.returncode, 0, second.stderr)
            self.assertNotIn("Tarek", candidates_path.read_text(encoding="utf-8"))
            safe_second = read_jsonl(workspace / "data" / "safe" / "emails_redacted.jsonl")[0]
            self.assertIn(f"Dr. {placeholder}", safe_second["body"])
            self.assertIn("Tarek", names_path.read_text(encoding="utf-8"))

    def test_arabic_greeting_shape_and_own_name_me_placeholder(self):
        body = (
            "شكراً على رسالتك، سأراجع المسودة وأرسل الرد قبل الموعد. "
            "ميرا حنا ستتواصل مع خالد حسن قريباً."
        )
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp))
            write_identity_sources(
                workspace,
                my_names=["Mira Hanna", "ميرا حنا", "ميرا"],
                display_names=["خالد حسن"],
            )
            write_parsed_raw(
                workspace,
                [
                    make_parsed_record(
                        body,
                        language="ar",
                        subject="تحديث",
                        greeting="تحية طيبة خالد،",
                        signoff="مع التحية،",
                    )
                ],
            )
            result = _run_redact(workspace)
            self.assertEqual(result.returncode, 0, result.stderr)
            safe = read_jsonl(workspace / "data" / "safe" / "emails_redacted.jsonl")[0]
            self.assertEqual(safe["greeting"], "تحية طيبة <PERSON_1>،")
            self.assertEqual(safe["signoff"], "مع التحية،")
            self.assertIn("<ME>", safe["body"])
            self.assertIn("<PERSON_", safe["body"])
            self.assertNotIn("ميرا حنا", safe["body"])
            self.assertNotIn("خالد حسن", safe["body"])
            candidates = (
                workspace / "data" / "private" / "review" / "unredacted_candidates.txt"
            ).read_text(encoding="utf-8")
            self.assertIn("خالد", candidates)


class ThreadConsistencyAndFixturesTests(unittest.TestCase):
    def test_thread_consistent_placeholders_across_fixture_run(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp))
            copy_stage2_fixtures(workspace)
            parse_result = run_script("parse.py", "--workspace", str(workspace))
            self.assertEqual(parse_result.returncode, 0, parse_result.stderr)
            redact_result = _run_redact(workspace)
            self.assertEqual(redact_result.returncode, 0, redact_result.stderr)
            self.assertEqual(redact_result.stderr, "")
            redact_payload = parse_json_output(redact_result)
            self.assertEqual(redact_payload["status"], "ok")
            self.assertEqual(redact_payload["redacted"], 5)
            for secret in [
                "SyntheticPass-9988",
                "friend@example.net",
                "mira@example.com",
                "Acme Corporation",
                "Tarek",
                "خالد",
                "HIDDEN-TEXT-SENTINEL",
            ]:
                self.assertNotIn(secret, redact_result.stdout + redact_result.stderr)

            safe_records = read_jsonl(workspace / "data" / "safe" / "emails_redacted.jsonl")
            self.assertEqual(len(safe_records), 5)
            by_subject = {record["subject"]: record for record in safe_records}
            en_main = by_subject[[s for s in by_subject if s.startswith("Project update")][0]]
            self.assertEqual(en_main["greeting"], "Dear <PERSON_1>,")
            self.assertEqual(en_main["signoff"], "Best,")
            self.assertNotIn("Friend One", en_main["greeting"])
            self.assertNotIn("Mira", en_main["incoming_text"])
            self.assertIn("<ME>", en_main["incoming_text"])
            self.assertRegex(en_main["body"], r"<AMOUNT_\d+>")
            self.assertRegex(en_main["body"], r"<DATE_\d+>")
            self.assertRegex(en_main["body"], r"<PHONE_\d+>")
            self.assertRegex(en_main["body"], r"<URL_\d+>")
            self.assertNotIn("SyntheticPass-9988", en_main["body"])
            self.assertNotIn("My password is", en_main["body"])
            self.assertNotIn("Acme Corporation", en_main["body"])
            self.assertIn("next Sunday", en_main["body"])

            # Same thread (Re: ...) shares placeholders for the same real values.
            followup = by_subject[
                [s for s in by_subject if s.startswith("Re: Project update")][0]
            ]
            self.assertEqual(followup["greeting"], en_main["greeting"])
            self.assertTrue(followup["greeting"].startswith("Dear <PERSON_"))
            # Organization harvested from the recurring signature is redacted.
            org_on_followup = re.findall(r"<ORG_\d+>", followup["body"])
            self.assertTrue(org_on_followup)
            self.assertNotIn("Acme", followup["body"])

            arabic = by_subject[[s for s in by_subject if s.startswith("تحديث")][0]]
            self.assertRegex(arabic["greeting"], r"^تحية طيبة <PERSON_\d+>،$")
            self.assertEqual(arabic["signoff"], "مع التحية،")
            self.assertRegex(arabic["incoming_text"], r"<ME>")
            self.assertRegex(arabic["incoming_text"], r"<PHONE_\d+>")
            self.assertNotIn("٠١٠١٢٣٤٥٦٧٨", arabic["incoming_text"])
            self.assertNotIn("ميرا", arabic["incoming_text"])

            html_record = by_subject["Visible HTML update"]
            self.assertNotIn("HIDDEN", html_record["body"])
            self.assertIn("مرحباً", html_record["body"])

            # names.txt built from headers/local parts/signatures/own names.
            names_text = (
                workspace / "data" / "private" / "maps" / "names.txt"
            ).read_text(encoding="utf-8")
            for expected_name in [
                "Mira Hanna",
                "ميرا حنا",
                "Friend One",
                "Client Team",
                "friend",
                "client",
                "خالد حسن",
            ]:
                self.assertIn(expected_name, names_text)
            my_names = (
                workspace / "data" / "private" / "maps" / "my_names.txt"
            ).read_text(encoding="utf-8")
            self.assertIn("Mira Hanna", my_names)
            self.assertIn("ميرا حنا", my_names)

            candidates_text = (
                workspace / "data" / "private" / "review" / "unredacted_candidates.txt"
            ).read_text(encoding="utf-8")
            self.assertIn("Tarek", candidates_text)
            self.assertIn("خالد", candidates_text)
            self.assertNotIn("Mira Hanna", candidates_text)
            self.assertNotIn("Friend One", candidates_text)

            # Safe Zone never holds real values.
            safe_dir = workspace / "data" / "safe"
            safe_text = "\n".join(
                p.read_text(encoding="utf-8")
                for p in safe_dir.rglob("*")
                if p.is_file()
            )
            for secret in [
                "SyntheticPass-9988",
                "friend@example.net",
                "mira@example.com",
                "mira.ar@example.org",
                "khaled@example.net",
                "Acme Corporation",
                "Tarek",
                "خالد",
                "5,000",
                "12 March 2026",
            ]:
                self.assertNotIn(secret, safe_text)

    def test_audit_reports_zero_hits_on_safe_zone_and_writes_private_side_by_side(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp))
            copy_stage2_fixtures(workspace)
            self.assertEqual(
                run_script("parse.py", "--workspace", str(workspace)).returncode, 0
            )
            self.assertEqual(_run_redact(workspace).returncode, 0)
            audit_result = _run_audit(workspace)
            self.assertEqual(audit_result.returncode, 0, audit_result.stderr)
            self.assertEqual(audit_result.stderr, "")
            payload = parse_json_output(audit_result)
            self.assertEqual(payload["status"], "ok")
            self.assertEqual(payload["hits"], 0)
            self.assertEqual(payload["scannedFiles"] >= 1, True)
            for category in [
                "emails",
                "phones",
                "ids",
                "ibans",
                "cards",
                "amounts",
                "dates",
                "names",
            ]:
                self.assertEqual(payload["categories"][category], 0, category)

            side_by_side = (
                workspace / "data" / "private" / "review" / "side_by_side.html"
            )
            self.assertTrue(side_by_side.is_file())
            html = side_by_side.read_text(encoding="utf-8")
            self.assertIn("SyntheticPass-9988", html)
            self.assertIn("Dear Friend One", html)
            self.assertIn("&lt;PERSON_", html)
            self.assertIn("visible HTML body", html)
            self.assertIn("<pre", html)
            for secret in ["SyntheticPass-9988", "friend@example.net", "Dear Friend One"]:
                self.assertNotIn(secret, audit_result.stdout + audit_result.stderr)

            # Tamper the Safe Zone with residual private values and confirm audit catches all types.
            safe_path = workspace / "data" / "safe" / "emails_redacted.jsonl"
            records = read_jsonl(safe_path)
            records[0]["body"] += (
                " leaked alpha@example.com +20 10 1234 5678 123456789 "
                "EGP 5000 12 March 2026 Friend One Mira Hanna"
            )
            safe_path.write_text(
                "\n".join(json.dumps(r, ensure_ascii=False) for r in records) + "\n",
                encoding="utf-8",
            )
            bad_result = _run_audit(workspace)
            self.assertEqual(bad_result.returncode, 1)
            bad_payload = parse_json_output(bad_result)
            self.assertEqual(bad_payload["status"], "hits_found")
            self.assertGreater(bad_payload["hits"], 0)
            categories = bad_payload["categories"]
            self.assertGreater(categories["emails"], 0)
            self.assertGreater(categories["phones"], 0)
            self.assertGreater(categories["ids"], 0)
            self.assertGreater(categories["amounts"], 0)
            self.assertGreater(categories["dates"], 0)
            self.assertGreater(categories["names"], 0)
            combined = bad_result.stdout + bad_result.stderr
            for leaked in [
                "alpha@example.com",
                "+20 10 1234 5678",
                "123456789",
                "EGP 5000",
                "12 March 2026",
                "Friend One",
                "Mira Hanna",
            ]:
                self.assertNotIn(leaked, combined)

            # A stray non-mail file in the Safe Zone is scanned too.
            (workspace / "data" / "safe" / "leak.txt").write_text(
                "residual contact beta@example.org on 2026-03-12", encoding="utf-8"
            )
            stray_result = _run_audit(workspace)
            self.assertEqual(stray_result.returncode, 1)
            stray_payload = parse_json_output(stray_result)
            self.assertGreaterEqual(stray_payload["categories"]["emails"], 1)
            self.assertGreaterEqual(stray_payload["categories"]["dates"], 1)
            self.assertNotIn("beta@example.org", stray_result.stdout + stray_result.stderr)


if __name__ == "__main__":
    unittest.main()
