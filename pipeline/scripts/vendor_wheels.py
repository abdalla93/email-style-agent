"""Build-time wheel vendoring into the embedded Python's site-packages.

Run with the build machine's Python 3.13 (which has pip) after
``vendor_python.py``::

    python pipeline/scripts/vendor_wheels.py

Reads ``pipeline/requirements.txt``, installs the active requirements into
``pipeline/vendor/python/Lib/site-packages`` with ``pip --target`` (build
time only; the App never runs pip or network), verifies every declared
``# import: <module>`` annotation with the bundled interpreter, and writes
``.vendor-manifest.json`` so the Rust bundle check can fail clearly when a
required wheel is missing.

Use ``--check`` to verify the current bundle matches requirements.txt without
installing anything.
"""

from __future__ import annotations

import hashlib
import json
import re
import subprocess
import sys
from pathlib import Path

SCRIPTS_DIR = Path(__file__).resolve().parent
if str(SCRIPTS_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPTS_DIR))

from safe_print import run_safely, safe_print  # noqa: E402

PIPELINE_ROOT = Path(__file__).resolve().parent.parent
VENDOR_ROOT = PIPELINE_ROOT / "vendor"
PYTHON_HOME = VENDOR_ROOT / "python"
PYTHON_EXE = PYTHON_HOME / "python.exe"
SITE_PACKAGES = PYTHON_HOME / "Lib" / "site-packages"
REQUIREMENTS_FILE = PIPELINE_ROOT / "requirements.txt"
MANIFEST_NAME = ".vendor-manifest.json"
MANIFEST_PATH = SITE_PACKAGES / MANIFEST_NAME
PYTHON_VERSION = "3.13.17"

IMPORT_ANNOTATION = re.compile(r"#\s*import\s*:\s*([A-Za-z_][A-Za-z0-9_.]*)\s*$")


class WheelVendorError(RuntimeError):
    pass


class WheelImportError(WheelVendorError):
    pass


class BundleCheckError(WheelVendorError):
    pass


def parse_requirements(text: str) -> tuple[list[str], list[tuple[str, str]]]:
    """Return (requirement specs, [(requirement, import module)]) from text.

    Lines starting with ``#`` are comments. Trailing comments are stripped
    from requirements, except ``# import: <module>`` which declares the
    import name that the bundle must provide for that requirement.
    """
    requirements: list[str] = []
    required_imports: list[tuple[str, str]] = []
    for raw_line in text.splitlines():
        line = raw_line.strip()
        if not line or line.startswith("#"):
            continue
        module = None
        annotation = IMPORT_ANNOTATION.search(line)
        if annotation:
            module = annotation.group(1)
            line = line[: annotation.start()].strip()
        requirement = line.split("#", 1)[0].strip()
        if not requirement:
            continue
        requirements.append(requirement)
        if module:
            required_imports.append((requirement, module))
    return requirements, required_imports


def requirements_sha256(text: str) -> str:
    return hashlib.sha256(text.encode("utf-8")).hexdigest()


def find_bundled_python() -> Path:
    if not PYTHON_EXE.is_file():
        raise WheelVendorError("bundled Python missing; run vendor_python.py first")
    return PYTHON_EXE


def verify_imports_with_bundled_python(modules: list[str]) -> list[str]:
    """Import each module in the bundled interpreter; return failed imports."""
    if not modules:
        return []
    python = find_bundled_python()
    code = (
        "import importlib, sys\n"
        "failed = []\n"
        "for name in sys.argv[1:]:\n"
        "    try:\n"
        "        importlib.import_module(name)\n"
        "    except Exception:\n"
        "        failed.append(name)\n"
        "print('\\n'.join(failed))\n"
        "sys.exit(1 if failed else 0)\n"
    )
    result = subprocess.run(
        [str(python), "-c", code, *modules],
        capture_output=True,
        text=True,
        encoding="utf-8",
        timeout=120,
    )
    if result.returncode == 0:
        return []
    failed = [line.strip() for line in result.stdout.splitlines() if line.strip()]
    return failed or list(modules)


def installed_distributions() -> list[dict[str, str]]:
    if not SITE_PACKAGES.is_dir():
        return []
    pattern = re.compile(r"^[A-Za-z0-9._-]+\.dist-info$")
    packages: list[dict[str, str]] = []
    for entry in sorted(SITE_PACKAGES.iterdir()):
        if not entry.is_dir() or not pattern.match(entry.name):
            continue
        metadata = entry / "METADATA"
        if not metadata.is_file():
            continue
        name = None
        version = None
        for line in metadata.read_text(encoding="utf-8", errors="replace").splitlines():
            if line.startswith("Name:"):
                name = line.split(":", 1)[1].strip()
            elif line.startswith("Version:"):
                version = line.split(":", 1)[1].strip()
            if name and version:
                break
        if name and version:
            packages.append({"name": name, "version": version})
    packages.sort(key=lambda item: item["name"].lower())
    return packages


def missing_verified_imports(manifest: dict) -> list[str]:
    """Modules required by the manifest but not verified in the bundle."""
    required = manifest.get("requiredImports") or []
    verified = set(manifest.get("verifiedImports") or [])
    missing: list[str] = []
    for entry in required:
        if isinstance(entry, dict):
            module = entry.get("module")
        else:
            module = entry
        if isinstance(module, str) and module not in verified:
            missing.append(module)
    return missing


def build_manifest(
    requirements_text: str,
    requirements: list[str],
    required_imports: list[tuple[str, str]],
    verified_imports: list[str],
) -> dict:
    return {
        "schema": 1,
        "pythonVersion": PYTHON_VERSION,
        "requirementsSha256": requirements_sha256(requirements_text),
        "requirements": requirements,
        "requiredImports": [
            {"requirement": requirement, "module": module}
            for requirement, module in required_imports
        ],
        "verifiedImports": sorted(set(verified_imports)),
        "installed": installed_distributions(),
    }


def manifest_matches_requirements(manifest: dict, requirements_text: str) -> bool:
    if manifest.get("schema") != 1:
        return False
    if manifest.get("pythonVersion") != PYTHON_VERSION:
        return False
    if manifest.get("requirementsSha256") != requirements_sha256(requirements_text):
        return False
    return not missing_verified_imports(manifest)


def reset_site_packages() -> None:
    if SITE_PACKAGES.exists():
        for entry in SITE_PACKAGES.iterdir():
            if entry.is_dir() and not entry.is_symlink():
                import shutil

                shutil.rmtree(entry)
            else:
                entry.unlink()
    SITE_PACKAGES.mkdir(parents=True, exist_ok=True)


def install_requirements(requirements_file: Path, requirements: list[str]) -> None:
    if not requirements:
        return
    command = [
        sys.executable,
        "-m",
        "pip",
        "install",
        "--disable-pip-version-check",
        "--no-input",
        "--upgrade",
        "--only-binary=:all:",
        "--target",
        str(SITE_PACKAGES),
        "-r",
        str(requirements_file),
    ]
    result = subprocess.run(
        command,
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
        timeout=600,
    )
    if result.returncode != 0:
        raise WheelVendorError("pip install into vendored site-packages failed")


def vendor(requirements_file: Path = REQUIREMENTS_FILE) -> dict:
    if not requirements_file.is_file():
        raise WheelVendorError("requirements.txt not found")
    find_bundled_python()
    requirements_text = requirements_file.read_text(encoding="utf-8")
    requirements, required_imports = parse_requirements(requirements_text)
    reset_site_packages()
    install_requirements(requirements_file, requirements)
    modules = [module for _, module in required_imports]
    failed = verify_imports_with_bundled_python(modules)
    if failed:
        raise WheelImportError("required wheel import failed: " + ", ".join(failed))
    manifest = build_manifest(
        requirements_text=requirements_text,
        requirements=requirements,
        required_imports=required_imports,
        verified_imports=modules,
    )
    try:
        manifest["requirementsFile"] = str(requirements_file.relative_to(PIPELINE_ROOT))
    except ValueError:
        manifest["requirementsFile"] = requirements_file.name
    MANIFEST_PATH.write_text(
        json.dumps(manifest, indent=2, sort_keys=True) + "\n", encoding="utf-8"
    )
    safe_print("Requirements:", len(requirements))
    safe_print("Required imports verified:", len(modules))
    safe_print("Installed distributions:", len(manifest["installed"]))
    safe_print("Manifest:", MANIFEST_PATH)
    return manifest


def check_bundle(requirements_file: Path = REQUIREMENTS_FILE) -> int:
    if not MANIFEST_PATH.is_file():
        raise BundleCheckError("vendor manifest missing; run vendor_wheels.py")
    requirements_text = requirements_file.read_text(encoding="utf-8")
    manifest = json.loads(MANIFEST_PATH.read_text(encoding="utf-8"))
    if not manifest_matches_requirements(manifest, requirements_text):
        raise BundleCheckError("vendor manifest does not match requirements.txt")
    requirements, required_imports = parse_requirements(requirements_text)
    modules = [module for _, module in required_imports]
    failed = verify_imports_with_bundled_python(modules)
    if failed:
        raise WheelImportError("required wheel import failed: " + ", ".join(failed))
    safe_print("Bundle check passed. Requirements:", len(requirements))
    safe_print("Verified imports:", len(modules))
    return 0


def parse_args(argv) -> tuple[bool, Path]:
    args = list(sys.argv[1:] if argv is None else argv)
    check = False
    requirements_file = REQUIREMENTS_FILE
    index = 0
    while index < len(args):
        token = args[index]
        if token == "--check":
            check = True
            index += 1
            continue
        if token == "--requirements" and index + 1 < len(args):
            requirements_file = Path(args[index + 1])
            index += 2
            continue
        if token.startswith("--requirements="):
            requirements_file = Path(token.split("=", 1)[1])
            index += 1
            continue
        raise ValueError("unknown argument")
    return check, requirements_file


def main(argv) -> int:
    check, requirements_file = parse_args(argv)
    if check:
        return check_bundle(requirements_file)
    vendor(requirements_file)
    return 0


if __name__ == "__main__":
    raise SystemExit(run_safely(main))
