"""Tests for build-time vendor scripts (parsing and manifest checks only)."""

from __future__ import annotations

import sys
import unittest
from pathlib import Path

PIPELINE_ROOT = Path(__file__).resolve().parent.parent
SCRIPTS_DIR = PIPELINE_ROOT / "scripts"
if str(SCRIPTS_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPTS_DIR))

import vendor_wheels  # noqa: E402


class VendorWheelsTests(unittest.TestCase):
    def test_parse_requirements_reads_specs_and_import_annotations(self):
        text = (
            "# comment only\n"
            "\n"
            "libpff-python==20261030  # import: pypff\n"
            "numpy>=2.0  # pinned later\n"
            "fastembed==0.9.1 # import: fastembed\n"
        )
        requirements, required_imports = vendor_wheels.parse_requirements(text)
        self.assertEqual(
            requirements,
            ["libpff-python==20261030", "numpy>=2.0", "fastembed==0.9.1"],
        )
        self.assertEqual(
            required_imports,
            [("libpff-python==20261030", "pypff"), ("fastembed==0.9.1", "fastembed")],
        )

    def test_manifest_check_flags_missing_required_import(self):
        manifest = {
            "schema": 1,
            "pythonVersion": "3.13.17",
            "requirementsSha256": "x",
            "requiredImports": [
                {"requirement": "libpff-python==20261030", "module": "pypff"}
            ],
            "verifiedImports": [],
        }
        self.assertEqual(vendor_wheels.missing_verified_imports(manifest), ["pypff"])
        manifest["verifiedImports"] = ["pypff"]
        self.assertEqual(vendor_wheels.missing_verified_imports(manifest), [])

    def test_bundled_import_verification_flags_missing_module(self):
        bundled = PIPELINE_ROOT / "vendor" / "python" / "python.exe"
        if not bundled.is_file():
            self.skipTest("bundled Python not vendored yet")
        failed = vendor_wheels.verify_imports_with_bundled_python(
            ["json", "definitely_missing_pipeline_module_xyz"]
        )
        self.assertEqual(failed, ["definitely_missing_pipeline_module_xyz"])


if __name__ == "__main__":
    unittest.main()
