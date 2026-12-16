# Synthetic fixtures

## Synthetic PST fixture

`synthetic_sent.pst` is a **100% synthetic** Outlook Personal Storage Table file used by
`pipeline/tests/test_pst_adapter.py` and the Rust contract tests in
`app/src-tauri/tests/outlook_pst_contract.rs`. It contains no real mail, names, or
addresses: every name is fake (`Mira Hanna` / `ميرا حنا`) and every address uses
`example.com` / `example.net` / `example.org` domains.

## Provenance

- Generator: [pstsmith](https://github.com/baozdemir/pstsmith) `v0.1.2`
  (`pstsmith-x86_64-pc-windows-msvc.zip`), MIT License, Copyright (c) Microsoft
  Corporation and Copyright (c) 2026 The pstsmith contributors. pstsmith is a
  build-time fixture tool only; it is **not** shipped with the App and is not a runtime
  or test dependency.
- Download:
  `https://github.com/baozdemir/pstsmith/releases/download/v0.1.2/pstsmith-x86_64-pc-windows-msvc.zip`
  SHA-256 of the downloaded zip: `7b993c400b27be1770781e22ef0749cf2ab94a2c65f24444e627caa04cea8123`.
- The fixture was built from the committed source messages under `pst_source/` with the
  committed generator script `generate_pst_fixture.py`:

  ```powershell
  python pipeline/tests/fixtures/generate_pst_fixture.py --pstsmith path\to\pstsmith.exe
  ```

  pstsmith reported `written: 6`, `skipped: 0`, 525,312 bytes.
- Fixture file SHA-256:
  `9270af05520017ab649b0c15cf7eaf805b571939abc6a0e5edce87a798c19e55`.

## Contents

| Folder | File | Message |
|---|---|---|
| Sent Items | `01-plain.eml` | From `mira@example.com`; plain text only; To, Cc, Date, Message-ID, and `X-Synthetic-Test: header-value-123` headers. |
| Sent Items | `02-html-attachment.eml` | From `mira@example.com`; plain + HTML alternative bodies; text attachment `synthetic-attachment.txt` (`Synthetic attachment content.\nLine two.\n`); `X-Synthetic-Test: html-attachment-456`. |
| Sent Items | `03-not-user.eml` | From `delegate@example.net` (not a configured user address); plain text. Must be skipped by the From filter. |
| Sent Items | `04-arabic.eml` | From `ميرا حنا <mira.ar@example.org>` (second configured address); UTF-8 Arabic subject/body; binary attachment `synthetic.bin` with bytes `00..0f`. |
| Inbox | `01-inbox.eml` | Received message from `friend@example.net` to `mira@example.com`; non-Sent folder. |
| Archive | `01-archive.eml` | Message from `mira@example.com` in a non-Sent folder; proves only confirmed Sent folders are converted. |

With configured addresses `mira@example.com` and `mira.ar@example.org`, the adapter
preview reports: Sent Items = 4 messages / 3 from configured addresses (candidate);
Inbox = 1 / 0 (not a candidate); Archive = 1 / 1 (not a candidate). Confirming Sent Items
imports 3, skips 1 (`from_mismatch`), and drops 0. The same PST is also fed through the
real bundled interpreter by the Rust workflow-seam tests.

## License notes

The synthetic message contents and the generated `.pst` are original test data created for
this project (no third-party mail data). pstsmith is used under its MIT License to write
the standard PST container; its source code is not included here.

# Synthetic EML files fixture

`eml_source/` is a **100% synthetic** folder of `.eml` files (fake names, `example.*`
addresses) used by `pipeline/tests/test_eml_adapter.py` and the Rust contract tests in
`app/src-tauri/tests/eml_files_contract.rs`. Tests also package it into temporary `.zip`
archives (no archive is committed).

| Folder | File | Message |
|---|---|---|
| `Sent/` | `01-plain.eml` | From `mira@example.com`; plain text; headers, body. |
| `Sent/` | `02-html-attachment.eml` | From `mira@example.com`; plain + HTML bodies; `synthetic-attachment.txt` attachment. |
| `Sent/` | `03-not-user.eml` | From `delegate@example.net`; skipped by the From filter. |
| `Sent/2025/` | `04-arabic.eml` | From `mira.ar@example.org`; UTF-8 Arabic subject/body; `synthetic.bin` attachment. |
| `Sent/` | `05-bodyless.eml` | From `mira@example.com`; headers only; dropped as `no_body`. |
| `Sent/` | `06-malformed.eml` | Not an RFC 5322 message; dropped as `message_unreadable`. |
| `NoMatch/` | `01-foreign.eml` | From `friend@example.net`; skipped by the From filter. |
| `Sent/notes.txt`, `Metadata/metadata.json` | Non-`.eml` entries | Ignored safely. |

With configured addresses `mira@example.com` and `mira.ar@example.org`, preview reports
7 `.eml` files / 4 From matches. Importing the folder or a zip of it writes 3 matching
messages as raw-byte-preserving `.eml` copies, skips 2 (`from_mismatch`), and drops 2
(`no_body`, `message_unreadable`). Rust tests write zip fixtures with the standard library
(including a traversal entry that must be ignored without extraction).

# Synthetic MBOX file fixtures

`mbox_file/` is a **100% synthetic** generic MBOX export (fake names, `example.*`
addresses) used by `pipeline/tests/test_mbox_file_adapter.py` and the Rust contract tests
in `app/src-tauri/tests/mbox_file_contract.rs`. It is generated deterministically by
`generate_mbox_file_fixtures.py`.

| File | Contents |
|---|---|
| `Sent.mbox` | 5 messages: From `mira@example.com` multipart with Arabic/HTML body, `From ` escaped lines, and `synthetic-attachment.txt`; From `mira@example.com` plain; From `friend@example.net` (skipped); From `mira@example.com` bodyless (dropped); malformed block (dropped). |
| `Sent-2.mbox` | 1 From `mira.ar@example.org` message with Unicode display name, encoded Subject, and Arabic body (split part). |
| `Inbox.mbox` | 2 messages in a non-Sent-named file: one From `mira@example.com`, one From `friend@example.net` (not candidates). |

With configured addresses `mira@example.com` and `mira.ar@example.org`, folder preview
reports 8 total messages / 5 From matches, 2 Sent-named candidates (`Sent.mbox`,
`Sent-2.mbox`), and 4 candidate messages. Confirming both candidates imports 3 messages,
skips 1 (`from_mismatch`), and drops 2 (`no_body`, `message_unreadable`). Original files
are never modified.
