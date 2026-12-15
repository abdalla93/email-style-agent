"""Synthetic-fixture tests for ticket 19: Pick / Edit / Final learning loop.

Covers choices/edits/finals logs, Laplace-smoothed weight math + floor,
recipient-category preference, the Private Zone raw vs Safe Zone/feedback
redacted split, avoid-phrase updates reflected by Voice Check, approved_draft
promotion + retrieval cap, snapshots + CHANGELOG, and one-line summaries.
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
    read_jsonl,
    run_script,
    write_identity_sources,
    write_jsonl,
)

NOW = "2026-12-15T12:00:00Z"
OWN_ADDRESS = "mira@example.com"

PRIVATE_NAME = "Zylophone"
PRIVATE_EMAIL = "zylophone.secret@example.org"
PRIVATE_AMOUNT = "7,500 EGP"
PRIVATE_DATE = "12 March 2026"
SENTINELS = [PRIVATE_NAME, PRIVATE_EMAIL, PRIVATE_AMOUNT, PRIVATE_DATE]

ORIGINAL_SUBJECT = "Invoice payment <DATE_1>"
ORIGINAL_BODY = (
    "Hi <PERSON_1>,\n\n"
    "I hope this email finds you well. Please confirm the invoice payment for "
    "<AMOUNT_1> by <DATE_1>.\n\n"
    "Best,"
)
EDITED_BODY = (
    "Hi <PERSON_1>,\n\n"
    f"Please confirm the invoice payment for {PRIVATE_AMOUNT} by {PRIVATE_DATE} "
    f"and send it to {PRIVATE_EMAIL}. Loop in {PRIVATE_NAME}. finalpromo\n\n"
    "Thanks,"
)
FINAL_SUBJECT = f"Updated invoice payment {PRIVATE_DATE}"

CRITIQUE = (
    f'Avoid "I hope this email finds you well" and "Please do not hesitate to reach out". '
    f'Contact {PRIVATE_NAME} about {PRIVATE_AMOUNT}.'
)


def make_weights() -> dict:
    return {
        "schema": 1,
        "updatedAt": NOW,
        "source": "observed_shares",
        "defaults": {"minShare": 0.1, "smoothing": "laplace"},
        "types": {
            "payment": {
                "en": {
                    "totalEmails": 10,
                    "variations": {
                        "payment__en__v1": {
                            "name": "Short casual note",
                            "weight": 0.5,
                            "observedShare": 0.5,
                            "count": 5,
                            "picks": 0,
                            "recipientCategories": {},
                        },
                        "payment__en__v2": {
                            "name": "Standard formal note",
                            "weight": 0.3,
                            "observedShare": 0.3,
                            "count": 3,
                            "picks": 0,
                            "recipientCategories": {},
                        },
                        "payment__en__v3": {
                            "name": "Detailed note",
                            "weight": 0.2,
                            "observedShare": 0.2,
                            "count": 2,
                            "picks": 0,
                            "recipientCategories": {},
                        },
                    },
                }
            }
        },
    }


def make_emails() -> list[dict]:
    rows = []
    for index in range(3):
        body = (
            f"Invoice payment update number {index} with finalpromo marker and "
            "clear next steps for the client."
        )
        rows.append(
            {
                "id": f"em_final_{index}",
                "thread_id": f"thr_final_{index}",
                "date": "2026-11-20T09:00:00+00:00",
                "language": "en",
                "subject": "Invoice payment update",
                "greeting": "Hi <PERSON_1>,",
                "body": body,
                "signoff": "Best,",
                "is_reply": False,
                "incoming_text": "",
                "length_words": len(body.split()),
                "recipient_alias": "rcpt_client_a",
                "recipient_category": "client",
                "source_id": "src_outlook_0001",
                "type": "payment",
                "tone": "neutral",
            }
        )
    return rows


def seed_workspace(tmp: str) -> Path:
    workspace = make_workspace(
        Path(tmp),
        addresses=[OWN_ADDRESS],
        display_names={"latin": "Mira Hanna", "arabic": "ميرا حنا"},
    )
    (workspace / "profile" / "weights.json").write_text(
        json.dumps(make_weights(), ensure_ascii=False, indent=2), encoding="utf-8"
    )
    write_jsonl(workspace / "data/safe/emails_redacted.jsonl", make_emails())
    write_jsonl(workspace / "data/safe/holdout_redacted.jsonl", [])
    (workspace / "profile" / "avoid_phrases.txt").write_text(
        "Generic AI opener\nأتمنى أن تكون بخير\n", encoding="utf-8"
    )
    (workspace / "profile" / "CHANGELOG.md").write_text(
        "# Learning changelog\n\n- old entry\n", encoding="utf-8"
    )
    (workspace / "profile" / "email_types_state.json").write_text(
        json.dumps(
            {
                "schema": 1,
                "types": [],
                "avoidPhrases": {
                    "path": "profile/avoid_phrases.txt",
                    "phrases": ["Generic AI opener", "أتمنى أن تكون بخير"],
                    "removed": [],
                },
            },
            ensure_ascii=False,
            indent=2,
        ),
        encoding="utf-8",
    )
    (workspace / "data/private/maps/names.txt").write_text(
        f"{PRIVATE_NAME}\n", encoding="utf-8"
    )
    write_identity_sources(
        workspace,
        my_names=["Mira Hanna", "Mira"],
        display_names=["Mira Hanna"],
        own_addresses=[OWN_ADDRESS],
    )
    result = run_script(
        "build_index.py",
        "--workspace",
        str(workspace),
        "--embedder",
        "fake",
        "--now",
        NOW,
    )
    if result.returncode != 0:
        raise AssertionError(f"build_index failed: {result.stdout} {result.stderr}")
    return workspace


def base_payload(
    *,
    chosen_index: int = 1,
    mode: str = "draft",
    context_summary: str | None = None,
) -> dict:
    options = [
        {
            "index": 1,
            "variationId": "payment__en__v1",
            "variationLabel": "Short casual note",
            "subject": ORIGINAL_SUBJECT,
            "body": ORIGINAL_BODY,
        },
        {
            "index": 2,
            "variationId": "payment__en__v2",
            "variationLabel": "Standard formal note",
            "subject": "Invoice confirmation",
            "body": "Hi <PERSON_1>,\n\nConfirmed invoice payment <AMOUNT_1>. finalpromo\n\nBest,",
        },
        {
            "index": 3,
            "variationId": "payment__en__v3",
            "variationLabel": "Detailed note",
            "subject": "Detailed invoice status",
            "body": "Hi <PERSON_1>,\n\nDetailed invoice payment status for <AMOUNT_1> and <DATE_1>. finalpromo\n\nBest,",
        },
    ]
    chosen = options[chosen_index - 1]
    return {
        "draftId": "draft_20261215T120000Z_0",
        "mode": mode,
        "type": "payment",
        "language": "en",
        "recipientCategory": "client",
        "recipientAlias": "rcpt_client_a",
        "contextSummary": context_summary
        or f"Confirm the invoice payment for {PRIVATE_AMOUNT} to {PRIVATE_NAME}.",
        "optionsShown": options,
        "chosen": chosen,
        "acceptedSuggestions": [
            {"entryId": "ans_1", "topic": "payment_terms", "value": "within 3 weeks", "sensitivity": "LOW"}
        ],
        "exemplarIds": ["em_final_0"],
    }


def run_learning(
    workspace: Path,
    action: str,
    payload: dict,
    *,
    now: str = NOW,
):
    input_path = workspace / "data/private/learning-input.json"
    input_path.parent.mkdir(parents=True, exist_ok=True)
    input_path.write_text(json.dumps(payload, ensure_ascii=False), encoding="utf-8")
    result = run_script(
        "learning.py",
        "--workspace",
        str(workspace),
        "--action",
        action,
        "--input-file",
        str(input_path),
        "--now",
        now,
    )
    return result, parse_json_output(result)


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


def sqlite_rows(workspace: Path) -> list[dict]:
    connection = sqlite3.connect(str(workspace / "data/safe/index.sqlite"))
    connection.row_factory = sqlite3.Row
    try:
        return [dict(row) for row in connection.execute("SELECT * FROM emails").fetchall()]
    finally:
        connection.close()


class LearningPickTests(unittest.TestCase):
    def test_pick_logs_choice_updates_weights_with_floor_and_snapshots(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            workspace = seed_workspace(tmp)
            before = json.loads((workspace / "profile/weights.json").read_text(encoding="utf-8"))
            result, payload = run_learning(workspace, "pick", base_payload())
            self.assertEqual(result.returncode, 0, result.stderr + result.stdout)
            self.assertEqual(payload["status"], "ok")
            info = payload["result"]
            self.assertEqual(info["action"], "pick")
            self.assertNotIn("\n", info["summary"])
            self.assertTrue(info["summary"].startswith("Picked Option 1"))

            # Choices log contains all required fields and no raw sentinels.
            rows = read_jsonl(workspace / "feedback/choices.jsonl")
            self.assertEqual(len(rows), 1)
            row = rows[0]
            for field in (
                "timestamp",
                "mode",
                "type",
                "language",
                "recipientCategory",
                "contextSummary",
                "optionsShown",
                "chosen",
                "acceptedSuggestions",
                "exemplarIds",
            ):
                self.assertIn(field, row)
            self.assertEqual(row["timestamp"], NOW)
            self.assertEqual(row["mode"], "draft")
            self.assertEqual(len(row["optionsShown"]), 3)
            self.assertEqual(row["chosen"]["optionIndex"], 1)
            self.assertEqual(row["acceptedSuggestions"][0]["value"], "within 3 weeks")
            self.assertEqual(row["exemplarIds"], ["em_final_0"])
            self.assertEqual(row["chosen"]["body"], ORIGINAL_BODY)
            choices_text = (workspace / "feedback/choices.jsonl").read_text(encoding="utf-8")
            for sentinel in SENTINELS:
                self.assertNotIn(sentinel, choices_text)

            # Laplace-smoothed weights: picks [1,0,0], priors [0.5,0.3,0.2]
            # -> [0.75, 0.15, 0.10]; others lowered, floor respected.
            weights = json.loads((workspace / "profile/weights.json").read_text(encoding="utf-8"))
            variations = weights["types"]["payment"]["en"]["variations"]
            self.assertAlmostEqual(variations["payment__en__v1"]["weight"], 0.75, places=4)
            self.assertAlmostEqual(variations["payment__en__v2"]["weight"], 0.15, places=4)
            self.assertAlmostEqual(variations["payment__en__v3"]["weight"], 0.1, places=4)
            self.assertEqual(variations["payment__en__v1"]["picks"], 1)
            self.assertAlmostEqual(sum(v["weight"] for v in variations.values()), 1.0, places=4)
            changes = {item["variationId"]: item for item in info["weights"]["changes"]}
            self.assertAlmostEqual(changes["payment__en__v1"]["before"], 0.5, places=4)
            self.assertAlmostEqual(changes["payment__en__v1"]["after"], 0.75, places=4)
            self.assertLess(changes["payment__en__v2"]["after"], changes["payment__en__v2"]["before"])

            # Snapshot holds the pre-change state; CHANGELOG notes the change.
            snapshot_dir = workspace / info["snapshotPath"]
            self.assertTrue(snapshot_dir.is_dir())
            snap_weights = json.loads((snapshot_dir / "weights.json").read_text(encoding="utf-8"))
            self.assertAlmostEqual(
                snap_weights["types"]["payment"]["en"]["variations"]["payment__en__v1"]["weight"],
                before["types"]["payment"]["en"]["variations"]["payment__en__v1"]["weight"],
                places=4,
            )
            self.assertNotEqual(
                snap_weights["types"]["payment"]["en"]["variations"]["payment__en__v1"]["weight"],
                variations["payment__en__v1"]["weight"],
            )
            changelog = (workspace / "profile/CHANGELOG.md").read_text(encoding="utf-8")
            self.assertIn("old entry", changelog)
            self.assertIn("Pick:", changelog)
            self.assertIn(info["summary"], changelog)

    def test_pick_weight_floor_never_below_min_share(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            workspace = seed_workspace(tmp)
            for count in range(1, 5):
                result, payload = run_learning(workspace, "pick", base_payload())
                self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
                weights = json.loads(
                    (workspace / "profile/weights.json").read_text(encoding="utf-8")
                )
                variations = weights["types"]["payment"]["en"]["variations"]
                self.assertGreaterEqual(
                    min(item["weight"] for item in variations.values()), 0.1 - 1e-9
                )
                self.assertAlmostEqual(
                    sum(item["weight"] for item in variations.values()), 1.0, places=4
                )
                self.assertGreaterEqual(
                    variations["payment__en__v1"]["weight"], [0.75, 0.8, 0.8, 0.8][count - 1] - 1e-9
                )
                self.assertLessEqual(variations["payment__en__v1"]["weight"], 0.8 + 1e-9)
                self.assertEqual(variations["payment__en__v1"]["picks"], count)

    def test_pick_other_variation_lowers_previous_chosen(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            workspace = seed_workspace(tmp)
            result, payload = run_learning(
                workspace, "pick", base_payload(chosen_index=2)
            )
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
            weights = json.loads((workspace / "profile/weights.json").read_text(encoding="utf-8"))
            variations = weights["types"]["payment"]["en"]["variations"]
            # picks [0,1,0], priors [.5,.3,.2] -> [.25,.65,.1]
            self.assertAlmostEqual(variations["payment__en__v1"]["weight"], 0.25, places=4)
            self.assertAlmostEqual(variations["payment__en__v2"]["weight"], 0.65, places=4)
            self.assertAlmostEqual(variations["payment__en__v3"]["weight"], 0.1, places=4)

    def test_consistent_category_picks_become_category_preference(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            workspace = seed_workspace(tmp)
            payload = base_payload(chosen_index=2)
            for attempt in range(1, 4):
                result, output = run_learning(workspace, "pick", payload)
                self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
                preference = output["result"]["weights"]["categoryPreference"]
                if attempt < 3:
                    self.assertIsNone(preference)
                else:
                    self.assertIsNotNone(preference)
                    self.assertEqual(preference["category"], "client")
                    self.assertEqual(preference["variationId"], "payment__en__v2")
                    self.assertEqual(preference["streak"], 3)
            weights = json.loads((workspace / "profile/weights.json").read_text(encoding="utf-8"))
            variations = weights["types"]["payment"]["en"]["variations"]
            category_weights = {
                vid: variations[vid]["recipientCategories"]["client"]
                for vid in variations
            }
            self.assertAlmostEqual(category_weights["payment__en__v2"], 0.7816, places=4)
            self.assertAlmostEqual(category_weights["payment__en__v1"], 0.1184, places=4)
            self.assertAlmostEqual(category_weights["payment__en__v3"], 0.1, places=4)
            self.assertGreaterEqual(min(category_weights.values()), 0.1 - 1e-9)
            self.assertAlmostEqual(sum(category_weights.values()), 1.0, places=4)
            self.assertIn("client now prefers Standard formal note", output["result"]["summary"])

    def test_pick_with_critique_feeds_avoid_phrases_and_voice_check(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            workspace = seed_workspace(tmp)
            payload = base_payload(chosen_index=2)
            payload["critique"] = (
                f'Avoid "I hope this email finds you well" and "{PRIVATE_NAME}".'
            )
            result, output = run_learning(workspace, "pick", payload)
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
            avoid_text = (workspace / "profile/avoid_phrases.txt").read_text(encoding="utf-8")
            self.assertIn("I hope this email finds you well", avoid_text)
            for sentinel in SENTINELS:
                self.assertNotIn(sentinel, avoid_text)
            self.assertIn("I hope this email finds you well", output["result"]["avoidedPhrasesAdded"])
            # Email-types state summary stays in sync.
            state = json.loads(
                (workspace / "profile/email_types_state.json").read_text(encoding="utf-8")
            )
            self.assertIn(
                "I hope this email finds you well", state["avoidPhrases"]["phrases"]
            )
            # Voice Check now flags the avoided phrase.
            voice_payload = {
                "language": "en",
                "type": "payment",
                "recipientCategory": "client",
                "variations": [],
                "options": [
                    {
                        "index": index,
                        "subject": "Invoice",
                        "body": (
                            "Hi <PERSON_1>,\n\nI hope this email finds you well. "
                            f"Payment confirmation option {index} for <AMOUNT_1>.\n\nBest,"
                        ),
                        "signature": "",
                    }
                    for index in (1, 2, 3)
                ],
                "exemplars": [],
            }
            payload_path = workspace / "data/private/voice-check.json"
            payload_path.write_text(json.dumps(voice_payload), encoding="utf-8")
            voice = run_script(
                "voice_check.py",
                "--workspace",
                str(workspace),
                "--input",
                str(payload_path),
            )
            voice_out = parse_json_output(voice)
            codes = [issue["code"] for issue in voice_out["options"][0]["issues"]]
            self.assertIn("avoid_phrase", codes)

    def test_pick_critique_real_values_are_redacted_in_choices_and_avoid_list(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            workspace = seed_workspace(tmp)
            payload = base_payload(chosen_index=1)
            payload["critique"] = f'Remove "Contact {PRIVATE_NAME} at {PRIVATE_EMAIL}".'
            result, output = run_learning(workspace, "pick", payload)
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
            self.assertNotIn(PRIVATE_NAME, result.stdout)
            self.assertNotIn(PRIVATE_EMAIL, result.stdout)
            non_private = walk_text(workspace, skip_private=True)
            for sentinel in SENTINELS:
                self.assertNotIn(sentinel, non_private)
            self.assertNotIn(PRIVATE_NAME, output["result"]["summary"])

    def test_pick_missing_weights_file_is_safe_error(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            workspace = seed_workspace(tmp)
            (workspace / "profile/weights.json").unlink()
            result, payload = run_learning(workspace, "pick", base_payload())
            self.assertNotEqual(result.returncode, 0)
            self.assertEqual(payload["status"], "error")
            self.assertEqual(payload["code"], "weights_missing")
            self.assertFalse((workspace / "feedback/choices.jsonl").exists())


class LearningEditTests(unittest.TestCase):
    def test_edit_diff_private_raw_and_redacted_feedback(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            workspace = seed_workspace(tmp)
            payload = base_payload(chosen_index=1)
            payload["final"] = {
                "subject": FINAL_SUBJECT,
                "body": EDITED_BODY,
            }
            payload["critique"] = CRITIQUE
            result, output = run_learning(workspace, "edit", payload)
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
            info = output["result"]
            self.assertEqual(info["action"], "edit")
            self.assertNotIn("\n", info["summary"])
            edit = info["edit"]
            diff = edit["diff"]
            self.assertIn("raw pair saved in Private Zone", info["summary"])
            self.assertFalse(diff["greetingChanged"])
            self.assertTrue(diff["signoffChanged"])
            self.assertEqual(diff["signoffBefore"], "Best,")
            self.assertEqual(diff["signoffAfter"], "Thanks,")
            self.assertEqual(diff["greetingBefore"], "Hi <PERSON_1>,")
            self.assertEqual(diff["wordDelta"], diff["finalWords"] - diff["originalWords"])
            self.assertNotEqual(diff["wordDelta"], 0)
            self.assertTrue(
                any("hope this email finds you well" in phrase.lower() for phrase in diff["removedPhrases"]),
                diff["removedPhrases"],
            )
            self.assertTrue(diff["addedPhrases"])
            self.assertTrue(diff["subjectChanged"])

            # New redacted version is returned/displayed (no sentinels).
            returned_final = f"{edit['final']['subject']}\n{edit['final']['body']}"
            self.assertNotIn("\n", info["summary"])
            for sentinel in SENTINELS:
                self.assertNotIn(sentinel, returned_final)
                self.assertNotIn(sentinel, result.stdout)
                self.assertNotIn(sentinel, result.stderr)
            self.assertIn("<AMOUNT_1>", edit["final"]["body"])
            self.assertIn("<DATE_1>", edit["final"]["body"])
            self.assertIn("<EMAIL_1>", edit["final"]["body"])

            # Raw pair ONLY in the Private Zone edit file.
            private_path = workspace / edit["privatePath"]
            self.assertTrue(private_path.is_file())
            self.assertTrue(str(edit["privatePath"]).startswith("data/private/edits/"))
            private = json.loads(private_path.read_text(encoding="utf-8"))
            self.assertEqual(private["raw"]["final"]["body"], EDITED_BODY)
            self.assertEqual(private["raw"]["final"]["subject"], FINAL_SUBJECT)
            self.assertIn(PRIVATE_NAME, private["raw"]["critique"])
            for sentinel in SENTINELS:
                self.assertIn(sentinel, private_path.read_text(encoding="utf-8"))

            # Feedback log stores only the redacted pair + diff.
            rows = read_jsonl(workspace / "feedback/edits.jsonl")
            self.assertEqual(len(rows), 1)
            feedback_row = rows[0]
            self.assertEqual(feedback_row["editId"], edit["editId"])
            self.assertNotIn(PRIVATE_NAME, json.dumps(feedback_row))
            self.assertEqual(feedback_row["original"]["body"], ORIGINAL_BODY)
            self.assertIn("<AMOUNT_1>", feedback_row["final"]["body"])
            self.assertEqual(feedback_row["diff"]["wordDelta"], diff["wordDelta"])
            self.assertTrue(feedback_row["critiqueProvided"])

            # No sentinel anywhere outside the Private Zone.
            non_private = walk_text(workspace, skip_private=True)
            for sentinel in SENTINELS:
                self.assertNotIn(sentinel, non_private)

            # Criticized + removed phrases feed the avoid list; state synced.
            avoid_text = (workspace / "profile/avoid_phrases.txt").read_text(encoding="utf-8")
            self.assertIn("I hope this email finds you well", avoid_text)
            self.assertIn("Please do not hesitate to reach out", avoid_text)
            self.assertNotIn("Generic AI opener\nI hope", avoid_text)
            state = json.loads(
                (workspace / "profile/email_types_state.json").read_text(encoding="utf-8")
            )
            self.assertIn(
                "I hope this email finds you well", state["avoidPhrases"]["phrases"]
            )

            # Snapshot + CHANGELOG.
            snapshot_dir = workspace / info["snapshotPath"]
            self.assertTrue(snapshot_dir.is_dir())
            snap_avoid = (snapshot_dir / "avoid_phrases.txt").read_text(encoding="utf-8")
            self.assertNotIn("I hope this email finds you well", snap_avoid)
            changelog = (workspace / "profile/CHANGELOG.md").read_text(encoding="utf-8")
            self.assertIn("Edit:", changelog)
            self.assertIn(info["summary"], changelog)

    def test_edit_without_critique_still_computes_diff_and_snapshots(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            workspace = seed_workspace(tmp)
            payload = base_payload(chosen_index=2)
            payload["final"] = {
                "subject": "Invoice confirmation",
                "body": "Hi <PERSON_1>,\n\nConfirmed invoice payment <AMOUNT_1>. finalpromo\n\nBest,",
            }
            result, output = run_learning(workspace, "edit", payload)
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
            edit = output["result"]["edit"]
            self.assertFalse(edit["critiqueProvided"])
            self.assertEqual(edit["diff"]["wordDelta"], 0)
            self.assertFalse(edit["diff"]["greetingChanged"])
            self.assertFalse(edit["diff"]["signoffChanged"])
            self.assertTrue((workspace / output["result"]["snapshotPath"]).is_dir())
            self.assertTrue((workspace / "feedback/edits.jsonl").is_file())
            private = json.loads((workspace / edit["privatePath"]).read_text(encoding="utf-8"))
            self.assertEqual(private["raw"]["final"]["body"], payload["final"]["body"])

    def test_edit_invalid_payload_is_safe_error(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            workspace = seed_workspace(tmp)
            payload = base_payload()
            payload["final"] = {"subject": "x", "body": "  "}
            result, output = run_learning(workspace, "edit", payload)
            self.assertNotEqual(result.returncode, 0)
            self.assertEqual(output["code"], "invalid_payload")
            self.assertFalse((workspace / "feedback/edits.jsonl").exists())


class LearningFinalTests(unittest.TestCase):
    def test_final_redacts_promotes_approved_draft_and_logs(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            workspace = seed_workspace(tmp)
            payload = base_payload(chosen_index=1)
            payload["final"] = {"subject": FINAL_SUBJECT, "body": EDITED_BODY}
            result, output = run_learning(workspace, "final", payload)
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
            info = output["result"]
            self.assertEqual(info["action"], "final")
            self.assertNotIn("\n", info["summary"])
            final = info["final"]
            self.assertTrue(final["promoted"])
            self.assertEqual(final["source"], "approved_draft")
            self.assertAlmostEqual(final["capFraction"], 0.4)
            self.assertIn("approved_draft", info["summary"])
            for sentinel in SENTINELS:
                self.assertNotIn(sentinel, result.stdout)
                self.assertNotIn(sentinel, result.stderr)
                self.assertNotIn(sentinel, final["subject"])
                self.assertNotIn(sentinel, final["body"])
            self.assertIn("<AMOUNT_1>", final["body"])
            self.assertIn("<EMAIL_1>", final["body"])

            # Raw final copy ONLY in Private Zone.
            private_path = workspace / final["privatePath"]
            self.assertTrue(str(final["privatePath"]).startswith("data/private/finals/"))
            private = json.loads(private_path.read_text(encoding="utf-8"))
            self.assertEqual(private["raw"]["body"], EDITED_BODY)
            for sentinel in SENTINELS:
                self.assertIn(sentinel, private_path.read_text(encoding="utf-8"))

            # Safe Zone/feedback artifacts contain only redacted text.
            non_private = walk_text(workspace, skip_private=True)
            for sentinel in SENTINELS:
                self.assertNotIn(sentinel, non_private)

            finals_rows = read_jsonl(workspace / "feedback/finals.jsonl")
            self.assertEqual(len(finals_rows), 1)
            final_row = finals_rows[0]
            self.assertEqual(final_row["source"], "approved_draft")
            self.assertEqual(final_row["indexId"], final["indexId"])
            self.assertTrue(final_row["promoted"])
            self.assertIn("<AMOUNT_1>", final_row["body"])

            approved_rows = read_jsonl(workspace / "data/safe/approved_drafts.jsonl")
            self.assertEqual(len(approved_rows), 1)
            self.assertEqual(approved_rows[0]["id"], final["indexId"])
            self.assertEqual(approved_rows[0]["source"], "approved_draft")
            self.assertIn("<AMOUNT_1>", approved_rows[0]["body"])

            # Index row promoted with source=approved_draft and redacted text.
            rows = sqlite_rows(workspace)
            promoted = [row for row in rows if row["id"] == final["indexId"]]
            self.assertEqual(len(promoted), 1)
            self.assertEqual(promoted[0]["source"], "approved_draft")
            self.assertEqual(promoted[0]["is_holdout"], 0)
            self.assertIn("<AMOUNT_1>", promoted[0]["body"])
            self.assertEqual(promoted[0]["lang"], "en")
            self.assertEqual(promoted[0]["type"], "payment")
            self.assertEqual(promoted[0]["recipient_category"], "client")

            # Snapshot precedes the change; CHANGELOG notes Final.
            snapshot_dir = workspace / info["snapshotPath"]
            self.assertTrue(snapshot_dir.is_dir())
            snapshot_rows = sqlite_rows_from(snapshot_dir / "index.sqlite")
            self.assertFalse(
                any(row["id"] == final["indexId"] for row in snapshot_rows),
                "snapshot index must predate the promotion",
            )
            changelog = (workspace / "profile/CHANGELOG.md").read_text(encoding="utf-8")
            self.assertIn("Final:", changelog)
            self.assertIn(info["summary"], changelog)
            # Index metadata counts updated.
            meta = json.loads(
                (workspace / "data/safe/stats/index_meta.json").read_text(encoding="utf-8")
            )
            self.assertEqual(meta["totalEmails"], 4)
            self.assertEqual(meta["sourceCounts"].get("approved_draft"), 1)

            # Retrieval returns the promoted redacted approved_draft.
            retrieved = run_script(
                "retrieve.py",
                "--workspace",
                str(workspace),
                "--lang",
                "en",
                "--query",
                "finalpromo",
                "--k",
                "5",
                "--embedder",
                "fake",
                "--now",
                NOW,
            )
            retrieved_out = parse_json_output(retrieved)
            self.assertEqual(retrieved_out["status"], "ok")
            matched = [item for item in retrieved_out["results"] if item["id"] == final["indexId"]]
            self.assertEqual(len(matched), 1)
            self.assertEqual(matched[0]["source"], "approved_draft")
            self.assertIn("<AMOUNT_1>", matched[0]["body"])
            for sentinel in SENTINELS:
                self.assertNotIn(sentinel, retrieved.stdout)

            # Rebuild keeps the promoted approved_draft from the Safe Zone store.
            rebuilt = run_script(
                "build_index.py",
                "--workspace",
                str(workspace),
                "--embedder",
                "fake",
                "--now",
                NOW,
            )
            self.assertEqual(rebuilt.returncode, 0, rebuilt.stdout + rebuilt.stderr)
            rebuilt_rows = sqlite_rows(workspace)
            rebuilt_promoted = [row for row in rebuilt_rows if row["id"] == final["indexId"]]
            self.assertEqual(len(rebuilt_promoted), 1)
            self.assertEqual(rebuilt_promoted[0]["source"], "approved_draft")
            self.assertIn("<AMOUNT_1>", rebuilt_promoted[0]["body"])

    def test_final_promotion_respects_retrieval_approved_draft_cap(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            workspace = seed_workspace(tmp)
            for index in range(3):
                payload = base_payload(chosen_index=1)
                payload["final"] = {
                    "subject": f"Approved invoice {index}",
                    "body": (
                        f"Hi <PERSON_1>,\n\nApproved invoice payment finalpromo {index} "
                        "for <AMOUNT_1>.\n\nBest,"
                    ),
                }
                result, output = run_learning(
                    workspace, "final", payload, now=f"2026-12-15T12:0{index}:00Z"
                )
                self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
                self.assertTrue(output["result"]["final"]["promoted"])
            retrieved = run_script(
                "retrieve.py",
                "--workspace",
                str(workspace),
                "--lang",
                "en",
                "--query",
                "finalpromo",
                "--k",
                "5",
                "--embedder",
                "fake",
                "--now",
                NOW,
            )
            out = parse_json_output(retrieved)
            self.assertEqual(out["status"], "ok")
            selected = out["results"]
            approved = [item for item in selected if item["source"] == "approved_draft"]
            self.assertGreaterEqual(len(approved), 1)
            self.assertLessEqual(len(approved), int(0.4 * len(selected)))

    def test_final_missing_workspace_and_invalid_action_are_safe(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            workspace = seed_workspace(tmp)
            payload = base_payload()
            payload["final"] = {"subject": "", "body": ""}
            result, output = run_learning(workspace, "final", payload)
            self.assertNotEqual(result.returncode, 0)
            self.assertEqual(output["status"], "error")
            self.assertEqual(output["code"], "invalid_payload")
            missing = run_script(
                "learning.py",
                "--workspace",
                str(Path(tmp) / "does-not-exist"),
                "--action",
                "pick",
                "--input-file",
                str(Path(tmp) / "missing.json"),
                "--now",
                NOW,
            )
            missing_out = parse_json_output(missing)
            self.assertEqual(missing_out["code"], "invalid_payload")
            self.assertNotIn(tmp, missing.stderr)


def sqlite_rows_from(path: Path) -> list[dict]:
    connection = sqlite3.connect(str(path))
    connection.row_factory = sqlite3.Row
    try:
        return [dict(row) for row in connection.execute("SELECT * FROM emails").fetchall()]
    finally:
        connection.close()


if __name__ == "__main__":
    unittest.main()
