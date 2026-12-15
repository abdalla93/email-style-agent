# Pipeline (embedded Python)

The deterministic part of Email Style Agent: Python scripts and their tests.
The App ships a build-time-vendored CPython 3.13.17 embeddable runtime and
invokes these scripts by absolute path. Users never need Python, pip, or a
network connection at runtime.

## Layout

```
pipeline/
├── run_tests.py              # stdlib test runner (safe output + PIPELINE_RESULT JSON)
├── requirements.txt          # build-time vendored wheels (libpff-python==20261030)
├── scripts/
│   ├── safe_print.py         # shared safe output + error wrapper (Ground Rule 3)
│   ├── smoke.py              # FTS5 + Workspace roundtrip smoke script
│   ├── pst_adapter.py        # Outlook classic PST Source Adapter -> .eml + manifest
│   ├── vendor_python.py      # fetch/extract CPython 3.13.17 embeddable + enable site-packages
│   └── vendor_wheels.py      # install requirements into vendored site-packages + manifest
├── tests/                    # synthetic-fixture unit tests only
│   ├── fixtures/
│   │   ├── synthetic_sent.pst     # 100% synthetic Outlook PST fixture
│   │   ├── pst_source/            # committed synthetic .eml sources
│   │   ├── generate_pst_fixture.py
│   │   └── README.md              # provenance, contents, hashes, license notes
│   ├── test_pst_adapter.py        # preview/import/From filter/attachment/error tests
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
- Later tickets add wheels (for example `numpy`, `fastembed`) to
  `requirements.txt` with an import annotation and re-run `vendor_wheels.py`.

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
PIPELINE_RESULT {"failed": 0, "passed": 29, "schema": 1, "skipped": 0, "tests": [...], "total": 29}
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

## Outlook PST Source Adapter (ticket 06)

`scripts/pst_adapter.py` is the Outlook classic Source Adapter (ADR 0004). It sits
behind the `SourceAdapter` contract in the Rust core and only converts Sent mail to
plain `.eml` files; parsing, redaction, indexing, and metadata stay downstream.

```powershell
# Preview folder candidates and counts (no files written)
pipeline\vendor\python\python.exe pipeline\scripts\pst_adapter.py preview `
  --workspace <Workspace> --pst <Sent-Items-export.pst>

# Convert user-confirmed Sent folders into .eml files + manifest
pipeline\vendor\python\python.exe pipeline\scripts\pst_adapter.py import `
  --workspace <Workspace> --pst <Sent-Items-export.pst> `
  --source-id src_outlook_0001 --folder "Sent Items"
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
  (provider type, label, stable `source_id` such as `src_outlook_0001`, status,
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
- **Tests:** `tests/test_pst_adapter.py` (9 tests) runs against
  `tests/fixtures/synthetic_sent.pst`; fixtures and provenance are documented
  in `tests/fixtures/README.md`.

## No-leak contract

Every script entry point uses `safe_print.run_safely(main)` and prints only
counts, ids, paths, aggregate numbers, or already-redacted text. On failure the
wrapper prints only `<ErrorClass> at <file>:<line>` to stderr — never exception
message text or private data. Tests in `pipeline/tests/` assert this contract.
