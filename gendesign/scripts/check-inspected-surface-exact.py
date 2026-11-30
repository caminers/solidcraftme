#!/usr/bin/env python3
"""Run research integer checks on the Rust inspector's SI representation."""
import hashlib
import importlib.util
import json
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
CHECK = ROOT / "scripts/check-nonshared-exact.py"
spec = importlib.util.spec_from_file_location("nonshared", CHECK)
nonshared = importlib.util.module_from_spec(spec)
spec.loader.exec_module(nonshared)


def main():
    source = ROOT / "outputs/stage2-benchmarks/host-tight-welded.3mf"
    binary = ROOT / "target/debug/examples/export_inspected_surface"
    with tempfile.TemporaryDirectory(prefix="gendesign-inspected-") as td:
        file = Path(td) / "surface.json"
        subprocess.run([str(binary), str(source), "2", str(file)], check=True, timeout=60)
        raw = file.read_bytes()
        surface = json.loads(raw)
        points = surface["points_m"]
        triangles = [t["vertices"] for t in surface["triangles"]]
        if surface["object_id"] != 2 or surface["self_intersections_checked"]:
            raise ValueError("unexpected inspector identity or qualification")
        shared = nonshared.helper.classify(points, triangles)
        others = nonshared.classify(points, triangles)
        if shared["pairs"] != others["shared_index_pairs_skipped"]:
            raise ValueError("pair enumeration mismatch")
        sha = lambda p: hashlib.sha256(p.read_bytes()).hexdigest()
        report = {"source_sha256": sha(source), "inspected_surface_sha256": hashlib.sha256(raw).hexdigest(),
                  "inspector_executable_sha256": sha(binary), "script_sha256": sha(Path(__file__)),
                  "nonshared_script_sha256": sha(CHECK),
                  "shared_script_sha256": sha(ROOT / "scripts/check-all-shared-exact.py"),
                  "points": len(points), "triangles": len(triangles), "units": "metre",
                  "weld_tolerance_m": surface["weld_tolerance_m"],
                  "max_weld_displacement_m": surface["max_weld_displacement_m"],
                  "shared": shared, "nonshared": others,
                  "qualification": "research_diagnostic_only",
                  "limitations": ["Python research predicates not integrated into admission",
                                  "not an independent exact-predicate proof",
                                  "does not establish CAD fidelity or near-contact clearance"]}
        (ROOT / "outputs/stage2-benchmarks/inspected-surface-exact.json").write_text(json.dumps(report, indent=2) + "\n")
        print(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
