#!/usr/bin/env python3
"""Check starter files against their manifest; this does not authenticate it."""
import argparse
import hashlib
import json
import re
from pathlib import Path

EXPECTED = {
    "README.md", "generic-tensile-coupon-mm.stl", "raw-series-template.csv",
    "recipe-template.json", "specimen-metadata-template.csv", "specimen-plan.csv",
}


def verify(directory: Path) -> None:
    manifest = json.loads((directory / "manifest.json").read_text(encoding="utf-8"))
    if not isinstance(manifest, dict) or manifest.get("schema_version") != 1 or manifest.get("status") != "unmeasured_template":
        raise ValueError("unsupported manifest schema or status")
    files = manifest.get("files_sha256")
    # Preserve verification of packages created before the lab handoff existed.
    if not isinstance(files, dict) or set(files) not in (EXPECTED, EXPECTED | {"LAB-HANDOFF.md"}):
        raise ValueError("manifest file list does not match the starter package")
    for name, expected in files.items():
        path = directory / name
        if not isinstance(expected, str) or not re.fullmatch(r"[0-9a-f]{64}", expected):
            raise ValueError(f"invalid digest: {name}")
        if path.is_symlink() or not path.is_file():
            raise ValueError(f"missing or symlinked file: {name}")
        if hashlib.sha256(path.read_bytes()).hexdigest() != expected:
            raise ValueError(f"digest mismatch: {name}")
    print("Starter files match the local manifest; the manifest is not authenticated.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    args = parser.parse_args()
    try:
        verify(args.directory)
    except (OSError, ValueError, json.JSONDecodeError) as exc:
        parser.exit(1, f"Verification failed: {exc}\n")
