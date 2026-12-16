# Pipeline (embedded Python)

The deterministic part of Email Style Agent: Python scripts and their tests.
The App ships a build-time-vendored CPython 3.13.17 embeddable runtime and
invokes these scripts by absolute path. Users never need Python or pip at
runtime. Local exports stay offline; Network Sources connect read-only only
when you add one, and model calls use the configured Provider. Tests use
synthetic fixtures and injected fake transports only — no live network or
accounts.

## Layout

```
pipeline/
├── run_tests.py              # stdlib test runner (safe output + PIPELINE_RESULT JSON)
├── requirements.txt          # build-time vendored wheels (libpff-python, mail-parser-reply, bs4, dateutil, numpy, fastembed, onnxruntime)
├── embedding_models.json     # shared model catalog (name, size, license, SHA-256, pinned revision, prefixes)
├── scripts/
│   ├── safe_print.py         # shared safe output + error wrapper (Ground Rule 3)
│   ├── smoke.py              # FTS5 + Workspace roundtrip smoke script
│   ├── pst_adapter.py        # Outlook classic/new PST Source Adapter -> .eml + manifest
│   ├── eml_adapter.py        # EML files folder/.zip Source Adapter -> .eml + manifest
│   ├── mbox_common.py        # shared stdlib mbox reader/.eml converter (Gmail, Thunderbird, MBOX)
│   ├── gmail_takeout_adapter.py # Gmail / Google Workspace Takeout Source Adapter
│   ├── mbox_file_adapter.py  # generic MBOX file Source Adapter
│   ├── thunderbird_adapter.py # Thunderbird local profile/Sent mbox Source Adapter
│   ├── imap_adapter.py       # IMAP (read-only) Network Source Adapter (injectable transport)
│   ├── graph_adapter.py      # Microsoft Graph (read-only) Network Source Adapter
│   ├── parse.py              # Stage 2 parse/sanitize/clean/dedupe -> parsed_raw.jsonl + identity harvest
│   ├── injection_scan.py     # AI-directed injection flags/exclusion (counts only)
│   ├── redact.py             # Stage 2 local redaction -> emails_redacted.jsonl + private maps/candidates
│   ├── redact_audit.py       # Safe Zone residual audit + private side_by_side.html
│   ├── run_pilot.py          # Stage 2 pilot (~50 random emails) report (redacted samples only)
│   ├── run_full.py           # Stage 2 full run: all Sources, seeded ~10% thread holdout, audit
│   ├── hybrid_common.py      # Stage 3: Arabic search normalization, RRF, recency, tokens, wrapping
│   ├── embedding_models.py   # Stage 3: model catalog, verified downloads/prepare, fastembed loaders, fake embedder
│   ├── build_index.py        # Stage 3: Safe Zone -> data/safe/index.sqlite (FTS5 + embeddings)
│   ├── retrieve.py           # Stage 3: hybrid retrieval, filters, RRF, cap, budget, <untrusted_email>
│   ├── stats.py              # Stage 4: deterministic aggregates, Arabic script habits, thin flags, stratified samples
│   ├── email_types_common.py # Stage 4: canonical email types/variations/tone rules, reply-type map, avoid seeds
│   ├── email_types.py        # Stage 4: types × variations files, weights, avoid phrases, signatures, index tags
│   ├── recipient_common.py   # Stage 4: shared category inference/domain-type/style/pattern helpers
│   ├── recipients.py         # Stage 4: recipient category inference, state, recipients.md, index tags
│   ├── people.py             # Stage 4: per-Recipient-Alias people notes (local identity resolution only)
│   ├── answer_bank_common.py # Stage 4: Answer Bank policy, placeholders, extraction/query helpers
│   ├── answer_bank.py        # Stage 4: Answer Bank extraction + sensitivity-class editor + private facts
│   ├── history.py            # Stage 4: redacted last ~5 exchanges per Recipient Alias
│   ├── suggest.py            # Stage 4: up to 5 suggestions with provenance and privacy rules

│   ├── redact_incoming.py    # Stage 7: Private Zone inbox -> sanitize, injection-scan, redact, audit, wrapped preview
│   ├── reply_coverage.py     # Stage 7: deterministic every-question coverage verification for reply Options
│   ├── redact_field.py       # Stage 6: typed Draft Request context local redaction + audit
│   ├── suggestion_answers.py # Stage 6: custom Suggestion answer redaction + LOW/MASKED/NEVER STORE classification
│   ├── learning.py           # Stage 8: Pick/Edit/Final learning loop (choices/edits/finals, weights, avoid, approved_draft promotion, snapshots, CHANGELOG)
│   ├── suggestion_feedback.py # Stage 8: accept/custom/reject/change suggestion feedback -> Answer Bank
│   ├── lessons.py            # Stage 8: Edit-derived Lessons, pending confirmations, conflicts, lessons.md
│   ├── voice_check.py        # Stage 6: deterministic Voice Check for Draft Options
│   ├── fact_check.py         # Stage 6: deterministic Fact Check + untraced-fact placeholders
│   ├── embedding_smoke.py    # manual one-time real-model smoke (never run by run_tests.py)
│   ├── vendor_python.py      # fetch/extract CPython 3.13.17 embeddable + enable site-packages
│   └── vendor_wheels.py      # install requirements into vendored site-packages + manifest
├── tests/                    # synthetic-fixture unit tests only
│   ├── fixtures/
│   │   ├── synthetic_sent.pst     # 100% synthetic Outlook PST fixture (classic + new Outlook)
│   │   ├── pst_source/            # committed synthetic .eml sources
│   │   ├── stage2/                # 12 synthetic Stage 2 .eml fixtures + README
│   │   ├── eml_source/            # nested synthetic .eml folder fixture
│   │   ├── gmail_takeout/         # synthetic Sent.mbox, AllMail.mbox, SentNoLabels.mbox
│   │   ├── mbox_file/             # synthetic Sent.mbox, Sent-2.mbox, Inbox.mbox
│   │   ├── generate_pst_fixture.py
│   │   ├── generate_stage2_fixtures.py
│   │   ├── generate_gmail_takeout_fixtures.py
│   │   ├── generate_mbox_file_fixtures.py
│   │   └── README.md              # provenance, contents, hashes, license notes
│   ├── test_pst_adapter.py        # preview/import/From filter/attachment/error tests
│   ├── test_eml_adapter.py        # EML folder/.zip preview/import/error tests
│   ├── test_gmail_takeout_adapter.py # Gmail Takeout labels/archives/dedupe/error tests
│   ├── test_mbox_common.py        # shared mbox reader/unescape/CSV labels/dedupe tests
│   ├── test_mbox_file_adapter.py  # generic MBOX preview/import/error tests
│   ├── test_thunderbird_adapter.py # Thunderbird profile/Sent mbox preview/import/error tests
│   ├── test_imap_adapter.py       # IMAP read-only fake-transport tests
│   ├── test_graph_adapter.py      # Microsoft Graph device-code/preview/import fake-transport tests
│   ├── test_parse.py              # parse/sanitize/encoding/quotes/injection tests
│   ├── test_redact.py             # redaction patterns/candidates/audit tests
│   ├── test_stage2_pipeline.py    # end-to-end pilot report/error/no-leak tests
│   ├── test_full_run.py           # full run/holdout determinism/name-add re-run/no-leak tests
│   ├── test_hybrid_index.py       # Arabic normalization, RRF math, filters, cap, budget, wrapping, fake embedder
│   ├── test_stats.py              # Stage 4 aggregates, Arabic habits, thin noise, seeded stratified sampling
│   ├── test_email_types.py        # Stage 4 email types/variations, thin <8, weights, avoid seeding, signatures, index tags
│   ├── test_recipients.py         # Stage 4 recipient categories, confirm/rename, index tags, people notes, no-leak
│   ├── test_answer_bank.py        # Stage 4 Answer Bank extraction/classes/facts/history/suggest/class editor/no-leak
│   ├── test_voice_check.py        # Stage 6 Voice Check: length, greetings, avoid/signature phrases, 8-word copy, habits, option differences, placeholders
│   ├── test_fact_check.py         # Stage 6 Fact Check: numbers/dates/durations/commitments tracing, placeholders, Arabic, suggestions seam
│   ├── test_redact_field.py       # Stage 6 typed context redaction, Private Zone mapping, audit/no-leak
│   ├── test_suggestion_picker.py  # Stage 6 undetermined-only suggestions + custom answer classification/no-leak

│   ├── test_learning.py           # Stage 8 Pick/Edit/Final weights/floor, category preference, two-zone raw-vs-redacted split, avoid phrases, approved_draft promotion/cap, snapshots/CHANGELOG
│   ├── test_suggestion_feedback_lessons.py # Stage 8 suggestion feedback counts/rejections/changes/2+ rules/Lessons/pending/conflicts/snapshots/no-leak
│   ├── test_reply_intake.py       # Stage 7 incoming sanitize/injection/redaction/audit/eml/empty/no-leak tests
│   └── test_*.py
└── vendor/                   # gitignored build output
    └── python/               # python.exe, python313._pth, Lib/site-packages
```

## Vendor setup (build machine only)

Run from the repository root with the build machine's Python 3.13 (pip is only
needed when `requirements.txt` has active wheels):

```powershell
python pipeline/scripts/vendor_python.py
python pipeline/scripts/vendor_wheels.py
```

- `vendor_python.py` downloads the official
  `https://www.python.org/ftp/python/3.13.17/python-3.13.17-embed-amd64.zip`
  (cached under `pipeline/vendor/.cache/`), verifies the pinned SHA-256,
  extracts into `pipeline/vendor/python/`, writes `python313._pth` with
  `Lib\site-packages` and `import site`, and creates `Lib/site-packages`.
  Re-run with `--force` to refresh.
- `vendor_wheels.py` installs the active lines of `requirements.txt` into
  `pipeline/vendor/python/Lib/site-packages` with `pip --target`, verifies each
  `# import: <module>` annotation with the bundled interpreter, and writes
  `.vendor-manifest.json`. `python pipeline/scripts/vendor_wheels.py --check`
  verifies the bundle without installing anything.
- Ticket 06 adds `libpff-python==20261030  # import: pypff` (LGPL-3.0-or-later,
  alpha, self-contained cp313-win_amd64 `.pyd`). `--check` verifies the bundle:
  `python pipeline/scripts/vendor_wheels.py --check`; the bundled interpreter
  imports `pypff` and reports version `20261030`.
- Ticket 07 adds `mail-parser-reply==1.36  # import: mailparser_reply` (MIT),
  `beautifulsoup4==4.15.0  # import: bs4` (MIT), and
  `python-dateutil==4.0.0  # import: dateutil` (Apache-2.0) for Stage 2 parsing.
- Ticket 09 adds `numpy==2.3.4  # import: numpy` (BSD-3-Clause),
  `fastembed==0.9.1  # import: fastembed` (Apache-2.0), and
  `onnxruntime==1.32.0  # import: onnxruntime` (MIT) for the Stage 3 hybrid
  index/retrieval. Embedding model weights are **not** vendored and model
  caches never live in the repository or Workspace: they are downloaded only
  after explicit user approval into an external cache directory (for dev set
  `EMAIL_STYLE_AGENT_MODEL_CACHE=H:\work\email-target\model-cache`).
- Mail Source expansion (2026-12-16): **no new wheels or notices.** The EML,
  Gmail Takeout, MBOX, Thunderbird, IMAP, and Microsoft Graph Adapters use
  Python standard-library modules only (`email`, `mailbox`, `imaplib`,
  `zipfile`/`tarfile`, `urllib`, etc.); `pipeline/requirements.txt` stays at the
  seven wheels above and `THIRD_PARTY_NOTICES.md` / `LICENSES/` are unchanged.
  The bundled interpreter still never runs pip.

Both scripts are build-time tools; the bundled interpreter never runs pip.
`app/src-tauri/build.rs` and the Rust pipeline tests fail with a clear missing
bundle message if the interpreter, site-packages `._pth` setting, manifest, or
a declared required wheel is absent from `pipeline/vendor/python`.

## Run pipeline tests

```powershell
pipeline\vendor\python\python.exe pipeline\run_tests.py
```

The runner prints only safe per-test ids/statuses and a final machine-readable
line:

```
PIPELINE_RESULT {"failed": 0, "passed": 280, "schema": 1, "skipped": 0, "tests": [...], "total": 280}
```

Exit code is 0 only when at least one test ran and none failed. Failure
messages/tracebacks are never printed.

## smoke script

```powershell
'{"nonce":"abc"}' | pipeline\vendor\python\python.exe pipeline\scripts\smoke.py --workspace C:\path\to\Workspace
```

Checks sqlite3/FTS5 with an in-memory insert+MATCH roundtrip, writes/reads/removes
one probe file in `<Workspace>/data/safe/`, echoes the stdin nonce, and prints
one JSON line (status, nonce, pythonVersion, sqliteVersion, fts5,
workspaceRoundtrip).

## Outlook PST Source Adapter (ticket 06; shared by classic and new Outlook)

`scripts/pst_adapter.py` is the Outlook PST Source Adapter (ADR 0004). It sits
behind the `SourceAdapter` contract in the Rust core and only converts Sent mail to
plain `.eml` files; parsing, redaction, indexing, and metadata stay downstream. Both
`outlook_pst` (Outlook classic desktop) and `outlook_new_pst` (Outlook new for Windows,
mail-only `.pst` export) use this same Adapter; the Source Type and instructions
differ, while folder candidate preview, From filtering, conversion, and errors are
shared.

```powershell
# Preview folder candidates and counts (no files written)
pipeline\vendor\python\python.exe pipeline\scripts\pst_adapter.py preview `
  --workspace <Workspace> --pst <Sent-Items-export.pst>

# Convert user-confirmed Sent folders into .eml files + manifest
pipeline\vendor\python\python.exe pipeline\scripts\pst_adapter.py import `
  --workspace <Workspace> --pst <Sent-Items-export.pst> `
  --source-id src_outlook_0001 --folder "Sent Items"
# Add --output-dir <staging-dir> when called by the shared Rust workflow
```

- **Setup dependency:** configured sending addresses are read from
  `profile/setup_state.json` (`addresses`); nothing is hardcoded. A message is
  eligible only if its From address matches one of those addresses
  (case-insensitive) and its folder is a Sent-folder candidate (name matching
  Sent Items / Sent / Sent Mail / Sent Messages and common locale names, plus
  Arabic `العناصر المرسلة`). Preview lists every non-empty folder with total and
  From-match counts and marks Sent candidates; import rejects non-Sent,
  unknown, or empty selections, so the user must explicitly confirm the folder.
- **Output (Private Zone):** `data/private/eml/<source_id>/msg-0001.eml` ...
  plus `import_manifest.jsonl`. Every manifest row carries `"source_id"` and
  only safe fields (`eml_file`, `folder`, `status` imported/skipped/dropped,
  `reason` enum such as `from_mismatch`, `no_body`, `conversion_failed`). No
  subjects, addresses, headers, or bodies go to the manifest, stdout, stderr,
  or logs. The original `.pst` is opened read-only and is never modified.
- **Fidelity:** `.eml` files keep the original transport headers (From, To, Cc,
  Date, Message-ID, Subject, custom headers) and rebuild plain + HTML
  alternatives and attachments (filename, MIME type from the MAPI attach MIME
  tag, exact bytes) from libpff-python's decoded message fields. The synthetic
  fixture tests header/body/attachment preservation including Arabic UTF-8 and
  a binary attachment. Messages with no plain/HTML body and no attachment are
  counted as dropped (`no_body`); RTF-only bodies are not converted.
- **Errors:** expected adapter failures print one safe JSON line
  `{"status":"error","code":"<enum>"}` and exit 1 (`pst_not_found`, `empty_pst`,
  `invalid_pst`, `setup_missing`, `setup_invalid`, `no_configured_addresses`,
  `no_folders_selected`, `unknown_folder`, `not_sent_folder`,
  `invalid_source_id`, `adapter_unavailable`); unexpected failures go through
  the shared safe-print wrapper (`<ErrorClass> at <file>:<line>` only).
- **Sources metadata:** the App's Rust core owns `data/safe/sources.json`
  (Source Type, label, stable `source_id` such as `src_outlook_0001`, status,
  import counts). Multiple Sources are additive with no schema change; each
  gets its own `source_id` and its own `data/private/eml/<source_id>/` folder.
- **Decision & fallback:** `libpff-python` 20261030 was vendored and validated on
  the synthetic fixture (preview, From filtering, header/body/attachment
  round-trip, malformed/empty PST errors): it reconstructs faithful `.eml`
  files, so it remains the converter. The evaluated fallback was the MIT Rust
  `outlook-pst` crate (reader); pstsmith 0.1.2 (MIT) is used only at fixture
  build time to write the synthetic PST, not at runtime. `libpff-python` is
  LGPL-3.0-or-later and alpha; the static-link/redistribution review remains a
  packaging (v1.1 sharing) question.
- **Tests:** `tests/test_pst_adapter.py` (10 tests) runs against
  `tests/fixtures/synthetic_sent.pst`; fixtures and provenance are documented
  in `tests/fixtures/README.md`.

## Mail Source expansion adapters (2026-12-16)

Decision refs: design review Q25–Q37, ADR 0004 (`.eml` Adapter boundary), and
[ADR 0005](../docs/adr/0005-readonly-network-sources.md) (opt-in read-only
Network Sources and per-Source credentials in Windows Credential Manager).
Vocabulary follows [GLOSSARY.md](../GLOSSARY.md): **Source Type**, **File
Source**, **Network Source**, **Source Credentials**, **Adapter** (Provider is
the model service only). Full scope is in
[.scratch/mail-source-expansion/spec.md](../.scratch/mail-source-expansion/spec.md)
and [docs/design-review-2026-12-16.md](../docs/design-review-2026-12-16.md).

Every Adapter only converts Sent candidates into plain `.eml` files plus
`import_manifest.jsonl` in the Rust workflow's staging `--output-dir`; the
workflow owns the atomic swap into `data/private/eml/<source_id>/` (and rollback
on failure). Preview and import print one safe JSON line via
`safe_print.run_safely` and never print mail content, secrets, or exception
text. Configured sending addresses are always read from
`profile/setup_state.json`; messages match case-insensitively by `From`.
Manifest rows carry `source_id`, `eml_file`, `folder`, `status`
(`imported`/`skipped`/`dropped`), and safe `reason` enums only. Original
exports, archives, and Thunderbird profiles are never modified. All new
Adapters use Python standard-library modules only; no new wheels or notices.

The eight Source Types in catalog order are **Outlook (classic desktop)**
(`outlook_pst`), **Outlook (new for Windows)** (`outlook_new_pst`), **Gmail /
Google Workspace** (`gmail_takeout`), **MBOX file** (`mbox_file`), **EML files**
(`eml_files`), **Thunderbird** (`thunderbird`), **IMAP (read-only)** (`imap`),
and **Microsoft 365 / Outlook.com (read-only)** (`microsoft_graph`). The two
Outlook types share `pst_adapter.py`; the other six use the stdlib-only scripts
described below.

### Shared stdlib mbox reader (`scripts/mbox_common.py`)

Used by the Gmail Takeout, generic MBOX file, and Thunderbird Adapters. It
splits mbox messages on RFC 4155-style `From ` separator lines, removes one
leading mboxrd `>` from body lines matching `^>+From `, preserves raw RFC 5322
message bytes (headers, MIME alternatives, attachments, 8-bit Arabic/Unicode
bodies) verbatim for `.eml` output, parses `X-Gmail-Labels` as a CSV-aware list
(quoted commas and Unicode labels preserved), provides `validate_source_id`,
`is_sent_export_name`, Message-ID dedupe keys with a stable content fallback,
and reports malformed/bodyless messages via safe drop reasons instead of
crashing. `test_mbox_common.py` adds 8 synthetic tests.

### EML files (`scripts/eml_adapter.py`)

```powershell
python pipeline\vendor\python\python.exe pipeline\scripts\eml_adapter.py preview `
  --workspace <Workspace> --eml-path <folder-or-zip>
python pipeline\vendor\python\python.exe pipeline\scripts\eml_adapter.py import `
  --workspace <Workspace> --eml-path <folder-or-zip> --source-id src_eml_0001 `
  --output-dir <staging-dir>
```

Accepts a folder scanned recursively for `.eml` files or a `.zip` archive.
Non-`.eml` entries, traversal entries, and malformed entries are ignored or
dropped safely (`message_unreadable`, `no_body`); matching messages are written
as raw-byte-preserving `.eml` copies. Safe domain errors include `eml_not_found`,
`empty_eml`, `invalid_eml_archive`, `setup_missing`/`setup_invalid`,
`no_configured_addresses`, and `invalid_source_id`. `test_eml_adapter.py` adds
12 tests against `tests/fixtures/eml_source/` (nested `Sent/` with plain,
HTML+attachment, foreign-sender, Arabic, bodyless, and malformed `.eml` files,
plus `NoMatch/` and non-`.eml` entries); zip fixtures are built in temp dirs.

### Gmail / Google Workspace (`scripts/gmail_takeout_adapter.py`)

```powershell
python pipeline\vendor\python\python.exe pipeline\scripts\gmail_takeout_adapter.py preview `
  --workspace <Workspace> --path <export.mbox|archive.zip|archive.tgz|folder> [--path ...]
python pipeline\vendor\python\python.exe pipeline\scripts\gmail_takeout_adapter.py import `
  --workspace <Workspace> --path <export-or-archive-or-folder> [--path ...] `
  --source-id src_gmail_0001 --output-dir <staging-dir> [--entry <entry> ...]
```

Accepts extracted `.mbox` files, `.zip`/`.tgz` Takeout archives, folders, or
multiple split/label inputs. Archives are extracted into a temporary directory
outside the Workspace with traversal/symlink guards and always cleaned up. A
message is a Sent candidate only when its From matches a configured address and
`X-Gmail-Labels` includes `Sent`; only when the labels header is absent does a
Sent-named export/path fallback apply. Split/label mboxes are deduplicated by
`Message-ID` (stable content fallback when missing). Preview reports total,
Sent-label, and From-match counts plus candidate entries; errors include
`export_not_found`, `empty_export`, `invalid_archive`, `invalid_export`,
`no_sent_candidates`, `unknown_entry`, and `no_folders_selected`.
`test_gmail_takeout_adapter.py` adds 8 tests against
`tests/fixtures/gmail_takeout/` (`Sent.mbox`, `AllMail.mbox`,
`SentNoLabels.mbox`, generated by `generate_gmail_takeout_fixtures.py`), plus
temporary split `.zip`/`.tgz` archives; originals are untouched.

### Generic MBOX file (`scripts/mbox_file_adapter.py`)

```powershell
python pipeline\vendor\python\python.exe pipeline\scripts\mbox_file_adapter.py preview `
  --workspace <Workspace> --path <mbox-or-folder> [--path ...]
python pipeline\vendor\python\python.exe pipeline\scripts\mbox_file_adapter.py import `
  --workspace <Workspace> --path <mbox-or-folder> [--path ...] `
  --source-id src_mbox_0001 --output-dir <staging-dir> [--entry <entry> ...]
```

Accepts one or more `.mbox` files or a folder, previews Sent-named `.mbox`
candidates with total and From-match counts, and imports only From-matching
messages from confirmed files via `mbox_common.py`. Errors distinguish
`export_not_found`, `empty_export`, `invalid_export`, `no_sent_candidates`,
`unknown_entry`, and `no_folders_selected`. `test_mbox_file_adapter.py` adds 6
tests against `tests/fixtures/mbox_file/` (`Sent.mbox`, `Sent-2.mbox`,
`Inbox.mbox`, generated by `generate_mbox_file_fixtures.py`), including split
multi-file/folder selection and explicit non-Sent selection skipping.

### Thunderbird (`scripts/thunderbird_adapter.py`)

```powershell
python pipeline\vendor\python\python.exe pipeline\scripts\thunderbird_adapter.py preview `
  --workspace <Workspace> --path <profile-or-folder-or-mbox>
python pipeline\vendor\python\python.exe pipeline\scripts\thunderbird_adapter.py import `
  --workspace <Workspace> --path <profile-or-folder-or-mbox> `
  --source-id src_thunderbird_0001 --output-dir <staging-dir> [--entry <entry> ...]
```

Reads plain local Thunderbird Sent mbox files (Sent-named extensionless files
such as `Sent`/`Sent Items`, or `.mbox` files) from a profile folder, mail
folder, or single file. `.msf` summaries, profile databases, password stores,
and other files are ignored; the profile is never written or decrypted.
Malformed blocks drop safely; a non-mbox selected Sent file returns
`invalid_export`. Default profile discovery (`profiles.ini` and `Profiles`
folder) lives in Rust behind the injectable `ThunderbirdProfileDiscovery` seam
(production reads current-user Thunderbird roots; tests inject synthetic temp
roots). `test_thunderbird_adapter.py` adds 7 synthetic tests over temporary
profile folders; no real Thunderbird profile is touched.

### IMAP (read-only) Network Source (`scripts/imap_adapter.py`)

```powershell
# Request JSON on stdin carries connection fields + password + confirmed folders
python pipeline\vendor\python\python.exe pipeline\scripts\imap_adapter.py preview `
  --workspace <Workspace> [--fake-transport <scenario.json>] < request.json
python pipeline\vendor\python\python.exe pipeline\scripts\imap_adapter.py import `
  --workspace <Workspace> --source-id src_imap_0001 --output-dir <staging-dir> `
  [--fake-transport <scenario.json>] < request.json
```

The Rust core owns the connection profile
(`data/private/sources/<source_id>.json`: host, port, TLS mode, username) and
stores the app password only in Windows Credential Manager target
`email-style-agent/source/<source_id>`; the Adapter receives the password only
on stdin for that invocation and never prints/logs/writes it. Production uses
`ImaplibTransport` (stdlib `imaplib`, certificate verification always on for
implicit TLS or STARTTLS). Sent folders are discovered only from the `\Sent`
special-use flag (never by folder name alone), selected read-only with
`EXAMINE`, and fetched with `BODY.PEEK[HEADER.FIELDS (FROM)]`/`BODY.PEEK[]`;
it never sets flags or moves/copies/appends/deletes/expunges and logs out
cleanly. Tests inject `ScriptedImapTransport` via the test-only
`--fake-transport` flag and assert no socket/DNS access. Safe errors cover
`invalid_settings`, `missing_credentials`, `auth_failed`, `imap_access_disabled`,
`tls_failed`, `network_timeout`, `network_failed`, `no_sent_candidates`,
`unknown_folder`, `not_sent_folder`, and `no_folders_selected`.
`test_imap_adapter.py` adds 16 deterministic fake-transport tests (presets,
custom STARTTLS, preview counts, read-only import, multi-folder, error mapping,
CLI stdin/secret safety; includes production TLS-context verification checks).

### Microsoft Graph (read-only) Network Source (`scripts/graph_adapter.py`)

```powershell
python pipeline\vendor\python\python.exe pipeline\scripts\graph_adapter.py device-start --workspace <Workspace> [--fake-transport <scenario.json>] < request.json
python pipeline\vendor\python\python.exe pipeline\scripts\graph_adapter.py device-poll --workspace <Workspace> [--fake-transport <scenario.json>] < request.json
python pipeline\vendor\python\python.exe pipeline\scripts\graph_adapter.py refresh --workspace <Workspace> [--fake-transport <scenario.json>] < request.json
python pipeline\vendor\python\python.exe pipeline\scripts\graph_adapter.py preview --workspace <Workspace> [--fake-transport <scenario.json>] < request.json
python pipeline\vendor\python\python.exe pipeline\scripts\graph_adapter.py import `
  --workspace <Workspace> --source-id src_graph_0001 --output-dir <staging-dir> `
  [--fake-transport <scenario.json>] < request.json
```

`device-start`, `device-poll`, `refresh`, `preview`, and `import` read JSON
requests from stdin. The user supplies their own free Entra client ID GUID;
the Adapter validates it and posts device-code/refresh requests to
`https://login.microsoftonline.com/common/oauth2/v2.0/...` with scopes
`offline_access Mail.Read User.Read` (never logs the device code, access
tokens, or refresh tokens). It maps `authorization_pending`, `slow_down`,
approval, expiry, declined, cancellation, admin-consent-required, invalid
client, credential-expired, throttling, network, timeout, and malformed-output
errors to safe codes. Preview pages metadata from the well-known `sentitems`
folder; import fetches raw MIME from `/me/messages/{id}/$value` with GET-only
requests, pagination, and throttling retry/backoff, filtering From-matching
messages into the staging output. The Rust core keeps access tokens only in
memory (`GraphAuthState`), stores the refresh token only in Windows Credential
Manager target `email-style-agent/source/<source_id>`, and stores the client
ID/account profile in the Private Zone. Production uses `UrllibGraphTransport`
with TLS verification always on; tests inject `ScriptedGraphTransport` via the
test-only `--fake-transport` flag and never open a socket or contact Microsoft.
`test_graph_adapter.py` adds 25 deterministic tests covering device-code
start/poll/refresh, admin consent and credential errors, preview paging and
throttling, import staging/GET-only requests, CLI stdin/secret safety, and
production transport TLS/error mapping. No live Microsoft account or IMAP
account is exercised in tests; live sign-in/fetch remains a manual follow-up.

### Credential/profile behavior and test totals

Source Credentials live only in Windows Credential Manager per Network Source
(`email-style-agent/source/<source_id>`); non-secret connection profiles live
under `data/private/sources/<source_id>.json` in the Private Zone and never in
`data/safe/sources.json`. The Rust workflow (`app/src-tauri/src/sources.rs`,
`source_profiles.rs`, `credential_store.rs`) saves a new Source's credentials
and profile after confirmation and before conversion, rolls profiles back if
credential storage fails, supports Import again with stored/renewed
credentials, and exposes **Forget credentials** (idempotent secret deletion
keeping the Source record, profile, and imported `.eml` files). Preview never
persists credentials or writes `.eml` files. Safe errors never include secrets
or mail content; `SourceOptions` Debug redacts secret-like keys.

All pipeline suites now total **282 tests** (run with
`pipeline\vendor\python\python.exe pipeline\run_tests.py`): the mail-expansion
suites are `test_pst_adapter.py` (10 including staging), `test_eml_adapter.py`
(12), `test_gmail_takeout_adapter.py` (8), `test_mbox_common.py` (8),
`test_mbox_file_adapter.py` (6), `test_thunderbird_adapter.py` (7),
`test_imap_adapter.py` (16), and `test_graph_adapter.py` (25). The matching Rust
workflow-seam contract suites run the real embedded interpreter, temporary
Workspaces, injected in-memory `CredentialStore`, and fake transports:
`outlook_new_pst_contract.rs` (5), `import_again_contract.rs` (6),
`gmail_takeout_contract.rs` (5), `thunderbird_source_contract.rs` (6),
`mbox_file_contract.rs` (5), `eml_files_contract.rs` (4), `imap_contract.rs`
(9), and `graph_contract.rs` (10), alongside `outlook_pst_contract.rs` (7) and
the shared `source_catalog_contract.rs` (1) with catalog fixtures in
`tests/support/mod.rs`. No test downloads models, opens a network socket,
contacts a live account, or uses real mail.

## Stage 2 parse, redaction, and pilot (ticket 07)

The Stage 2 scripts are deterministic, local-only, and print only safe JSON
counts/paths/redacted text via `safe_print.run_safely`:

```powershell
# Pilot over ~50 seeded random imported .eml files (parse -> redact -> audit)
pipeline\vendor\python\python.exe pipeline\scripts\run_pilot.py `
  --workspace <Workspace> --limit 50 [--seed <n>]
```

- **`parse.py`** reads `data/private/eml/<source_id>/*.eml` (all Sources on a
  full run; seeded random
  sample when `--limit` is given), prefers `text/plain` or renders visible HTML
  only (drops hidden/zero-size/same-color/off-screen content, comments,
  scripts, styles), strips zero-width/tag/bidi smuggling characters while
  keeping RTL text, decodes UTF-8/Arabic encodings without mojibake, strips
  English (mail-parser-reply + custom rules) and Arabic/Outlook quoted history,
  mobile footers/disclaimers and recurring trailing signatures, extracts
  greeting/sign-off, classifies language by script ratio (`ar` >60%, `en` <10%,
  else `mixed`), drops auto-replies/out-of-office/calendar/bounces, under-10
  word mails, duplicates, and injection-flagged mails (counts only). It writes
  `data/private/parsed_raw.jsonl` with `id, thread_id, date, language,
  to_count, cc_count, subject, greeting, body, signoff, is_reply,
  incoming_text, length_words, recipient_alias, source_id`, plus the private
  identity harvest at `data/private/maps/identity_sources.json`.
- **`injection_scan.py`** flags AI-directed text ("ignore previous
  instructions", "system prompt", tool/command names, "you must now...", Arabic
  equivalents). `parse.py` excludes flagged mails from `parsed_raw.jsonl`;
  the standalone CLI prints counts only and can filter a workspace JSONL.
- **`redact.py`** normalizes Arabic-Indic/Persian digits for detection and
  replaces emails, phones (international + local, Egyptian `01x`/`+20`), URLs,
  mod-97 IBANs, Luhn cards, 9–14 digit IDs, money amounts (symbols/words incl.
  `$`, `€`, `EGP`, `ج.م`, `جنيه`, `ريال`, `دولار`), absolute dates (en/ar),
  known names (`<PERSON_n>`, own names `<ME>`), and organizations from
  domains/signatures (`<ORG_n>`) with numbered placeholders consistent within a
  thread. Secret/password/token sentences are removed; relative dates and
  durations are kept; greeting/sign-off shape is preserved. Real values and
  mappings live only under `data/private/maps/` (`names.txt`, `my_names.txt`,
  `placeholder_map.json`); unknown capitalized/honorific/greeting/sign-off
  tokens are masked by default and listed in
  `data/private/review/unredacted_candidates.txt`. Redacted records go to
  `data/safe/emails_redacted.jsonl`.
- **`redact_audit.py`** scans `data/safe/` for residual emails, phones/IDs
  (incl. IBAN/card), currency amounts, absolute dates, and any `names.txt`
  token; it must report 0 hits (exit 1 with counts only otherwise), writes
  `data/private/review/side_by_side.html` raw-vs-redacted (learning and
  holdout records) for the user's eyes only, and persists aggregate audit
  counts in `data/private/review/audit_result.json` for the in-app checkpoint.
- **`run_pilot.py`** orchestrates parse -> redact -> audit over the seeded
  sample, enforces zero-hit audit, writes `data/safe/stats/pilot_report.json`,
  and prints one safe JSON report with counts per language, date range, drop
  reasons, injection-flagged count, audit result (0 hits), and up to 10 random
  **redacted** samples (never raw).
- **`run_full.py`** (ticket 08) orchestrates parse -> redact -> seeded thread
  holdout -> audit over ALL imported `.eml` files across every Source. It holds
  out ~10% of threads using a recorded seed (deterministic for the same seed;
  at least one learning thread always remains), writes learning records to
  `data/safe/emails_redacted.jsonl`, holdout records to
  `data/safe/holdout_redacted.jsonl`, raw holdout records to
  `data/private/holdout_raw.jsonl`, and aggregate stats to
  `data/safe/stats/full_run_report.json`. Placeholder numbering is shared
  across both datasets and stable across runs through the private placeholder
  map; both Safe Zone datasets must audit at 0 hits.
- **Tests:** `tests/test_parse.py`, `tests/test_redact.py`,
  `tests/test_stage2_pipeline.py`, and `tests/test_full_run.py` (34
  synthetic-fixture tests; 63 pipeline tests total) cover Arabic-Indic/Persian
  digits, phones, IBAN mod-97, Luhn cards, IDs, money/date formats (en/ar),
  names/orgs, hidden HTML text, zero-width/tag/bidi chars, injection strings,
  Arabic/Outlook reply blocks, mixed RTL/LTR, auto-replies/bounces, dedupe,
  candidate/map privacy, audit tamper detection, pilot limit/seed/samples,
  seeded holdout determinism, multi-source full runs, name-map add re-run with
  stable placeholders and cleared candidates, error states, and safe-print
  no-leak behavior.

## Stage 3 hybrid index and retrieval (ticket 09)

The Stage 3 scripts are deterministic, local-only, read **only** the Safe Zone
redacted datasets (`data/safe/emails_redacted.jsonl` and
`data/safe/holdout_redacted.jsonl`), never read or print Private Zone content,
and use `safe_print.run_safely`:

```powershell
# Build the hybrid index with the deterministic fake embedder (tests) or real model cache
pipeline\vendor\python\python.exe pipeline\scripts\build_index.py `
  --workspace <Workspace> --embedder fake --now 2026-12-15T00:00:00Z --progress
pipeline\vendor\python\python.exe pipeline\scripts\build_index.py `
  --workspace <Workspace> --embedder real --cache-dir H:\work\email-target\model-cache
pipeline\vendor\python\python.exe pipeline\scripts\build_index.py `
  --workspace <Workspace> --embedder keyword-only

# Retrieval test
pipeline\vendor\python\python.exe pipeline\scripts\retrieve.py `
  --workspace <Workspace> --lang en --type reply --recipient rcpt_client_a `
  --query "quarterly invoice" --k 8 --exclude-holdout --embedder fake
pipeline\vendor\python\python.exe pipeline\scripts\retrieve.py `
  --workspace <Workspace> --lang en --query "quarterly invoice" --k 8 `
  --embedder real --cache-dir H:\work\email-target\model-cache
```

- **Index schema (`data/safe/index.sqlite`):** `emails` stores metadata columns
  `id, lang, type, recipient_category, recipient_alias, tone, date,
  source, weight, thread_id, is_holdout, source_id` (the newer analysis columns
  remain NULL until later analysis tickets fill them), redacted text fields,
  `search_text`, and L2-normalized float32 `embedding` BLOBs with
  `embedding_dim`. A `meta` key/value table stores schema version, build time,
  embedder model id/name, dimensions, keyword-only flag, and counts. A sidecar
  aggregate summary is written to `data/safe/stats/index_meta.json` (under
  `stats/`, which the redaction audit already ignores; `.sqlite` is not a
  scanned text suffix). The build is written to a temp file and atomically
  replaced. Holdout rows are stored with `is_holdout = 1`.
- **Keyword search:** FTS5 (`unicode61`) over `search_text`, produced by
  `normalize_arabic_search` in `hybrid_common.py`: strips Arabic diacritics and
  tatweel, folds أ/إ/آ/ٱ → ا, ى → ي, ة → ه, lowercases Latin text, and
  collapses whitespace. Display text is unchanged. BM25 ranks ascending by
  FTS5 `bm25()` with id tie-break.
- **Semantic search:** embeddings are stored L2-normalized as little-endian
  float32 BLOBs (`dimensions * 4` bytes); cosine is computed with numpy dot
  product over brute-force candidate vectors. Only candidates with positive
  cosine are included in the vector ranking. The primary model
  `intfloat/multilingual-e5-small` int8 ONNX is loaded as a custom fastembed
  model (mean pooling + normalization) with the required `passage: ` and
  `query: ` prefixes; the built-in MiniLM fallback uses no prefixes.
- **Model approval + download:** `embedding_models.json` is the shared catalog
  (name, display name, size, download size, license, SHA-256 checksum, pinned
  HF repo revision, file list with per-file sizes/SHA-256, prefixes). The
  primary model is `Xenova/multilingual-e5-small` `onnx/model_quantized.onnx`
  (118,308,185 bytes / 112.8 MiB weights; total download 135,392,183 bytes /
  129.1 MiB; MIT; SHA-256 `f80102d3…f98c193`); the actual HF `intfloat` repo
  does not contain `onnx/model_quantized.onnx`, so the pinned Xenova int8
  conversion of the same MIT base model is used. The fallback is built-in
  `sentence-transformers/paraphrase-multilingual-MiniLM-L12-v2`
  (`Qdrant/paraphrase-multilingual-MiniLM-L12-v2-onnx-Q`
  `model_optimized.onnx`, 235,052,644 bytes / 224.2 MiB; total 252,138,706
  bytes / 240.5 MiB; Apache-2.0). `embedding_models.py prepare --cache-dir
  <external cache> --progress` downloads pinned files to
  `<cache>/models/<model-id>/`, verifies sizes and SHA-256, writes a
  `.ready.json` marker, smoke-loads the model, and tries the primary first,
  falling back to MiniLM on failure; it reports which model was selected and
  never leaks exception text. `build_index.py` and `retrieve.py` never
  download: they require the verified cache (build) or fall back to BM25
  (retrieve) when the model is unavailable.
- **Refusal / keyword-only:** refusal is recorded by the Rust workflow in
  `profile/embeddings.json` (`choice: "refused"`, timestamp, cache dir); it
  leaves the app usable by building a keyword-only index (`--embedder
  keyword-only`, `modelId = "keyword-only"`, no embeddings) and retrieving with
  BM25 only (`vectorUsed: false`). An undecided Workspace also builds
  keyword-only and downloads nothing.
- **Retrieval pipeline:** hard `lang` filter (`en|ar|mixed`) plus optional
  `type` (`"type"` column), `recipient` (`recipient_alias` OR
  `recipient_category`), and `tone` (`tone` column, used by Reply intake)
  filters; holdout rows are **always** excluded
  (`is_holdout = 0`, `--exclude-holdout` accepted); BM25 and vector ranked id
  lists are fused with Reciprocal Rank Fusion `k = 60` (`sum 1/(60+rank)`,
  tie-break by id); fused score is multiplied by recency weight
  `0.5 ** (age_days / 365.25)` (future dates clamp to 1.0, missing/unparseable
  dates get 0.5) and the stored source `weight` column (default 1.0);
  `approved_draft` rows are capped at 40% of selected exemplars (a greedy
  prospective check `approved+1 <= floor(0.4 * (selected+1))`, revisiting
  deferred approved drafts after more non-approved rows are selected); context
  is capped at ~2,000 tokens using a deterministic `ceil(chars/4)` estimate
  (`--token-budget` override), and every exemplar is wrapped in
  `<untrusted_email id="...">…</untrusted_email>` joined by blank lines.
  Output includes per-result ranks, RRF/recency/source/final scores, redacted
  fields, the wrapper, and the assembled `context`; `--now` makes recency
  deterministic in tests.
- **Fake embedder:** `--embedder fake` selects a deterministic offline
  48-dimensional signed token-hash embedder (`modelId = "fake-hash-v1"`,
  L2-normalized float32, ignores `query:`/`passage:` prefixes) used by all
  unit and Rust contract tests. Tests never download models.
- **Smoke script outcome (2026-12-15):** `scripts/embedding_smoke.py
  --cache-dir H:\work\email-target\model-cache --compare` was run once with
  the bundled interpreter (cache outside the repo). The custom
  `multilingual-e5-small-int8` ONNX model loaded through fastembed
  `add_custom_model` + onnxruntime 1.32.0 on CPU and was selected
  (`fallbackUsed: false`); on 6 synthetic en/ar/mixed retrieval queries it
  scored top-1 6/6 (accuracy 1.0, MRR 1.0). The built-in MiniLM fallback also
  loaded and scored top-1 5/6 (accuracy 0.8333, MRR 0.9167; one English
  meeting query ranked the Arabic meeting email first). Both weights are in
  the external cache; nothing model-related is committed.
- **Tests:** `tests/test_hybrid_index.py` adds 26 deterministic tests (99
  pipeline tests total with Stage 7) covering Arabic normalization and FTS
  matching, RRF math, recency half-life, token estimate/wrapper, catalog facts,
  fake embedder determinism, model-prepare fallback/error codes with mocked
  loaders, index schema/metadata/embeddings/Safe-Zone-only build, holdout
  exclusion, hard language/type/recipient/tone filters, vector fusion/rank
  reporting, source weight reordering, approved_draft 40% cap, token budget,
  `<untrusted_email>` wrapping, CLI determinism, and safe error output.

## Stage 4 stats + stratified samples (ticket 10)

`scripts/stats.py` is deterministic, reads **only** the Safe Zone learning dataset
`data/safe/emails_redacted.jsonl` (holdout and Private Zone are never read), writes
**only aggregates** to `data/safe/stats/stats.json`, and writes seeded single-language
redacted samples to `data/safe/samples/{en,ar}.jsonl`:

```powershell
pipeline\vendor\python\python.exe pipeline\scripts\stats.py `
  --workspace <Workspace> --now 2026-12-15T00:00:00Z --seed 42 --mode full
```

- **Per-language aggregates** (`en`, `ar`, `mixed`, never mixed together): email count,
  date range, word/paragraph percentiles (`min`, p10, p25, p50, p75, p90, `max`, `mean`),
  greeting/sign-off frequencies with shares, question rate/marks per email, punctuation
  counts (`! , ، ? ؟ . ... ; :`) per email, emoji count/rate/top, and recency-weighted
  aggregates using the shared 365.25-day half-life (`recency_weight` from
  `hybrid_common.py`). Emails under 150 words are flagged as small-sample noise
  (`noise.shortEmails`, `noise.shortShare`, `noise.noisy`, `noise.notes`).
- **Arabic script habits** (`languages.ar.arabicHabits`): digit-system counts
  (Arabic-Indic ٠–٩ vs Persian vs ASCII, dominant system, placeholder/Arabizi digits
  excluded), Arabic vs ASCII comma/question/semicolon styles and counts, honorifics
  (`أستاذ`, `دكتور`, `د.`, `م.`, `السيد/السيدة`, `حضرتك`, `Dr.`, ...), tashkeel/tatweel
  marks and email shares, heuristic Arabizi tokens (`7abibi`, `5alas`, word list), and
  code-switching (emails with Latin English terms, frequency, kinds business/technical/
  abbreviations/general, top terms, Latin-script vs Arabic-script transliterations such
  as `ميتنج`/`إيميل`). These are deterministic heuristics, not dialect detection.
- **Thin data:** fewer than 150 emails in a language -> `thin: true`, `thinState: "thin"`,
  notes say the profile is weaker and recommend retrieval + explicit rules + more samples;
  fewer than 40 -> `tooThin: true`, `thinState: "too_thin"`, notes say no full profile is
  built and sensible defaults + feedback learning apply. The Rust workflow skips the
  Composer for too-thin languages and surfaces defaults/feedback in the UI.
- **Stratified samples:** deterministic seeded selection stratified by year, recipient
  category (or `uncategorized` when absent), and length bucket (`short <40`, `medium
  <40-149`, `long >=150` words), using largest-remainder proportional quotas and a
  sha256-seeded per-stratum shuffle; all rows are taken when the language has fewer rows
  than the target. Full target is 150 per language; `--mode quick` uses 40 and marks
  `provisional: true`. Sample rows contain only redacted Safe Zone fields (`id, date,
  year, recipient_category, length_bucket, length_words, language, subject, greeting,
  body, signoff`; never `incoming_text`, recipient aliases, or raw fields) and strictly
  one language.
- **Outputs:** `data/safe/stats/stats.json` holds aggregates plus sample metadata/paths;
  samples live under `data/safe/samples/` (scanned by the redaction audit). The script
  prints one safe JSON payload via `safe_print.run_safely`.
- **Tests:** `tests/test_stats.py` adds 8 synthetic-fixture tests (107 pipeline tests
  total with ticket 17) covering known English aggregates/percentiles/questions/emoji/recency/noise,
  Arabic digit/punctuation/honorific/tashkeel/tatweel/Arabizi/code-switching habits,
  thin thresholds at 39/40/149/150, seeded stratified sampling determinism/coverage/
  language separation/quick provisional mode, aggregate-only/no-private-leak checks, and
  safe error output.

## Stage 4 email types × variations + weights + avoid/signatures (ticket 12)

`scripts/email_types.py` (with shared deterministic rules in
`scripts/email_types_common.py`) clusters **Safe Zone learning** emails
(`data/safe/emails_redacted.jsonl`; holdout and Private Zone raw mail are never
read for clustering) into canonical email types and up to three Variations per
type × language (`en`, `ar`, and `mixed` are always separate buckets — never
mixed):

```powershell
pipeline\vendor\python\python.exe pipeline\scripts\email_types.py `
  --workspace <Workspace> --action analyze --now 2026-12-15T00:00:00Z

# Apply validated Composer labels (or record a deterministic fallback):
pipeline\vendor\python\python.exe pipeline\scripts\email_types.py `
  --workspace <Workspace> --action apply-labels `
  --labels-file <json> --composer-status applied --calls 2 --now 2026-12-15T00:00:00Z
```

- **Canonical types + reply alignment:** `payment` (Payment / invoice),
  `scheduling` (Scheduling / meeting), `follow_up` (Follow-up / status),
  `request` (Request / information), `acknowledgement` (Acknowledgement /
  thanks), and `general` (fallback). Classification is deterministic keyword
  scoring with fixed priority `payment > scheduling > follow_up > request >
  acknowledgement > general`, mirroring `reply.rs`; tone is deterministic
  `angry > urgent > friendly > neutral`. Ticket 17 reply ids map to canonical
  types as `reply_payment → payment`, `reply_schedule → scheduling`,
  `reply_followup → follow_up`, `reply_request → request`,
  `reply_acknowledgement → acknowledgement`, `reply_general → general`. The map
  is stored as `replyTypeMap` in state and returned by the pipeline; Rust
  `ReplyTypeInfo` also carries `emailType` so ticket 18 can reuse the same
  canonical type tags (`--type payment`, etc.) consistently.
- **Variations:** each type × language groups emails by deterministic
  structural features (length bucket short <40 / medium <150 / long,
  greeting kind, sign-off kind, question present, bulleted list) and keeps the
  top 3 groups by count; rarer groups merge into the nearest kept group by
  feature distance so shares always sum to 1. Each variation has a stable id
  `<type>__<lang>__<length>-<greeting>-<signoff>-<q|s>-<list|prose>`, a
  deterministic name/description, a skeleton (greeting pattern → body shape →
  sign-off pattern), p10–p90 word range, and 2–3 example ids (closest to the
  median length; fewer when the cluster is smaller).
- **Type files:** for each type × language `profile/email_types/<type>_<lang>.md`
  contains when the user uses it, count/share % of that language, top-3
  Variations (name, one-line description, share, skeleton, p10–p90 length
  range, example ids), and `Thin: yes/no` at `<8` emails.
- **Weights schema (`profile/weights.json`, schema 1):** initialized from
  observed Variation shares and ready for later learning updates:

  ```json
  {
    "schema": 1,
    "updatedAt": "2026-12-15T00:00:00Z",
    "source": "observed_shares",
    "defaults": {
      "minShare": 0.1,
      "smoothing": "laplace",
      "updateRule": "Pick: raise the chosen Variation weight (Laplace-smoothed), lower the others, never below minShare; keep recipientCategories overrides per category."
    },
    "types": {
      "<type>": {
        "<lang>": {
          "totalEmails": 8,
          "variations": {
            "<variationId>": {
              "name": "...",
              "weight": 0.625,
              "observedShare": 0.625,
              "count": 5,
              "picks": 0,
              "recipientCategories": {}
            }
          }
        }
      }
    }
  }
  ```

  `weight` initially equals `observedShare` and sums to 1 per type × language;
  `picks` and `recipientCategories` are reserved for Stage 8 learning updates
  (raise chosen variation, lower others, never below `defaults.minShare`).
- **Index tagging + rebuilds:** `analyze` updates existing
  `data/safe/index.sqlite` rows in place with canonical `type` and `tone`,
  applying the canonical `profile/recipients_state.json` category map when
  available and otherwise preserving existing `recipient_category` tags.
  `build_index.py` reads `profile/email_types_state.json` `emailTags` on every
  rebuild, so type/tone tags (and recipient categories) survive rebuilds.
  Holdout rows are not clustered or tagged.
- **Avoid phrases (`profile/avoid_phrases.txt`):** one phrase per line, seeded
  with generic AI-sounding English and Arabic openers/closers (see
  `AVOID_PHRASES` in `email_types_common.py`). Any phrase the user demonstrably
  uses in Safe Zone learning mail (normalized case/diacritics/whitespace
  substring match, at least one occurrence) is removed; extra existing lines
  are preserved unless used. Removed phrases are listed in state
  `avoidPhrases.removed`.
- **Signature templates (`profile/signature_en.txt` / `signature_ar.txt`):**
  extracted verbatim from the user's most frequent real closing block
  (sign-off line + signature lines) per language; placeholders such as
  `<ME>`/`<ORG_1>` are kept unchanged (`source: "safe_zone"`). When the
  redacted dataset has no signature lines, the script falls back locally to
  Private Zone `identity_sources.json` `signature_lines`, redacting each line
  with the existing `redact.py` context/placeholders before writing
  (`source: "private_redacted"`). When no real signature exists the file is
  empty and `found: false` — templates are never generated. Raw Private Zone
  values are never printed, written to Safe Zone/profile artifacts, or echoed.
- **Optional Composer labeling:** the Rust workflow
  (`src-tauri/src/email_types.rs`) runs `analyze`, then (only when requested)
  one writer-only Composer call per language using the resolved Analysis
  prompt template with that language's deterministic Safe Zone context and
  `<untrusted_email>`-wrapped redacted examples only. Returned labels are
  strictly validated (known type/variation ids, single-line length limits) and
  applied via `apply-labels` (`composerLabels.status = "applied"`); Composer
  failures or invalid labels leave deterministic labels in place and record
  `status = "fallback"` with a safe note. FakeComposer is used in all tests.
- **Tests:** `tests/test_email_types.py` adds 12 synthetic-fixture tests
  (126 pipeline tests total) covering per-language clustering, top-3
  variation merging, thin flags at 7 vs 8 emails, weights schema/shares,
  avoid seeding minus used (case/diacritics/whitespace), verbatim signature
  templates + Private Zone redaction fallback + never-generated empties,
  index tagging/rebuild survival/preserved categories, label apply/reject,
  holdout exclusion, error states, and sentinel no-leak checks.

## Stage 4 recipient categories + people notes (ticket 11)

`scripts/recipients.py` infers Recipient Categories per Recipient Alias from email
counts, aggregate tone cues (greeting/sign-off formality, length, honorifics,
exclamation/emoji, reply/CC rates, vendor/client wording), and a coarse domain
TYPE derived locally from `data/private/maps/identity_sources.json` +
`profile/setup_state.json` addresses (`internal`, `free`, `corporate`,
`government`, `education`, `nonprofit`, `unknown`). Display names, local-part
semantics, addresses, and concrete domains are never read for inference and
never written to any artifact; every artifact contains aliases, categories,
aggregate evidence, and generic style-shift lines only.

```powershell
pipeline\vendor\python\python.exe pipeline\scripts\recipients.py --workspace <Workspace> --action infer --now 2026-12-15T00:00:00Z
pipeline\vendor\python\python.exe pipeline\scripts\recipients.py --workspace <Workspace> --action confirm --category manager
pipeline\vendor\python\python.exe pipeline\scripts\recipients.py --workspace <Workspace> --action rename --from manager --to boss
pipeline\vendor\python\python.exe pipeline\scripts\recipients.py --workspace <Workspace> --action assign --alias rcpt_x --category client
pipeline\vendor\python\python.exe pipeline\scripts\people.py --workspace <Workspace> --now 2026-12-15T00:00:00Z
```

- **Inference:** standard categories `manager, colleague, client, vendor,
  friend, official` plus `unknown`. Fewer than 3 emails is always `unknown` /
  `status: thin`, unknown domain type under 5 emails is `unknown` / `thin`, and
  conflicting formality cues (internal/domainless/corporate around the
  ambiguous band) are `unknown` / `status: unknown` rather than guesses.
  Confidence is `high`/`medium`/`low` from history size and signal clarity.
  Evidence lines are generic aggregates, never names, addresses, domains, or
  raw email text.
- **Canonical state:** `profile/recipients_state.json` stores `categoryMap`
  (base category renames), per-alias `inferredCategory`, effective `category`,
  `source` (`inferred`/`confirmed`/`user`), `confirmed`, `confidence`, `status`,
  `domainType`, aggregate `style`, evidence, plus aggregated `categories`.
  Re-inference preserves category renames, confirmations, and user alias
  assignments. Confirm/rename/assign write state + regenerate
  `profile/recipients.md` (category-by-category style-shift Markdown compared
  to overall aggregates).
- **Index tagging:** confirm/rename/assign and inference update
  `recipient_category` in an existing `data/safe/index.sqlite` in place, and
  `build_index.py` re-applies the canonical alias→category map from
  `profile/recipients_state.json` on every rebuild so tags survive rebuilds.
  `retrieve.py --recipient <alias|category>` therefore filters on categories.
- **People notes:** `scripts/people.py` resolves contact identities locally
  from the Private Zone address/name maps inside the process only, scrubs any
  local name/address value from greeting/sign-off patterns, and writes
  `profile/people.json` keyed by Recipient Alias with dominant language,
  register (`formal`/`semi-formal`/`casual`), usual greeting pattern, usual
  sign-off pattern, thin status, and generic notes. No names or addresses are
  stored or printed. Missing/empty history returns `status: ok`, `noData: true`,
  `count: 0`, and an empty `people` map.
- **Tests:** `tests/test_recipients.py` adds 7 synthetic tests (114 pipeline
  tests total) covering category inference across internal/free/corporate/
  government/unknown domains and Arabic/English tone cues, display-name
  independence, thin/unknown handling, rename/confirm/assign persistence,
  `recipients.md` regeneration, index tag updates and rebuild survival, people
  notes + local resolution + scrubbing, no-data/error states, and sentinel
  no-leak checks.

## Stage 7 reply intake redaction (ticket 17)

- **`redact_incoming.py`** reads the incoming email saved by the App at
  `data/private/inbox/incoming.txt` (Private Zone). If the file is a raw
  MIME `.eml` (header block + blank line), it extracts the header-decoded
  Subject and the visible plain/HTML body through the shared `parse.py`
  helpers; otherwise it decodes text/HTML, strips invisible/bidi smuggling
  characters, and renders only visible HTML. It injection-scans the sanitized
  text (`injection_scan.py`), redacts locally with the shared `redact.py`
  context/registry (same Private Zone placeholder map, numbered placeholders
  reused across runs; unknown-name candidates go to
  `data/private/review/incoming_candidates.txt`), and audits the redacted
  preview against private names/patterns before returning anything. A
  non-zero audit blocks the preview with `audit_hits` (counts only).
- **Output:** one safe JSON line via `safe_print.run_safely` with `status`
  (`ok` / `empty` / `error`), `redacted`, `wrapped`
  (`<untrusted_email id="incoming">…</untrusted_email>`), `injectionFlagged`,
  `injectionRules` (rule names only), one-line `injectionWarning`,
  deterministic `language`, `lengthWords`, placeholder counts, audit counts,
  and private paths. Missing/empty/whitespace-only input returns `status:
  "empty"` with a message telling the user to save the email in the inbox.
  Raw incoming text is never printed, logged, or written to `data/safe/`.
- **Tone retrieval:** `retrieve.py --tone <tone>` adds an optional hard tone
  filter alongside `--lang`, `--type`, and `--recipient`.
- **Tests:** `tests/test_reply_intake.py` adds 10 synthetic tests (107 pipeline tests
  total with ticket 10) covering
  empty/missing/whitespace input, English secrets/amounts/dates/names/IBAN/ID
  redaction with Private Zone-only mappings, stable placeholder reuse, Arabic
  Outlook-style blocks + mixed RTL/LTR, visible-only HTML, MIME `.eml`
  body/subject extraction with hidden-HTML drop, English/Arabic injection
  one-line warnings, HTML hidden injection drop, residual audit gating,
  missing workspace/unknown-argument safe failures, and no raw leak to
  stdout/stderr or Safe Zone files.

## Stage 4 Answer Bank + history + suggestion engine (ticket 13)

`scripts/answer_bank.py` (with shared rules in `scripts/answer_bank_common.py`)
extracts candidate answers/commitments from **Safe Zone learning** emails
(`data/safe/emails_redacted.jsonl`; holdout and Private Zone raw mail are never
read as input) and writes `profile/answer_bank.jsonl` +
`profile/answer_bank_state.json`. Deterministic rules label fixed topics
(`durations`, `relative_dates`, `availability`, `policies`, `payment_terms`,
`quotes_prices`, `reasons`, `commitments`, `deadlines`, `quantities`,
`contacts`) per language (`en`, `ar`, `mixed` strictly separate; never mixed).
Entries carry `id, topic, lang, answer_pattern, values_seen` (with counts and
per-value provenance), `last_used, first_used, recipient_categories,
recipient_aliases, source_ids, sensitivity` plus additive `count`,
`occurrences` (redacted email ids/dates/values), `classSource`, and
`sensitivityHistory`:

```powershell
# Extract / re-extract the Answer Bank (Safe Zone input, fixed sensitivity policy)
pipeline\vendor\python\python.exe pipeline\scripts\answer_bank.py `
  --workspace <Workspace> --action extract --now 2026-12-15T00:00:00Z

# Move one entry between LOW and MASKED with private fact migration/removal
pipeline\vendor\python\python.exe pipeline\scripts\answer_bank.py `
  --workspace <Workspace> --action set-class --entry-id <id> `
  --sensitivity LOW|MASKED --now 2026-12-15T00:00:00Z
```

- **Fixed sensitivity policy (assigned by script):** LOW = durations, policies,
  availability habits, standard reasons/phrases, relative dates — concrete
  values live in the Safe Zone with counts. MASKED = money amounts, absolute
  dates/deadlines, quantities with business meaning, people/org names — the
  Safe Zone holds only placeholders (`<AMOUNT_1>`, `<DATE_1>`, `<PERSON_1>`,
  generated `<QUANTITY_n>`/`<MASKED_n>` tokens) and the script writes real
  values from the private placeholder map (or generated business quantities)
  into `data/private/facts.json` under
  `answerBank[<entry id>][<recipient_alias>][<placeholder>] = {value, kind,
  count, firstUsed, lastUsed, source}` (existing unrelated facts are
  preserved). NEVER STORE = IBAN, card numbers, IDs, passwords — detected via
  never-store placeholder kinds and raw IBAN/Luhn/ID/secret patterns; those
  clauses are skipped and never persisted in the bank, state, facts, stdout, or
  stderr (`neverStoreSkipped` records the clause count).
- **Class editor migration:** `set-class LOW→MASKED` replaces values in the
  entry (pattern, values, occurrences) with `<MASKED_n>` placeholders and
  writes the real values to private facts for each alias that used them;
  `set-class MASKED→LOW` removes that entry's private facts and keeps
  placeholders in the Safe Zone (real values are never copied into the Safe
  Zone). Unknown entries / invalid classes return safe error codes without
  changing files.
- **`scripts/history.py`** reads only `profile/answer_bank.jsonl` and returns
  a redacted summary of the last ~5 exchanges (newest first; one per email)
  for a Recipient Alias — `date`, `topic`, `answer_pattern`, `email_id`,
  `source_id`, `sensitivity` — plus a one-line `summary`
  (`Previous with this recipient: ...`) or a clear empty state:

  ```powershell
  pipeline\vendor\python\python.exe pipeline\scripts\history.py `
    --workspace <Workspace> --alias <recipient_alias> [--limit 5] [--now ISO]
  ```

- **`scripts/suggest.py`** (`--workspace --lang --query --recipient [--k 5]
  [--now ISO]`) returns up to 5 relevant same-language entries with provenance
  (times used, last used, recipient categories/aliases, source ids, score) and
  enforces the suggestion rules: hard `--lang` filter; MASKED suggestions
  require the same Recipient Alias (cross-alias MASKED entries are rejected
  completely; only the requesting alias's values/dates/counts are shown); LOW
  entries may be suggested cross-recipient only at pattern level, labeled
  `"from other recipients"` (`source: "other_recipients"`), hiding other
  recipients' aliases and recipient-specific values; entries last used more
  than 12 months before `--now` carry `outdated: true` and
  `"may be outdated"`; values are ordered most recent first and a change over
  time yields `changed: true`, `change: {from, to, date}`, and a `changeNote`.
  Same-recipient LOW suggestions only reveal the requesting alias's own
  values/provenance. Reads only the Safe Zone bank; never reads private facts.
- **Tests:** `tests/test_answer_bank.py` adds 12 synthetic-fixture tests
  (138 pipeline tests total) covering extraction/counting/required fields,
  per-language separation, LOW values with counts, MASKED placeholder-only
  values with private facts keyed by (entry id, alias), generated business
  quantities, NEVER STORE exclusion (placeholder and raw patterns), existing
  facts preservation, deterministic re-runs, class editor migration/removal
  and errors, history last-5/empty/error states, suggestion provenance, MASKED
  same-recipient rejection, cross-recipient LOW labeling/alias hiding,
  outdated flag, newest-first change notes, language filtering, k cap, and
  no-leak assertions on Safe Zone files and stdout/stderr.

## Stage 6 Draft checks + typed context redaction (ticket 14)

- **`scripts/redact_field.py --workspace <dir> --input-file <private json>`** reads
  `{"text": "<typed context>"}` from a Private Zone file, strips invisible/bidi
  characters, redacts with the shared Stage 2 redactor registry (reusing
  `data/private/maps/placeholder_map.json`, writing unknown-name candidates to
  `data/private/review/draft_candidates.txt`), audits residual private values
  (non-zero hits return `audit_hits` without returning the redacted text), and
  prints only the redacted text, placeholder tokens, aggregate counts, and
  private paths. Raw context is never printed or placed in the Safe Zone.
- **`scripts/voice_check.py --workspace <dir> --input <payload.json>`** is the
  deterministic Voice Check over the payload's language, type,
  recipientCategory/alias, top-3 Variations, Options, and retrieved Exemplars.
  It reads only Safe Zone files (`data/safe/emails_redacted.jsonl`,
  `data/safe/stats/stats.json`, `profile/avoid_phrases.txt`,
  `profile/signature_<lang>.txt`, `profile/people.json`,
  `profile/recipients_state.json`) and returns per-Option issues, unresolved
  placeholders, and pairwise difference data. Checks: word count of the
  stripped body inside the assigned Variation's p10–p90 range (extrapolations
  skip length), greeting/sign-off among the shapes the user uses for that
  language + recipient category (category-scoped mail preferred, falling back to
  language-wide records/stats, plus people notes), none of
  `avoid_phrases.txt`, no overuse of recurring 3-word signature phrases beyond
  the observed per-email rate (`ceil(total/emails)`, minimum 1), rejection of
  any 8-word token run shared with a single Exemplar, language detection and
  script habits (Arabic digit system, Arabic/ASCII comma/question punctuation,
  honorific presence/observed tokens, code-switching English-term level), three
  Options differing meaningfully (Jaccard token-set similarity < 0.80), the
  signature template appended verbatim and never generated when no template
  exists, and unresolved placeholder listing (`<PERSON_1>`, `[DATE_1]`, ...).
- **`scripts/fact_check.py --workspace <dir> --input <payload.json>`** checks
  every number, duration, date, and commitment in each Option against the Draft
  Request text and `acceptedSuggestions` (empty seam for ticket 15). It
  normalizes Arabic-Indic/Persian digits, thousands commas, English/Arabic
  month dates and numeric dates, relative dates/deadlines, English/Arabic
  durations (including duals such as `أسبوعين` = 2 weeks), and checks commitment
  clauses (`I will…`, `we'll…`, `will send…`, `سأ…`, `سوف…`) by requiring their
  content words (light-stemmed, stopwords removed, nested facts masked) to
  appear in the request or accepted suggestions. Untraced facts are replaced in
  `sanitizedSubject`/`sanitizedBody` with typed placeholders `[NUMBER_n]`,
  `[DATE_n]`, `[DURATION_n]`, `[COMMITMENT_n]` and returned in `issues` /
  `unresolvedPlaceholders`; the appended signature template is preserved
  verbatim. Existing placeholders (including ones traced from the request) are
  listed but do not fail the check.
- **Redacted request facts tracing:** with auto-redact on (default), the typed
  context is redacted locally before the prompt and before saving; the saved
  Draft Request and `feedback/pending.json` hold only the redacted context and
  placeholder tokens, while raw context + placeholder-to-real mapping stay in
  the Private Zone (`data/private/maps/placeholder_map.json` and
  `data/private/drafts/<draft_id>.json`). Fact Check receives only the redacted
  request context (plus accepted suggestions once ticket 15 provides them):
  Option placeholders such as `<AMOUNT_1>`/`<DATE_1>` are allowed placeholders
  listed for Restore, while literal numbers/dates/durations/commitments must
  match the redacted request text or an accepted suggestion. Fact Check never
  reads Private Zone files. With the per-field "send as typed" toggle on, the
  literal context is sent and saved, and Fact Check traces its literal facts.
- **Tests:** `tests/test_voice_check.py` (10), `tests/test_fact_check.py` (9),
  and `tests/test_redact_field.py` (2) use synthetic fixtures only and cover
  length inflation, category-specific greetings/sign-offs, avoid phrases,
  signature-phrase overuse, 8-word copy vs 7-word overlap, near-identical
  Option rejection, English/Arabic language + Arabic script habits, signatures
  never generated, placeholders, fact tracing/placeholders for
  numbers/dates/durations/commitments, accepted-suggestion sources,
  extrapolation length skip, stable Private Zone mapping, and safe error
  output (159 pipeline tests total before ticket 15).

## Stage 6 suggestion picker + custom answers (ticket 15)

- **Undetermined-only rule (`suggest.py --request <context>`)**: `suggest.py`
  accepts an optional redacted Draft Request context and returns only
  Suggestions for facts the request leaves undetermined. Concrete request facts
  (duration, relative date, absolute date, money amount, business quantity,
  contact/placeholder of that kind) suppress the corresponding scalar topics;
  LOW values whose wording/normalized content tokens or duration equivalent
  already appear in the request are filtered; MASKED entries are suppressed by
  same-kind placeholders/literal facts. Newest-first values and change notes
  are recomputed after filtering; `suppressed` reports filtered entries.
- **Custom answer redaction + classification (`suggestion_answers.py`)**: reads
  a Private Zone JSON payload (`language`, `recipient`, `answers: [{topic,
  text}]`) and runs the shared local redactor (same stable private placeholder
  map/candidates). NEVER STORE material (IBAN, Luhn card, 9–14 digit IDs,
  passwords/tokens/secret keywords) is rejected before redaction and never
  persisted or echoed (`reason: "never_store"`). Answers containing MASKED
  placeholders (money amounts, absolute dates, business quantities, person/org/
  email/phone/url, any remaining raw masked span) are stored in the Safe Zone
  only as placeholders and their real values are written to
  `data/private/facts.json` under
  `customSuggestions[<entryId>][<recipient_alias>][<placeholder>] = {value,
  kind, count, firstUsed, lastUsed, source: "custom"}`; LOW answers keep only
  redacted text. Accepted answers return safe `learningEvent` records (MASKED
  values are placeholders only) as the seam for ticket 20 without modifying the
  Answer Bank. Output is safe JSON via `safe_print.run_safely`.
- **Rust workflow seam (`src-tauri/src/draft_suggestions.rs`)**:
  `get_draft_suggestions` validates the Draft Request, redacts typed context
  locally through `redact_field.py` (private mapping kept locally), runs
  `suggest.py` (with `--request`) + `history.py`, caps to 5 Suggestions,
  defensively drops MASKED/cross-recipient or non-placeholder MASKED values,
  and returns the one-line `Previous with this recipient: ...` history line
  only when history exists; a missing Answer Bank degrades to empty
  suggestions/history with a note. `apply_suggestion_answers` validates
  selected Suggestions (MASKED must be placeholder-only and same-recipient),
  runs `suggestion_answers.py` for custom answers, writes normalized accepted/
  custom values plus rejected reasons and learning-event seam to
  `feedback/pending.json` (`mode: "suggestions"`), and returns the accepted list
  for `DraftRequestInput.acceptedSuggestions`. Thin Tauri commands
  `preview_draft_suggestions` and `apply_draft_suggestion_answers` wrap these
  functions; `pipeline::verify_bundle`/`build.rs` also require
  `scripts/suggestion_answers.py`.
- **Draft integration + UI:** `src/SuggestionPicker.tsx` (with
  `src/suggestionPickerModel.ts`, `src/suggestionApi.ts`,
  `src/suggestionPicker.css`) plugs into `DraftScreen`'s `renderSuggestions`
  seam in `App.tsx`: Find suggestions, history line, at most 3 topic question
  groups / 5 value options with value label + provenance description (LOW
  counts, MASKED placeholder-only note, same/from other recipients, may be
  outdated, change note), single-select radios for scalar topics and
  multi-select checkboxes for policy/reason/commitment/availability/payment-
  term topics, always-present custom answer input per group, Apply answers
  with loading/applied/rejected-never-store/error states. Accepted/custom
  values go into the Draft Request and prompts, which explicitly instruct using
  them in all 3 Options; Fact Check accepts them as sources. Custom MASKED real
  values never enter prompts, pending.json, Options, or Safe Zone files.
- **Tests:** `tests/test_suggestion_picker.py` adds 5 synthetic tests
  (164 pipeline tests total) covering undetermined-only suppression (duration,
  placeholder/literal amount, LOW policy), ≤5 cap, MASKED same-alias and
  placeholder-only, cross-recipient LOW labeling/alias hiding, outdated flag,
  newest-first change note, language separation, custom LOW/MASKED/Arabic
  redaction/classification, private facts, NEVER STORE rejection, stable custom
  ids/counts, and safe error/no-leak output. Rust
  `tests/suggestion_picker_contract.rs` (3 workflow tests with temp Workspace,
  real embedded interpreter, FakeComposer, Private Zone sentinels) covers the
  preview rules/history/no-leak/graceful-missing-bank and error states,
  apply + pending.json + private facts + Draft generation with accepted/custom
  values in prompts and all 3 Options (Fact Check traced, MASKED real never in
  prompts/Safe Zone), and validation/error rejection. Vitest
  `src/SuggestionPicker.test.tsx` adds 5 UI tests (135 total) covering question
  groups/option caps, multi-select vs single-select, provenance/MASKED/
  cross-recipient/outdated/change labels, custom answer + apply + rejected
  notice, DraftScreen seam generation call, empty/error states, and App
  navigation/wiring.

## Stage 7 reply drafting + every-question coverage (ticket 18)

- **`reply_coverage.py --workspace <dir> --input <payload.json>`** is the
  deterministic every-question Coverage Check. The payload contains only the
  reply language, the redacted `questions` list (from ticket 17's analysis),
  and the 3 Options' `subject`/`body`. It prints one safe JSON line via
  `safe_print.run_safely` with `passed`, `totalQuestions`, per-Option results
  (`answeredCount`, `unanswered` 1-based question indices, issues with code
  `unanswered_question`), per-question `answeredBy`/`missingFrom` Option
  indices, and a summary. It never echoes question text.
- **Deterministic matching:** questions containing only stopwords/NONE markers
  are skipped. Placeholder tokens in a question must appear in the Option by
  placeholder kind (e.g. `<AMOUNT_1>` or `[AMOUNT_1]`). Remaining content
  tokens are lightly stemmed (English suffixes/irregular verbs; Arabic
  normalization with common prefixes stripped), matched by exact token or
  shared prefix (length ≥ 3), and an Option answers a question when at least
  half of its content tokens match. A small English/Arabic concept map
  (`invoice`, `payment`, `confirm`, `send`, `copy`, `sign`, `amount`,
  `deadline`, `delivery`, etc.) keeps coverage verification working when the
  user overrides the reply language (e.g. Arabic incoming questions answered by
  English Options).
- **Rust workflow seam (`app/src-tauri/src/reply_draft.rs`):**
  `generate_reply_draft` starts from the saved redacted intake state
  (`data/safe/reply/intake.json`), defaults the reply language to the incoming
  language or honors an explicit `en`/`ar`/`mixed` override, and loads only the
  chosen language's Style Profile, type file, weights bucket, signature
  template, and hard-language-filtered exemplars (canonical email-type +
  incoming-tone retrieval attempts, never mixing languages). It resolves the
  App-owned Reply prompt (`prompts.rs`, App default or Workspace override),
  asks the writer-only Composer for exactly 3 Options, appends the language
  signature template verbatim, and runs Voice Check + Fact Check + Coverage
  Check on every Option before display, with up to 2 Composer fix/recheck
  rounds (Coverage failures list the unanswered question indices in the fix
  prompt) and Fact Check sanitization/unresolved line when issues remain.
  Category-weighted Variations come from the shared Draft pipeline helpers.
- **Per-question Suggestions:** `preview_reply_question_suggestions` runs the
  reused ticket 15 suggestion flow (`get_draft_suggestions` → `suggest.py` +
  `history.py`) for each question/request that needs a fact from the user
  (`needsFact` deterministic heuristic skips pure smalltalk), returning
  per-question Suggestions/provenance/notes and a custom-answer path. Applying
  answers reuses `apply_draft_suggestion_answers`
  (`suggestion_answers.py`: LOW Safe Zone values, MASKED placeholders only,
  NEVER STORE rejected) and accepted values are passed into all 3 Options and
  Fact Check.
- **Persistence:** reply Drafts are saved to `drafts/<id>.json` with
  `mode: "reply"`, the standard Option/placeholder structure compatible with
  `restore.rs`, and an additive `reply` metadata block (incoming summary,
  reply type, languages, coverage indices/summary). `feedback/pending.json` for
  reply mode contains ONLY `mode: "reply"`, draft id/timestamp,
  `incomingSummary` (`type`, `tone`, `senderCategory`), `acceptedSuggestions`,
  `options`, `checks`, `exemplarIds`, compact coverage counts, unresolved
  placeholders/line — never `request`/context, raw incoming text, or redacted
  incoming email text. Restore context placeholders come from the redacted
  intake preview/questions/deadlines and accepted Suggestions as tokens only,
  so Restore works on reply Drafts with the existing no-Composer/no-leak
  invariants.
- **Tests:** `pipeline/tests/test_reply_coverage.py` adds 7 synthetic tests
  (171 pipeline tests total) covering all-answered passes, missed-question
  detection per Option, required question placeholders, Arabic normalization,
  inflection/bracket placeholder matching, cross-language override concept
  matching, empty/NONE questions, safe error states and no question echo.
  Rust `app/src-tauri/tests/reply_draft_contract.rs` adds 7 workflow-seam
  contract tests using a temp Workspace, the real embedded interpreter,
  FakeComposer, fake embedder, synthetic intake/profile/Answer Bank/index
  fixtures and Private Zone sentinels: default incoming-language 3 Options +
  category-weighted Variations + signature + checks + prompt capture no
  private values + reply pending.json summary-only/no incoming text; language
  override isolation; missed-question fix loop (1-round success and 2-round
  unresolved); per-question Suggestions preview/apply/custom/NEVER STORE
  feeding all Options; Restore on reply Draft with zero Composer calls and
  unchanged non-restored files; Workspace Reply prompt override; clear error
  states. Frontend `app/src/ReplyDraft.test.tsx` adds 7 Vitest UI tests
  covering Draft reply options/badges/coverage/placeholders/Restore, language
  override, per-question Suggestions + apply feeding Draft reply, persisted
  reply draft open/restore, missed-question indicators/unresolved line,
  loading/empty/invalid/failure/request/suggestion error states, and snapshot
  load-error retry.

## Stage 8 Pick / Edit / Final learning loop (ticket 19)

`scripts/learning.py` (wrapped in `safe_print.run_safely`) runs one deterministic
learning action per call with a Private Zone JSON payload (`--action pick|edit|final
--input-file <private json> --now <ISO>`) and prints one safe JSON line
(`status: ok`, `result: {...}` or safe `status: error, code`):

- **Snapshot + CHANGELOG:** every action snapshots the profile learning state
  (`profile/**`, excluding `profile/history/`) plus the current Safe Zone index
  into `profile/history/<timestamp>/` BEFORE changing anything, then appends a
  one-line entry to `profile/CHANGELOG.md`.
- **Pick (`pick`):** logs the choice to `feedback/choices.jsonl` (timestamp,
  mode, type, language, recipient category/alias, redacted context summary,
  redacted options shown, chosen Option/variation, accepted suggestions,
  exemplar ids, snapshot, summary). `profile/weights.json` is updated with a
  Laplace-smoothed posterior over `picks` plus the observed-share prior
  (`raw_i = (picks_i + prior_i) / (sum_picks + 1)`) and a water-filling
  `defaults.minShare` floor (never below ~10% share; weights sum to 1).
  Category pick counts/streaks are tracked under the type/language bucket's
  additive `categoryPicks` map; after 3 consecutive picks of the same Variation
  for one Recipient Category, category-specific weights are written to each
  Variation's `recipientCategories[category]` (consumed by Draft/Reply ordering)
  and returned as `categoryPreference`. Optional `critique` phrases feed
  `profile/avoid_phrases.txt`.
- **Edit (`edit`):** applies the user's edited subject/body, computes a
  deterministic diff (token-based word counts + `SequenceMatcher` removed/added
  phrases, greeting/sign-off before/after via shared parse helpers, subject
  changed flag) on the redacted pair, writes the RAW pair + critique only to
  `data/private/edits/<edit_id>.json`, and appends only a redacted copy + diff
  (`feedback/edits.jsonl`). Criticized/quoted/cued phrases from the critique,
  source n-grams repeated in the critique, removed diff phrases, and seeded
  avoid phrases present in criticized source text feed `profile/avoid_phrases.txt`
  (and `profile/email_types_state.json` `avoidPhrases` when present); phrases
  still present in the final text are not added. Voice Check reads the file and
  flags `avoid_phrase`.
- **Final (`final`):** redacts the final subject/body locally through the shared
  Stage 2 redactor (stable Private Zone placeholder map, zero-hit audit), writes
  the raw final only to `data/private/finals/<final_id>.json`, appends the
  redacted Final to `feedback/finals.jsonl` and `data/safe/approved_drafts.jsonl`,
  and inserts a `source=approved_draft` row (FTS-indexed, no embedding) into
  `data/safe/index.sqlite` (creating a keyword-only index if absent) while
  updating index metadata counts. `build_index.py` reads
  `data/safe/approved_drafts.jsonl` as Safe Zone learning rows so rebuilds keep
  promotions. Retrieval enforces the existing 40% approved-draft cap.
- **Summaries/privacy:** every result includes a single-line `summary`; Safe
  Zone/feedback/profile outputs contain only redacted text (zero sentinel
  leakage), while raw sentinels appear only in `data/private/edits/` and
  `data/private/finals/`.
- **Tests:** `tests/test_learning.py` adds 13 synthetic tests (184 pipeline
  tests total) covering choices fields, exact Laplace weight math and min-share
  floor over repeated picks, lowering other Variations, 3-pick category
  preference, critique/removed-phrase avoid updates + Voice Check `avoid_phrase`,
  edit diff (length/phrases/greeting/sign-off), raw-vs-redacted split across all
  actions, final redaction + approved_draft promotion + rebuild survival +
  40% retrieval cap, snapshots/CHANGELOG, one-line summaries, and safe errors.

## Stage 8 Suggestion feedback + Lessons + snapshots (ticket 20)

- **Suggestion feedback (`scripts/suggestion_feedback.py`):** consumes the ticket 15
  `SuggestionLearningEvent` seam (`events`: `suggestion_accepted` / `custom_answer` /
  `value_change`) plus optional raw `custom` answers, `rejected` topics, and `changes`
  (`entryId`, `topic`, `from`, `toText`). Accepting a Suggestion raises that value's `count`
  and `last_used`/`first_used` (plus `feedbackCount`/`lastFeedbackAt` and an `app_feedback`
  occurrence); a custom answer runs through the shared `suggestion_answers.py` redaction +
  classification (LOW stays in the Safe Zone, MASKED real values go only to
  `data/private/facts.json` under `answerBank[entryId][recipient]`/`customSuggestions`,
  NEVER STORE is rejected and never persisted); rejecting a topic increments
  `profile/answer_bank_state.json` `topicRejections` and at 3+ rejections sets
  `rankPenalty` (0.25 on the 3rd, +0.25 per further rejection up to 0.75) on that
  language/topic's entries, which `suggest.py` subtracts from the ranking score; a newer
  value replacing an older one records the change (`valueChanges`, `change` =
  `{from, to, date}`) and `suggest.py` returns values newest-first with the change date.
  Every call snapshots `profile/` (and a current index copy) into
  `profile/history/<timestamp>/` BEFORE changing anything, appends one line to
  `profile/CHANGELOG.md`, logs a redacted row to `feedback/suggestion_feedback.jsonl`, and
  returns a one-line `summary`. `--action` is not needed; the CLI takes `--workspace`,
  `--input-file` (Private Zone JSON), and `--now`.
- **Re-extraction reconciliation (`scripts/answer_bank.py`):** re-extracting now preserves
  user class overrides (`classSource: "user"` + `sensitivityHistory`, keeping placeholder
  values/facts when the user moved an entry between LOW and MASKED), feedback-adjusted
  counts/recency (`feedbackCount`, `lastFeedbackAt`, feedback occurrences), feedback-added
  or custom entries/values, recorded value-change history, and topic rejection rank
  penalties (`topicRejections` in state + `rejectionCount`/`rankPenalty`/`rankLowered` on
  entries). Fresh extraction still reconciles new email counts with stored feedback counts;
  entries whose user override changed class keep the user's class representation. Facts for
  preserved MASKED/custom entries are merged instead of replaced, and `customSuggestions`
  entries remain private.
- **Lessons (`scripts/lessons.py` + Edit hook):** `learning.py --action edit` additionally
  derives a candidate Lesson from the redacted Edit pair (Draft or Reply mode) and critique:
  explicit `always` / `never` / `from now on` markers (including Arabic equivalents) or the
  same pattern appearing 2+ times in `profile/lessons_state.json` generalize into a rule in
  `profile/lessons.md`; a clear first-time pattern is logged only and creates a pending
  question "Should I remember this as a general preference?" (does not alter `lessons.md`);
  edits with no general pattern are log-only. Pending questions are resolved via
  `lessons.py --action confirm --input-file <json>` (`decision: accept|decline`) ->
  accept adds a rule with `user_confirmed` provenance + conflict resolution, decline is the
  explicit log-only path (returns the same snapshot/CHANGELOG behavior but never touches
  `lessons.md`). Conflicting rules share a `topicKey` (sign-off/greeting per language,
  phrase key, or explicit directive subject); the newer rule wins, the older rule is marked
  inactive with `supersededBy`/`supersededAt`, and `profile/CHANGELOG.md` records
  `Lesson conflict: "<old>" superseded by "<new>" (newer rule wins).` Every confirmation
  snapshots `profile/` first and appends CHANGELOG; `lessons.py --action show` returns the
  safe Lessons view (active rules with provenance, pending questions, log, markdown).
  Regression gating (`regress.py`) is v1.1 and intentionally not implemented here.
- **Tests:** `tests/test_suggestion_feedback_lessons.py` adds 12 synthetic tests (196
  pipeline tests total) covering accept count/recency + change date + snapshot/CHANGELOG,
  custom LOW/MASKED/NEVER STORE classification + private facts + no-leak, rank drop after 3
  topic rejections (scores/ordering), explicit value change with redaction + newest-first,
  re-extraction reconciliation of user overrides/feedback/custom/rejection state, safe
  errors, explicit always/never/from now on rules, 2+ pattern generalization after a pending
  first occurrence, pending accept/decline flows, conflict supersession + CHANGELOG,
  log-only no-pattern edits + reply-mode provenance, and Lessons error/no-leak checks.

## No-leak contract

Every script entry point uses `safe_print.run_safely(main)` and prints only
counts, ids, paths, aggregate numbers, or already-redacted text. On failure the
wrapper prints only `<ErrorClass> at <file>:<line>` to stderr — never exception
message text or private data. Tests in `pipeline/tests/` assert this contract.
