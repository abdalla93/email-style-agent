"""Synthetic tests for the read-only Microsoft Graph Network Source Adapter.

All transports here are deterministic fakes (scripted JSON or monkeypatched
stdlib classes); no socket, DNS lookup, live account, or real mailbox is ever
touched. Tokens are synthetic strings and must never leak into errors, logs,
or preview/import results.
"""

from __future__ import annotations

import email
import json
import os
import socket
import ssl
import stat
import subprocess
import sys
import tempfile
import unittest
import urllib.error
import urllib.request
from pathlib import Path
from unittest import mock

PIPELINE_ROOT = Path(__file__).resolve().parent.parent
SCRIPTS_DIR = PIPELINE_ROOT / "scripts"
ADAPTER_SCRIPT = SCRIPTS_DIR / "graph_adapter.py"

if str(SCRIPTS_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPTS_DIR))

import graph_adapter  # noqa: E402

DEFAULT_ADDRESSES = ["mira@example.com", "mira.ar@example.org"]
CLIENT_ID = "11111111-2222-3333-4444-555555555555"
DEVICE_CODE = "synthetic-device-code-secret-7f2a"
ACCESS_TOKEN = "synthetic-graph-access-token-9a1b"
REFRESH_TOKEN = "synthetic-graph-refresh-token-4c7d"
NEW_ACCESS_TOKEN = "synthetic-refreshed-access-token-2e5f"
NEW_REFRESH_TOKEN = "synthetic-rotated-refresh-token-8b3c"
ACCOUNT = "mira@example.com"
USER_CODE = "ABCD-EFGH"
VERIFICATION_URI = "https://microsoft.com/devicelogin"

RAW_ONE = (
    "From: Mira Hanna <mira@example.com>\r\n"
    "To: Friend One <friend@example.net>\r\n"
    "Subject: Synthetic Graph sent one\r\n"
    "Message-ID: <graph-one@example.com>\r\n"
    "Date: Wed, 16 Dec 2026 09:00:00 +0000\r\n"
    "Content-Type: text/plain; charset=utf-8\r\n"
    "\r\n"
    "رسالة اختبار عربية للـ Microsoft Graph.\r\n"
)
RAW_TWO = (
    "From: Mira <mira.ar@example.org>\r\n"
    "To: Friend Two <friend2@example.net>\r\n"
    "Subject: Synthetic Graph sent two\r\n"
    "Message-ID: <graph-two@example.org>\r\n"
    "Date: Wed, 16 Dec 2026 09:05:00 +0000\r\n"
    "Content-Type: text/plain; charset=utf-8\r\n"
    "\r\n"
    "Second synthetic Graph sent message.\r\n"
)
RAW_FOREIGN = (
    "From: Friend <friend@example.net>\r\n"
    "To: Mira <mira@example.com>\r\n"
    "Subject: Foreign synthetic\r\n"
    "\r\n"
    "Not from a configured address.\r\n"
)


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


def sample_messages() -> list[dict]:
    return [
        {
            "id": "graph-msg-1",
            "from": "Mira Hanna <mira@example.com>",
            "raw": RAW_ONE,
        },
        {
            "id": "graph-msg-2",
            "from": "Friend <friend@example.net>",
            "raw": RAW_FOREIGN,
        },
        {
            "id": "graph-msg-3",
            "from": "Mira Hanna <mira@example.com>",
            "raw": "From: Mira Hanna <mira@example.com>\r\nSubject: No body\r\n\r\n",
        },
        {
            "id": "graph-msg-4",
            "from": "Mira <mira.ar@example.org>",
            "fetchStatus": 404,
            "raw": "",
        },
        {
            "id": "graph-msg-5",
            "from": "Mira <mira.ar@example.org>",
            "raw": RAW_TWO,
        },
    ]


def decomposed_pages(messages: list[dict] | None = None) -> list[list[dict]]:
    messages = sample_messages() if messages is None else messages
    return [messages[:3], messages[3:]]


def scenario(**overrides) -> dict:
    payload = {
        "clientId": CLIENT_ID,
        "deviceCode": DEVICE_CODE,
        "userCode": USER_CODE,
        "verificationUri": VERIFICATION_URI,
        "expiresIn": 900,
        "interval": 5,
        "accessToken": ACCESS_TOKEN,
        "refreshToken": REFRESH_TOKEN,
        "account": ACCOUNT,
        "pollResults": ["approved"],
        "pages": decomposed_pages(),
    }
    payload.update(overrides)
    return payload


def preview_request(**overrides) -> dict:
    payload = {"clientId": CLIENT_ID, "accessToken": ACCESS_TOKEN}
    payload.update(overrides)
    return payload


def no_network():
    return (
        mock.patch("socket.socket", side_effect=AssertionError("socket opened")),
        mock.patch("socket.getaddrinfo", side_effect=AssertionError("DNS lookup")),
    )


class RecordingSleep:
    def __init__(self) -> None:
        self.calls: list[float] = []

    def __call__(self, seconds: float) -> None:
        self.calls.append(seconds)


class DeviceCodeFlowTests(unittest.TestCase):
    def test_device_start_posts_scopes_to_common_authority_without_logging_secrets(self):
        transport = graph_adapter.ScriptedGraphTransport(scenario())
        socket_patch, dns_patch = no_network()
        with socket_patch, dns_patch:
            device = graph_adapter.request_device_code(transport, CLIENT_ID)
        self.assertEqual(device["device_code"], DEVICE_CODE)
        self.assertEqual(device["user_code"], USER_CODE)
        self.assertEqual(device["verification_uri"], VERIFICATION_URI)
        self.assertEqual(device["expires_in"], 900)
        self.assertEqual(device["interval"], 5)
        self.assertEqual(
            transport.commands,
            [
                "POST https://login.microsoftonline.com/common/oauth2/v2.0/devicecode "
                "scope=offline_access Mail.Read User.Read"
            ],
        )
        logged = "\n".join(transport.commands)
        for forbidden in [CLIENT_ID, DEVICE_CODE, ACCESS_TOKEN, REFRESH_TOKEN, ACCOUNT]:
            self.assertNotIn(forbidden, logged)

    def test_poll_pending_slow_down_approved_and_slow_down_increases_interval(self):
        transport = graph_adapter.ScriptedGraphTransport(
            scenario(pollResults=["pending", "slow_down", "pending", "approved"])
        )
        sleep = RecordingSleep()
        socket_patch, dns_patch = no_network()
        with socket_patch, dns_patch:
            result = graph_adapter.poll_until_approved(
                transport, CLIENT_ID, DEVICE_CODE, 5, sleep=sleep
            )
        self.assertEqual(result["state"], "approved")
        self.assertEqual(result["access_token"], ACCESS_TOKEN)
        self.assertEqual(result["refresh_token"], REFRESH_TOKEN)
        self.assertEqual(result["account"], ACCOUNT)
        self.assertEqual(sleep.calls, [5, 10, 10])
        polls = [line for line in transport.commands if "/token" in line]
        self.assertEqual(
            polls,
            [
                "POST https://login.microsoftonline.com/common/oauth2/v2.0/token "
                "grant_type=device_code",
                "POST https://login.microsoftonline.com/common/oauth2/v2.0/token "
                "grant_type=device_code",
                "POST https://login.microsoftonline.com/common/oauth2/v2.0/token "
                "grant_type=device_code",
                "POST https://login.microsoftonline.com/common/oauth2/v2.0/token "
                "grant_type=device_code",
            ],
        )
        self.assertIn("GET https://graph.microsoft.com/v1.0/me?$select=mail,userPrincipalName", transport.commands)
        logged = "\n".join(transport.commands)
        for forbidden in [
            CLIENT_ID,
            DEVICE_CODE,
            ACCESS_TOKEN,
            REFRESH_TOKEN,
            ACCOUNT,
            DEVICE_CODE,
        ]:
            self.assertNotIn(forbidden, logged)

    def test_device_poll_errors_map_to_safe_codes_without_tokens(self):
        cases = [
            ("expired", "sign_in_expired"),
            ("expired_token", "sign_in_expired"),
            ("declined", "sign_in_declined"),
            ("authorization_declined", "sign_in_declined"),
            ("access_denied", "sign_in_declined"),
            ("invalid_client", "invalid_client"),
            ("admin_consent_required", "admin_consent_required"),
            ("consent_required", "admin_consent_required"),
        ]
        for item, expected_code in cases:
            transport = graph_adapter.ScriptedGraphTransport(
                scenario(pollResults=[item])
            )
            with self.assertRaises(graph_adapter.AdapterDomainError) as caught:
                graph_adapter.poll_device_code_once(transport, CLIENT_ID, DEVICE_CODE)
            self.assertEqual(caught.exception.code, expected_code, item)
            rendered = f"{caught.exception} {caught.exception.code} {caught.exception.args}"
            for secret in [DEVICE_CODE, ACCESS_TOKEN, REFRESH_TOKEN]:
                self.assertNotIn(secret, rendered)

    def test_device_start_errors_map_to_safe_codes_and_never_include_client_or_server_text(self):
        for item, expected_code in [
            ("invalid_client", "invalid_client"),
            ("admin_consent_required", "admin_consent_required"),
            ("rate_limited", "rate_limited"),
        ]:
            transport = graph_adapter.ScriptedGraphTransport(
                scenario(deviceStartError=item)
            )
            with self.assertRaises(graph_adapter.AdapterDomainError) as caught:
                graph_adapter.request_device_code(transport, CLIENT_ID)
            self.assertEqual(caught.exception.code, expected_code)
            self.assertNotIn(CLIENT_ID, str(caught.exception))

    def test_poll_until_approved_cancellation_stops_polling_and_sleeping(self):
        transport = graph_adapter.ScriptedGraphTransport(
            scenario(pollResults=["pending", "pending", "approved"])
        )
        sleep = RecordingSleep()
        calls = {"count": 0}

        def cancelled() -> bool:
            calls["count"] += 1
            return calls["count"] >= 2

        with self.assertRaises(graph_adapter.AdapterDomainError) as caught:
            graph_adapter.poll_until_approved(
                transport,
                CLIENT_ID,
                DEVICE_CODE,
                5,
                sleep=sleep,
                is_cancelled=cancelled,
            )
        self.assertEqual(caught.exception.code, "sign_in_cancelled")
        polls = [line for line in transport.commands if "/token" in line]
        self.assertEqual(len(polls), 1)
        self.assertEqual(sleep.calls, [5])

    def test_device_requests_validate_client_id_and_payload(self):
        transport = graph_adapter.ScriptedGraphTransport(scenario())
        for bad_client in ["", "not-a-guid", "11111111222233334444555555555555", 42]:
            with self.assertRaises(graph_adapter.AdapterDomainError) as caught:
                graph_adapter.request_device_code(transport, bad_client)
            self.assertEqual(caught.exception.code, "invalid_settings")
        self.assertEqual(transport.commands, [])
        error_transport = graph_adapter.ScriptedGraphTransport(
            scenario(pollResults=["malformed"])
        )
        with self.assertRaises(graph_adapter.AdapterDomainError) as caught:
            graph_adapter.poll_device_code_once(error_transport, CLIENT_ID, DEVICE_CODE)
        self.assertEqual(caught.exception.code, "malformed_output")

    def test_fetch_account_uses_me_and_maps_auth_errors(self):
        transport = graph_adapter.ScriptedGraphTransport(scenario())
        self.assertEqual(
            graph_adapter.fetch_account_identifier(transport, ACCESS_TOKEN), ACCOUNT
        )
        self.assertEqual(
            transport.commands,
            ["GET https://graph.microsoft.com/v1.0/me?$select=mail,userPrincipalName"],
        )
        unauthorized = graph_adapter.ScriptedGraphTransport(
            scenario(accountStatus=401)
        )
        with self.assertRaises(graph_adapter.AdapterDomainError) as caught:
            graph_adapter.fetch_account_identifier(unauthorized, ACCESS_TOKEN)
        self.assertEqual(caught.exception.code, "credential_expired")
        self.assertNotIn(ACCESS_TOKEN, str(caught.exception))


class RefreshTests(unittest.TestCase):
    def test_refresh_exchanges_stored_refresh_token_for_access_and_rotated_refresh(self):
        transport = graph_adapter.ScriptedGraphTransport(
            scenario(
                refreshResponse={
                    "accessToken": NEW_ACCESS_TOKEN,
                    "refreshToken": NEW_REFRESH_TOKEN,
                    "expiresIn": 3600,
                }
            )
        )
        socket_patch, dns_patch = no_network()
        with socket_patch, dns_patch:
            tokens = graph_adapter.refresh_access_token(
                transport, CLIENT_ID, REFRESH_TOKEN
            )
        self.assertEqual(tokens["access_token"], NEW_ACCESS_TOKEN)
        self.assertEqual(tokens["refresh_token"], NEW_REFRESH_TOKEN)
        self.assertEqual(
            transport.commands,
            [
                "POST https://login.microsoftonline.com/common/oauth2/v2.0/token "
                "grant_type=refresh_token scope=offline_access Mail.Read User.Read"
            ],
        )
        logged = "\n".join(transport.commands)
        for secret in [CLIENT_ID, REFRESH_TOKEN, NEW_ACCESS_TOKEN, NEW_REFRESH_TOKEN]:
            self.assertNotIn(secret, logged)

    def test_refresh_without_rotated_token_keeps_existing_refresh_token(self):
        transport = graph_adapter.ScriptedGraphTransport(
            scenario(refreshResponse={"accessToken": NEW_ACCESS_TOKEN})
        )
        tokens = graph_adapter.refresh_access_token(
            transport, CLIENT_ID, REFRESH_TOKEN
        )
        self.assertEqual(tokens["access_token"], NEW_ACCESS_TOKEN)
        self.assertEqual(tokens["refresh_token"], REFRESH_TOKEN)

    def test_refresh_errors_are_distinct_and_secret_free(self):
        cases = [
            ({"refreshError": "invalid_grant"}, "credential_expired"),
            ({"refreshError": "revoked"}, "credential_expired"),
            ({"refreshError": "consent_required"}, "admin_consent_required"),
            ({"refreshError": "admin_consent_required"}, "admin_consent_required"),
            ({"refreshError": "invalid_client"}, "invalid_client"),
            ({"refreshStatus": 429}, "rate_limited"),
        ]
        for overrides, expected in cases:
            transport = graph_adapter.ScriptedGraphTransport(scenario(**overrides))
            with self.assertRaises(graph_adapter.AdapterDomainError) as caught:
                graph_adapter.refresh_access_token(transport, CLIENT_ID, REFRESH_TOKEN)
            self.assertEqual(caught.exception.code, expected, overrides)
            for text in [str(caught.exception), caught.exception.code]:
                for secret in [CLIENT_ID, REFRESH_TOKEN, ACCESS_TOKEN]:
                    self.assertNotIn(secret, text)

    def test_refresh_and_poll_validate_tokens(self):
        transport = graph_adapter.ScriptedGraphTransport(scenario())
        for bad in ["", "   ", 123]:
            with self.assertRaises(graph_adapter.AdapterDomainError) as caught:
                graph_adapter.refresh_access_token(transport, CLIENT_ID, bad)
            self.assertEqual(caught.exception.code, "missing_credentials")
        self.assertEqual(transport.commands, [])


class PreviewTests(unittest.TestCase):
    def test_preview_pages_sentitems_metadata_counts_total_and_from_matches_without_writing(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp))
            transport = graph_adapter.ScriptedGraphTransport(scenario())
            socket_patch, dns_patch = no_network()
            with socket_patch, dns_patch:
                payload = graph_adapter.preview_graph(
                    workspace, preview_request(), transport
                )
            self.assertEqual(payload["status"], "ok")
            self.assertEqual(
                payload["pstFileName"], "Microsoft 365 / Outlook.com (read-only)"
            )
            self.assertEqual(payload["configuredAddressCount"], 2)
            self.assertEqual(payload["candidateFolderCount"], 1)
            self.assertEqual(payload["candidateMessageCount"], 4)
            self.assertEqual(payload["totalMessageCount"], 5)
            self.assertEqual(payload["fromMatchMessageCount"], 4)
            self.assertEqual(
                payload["folders"],
                [
                    {
                        "folder": "Sent Items",
                        "totalMessages": 5,
                        "fromMatchMessages": 4,
                        "candidate": True,
                    }
                ],
            )
            graph_gets = [
                command for command in transport.commands if command.startswith("GET ")
            ]
            self.assertEqual(len(graph_gets), 2)
            self.assertIn("/me/mailFolders/sentitems/messages?", graph_gets[0])
            self.assertIn("$select=id,from", graph_gets[0])
            self.assertIn("$top=100", graph_gets[0])
            self.assertIn("$skiptoken=page-2", graph_gets[1])  # noqa
            for command in transport.commands:
                if "graph.microsoft.com" in command:
                    self.assertTrue(command.startswith("GET "), command)
            rendered = json.dumps(payload, ensure_ascii=False)
            logged = "\n".join(transport.commands)
            for secret in [
                ACCESS_TOKEN,
                REFRESH_TOKEN,
                DEVICE_CODE,
                CLIENT_ID,
                "mira@example.com",
                "mira.ar@example.org",
                "Synthetic Graph sent one",
                "Friend <friend@example.net>",
            ]:
                self.assertNotIn(secret, rendered)
                self.assertNotIn(secret, logged)
            self.assertFalse(list((workspace / "data" / "private" / "eml").iterdir()))

    def test_preview_validates_workspace_and_request(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            workspace = make_workspace(root)
            transport = graph_adapter.ScriptedGraphTransport(scenario())
            for payload, code in [
                (preview_request(clientId="bad"), "invalid_settings"),
                (preview_request(accessToken=""), "missing_credentials"),
            ]:
                with self.assertRaises(graph_adapter.AdapterDomainError) as caught:
                    graph_adapter.preview_graph(workspace, payload, transport)
                self.assertEqual(caught.exception.code, code)
            self.assertEqual(transport.commands, [])

            for address_list, code in [
                ([], "no_configured_addresses"),
                (["not-an-address"], "no_configured_addresses"),
            ]:
                ws = make_workspace(root / f"addresses-{len(address_list)}", address_list)
                with self.assertRaises(graph_adapter.AdapterDomainError) as caught:
                    graph_adapter.preview_graph(
                        ws,
                        preview_request(),
                        graph_adapter.ScriptedGraphTransport(scenario()),
                    )
                self.assertEqual(caught.exception.code, code)

            missing = root / "bare"
            missing.mkdir()
            with self.assertRaises(graph_adapter.AdapterDomainError) as caught:
                graph_adapter.preview_graph(
                    missing,
                    preview_request(),
                    graph_adapter.ScriptedGraphTransport(scenario()),
                )
            self.assertEqual(caught.exception.code, "setup_missing")

    def test_preview_retries_throttled_graph_get_with_backoff_and_reports_rate_limit(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp))
            transport = graph_adapter.ScriptedGraphTransport(
                scenario(metadataStatuses=[429, 503])
            )
            sleep = RecordingSleep()
            with mock.patch("socket.socket", side_effect=AssertionError("socket")), mock.patch(
                "socket.getaddrinfo", side_effect=AssertionError("DNS")
            ):
                payload = graph_adapter.preview_graph(
                    workspace, preview_request(), transport, sleep=sleep
                )
            self.assertEqual(payload["candidateMessageCount"], 4)
            self.assertEqual(sleep.calls, [0.5, 1.0])
            metadata_calls = [
                command
                for command in transport.commands
                if command.startswith("GET ") and "sentitems/messages" in command
            ]
            self.assertEqual(len(metadata_calls), 4)

            exhausted_transport = graph_adapter.ScriptedGraphTransport(
                scenario(metadataStatuses=[429] * 6)
            )
            sleep2 = RecordingSleep()
            with self.assertRaises(graph_adapter.AdapterDomainError) as caught:
                graph_adapter.preview_graph(
                    workspace, preview_request(), exhausted_transport, sleep=sleep2
                )
            self.assertEqual(caught.exception.code, "rate_limited")
            self.assertEqual(sleep2.calls, [0.5, 1.0, 2.0, 4.0])
            for text in [str(caught.exception), caught.exception.code]:
                self.assertNotIn(ACCESS_TOKEN, text)

    def test_preview_maps_auth_malformed_paging_and_network_errors_safely(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = make_workspace(Path(tmp))
            for overrides, expected in [
                ({"graphStatus": 401}, "credential_expired"),
                ({"graphStatus": 403}, "admin_consent_required"),
                ({"graphStatus": 500}, "network_failed"),
            ]:
                transport = graph_adapter.ScriptedGraphTransport(
                    scenario(**overrides)
                )
                with self.assertRaises(graph_adapter.AdapterDomainError) as caught:
                    graph_adapter.preview_graph(workspace, preview_request(), transport)
                self.assertEqual(caught.exception.code, expected, overrides)
                for secret in [ACCESS_TOKEN, REFRESH_TOKEN]:
                    self.assertNotIn(secret, str(caught.exception))

            malformed = graph_adapter.ScriptedGraphTransport(
                scenario(pages=None, rawMetadataResponse=b"not json")
            )
            with self.assertRaises(graph_adapter.AdapterDomainError) as caught:
                graph_adapter.preview_graph(workspace, preview_request(), malformed)
            self.assertEqual(caught.exception.code, "malformed_output")

            looping = graph_adapter.ScriptedGraphTransport(scenario(loopNextLink=True))
            with self.assertRaises(graph_adapter.AdapterDomainError) as caught:
                graph_adapter.preview_graph(workspace, preview_request(), looping)
            self.assertEqual(caught.exception.code, "malformed_output")
            self.assertTrue(
                all(
                    "graph.microsoft.com" in line or "SLEEP" in line
                    for line in looping.commands
                    if line.startswith("GET ")
                )
            )

            untrusted = graph_adapter.ScriptedGraphTransport(
                scenario(
                    pages=decomposed_pages(),
                    nextLink="https://evil.example/steal",
                )
            )
            with self.assertRaises(graph_adapter.AdapterDomainError) as caught:
                graph_adapter.preview_graph(workspace, preview_request(), untrusted)
            self.assertEqual(caught.exception.code, "malformed_output")
            self.assertFalse(
                any("evil.example" in line for line in untrusted.commands)
            )


class ImportTests(unittest.TestCase):
    def test_import_writes_only_confirmed_from_matching_messages_to_staging(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            workspace = make_workspace(root)
            output_dir = root / "staging"
            transport = graph_adapter.ScriptedGraphTransport(scenario())
            socket_patch, dns_patch = no_network()
            with socket_patch, dns_patch:
                payload = graph_adapter.import_graph(
                    workspace,
                    {"clientId": CLIENT_ID, "accessToken": ACCESS_TOKEN},
                    "src_graph_0001",
                    ["Sent Items"],
                    output_dir,
                    transport,
                )
            self.assertEqual(payload["status"], "ok")
            self.assertEqual(payload["sourceId"], "src_graph_0001")
            self.assertEqual(payload["imported"], 2)
            self.assertEqual(payload["skipped"], 1)
            self.assertEqual(payload["dropped"], 2)
            self.assertEqual(payload["skipReasons"], {"from_mismatch": 1})
            self.assertEqual(
                payload["dropReasons"],
                {"message_unreadable": 1, "no_body": 1},
            )
            self.assertEqual(payload["folders"], ["Sent Items"])
            self.assertEqual(
                payload["emlDirectory"], "data/private/eml/src_graph_0001"
            )
            self.assertEqual(
                payload["manifestPath"],
                "data/private/eml/src_graph_0001/import_manifest.jsonl",
            )
            self.assertEqual(
                sorted(path.name for path in output_dir.glob("*.eml")),
                ["msg-0001.eml", "msg-0002.eml"],
            )
            self.assertEqual((output_dir / "msg-0001.eml").read_bytes(), RAW_ONE.encode("utf-8"))
            self.assertEqual((output_dir / "msg-0002.eml").read_bytes(), RAW_TWO.encode("utf-8"))
            manifest_lines = [
                json.loads(line)
                for line in (output_dir / "import_manifest.jsonl")
                .read_text(encoding="utf-8")
                .splitlines()
                if line.strip()
            ]
            self.assertEqual(len(manifest_lines), 5)
            self.assertTrue(
                all(
                    row["source_id"] == "src_graph_0001"
                    and row["folder"] == "Sent Items"
                    for row in manifest_lines
                )
            )
            imported_rows = [
                row for row in manifest_lines if row["status"] == "imported"
            ]
            self.assertEqual(
                [row["eml_file"] for row in imported_rows],
                ["msg-0001.eml", "msg-0002.eml"],
            )
            self.assertTrue(all(row["reason"] is None for row in imported_rows))
            self.assertEqual(
                sorted(
                    (row["status"], row["reason"])
                    for row in manifest_lines
                    if row["status"] != "imported"
                ),
                [
                    ("dropped", "message_unreadable"),
                    ("dropped", "no_body"),
                    ("skipped", "from_mismatch"),
                ],
            )

            graph_gets = [
                command
                for command in transport.commands
                if command.startswith("GET https://graph.microsoft.com")
            ]
            self.assertTrue(graph_gets)
            self.assertEqual(
                [line for line in graph_gets if "/me/messages/" in line],
                [
                    "GET https://graph.microsoft.com/v1.0/me/messages/graph-msg-1/$value",
                    "GET https://graph.microsoft.com/v1.0/me/messages/graph-msg-3/$value",
                    "GET https://graph.microsoft.com/v1.0/me/messages/graph-msg-4/$value",
                    "GET https://graph.microsoft.com/v1.0/me/messages/graph-msg-5/$value",
                ],
            )
            self.assertFalse(
                any("/mailFolders/sentitems/messages/" in line and "$value" in line for line in graph_gets)
            )
            self.assertFalse(
                any("graph-msg-2" in line and "$value" in line for line in graph_gets),
                "mismatched From messages must not fetch MIME",
            )
            self.assertFalse(
                any(line.startswith("POST ") for line in graph_gets)
            )
            combined = (
                json.dumps(payload, ensure_ascii=False)
                + json.dumps(manifest_lines, ensure_ascii=False)
                + "\n".join(transport.commands)
            )
            for secret in [
                ACCESS_TOKEN,
                REFRESH_TOKEN,
                DEVICE_CODE,
                CLIENT_ID,
                "mira@example.com",
                "mira.ar@example.org",
                "friend@example.net",
                "رسالة اختبار",
                "Not from a configured address",
            ]:
                self.assertNotIn(secret, combined)
            self.assertFalse(
                (workspace / "data" / "private" / "eml" / "src_graph_0001").exists()
            )

    def test_import_retries_throttled_mime_fetch_with_backoff_and_reports_exhaustion(self):
        messages = [
            {
                "id": "graph-throttled",
                "from": "Mira Hanna <mira@example.com>",
                "throttle": [429, 503],
                "raw": RAW_ONE,
            }
        ]
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            workspace = make_workspace(root)
            output_dir = root / "staging"
            transport = graph_adapter.ScriptedGraphTransport(
                scenario(pages=[messages])
            )
            sleep = RecordingSleep()
            with mock.patch("socket.socket", side_effect=AssertionError("socket")), mock.patch(
                "socket.getaddrinfo", side_effect=AssertionError("DNS")
            ):
                payload = graph_adapter.import_graph(
                    workspace,
                    {"clientId": CLIENT_ID, "accessToken": ACCESS_TOKEN},
                    "src_graph_0001",
                    ["Sent Items"],
                    output_dir,
                    transport,
                    sleep=sleep,
                )
            self.assertEqual(payload["imported"], 1)
            self.assertEqual(sleep.calls, [0.5, 1.0])
            self.assertTrue((output_dir / "msg-0001.eml").is_file())

            exhausted_dir = root / "staging-exhausted"
            exhausted = graph_adapter.ScriptedGraphTransport(
                scenario(
                    pages=[
                        [
                            {
                                "id": "graph-throttled",
                                "from": "Mira Hanna <mira@example.com>",
                                "throttle": [429, 429, 429, 429, 429, 429],
                                "raw": RAW_ONE,
                            }
                        ]
                    ]
                )
            )
            sleep2 = RecordingSleep()
            with self.assertRaises(graph_adapter.AdapterDomainError) as caught:
                graph_adapter.import_graph(
                    workspace,
                    {"clientId": CLIENT_ID, "accessToken": ACCESS_TOKEN},
                    "src_graph_0001",
                    ["Sent Items"],
                    exhausted_dir,
                    exhausted,
                    sleep=sleep2,
                )
            self.assertEqual(caught.exception.code, "rate_limited")
            self.assertEqual(sleep2.calls, [0.5, 1.0, 2.0, 4.0])

    def test_import_401_maps_to_credential_expired_and_aborts_without_manifest(self):
        messages = [
            {
                "id": "graph-expired",
                "from": "Mira Hanna <mira@example.com>",
                "fetchStatus": 401,
                "raw": "",
            }
        ]
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            workspace = make_workspace(root)
            output_dir = root / "staging"
            transport = graph_adapter.ScriptedGraphTransport(
                scenario(pages=[messages])
            )
            with self.assertRaises(graph_adapter.AdapterDomainError) as caught:
                graph_adapter.import_graph(
                    workspace,
                    {"clientId": CLIENT_ID, "accessToken": ACCESS_TOKEN},
                    "src_graph_0001",
                    ["Sent Items"],
                    output_dir,
                    transport,
                )
            self.assertEqual(caught.exception.code, "credential_expired")
            self.assertEqual(list(output_dir.glob("*.eml")), [])
            self.assertFalse((output_dir / "import_manifest.jsonl").exists())

    def test_import_validates_source_id_selection_and_request_without_writing(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            workspace = make_workspace(root)
            request = {"clientId": CLIENT_ID, "accessToken": ACCESS_TOKEN}
            for source_id, folders, code in [
                ("../escape", ["Sent Items"], "invalid_source_id"),
                ("src_graph_0001", [], "no_folders_selected"),
                ("src_graph_0001", ["Inbox"], "not_sent_folder"),
                ("src_graph_0001", ["Sent Items"], "missing_credentials"),
            ]:
                output_dir = root / f"staging-{code}"
                req = dict(request)
                if code == "missing_credentials":
                    req["accessToken"] = ""
                transport = graph_adapter.ScriptedGraphTransport(scenario())
                with self.assertRaises(graph_adapter.AdapterDomainError) as caught:
                    graph_adapter.import_graph(
                        workspace,
                        req,
                        source_id,
                        folders,
                        output_dir,
                        transport,
                    )
                self.assertEqual(caught.exception.code, code, (source_id, folders))
                self.assertFalse(output_dir.exists())
                self.assertEqual(transport.commands, [])

    def test_import_handles_empty_body_with_attachment_only_and_missing_ids(self):
        messages = [
            {
                "id": "graph-attachment",
                "from": "Mira <mira@example.com>",
                "raw": (
                    "From: Mira <mira@example.com>\r\n"
                    "Subject: Attachment only\r\n"
                    "MIME-Version: 1.0\r\n"
                    "Content-Type: multipart/mixed; boundary=abc\r\n\r\n"
                    "--abc\r\nContent-Type: text/plain; charset=utf-8\r\n\r\n\r\n"
                    "--abc\r\nContent-Type: application/pdf\r\n"
                    "Content-Disposition: attachment; filename=report.pdf\r\n"
                    "Content-Transfer-Encoding: base64\r\n\r\nJVBERi0xLjQ=\r\n--abc--\r\n"
                ),
            },
            {
                "id": "",
                "from": "Mira <mira@example.com>",
                "raw": RAW_TWO,
            },
        ]
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            workspace = make_workspace(root)
            output_dir = root / "staging"
            transport = graph_adapter.ScriptedGraphTransport(
                scenario(pages=[messages])
            )
            payload = graph_adapter.import_graph(
                workspace,
                {"clientId": CLIENT_ID, "accessToken": ACCESS_TOKEN},
                "src_graph_0002",
                ["Sent Items"],
                output_dir,
                transport,
            )
            self.assertEqual(payload["imported"], 1)
            self.assertEqual(payload["dropped"], 1)
            self.assertEqual(payload["dropReasons"], {"message_unreadable": 1})
            self.assertEqual(sorted(p.name for p in output_dir.glob("*.eml")), ["msg-0001.eml"])
            self.assertIn("application/pdf", (output_dir / "msg-0001.eml").read_text(encoding="utf-8"))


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
                input=json.dumps(preview_request()),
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
            self.assertEqual(payload["candidateMessageCount"], 4)
            commands = command_log.read_text(encoding="utf-8").splitlines()
            self.assertTrue(any(line.startswith("GET https://graph.microsoft.com") for line in commands))
            for secret in [ACCESS_TOKEN, REFRESH_TOKEN, CLIENT_ID, ACCOUNT, "رسالة اختبار"]:
                self.assertNotIn(secret, result.stdout + result.stderr)
                self.assertNotIn(secret, command_log.read_text(encoding="utf-8"))

    def test_cli_import_writes_staging_and_errors_are_safe_json(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            workspace = make_workspace(root)
            command_log = root / "commands.log"
            scenario_path = root / "scenario.json"
            scenario_path.write_text(
                json.dumps(scenario(commandLog=str(command_log))), encoding="utf-8"
            )
            output_dir = root / "staging"
            request = {"clientId": CLIENT_ID, "accessToken": ACCESS_TOKEN, "folders": ["Sent Items"]}
            result = subprocess.run(
                [
                    sys.executable,
                    str(ADAPTER_SCRIPT),
                    "import",
                    "--workspace",
                    str(workspace),
                    "--source-id",
                    "src_graph_0001",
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
            self.assertEqual(payload["imported"], 2)
            self.assertTrue((output_dir / "msg-0001.eml").is_file())
            self.assertTrue((output_dir / "import_manifest.jsonl").is_file())
            for secret in [ACCESS_TOKEN, REFRESH_TOKEN, CLIENT_ID, ACCOUNT, "رسالة اختبار"]:
                self.assertNotIn(secret, result.stdout + result.stderr)
                self.assertNotIn(secret, command_log.read_text(encoding="utf-8"))

            bad_scenario = root / "bad-scenario.json"
            bad_scenario.write_text(
                json.dumps(scenario(pollResults=["admin_consent_required"])),
                encoding="utf-8",
            )
            bad = subprocess.run(
                [
                    sys.executable,
                    str(ADAPTER_SCRIPT),
                    "device-poll",
                    "--workspace",
                    str(workspace),
                    "--secret-out",
                    str(root / "bad-secret.json"),
                    "--fake-transport",
                    str(bad_scenario),
                ],
                input=json.dumps({"clientId": CLIENT_ID, "deviceCode": DEVICE_CODE}),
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
                {"status": "error", "code": "admin_consent_required"},
            )
            for secret in [DEVICE_CODE, ACCESS_TOKEN, REFRESH_TOKEN, CLIENT_ID]:
                self.assertNotIn(secret, bad.stdout + bad.stderr)

    def test_cli_device_flow_commands_keep_tokens_off_stdout_stderr_and_log(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            workspace = make_workspace(root)
            command_log = root / "commands.log"
            scenario_path = root / "scenario.json"
            scenario_path.write_text(
                json.dumps(scenario(commandLog=str(command_log))), encoding="utf-8"
            )
            start_secret = root / "start-secret.json"
            start = subprocess.run(
                [
                    sys.executable,
                    str(ADAPTER_SCRIPT),
                    "device-start",
                    "--workspace",
                    str(workspace),
                    "--secret-out",
                    str(start_secret),
                    "--fake-transport",
                    str(scenario_path),
                ],
                input=json.dumps({"clientId": CLIENT_ID}),
                capture_output=True,
                text=True,
                encoding="utf-8",
                env=self._env(),
                timeout=60,
            )
            self.assertEqual(start.returncode, 0, start.stderr)
            self.assertEqual(start.stderr, "")
            started = json.loads(start.stdout.strip())
            self.assertEqual(started["userCode"], USER_CODE)
            self.assertEqual(started["verificationUri"], VERIFICATION_URI)
            self.assertNotIn("deviceCode", started)
            for secret in [DEVICE_CODE, ACCESS_TOKEN, REFRESH_TOKEN, CLIENT_ID, ACCOUNT]:
                self.assertNotIn(secret, start.stdout + start.stderr)
            self.assertEqual(
                json.loads(start_secret.read_text(encoding="utf-8")),
                {"deviceCode": DEVICE_CODE},
            )
            if os.name != "nt":
                self.assertEqual(stat.S_IMODE(start_secret.stat().st_mode), 0o600)

            poll_secret = root / "poll-secret.json"
            poll = subprocess.run(
                [
                    sys.executable,
                    str(ADAPTER_SCRIPT),
                    "device-poll",
                    "--workspace",
                    str(workspace),
                    "--secret-out",
                    str(poll_secret),
                    "--fake-transport",
                    str(scenario_path),
                ],
                input=json.dumps({"clientId": CLIENT_ID, "deviceCode": DEVICE_CODE}),
                capture_output=True,
                text=True,
                encoding="utf-8",
                env=self._env(),
                timeout=60,
            )
            self.assertEqual(poll.returncode, 0, poll.stderr)
            self.assertEqual(poll.stderr, "")
            polled = json.loads(poll.stdout.strip())
            self.assertEqual(polled["state"], "approved")
            self.assertEqual(polled["account"], ACCOUNT)
            self.assertEqual(polled["expiresIn"], 3600)
            self.assertNotIn("accessToken", polled)
            self.assertNotIn("refreshToken", polled)
            for secret in [DEVICE_CODE, ACCESS_TOKEN, REFRESH_TOKEN, CLIENT_ID]:
                self.assertNotIn(secret, poll.stdout + poll.stderr)
            self.assertEqual(
                json.loads(poll_secret.read_text(encoding="utf-8")),
                {"accessToken": ACCESS_TOKEN, "refreshToken": REFRESH_TOKEN},
            )
            if os.name != "nt":
                self.assertEqual(stat.S_IMODE(poll_secret.stat().st_mode), 0o600)

            refresh_secret = root / "refresh-secret.json"
            refresh = subprocess.run(
                [
                    sys.executable,
                    str(ADAPTER_SCRIPT),
                    "refresh",
                    "--workspace",
                    str(workspace),
                    "--secret-out",
                    str(refresh_secret),
                    "--fake-transport",
                    str(scenario_path),
                ],
                input=json.dumps(
                    {"clientId": CLIENT_ID, "refreshToken": REFRESH_TOKEN}
                ),
                capture_output=True,
                text=True,
                encoding="utf-8",
                env=self._env(),
                timeout=60,
            )
            self.assertEqual(refresh.returncode, 0, refresh.stderr)
            self.assertEqual(refresh.stderr, "")
            refreshed = json.loads(refresh.stdout.strip())
            self.assertEqual(refreshed, {"status": "ok", "expiresIn": 3600})
            for secret in [DEVICE_CODE, ACCESS_TOKEN, REFRESH_TOKEN, CLIENT_ID, ACCOUNT]:
                self.assertNotIn(secret, refresh.stdout + refresh.stderr)
            self.assertEqual(
                json.loads(refresh_secret.read_text(encoding="utf-8")),
                {"accessToken": ACCESS_TOKEN, "refreshToken": REFRESH_TOKEN},
            )

            logged = command_log.read_text(encoding="utf-8")
            for secret in [DEVICE_CODE, ACCESS_TOKEN, REFRESH_TOKEN, CLIENT_ID, ACCOUNT]:
                self.assertNotIn(secret, logged)

    def test_cli_secret_bearing_commands_require_secret_out(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            workspace = make_workspace(root)
            scenario_path = root / "scenario.json"
            scenario_path.write_text(
                json.dumps(scenario()), encoding="utf-8"
            )
            omitted = subprocess.run(
                [
                    sys.executable,
                    str(ADAPTER_SCRIPT),
                    "device-start",
                    "--workspace",
                    str(workspace),
                    "--fake-transport",
                    str(scenario_path),
                ],
                input=json.dumps({"clientId": CLIENT_ID}),
                capture_output=True,
                text=True,
                encoding="utf-8",
                env=self._env(),
                timeout=60,
            )
            self.assertEqual(omitted.returncode, 1)
            self.assertEqual(omitted.stderr, "")
            self.assertEqual(
                json.loads(omitted.stdout.strip()),
                {"status": "error", "code": "invalid_settings"},
            )
            for secret in [
                DEVICE_CODE,
                ACCESS_TOKEN,
                REFRESH_TOKEN,
                CLIENT_ID,
                ACCOUNT,
            ]:
                self.assertNotIn(secret, omitted.stdout + omitted.stderr)


class ProductionTransportTests(unittest.TestCase):
    class FakeHttpResponse:
        def __init__(self, status: int, body: bytes, headers: dict | None = None):
            self.status = status
            self._body = body
            self.headers = headers or {"Content-Type": "application/json"}

        def read(self) -> bytes:
            return self._body

        def getcode(self) -> int:
            return self.status

        def __enter__(self):
            return self

        def __exit__(self, *_args):
            return False

    def test_production_transport_uses_tls_verifying_default_context(self):
        response = self.FakeHttpResponse(200, b'{"ok": true}')
        with mock.patch.object(
            urllib.request, "urlopen", return_value=response
        ) as urlopen:
            transport = graph_adapter.UrllibGraphTransport()
            result = transport.request(
                "GET",
                "https://graph.microsoft.com/v1.0/me",
                headers={"Authorization": f"Bearer {ACCESS_TOKEN}", "Accept": "application/json"},
                timeout=17.0,
            )
        self.assertEqual(result.status, 200)
        self.assertEqual(result.body, b'{"ok": true}')
        self.assertEqual(result.headers.get("content-type"), "application/json")
        request = urlopen.call_args.args[0]
        self.assertEqual(request.get_method(), "GET")
        self.assertEqual(request.full_url, "https://graph.microsoft.com/v1.0/me")
        self.assertEqual(urlopen.call_args.kwargs["timeout"], 17.0)
        context = urlopen.call_args.kwargs["context"]
        self.assertTrue(context.check_hostname)
        self.assertEqual(context.verify_mode, ssl.CERT_REQUIRED)

    def test_production_transport_posts_form_data_and_maps_errors_without_secrets(self):
        response = self.FakeHttpResponse(200, b'{"access_token":"x"}')
        with mock.patch.object(
            urllib.request, "urlopen", return_value=response
        ) as urlopen:
            transport = graph_adapter.UrllibGraphTransport()
            transport.request(
                "POST",
                "https://login.microsoftonline.com/common/oauth2/v2.0/token",
                headers={"Content-Type": "application/x-www-form-urlencoded"},
                data=b"client_id=x",
                timeout=9.0,
            )
        request = urlopen.call_args.args[0]
        self.assertEqual(request.get_method(), "POST")
        self.assertEqual(request.data, b"client_id=x")

        for side_effect, expected in [
            (ssl.SSLCertVerificationError("certificate verify failed"), "tls_failed"),
            (socket.timeout("timed out"), "network_timeout"),
            (TimeoutError("timed out"), "network_timeout"),
            (urllib.error.URLError(OSError("connection refused")), "network_failed"),
        ]:
            with mock.patch.object(urllib.request, "urlopen", side_effect=side_effect):
                transport = graph_adapter.UrllibGraphTransport()
                with self.assertRaises(graph_adapter.TransportError) as caught:
                    transport.request("GET", "https://graph.microsoft.com/v1.0/me")
                self.assertEqual(caught.exception.code, expected)
                for secret in [ACCESS_TOKEN, REFRESH_TOKEN, CLIENT_ID]:
                    self.assertNotIn(secret, str(caught.exception))

        http_error = urllib.error.HTTPError(
            "https://graph.microsoft.com/v1.0/me",
            429,
            "Too Many Requests",
            {"Retry-After": "2"},
            None,
        )
        http_error.read = lambda: b'{"error":"throttled"}'  # type: ignore[method-assign]
        with mock.patch.object(urllib.request, "urlopen", side_effect=http_error):
            transport = graph_adapter.UrllibGraphTransport()
            response = transport.request("GET", "https://graph.microsoft.com/v1.0/me")
            self.assertEqual(response.status, 429)
            self.assertEqual(response.headers.get("retry-after"), "2")
            self.assertEqual(response.body, b'{"error":"throttled"}')


if __name__ == "__main__":
    unittest.main()
