"""Synthetic-fixture tests for Recipient Categories and people notes (ticket 11).

All addresses, aliases, names, and bodies are synthetic. Tests assert that
category inference never reads display names, that outputs contain aliases +
categories + aggregate evidence only, and that no Private Zone sentinel value
leaks into Safe Zone artifacts, stdout, or stderr.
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
import embedding_models as models_lib
import people as people_lib
import recipient_common as common
import recipients as recipients_lib

NOW = "2026-12-15T00:00:00Z"
PRIVATE_SENTINEL = "PRIVATE-RAW-SENTINEL-9Q4"
NAME_SENTINEL = "Private-Name-Sentinel-7331"
LOCAL_SENTINEL = "localpart-sentinel-8822"
DISPLAY_SENTINEL_NAMES = [NAME_SENTINEL, LOCAL_SENTINEL]

OWN_ADDRESS = "me@corp-synth.test"


def alias_for(address: str) -> str:
    return common.recipient_alias_for(address)


def make_record(
    record_id: str,
    alias: str,
    *,
    body: str,
    greeting: str,
    signoff: str,
    language: str = "en",
    date: str = "2026-11-15T09:30:00+00:00",
    cc_count: int = 0,
    is_reply: bool = False,
) -> dict:
    return {
        "id": record_id,
        "thread_id": f"thr_{record_id}",
        "date": date,
        "language": language,
        "to_count": 1,
        "cc_count": cc_count,
        "subject": "Synthetic subject",
        "greeting": greeting,
        "body": body,
        "signoff": signoff,
        "is_reply": is_reply,
        "incoming_text": "",
        "length_words": len(body.split()),
        "recipient_alias": alias,
        "source_id": "src_outlook_0001",
    }


def formal_body(topic: str = "project plan") -> str:
    return (
        f"Please review the attached {topic} and share your feedback before the next "
        "meeting so we can confirm the timeline and approve the next steps for the "
        "team without delaying the agreed milestones or the schedule."
    )


def casual_body() -> str:
    return "Hey quick question about lunch today? Thanks!"


def write_identity(
    workspace: Path,
    *,
    addresses: list[str],
    display_names: list[str] | None = None,
    local_parts: list[str] | None = None,
    own_addresses: list[str] | None = None,
    names_txt: list[str] | None = None,
) -> None:
    path = workspace / "data" / "private" / "maps" / "identity_sources.json"
    path.parent.mkdir(parents=True, exist_ok=True)
    payload = {
        "schema": 1,
        "my_names": ["Synthetic Owner"],
        "display_names": display_names if display_names is not None else list(DISPLAY_SENTINEL_NAMES),
        "local_parts": local_parts if local_parts is not None else [LOCAL_SENTINEL],
        "signature_lines": [],
        "domains": ["corp-synth.test", "external-client.test", "vendor-synth.test", "gmail.com", "gov-synth.gov"],
        "addresses": addresses,
        "own_addresses": own_addresses if own_addresses is not None else [OWN_ADDRESS],
    }
    path.write_text(json.dumps(payload, ensure_ascii=False, indent=2), encoding="utf-8")
    if names_txt is not None:
        (workspace / "data" / "private" / "maps" / "names.txt").write_text(
            "\n".join(names_txt) + "\n", encoding="utf-8"
        )


def write_sentinels(workspace: Path) -> None:
    (workspace / "data" / "private" / "raw" / "secret.eml").write_text(
        f"Subject: {PRIVATE_SENTINEL}\n\n{PRIVATE_SENTINEL}\n", encoding="utf-8"
    )
    (workspace / "data" / "private" / "facts.json").write_text(
        json.dumps({"realName": PRIVATE_SENTINEL}), encoding="utf-8"
    )


def synthetic_corpus(workspace: Path) -> dict[str, str]:
    """Write a synthetic redacted dataset covering every inferred category."""
    addresses = {
        "manager": "boss@corp-synth.test",
        "colleague": "peer@corp-synth.test",
        "client": "contact@external-client.test",
        "vendor": "billing@vendor-synth.test",
        "friend": "buddy@gmail.com",
        "official": "office@gov-synth.gov",
        "thin": "new@corp-synth.test",
        "ambiguous": "mixed@corp-synth.test",
        "nodomain": "someone@unknown-synth.test",
    }
    aliases = {name: alias_for(address) for name, address in addresses.items()}
    records: list[dict] = []

    def add_formal(name: str, count: int, topic: str | None = None) -> None:
        for index in range(count):
            records.append(
                make_record(
                    f"em_{name}_{index}",
                    aliases[name],
                    body=formal_body(topic or "project plan"),
                    greeting="Dear <PERSON_1>,",
                    signoff="Best regards,\n<ME>",
                    date=f"2026-{1 + (index % 9):02d}-10T09:00:00+00:00",
                )
            )

    def add_casual(name: str, count: int, greeting: str = "Hi <PERSON_1>,", signoff: str = "Thanks,\n<ME>") -> None:
        for index in range(count):
            records.append(
                make_record(
                    f"em_{name}_{index}",
                    aliases[name],
                    body=casual_body(),
                    greeting=greeting,
                    signoff=signoff,
                    date=f"2026-{1 + (index % 9):02d}-11T09:00:00+00:00",
                )
            )

    add_formal("manager", 6)
    add_casual("colleague", 5)
    add_formal("client", 4, topic="client project proposal")
    add_formal("vendor", 5, topic="invoice payment delivery")
    add_casual("friend", 5, greeting="Hey <PERSON_1>,", signoff="Cheers,\n<ME>")
    add_formal("official", 4)
    # Thin: one email only.
    records.append(
        make_record(
            "em_thin_0",
            aliases["thin"],
            body=formal_body(),
            greeting="Dear <PERSON_1>,",
            signoff="Best regards,\n<ME>",
        )
    )
    # Ambiguous internal: no greeting/signoff, medium-short body -> formality ~0.5.
    for index in range(4):
        records.append(
            make_record(
                f"em_ambiguous_{index}",
                aliases["ambiguous"],
                body=" ".join(["word"] * 35),
                greeting="",
                signoff="",
            )
        )
    # Unknown domain (no address metadata) with only 3 emails -> thin/unknown.
    add_formal("nodomain", 3)
    write_jsonl(workspace / "data" / "safe" / "emails_redacted.jsonl", records)
    write_identity(
        workspace,
        addresses=[
            address for name, address in addresses.items() if name != "nodomain"
        ],
        names_txt=[PRIVATE_SENTINEL, NAME_SENTINEL, LOCAL_SENTINEL],
    )
    return aliases


def run_recipients(workspace: Path, *extra: str):
    return run_script(
        "recipients.py",
        "--workspace",
        str(workspace),
        "--now",
        NOW,
        *extra,
    )


def run_people(workspace: Path, *extra: str):
    return run_script(
        "people.py",
        "--workspace",
        str(workspace),
        "--now",
        NOW,
        *extra,
    )


def index_categories(workspace: Path) -> dict[str, str]:
    connection = sqlite3.connect(str(workspace / "data" / "safe" / "index.sqlite"))
    try:
        rows = connection.execute(
            "SELECT recipient_alias, recipient_category FROM emails WHERE is_holdout = 0"
        ).fetchall()
    finally:
        connection.close()
    return {str(alias): str(category) for alias, category in rows}


class CategoryInferenceTests(unittest.TestCase):
    def test_infers_categories_from_counts_tone_and_domain_type_without_names(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp), addresses=[OWN_ADDRESS])
            write_sentinels(workspace)
            aliases = synthetic_corpus(workspace)
            result = run_recipients(workspace, "--action", "infer")
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(result.stderr, "")
            payload = parse_json_output(result)
            self.assertEqual(payload["status"], "ok")
            self.assertEqual(payload["action"], "infer")
            self.assertEqual(payload["totalAliases"], 9)

            by_alias = {entry["alias"]: entry for entry in payload["aliases"]}
            expected_categories = {
                "manager": "manager",
                "colleague": "colleague",
                "client": "client",
                "vendor": "vendor",
                "friend": "friend",
                "official": "official",
                "thin": "unknown",
                "ambiguous": "unknown",
                "nodomain": "unknown",
            }
            for name, expected in expected_categories.items():
                entry = by_alias[aliases[name]]
                self.assertEqual(entry["category"], expected, name)
                self.assertIn("evidence", entry)
                self.assertTrue(entry["evidence"])

            self.assertEqual(by_alias[aliases["manager"]]["status"], "ok")
            self.assertEqual(by_alias[aliases["manager"]]["confidence"], "high")
            self.assertTrue(
                any("Domain type: internal" in line for line in by_alias[aliases["manager"]]["evidence"])
            )
            self.assertEqual(by_alias[aliases["friend"]]["confidence"], "high")
            self.assertTrue(
                any("Domain type: free-mail provider" in line for line in by_alias[aliases["friend"]]["evidence"])
            )
            self.assertTrue(
                any("Domain type: government" in line for line in by_alias[aliases["official"]]["evidence"])
            )
            self.assertTrue(
                any("Vendor-related wording" in line for line in by_alias[aliases["vendor"]]["evidence"])
            )

            # Thin history and ambiguous cues are marked unknown rather than guessed.
            thin = by_alias[aliases["thin"]]
            self.assertEqual(thin["status"], "thin")
            self.assertEqual(thin["confidence"], "low")
            self.assertTrue(any("Thin history" in line for line in thin["evidence"]))
            ambiguous = by_alias[aliases["ambiguous"]]
            self.assertEqual(ambiguous["status"], "unknown")
            self.assertTrue(any("marked unknown" in line for line in ambiguous["evidence"]))
            nodomain = by_alias[aliases["nodomain"]]
            self.assertEqual(nodomain["status"], "thin")
            self.assertTrue(any("No domain type metadata" in line for line in nodomain["evidence"]))

            # Candidate state and Markdown are written; Markdown describes style shifts.
            state_path = workspace / "profile" / "recipients_state.json"
            markdown_path = workspace / "profile" / "recipients.md"
            self.assertTrue(state_path.is_file())
            self.assertTrue(markdown_path.is_file())
            markdown = markdown_path.read_text(encoding="utf-8")
            self.assertIn("# Recipient Categories", markdown)
            for category in ("manager", "colleague", "client", "vendor", "friend", "official", "unknown"):
                self.assertIn(f"## {category}", markdown)
            self.assertIn("### How your style shifts", markdown)
            self.assertIn("overall", markdown)
            self.assertIn("Greetings: formal", markdown)
            self.assertIn("Thin/unknown history", markdown)
            for alias in aliases.values():
                self.assertIn(alias, markdown)

            # Outputs contain aliases/categories/evidence only: no addresses,
            # domains, local parts, or private display-name sentinels.
            combined = (
                result.stdout
                + result.stderr
                + state_path.read_text(encoding="utf-8")
                + markdown
            )
            for forbidden in (
                PRIVATE_SENTINEL,
                NAME_SENTINEL,
                LOCAL_SENTINEL,
                "boss@corp-synth.test",
                "corp-synth.test",
                "external-client.test",
                "vendor-synth.test",
                "gmail.com",
                "gov-synth.gov",
                "@",
            ):
                self.assertNotIn(forbidden, combined)

    def test_inference_ignores_display_names_and_local_parts(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp), addresses=[OWN_ADDRESS])
            aliases = synthetic_corpus(workspace)
            first = recipients_lib.infer_workspace(workspace, now=NOW)
            self.assertEqual(first["status"], "ok")
            first_state = json.loads(
                (workspace / "profile" / "recipients_state.json").read_text(encoding="utf-8")
            )
            # Rewrite display names/local parts to misleading category words.
            identity_path = workspace / "data" / "private" / "maps" / "identity_sources.json"
            identity = json.loads(identity_path.read_text(encoding="utf-8"))
            identity["display_names"] = ["manager boss", "friend client vendor official"]
            identity["local_parts"] = ["manager", "friend", "official", "vendor"]
            identity["my_names"] = ["Synthetic Owner"]
            identity_path.write_text(json.dumps(identity, ensure_ascii=False), encoding="utf-8")

            second = recipients_lib.infer_workspace(workspace, now=NOW)
            self.assertEqual(second["status"], "ok")
            second_state = json.loads(
                (workspace / "profile" / "recipients_state.json").read_text(encoding="utf-8")
            )
            self.assertEqual(first_state, second_state)
            by_alias = {entry["alias"]: entry for entry in second["aliases"]}
            self.assertEqual(by_alias[aliases["manager"]]["category"], "manager")
            self.assertEqual(by_alias[aliases["friend"]]["category"], "friend")

    def test_domain_type_changes_inference_for_the_same_tone(self):
        # Same formal style, four domain types -> different inferred categories.
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp), addresses=[OWN_ADDRESS])
            addresses = {
                "internal": "person@corp-synth.test",
                "corporate": "person@external-client.test",
                "government": "person@gov-synth.gov",
                "free": "person@gmail.com",
            }
            aliases = {name: alias_for(addr) for name, addr in addresses.items()}
            records = []
            for name, alias in aliases.items():
                for index in range(5):
                    records.append(
                        make_record(
                            f"em_{name}_{index}",
                            alias,
                            body=formal_body(),
                            greeting="Dear <PERSON_1>,",
                            signoff="Best regards,\n<ME>",
                        )
                    )
            write_jsonl(workspace / "data" / "safe" / "emails_redacted.jsonl", records)
            write_identity(workspace, addresses=list(addresses.values()))
            payload = recipients_lib.infer_workspace(workspace, now=NOW)
            self.assertEqual(payload["status"], "ok")
            by_alias = {entry["alias"]: entry for entry in payload["aliases"]}
            self.assertEqual(by_alias[aliases["internal"]]["category"], "manager")
            self.assertEqual(by_alias[aliases["corporate"]]["category"], "client")
            self.assertEqual(by_alias[aliases["government"]]["category"], "official")
            self.assertEqual(by_alias[aliases["free"]]["category"], "client")
            self.assertEqual(by_alias[aliases["free"]]["confidence"], "medium")
            for entry in by_alias.values():
                self.assertNotIn("@", json.dumps(entry, ensure_ascii=False))

        # Same formal style without any domain metadata: medium-certainty client
        # at 5 emails, unknown/thin below 5 emails (never a confident guess).
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp), addresses=[])
            alias5 = alias_for("someone@unmapped-synth.test")
            alias3 = alias_for("new@unmapped-synth.test")
            records = []
            for index in range(5):
                records.append(
                    make_record(
                        f"em_five_{index}",
                        alias5,
                        body=formal_body(),
                        greeting="Dear <PERSON_1>,",
                        signoff="Best regards,\n<ME>",
                    )
                )
            for index in range(3):
                records.append(
                    make_record(
                        f"em_three_{index}",
                        alias3,
                        body=formal_body(),
                        greeting="Dear <PERSON_1>,",
                        signoff="Best regards,\n<ME>",
                    )
                )
            write_jsonl(workspace / "data" / "safe" / "emails_redacted.jsonl", records)
            payload = recipients_lib.infer_workspace(workspace, now=NOW)
            by_alias = {entry["alias"]: entry for entry in payload["aliases"]}
            self.assertEqual(by_alias[alias5]["domainType"], "unknown")
            self.assertEqual(by_alias[alias5]["category"], "client")
            self.assertEqual(by_alias[alias5]["confidence"], "medium")
            self.assertEqual(by_alias[alias3]["category"], "unknown")
            self.assertEqual(by_alias[alias3]["status"], "thin")


class RenameConfirmAndIndexPersistenceTests(unittest.TestCase):
    def test_rename_confirm_assign_update_markdown_state_and_index_across_rebuilds(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp), addresses=[OWN_ADDRESS])
            write_sentinels(workspace)
            aliases = synthetic_corpus(workspace)
            infer_result = run_recipients(workspace, "--action", "infer")
            self.assertEqual(infer_result.returncode, 0, infer_result.stderr)

            # Build the index before renaming to exercise the direct update path.
            build = build_lib.build_index(
                workspace,
                embedder=models_lib.FakeEmbedder(),
                now=NOW,
            )
            self.assertEqual(build["status"], "ok")
            tags = index_categories(workspace)
            self.assertEqual(tags[aliases["manager"]], "manager")
            self.assertEqual(tags[aliases["friend"]], "friend")

            # Rename category manager -> boss; state, Markdown, and index tags update.
            rename = run_recipients(
                workspace, "--action", "rename", "--from", "manager", "--to", "boss"
            )
            self.assertEqual(rename.returncode, 0, rename.stderr)
            payload = parse_json_output(rename)
            self.assertEqual(payload["status"], "ok")
            self.assertEqual(payload["action"], "rename")
            self.assertGreaterEqual(payload["indexUpdated"], 1)
            state = json.loads(
                (workspace / "profile" / "recipients_state.json").read_text(encoding="utf-8")
            )
            self.assertEqual(state["categoryMap"]["manager"], "boss")
            self.assertEqual(state["aliases"][aliases["manager"]]["category"], "boss")
            markdown = (workspace / "profile" / "recipients.md").read_text(encoding="utf-8")
            self.assertIn("## boss", markdown)
            self.assertNotIn("## manager", markdown)
            self.assertEqual(index_categories(workspace)[aliases["manager"]], "boss")

            # Rebuild the index: canonical category tags survive rebuilds.
            rebuild = build_lib.build_index(
                workspace,
                embedder=models_lib.FakeEmbedder(),
                now=NOW,
            )
            self.assertEqual(rebuild["status"], "ok")
            self.assertEqual(index_categories(workspace)[aliases["manager"]], "boss")
            self.assertEqual(index_categories(workspace)[aliases["colleague"]], "colleague")

            # Confirm the renamed category persistently.
            confirm = run_recipients(workspace, "--action", "confirm", "--category", "boss")
            self.assertEqual(confirm.returncode, 0, confirm.stderr)
            confirmed = parse_json_output(confirm)
            boss_alias = next(
                entry for entry in confirmed["aliases"] if entry["alias"] == aliases["manager"]
            )
            self.assertTrue(boss_alias["confirmed"])
            self.assertEqual(boss_alias["source"], "confirmed")
            state = json.loads(
                (workspace / "profile" / "recipients_state.json").read_text(encoding="utf-8")
            )
            self.assertTrue(state["aliases"][aliases["manager"]]["confirmed"])

            # Adjust one alias's category via the selector/assign action.
            assign = run_recipients(
                workspace,
                "--action",
                "assign",
                "--alias",
                aliases["colleague"],
                "--category",
                "client",
            )
            self.assertEqual(assign.returncode, 0, assign.stderr)
            payload = parse_json_output(assign)
            colleague = next(
                entry for entry in payload["aliases"] if entry["alias"] == aliases["colleague"]
            )
            self.assertEqual(colleague["category"], "client")
            self.assertTrue(colleague["confirmed"])
            self.assertEqual(colleague["source"], "user")
            self.assertEqual(index_categories(workspace)[aliases["colleague"]], "client")
            markdown = (workspace / "profile" / "recipients.md").read_text(encoding="utf-8")
            self.assertIn(f"{aliases['colleague']}", markdown)
            confirm_index = markdown.index("## client")
            self.assertGreater(markdown.index(aliases["colleague"]), confirm_index)

            # Re-inference preserves the rename mapping and user assignment; it
            # does not overwrite user/confirmed categories.
            reinfer = run_recipients(workspace, "--action", "infer")
            self.assertEqual(reinfer.returncode, 0, reinfer.stderr)
            payload = parse_json_output(reinfer)
            by_alias = {entry["alias"]: entry for entry in payload["aliases"]}
            self.assertEqual(by_alias[aliases["manager"]]["category"], "boss")
            self.assertTrue(by_alias[aliases["manager"]]["confirmed"])
            self.assertEqual(by_alias[aliases["colleague"]]["category"], "client")
            self.assertEqual(by_alias[aliases["colleague"]]["source"], "user")
            self.assertEqual(index_categories(workspace)[aliases["manager"]], "boss")
            self.assertEqual(index_categories(workspace)[aliases["colleague"]], "client")
            combined = rename.stdout + assign.stdout + reinfer.stdout
            for forbidden in (PRIVATE_SENTINEL, NAME_SENTINEL, LOCAL_SENTINEL, "@"):
                self.assertNotIn(forbidden, combined)
            for rel in ("profile/recipients_state.json", "profile/recipients.md"):
                text = (workspace / rel).read_text(encoding="utf-8")
                for forbidden in (PRIVATE_SENTINEL, NAME_SENTINEL, LOCAL_SENTINEL, "@"):
                    self.assertNotIn(forbidden, text)

    def test_category_validation_and_error_states_are_safe(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp), addresses=[OWN_ADDRESS])
            aliases = synthetic_corpus(workspace)
            # Actions before inference fail with state_missing.
            missing_state = run_recipients(workspace, "--action", "confirm", "--category", "manager")
            self.assertEqual(missing_state.returncode, 1)
            self.assertEqual(parse_json_output(missing_state)["code"], "state_missing")

            self.assertEqual(run_recipients(workspace).returncode, 0)
            for bad in ("", "   ", "../escape", "a/b", "unknown", "x" * 50, "!!!"):
                result = run_recipients(
                    workspace, "--action", "rename", "--from", "manager", "--to", bad
                )
                self.assertEqual(result.returncode, 1, bad)
                self.assertEqual(parse_json_output(result)["code"], "invalid_category", bad)
            unknown_cat = run_recipients(
                workspace, "--action", "rename", "--from", "nope", "--to", "boss"
            )
            self.assertEqual(parse_json_output(unknown_cat)["code"], "unknown_category")
            existing = run_recipients(
                workspace, "--action", "rename", "--from", "manager", "--to", "friend"
            )
            self.assertEqual(parse_json_output(existing)["code"], "category_exists")
            unknown_alias = run_recipients(
                workspace,
                "--action",
                "assign",
                "--alias",
                "rcpt_missing",
                "--category",
                "friend",
            )
            self.assertEqual(parse_json_output(unknown_alias)["code"], "unknown_alias")
            bad_alias_category = run_recipients(
                workspace,
                "--action",
                "assign",
                "--alias",
                aliases["manager"],
                "--category",
                "../bad",
            )
            self.assertEqual(parse_json_output(bad_alias_category)["code"], "invalid_category")
            # Renaming the reserved unknown category is rejected.
            unknown_rename = run_recipients(
                workspace, "--action", "rename", "--from", "unknown", "--to", "unsure"
            )
            self.assertEqual(parse_json_output(unknown_rename)["code"], "invalid_category")

            missing_workspace = run_script(
                "recipients.py",
                "--workspace",
                str(Path(tmp) / "missing"),
                "--now",
                NOW,
            )
            self.assertEqual(missing_workspace.returncode, 1)
            self.assertEqual(parse_json_output(missing_workspace)["code"], "workspace_missing")

            bad_arg = run_script("recipients.py", "--bogus-flag", PRIVATE_SENTINEL)
            self.assertNotEqual(bad_arg.returncode, 0)
            self.assertEqual(bad_arg.stdout, "")
            self.assertNotIn(PRIVATE_SENTINEL, bad_arg.stderr)
            self.assertRegex(
                bad_arg.stderr.strip(), r"^ValueError at [^:\r\n]+:\d+$"
            )

        # No email dataset -> no_emails; no recipients in dataset -> no_recipients.
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp))
            empty = run_recipients(workspace)
            self.assertEqual(empty.returncode, 1)
            self.assertEqual(parse_json_output(empty)["code"], "no_emails")
            write_jsonl(
                workspace / "data" / "safe" / "emails_redacted.jsonl",
                [make_record("em_1", "", body="x", greeting="", signoff="")],
            )
            no_alias = run_recipients(workspace)
            self.assertEqual(no_alias.returncode, 1)
            self.assertEqual(parse_json_output(no_alias)["code"], "no_recipients")


class PeopleNotesTests(unittest.TestCase):
    def test_people_notes_resolve_locally_and_emit_aliases_notes_only(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp), addresses=[OWN_ADDRESS])
            write_sentinels(workspace)
            en_address = "synthetic.contact@corp-synth.test"
            ar_address = "synthetic.friend@gmail.com"
            thin_address = "synthetic.new@corp-synth.test"
            en_alias = alias_for(en_address)
            ar_alias = alias_for(ar_address)
            thin_alias = alias_for(thin_address)
            records = []
            for index in range(4):
                records.append(
                    make_record(
                        f"em_en_{index}",
                        en_alias,
                        body=formal_body(),
                        greeting="Dear <PERSON_1>,",
                        signoff="Best regards,\n<ME>",
                        language="en",
                    )
                )
            for index in range(3):
                records.append(
                    make_record(
                        f"em_ar_{index}",
                        ar_alias,
                        body="مرحبا كيف حالك اليوم؟ شكرا على التوضيح",
                        greeting="مرحبا <PERSON_1>،",
                        signoff="شكرا،\n<ME>",
                        language="ar",
                    )
                )
            records.append(
                make_record(
                    "em_thin_0",
                    thin_alias,
                    body=formal_body(),
                    greeting="Dear <PERSON_1>,",
                    signoff="Best regards,\n<ME>",
                )
            )
            # A sentinel name inside a greeting must be scrubbed locally.
            records.append(
                make_record(
                    "em_scrub_0",
                    thin_alias,
                    body=formal_body(),
                    greeting=f"Dear {NAME_SENTINEL},",
                    signoff="Best regards,\n<ME>",
                )
            )
            write_jsonl(workspace / "data" / "safe" / "emails_redacted.jsonl", records)
            write_identity(
                workspace,
                addresses=[en_address, ar_address, thin_address],
                display_names=[NAME_SENTINEL, "Synthetic Contact"],
                local_parts=["synthetic", LOCAL_SENTINEL],
                names_txt=[PRIVATE_SENTINEL, NAME_SENTINEL, LOCAL_SENTINEL],
            )

            # Local resolution works in-process (and stays local).
            identity, forbidden = people_lib.resolve_local_identities(workspace)
            self.assertIn(en_alias, identity)
            self.assertEqual(identity[en_alias]["address"], en_address)
            self.assertEqual(identity[en_alias].get("displayName"), "Synthetic Contact")
            self.assertIn(NAME_SENTINEL, forbidden)

            result = run_people(workspace)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(result.stderr, "")
            payload = parse_json_output(result)
            self.assertEqual(payload["status"], "ok")
            self.assertEqual(payload["count"], 3)
            people = payload["people"]
            self.assertEqual(set(people.keys()), {en_alias, ar_alias, thin_alias})

            en_notes = people[en_alias]
            self.assertEqual(en_notes["language"], "en")
            self.assertEqual(en_notes["register"], "formal")
            self.assertEqual(en_notes["greetingPattern"], "Dear <PERSON>,")
            self.assertEqual(en_notes["signoffPattern"], "Best regards, <ME>")
            self.assertEqual(en_notes["status"], "ok")
            self.assertTrue(en_notes["identityResolved"])
            self.assertTrue(any("Resolved locally" in note for note in en_notes["notes"]))

            ar_notes = people[ar_alias]
            self.assertEqual(ar_notes["language"], "ar")
            self.assertEqual(ar_notes["greetingPattern"], "مرحبا <PERSON>،")
            self.assertEqual(ar_notes["signoffPattern"], "شكرا، <ME>")

            # Thin alias greeting contained a sentinel name -> scrubbed fallback.
            thin_notes = people[thin_alias]
            self.assertEqual(thin_notes["status"], "thin")
            self.assertTrue(
                thin_notes["greetingPattern"] in ("Dear <PERSON>,", "custom greeting (redacted)")
            )
            self.assertNotIn(NAME_SENTINEL, json.dumps(thin_notes, ensure_ascii=False))

            people_path = workspace / "profile" / "people.json"
            self.assertTrue(people_path.is_file())
            file_text = people_path.read_text(encoding="utf-8")
            self.assertEqual(json.loads(file_text)["count"], 3)
            combined = result.stdout + result.stderr + file_text
            for forbidden_value in (
                PRIVATE_SENTINEL,
                NAME_SENTINEL,
                LOCAL_SENTINEL,
                en_address,
                ar_address,
                thin_address,
                "corp-synth.test",
                "gmail.com",
                "Synthetic Contact",
                "Synthetic Owner",
            ):
                self.assertNotIn(forbidden_value, combined)

    def test_people_no_data_and_missing_workspace_are_graceful(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp))
            result = run_people(workspace)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(result.stderr, "")
            payload = parse_json_output(result)
            self.assertEqual(payload["status"], "ok")
            self.assertEqual(payload["count"], 0)
            self.assertTrue(payload["noData"])
            self.assertEqual(payload["people"], {})
            saved = json.loads(
                (workspace / "profile" / "people.json").read_text(encoding="utf-8")
            )
            self.assertEqual(saved["count"], 0)
            self.assertTrue(saved["noData"])

            missing = run_script(
                "people.py", "--workspace", str(Path(tmp) / "missing"), "--now", NOW
            )
            self.assertEqual(missing.returncode, 1)
            self.assertEqual(parse_json_output(missing)["code"], "workspace_missing")

            bad_arg = run_script("people.py", "--bogus", PRIVATE_SENTINEL)
            self.assertNotEqual(bad_arg.returncode, 0)
            self.assertNotIn(PRIVATE_SENTINEL, bad_arg.stdout + bad_arg.stderr)
            self.assertRegex(bad_arg.stderr.strip(), r"^ValueError at [^:\r\n]+:\d+$")


if __name__ == "__main__":
    unittest.main()
