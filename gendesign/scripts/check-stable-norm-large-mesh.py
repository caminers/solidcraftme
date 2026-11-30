#!/usr/bin/env python3
"""Rerun the large research Hex8 case against the independent MFEM benchmark."""
import argparse, hashlib, json, math, resource, subprocess, tempfile, time
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];OUT=ROOT/'outputs/stage2-benchmarks';CASE=OUT/'native-six-relaxed-load-count-2x-case.json'; PRIOR=OUT/'relaxed-load-count-response.json'; MFEM=Path('/tmp/stage2-mfem-equilibrium'); LIMIT=2*1024**3
sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
norm=lambda xs:math.sqrt(sum(x*x for x in xs))
def cap():resource.setrlimit(resource.RLIMIT_AS,(LIMIT,LIMIT))
def run(command,stamp):
    start=time.perf_counter();p=subprocess.run(['/usr/bin/time','-v','-o',str(stamp),*map(str,command)],check=True,capture_output=True,text=True,timeout=360,preexec_fn=cap);elapsed=time.perf_counter()-start
    line=next(x for x in stamp.read_text().splitlines() if 'Maximum resident set size' in x)
    return p.stdout,elapsed,int(line.rsplit(':',1)[1])
def main():
    p=argparse.ArgumentParser();p.add_argument('--rust',required=True,type=Path);p.add_argument('--mfem',type=Path,default=MFEM);p.add_argument('--output',type=Path,default=OUT/'stable-norm-large-mesh-comparison.json');a=p.parse_args()
    prior=json.loads(PRIOR.read_bytes())
    if sha(CASE)!=prior['candidate_sha256'] or sha(a.mfem)!=prior['mfem_executable_sha256']:raise ValueError('case or MFEM identity differs from prior receipt')
    with tempfile.TemporaryDirectory(prefix='gendesign-stable-norm-') as d:
        t=Path(d); mi=t/'mfem.in';mu=t/'mfem-u.txt';ru=t/'rust.json'
        subprocess.run(['python3',str(ROOT/'scripts/prepare-mfem-hex.py'),str(CASE),str(mi)],check=True)
        if sha(mi)!=prior['mfem_input_sha256']:raise ValueError('reference input identity differs')
        _,rust_seconds,rust_rss=run([a.rust,CASE,ru],t/'rust.time')
        mfem_stdout,mfem_seconds,mfem_rss=run([a.mfem,mi,mu],t/'mfem.time')
        r=json.loads(ru.read_bytes());m=json.loads(mfem_stdout);u=[v for node in r['displacement_m'] for v in node];v=[float(x) for x in mu.read_text().split()]
        if len(u)!=len(v) or len(u)!=3*r['nodes'] or min(norm(v),abs(m['applied_work_j']),m['force_scale_n'],m['moment_scale_nm'])<=1e-12:raise ValueError('invalid reference scale')
        metrics={'displacement_relative_l2':norm(x-y for x,y in zip(u,v))/norm(v),'work_relative_error':abs(r['applied_work_j']-m['applied_work_j'])/abs(m['applied_work_j']),'rust_residual':r['free_relative_residual'],'mfem_residual':m['original_free_relative_residual'],'rust_force_imbalance_relative':norm(r['force_imbalance_n'])/m['force_scale_n'],'rust_moment_imbalance_relative':norm(r['moment_imbalance_nm'])/m['moment_scale_nm']}
        passed=metrics['displacement_relative_l2']<=1e-6 and metrics['work_relative_error']<=1e-6 and metrics['rust_residual']<=1e-8 and metrics['mfem_residual']<=1e-8
        report={'case_sha256':sha(CASE),'prior_receipt_sha256':sha(PRIOR),'rust_binary_sha256':sha(a.rust),'rust_source_sha256':sha(ROOT/'crates/analysis/src/fem.rs'),'mfem_binary_sha256':sha(a.mfem),'mfem_input_sha256':sha(mi),'script_sha256':sha(Path(__file__)),'nodes':r['nodes'],'cells':r['cells'],'rust_iterations':r['iterations'],'rust_elapsed_seconds':rust_seconds,'rust_solve_seconds':r['elapsed_seconds'],'rust_peak_rss_kib':rust_rss,'mfem_elapsed_seconds':mfem_seconds,'mfem_peak_rss_kib':mfem_rss,'historical_rust_elapsed_seconds':prior['rust_elapsed_seconds'],'metrics':metrics,'address_space_limit_bytes':LIMIT,'passed':passed,'qualification':'research_only_unqualified','limitations':['historical timing is one uncontrolled observation, not a performance comparison','both solvers use the same mesh and load','synthetic material and no CAD or physical qualification']}
        a.output.write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
        if not passed:raise SystemExit('comparison failed')
if __name__=='__main__':main()
