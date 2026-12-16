"""Read-only Microsoft Graph Network Source Adapter: Sent Items -> .eml + manifest.

Contract (ADR 0004, ADR 0005): this adapter contacts Microsoft identity and
Microsoft Graph only when the user explicitly signs in, previews, or imports a
Microsoft 365 / Outlook.com Network Source. OAuth uses the device-code flow
against the ``common`` authority with scopes ``offline_access Mail.Read
User.Read``. Graph requests are GET-only under ``Mail.Read``: preview pages
metadata from the well-known ``sentitems`` folder, and import fetches raw MIME
from ``/me/messages/{id}/$value`` (never the folder-scoped ``$value`` shape),
filters messages whose ``From`` address matches the Workspace's configured
sending addresses, retries throttling (429/503) with backoff, and writes only
plain ``.eml`` files plus ``import_manifest.jsonl`` into the workflow-owned
``output_dir`` staging directory.

The HTTP transport is an injectable seam: production uses
:class:`UrllibGraphTransport` (stdlib ``urllib`` with TLS certificate
verification always enabled), while tests and the Rust workflow-seam contract
tests inject :class:`ScriptedGraphTransport`, a deterministic fake that records
methods, URLs, scopes, paging, token polls, and retries and never opens a
socket. The script accepts the test-only ``--fake-transport <scenario.json>``
flag for that hook; the production App never passes it.

Secrets (client device code, OAuth access/refresh tokens) never appear in
stdout/stderr, argv, environment variables, error text, command logs,
preview/import results, or Safe Zone metadata. The secret-bearing OAuth
commands (``device-start``, ``device-poll``, ``refresh``) receive a Rust-created
private ``--secret-out <file>`` path and write only secret JSON fields there;
stdout carries only safe status/state/account/expiry/interval fields. The
backend reads the file immediately and removes it on success and error, keeps
access tokens in memory, and stores refresh tokens only in Windows Credential
Manager.

Usage::

    python scripts/graph_adapter.py device-start --workspace <dir> --secret-out <file> [--fake-transport <file>]
    python scripts/graph_adapter.py device-poll --workspace <dir> --secret-out <file> [--fake-transport <file>]
    python scripts/graph_adapter.py refresh --workspace <dir> --secret-out <file> [--fake-transport <file>]
    python scripts/graph_adapter.py preview --workspace <dir> [--fake-transport <file>]
    python scripts/graph_adapter.py import --workspace <dir> --source-id <id> \
        --output-dir <staging-dir> [--fake-transport <file>]

All commands read a JSON request from stdin. Preview/import requests carry the
non-secret ``clientId`` and the in-memory ``accessToken`` supplied by the Rust
backend. ``import`` also carries ``folders`` (the confirmed Sent Items folder).
"""

from __future__ import annotations

import email
import email.message
import email.policy
import email.utils
import json
import os
import re
import socket
import ssl
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any, Callable, Protocol

SCRIPTS_DIR = Path(__file__).resolve().parent
if str(SCRIPTS_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPTS_DIR))

from safe_print import run_safely, safe_print  # noqa: E402

SOURCE_ID_PATTERN = re.compile(r"^[a-z0-9][a-z0-9_-]{1,63}$")
CLIENT_ID_PATTERN = re.compile(
    r"^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$"
)
DEFAULT_TIMEOUT_SECONDS = 30.0
PREVIEW_LABEL = "Microsoft 365 / Outlook.com (read-only)"
SENT_FOLDER_NAME = "Sent Items"
GRAPH_BASE_URL = "https://graph.microsoft.com/v1.0"
LOGIN_AUTHORITY = "https://login.microsoftonline.com/common"
DEVICE_CODE_URL = f"{LOGIN_AUTHORITY}/oauth2/v2.0/devicecode"
TOKEN_URL = f"{LOGIN_AUTHORITY}/oauth2/v2.0/token"
GRAPH_SCOPES = "offline_access Mail.Read User.Read"
DEVICE_CODE_GRANT_TYPE = "urn:ietf:params:oauth:grant-type:device_code"
PAGE_SIZE = 100
MAX_RETRIES = 4
BASE_BACKOFF_SECONDS = 0.5
MAX_BACKOFF_SECONDS = 30.0
MANIFEST_FILE_NAME = "import_manifest.jsonl"

TRANSPORT_ERROR_CODES = {"tls_failed", "network_timeout", "network_failed"}

ADMIN_CONSENT_MARKERS = (
    "aadsts65001",
    "aadsts90094",
    "admin consent",
    "admin approval",
    "admin_approval",
    "needs admin approval",
    "requires admin",
    "contact your administrator",
    "consent_required",
    "interaction_required",
)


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


@dataclass
class HttpResponse:
    status: int
    headers: dict[str, str]
    body: bytes


class GraphHttpTransport(Protocol):
    """HTTP seam implemented by production urllib and deterministic fakes."""

    def request(
        self,
        method: str,
        url: str,
        *,
        headers: dict[str, str] | None = None,
        data: bytes | None = None,
        timeout: float = DEFAULT_TIMEOUT_SECONDS,
    ) -> HttpResponse: ...


def _validate_client_id(value: Any) -> str:
    if not isinstance(value, str):
        raise AdapterDomainError("invalid_settings")
    trimmed = value.strip()
    if not CLIENT_ID_PATTERN.match(trimmed):
        raise AdapterDomainError("invalid_settings")
    return trimmed


def _require_secret(value: Any, code: str = "missing_credentials") -> str:
    if not isinstance(value, str):
        raise AdapterDomainError(code)
    if not value.strip() or len(value) > 16384:
        raise AdapterDomainError(code)
    return value


def _validate_source_id(source_id: Any) -> str:
    if not isinstance(source_id, str) or not SOURCE_ID_PATTERN.match(source_id):
        raise AdapterDomainError("invalid_source_id")
    return source_id


def _validate_access_token(request: dict[str, Any]) -> str:
    return _require_secret(request.get("accessToken"))


def _validate_refresh_token(request: dict[str, Any]) -> str:
    return _require_secret(request.get("refreshToken"))


def _post_form(
    transport: GraphHttpTransport,
    url: str,
    fields: dict[str, str],
    timeout: float = DEFAULT_TIMEOUT_SECONDS,
) -> HttpResponse:
    data = urllib.parse.urlencode(fields).encode("utf-8")
    try:
        return transport.request(
            "POST",
            url,
            headers={
                "Accept": "application/json",
                "Content-Type": "application/x-www-form-urlencoded",
            },
            data=data,
            timeout=timeout,
        )
    except TransportError as error:
        raise AdapterDomainError(error.code)
    except (TimeoutError, socket.timeout):
        raise AdapterDomainError("network_timeout")
    except OSError:
        raise AdapterDomainError("network_failed")


def _parse_json_body(body: bytes) -> Any:
    try:
        return json.loads(body.decode("utf-8"))
    except Exception:
        raise AdapterDomainError("malformed_output")


def _oauth_payload(body: bytes) -> tuple[str, str]:
    try:
        payload = json.loads(body.decode("utf-8"))
    except Exception:
        return "", ""
    if not isinstance(payload, dict):
        return "", ""
    return str(payload.get("error") or "").strip().lower(), str(
        payload.get("error_description") or ""
    ).strip().lower()


def _has_admin_marker(text: str) -> bool:
    return any(marker in text for marker in ADMIN_CONSENT_MARKERS)


def _map_device_start_error(status: int, error: str, description: str) -> str:
    text = f"{error} {description}".lower()
    if _has_admin_marker(text):
        return "admin_consent_required"
    if error in ("invalid_client", "unauthorized_client") or "aadsts700016" in text:
        return "invalid_client"
    if status in (429, 503):
        return "rate_limited"
    if status >= 500:
        return "network_failed"
    return "invalid_client"


def _map_device_poll_error(status: int, error: str, description: str) -> str:
    text = f"{error} {description}".lower()
    if error == "authorization_pending":
        return "authorization_pending"
    if error == "slow_down":
        return "slow_down"
    if _has_admin_marker(text):
        return "admin_consent_required"
    if error in ("expired_token", "expired") or "aadsts70019" in text:
        return "sign_in_expired"
    if error in ("authorization_declined", "access_denied"):
        return "sign_in_declined"
    if error in ("invalid_client", "unauthorized_client") or "aadsts700016" in text:
        return "invalid_client"
    if status in (429, 503):
        return "rate_limited"
    if status >= 500:
        return "network_failed"
    return "auth_failed"


def _map_refresh_error(status: int, error: str, description: str) -> str:
    text = f"{error} {description}".lower()
    if _has_admin_marker(text):
        return "admin_consent_required"
    if error in ("invalid_client", "unauthorized_client") or "aadsts700016" in text:
        return "invalid_client"
    if status in (429, 503):
        return "rate_limited"
    if status >= 500:
        return "network_failed"
    return "credential_expired"


def request_device_code(transport: GraphHttpTransport, client_id: Any) -> dict[str, Any]:
    """Start the OAuth device-code flow against the common authority."""
    validated = _validate_client_id(client_id)
    response = _post_form(
        transport,
        DEVICE_CODE_URL,
        {"client_id": validated, "scope": GRAPH_SCOPES},
    )
    if response.status != 200:
        error, description = _oauth_payload(response.body)
        raise AdapterDomainError(
            _map_device_start_error(response.status, error, description)
        )
    payload = _parse_json_body(response.body)
    if not isinstance(payload, dict):
        raise AdapterDomainError("malformed_output")
    device_code = payload.get("device_code")
    user_code = payload.get("user_code")
    verification_uri = payload.get("verification_uri") or payload.get("verification_url")
    if not all(isinstance(value, str) and value.strip() for value in (device_code, user_code, verification_uri)):
        raise AdapterDomainError("malformed_output")
    try:
        expires_in = int(payload.get("expires_in", 900))
        interval = int(payload.get("interval", 5))
    except (TypeError, ValueError):
        raise AdapterDomainError("malformed_output")
    return {
        "device_code": device_code.strip(),
        "user_code": user_code.strip(),
        "verification_uri": verification_uri.strip(),
        "expires_in": max(1, expires_in),
        "interval": max(1, interval),
    }


def poll_device_code_once(
    transport: GraphHttpTransport,
    client_id: Any,
    device_code: Any,
) -> dict[str, Any]:
    """Perform one token poll for a pending device code."""
    validated = _validate_client_id(client_id)
    code = _require_secret(device_code, "sign_in_expired")
    response = _post_form(
        transport,
        TOKEN_URL,
        {
            "grant_type": DEVICE_CODE_GRANT_TYPE,
            "client_id": validated,
            "device_code": code,
        },
    )
    if response.status == 200:
        payload = _parse_json_body(response.body)
        if not isinstance(payload, dict):
            raise AdapterDomainError("malformed_output")
        access_token = payload.get("access_token")
        refresh_token = payload.get("refresh_token")
        if not isinstance(access_token, str) or not access_token.strip():
            raise AdapterDomainError("malformed_output")
        if not isinstance(refresh_token, str) or not refresh_token.strip():
            raise AdapterDomainError("malformed_output")
        try:
            expires_in = int(payload.get("expires_in", 3600))
        except (TypeError, ValueError):
            expires_in = 3600
        return {
            "state": "approved",
            "access_token": access_token,
            "refresh_token": refresh_token,
            "expires_in": max(1, expires_in),
        }
    error, description = _oauth_payload(response.body)
    code = _map_device_poll_error(response.status, error, description)
    if code == "authorization_pending":
        return {"state": "pending"}
    if code == "slow_down":
        return {"state": "slow_down"}
    raise AdapterDomainError(code)


def fetch_account_identifier(
    transport: GraphHttpTransport,
    access_token: Any,
    *,
    sleep: Callable[[float], None] = time.sleep,
) -> str:
    """Read the signed-in account identifier from Graph /me (non-secret profile data)."""
    token = _require_secret(access_token)
    response = _graph_get(
        transport,
        f"{GRAPH_BASE_URL}/me?$select=mail,userPrincipalName",
        token,
        sleep=sleep,
        expect_json=True,
    )
    payload = _parse_json_body(response.body)
    if not isinstance(payload, dict):
        raise AdapterDomainError("malformed_output")
    account = payload.get("mail") or payload.get("userPrincipalName")
    if not isinstance(account, str) or not account.strip():
        raise AdapterDomainError("malformed_output")
    normalized = account.strip()
    if len(normalized) > 320 or any(ord(ch) < 32 or ord(ch) == 127 for ch in normalized):
        raise AdapterDomainError("malformed_output")
    return normalized


def refresh_access_token(
    transport: GraphHttpTransport,
    client_id: Any,
    refresh_token: Any,
) -> dict[str, Any]:
    """Exchange a stored refresh token for an access token (and possible rotation)."""
    validated = _validate_client_id(client_id)
    refresh = _require_secret(refresh_token)
    response = _post_form(
        transport,
        TOKEN_URL,
        {
            "grant_type": "refresh_token",
            "client_id": validated,
            "refresh_token": refresh,
            "scope": GRAPH_SCOPES,
        },
    )
    if response.status == 200:
        payload = _parse_json_body(response.body)
        if not isinstance(payload, dict):
            raise AdapterDomainError("malformed_output")
        access_token = payload.get("access_token")
        if not isinstance(access_token, str) or not access_token.strip():
            raise AdapterDomainError("malformed_output")
        rotated = payload.get("refresh_token")
        if not isinstance(rotated, str) or not rotated.strip():
            rotated = refresh
        try:
            expires_in = int(payload.get("expires_in", 3600))
        except (TypeError, ValueError):
            expires_in = 3600
        return {
            "access_token": access_token,
            "refresh_token": rotated,
            "expires_in": max(1, expires_in),
        }
    error, description = _oauth_payload(response.body)
    raise AdapterDomainError(_map_refresh_error(response.status, error, description))


def poll_until_approved(
    transport: GraphHttpTransport,
    client_id: Any,
    device_code: Any,
    interval: int,
    *,
    sleep: Callable[[float], None] = time.sleep,
    is_cancelled: Callable[[], bool] | None = None,
    max_polls: int | None = None,
    fetch_account: bool = True,
) -> dict[str, Any]:
    """Poll the token endpoint until approval, cancellation, or a safe error.

    Handles ``authorization_pending`` by waiting the current interval and
    ``slow_down`` by adding 5 seconds to the interval before waiting. The Rust
    backend drives single polls from the UI to keep cancellation responsive;
    this helper documents and tests the full polling semantics.
    """
    current_interval = max(1, int(interval))
    polls = 0
    while max_polls is None or polls < max_polls:
        if is_cancelled is not None and is_cancelled():
            raise AdapterDomainError("sign_in_cancelled")
        polls += 1
        result = poll_device_code_once(transport, client_id, device_code)
        if result["state"] == "approved":
            account = None
            if fetch_account:
                account = fetch_account_identifier(
                    transport, result["access_token"], sleep=sleep
                )
            return {
                "state": "approved",
                "access_token": result["access_token"],
                "refresh_token": result["refresh_token"],
                "expires_in": result["expires_in"],
                "account": account,
            }
        if result["state"] == "slow_down":
            current_interval += 5
        sleep(float(current_interval))
    raise AdapterDomainError("sign_in_expired")


def _response_header(response: HttpResponse, name: str) -> str | None:
    wanted = name.lower()
    for key, value in (response.headers or {}).items():
        if str(key).lower() == wanted:
            return str(value)
    return None


def _retry_delay(attempt: int, response: HttpResponse) -> float:
    delay = BASE_BACKOFF_SECONDS * (2**attempt)
    retry_after = _response_header(response, "Retry-After")
    if retry_after:
        text = retry_after.strip()
        if text.isdigit():
            delay = max(delay, float(int(text)))
    return min(delay, MAX_BACKOFF_SECONDS)


def _validate_graph_url(url: str) -> str:
    parsed = urllib.parse.urlsplit(url)
    if (
        parsed.scheme != "https"
        or parsed.hostname != "graph.microsoft.com"
        or not parsed.path.startswith("/v1.0/")
    ):
        raise AdapterDomainError("malformed_output")
    return url


def _graph_get(
    transport: GraphHttpTransport,
    url: str,
    access_token: str,
    *,
    sleep: Callable[[float], None],
    expect_json: bool = True,
    allow_not_found: bool = False,
) -> HttpResponse:
    _validate_graph_url(url)
    attempt = 0
    while True:
        try:
            response = transport.request(
                "GET",
                url,
                headers={
                    "Authorization": f"Bearer {access_token}",
                    "Accept": "application/json" if expect_json else "*/*",
                },
                timeout=DEFAULT_TIMEOUT_SECONDS,
            )
        except TransportError as error:
            raise AdapterDomainError(error.code)
        except (TimeoutError, socket.timeout):
            raise AdapterDomainError("network_timeout")
        except OSError:
            raise AdapterDomainError("network_failed")
        if response.status in (429, 503):
            if attempt >= MAX_RETRIES:
                raise AdapterDomainError("rate_limited")
            sleep(_retry_delay(attempt, response))
            attempt += 1
            continue
        if response.status == 401:
            raise AdapterDomainError("credential_expired")
        if response.status == 403:
            raise AdapterDomainError("admin_consent_required")
        if response.status == 404 and allow_not_found:
            return response
        if response.status == 404:
            raise AdapterDomainError("no_sent_candidates")
        if response.status < 200 or response.status >= 300:
            raise AdapterDomainError("network_failed")
        return response


def _graph_get_json(
    transport: GraphHttpTransport,
    url: str,
    access_token: str,
    *,
    sleep: Callable[[float], None],
) -> dict[str, Any]:
    response = _graph_get(
        transport, url, access_token, sleep=sleep, expect_json=True
    )
    payload = _parse_json_body(response.body)
    if not isinstance(payload, dict):
        raise AdapterDomainError("malformed_output")
    return payload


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
        if address and "@" in address and address not in addresses:
            addresses.append(address)
    if not addresses:
        raise AdapterDomainError("no_configured_addresses")
    return addresses


def _normalize_address(value: str) -> str:
    _, parsed = email.utils.parseaddr(value)
    return (parsed or "").strip().lower()


def message_from_address(message: dict[str, Any]) -> str:
    """Extract the normalized From address from Graph message metadata."""
    from_obj = message.get("from")
    if isinstance(from_obj, dict):
        email_obj = from_obj.get("emailAddress")
        if isinstance(email_obj, dict):
            raw = email_obj.get("address")
            if isinstance(raw, str):
                return _normalize_address(raw)
    return ""


def _next_link(payload: dict[str, Any]) -> str | None:
    next_link = payload.get("@odata.nextLink")
    if next_link is None:
        return None
    if not isinstance(next_link, str) or not next_link.strip():
        raise AdapterDomainError("malformed_output")
    return _validate_graph_url(next_link.strip())


def _metadata_messages(payload: dict[str, Any]) -> list[dict[str, Any]]:
    values = payload.get("value")
    if not isinstance(values, list):
        raise AdapterDomainError("malformed_output")
    messages: list[dict[str, Any]] = []
    for item in values:
        if not isinstance(item, dict):
            raise AdapterDomainError("malformed_output")
        messages.append(item)
    return messages


SENT_ITEMS_URL = (
    f"{GRAPH_BASE_URL}/me/mailFolders/sentitems/messages"
    f"?$select=id,from&$top={PAGE_SIZE}"
)


def preview_graph(
    workspace: Path,
    request: Any,
    transport: GraphHttpTransport,
    *,
    sleep: Callable[[float], None] = time.sleep,
) -> dict[str, Any]:
    """Page Sent Items metadata and compute total and From-match counts."""
    if not isinstance(request, dict):
        raise AdapterDomainError("invalid_settings")
    _validate_client_id(request.get("clientId"))
    access_token = _validate_access_token(request)
    addresses = read_setup_addresses(workspace)
    configured = set(addresses)
    total = 0
    matches = 0
    url: str | None = SENT_ITEMS_URL
    seen: set[str] = set()
    while url:
        if url in seen:
            raise AdapterDomainError("malformed_output")
        seen.add(url)
        payload = _graph_get_json(transport, url, access_token, sleep=sleep)
        for item in _metadata_messages(payload):
            total += 1
            if message_from_address(item) in configured:
                matches += 1
        url = _next_link(payload)
    folder_infos = [
        {
            "folder": SENT_FOLDER_NAME,
            "totalMessages": total,
            "fromMatchMessages": matches,
            "candidate": True,
        }
    ]
    return {
        "status": "ok",
        "pstFileName": PREVIEW_LABEL,
        "configuredAddressCount": len(addresses),
        "folders": folder_infos,
        "candidateFolderCount": 1,
        "candidateMessageCount": matches,
        "totalMessageCount": total,
        "fromMatchMessageCount": matches,
    }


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


def _validate_selected_folders(raw: Any) -> list[str]:
    if raw is None:
        raise AdapterDomainError("no_folders_selected")
    if not isinstance(raw, list):
        raise AdapterDomainError("invalid_settings")
    selected: list[str] = []
    for item in raw:
        if not isinstance(item, str):
            continue
        name = item.strip()
        if name and name not in selected:
            selected.append(name)
    if not selected:
        raise AdapterDomainError("no_folders_selected")
    for name in selected:
        if name != SENT_FOLDER_NAME:
            raise AdapterDomainError("not_sent_folder")
    return [SENT_FOLDER_NAME] if selected else []


def _fetch_mime(
    transport: GraphHttpTransport,
    message_id: str,
    access_token: str,
    *,
    sleep: Callable[[float], None],
) -> bytes | None:
    quoted = urllib.parse.quote(message_id, safe="")
    url = f"{GRAPH_BASE_URL}/me/messages/{quoted}/$value"
    response = _graph_get(
        transport,
        url,
        access_token,
        sleep=sleep,
        expect_json=False,
        allow_not_found=True,
    )
    if response.status == 404:
        return None
    return response.body


def import_graph(
    workspace: Path,
    request: Any,
    source_id: Any,
    selected_folders: Any,
    output_dir: Path,
    transport: GraphHttpTransport,
    *,
    sleep: Callable[[float], None] = time.sleep,
) -> dict[str, Any]:
    """Read confirmed Sent Items and write .eml + manifest into staging."""
    source_id = _validate_source_id(source_id)
    if not isinstance(request, dict):
        raise AdapterDomainError("invalid_settings")
    _validate_client_id(request.get("clientId"))
    access_token = _validate_access_token(request)
    addresses = read_setup_addresses(workspace)
    configured = set(addresses)
    selected = _validate_selected_folders(selected_folders)

    manifest_rows: list[dict[str, Any]] = []
    imported = 0
    skipped = 0
    dropped = 0
    skip_reasons: dict[str, int] = {}
    drop_reasons: dict[str, int] = {}

    def record_skip() -> None:
        nonlocal skipped
        skipped += 1
        skip_reasons["from_mismatch"] = skip_reasons.get("from_mismatch", 0) + 1
        manifest_rows.append(
            {
                "source_id": source_id,
                "eml_file": None,
                "folder": SENT_FOLDER_NAME,
                "status": "skipped",
                "reason": "from_mismatch",
            }
        )

    def record_drop(reason: str) -> None:
        nonlocal dropped
        dropped += 1
        drop_reasons[reason] = drop_reasons.get(reason, 0) + 1
        manifest_rows.append(
            {
                "source_id": source_id,
                "eml_file": None,
                "folder": SENT_FOLDER_NAME,
                "status": "dropped",
                "reason": reason,
            }
        )

    url: str | None = SENT_ITEMS_URL
    seen: set[str] = set()
    while url:
        if url in seen:
            raise AdapterDomainError("malformed_output")
        seen.add(url)
        payload = _graph_get_json(transport, url, access_token, sleep=sleep)
        for item in _metadata_messages(payload):
            if message_from_address(item) not in configured:
                record_skip()
                continue
            raw_id = item.get("id")
            message_id = raw_id.strip() if isinstance(raw_id, str) else ""
            if not message_id:
                record_drop("message_unreadable")
                continue
            raw = _fetch_mime(
                transport, message_id, access_token, sleep=sleep
            )
            if not raw:
                record_drop("message_unreadable")
                continue
            try:
                parsed = email.message_from_bytes(raw, policy=email.policy.default)
            except Exception:
                record_drop("message_unreadable")
                continue
            if not _has_content(parsed):
                record_drop("no_body")
                continue
            try:
                output_dir.mkdir(parents=True, exist_ok=True)
                file_name = f"msg-{imported + 1:04d}.eml"
                (output_dir / file_name).write_bytes(raw)
            except Exception:
                record_drop("conversion_failed")
                continue
            imported += 1
            manifest_rows.append(
                {
                    "source_id": source_id,
                    "eml_file": file_name,
                    "folder": SENT_FOLDER_NAME,
                    "status": "imported",
                    "reason": None,
                }
            )
        url = _next_link(payload)

    output_dir.mkdir(parents=True, exist_ok=True)
    manifest_lines = [
        json.dumps(row, ensure_ascii=False, sort_keys=True) for row in manifest_rows
    ]
    (output_dir / MANIFEST_FILE_NAME).write_text(
        "\n".join(manifest_lines) + ("\n" if manifest_lines else ""),
        encoding="utf-8",
    )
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


class UrllibGraphTransport:
    """Production stdlib HTTP transport with TLS certificate verification always on."""

    def __init__(self, timeout: float = DEFAULT_TIMEOUT_SECONDS) -> None:
        self.timeout = timeout

    @staticmethod
    def _tls_context() -> ssl.SSLContext:
        context = ssl.create_default_context()
        context.check_hostname = True
        context.verify_mode = ssl.CERT_REQUIRED
        return context

    def request(
        self,
        method: str,
        url: str,
        *,
        headers: dict[str, str] | None = None,
        data: bytes | None = None,
        timeout: float = DEFAULT_TIMEOUT_SECONDS,
    ) -> HttpResponse:
        request = urllib.request.Request(
            url, data=data, headers=dict(headers or {}), method=method
        )
        context = self._tls_context()
        try:
            with urllib.request.urlopen(
                request, timeout=timeout or self.timeout, context=context
            ) as response:
                status = getattr(response, "status", response.getcode())
                response_headers = {
                    str(key).lower(): str(value)
                    for key, value in dict(response.headers.items()).items()
                }
                return HttpResponse(int(status), response_headers, response.read())
        except urllib.error.HTTPError as error:
            try:
                body = error.read()
            except Exception:
                body = b""
            error_headers = getattr(error, "headers", None)
            response_headers = (
                {
                    str(key).lower(): str(value)
                    for key, value in dict(error_headers.items()).items()
                }
                if error_headers
                else {}
            )
            return HttpResponse(int(error.code), response_headers, body)
        except (TimeoutError, socket.timeout):
            raise TransportError("network_timeout")
        except urllib.error.URLError as error:
            reason = error.reason
            if isinstance(reason, (TimeoutError, socket.timeout)):
                raise TransportError("network_timeout")
            if isinstance(reason, (ssl.SSLCertVerificationError, ssl.SSLError)):
                raise TransportError("tls_failed")
            raise TransportError("network_failed")
        except ssl.SSLCertVerificationError:
            raise TransportError("tls_failed")
        except ssl.SSLError:
            raise TransportError("tls_failed")
        except OSError:
            raise TransportError("network_failed")


_DEVICE_POLL_ERROR_RESPONSES = {
    "pending": (400, {"error": "authorization_pending"}),
    "slow_down": (400, {"error": "slow_down"}),
    "expired": (
        400,
        {
            "error": "expired_token",
            "error_description": "AADSTS70019: The device code expired.",
        },
    ),
    "expired_token": (
        400,
        {
            "error": "expired_token",
            "error_description": "AADSTS70019: The device code expired.",
        },
    ),
    "declined": (400, {"error": "authorization_declined"}),
    "authorization_declined": (400, {"error": "authorization_declined"}),
    "access_denied": (400, {"error": "access_denied"}),
    "invalid_client": (
        400,
        {
            "error": "invalid_client",
            "error_description": "AADSTS700016: Application not found in the directory.",
        },
    ),
    "admin_consent_required": (
        400,
        {
            "error": "invalid_grant",
            "error_description": "AADSTS65001: The user or administrator has not consented to use the application.",
        },
    ),
    "consent_required": (400, {"error": "consent_required"}),
    "malformed": (200, {"unexpected": True}),
}


def _scripted_error_response(item: str) -> tuple[int, dict[str, Any]]:
    if item in _DEVICE_POLL_ERROR_RESPONSES:
        return _DEVICE_POLL_ERROR_RESPONSES[item]
    return (400, {"error": item})


class ScriptedGraphTransport:
    """Deterministic test-only fake HTTP transport (no sockets or DNS).

    Loaded from a JSON scenario via ``--fake-transport`` for Rust
    workflow-seam contract tests, or constructed directly in Python tests. It
    records methods, URLs, scopes, grant types, and retry sleeps, but never
    records client IDs, device codes, tokens, addresses, or mail content.
    """

    def __init__(self, scenario: dict[str, Any]) -> None:
        self.scenario = scenario
        self.expected = scenario.get("expected") or {}
        self.command_log = scenario.get("commandLog")
        self.state_file = scenario.get("stateFile")
        self.commands: list[str] = []
        self._poll_index = 0
        self._metadata_attempts = 0
        self._mime_attempts: dict[str, int] = {}
        self._refresh_attempts = 0
        if isinstance(self.state_file, str) and self.state_file:
            try:
                state = json.loads(Path(self.state_file).read_text(encoding="utf-8"))
                if isinstance(state, dict):
                    self._poll_index = int(state.get("pollIndex", 0))
            except Exception:
                self._poll_index = 0

    @classmethod
    def from_file(cls, path: Path) -> "ScriptedGraphTransport":
        try:
            payload = json.loads(path.read_text(encoding="utf-8"))
        except Exception:
            raise TransportError("network_failed")
        if not isinstance(payload, dict):
            raise TransportError("network_failed")
        return cls(payload)

    def _record(self, line: str) -> None:
        self.commands.append(line)
        if isinstance(self.command_log, str) and self.command_log:
            try:
                with open(self.command_log, "a", encoding="utf-8") as handle:
                    handle.write(line + "\n")
            except OSError:
                pass

    def record_sleep(self, seconds: float) -> None:
        self._record(f"SLEEP {seconds:g}")

    def _save_poll_index(self) -> None:
        if isinstance(self.state_file, str) and self.state_file:
            try:
                Path(self.state_file).write_text(
                    json.dumps({"pollIndex": self._poll_index}),
                    encoding="utf-8",
                )
            except OSError:
                pass

    def _json_response(
        self,
        status: int,
        payload: dict[str, Any],
        headers: dict[str, str] | None = None,
    ) -> HttpResponse:
        body = json.dumps(payload, ensure_ascii=False).encode("utf-8")
        merged = {"content-type": "application/json"}
        if headers:
            merged.update({key.lower(): value for key, value in headers.items()})
        return HttpResponse(status, merged, body)

    def _device_fields(self) -> dict[str, Any]:
        return {
            "device_code": self.scenario.get("deviceCode", "synthetic-device-code"),
            "user_code": self.scenario.get("userCode", "ABCD-EFGH"),
            "verification_uri": self.scenario.get(
                "verificationUri", "https://microsoft.com/devicelogin"
            ),
            "expires_in": self.scenario.get("expiresIn", 900),
            "interval": self.scenario.get("interval", 5),
            "message": "To sign in, use a web browser to open the page and enter the code.",
        }

    def _graph_message(self, message: dict[str, Any]) -> dict[str, Any]:
        sender = str(message.get("from", ""))
        return {
            "id": message.get("id", ""),
            "from": {
                "emailAddress": {
                    "name": sender.split("<", 1)[0].strip(),
                    "address": sender,
                }
            },
        }

    def _next_link_for_page(self, page_index: int) -> str:
        if self.scenario.get("loopNextLink"):
            return (
                f"{GRAPH_BASE_URL}/me/mailFolders/sentitems/messages"
                f"?$select=id,from&$top={PAGE_SIZE}"
            )
        custom = self.scenario.get("nextLink")
        if isinstance(custom, str) and custom:
            return custom
        return (
            f"{GRAPH_BASE_URL}/me/mailFolders/sentitems/messages"
            f"?$skiptoken=page-{page_index + 2}"
        )

    def _all_messages(self) -> list[dict[str, Any]]:
        pages = self.scenario.get("pages")
        if pages is None:
            pages = [self.scenario.get("messages") or []]
        messages: list[dict[str, Any]] = []
        for page in pages:
            if isinstance(page, list):
                for item in page:
                    if isinstance(item, dict):
                        messages.append(item)
        return messages

    def _find_message(self, message_id: str) -> dict[str, Any] | None:
        for message in self._all_messages():
            if str(message.get("id", "")) == message_id:
                return message
        return None

    def _graph_get(self, url: str) -> HttpResponse:
        parsed = urllib.parse.urlsplit(url)
        path = parsed.path
        query = urllib.parse.parse_qs(parsed.query)
        if path == "/v1.0/me":
            status = self.scenario.get("accountStatus")
            if isinstance(status, int) and status != 200:
                return self._json_response(status, {"error": {"code": "AccessDenied"}})
            account = self.scenario.get("account", "mira@example.com")
            return self._json_response(
                200,
                {"mail": account, "userPrincipalName": account},
            )
        if path == "/v1.0/me/mailFolders/sentitems/messages":
            raw_override = self.scenario.get("rawMetadataResponse")
            if isinstance(raw_override, bytes):
                return HttpResponse(200, {"content-type": "application/json"}, raw_override)
            metadata_statuses = self.scenario.get("metadataStatuses") or []
            if self._metadata_attempts < len(metadata_statuses):
                status = int(metadata_statuses[self._metadata_attempts])
                self._metadata_attempts += 1
                headers = {}
                if status == 429:
                    retry_after = self.scenario.get("retryAfter")
                    if retry_after is not None:
                        headers["Retry-After"] = str(retry_after)
                return self._json_response(status, {"error": {"code": "Throttled"}}, headers)
            graph_status = self.scenario.get("graphStatus")
            if isinstance(graph_status, int) and graph_status != 200:
                return self._json_response(graph_status, {"error": {"code": "GraphError"}})
            pages = self.scenario.get("pages")
            if pages is None:
                pages = [self.scenario.get("messages") or []]
            page_text = (query.get("$skiptoken") or [""])[0]
            page_index = 0
            if page_text.startswith("page-"):
                try:
                    page_index = max(0, int(page_text.split("-", 1)[1]) - 1)
                except ValueError:
                    page_index = 0
            if page_index >= len(pages):
                page_index = 0
            page = pages[page_index] if pages else []
            values = [
                self._graph_message(item)
                for item in page
                if isinstance(item, dict)
            ]
            body: dict[str, Any] = {"value": values}
            if page_index + 1 < len(pages) or self.scenario.get("loopNextLink"):
                body["@odata.nextLink"] = self._next_link_for_page(page_index)
            return self._json_response(200, body)
        match = re.match(r"^/v1\.0/me/messages/([^/]+)/\$value$", path)
        if match:
            message_id = urllib.parse.unquote(match.group(1))
            message = self._find_message(message_id)
            if message is None:
                return HttpResponse(404, {}, b"")
            graph_status = self.scenario.get("graphStatus")
            if isinstance(graph_status, int) and graph_status != 200:
                return self._json_response(graph_status, {"error": {"code": "GraphError"}})
            throttle = message.get("throttle") or []
            attempts = self._mime_attempts.get(message_id, 0)
            if attempts < len(throttle):
                status = int(throttle[attempts])
                self._mime_attempts[message_id] = attempts + 1
                headers = {}
                if status == 429:
                    retry_after = message.get("retryAfter")
                    if retry_after is not None:
                        headers["Retry-After"] = str(retry_after)
                return self._json_response(status, {"error": {"code": "Throttled"}}, headers)
            fetch_status = message.get("fetchStatus")
            if isinstance(fetch_status, int) and fetch_status != 200:
                return self._json_response(fetch_status, {"error": {"code": "FetchError"}})
            raw = message.get("raw")
            raw_bytes = raw.encode("utf-8") if isinstance(raw, str) else b""
            return HttpResponse(
                200,
                {"content-type": "message/rfc822"},
                raw_bytes,
            )
        return self._json_response(404, {"error": {"code": "NotFound"}})

    def request(
        self,
        method: str,
        url: str,
        *,
        headers: dict[str, str] | None = None,
        data: bytes | None = None,
        timeout: float = DEFAULT_TIMEOUT_SECONDS,
    ) -> HttpResponse:
        upper = method.upper()
        if upper == "POST" and url == DEVICE_CODE_URL:
            form = urllib.parse.parse_qs((data or b"").decode("utf-8"))
            scope = (form.get("scope") or [""])[0]
            self._record(f"POST {url} scope={scope}")
            if self.scenario.get("deviceStartError"):
                status, payload = _scripted_error_response(
                    str(self.scenario["deviceStartError"])
                )
                if self.scenario["deviceStartError"] == "rate_limited":
                    return self._json_response(429, {"error": "temporarily_unavailable"})
                return self._json_response(status, payload)
            return self._json_response(200, self._device_fields())
        if upper == "POST" and url == TOKEN_URL:
            form = urllib.parse.parse_qs((data or b"").decode("utf-8"))
            grant_type = (form.get("grant_type") or [""])[0]
            if grant_type == DEVICE_CODE_GRANT_TYPE:
                self._record(f"POST {url} grant_type=device_code")
                expected_client = self.scenario.get("clientId")
                if expected_client and (form.get("client_id") or [""])[0] != expected_client:
                    return self._json_response(400, {"error": "invalid_client"})
                results = self.scenario.get("pollResults") or ["approved"]
                index = min(self._poll_index, len(results) - 1)
                item = results[index]
                self._poll_index += 1
                self._save_poll_index()
                if item == "approved":
                    access_token = self.scenario.get("accessToken", ACCESS_TOKEN_DEFAULT)
                    refresh_token = self.scenario.get("refreshToken", REFRESH_TOKEN_DEFAULT)
                    return self._json_response(
                        200,
                        {
                            "token_type": "Bearer",
                            "scope": GRAPH_SCOPES,
                            "expires_in": self.scenario.get("tokenExpiresIn", 3600),
                            "access_token": access_token,
                            "refresh_token": refresh_token,
                        },
                    )
                status, payload = _scripted_error_response(str(item))
                return self._json_response(status, payload)
            if grant_type == "refresh_token":
                scope = (form.get("scope") or [""])[0]
                self._record(f"POST {url} grant_type=refresh_token scope={scope}")
                expected_client = self.scenario.get("clientId")
                if expected_client and (form.get("client_id") or [""])[0] != expected_client:
                    return self._json_response(400, {"error": "invalid_client"})
                expected_refresh = self.scenario.get("expectedRefreshToken")
                if (
                    expected_refresh is not None
                    and (form.get("refresh_token") or [""])[0] != expected_refresh
                ):
                    return self._json_response(400, {"error": "invalid_grant"})
                refresh_status = self.scenario.get("refreshStatus")
                if isinstance(refresh_status, int) and refresh_status != 200:
                    return self._json_response(
                        refresh_status, {"error": "temporarily_unavailable"}
                    )
                refresh_error = self.scenario.get("refreshError")
                if refresh_error:
                    status, payload = _scripted_error_response(str(refresh_error))
                    return self._json_response(status, payload)
                override = self.scenario.get("refreshResponse")
                if isinstance(override, dict):
                    access_token = override.get("accessToken", self.scenario.get("accessToken"))
                    refresh_token = override.get(
                        "refreshToken", self.scenario.get("refreshToken")
                    )
                    expires_in = override.get("expiresIn", 3600)
                else:
                    access_token = self.scenario.get("accessToken")
                    refresh_token = self.scenario.get("refreshToken")
                    expires_in = self.scenario.get("tokenExpiresIn", 3600)
                return self._json_response(
                    200,
                    {
                        "token_type": "Bearer",
                        "scope": GRAPH_SCOPES,
                        "expires_in": expires_in,
                        "access_token": access_token,
                        "refresh_token": refresh_token,
                    },
                )
            return self._json_response(400, {"error": "unsupported_grant_type"})
        self._record(f"{upper} {url}")
        if upper != "GET":
            return self._json_response(405, {"error": {"code": "MethodNotAllowed"}})
        if not url.startswith(GRAPH_BASE_URL):
            return self._json_response(404, {"error": {"code": "NotFound"}})
        return self._graph_get(url)


ACCESS_TOKEN_DEFAULT = "synthetic-graph-access-token-9a1b"
REFRESH_TOKEN_DEFAULT = "synthetic-graph-refresh-token-4c7d"


def _write_secret_payload(path_value: Any, secrets: dict[str, Any]) -> None:
    """Write secret JSON fields to the private Rust-created channel file."""
    if not isinstance(path_value, str) or not path_value.strip():
        raise AdapterDomainError("invalid_settings")
    data = json.dumps(secrets, ensure_ascii=False, sort_keys=True).encode("utf-8")
    flags = os.O_WRONLY | os.O_CREAT | os.O_TRUNC
    try:
        descriptor = os.open(Path(path_value), flags, 0o600)
        try:
            os.write(descriptor, data)
        finally:
            os.close(descriptor)
    except OSError:
        raise AdapterDomainError("adapter_failed")


def parse_args(argv: list[str] | None) -> tuple[str, dict[str, Any]]:
    args = list(sys.argv[1:] if argv is None else argv)
    if not args:
        raise AdapterDomainError("invalid_settings")
    command = args[0]
    if command not in ("device-start", "device-poll", "refresh", "preview", "import"):
        raise AdapterDomainError("invalid_settings")
    options: dict[str, Any] = {
        "workspace": None,
        "source_id": None,
        "output_dir": None,
        "fake_transport": None,
        "secret_out": None,
    }
    index = 1
    while index < len(args):
        token = args[index]
        if token in (
            "--workspace",
            "--source-id",
            "--output-dir",
            "--fake-transport",
            "--secret-out",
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
            elif token == "--secret-out":
                options["secret_out"] = value
            else:
                options["fake_transport"] = value
            continue
        raise AdapterDomainError("invalid_settings")
    if command in ("preview", "import") and not options["workspace"]:
        raise AdapterDomainError("invalid_settings")
    if command == "import" and (
        not options["source_id"] or not options["output_dir"]
    ):
        raise AdapterDomainError("invalid_settings")
    if command in ("device-start", "device-poll", "refresh") and not options["secret_out"]:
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
            return ScriptedGraphTransport.from_file(Path(fake_path))
        except TransportError as error:
            raise AdapterDomainError(error.code)
    return UrllibGraphTransport()


def main(argv: list[str] | None) -> int:
    try:
        command, options = parse_args(argv)
        workspace = Path(options["workspace"] or ".")
        request = _read_request_from_stdin()
        transport = _make_transport(options)
        sleep = (
            transport.record_sleep
            if isinstance(transport, ScriptedGraphTransport)
            else time.sleep
        )
        if command == "device-start":
            if not isinstance(request, dict):
                raise AdapterDomainError("invalid_settings")
            device = request_device_code(transport, request.get("clientId"))
            _write_secret_payload(
                options["secret_out"],
                {"deviceCode": device["device_code"]},
            )
            payload = {
                "status": "ok",
                "userCode": device["user_code"],
                "verificationUri": device["verification_uri"],
                "expiresIn": device["expires_in"],
                "interval": device["interval"],
            }
        elif command == "device-poll":
            if not isinstance(request, dict):
                raise AdapterDomainError("invalid_settings")
            result = poll_device_code_once(
                transport, request.get("clientId"), request.get("deviceCode")
            )
            if result["state"] == "approved":
                account = fetch_account_identifier(
                    transport, result["access_token"], sleep=sleep
                )
                _write_secret_payload(
                    options["secret_out"],
                    {
                        "accessToken": result["access_token"],
                        "refreshToken": result["refresh_token"],
                    },
                )
                payload = {
                    "status": "ok",
                    "state": "approved",
                    "account": account,
                    "expiresIn": result["expires_in"],
                }
            else:
                payload = {"status": "ok", "state": result["state"]}
        elif command == "refresh":
            if not isinstance(request, dict):
                raise AdapterDomainError("invalid_settings")
            tokens = refresh_access_token(
                transport, request.get("clientId"), request.get("refreshToken")
            )
            _write_secret_payload(
                options["secret_out"],
                {
                    "accessToken": tokens["access_token"],
                    "refreshToken": tokens["refresh_token"],
                },
            )
            payload = {
                "status": "ok",
                "expiresIn": tokens["expires_in"],
            }
        elif command == "preview":
            if not isinstance(request, dict):
                raise AdapterDomainError("invalid_settings")
            payload = preview_graph(workspace, request, transport, sleep=sleep)
        else:
            if not isinstance(request, dict):
                raise AdapterDomainError("invalid_settings")
            payload = import_graph(
                workspace,
                request,
                options["source_id"],
                request.get("folders"),
                Path(options["output_dir"]),
                transport,
                sleep=sleep,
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
    except TransportError as error:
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
