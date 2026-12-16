"""Read-only IMAP Network Source Adapter: Sent folders -> .eml + manifest.

Contract (ADR 0004, ADR 0005): this adapter connects to an IMAP mailbox only
when the user explicitly previews or imports a Network Source. It reads Sent
folders discovered through the RFC 6154 ``\\Sent`` special-use flag (never by
folder name alone), selects them read-only with ``EXAMINE``, fetches headers
and full messages with ``BODY.PEEK`` requests, filters messages whose ``From``
address matches the Workspace's configured sending addresses, and writes only
plain ``.eml`` files plus ``import_manifest.jsonl`` into the workflow-owned
``output_dir`` staging directory. It never changes flags, moves, copies,
deletes, appends, stores, or expunges anything, and logs out cleanly.

The transport is an injectable seam: production uses :class:`ImaplibTransport`
(stdlib ``imaplib`` with TLS certificate verification always enabled), while
tests and the Rust workflow-seam contract tests inject
:class:`ScriptedImapTransport`, a deterministic fake that records protocol
commands and never opens a socket. The script accepts the test-only
``--fake-transport <scenario.json>`` flag for that hook; the production App
never passes it.

Secrets (the app password) arrive only on stdin JSON and are never printed,
logged, written to the manifest, or included in error output. CLI output is a
single safe JSON line via :mod:`safe_print`.

Usage::

    python scripts/imap_adapter.py preview --workspace <dir> [--fake-transport <file>]
    python scripts/imap_adapter.py import --workspace <dir> --source-id <id> \
        --output-dir <staging-dir> [--fake-transport <file>]

The request JSON on stdin carries the non-secret connection fields
(``host``, ``port``, ``security`` = ``tls``/``starttls``, ``username``), the
``password`` for this invocation, and, for ``import``, ``folders`` (confirmed
Sent folder names).
"""

from __future__ import annotations

import email
import email.message
import email.policy
import email.utils
import imaplib
import json
import re
import socket
import ssl
import sys
from pathlib import Path
from typing import Any, Protocol

SCRIPTS_DIR = Path(__file__).resolve().parent
if str(SCRIPTS_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPTS_DIR))

from safe_print import run_safely, safe_print  # noqa: E402

SOURCE_ID_PATTERN = re.compile(r"^[a-z0-9][a-z0-9_-]{1,63}$")
ALLOWED_SECURITY = ("tls", "starttls")
DEFAULT_TIMEOUT_SECONDS = 30.0
PREVIEW_LABEL = "IMAP (read-only)"
MANIFEST_FILE_NAME = "import_manifest.jsonl"

TRANSPORT_ERROR_CODES = {
    "auth_failed",
    "imap_access_disabled",
    "tls_failed",
    "network_timeout",
    "network_failed",
    "unknown_folder",
    "no_sent_candidates",
}


class AdapterDomainError(Exception):
    """Expected adapter error identified only by a safe code."""

    def __init__(self, code: str) -> None:
        super().__init__(code)
        self.code = code


class TransportError(Exception):
    """Safe transport-level failure carrying only a safe code."""

    def __init__(self, code: str) -> None:
        if code not in TRANSPORT_ERROR_CODES:
            code = "network_failed"
        super().__init__(code)
        self.code = code


class ImapTransport(Protocol):
    """Read-only protocol seam implemented by production and fake transports."""

    def open(self, host: str, port: int, security: str, timeout: float) -> None: ...

    def login(self, username: str, password: str) -> None: ...

    def list_folders(self) -> list[tuple[str, list[str]]]: ...

    def examine(self, folder: str) -> int: ...

    def fetch_headers(self, message_ids: list[int]) -> dict[int, bytes]: ...

    def fetch_full(self, message_ids: list[int]) -> dict[int, bytes]: ...

    def logout(self) -> None: ...


def _decode_utf8(data: Any) -> str:
    if isinstance(data, (bytes, bytearray)):
        return bytes(data).decode("utf-8", errors="replace")
    if data is None:
        return ""
    return str(data)


def _error_text(error: BaseException) -> str:
    parts: list[str] = []
    for item in getattr(error, "args", ()):
        if isinstance(item, (bytes, bytearray)):
            parts.append(bytes(item).decode("utf-8", errors="replace"))
        elif item is not None:
            parts.append(str(item))
    return " ".join(parts).lower()


def _parse_mailbox_name(raw: str) -> str | None:
    text = raw.strip()
    if not text:
        return None
    if text.startswith('"'):
        name: list[str] = []
        index = 1
        while index < len(text):
            char = text[index]
            if char == "\\" and index + 1 < len(text):
                name.append(text[index + 1])
                index += 2
                continue
            if char == '"':
                return "".join(name)
            name.append(char)
            index += 1
        return None
    return text


_LIST_RESPONSE_PATTERN = re.compile(
    r'^\((?P<flags>[^)]*)\)\s+(?P<delimiter>NIL|"(?:\\.|[^"\\])*")\s+(?P<mailbox>.*)$',
    re.IGNORECASE | re.DOTALL,
)


def parse_list_response(line: str) -> tuple[str, list[str]] | None:
    """Parse one IMAP LIST response line into (mailbox name, flags)."""
    match = _LIST_RESPONSE_PATTERN.match(line.strip())
    if not match:
        return None
    flags = [flag for flag in match.group("flags").split() if flag]
    mailbox = _parse_mailbox_name(match.group("mailbox"))
    if mailbox is None or not mailbox.strip():
        return None
    return mailbox, flags


def _parse_fetch_responses(data: Any) -> dict[int, bytes]:
    results: dict[int, bytes] = {}
    if not isinstance(data, list):
        return results
    for item in data:
        if isinstance(item, tuple) and len(item) >= 2:
            meta = _decode_utf8(item[0])
            payload = item[1]
            match = re.match(r"^\s*(\d+)\s", meta)
            if match and isinstance(payload, (bytes, bytearray)):
                results[int(match.group(1))] = bytes(payload)
    return results


def _shutdown_quietly(connection: imaplib.IMAP4) -> None:
    """Close a connection socket without issuing mailbox commands."""
    try:
        connection.shutdown()
    except Exception:
        socket_attr = getattr(connection, "sock", None)
        if socket_attr is not None:
            try:
                socket_attr.close()
            except Exception:
                pass


class ImaplibTransport:
    """Production transport backed by stdlib ``imaplib``.

    TLS certificate verification is always enabled and host checking is always
    on; there is deliberately no option to bypass either. Only read-only
    operations are exposed (``LIST``, ``EXAMINE``, ``BODY.PEEK`` fetches, and
    ``LOGOUT``).
    """

    def __init__(self) -> None:
        self._connection: imaplib.IMAP4 | None = None

    def _require_connection(self) -> imaplib.IMAP4:
        if self._connection is None:
            raise TransportError("network_failed")
        return self._connection

    def open(self, host: str, port: int, security: str, timeout: float) -> None:
        context = ssl.create_default_context()
        context.check_hostname = True
        context.verify_mode = ssl.CERT_REQUIRED
        try:
            if security == "tls":
                self._connection = imaplib.IMAP4_SSL(
                    host, port, ssl_context=context, timeout=timeout
                )
            else:
                connection = imaplib.IMAP4(host, port, timeout=timeout)
                try:
                    status, _ = connection.starttls(ssl_context=context)
                    if status != "OK":
                        raise TransportError("tls_failed")
                except Exception:
                    _shutdown_quietly(connection)
                    raise
                self._connection = connection
        except TransportError:
            raise
        except ssl.SSLCertVerificationError:
            raise TransportError("tls_failed")
        except ssl.SSLError:
            raise TransportError("tls_failed")
        except (TimeoutError, socket.timeout):
            raise TransportError("network_timeout")
        except imaplib.IMAP4.error:
            raise TransportError("network_failed")
        except OSError:
            raise TransportError("network_failed")

    def login(self, username: str, password: str) -> None:
        connection = self._require_connection()
        try:
            status, _ = connection.login(username, password)
        except imaplib.IMAP4.abort:
            raise TransportError("network_failed")
        except imaplib.IMAP4.error as error:
            text = _error_text(error)
            access_markers = (
                "imap access",
                "access is disabled",
                "access disabled",
                "not enabled",
                "not allowed",
                "not supported",
                "web browser",
            )
            if "imap" in text and any(marker in text for marker in access_markers):
                raise TransportError("imap_access_disabled")
            raise TransportError("auth_failed")
        except (TimeoutError, socket.timeout):
            raise TransportError("network_timeout")
        except OSError:
            raise TransportError("network_failed")
        if status != "OK":
            raise TransportError("auth_failed")

    def list_folders(self) -> list[tuple[str, list[str]]]:
        connection = self._require_connection()
        try:
            status, data = connection.list()
        except imaplib.IMAP4.abort:
            raise TransportError("network_failed")
        except imaplib.IMAP4.error:
            raise TransportError("network_failed")
        except (TimeoutError, socket.timeout):
            raise TransportError("network_timeout")
        except OSError:
            raise TransportError("network_failed")
        if status != "OK":
            raise TransportError("network_failed")
        folders: list[tuple[str, list[str]]] = []
        for item in data or []:
            if item is None:
                continue
            parsed = parse_list_response(_decode_utf8(item))
            if parsed is not None:
                folders.append(parsed)
        return folders

    def examine(self, folder: str) -> int:
        connection = self._require_connection()
        try:
            status, data = connection.select(folder, readonly=True)
        except imaplib.IMAP4.abort:
            raise TransportError("network_failed")
        except imaplib.IMAP4.error:
            raise TransportError("unknown_folder")
        except (TimeoutError, socket.timeout):
            raise TransportError("network_timeout")
        except OSError:
            raise TransportError("network_failed")
        if status != "OK":
            raise TransportError("unknown_folder")
        try:
            return int(_decode_utf8(data[0])) if data else 0
        except (TypeError, ValueError):
            raise TransportError("network_failed")

    def fetch_headers(self, message_ids: list[int]) -> dict[int, bytes]:
        if not message_ids:
            return {}
        connection = self._require_connection()
        try:
            status, data = connection.fetch(
                ",".join(str(item) for item in message_ids),
                "(BODY.PEEK[HEADER.FIELDS (FROM)])",
            )
        except imaplib.IMAP4.abort:
            raise TransportError("network_failed")
        except imaplib.IMAP4.error:
            raise TransportError("network_failed")
        except (TimeoutError, socket.timeout):
            raise TransportError("network_timeout")
        except OSError:
            raise TransportError("network_failed")
        if status != "OK":
            raise TransportError("network_failed")
        return _parse_fetch_responses(data)

    def fetch_full(self, message_ids: list[int]) -> dict[int, bytes]:
        if not message_ids:
            return {}
        connection = self._require_connection()
        try:
            status, data = connection.fetch(
                ",".join(str(item) for item in message_ids),
                "(BODY.PEEK[])",
            )
        except imaplib.IMAP4.abort:
            raise TransportError("network_failed")
        except imaplib.IMAP4.error:
            raise TransportError("network_failed")
        except (TimeoutError, socket.timeout):
            raise TransportError("network_timeout")
        except OSError:
            raise TransportError("network_failed")
        if status != "OK":
            raise TransportError("network_failed")
        return _parse_fetch_responses(data)

    def logout(self) -> None:
        connection = self._connection
        self._connection = None
        if connection is None:
            return
        try:
            connection.logout()
        except Exception:
            _shutdown_quietly(connection)


class ScriptedImapTransport:
    """Deterministic test-only fake transport (no sockets or DNS).

    Loaded from a JSON scenario via ``--fake-transport`` for Rust
    workflow-seam contract tests, or constructed directly in Python tests.
    It records every protocol operation and never logs credentials or secrets.
    """

    def __init__(self, scenario: dict[str, Any]) -> None:
        self.scenario = scenario
        self.expected = scenario.get("expected") or {}
        self.errors = scenario.get("errors") or {}
        self.command_log = scenario.get("commandLog")
        self.folders: list[dict[str, Any]] = list(scenario.get("folders") or [])
        self._connected = False
        self._logged_in = False
        self._current_folder: str | None = None
        self.commands: list[str] = []

    @classmethod
    def from_file(cls, path: Path) -> "ScriptedImapTransport":
        try:
            scenario = json.loads(path.read_text(encoding="utf-8"))
        except Exception:
            raise TransportError("network_failed")
        if not isinstance(scenario, dict):
            raise TransportError("network_failed")
        return cls(scenario)

    def _record(self, command: str) -> None:
        self.commands.append(command)
        if isinstance(self.command_log, str) and self.command_log:
            try:
                with open(self.command_log, "a", encoding="utf-8") as handle:
                    handle.write(command + "\n")
            except OSError:
                pass

    def _raise_scripted_error(self, stage: str) -> None:
        code = self.errors.get(stage)
        if isinstance(code, str):
            raise TransportError(code)
        if code is True:
            raise TransportError("network_failed")

    def open(self, host: str, port: int, security: str, timeout: float) -> None:
        self._record("CONNECT")
        self._raise_scripted_error("connect")
        expected = self.expected
        if "host" in expected and host != expected["host"]:
            raise TransportError("network_failed")
        if "port" in expected and port != expected["port"]:
            raise TransportError("network_failed")
        if "security" in expected and security != expected["security"]:
            raise TransportError("tls_failed")
        self._connected = True

    def login(self, username: str, password: str) -> None:
        self._record("LOGIN")
        if not self._connected:
            raise TransportError("network_failed")
        self._raise_scripted_error("login")
        expected = self.expected
        if "username" in expected and username != expected["username"]:
            raise TransportError("auth_failed")
        if "password" in expected and password != expected["password"]:
            raise TransportError("auth_failed")
        self._logged_in = True

    def _require_session(self) -> None:
        if not self._connected or not self._logged_in:
            raise TransportError("network_failed")

    def list_folders(self) -> list[tuple[str, list[str]]]:
        self._record("LIST")
        self._require_session()
        self._raise_scripted_error("list")
        return [
            (str(folder.get("name", "")), [str(flag) for flag in folder.get("flags", [])])
            for folder in self.folders
        ]

    def _folder_by_name(self, folder: str) -> dict[str, Any]:
        for item in self.folders:
            if item.get("name") == folder:
                return item
        raise TransportError("unknown_folder")

    def examine(self, folder: str) -> int:
        self._record(f'EXAMINE "{folder}"')
        self._require_session()
        self._raise_scripted_error("examine")
        record = self._folder_by_name(folder)
        self._current_folder = folder
        return len(record.get("messages") or [])

    def _current_record(self) -> dict[str, Any]:
        if self._current_folder is None:
            raise TransportError("network_failed")
        return self._folder_by_name(self._current_folder)

    @staticmethod
    def _header_bytes(message: dict[str, Any]) -> bytes:
        if isinstance(message.get("header"), str):
            return message["header"].encode("utf-8")
        sender = message.get("from", "")
        return f"From: {sender}\r\n\r\n".encode("utf-8")

    def fetch_headers(self, message_ids: list[int]) -> dict[int, bytes]:
        ids = ",".join(str(item) for item in message_ids)
        self._record(f"FETCH {ids} (BODY.PEEK[HEADER.FIELDS (FROM)])")
        self._require_session()
        self._raise_scripted_error("fetchHeaders")
        messages = self._current_record().get("messages") or []
        results: dict[int, bytes] = {}
        for message_id in message_ids:
            if 1 <= message_id <= len(messages):
                message = messages[message_id - 1]
                if not message.get("headerError"):
                    results[message_id] = self._header_bytes(message)
        return results

    def fetch_full(self, message_ids: list[int]) -> dict[int, bytes]:
        ids = ",".join(str(item) for item in message_ids)
        self._record(f"FETCH {ids} (BODY.PEEK[])")
        self._require_session()
        self._raise_scripted_error("fetch")
        messages = self._current_record().get("messages") or []
        results: dict[int, bytes] = {}
        for message_id in message_ids:
            if 1 <= message_id <= len(messages):
                message = messages[message_id - 1]
                if not message.get("fetchError"):
                    results[message_id] = str(message.get("raw", "")).encode("utf-8")
        return results

    def logout(self) -> None:
        self._record("LOGOUT")
        self._connected = False
        self._logged_in = False
        self._current_folder = None
        self._raise_scripted_error("logout")


def read_setup_addresses(workspace: Path) -> list[str]:
    """Read configured sending addresses from profile/setup_state.json."""
    state_path = workspace / "profile" / "setup_state.json"
    if not state_path.is_file():
        raise AdapterDomainError("setup_missing")
    try:
        state = json.loads(state_path.read_text(encoding="utf-8-sig"))
    except Exception:
        raise AdapterDomainError("setup_invalid")
    if not isinstance(state, dict):
        raise AdapterDomainError("setup_invalid")
    raw_addresses = state.get("addresses")
    if raw_addresses is None:
        raise AdapterDomainError("no_configured_addresses")
    if not isinstance(raw_addresses, list):
        raise AdapterDomainError("setup_invalid")
    addresses: list[str] = []
    for item in raw_addresses:
        if not isinstance(item, str):
            continue
        text = item.strip()
        if not text:
            continue
        _, parsed = email.utils.parseaddr(text)
        address = (parsed or text).strip().lower()
        if address and address not in addresses:
            addresses.append(address)
    if not addresses:
        raise AdapterDomainError("no_configured_addresses")
    return addresses


def _validate_source_id(source_id: Any) -> str:
    if not isinstance(source_id, str) or not SOURCE_ID_PATTERN.match(source_id):
        raise AdapterDomainError("invalid_source_id")
    return source_id


def _validate_request(request: Any) -> dict[str, Any]:
    if not isinstance(request, dict):
        raise AdapterDomainError("invalid_settings")
    host = request.get("host")
    if not isinstance(host, str):
        raise AdapterDomainError("invalid_settings")
    host = host.strip()
    if (
        not host
        or len(host) > 255
        or any(ord(ch) < 32 or ord(ch) == 127 or ch.isspace() for ch in host)
    ):
        raise AdapterDomainError("invalid_settings")

    raw_port = request.get("port")
    if isinstance(raw_port, bool):
        raise AdapterDomainError("invalid_settings")
    if isinstance(raw_port, str) and raw_port.strip().isdigit():
        port = int(raw_port.strip())
    elif isinstance(raw_port, int):
        port = raw_port
    else:
        raise AdapterDomainError("invalid_settings")
    if port < 1 or port > 65535:
        raise AdapterDomainError("invalid_settings")

    security = request.get("security")
    if not isinstance(security, str):
        raise AdapterDomainError("invalid_settings")
    security = security.strip().lower()
    if security not in ALLOWED_SECURITY:
        raise AdapterDomainError("invalid_settings")

    username = request.get("username")
    if not isinstance(username, str):
        raise AdapterDomainError("invalid_settings")
    username = username.strip()
    if (
        not username
        or len(username) > 320
        or any(ord(ch) < 32 or ord(ch) == 127 for ch in username)
    ):
        raise AdapterDomainError("invalid_settings")

    password = request.get("password")
    if not isinstance(password, str):
        raise AdapterDomainError("missing_credentials")
    password = password.strip()
    if not password:
        raise AdapterDomainError("missing_credentials")
    if len(password) > 4096 or any(ord(ch) < 32 or ord(ch) == 127 for ch in password):
        raise AdapterDomainError("invalid_settings")

    return {
        "host": host,
        "port": port,
        "security": security,
        "username": username,
        "password": password,
    }


def _validate_selected_folders(raw: Any) -> list[str]:
    if raw is None:
        return []
    if not isinstance(raw, list):
        raise AdapterDomainError("invalid_settings")
    selected: list[str] = []
    for item in raw:
        if isinstance(item, str):
            name = item.strip()
            if name and name not in selected:
                selected.append(name)
    if not selected:
        raise AdapterDomainError("no_folders_selected")
    return selected


def _is_sent_folder(flags: list[str]) -> bool:
    return any(flag.strip().lower() == "\\sent" for flag in flags)


def _is_selectable(flags: list[str]) -> bool:
    blocked = {"\\noselect", "\\nonexistent"}
    return not any(flag.strip().lower() in blocked for flag in flags)


def _sent_candidates(
    folders: list[tuple[str, list[str]]],
) -> list[tuple[str, list[str]]]:
    return [
        (name, flags)
        for name, flags in folders
        if name and _is_selectable(flags) and _is_sent_folder(flags)
    ]


def _normalize_address(address: str) -> str:
    _, parsed = email.utils.parseaddr(address)
    return (parsed or "").strip().lower()


def header_from_addresses(raw: bytes | None) -> list[str]:
    if not raw:
        return []
    try:
        message = email.message_from_bytes(raw, policy=email.policy.default)
    except Exception:
        return []
    addresses: list[str] = []
    values = message.get_all("From") or []
    for _, address in email.utils.getaddresses([str(value) for value in values]):
        normalized = address.strip().lower()
        if normalized and "@" in normalized and normalized not in addresses:
            addresses.append(normalized)
    return addresses


def _header_matches(raw: bytes | None, configured: set[str]) -> bool:
    return any(address in configured for address in header_from_addresses(raw))


def _has_content(message: email.message.Message) -> bool:
    if message.is_multipart():
        for part in message.walk():
            if part.is_multipart():
                continue
            filename = part.get_filename()
            disposition = (part.get_content_disposition() or "").lower()
            if filename or disposition == "attachment":
                return True
            if part.get_content_maintype() == "text":
                payload = part.get_payload(decode=True)
                if isinstance(payload, bytes) and payload.strip():
                    return True
                if isinstance(payload, str) and payload.strip():
                    return True
        return False
    payload = message.get_payload(decode=True)
    if isinstance(payload, bytes):
        return bool(payload.strip())
    if isinstance(payload, str):
        return bool(payload.strip())
    return bool(payload)


def _logout_quietly(transport: ImapTransport, connected: bool) -> None:
    if not connected:
        return
    try:
        transport.logout()
    except Exception:
        pass


def _list_candidates(transport: ImapTransport) -> list[tuple[str, list[str]]]:
    folders = transport.list_folders()
    candidates = _sent_candidates(folders)
    if not candidates:
        raise AdapterDomainError("no_sent_candidates")
    return candidates


def preview_imap(workspace: Path, request: Any, transport: ImapTransport) -> dict:
    """Connect read-only and return Sent folder candidates with counts."""
    connection = _validate_request(request)
    addresses = read_setup_addresses(workspace)
    configured = set(addresses)
    connected = False
    try:
        try:
            transport.open(
                connection["host"],
                connection["port"],
                connection["security"],
                DEFAULT_TIMEOUT_SECONDS,
            )
            connected = True
            transport.login(connection["username"], connection["password"])
            candidates = _list_candidates(transport)
            folder_infos: list[dict] = []
            for name, _flags in candidates:
                total = transport.examine(name)
                matches = 0
                if total > 0:
                    headers = transport.fetch_headers(list(range(1, total + 1)))
                    for message_id in range(1, total + 1):
                        if _header_matches(headers.get(message_id), configured):
                            matches += 1
                folder_infos.append(
                    {
                        "folder": name,
                        "totalMessages": total,
                        "fromMatchMessages": matches,
                        "candidate": True,
                    }
                )
        except TransportError as error:
            raise AdapterDomainError(error.code)
        return {
            "status": "ok",
            "pstFileName": PREVIEW_LABEL,
            "configuredAddressCount": len(addresses),
            "folders": folder_infos,
            "candidateFolderCount": len(folder_infos),
            "candidateMessageCount": sum(
                info["fromMatchMessages"] for info in folder_infos
            ),
        }
    finally:
        _logout_quietly(transport, connected)


def import_imap(
    workspace: Path,
    request: Any,
    source_id: Any,
    selected_folders: Any,
    output_dir: Path,
    transport: ImapTransport,
) -> dict:
    """Read confirmed Sent folders read-only and write .eml + manifest to staging."""
    source_id = _validate_source_id(source_id)
    connection = _validate_request(request)
    addresses = read_setup_addresses(workspace)
    configured = set(addresses)
    selected = _validate_selected_folders(selected_folders)
    connected = False
    try:
        try:
            transport.open(
                connection["host"],
                connection["port"],
                connection["security"],
                DEFAULT_TIMEOUT_SECONDS,
            )
            connected = True
            transport.login(connection["username"], connection["password"])
            folders = transport.list_folders()
            candidates = _sent_candidates(folders)
            if not candidates:
                raise AdapterDomainError("no_sent_candidates")
            candidate_names = {name for name, _flags in candidates}
            known_names = {name for name, _flags in folders if name}
            for folder_name in selected:
                if folder_name in candidate_names:
                    continue
                if folder_name in known_names:
                    raise AdapterDomainError("not_sent_folder")
                raise AdapterDomainError("unknown_folder")

            output_dir.mkdir(parents=True, exist_ok=True)
            imported = 0
            skipped = 0
            dropped = 0
            skip_reasons: dict[str, int] = {}
            drop_reasons: dict[str, int] = {}
            manifest_rows: list[dict] = []

            def record_drop(folder: str, reason: str) -> None:
                nonlocal dropped
                dropped += 1
                drop_reasons[reason] = drop_reasons.get(reason, 0) + 1
                manifest_rows.append(
                    {
                        "source_id": source_id,
                        "eml_file": None,
                        "folder": folder,
                        "status": "dropped",
                        "reason": reason,
                    }
                )

            def record_skip(folder: str) -> None:
                nonlocal skipped
                skipped += 1
                skip_reasons["from_mismatch"] = skip_reasons.get("from_mismatch", 0) + 1
                manifest_rows.append(
                    {
                        "source_id": source_id,
                        "eml_file": None,
                        "folder": folder,
                        "status": "skipped",
                        "reason": "from_mismatch",
                    }
                )

            for folder_name in selected:
                total = transport.examine(folder_name)
                if total <= 0:
                    continue
                all_ids = list(range(1, total + 1))
                headers = transport.fetch_headers(all_ids)
                matching_ids: list[int] = []
                for message_id in all_ids:
                    header = headers.get(message_id)
                    if header is None:
                        record_drop(folder_name, "message_unreadable")
                        continue
                    if _header_matches(header, configured):
                        matching_ids.append(message_id)
                    else:
                        record_skip(folder_name)
                if not matching_ids:
                    continue
                full_messages = transport.fetch_full(matching_ids)
                for message_id in matching_ids:
                    raw = full_messages.get(message_id)
                    if not raw:
                        record_drop(folder_name, "message_unreadable")
                        continue
                    try:
                        parsed = email.message_from_bytes(
                            raw, policy=email.policy.default
                        )
                    except Exception:
                        record_drop(folder_name, "message_unreadable")
                        continue
                    if not _has_content(parsed):
                        record_drop(folder_name, "no_body")
                        continue
                    try:
                        file_name = f"msg-{imported + 1:04d}.eml"
                        (output_dir / file_name).write_bytes(raw)
                    except Exception:
                        record_drop(folder_name, "conversion_failed")
                        continue
                    imported += 1
                    manifest_rows.append(
                        {
                            "source_id": source_id,
                            "eml_file": file_name,
                            "folder": folder_name,
                            "status": "imported",
                            "reason": None,
                        }
                    )

            manifest_lines = [
                json.dumps(row, ensure_ascii=False, sort_keys=True)
                for row in manifest_rows
            ]
            (output_dir / MANIFEST_FILE_NAME).write_text(
                "\n".join(manifest_lines) + ("\n" if manifest_lines else ""),
                encoding="utf-8",
            )
        except TransportError as error:
            raise AdapterDomainError(error.code)
        return {
            "status": "ok",
            "sourceId": source_id,
            "imported": imported,
            "skipped": skipped,
            "dropped": dropped,
            "skipReasons": dict(sorted(skip_reasons.items())),
            "dropReasons": dict(sorted(drop_reasons.items())),
            "folders": selected,
            "emlDirectory": f"data/private/eml/{source_id}",
            "manifestPath": f"data/private/eml/{source_id}/{MANIFEST_FILE_NAME}",
        }
    finally:
        _logout_quietly(transport, connected)


def parse_args(argv: list[str] | None) -> tuple[str, dict[str, Any]]:
    args = list(sys.argv[1:] if argv is None else argv)
    if not args:
        raise AdapterDomainError("invalid_settings")
    command = args[0]
    if command not in ("preview", "import"):
        raise AdapterDomainError("invalid_settings")
    options: dict[str, Any] = {
        "workspace": None,
        "source_id": None,
        "output_dir": None,
        "fake_transport": None,
    }
    index = 1
    while index < len(args):
        token = args[index]
        if token in (
            "--workspace",
            "--source-id",
            "--output-dir",
            "--fake-transport",
        ):
            if index + 1 >= len(args):
                raise AdapterDomainError("invalid_settings")
            value = args[index + 1]
            index += 2
            if token == "--workspace":
                options["workspace"] = value
            elif token == "--source-id":
                options["source_id"] = value
            elif token == "--output-dir":
                options["output_dir"] = value
            else:
                options["fake_transport"] = value
            continue
        raise AdapterDomainError("invalid_settings")
    if not options["workspace"]:
        raise AdapterDomainError("invalid_settings")
    if command == "import":
        if not options["source_id"] or not options["output_dir"]:
            raise AdapterDomainError("invalid_settings")
    return command, options


def _read_request_from_stdin() -> Any:
    try:
        raw = sys.stdin.buffer.read().decode("utf-8")
        return json.loads(raw)
    except Exception:
        raise AdapterDomainError("invalid_settings")


def _make_transport(options: dict[str, Any]):
    fake_path = options.get("fake_transport")
    if fake_path:
        try:
            return ScriptedImapTransport.from_file(Path(fake_path))
        except TransportError as error:
            raise AdapterDomainError(error.code)
    return ImaplibTransport()


def main(argv: list[str] | None) -> int:
    try:
        command, options = parse_args(argv)
        workspace = Path(options["workspace"])
        request = _read_request_from_stdin()
        transport = _make_transport(options)
        if command == "preview":
            payload = preview_imap(workspace, request, transport)
        else:
            folders = request.get("folders") if isinstance(request, dict) else []
            payload = import_imap(
                workspace,
                request,
                options["source_id"],
                folders,
                Path(options["output_dir"]),
                transport,
            )
    except AdapterDomainError as error:
        safe_print(
            json.dumps(
                {"status": "error", "code": error.code},
                ensure_ascii=False,
                sort_keys=True,
            )
        )
        return 1
    safe_print(json.dumps(payload, ensure_ascii=False, sort_keys=True))
    return 0


if __name__ == "__main__":
    raise SystemExit(run_safely(main))
