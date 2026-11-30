#!/usr/bin/env python3
"""Measure coarse bracket response sensitivity to overlap quadrature depth."""
import contextlib
import hashlib
import io
import json
import math
import runpy
import subprocess
import tempfile
from pathlib import Path

ROOT=Path(__file__).resolve().parents[1]
OUT=ROOT/"outputs/stage2-benchmarks"
BASE=OUT/"native-six-uniform-overlap-case.json"
NODAL=OUT/"uniform-source-overlap-nodal-refined3.json"
TRANSFER=OUT/"uniform-source-overlap-transfer-refined3.json"
SOLVER=ROOT/"target/release/examples/hex_block_probe"
sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
norm=lambda values:math.sqrt(sum(x*x for x in values))


def main():
    transfer=json.loads(TRANSFER.read_bytes())
    if transfer["nodal_sha256"]!=sha(NODAL) or not transfer["gate_pass"]:raise ValueError("load identity")
    with contextlib.redirect_stdout(io.StringIO()):native=runpy.run_path(str(ROOT/"scripts/inspect-native-six-boundary.py"))
    if sha(native["model"])!=transfer["mesh_sha256"]:raise ValueError("mesh identity")
    case=json.loads(BASE.read_bytes())
    labels=sorted(native["nodes"]); indices={n:i for i,n in enumerate(labels)}
    if case["mesh"]["nodes_m"] != [[x/1000 for x in native["nodes"][n]] for n in labels]:raise ValueError("node order mismatch")
    refined=json.loads(BASE.read_bytes());loads=json.loads(NODAL.read_bytes())
    refined["forces"]=[{"node":indices[int(n)],"force_n":[0.,f,0.]} for n,f in sorted(loads.items(),key=lambda item:int(item[0]))]
    path=OUT/"native-six-uniform-overlap-refined-quadrature-case.json"
    path.write_text(json.dumps(refined,separators=(",",":"),allow_nan=False)+"\n")
    with tempfile.TemporaryDirectory(prefix="gendesign-quadrature-response-") as td:
        results=[]
        for i,p in enumerate((BASE,path)):
            dest=Path(td)/f"{i}.json"
            subprocess.run([str(SOLVER),str(p),str(dest)],check=True,timeout=120)
            results.append(json.loads(dest.read_bytes()))
    a,b=results
    ua=[x for p in a["displacement_m"] for x in p];ub=[x for p in b["displacement_m"] for x in p]
    if len(ua)!=len(ub) or norm(ub)<=1e-12 or abs(b["applied_work_j"])<=1e-12 or abs(ub[3*17287+1])<=1e-12:raise ValueError("invalid response scale")
    report={"original_case_sha256":sha(BASE),"refined_case_sha256":sha(path),"refined_nodal_sha256":sha(NODAL),
            "solver_sha256":sha(SOLVER),"script_sha256":sha(Path(__file__)),"selected_node":17287,
            "displacement_relative_l2":norm([x-y for x,y in zip(ua,ub)])/norm(ub),
            "work_relative_difference":abs(a["applied_work_j"]-b["applied_work_j"])/abs(b["applied_work_j"]),
            "selected_displacement_relative_difference":abs(ua[3*17287+1]-ub[3*17287+1])/abs(ub[3*17287+1]),
            "original_residual":a["free_relative_residual"],"refined_residual":b["free_relative_residual"],
            "qualification":"research_only_unqualified",
            "limitations":["coarse mesh only", "does not quantify quadrature error on refined volume meshes",
                           "geometry, support mapping and synthetic material remain unqualified"]}
    (OUT/"overlap-quadrature-response.json").write_text(json.dumps(report,indent=2)+"\n")
    print(json.dumps(report,indent=2))


if __name__=="__main__":main()
