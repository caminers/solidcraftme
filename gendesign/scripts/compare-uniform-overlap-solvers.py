#!/usr/bin/env python3
"""Cross-check the uniform-overlap six-cell discrete case with MFEM."""
import contextlib
import hashlib
import io
import json
import math
import runpy
import subprocess
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "outputs/stage2-benchmarks"
BASE = OUT / "native-six-conservative-case.json"
NODAL = OUT / "uniform-source-overlap-nodal.json"
TRANSFER = OUT / "uniform-source-overlap-transfer.json"
READER = ROOT / "scripts/inspect-native-six-boundary.py"
RUST = ROOT / "target/release/examples/hex_block_probe"
MFEM = Path("/tmp/stage2-mfem-hex")
sha = lambda p: hashlib.sha256(p.read_bytes()).hexdigest()
norm = lambda v: math.sqrt(sum(x*x for x in v))


def cross(a, b):
    return [a[1]*b[2]-a[2]*b[1], a[2]*b[0]-a[0]*b[2], a[0]*b[1]-a[1]*b[0]]


def main():
    transfer = json.loads(TRANSFER.read_bytes())
    if not transfer["gate_pass"] or transfer["nodal_sha256"] != sha(NODAL):
        raise ValueError("unverified transferred load")
    with contextlib.redirect_stdout(io.StringIO()):
        native = runpy.run_path(str(READER))
    if sha(native["model"]) != transfer["mesh_sha256"]:
        raise ValueError("mesh identity mismatch")
    case = json.loads(BASE.read_bytes())
    labels = sorted(native["nodes"])
    indices = {n:i for i,n in enumerate(labels)}
    nodes = [[x/1000 for x in native["nodes"][n]] for n in labels]
    cells = [[indices[n] for n in native["elements"][e]] for e in sorted(native["elements"])]
    if case["mesh"] != {"nodes_m": nodes, "cells": cells}:
        raise ValueError("baseline case mesh differs from named native mesh")
    loads = json.loads(NODAL.read_bytes())
    if len(loads) != transfer["loaded_nodes"]:
        raise ValueError("load count mismatch")
    case["forces"] = [{"node": indices[int(n)], "force_n": [0., fy, 0.]}
                      for n, fy in sorted(loads.items(), key=lambda item: int(item[0]))]
    raw = (json.dumps(case, separators=(",", ":"), allow_nan=False)+"\n").encode()
    casepath = OUT / "native-six-uniform-overlap-case.json"
    casepath.write_bytes(raw)
    fixed = {c["node"] for c in case["constraints"]}
    overlap = len(fixed & {f["node"] for f in case["forces"]})
    with tempfile.TemporaryDirectory(prefix="gendesign-uniform-solver-") as td:
        temp = Path(td)
        mfem_input, mfem_u, rust_output = temp/"reference.in", temp/"reference-u.txt", temp/"rust.json"
        subprocess.run(["python3", str(ROOT/"scripts/prepare-mfem-hex.py"), str(casepath), str(mfem_input)], check=True)
        start = time.perf_counter()
        subprocess.run([str(RUST), str(casepath), str(rust_output)], check=True, timeout=180)
        rust_time = time.perf_counter()-start
        start = time.perf_counter()
        reference = json.loads(subprocess.run([str(MFEM), str(mfem_input), str(mfem_u)], check=True,
                                               capture_output=True, text=True, timeout=180).stdout)
        mfem_time = time.perf_counter()-start
        rust = json.loads(rust_output.read_bytes())
        u = [v for p in rust["displacement_m"] for v in p]
        ref_u = [float(v) for v in mfem_u.read_text().split()]
        if len(u) != len(ref_u) or len(u) != 3*len(nodes) or norm(ref_u) <= 1e-12 or abs(reference["applied_work_j"]) <= 1e-12:
            raise ValueError("invalid comparison scale")
        force_scale = sum(norm(f["force_n"]) for f in case["forces"])
        moment_scale = sum(norm(cross(nodes[f["node"]], f["force_n"])) for f in case["forces"])
        if min(force_scale, moment_scale) <= 1e-12:
            raise ValueError("invalid equilibrium scale")
        metrics = {"displacement_relative_l2": norm([a-b for a,b in zip(u,ref_u)])/norm(ref_u),
                   "applied_work_relative_error": abs(rust["applied_work_j"]-reference["applied_work_j"])/abs(reference["applied_work_j"]),
                   "rust_residual": rust["free_relative_residual"], "mfem_residual": reference["free_relative_residual"],
                   "force_imbalance_relative": norm(rust["force_imbalance_n"])/force_scale,
                   "moment_imbalance_relative": norm(rust["moment_imbalance_nm"])/moment_scale}
        passed = all(metrics[k] <= 1e-6 for k in ("displacement_relative_l2", "applied_work_relative_error", "force_imbalance_relative", "moment_imbalance_relative")) and all(metrics[k] <= 1e-8 for k in ("rust_residual", "mfem_residual"))
        report = {"case_sha256": sha(casepath), "transfer_sha256": sha(TRANSFER), "nodal_sha256": sha(NODAL),
                  "native_model_sha256": sha(native["model"]), "rust_executable_sha256": sha(RUST),
                  "mfem_executable_sha256": sha(MFEM), "mfem_source_sha256": sha(ROOT/"benchmarks/mfem_hex_bracket_reference.cpp"),
                  "mfem_input_sha256": sha(mfem_input), "script_sha256": sha(Path(__file__)),
                  "nodes": len(nodes), "elements": len(cells), "loaded_support_nodes": overlap,
                  "rust_seconds": rust_time, "mfem_seconds": mfem_time, **metrics, "passed": passed,
                  "qualification": "research_only_unqualified",
                  "limitations": ["same unqualified mesh, supports and transferred load supplied to both solvers",
                                  "source overlap excludes small uncovered area", "synthetic material and no physical validation",
                                  "no mesh refinement, general CAD mapping or independent stress-field comparison"]}
        (OUT / "uniform-overlap-solver-comparison.json").write_text(json.dumps(report, indent=2)+"\n")
        print(json.dumps(report, indent=2))
        if not passed:
            raise SystemExit(1)


if __name__ == "__main__":
    main()
