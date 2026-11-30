#!/usr/bin/env python3
"""Re-solve refined cases after increasing load quadrature accuracy."""
import hashlib
import json
import math
import resource
import subprocess
import tempfile
import time
from pathlib import Path

ROOT=Path(__file__).resolve().parents[1]
OUT=ROOT/"outputs/stage2-benchmarks"
LOADS=OUT/"refined-quadrature-loads.json"
PRIOR=OUT/"nested3-bracket-mfem-comparison.json"
MFEM=Path("/tmp/stage2-mfem-equilibrium")
LIMIT=6*1024**3
sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
norm=lambda v:math.sqrt(sum(x*x for x in v))


def memory_limit():resource.setrlimit(resource.RLIMIT_AS,(LIMIT,LIMIT))


def main():
    prior=json.loads(PRIOR.read_bytes());loads=json.loads(LOADS.read_bytes());reports=[]
    with tempfile.TemporaryDirectory(prefix="gendesign-quadrature-fine-response-") as td:
        temp=Path(td)
        for i,n in enumerate((2,3)):
            case=OUT/f"native-six-nested{n}-refined-quadrature-case.json"
            info=loads["cases"][i];old=prior["cases"][i+1]
            if info["level"]!=n or info["refined_case_sha256"]!=sha(case) or info["original_case_sha256"]!=old["case_sha256"] or not info["load_gate_pass"]:raise ValueError("case identity")
            case_data=json.loads(case.read_bytes());point=prior["selected_node"]
            if case_data["mesh"]["nodes_m"][point]!=prior["selected_position_m"]:raise ValueError("point identity")
            data=temp/f"{n}.in";displacement=temp/f"{n}-u.txt"
            subprocess.run(["python3",str(ROOT/"scripts/prepare-mfem-hex.py"),str(case),str(data)],check=True)
            start=time.perf_counter()
            run=subprocess.run([str(MFEM),str(data),str(displacement)],check=True,capture_output=True,text=True,timeout=600,preexec_fn=memory_limit)
            elapsed=time.perf_counter()-start;result=json.loads(run.stdout)
            vector=[float(x) for x in displacement.read_text().split()]
            if len(vector)!=3*old["nodes"] or abs(old["applied_work_j"])<=1e-12 or abs(old["selected_displacement_y_m"])<=1e-12:raise ValueError("comparison scale")
            work=abs(result["applied_work_j"]-old["applied_work_j"])/abs(old["applied_work_j"])
            selected=abs(vector[3*point+1]-old["selected_displacement_y_m"])/abs(old["selected_displacement_y_m"])
            force=norm(result["force_imbalance_n"])/result["force_scale_n"]
            moment=norm(result["moment_imbalance_nm"])/result["moment_scale_nm"]
            passed=work<=1e-6 and selected<=1e-6 and result["original_free_relative_residual"]<=1e-8 and force<=1e-6 and moment<=1e-6
            reports.append({"level":n,"case_sha256":sha(case),"input_sha256":sha(data),"displacement_sha256":sha(displacement),
                            "work_relative_difference":work,"selected_displacement_relative_difference":selected,
                            "free_residual":result["original_free_relative_residual"],"force_imbalance_relative":force,"moment_imbalance_relative":moment,
                            "applied_work_j":result["applied_work_j"],"selected_displacement_y_m":vector[3*point+1],"elapsed_seconds":elapsed,"passed":passed})
    report={"cases":reports,"prior_sha256":sha(PRIOR),"load_receipt_sha256":sha(LOADS),"mfem_executable_sha256":sha(MFEM),
            "script_sha256":sha(Path(__file__)),"address_space_limit_bytes":LIMIT,"passed":all(r["passed"] for r in reports),
            "qualification":"research_only_unqualified","limitations":["single MFEM implementation on inherited geometry",
            "quadrature sensitivity does not establish CAD or support fidelity", "synthetic material and no physical validation"]}
    (OUT/"refined-quadrature-response.json").write_text(json.dumps(report,indent=2)+"\n")
    print(json.dumps(report,indent=2))
    if not report["passed"]:raise SystemExit(1)


if __name__=="__main__":main()
