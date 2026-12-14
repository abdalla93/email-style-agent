"""Build-time vendoring of the official CPython 3.13.17 embeddable package.

Run on the build machine (host Python 3.x required, never needed at app
runtime)::

    python pipeline/scripts/vendor_python.py

Downloads ``python-3.13.17-embed-amd64.zip`` from python.org (cached under
the gitignored ``pipeline/vendor/.cache`` folder), verifies its SHA-256,
extracts it into ``pipeline/vendor/python``, enables ``Lib/site-packages`` in
``python313._pth``, and creates the site-packages directory. The App invokes
``pipeline/vendor/python/python.exe`` directly by absolute path; it never
needs system Python, pip, or network access at runtime.
"""

from __future__ import annotations

import hashlib
import json
import shutil
import sys
import urllib.request
import zipfile
from pathlib import Path

SCRIPTS_DIR = Path(__file__).resolve().parent
if str(SCRIPTS_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPTS_DIR))

from safe_print import run_safely, safe_print  # noqa: E402

PYTHON_VERSION = "3.13.17"
ZIP_NAME = f"python-{PYTHON_VERSION}-embed-amd64.zip"
ZIP_URL = f"https://www.python.org/ftp/python/{PYTHON_VERSION}/{ZIP_NAME}"
EXPECTED_SHA256 = "9e35319bffedab8b36ad44d8f377cb4f1733bcec257a0b6d04d94f01486ddb38"
PIPELINE_ROOT = Path(__file__).resolve().parent.parent
VENDOR_ROOT = PIPELINE_ROOT / "vendor"
PYTHON_HOME = VENDOR_ROOT / "python"
CACHE_ARCHIVE = VENDOR_ROOT / ".cache" / ZIP_NAME
PTH_FILE = "python313._pth"
PTH_CONTENT = "python313.zip\n.\nLib\\site-packages\nimport site\n"
MARKER_FILE = ".pipeline-python.json"


class VendorError(RuntimeError):
    pass


class ChecksumMismatchError(VendorError):
    pass


def sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def download_archive(destination: Path, url: str = ZIP_URL) -> Path:
    destination.parent.mkdir(parents=True, exist_ok=True)
    partial = destination.with_suffix(destination.suffix + ".part")
    request = urllib.request.Request(url, headers={"User-Agent": "email-style-agent-vendor"})
    with urllib.request.urlopen(request, timeout=120) as response, partial.open("wb") as out:
        shutil.copyfileobj(response, out)
    partial.replace(destination)
    return destination


def ensure_archive(archive: Path | None, allow_download: bool = True) -> Path:
    if archive is not None:
        if not archive.is_file():
            raise VendorError("archive not found")
        return archive
    if CACHE_ARCHIVE.is_file() and sha256_file(CACHE_ARCHIVE).lower() == EXPECTED_SHA256:
        return CACHE_ARCHIVE
    if not allow_download:
        raise VendorError("archive missing and downloads are disabled")
    if CACHE_ARCHIVE.is_file():
        CACHE_ARCHIVE.unlink()
    safe_print("Downloading", ZIP_NAME)
    download_archive(CACHE_ARCHIVE)
    return CACHE_ARCHIVE


def verify_checksum(archive: Path) -> str:
    actual = sha256_file(archive).lower()
    if actual != EXPECTED_SHA256:
        raise ChecksumMismatchError("archive checksum mismatch")
    return actual


def is_vendored() -> bool:
    marker = PYTHON_HOME / MARKER_FILE
    pth = PYTHON_HOME / PTH_FILE
    if not (PYTHON_HOME / "python.exe").is_file() or not marker.is_file() or not pth.is_file():
        return False
    try:
        data = json.loads(marker.read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return False
    return data.get("version") == PYTHON_VERSION and data.get("sha256") == EXPECTED_SHA256


def extract_archive(archive: Path) -> int:
    if PYTHON_HOME.exists():
        shutil.rmtree(PYTHON_HOME)
    PYTHON_HOME.mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(archive) as zipped:
        zipped.extractall(PYTHON_HOME)
        members = zipped.namelist()
    return len(members)


def enable_site_packages() -> Path:
    pth = PYTHON_HOME / PTH_FILE
    pth.write_text(PTH_CONTENT, encoding="utf-8", newline="\n")
    site_packages = PYTHON_HOME / "Lib" / "site-packages"
    site_packages.mkdir(parents=True, exist_ok=True)
    return site_packages


def vendor(archive: Path | None = None, force: bool = False) -> Path:
    if not force and is_vendored():
        safe_print("Python", PYTHON_VERSION, "already vendored at", PYTHON_HOME)
        return PYTHON_HOME
    archive_path = ensure_archive(archive)
    digest = verify_checksum(archive_path)
    member_count = extract_archive(archive_path)
    site_packages = enable_site_packages()
    marker = {
        "version": PYTHON_VERSION,
        "archive": ZIP_NAME,
        "sha256": digest,
        "pth": PTH_CONTENT.splitlines(),
    }
    (PYTHON_HOME / MARKER_FILE).write_text(
        json.dumps(marker, indent=2, sort_keys=True) + "\n", encoding="utf-8"
    )
    safe_print("Vendored Python", PYTHON_VERSION, "from", archive_path)
    safe_print("Extracted files:", member_count)
    safe_print("Site-packages:", site_packages)
    return PYTHON_HOME


def parse_args(argv) -> tuple[Path | None, bool]:
    args = list(sys.argv[1:] if argv is None else argv)
    archive = None
    force = False
    index = 0
    while index < len(args):
        token = args[index]
        if token == "--force":
            force = True
            index += 1
            continue
        if token == "--archive" and index + 1 < len(args):
            archive = Path(args[index + 1])
            index += 2
            continue
        if token.startswith("--archive="):
            archive = Path(token.split("=", 1)[1])
            index += 1
            continue
        raise ValueError("unknown argument")
    return archive, force


def main(argv) -> int:
    archive, force = parse_args(argv)
    vendor(archive=archive, force=force)
    return 0


if __name__ == "__main__":
    raise SystemExit(run_safely(main))
