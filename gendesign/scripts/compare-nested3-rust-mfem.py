#!/usr/bin/env python3
"""Compare bounded Rust and MFEM solvers on the 3x bracket refinement."""
import hashlib
import json
import math
import re
import resource
import subprocess
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT/"outputs/stage2-benchmarks"
CASE = OUT/"native-six-nested3-uniform-case.json"
RECEIPT = OUT/"native-six-nested3-uniform-case-report.json"
RUST = Path("/tmp/gendesign-nested3-research-target/release/examples/hex_block_probe")
MFEM = Path("/tmp/stage2-mfem-equilibrium")
LIMIT = 6*1024**3
sha = lambda p: hashlib.sha256(p.read_bytes()).hexdigest()
norm = lambda v: math.sqrt(sum(x*x for x in v))


def limit_memory():
    resource.setrlimit(resource.RLIMIT_AS,(LIMIT,LIMIT))


def peak(path):
    found = re.search(r"Maximum resident set size \(kbytes\):\s*(\d+)",path.read_text())
    if not found:
        raise ValueError("missing peak RSS")
    return int(found.group(1))


def timed(args, file):
    start = time.perf_counter()
    result = subprocess.run(["/usr/bin/time","-v","-o",str(file),*map(str,args)],capture_output=True,text=True,timeout=900,preexec_fn=limit_memory)
    if result.returncode:
        raise RuntimeError(f"solver exited {result.returncode}: {result.stderr[-3000:]}\n{file.read_text() if file.exists() else ''}")
    return result.stdout,time.perf_counter()-start,peak(file)


def main():
    receipt = json.loads(RECEIPT.read_bytes())
    if receipt["case_sha256"] != sha(CASE) or not receipt["load_gate_pass"]:
        raise ValueError("case identity or load gate invalid")
    case = json.loads(CASE.read_bytes())
    with tempfile.TemporaryDirectory(prefix="gendesign-fine-rust-mfem-") as td:
        temp = Path(td)
        rust_out, mfem_in, mfem_u = temp/"rust.json",temp/"mfem.in",temp/"mfem-u.txt"
        subprocess.run(["python3",str(ROOT/"scripts/prepare-mfem-hex.py"),str(CASE),str(mfem_in)],check=True)
        _, rust_time, rust_rss = timed([RUST,CASE,rust_out],temp/"rust.time")
        output, mfem_time, mfem_rss = timed([MFEM,mfem_in,mfem_u],temp/"mfem.time")
        rust = json.loads(rust_out.read_bytes())
        reference = json.loads(output)
        u = [v for p in rust["displacement_m"] for v in p]
        v = [float(x) for x in mfem_u.read_text().split()]
        if len(u) != len(v) or len(u) != 3*len(case["mesh"]["nodes_m"]) or norm(v) <= 1e-12 or abs(reference["applied_work_j"]) <= 1e-12:
            raise ValueError("invalid reference scale")
        force_scale, moment_scale = reference["force_scale_n"], reference["moment_scale_nm"]
        if min(force_scale,moment_scale) <= 1e-12:
            raise ValueError("invalid equilibrium scale")
        metrics = {"displacement_relative_l2":norm([a-b for a,b in zip(u,v)])/norm(v),
                   "work_relative_error":abs(rust["applied_work_j"]-reference["applied_work_j"])/abs(reference["applied_work_j"]),
                   "rust_residual":rust["free_relative_residual"],"mfem_residual":reference["original_free_relative_residual"],
                   "rust_force_imbalance_relative":norm(rust["force_imbalance_n"])/force_scale,
                   "rust_moment_imbalance_relative":norm(rust["moment_imbalance_nm"])/moment_scale,
                   "mfem_force_imbalance_relative":norm(reference["force_imbalance_n"])/force_scale,
                   "mfem_moment_imbalance_relative":norm(reference["moment_imbalance_nm"])/moment_scale}
        passed = all(metrics[k]<=1e-6 for k in ("displacement_relative_l2","work_relative_error","rust_force_imbalance_relative","rust_moment_imbalance_relative","mfem_force_imbalance_relative","mfem_moment_imbalance_relative")) and all(metrics[k]<=1e-8 for k in ("rust_residual","mfem_residual"))
        report = {"case_sha256":sha(CASE),"case_receipt_sha256":sha(RECEIPT),"mfem_input_sha256":sha(mfem_in),
                  "rust_output_sha256":sha(rust_out),"mfem_displacement_sha256":sha(mfem_u),
                  "rust_executable_sha256":sha(RUST),"mfem_executable_sha256":sha(MFEM),
                  "rust_source_sha256":sha(ROOT/".work/nested3-research/crates/analysis/src/fem.rs"),
                  "mfem_source_sha256":sha(ROOT/"benchmarks/mfem_hex_equilibrium.cpp"),"script_sha256":sha(Path(__file__)),
                  "nodes":len(case["mesh"]["nodes_m"]),"elements":len(case["mesh"]["cells"]),
                  "rust_elapsed_seconds":rust_time,"mfem_elapsed_seconds":mfem_time,
                  "rust_peak_rss_kib":rust_rss,"mfem_peak_rss_kib":mfem_rss,"address_space_limit_bytes":LIMIT,
                  **metrics,"passed":passed,"qualification":"research_only_unqualified",
                  "limitations":["same discrete mesh and loads in both solvers", "isolated build raises research-only mesh and assembly limits", "not an independent geometry or load mapping",
                                 "inherited geometry and support mapping not qualified", "synthetic material and no physical validation"]}
        (OUT/"nested3-rust-mfem-comparison.json").write_text(json.dumps(report,indent=2)+"\n")
        print(json.dumps(report,indent=2))
        if not passed:
            raise SystemExit(1)


if __name__ == "__main__":
    main()
