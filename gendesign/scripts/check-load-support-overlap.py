#!/usr/bin/env python3
"""Quantify support/load shared nodes; removing their force is diagnostic only."""
import hashlib
import json
import math
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "outputs/stage2-benchmarks"
CASE = OUT / "native-six-uniform-overlap-case.json"
SOLVER = ROOT / "target/release/examples/hex_block_probe"
sha = lambda p: hashlib.sha256(p.read_bytes()).hexdigest()
norm = lambda v: math.sqrt(sum(x*x for x in v))


def cross(a, b):
    return [a[1]*b[2]-a[2]*b[1], a[2]*b[0]-a[0]*b[2], a[0]*b[1]-a[1]*b[0]]


def total(case):
    f, m = [0.,0.,0.], [0.,0.,0.]
    for load in case["forces"]:
        torque = cross(case["mesh"]["nodes_m"][load["node"]], load["force_n"])
        for i in range(3):
            f[i] += load["force_n"][i]
            m[i] += torque[i]
    return f, m


def main():
    case = json.loads(CASE.read_bytes())
    fixed = {(c["node"], c["axis"]) for c in case["constraints"]}
    if any(c["displacement_m"] != 0 for c in case["constraints"]):
        raise ValueError("requires homogeneous constraints")
    modified = json.loads(CASE.read_bytes())
    shared = []
    for load in modified["forces"]:
        node = load["node"]
        removed = [load["force_n"][i] if (node, i) in fixed else 0. for i in range(3)]
        if any(removed):
            p = case["mesh"]["nodes_m"][node]
            shared.append((node, p, removed))
            load["force_n"] = [load["force_n"][i]-removed[i] for i in range(3)]
    if not shared or any(abs(p[1]+.06) > 1e-9 or abs(p[2]) > 1e-9 or not -1e-9 <= p[0] <= .040000001 for _,p,_ in shared):
        raise ValueError("shared nodes not on expected nominal edge")
    original_force, original_moment = total(case)
    altered_force, altered_moment = total(modified)
    removed_force = [a-b for a,b in zip(original_force,altered_force)]
    removed_moment = [a-b for a,b in zip(original_moment,altered_moment)]
    with tempfile.TemporaryDirectory(prefix="gendesign-support-overlap-") as td:
        path = Path(td)
        altered = path/"altered.json"
        altered.write_text(json.dumps(modified,separators=(",",":"),allow_nan=False))
        original_out, altered_out = path/"original-out.json", path/"altered-out.json"
        subprocess.run([str(SOLVER),str(CASE),str(original_out)],check=True,timeout=180)
        subprocess.run([str(SOLVER),str(altered),str(altered_out)],check=True,timeout=180)
        a, b = json.loads(original_out.read_bytes()), json.loads(altered_out.read_bytes())
        u, v = [x for p in a["displacement_m"] for x in p], [x for p in b["displacement_m"] for x in p]
        if len(u)!=len(v) or norm(u)<=1e-12 or abs(a["applied_work_j"])<=1e-12:
            raise ValueError("invalid solution comparison")
        displacement_error = norm([x-y for x,y in zip(u,v)])/norm(u)
        work_error = abs(a["applied_work_j"]-b["applied_work_j"])/abs(a["applied_work_j"])
        force_error = norm(removed_force)/norm(original_force)
        moment_error = norm(removed_moment)/norm(original_moment)
        report = {"case_sha256":sha(CASE), "altered_case_sha256":sha(altered), "solver_sha256":sha(SOLVER),
                  "script_sha256":sha(Path(__file__)), "shared_node_count":len(shared),
                  "shared_x_range_m":[min(p[0] for _,p,_ in shared),max(p[0] for _,p,_ in shared)],
                  "shared_edge_y_m":-.06,"shared_edge_z_m":0.,"edge_tolerance_m":1e-9,
                  "original_force_n":original_force,"removed_force_n":removed_force,
                  "original_moment_nm":original_moment,"removed_moment_nm":removed_moment,
                  "removed_force_fraction":force_error,"removed_moment_fraction":moment_error,
                  "displacement_relative_difference":displacement_error,"work_relative_difference":work_error,
                  "original_residual":a["free_relative_residual"],"altered_residual":b["free_relative_residual"],
                  "passed":displacement_error <= 1e-9 and work_error <= 1e-9 and a["free_relative_residual"] <= 1e-8 and b["free_relative_residual"] <= 1e-8,
                  "qualification":"research_diagnostic_only",
                  "limitations":["the altered case drops part of the prescribed load and is not an acceptable transfer",
                                 "shared-edge coordinates do not qualify the support patch geometry",
                                 "synthetic material and one unqualified mesh; no refinement or physical validation"]}
        (OUT/"load-support-overlap-diagnostic.json").write_text(json.dumps(report,indent=2)+"\n")
        print(json.dumps(report,indent=2))
        if not report["passed"]:
            raise SystemExit(1)


if __name__ == "__main__":
    main()
