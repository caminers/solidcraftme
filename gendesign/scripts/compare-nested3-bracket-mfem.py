#!/usr/bin/env python3
"""Compare the third nested-bracket level with recorded MFEM results."""
import hashlib
import json
import resource
import subprocess
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "outputs/stage2-benchmarks"
CASE = OUT/"native-six-nested3-uniform-case.json"
RECEIPT = OUT/"native-six-nested3-uniform-case-report.json"
PREVIOUS = OUT/"nested-bracket-mfem-comparison.json"
MFEM = Path("/tmp/stage2-mfem-hex")
POINT = 17287
LIMIT = 6*1024**3
sha = lambda p: hashlib.sha256(p.read_bytes()).hexdigest()


def limit_memory():
    resource.setrlimit(resource.RLIMIT_AS, (LIMIT, LIMIT))


def main():
    receipt = json.loads(RECEIPT.read_bytes())
    previous = json.loads(PREVIOUS.read_bytes())
    if receipt["case_sha256"] != sha(CASE) or not receipt["load_gate_pass"] or previous["mfem_executable_sha256"] != sha(MFEM):
        raise ValueError("case or reference solver identity mismatch")
    if previous["cases"][0]["case_sha256"] != receipt["base_case_sha256"] or previous["cases"][1]["case_sha256"] != sha(OUT/"native-six-nested2-uniform-case.json"):
        raise ValueError("earlier refinement identity mismatch")
    case = json.loads(CASE.read_bytes())
    point = case["mesh"]["nodes_m"][POINT]
    if previous["selected_node"] != POINT or previous["selected_position_m"] != point:
        raise ValueError("comparison point changed")
    with tempfile.TemporaryDirectory(prefix="gendesign-nested3-mfem-") as td:
        temp = Path(td)
        data, displacement = temp/"case.in", temp/"displacement.txt"
        subprocess.run(["python3",str(ROOT/"scripts/prepare-mfem-hex.py"),str(CASE),str(data)],check=True)
        start = time.perf_counter()
        proc = subprocess.run([str(MFEM),str(data),str(displacement)],check=True,capture_output=True,text=True,timeout=600,preexec_fn=limit_memory)
        elapsed = time.perf_counter()-start
        summary = json.loads(proc.stdout)
        vector = [float(v) for v in displacement.read_text().split()]
        if len(vector) != 3*len(case["mesh"]["nodes_m"]) or summary["free_relative_residual"] > 1e-8:
            raise ValueError("invalid solver result")
        current = {"case_sha256":sha(CASE),"input_sha256":sha(data),"displacement_sha256":sha(displacement),
                   "nodes":len(case["mesh"]["nodes_m"]),"elements":len(case["mesh"]["cells"]),
                   "applied_work_j":summary["applied_work_j"],"selected_displacement_y_m":vector[3*POINT+1],
                   "free_relative_residual":summary["free_relative_residual"],"elapsed_seconds":elapsed}
    previous_fine = previous["cases"][1]
    if abs(current["applied_work_j"]) <= 1e-12 or abs(current["selected_displacement_y_m"]) <= 1e-12:
        raise ValueError("invalid comparison scale")
    work_change = abs(current["applied_work_j"]-previous_fine["applied_work_j"])/abs(current["applied_work_j"])
    disp_change = abs(current["selected_displacement_y_m"]-previous_fine["selected_displacement_y_m"])/abs(current["selected_displacement_y_m"])
    report = {"cases":previous["cases"]+[current],"selected_node":POINT,"selected_position_m":point,
              "previous_work_relative_change":previous["work_relative_change"],"previous_displacement_relative_change":previous["selected_displacement_relative_change"],
              "final_work_relative_change":work_change,"final_displacement_relative_change":disp_change,
              "two_steps_under_two_percent":previous["single_step_under_two_percent"] and work_change < .02 and disp_change < .02,
              "mfem_executable_sha256":sha(MFEM),"previous_receipt_sha256":sha(PREVIOUS),"refinement_receipt_sha256":sha(RECEIPT),
              "script_sha256":sha(Path(__file__)),"address_space_limit_bytes":LIMIT,"qualification":"research_only_unqualified",
              "limitations":["2x and 3x subdivisions are not nested in each other", "all levels inherit coarse geometry and support mapping",
                             "fine levels solved only by MFEM; equilibrium and alternate solver remain unchecked",
                             "synthetic material and no CAD or physical validation"]}
    (OUT/"nested3-bracket-mfem-comparison.json").write_text(json.dumps(report,indent=2)+"\n")
    print(json.dumps(report,indent=2))


if __name__ == "__main__":
    main()
