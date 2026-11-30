#!/usr/bin/env python3
"""First nested bracket refinement in MFEM; no convergence claim."""
import hashlib
import json
import resource
import subprocess
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "outputs/stage2-benchmarks"
CASES = [OUT/"native-six-uniform-overlap-case.json", OUT/"native-six-nested2-uniform-case.json"]
RECEIPT = OUT/"native-six-nested2-uniform-case-report.json"
MFEM = Path("/tmp/stage2-mfem-hex")
POINT = 17287
sha = lambda p: hashlib.sha256(p.read_bytes()).hexdigest()


def limit_memory():
    resource.setrlimit(resource.RLIMIT_AS, (2*1024**3, 2*1024**3))


def main():
    receipt = json.loads(RECEIPT.read_bytes())
    if receipt["case_sha256"] != sha(CASES[1]) or receipt["base_case_sha256"] != sha(CASES[0]) or not receipt["load_gate_pass"]:
        raise ValueError("refinement identity or load gate invalid")
    cases = [json.loads(p.read_bytes()) for p in CASES]
    point = cases[0]["mesh"]["nodes_m"][POINT]
    if cases[1]["mesh"]["nodes_m"][POINT] != point:
        raise ValueError("point identity changed")
    reports = []
    with tempfile.TemporaryDirectory(prefix="gendesign-nested-mfem-") as td:
        temp = Path(td)
        for i, casepath in enumerate(CASES):
            data, displacement = temp/f"{i}.in", temp/f"{i}-u.txt"
            subprocess.run(["python3",str(ROOT/"scripts/prepare-mfem-hex.py"),str(casepath),str(data)],check=True)
            start = time.perf_counter()
            result = subprocess.run([str(MFEM),str(data),str(displacement)],check=True,capture_output=True,text=True,timeout=240,preexec_fn=limit_memory)
            elapsed = time.perf_counter()-start
            summary = json.loads(result.stdout)
            vector = [float(x) for x in displacement.read_text().split()]
            if len(vector) != 3*len(cases[i]["mesh"]["nodes_m"]) or summary["free_relative_residual"] > 1e-8:
                raise ValueError("invalid solver result")
            reports.append({"case_sha256":sha(casepath),"input_sha256":sha(data),"displacement_sha256":sha(displacement),
                            "nodes":len(cases[i]["mesh"]["nodes_m"]),"elements":len(cases[i]["mesh"]["cells"]),
                            "applied_work_j":summary["applied_work_j"],"selected_displacement_y_m":vector[3*POINT+1],
                            "free_relative_residual":summary["free_relative_residual"],"elapsed_seconds":elapsed})
    a,b = reports
    if abs(b["applied_work_j"]) <= 1e-12 or abs(b["selected_displacement_y_m"]) <= 1e-12:
        raise ValueError("invalid comparison scale")
    work_change = abs(b["applied_work_j"]-a["applied_work_j"])/abs(b["applied_work_j"])
    displacement_change = abs(b["selected_displacement_y_m"]-a["selected_displacement_y_m"])/abs(b["selected_displacement_y_m"])
    report = {"cases":reports,"selected_node":POINT,"selected_position_m":point,
              "work_relative_change":work_change,"selected_displacement_relative_change":displacement_change,
              "single_step_under_two_percent":work_change<.02 and displacement_change<.02,
              "mfem_executable_sha256":sha(MFEM),"mfem_source_sha256":sha(ROOT/"benchmarks/mfem_hex_bracket_reference.cpp"),
              "refinement_receipt_sha256":sha(RECEIPT),"script_sha256":sha(Path(__file__)),"address_space_limit_bytes":2*1024**3,
              "qualification":"research_only_unqualified",
              "limitations":["only one refinement step; final-two-refinements gate not met",
                             "refined mesh inherits coarse geometric approximation and support mapping",
                             "MFEM-only refined solve; no independent equilibrium report for this run",
                             "synthetic material; no physical calibration or CAD fidelity qualification"]}
    (OUT/"nested-bracket-mfem-comparison.json").write_text(json.dumps(report,indent=2)+"\n")
    print(json.dumps(report,indent=2))


if __name__ == "__main__":
    main()
