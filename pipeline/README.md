# Pipeline (embedded Python)

The deterministic part of Email Style Agent: Python scripts and their tests.
The App ships a build-time-vendored CPython 3.13.17 embeddable runtime and
invokes these scripts by absolute path. Users never need Python, pip, or a
network connection at runtime.

## Layout

```
pipeline/
├── run_tests.py              # stdlib test runner (safe output + PIPELINE_RESULT JSON)
├── requirements.txt          # build-time vendored wheels (pip syntax, # import: annotations)
├── scripts/
│   ├── safe_print.py         # shared safe output + error wrapper (Ground Rule 3)
│   ├── smoke.py              # FTS5 + Workspace roundtrip smoke script
│   ├── vendor_python.py      # fetch/extract CPython 3.13.17 embeddable + enable site-packages
│   └── vendor_wheels.py      # install requirements into vendored site-packages + manifest
├── tests/                    # synthetic-fixture unit tests only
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
- Later tickets add wheels (for example `libpff-python`, `numpy`, `fastembed`)
  to `requirements.txt` with an import annotation and re-run `vendor_wheels.py`.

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
PIPELINE_RESULT {"failed": 0, "passed": 20, "schema": 1, "skipped": 0, "tests": [...], "total": 20}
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

## No-leak contract

Every script entry point uses `safe_print.run_safely(main)` and prints only
counts, ids, paths, aggregate numbers, or already-redacted text. On failure the
wrapper prints only `<ErrorClass> at <file>:<line>` to stderr — never exception
message text or private data. Tests in `pipeline/tests/` assert this contract.
