#!/usr/bin/env python3
"""Bounded exact Bernstein Jacobian screen for the inward support candidate."""
import hashlib,json,resource,subprocess,time
from pathlib import Path
root=Path(__file__).resolve().parents[1];out=root/'outputs/stage2-benchmarks';case=out/'native-six-support-boundary-inward-2x-case.json';exe=Path('/tmp/gendesign-stage2-fresh-20261026/release/examples/exact_jacobian_probe');sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
def cap():resource.setrlimit(resource.RLIMIT_AS,(2*1024**3,2*1024**3))
start=time.monotonic();p=subprocess.run([str(exe),str(case)],capture_output=True,text=True,timeout=900,preexec_fn=cap)
if p.returncode:raise RuntimeError(p.stderr)
result=json.loads(p.stdout)
if result['cells']!=118272:raise ValueError('unexpected element count')
report={'candidate_sha256':sha(case),'executable_sha256':sha(exe),'source_sha256':sha(root/'crates/analysis/src/exact_jacobian.rs'),'script_sha256':sha(Path(__file__)),'elapsed_seconds':time.monotonic()-start,'limit_bytes':2*1024**3,'result':result,'qualification':'research_only_unqualified','limitations':['sufficient Bernstein coefficient test on parsed coordinates','does not prove interelement separation, global injectivity or CAD fidelity','no physical calibration']}
(out/'support-inward-exact-jacobian.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
