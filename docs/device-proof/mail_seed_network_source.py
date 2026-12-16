#!/usr/bin/env python3
"""Seed a clearly-labelled synthetic Network Source record into a proof Workspace.

Used only by the Mail Source expansion device proof to exercise the real App's
"Credentials saved" indicator and Forget credentials action without a live mail
account. Writes:
  - data/safe/sources.json entry src_imap_0001 (merging with existing sources)
  - data/private/sources/src_imap_0001.json (non-secret Private Zone profile)
  - data/private/eml/src_imap_0001/msg-0001.eml + import_manifest.jsonl
  - a metadata file with SHA-256 hashes used by mail_verify_artifacts.mjs

The secret itself is never written here; it is seeded separately into Windows
Credential Manager with mail_credential_helper.ps1.
"""

from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path

SOURCE_ID = "src_imap_0001"
LABEL = "SYNTHETIC PROOF IMAP (no live account)"
SEEDED_EML = (
    "From: Mira <mira@example.com>\n"
    "To: friend@example.net\n"
    "Subject: Synthetic proof source - not live mail\n"
    "Message-ID: <synthetic-proof-imap@example.com>\n"
    "Date: Wed, 16 Dec 2026 12:00:00 +0000\n"
    "Content-Type: text/plain; charset=utf-8\n"
    "\n"
    "Synthetic proof content only; no live account was read.\n"
)
SEEDED_MANIFEST = {
    "source_id": SOURCE_ID,
    "eml_file": "msg-0001.eml",
    "folder": "SyntheticSent",
    "status": "imported",
    "reason": None,
}
SOURCE_RECORD = {
    "source_id": SOURCE_ID,
    "type": "imap",
    "label": LABEL,
    "created_at": "2026-12-16T12:00:00Z",
    "status": "imported",
    "import": {
        "imported": 1,
        "skipped": 0,
        "dropped": 0,
        "folders": ["SyntheticSent"],
        "eml_directory": f"data/private/eml/{SOURCE_ID}",
        "manifest_path": f"data/private/eml/{SOURCE_ID}/import_manifest.jsonl",
        "imported_at": "2026-12-16T12:05:00Z",
    },
}
PRIVATE_PROFILE = {
    "host": "imap.example.invalid",
    "port": 993,
    "security": "tls",
    "username": "mira@example.com",
}


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def sha256_file(path: Path) -> str:
    return sha256_bytes(path.read_bytes())


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--workspace", required=True)
    parser.add_argument("--meta", required=True)
    args = parser.parse_args()
    workspace = Path(args.workspace)
    meta_path = Path(args.meta)

    sources_path = workspace / "data" / "safe" / "sources.json"
    if sources_path.exists():
        store = json.loads(sources_path.read_text(encoding="utf-8"))
    else:
        store = {"schema": 1, "sources": []}
    if not isinstance(store, dict) or store.get("schema") != 1:
        raise SystemExit("sources.json is not schema version 1")
    sources = [
        item
        for item in store.get("sources", [])
        if isinstance(item, dict) and item.get("source_id") != SOURCE_ID
    ]
    sources.append(SOURCE_RECORD)
    store["sources"] = sources
    sources_path.parent.mkdir(parents=True, exist_ok=True)
    sources_text = json.dumps(store, indent=2, ensure_ascii=False) + "\n"
    sources_bytes = sources_text.encode("utf-8")
    sources_path.write_bytes(sources_bytes)

    profile_path = workspace / "data" / "private" / "sources" / f"{SOURCE_ID}.json"
    profile_path.parent.mkdir(parents=True, exist_ok=True)
    profile_path.write_text(
        json.dumps(PRIVATE_PROFILE, indent=2) + "\n", encoding="utf-8"
    )

    eml_dir = workspace / "data" / "private" / "eml" / SOURCE_ID
    eml_dir.mkdir(parents=True, exist_ok=True)
    eml_path = eml_dir / "msg-0001.eml"
    eml_bytes = SEEDED_EML.encode("utf-8")
    eml_path.write_bytes(eml_bytes)
    manifest_path = eml_dir / "import_manifest.jsonl"
    manifest_path.write_text(json.dumps(SEEDED_MANIFEST) + "\n", encoding="utf-8")

    meta = {
        "sourceId": SOURCE_ID,
        "label": LABEL,
        "eml": {
            "path": f"data/private/eml/{SOURCE_ID}/msg-0001.eml",
            "sha256": sha256_bytes(eml_bytes),
        },
        "manifest": {
            "path": f"data/private/eml/{SOURCE_ID}/import_manifest.jsonl",
            "sha256": sha256_file(manifest_path),
        },
        "profile": {
            "path": f"data/private/sources/{SOURCE_ID}.json",
            "sha256": sha256_file(profile_path),
        },
        "sourcesRecordSha256": sha256_bytes(
            json.dumps(SOURCE_RECORD, sort_keys=True, ensure_ascii=False).encode("utf-8")
        ),
        "sourcesJsonAfterSeedSha256": sha256_bytes(sources_bytes),
    }
    meta_path.parent.mkdir(parents=True, exist_ok=True)
    meta_path.write_text(json.dumps(meta, indent=2) + "\n", encoding="utf-8")
    print(json.dumps({"seeded": True, "sourceId": SOURCE_ID}))


if __name__ == "__main__":
    main()
