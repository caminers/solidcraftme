#!/usr/bin/env python3
"""Check original-load reactions and equilibrium on refined MFEM cases."""
import hashlib
import json
import math
import resource
import subprocess
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT/"outputs/stage2-benchmarks"
PREVIOUS = OUT/"nested3-bracket-mfem-comparison.json"
MFEM = Path("/tmp/stage2-mfem-equilibrium")
LIMIT = 6*1024**3
sha = lambda p: hashlib.sha256(p.read_bytes()).hexdigest()
norm = lambda v: math.sqrt(sum(x*x for x in v))


def limit_memory():
    resource.setrlimit(resource.RLIMIT_AS,(LIMIT,LIMIT))


def execute(casepath, temp, name):
    input_path, output = temp/f"{name}.in", temp/f"{name}.txt"
    subprocess.run(["python3",str(ROOT/"scripts/prepare-mfem-hex.py"),str(casepath),str(input_path)],check=True)
    start = time.perf_counter()
    result = subprocess.run([str(MFEM),str(input_path),str(output)],check=True,capture_output=True,text=True,timeout=600,preexec_fn=limit_memory)
    data = json.loads(result.stdout)
    data["input_sha256"] = sha(input_path)
    data["displacement_sha256"] = sha(output)
    data["elapsed_seconds"] = time.perf_counter()-start
    return data, [float(v) for v in output.read_text().split()]


def main():
    previous = json.loads(PREVIOUS.read_bytes())
    cases = [OUT/"native-six-nested2-uniform-case.json",OUT/"native-six-nested3-uniform-case.json"]
    if [sha(p) for p in cases] != [p["case_sha256"] for p in previous["cases"][1:]]:
        raise ValueError("refinement case identity mismatch")
    nodes = [[0.,0.,0.],[1.,0.,0.],[1.,1.,0.],[0.,1.,0.],[0.,0.,1.],[1.,0.,1.],[1.,1.,1.],[0.,1.,1.]]
    cube = {"mesh":{"nodes_m":nodes,"cells":[[0,1,2,3,4,5,6,7]]},
            "constraints":[{"node":n,"axis":a,"displacement_m":0.} for n in (0,3,4,7) for a in range(3)],
            "forces":[{"node":n,"force_n":[25.,0.,0.]} for n in (1,2,5,6)]}
    reports = []
    with tempfile.TemporaryDirectory(prefix="gendesign-equilibrium-") as td:
        temp = Path(td)
        cube_path = temp/"cube.json"
        cube_path.write_text(json.dumps(cube))
        basic, u1 = execute(cube_path,temp,"cube")
        cube["forces"].append({"node":0,"force_n":[5.,0.,0.]})
        cube_path.write_text(json.dumps(cube))
        constrained, u2 = execute(cube_path,temp,"cube-fixed-load")
        if abs(basic["reaction_force_n"][0]+100.)>1e-8 or abs(constrained["reaction_force_n"][0]+105.)>1e-8 or norm([a-b for a,b in zip(u1,u2)])>1e-12:
            raise ValueError("analytic cube or fixed-load reaction mismatch")
        for result in (basic,constrained):
            if norm(result["force_imbalance_n"])/result["force_scale_n"]>1e-6 or norm(result["moment_imbalance_nm"])/result["moment_scale_nm"]>1e-6:
                raise ValueError("analytic cube equilibrium mismatch")
        for idx, casepath in enumerate(cases):
            result, vector = execute(casepath,temp,f"fine-{idx}")
            expected = previous["cases"][idx+1]
            if len(vector) != 3*expected["nodes"]:
                raise ValueError("displacement size")
            work_error = abs(result["applied_work_j"]-expected["applied_work_j"])/abs(expected["applied_work_j"])
            displacement_error = abs(vector[3*previous["selected_node"]+1]-expected["selected_displacement_y_m"])/abs(expected["selected_displacement_y_m"])
            force_error = norm(result["force_imbalance_n"])/result["force_scale_n"]
            moment_error = norm(result["moment_imbalance_nm"])/result["moment_scale_nm"]
            passed = work_error<=1e-8 and displacement_error<=1e-8 and force_error<=1e-6 and moment_error<=1e-6 and result["original_free_relative_residual"]<=1e-8
            reports.append({"case_sha256":sha(casepath),"elements":expected["elements"],"result":result,
                            "force_imbalance_relative":force_error,"moment_imbalance_relative":moment_error,
                            "work_vs_prior_relative":work_error,"selected_displacement_vs_prior_relative":displacement_error,"passed":passed})
    report = {"analytic_cube_passed":True,"fixed_node_load_reaction_passed":True,"cases":reports,
              "passed":all(r["passed"] for r in reports),"previous_sha256":sha(PREVIOUS),
              "executable_sha256":sha(MFEM),"reference_source_sha256":sha(ROOT/"benchmarks/mfem_hex_equilibrium.cpp"),
              "script_sha256":sha(Path(__file__)),"address_space_limit_bytes":LIMIT,"qualification":"research_only_unqualified",
              "limitations":["same MFEM assembly on inherited coarse geometry", "no independent fine-mesh solver or CAD geometry qualification",
                             "synthetic material and no physical validation"]}
    (OUT/"fine-mfem-equilibrium.json").write_text(json.dumps(report,indent=2)+"\n")
    print(json.dumps(report,indent=2))
    if not report["passed"]:
        raise SystemExit(1)


if __name__ == "__main__":
    main()
