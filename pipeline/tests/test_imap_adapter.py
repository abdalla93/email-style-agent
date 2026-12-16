"""Synthetic tests for the read-only IMAP Network Source Adapter.

All transports here are deterministic fakes (or monkeypatched stdlib classes);
no socket, DNS lookup, live account, or real mailbox is ever touched.
"""

from __future__ import annotations

import imaplib
import json
import os
import socket
import ssl
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

PIPELINE_ROOT = Path(__file__).resolve().parent.parent
SCRIPTS_DIR = PIPELINE_ROOT / "scripts"
ADAPTER_SCRIPT = SCRIPTS_DIR / "imap_adapter.py"

if str(SCRIPTS_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPTS_DIR))

import imap_adapter  # noqa: E402

DEFAULT_ADDRESSES = ["mira@example.com", "mira.ar@example.org"]
SECRET_PASSWORD = "synthetic-app-password-123"
USERNAME = "mira@example.com"
FOLDERS = [
    {
        "name": "Sent",
        "flags": [],
        "messages": [
            {"from": "Mira Hanna <mira@example.com>", "raw": "From: Mira Hanna <mira@example.com>\r\nSubject: Named only\r\n\r\nNamed-only message.\r\n"}
        ],
    },
    {
        "name": "إرسال",
        "flags": ["\\Sent", "\\HasNoChildren"],
        "messages": [
            {
                "from": "Mira Hanna <mira@example.com>",
                "raw": "From: Mira Hanna <mira@example.com>\r\nTo: friend@example.net\r\nSubject: مرحبا\r\n\r\nرسالة عربية\r\n",
            },
            {"from": "Friend <friend@example.net>", "raw": "From: Friend <friend@example.net>\r\nSubject: Foreign\r\n\r\nNot mine.\r\n"},
        ],
    },
    {
        "name": "Sent Items",
        "flags": ["\\Sent"],
        "messages": [
            {
                "from": "Mira <mira.ar@example.org>",
                "raw": "From: Mira <mira.ar@example.org>\r\nSubject: Second account\r\n\r\nBody two.\r\n",
            },
            {"from": "Not Mira <friend@example.net>", "raw": "From: Not Mira <friend@example.net>\r\n\r\n"},
        ],
    },
]

FORBIDDEN_COMMAND_PREFIXES = ("STORE", "EXPUNGE", "APPEND", "COPY", "MOVE", "SELECT")


def make_workspace(root: Path, addresses: list[str] | None = None) -> Path:
    workspace = root / "Workspace"
    (workspace / "profile").mkdir(parents=True, exist_ok=True)
    (workspace / "data" / "private" / "eml").mkdir(parents=True, exist_ok=True)
    (workspace / "data" / "safe").mkdir(parents=True, exist_ok=True)
    state = {
        "stage": "complete",
        "status": "completed",
        "timestamp": "2026-12-16T09:00:00Z",
        "workspacePath": str(workspace),
        "displayNames": {"latin": "Mira Hanna", "arabic": "ميرا حنا"},
        "addresses": DEFAULT_ADDRESSES if addresses is None else addresses,
        "syncOverride": False,
        "syncRoot": None,
    }
    (workspace / "profile" / "setup_state.json").write_text(
        json.dumps(state), encoding="utf-8"
    )
    return workspace


def request_payload(**overrides) -> dict:
    payload = {
        "host": "imap.gmail.com",
        "port": 993,
        "security": "tls",
        "username": USERNAME,
        "password": SECRET_PASSWORD,
    }
    payload.update(overrides)
    return payload


def scenario(**overrides) -> dict:
    payload = {
        "expected": {
            "host": "imap.gmail.com",
            "port": 993,
            "security": "tls",
            "username": USERNAME,
            "password": SECRET_PASSWORD,
        },
        "folders": FOLDERS,
    }
    payload.update(overrides)
    return payload


def assert_read_only_commands(test: unittest.TestCase, commands: list[str]) -> None:
    test.assertIn("LOGIN", commands)
    test.assertIn("LIST", commands)
    test.assertIn("LOGOUT", commands)
    for command in commands:
        upper = command.upper()
        for prefix in FORBIDDEN_COMMAND_PREFIXES:
            test.assertFalse(
                upper == prefix or upper.startswith(prefix + " "),
                f"mutating or non-read-only command issued: {command}",
            )
        if upper.startswith("FETCH"):
            test.assertIn("BODY.PEEK", command)
    test.assertTrue(any(command.startswith("EXAMINE") for command in commands))
    test.assertNotIn(SECRET_PASSWORD, "\n".join(commands))


def no_network():
    return (
        mock.patch("socket.socket", side_effect=AssertionError("socket opened")),
        mock.patch("socket.getaddrinfo", side_effect=AssertionError("DNS lookup")),
    )


class ListParsingTests(unittest.TestCase):
    def test_parses_special_use_flags_and_mailbox_names(self):
        self.assertEqual(
            imap_adapter.parse_list_response(
                '(\\HasNoChildren \\Sent) "/" "Sent Items"'
            ),
            ("Sent Items", ["\\HasNoChildren", "\\Sent"]),
        )
        self.assertEqual(
            imap_adapter.parse_list_response('(\\sent) "." INBOX.Sent'),
            ("INBOX.Sent", ["\\sent"]),
        )
        self.assertEqual(
            imap_adapter.parse_list_response(
                '(\\Sent) "/" "Quoted \\"Sent\\" Folder"'
            ),
            ('Quoted "Sent" Folder', ["\\Sent"]),
        )
        self.assertIsNone(imap_adapter.parse_list_response("not a list response"))
        self.assertIsNone(imap_adapter.parse_list_response('(\\Sent) "/" ""'))


class PreviewTests(unittest.TestCase):
    def test_preview_discovers_only_sent_special_use_folders_with_counts(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp))
            transport = imap_adapter.ScriptedImapTransport(scenario())
            socket_patch, dns_patch = no_network()
            with socket_patch, dns_patch:
                payload = imap_adapter.preview_imap(
                    workspace, request_payload(), transport
                )
            self.assertEqual(payload["status"], "ok")
            self.assertEqual(payload["pstFileName"], "IMAP (read-only)")
            self.assertEqual(payload["configuredAddressCount"], 2)
            self.assertEqual(payload["candidateFolderCount"], 2)
            self.assertEqual(payload["candidateMessageCount"], 2)
            folders = {item["folder"]: item for item in payload["folders"]}
            self.assertNotIn("Sent", folders)
            self.assertEqual(
                folders["إرسال"],
                {
                    "folder": "إرسال",
                    "totalMessages": 2,
                    "fromMatchMessages": 1,
                    "candidate": True,
                },
            )
            self.assertEqual(
                folders["Sent Items"],
                {
                    "folder": "Sent Items",
                    "totalMessages": 2,
                    "fromMatchMessages": 1,
                    "candidate": True,
                },
            )
            assert_read_only_commands(self, transport.commands)
            self.assertIn(
                "FETCH 1,2 (BODY.PEEK[HEADER.FIELDS (FROM)])",
                transport.commands,
            )
            rendered = json.dumps(payload, ensure_ascii=False)
            for secret in [
                SECRET_PASSWORD,
                USERNAME,
                "imap.gmail.com",
                "Friend <friend@example.net>",
                "رسالة عربية",
            ]:
                self.assertNotIn(secret, rendered)
            self.assertFalse(list((workspace / "data" / "private" / "eml").iterdir()))

    def test_preview_without_sent_flag_errors_even_if_folder_named_sent(self):
        only_named_sent = [
            {
                "name": "Sent",
                "flags": ["\\HasNoChildren"],
                "messages": [
                    {"from": USERNAME, "raw": "From: mira@example.com\r\n\r\nHi\r\n"}
                ],
            }
        ]
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp))
            transport = imap_adapter.ScriptedImapTransport(
                scenario(folders=only_named_sent)
            )
            with self.assertRaises(imap_adapter.AdapterDomainError) as caught:
                imap_adapter.preview_imap(workspace, request_payload(), transport)
            self.assertEqual(caught.exception.code, "no_sent_candidates")
            self.assertEqual(transport.commands[-1], "LOGOUT")

    def test_preview_validates_settings_and_workspace_setup(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            workspace = make_workspace(root)
            transport = imap_adapter.ScriptedImapTransport(scenario())
            for payload, code in [
                (request_payload(password=""), "missing_credentials"),
                (request_payload(host=""), "invalid_settings"),
                (request_payload(port=0), "invalid_settings"),
                (request_payload(port="70000"), "invalid_settings"),
                (request_payload(security="ssl"), "invalid_settings"),
                (request_payload(username="  "), "invalid_settings"),
            ]:
                with self.assertRaises(imap_adapter.AdapterDomainError) as caught:
                    imap_adapter.preview_imap(workspace, payload, transport)
                self.assertEqual(caught.exception.code, code)
            self.assertEqual(transport.commands, [])

            for address_list, code in [([], "no_configured_addresses")]:
                workspace2 = make_workspace(root / "empty-address", addresses=address_list)
                with self.assertRaises(imap_adapter.AdapterDomainError) as caught:
                    imap_adapter.preview_imap(
                        workspace2, request_payload(), imap_adapter.ScriptedImapTransport(scenario())
                    )
                self.assertEqual(caught.exception.code, code)

            missing = root / "bare"
            missing.mkdir()
            with self.assertRaises(imap_adapter.AdapterDomainError) as caught:
                imap_adapter.preview_imap(
                    missing, request_payload(), imap_adapter.ScriptedImapTransport(scenario())
                )
            self.assertEqual(caught.exception.code, "setup_missing")

    def test_preview_accepts_each_listed_preset_connection(self):
        presets = [
            ("imap.gmail.com", 993),
            ("imap.mail.me.com", 993),
            ("imap.mail.yahoo.com", 993),
            ("imap.zoho.com", 993),
            ("imap.fastmail.com", 993),
        ]
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp))
            for host, port in presets:
                transport = imap_adapter.ScriptedImapTransport(
                    scenario(
                        expected={
                            "host": host,
                            "port": port,
                            "security": "tls",
                            "username": USERNAME,
                            "password": SECRET_PASSWORD,
                        }
                    )
                )
                payload = imap_adapter.preview_imap(
                    workspace,
                    request_payload(host=host, port=port, security="tls"),
                    transport,
                )
                self.assertEqual(payload["status"], "ok")
                assert_read_only_commands(self, transport.commands)

    def test_preview_accepts_custom_starttls_settings(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp))
            custom_scenario = scenario(
                expected={
                    "host": "mail.internal.example",
                    "port": 143,
                    "security": "starttls",
                    "username": USERNAME,
                    "password": SECRET_PASSWORD,
                }
            )
            transport = imap_adapter.ScriptedImapTransport(custom_scenario)
            payload = imap_adapter.preview_imap(
                workspace,
                request_payload(
                    host="mail.internal.example", port=143, security="starttls"
                ),
                transport,
            )
            self.assertEqual(payload["status"], "ok")
            assert_read_only_commands(self, transport.commands)

    def test_preview_maps_transport_failures_to_safe_codes_and_logs_out(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp))
            for stage, code in [
                ("connect", "network_failed"),
                ("connect", "tls_failed"),
                ("connect", "network_timeout"),
                ("login", "auth_failed"),
                ("login", "imap_access_disabled"),
                ("list", "network_failed"),
            ]:
                transport = imap_adapter.ScriptedImapTransport(
                    scenario(errors={stage: code})
                )
                with self.assertRaises(imap_adapter.AdapterDomainError) as caught:
                    imap_adapter.preview_imap(
                        workspace, request_payload(), transport
                    )
                self.assertEqual(caught.exception.code, code)
                self.assertNotIn(SECRET_PASSWORD, str(caught.exception))
                if stage != "connect":
                    self.assertEqual(transport.commands[-1], "LOGOUT")
            # Wrong password against the scripted expectation is auth_failed.
            transport = imap_adapter.ScriptedImapTransport(scenario())
            with self.assertRaises(imap_adapter.AdapterDomainError) as caught:
                imap_adapter.preview_imap(
                    workspace, request_payload(password="wrong-password"), transport
                )
            self.assertEqual(caught.exception.code, "auth_failed")
            self.assertEqual(transport.commands[-1], "LOGOUT")


class ImportTests(unittest.TestCase):
    def _sample_messages(self):
        return {
            "folders": [
                {
                    "name": "Sent",
                    "flags": [],
                    "messages": [
                        {
                            "from": USERNAME,
                            "raw": "From: mira@example.com\r\nSubject: Unflagged\r\n\r\nShould not import.\r\n",
                        }
                    ],
                },
                {
                    "name": "Sent Items",
                    "flags": ["\\Sent"],
                    "messages": [
                        {
                            "from": "Mira Hanna <mira@example.com>",
                            "raw": "From: Mira Hanna <mira@example.com>\r\nTo: friend@example.net\r\nSubject: مرحبا\r\nMessage-ID: <one@example.com>\r\nContent-Type: text/plain; charset=utf-8\r\n\r\nرسالة اختبار مع مرفق\r\n",
                        },
                        {
                            "from": "Friend <friend@example.net>",
                            "raw": "From: Friend <friend@example.net>\r\nSubject: Foreign\r\n\r\nNot mine.\r\n",
                        },
                        {
                            "from": USERNAME,
                            "raw": "From: mira@example.com\r\nSubject: No body\r\n\r\n",
                        },
                        {
                            "from": USERNAME,
                            "raw": "",
                            "fetchError": True,
                        },
                        {
                            "from": USERNAME,
                            "raw": "From: mira@example.com\r\nSubject: Empty body\r\n\r\n",
                        },
                    ],
                },
                {
                    "name": "Archive Sent",
                    "flags": ["\\Sent"],
                    "messages": [
                        {
                            "from": USERNAME,
                            "raw": "From: mira@example.com\r\nSubject: Second flagged\r\n\r\nSecond flagged body.\r\n",
                        }
                    ],
                },
            ]
        }

    def test_import_writes_only_confirmed_readonly_messages_to_output_dir(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            workspace = make_workspace(root)
            output_dir = root / "staging"
            transport = imap_adapter.ScriptedImapTransport(
                scenario(**self._sample_messages())
            )
            socket_patch, dns_patch = no_network()
            with socket_patch, dns_patch:
                payload = imap_adapter.import_imap(
                    workspace,
                    request_payload(),
                    "src_imap_0001",
                    ["Sent Items"],
                    output_dir,
                    transport,
                )
            self.assertEqual(payload["status"], "ok")
            self.assertEqual(payload["sourceId"], "src_imap_0001")
            self.assertEqual(payload["imported"], 1)
            self.assertEqual(payload["skipped"], 1)
            self.assertEqual(payload["dropped"], 3)
            self.assertEqual(payload["skipReasons"], {"from_mismatch": 1})
            self.assertEqual(
                payload["dropReasons"],
                {"message_unreadable": 1, "no_body": 2},
            )
            self.assertEqual(payload["folders"], ["Sent Items"])
            self.assertEqual(
                payload["emlDirectory"], "data/private/eml/src_imap_0001"
            )
            self.assertEqual(
                payload["manifestPath"],
                "data/private/eml/src_imap_0001/import_manifest.jsonl",
            )
            eml_files = sorted(path.name for path in output_dir.glob("*.eml"))
            self.assertEqual(eml_files, ["msg-0001.eml"])
            raw_expected = self._sample_messages()["folders"][1]["messages"][0][
                "raw"
            ].encode("utf-8")
            self.assertEqual((output_dir / "msg-0001.eml").read_bytes(), raw_expected)
            manifest_lines = [
                json.loads(line)
                for line in (output_dir / "import_manifest.jsonl")
                .read_text(encoding="utf-8")
                .splitlines()
                if line.strip()
            ]
            self.assertEqual(len(manifest_lines), 5)
            self.assertTrue(
                all(row["source_id"] == "src_imap_0001" for row in manifest_lines)
            )
            self.assertTrue(
                all(row["folder"] == "Sent Items" for row in manifest_lines)
            )
            imported_rows = [
                row for row in manifest_lines if row["status"] == "imported"
            ]
            self.assertEqual(len(imported_rows), 1)
            self.assertEqual(imported_rows[0]["eml_file"], "msg-0001.eml")
            self.assertIsNone(imported_rows[0]["reason"])
            self.assertEqual(
                sorted((row["status"], row["reason"]) for row in manifest_lines if row["status"] != "imported"),
                [
                    ("dropped", "message_unreadable"),
                    ("dropped", "no_body"),
                    ("dropped", "no_body"),
                    ("skipped", "from_mismatch"),
                ],
            )
            assert_read_only_commands(self, transport.commands)
            self.assertIn('EXAMINE "Sent Items"', transport.commands)
            self.assertNotIn('EXAMINE "Sent"', transport.commands)
            self.assertNotIn('EXAMINE "Archive Sent"', transport.commands)
            self.assertIn("FETCH 1,2,3,4,5 (BODY.PEEK[HEADER.FIELDS (FROM)])", transport.commands)
            self.assertIn("FETCH 1,3,4,5 (BODY.PEEK[])", transport.commands)
            combined = json.dumps(payload, ensure_ascii=False) + json.dumps(
                manifest_lines, ensure_ascii=False
            )
            for secret in [
                SECRET_PASSWORD,
                USERNAME,
                "friend@example.net",
                "رسالة اختبار مع مرفق",
                "Not mine.",
            ]:
                self.assertNotIn(secret, combined)
            self.assertFalse(
                (workspace / "data" / "private" / "eml" / "src_imap_0001").exists()
            )

    def test_import_rejects_missing_nonselected_and_non_sent_folders_without_writing(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            workspace = make_workspace(root)
            for selected, code in [
                ([], "no_folders_selected"),
                (["Sent"], "not_sent_folder"),
                (["Missing Folder"], "unknown_folder"),
            ]:
                output_dir = root / f"staging-{code}"
                transport = imap_adapter.ScriptedImapTransport(
                    scenario(**self._sample_messages())
                )
                with self.assertRaises(imap_adapter.AdapterDomainError) as caught:
                    imap_adapter.import_imap(
                        workspace,
                        request_payload(),
                        "src_imap_0001",
                        selected,
                        output_dir,
                        transport,
                    )
                self.assertEqual(caught.exception.code, code)
                self.assertEqual(list(output_dir.glob("*.eml")), [])
                self.assertFalse((output_dir / "import_manifest.jsonl").exists())
                if transport.commands:
                    self.assertEqual(transport.commands[-1], "LOGOUT")

            transport = imap_adapter.ScriptedImapTransport(
                scenario(**self._sample_messages())
            )
            with self.assertRaises(imap_adapter.AdapterDomainError) as caught:
                imap_adapter.import_imap(
                    workspace,
                    request_payload(),
                    "../escape",
                    ["Sent Items"],
                    root / "staging-id",
                    transport,
                )
            self.assertEqual(caught.exception.code, "invalid_source_id")
            self.assertEqual(transport.commands, [])

    def test_import_transport_errors_leave_staging_empty(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            workspace = make_workspace(root)
            base = self._sample_messages()
            for stage, code in [
                ("connect", "network_failed"),
                ("login", "auth_failed"),
                ("login", "imap_access_disabled"),
                ("list", "network_failed"),
                ("examine", "network_timeout"),
                ("fetchHeaders", "network_failed"),
                ("fetch", "auth_failed"),
            ]:
                output_dir = root / f"staging-{stage}-{code}"
                transport = imap_adapter.ScriptedImapTransport(
                    scenario(errors={stage: code}, **base)
                )
                with self.assertRaises(imap_adapter.AdapterDomainError) as caught:
                    imap_adapter.import_imap(
                        workspace,
                        request_payload(),
                        "src_imap_0001",
                        ["Sent Items"],
                        output_dir,
                        transport,
                    )
                self.assertEqual(caught.exception.code, code)
                self.assertEqual(list(output_dir.glob("*.eml")), [])
                self.assertFalse((output_dir / "import_manifest.jsonl").exists())

    def test_multiple_selected_folders_number_messages_and_drop_manifest_rows(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            workspace = make_workspace(root)
            output_dir = root / "staging"
            transport = imap_adapter.ScriptedImapTransport(
                scenario(**self._sample_messages())
            )
            payload = imap_adapter.import_imap(
                workspace,
                request_payload(),
                "src_imap_0002",
                ["Sent Items", "Archive Sent"],
                output_dir,
                transport,
            )
            self.assertEqual(payload["imported"], 2)
            self.assertEqual(payload["folders"], ["Sent Items", "Archive Sent"])
            self.assertEqual(
                sorted(path.name for path in output_dir.glob("*.eml")),
                ["msg-0001.eml", "msg-0002.eml"],
            )
            self.assertIn('EXAMINE "Archive Sent"', transport.commands)


class CliTests(unittest.TestCase):
    def _env(self) -> dict[str, str]:
        env = os.environ.copy()
        env["PYTHONUTF8"] = "1"
        env["PYTHONIOENCODING"] = "utf-8"
        return env

    def test_cli_preview_reads_request_from_stdin_and_uses_scripted_transport(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            workspace = make_workspace(root)
            command_log = root / "commands.log"
            scenario_path = root / "scenario.json"
            scenario_path.write_text(
                json.dumps(scenario(commandLog=str(command_log))), encoding="utf-8"
            )
            result = subprocess.run(
                [
                    sys.executable,
                    str(ADAPTER_SCRIPT),
                    "preview",
                    "--workspace",
                    str(workspace),
                    "--fake-transport",
                    str(scenario_path),
                ],
                input=json.dumps(request_payload()),
                capture_output=True,
                text=True,
                encoding="utf-8",
                env=self._env(),
                timeout=60,
            )
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(result.stderr, "")
            lines = [line for line in result.stdout.splitlines() if line.strip()]
            self.assertEqual(len(lines), 1)
            payload = json.loads(lines[0])
            self.assertEqual(payload["status"], "ok")
            self.assertEqual(payload["candidateFolderCount"], 2)
            commands = command_log.read_text(encoding="utf-8").splitlines()
            assert_read_only_commands(self, commands)
            for secret in [SECRET_PASSWORD, USERNAME, "رسالة عربية"]:
                self.assertNotIn(secret, result.stdout + result.stderr)
                self.assertNotIn(secret, command_log.read_text(encoding="utf-8"))

    def test_cli_import_writes_staging_and_errors_are_safe_json(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            workspace = make_workspace(root)
            command_log = root / "commands.log"
            scenario_path = root / "scenario.json"
            scenario_path.write_text(
                json.dumps(
                    scenario(commandLog=str(command_log), **ImportTests()._sample_messages())
                ),
                encoding="utf-8",
            )
            output_dir = root / "staging"
            request = request_payload()
            request["folders"] = ["Sent Items"]
            result = subprocess.run(
                [
                    sys.executable,
                    str(ADAPTER_SCRIPT),
                    "import",
                    "--workspace",
                    str(workspace),
                    "--source-id",
                    "src_imap_0001",
                    "--output-dir",
                    str(output_dir),
                    "--fake-transport",
                    str(scenario_path),
                ],
                input=json.dumps(request),
                capture_output=True,
                text=True,
                encoding="utf-8",
                env=self._env(),
                timeout=60,
            )
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(result.stderr, "")
            payload = json.loads(result.stdout.strip())
            self.assertEqual(payload["imported"], 1)
            self.assertTrue((output_dir / "msg-0001.eml").is_file())
            self.assertTrue((output_dir / "import_manifest.jsonl").is_file())
            combined = result.stdout + result.stderr
            for secret in [SECRET_PASSWORD, USERNAME, "رسالة اختبار مع مرفق"]:
                self.assertNotIn(secret, combined)
            self.assertNotIn(SECRET_PASSWORD, command_log.read_text(encoding="utf-8"))

            bad_scenario = root / "bad-scenario.json"
            bad_scenario.write_text(
                json.dumps(scenario(errors={"login": "auth_failed"})), encoding="utf-8"
            )
            bad = subprocess.run(
                [
                    sys.executable,
                    str(ADAPTER_SCRIPT),
                    "preview",
                    "--workspace",
                    str(workspace),
                    "--fake-transport",
                    str(bad_scenario),
                ],
                input=json.dumps(request_payload()),
                capture_output=True,
                text=True,
                encoding="utf-8",
                env=self._env(),
                timeout=60,
            )
            self.assertEqual(bad.returncode, 1)
            self.assertEqual(bad.stderr, "")
            self.assertEqual(
                json.loads(bad.stdout.strip()),
                {"status": "error", "code": "auth_failed"},
            )
            self.assertNotIn(SECRET_PASSWORD, bad.stdout + bad.stderr)


class ProductionTransportTests(unittest.TestCase):
    class FakeConnection:
        def __init__(self, responses: dict):
            self.responses = responses
            self.calls: list[tuple] = []

        def login(self, username, password):
            self.calls.append(("login", username, password))
            if "login_error" in self.responses:
                raise self.responses["login_error"]
            return "OK", [b"Logged in"]

        def list(self):
            self.calls.append(("list",))
            return "OK", [
                b'(\\HasNoChildren \\Sent) "/" "Sent Items"',
                b'(\\HasNoChildren) "/" "Inbox"',
            ]

        def select(self, mailbox, readonly=False):
            self.calls.append(("select", mailbox, readonly))
            return "OK", [b"2"]

        def fetch(self, message_set, parts):
            self.calls.append(("fetch", message_set, parts))
            if "BODY.PEEK[]" in parts:
                return "OK", [
                    (b"1 (BODY[] {20}", b"From: mira@example.com"),
                ]
            return "OK", [
                (b"1 (BODY[HEADER.FIELDS (FROM)] {28}", b"From: Mira <mira@example.com>"),
                (b"2 (BODY[HEADER.FIELDS (FROM)] {30}", b"From: Friend <friend@example.net>"),
            ]

        def starttls(self, ssl_context=None):
            self.calls.append(("starttls", ssl_context))
            if "starttls_error" in self.responses:
                raise self.responses["starttls_error"]
            return self.responses.get("starttls_result", ("OK", [b"Begin TLS"]))

        def logout(self):
            self.calls.append(("logout",))
            return "BYE", [b"Logged out"]

        def shutdown(self):
            self.calls.append(("shutdown",))

    def test_production_transport_enforces_tls_verification_and_peek_examine(self):
        connection = self.FakeConnection({})
        with mock.patch.object(imaplib, "IMAP4_SSL", return_value=connection) as ssl_cls:
            transport = imap_adapter.ImaplibTransport()
            transport.open("imap.gmail.com", 993, "tls", 30.0)
            args, kwargs = ssl_cls.call_args
            self.assertEqual(args[:2], ("imap.gmail.com", 993))
            context = kwargs["ssl_context"]
            self.assertTrue(context.check_hostname)
            self.assertEqual(context.verify_mode, ssl.CERT_REQUIRED)
            self.assertEqual(kwargs["timeout"], 30.0)
            transport.login(USERNAME, SECRET_PASSWORD)
            folders = transport.list_folders()
            self.assertEqual(
                folders,
                [
                    ("Sent Items", ["\\HasNoChildren", "\\Sent"]),
                    ("Inbox", ["\\HasNoChildren"]),
                ],
            )
            self.assertEqual(transport.examine("Sent Items"), 2)
            self.assertIn(("select", "Sent Items", True), connection.calls)
            headers = transport.fetch_headers([1, 2])
            self.assertEqual(headers[1], b"From: Mira <mira@example.com>")
            raw = transport.fetch_full([1])
            self.assertEqual(raw[1], b"From: mira@example.com")
            fetch_calls = [call for call in connection.calls if call[0] == "fetch"]
            self.assertEqual(fetch_calls[0][2], "(BODY.PEEK[HEADER.FIELDS (FROM)])")
            self.assertEqual(fetch_calls[1][2], "(BODY.PEEK[])")
            transport.logout()
            self.assertIn(("logout",), connection.calls)
            for call in connection.calls:
                if call[0] in ("store", "expunge", "append", "copy", "move"):
                    self.fail(f"unexpected mutating call: {call}")

    def test_production_starttls_passes_verifying_context(self):
        connection = self.FakeConnection({})
        with mock.patch.object(imaplib, "IMAP4", return_value=connection) as plain_cls:
            transport = imap_adapter.ImaplibTransport()
            transport.open("mail.internal.example", 143, "starttls", 12.0)
            args, kwargs = plain_cls.call_args
            self.assertEqual(args[:2], ("mail.internal.example", 143))
            self.assertEqual(kwargs["timeout"], 12.0)
            starttls = [call for call in connection.calls if call[0] == "starttls"][0]
            context = starttls[1]
            self.assertTrue(context.check_hostname)
            self.assertEqual(context.verify_mode, ssl.CERT_REQUIRED)

    def test_production_starttls_failure_shuts_down_connection_without_leaking(self):
        for responses, expected_code in [
            ({"starttls_error": ssl.SSLError("handshake failed")}, "tls_failed"),
            ({"starttls_error": socket.timeout("timed out")}, "network_timeout"),
            ({"starttls_result": ("NO", [b"STARTTLS rejected"])}, "tls_failed"),
        ]:
            connection = self.FakeConnection(responses)
            with mock.patch.object(imaplib, "IMAP4", return_value=connection):
                transport = imap_adapter.ImaplibTransport()
                with self.assertRaises(imap_adapter.TransportError) as caught:
                    transport.open("mail.internal.example", 143, "starttls", 12.0)
                self.assertEqual(caught.exception.code, expected_code)
                self.assertIn(("shutdown",), connection.calls)
                self.assertNotIn(("logout",), connection.calls)
                self.assertIsNone(transport._connection)

    def test_production_transport_maps_errors_without_leaking_password(self):
        login_error = imaplib.IMAP4.error("Invalid credentials for user")
        connection = self.FakeConnection({"login_error": login_error})
        with mock.patch.object(imaplib, "IMAP4_SSL", return_value=connection):
            transport = imap_adapter.ImaplibTransport()
            transport.open("imap.gmail.com", 993, "tls", 30.0)
            with self.assertRaises(imap_adapter.TransportError) as caught:
                transport.login(USERNAME, SECRET_PASSWORD)
            self.assertEqual(caught.exception.code, "auth_failed")
            self.assertNotIn(SECRET_PASSWORD, str(caught.exception))

        disabled_error = imaplib.IMAP4.error(
            "[ALERT] IMAP access is disabled for your account. Enable IMAP in Gmail settings."
        )
        connection = self.FakeConnection({"login_error": disabled_error})
        with mock.patch.object(imaplib, "IMAP4_SSL", return_value=connection):
            transport = imap_adapter.ImaplibTransport()
            transport.open("imap.gmail.com", 993, "tls", 30.0)
            with self.assertRaises(imap_adapter.TransportError) as caught:
                transport.login(USERNAME, SECRET_PASSWORD)
            self.assertEqual(caught.exception.code, "imap_access_disabled")

        with mock.patch.object(
            imaplib,
            "IMAP4_SSL",
            side_effect=ssl.SSLCertVerificationError("certificate verify failed"),
        ):
            transport = imap_adapter.ImaplibTransport()
            with self.assertRaises(imap_adapter.TransportError) as caught:
                transport.open("imap.gmail.com", 993, "tls", 30.0)
            self.assertEqual(caught.exception.code, "tls_failed")

        with mock.patch.object(
            imaplib, "IMAP4_SSL", side_effect=socket.timeout("timed out")
        ):
            transport = imap_adapter.ImaplibTransport()
            with self.assertRaises(imap_adapter.TransportError) as caught:
                transport.open("imap.gmail.com", 993, "tls", 30.0)
            self.assertEqual(caught.exception.code, "network_timeout")


if __name__ == "__main__":
    unittest.main()
