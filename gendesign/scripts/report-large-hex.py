#!/usr/bin/env python3
"""Report a completed research solve against its external MFEM reference."""
import hashlib,json,math,re,sys
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];OUT=ROOT/'outputs/stage2-benchmarks';TMP=Path(sys.argv[1]) if len(sys.argv)>1 else Path('/tmp')
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def rss(p):
 m=re.search(r'Maximum resident set size \(kbytes\):\s*(\d+)',p.read_text());return int(m.group(1)) if m else None
def main():
 r=json.loads((TMP/'fieldcraft-hex-block-result.json').read_text());m=json.loads((TMP/'fieldcraft-hex-mfem-summary.json').read_text());a=[v for row in r['displacement_m'] for v in row];b=[float(v) for v in (TMP/'fieldcraft-hex-mfem-displacement.txt').read_text().split()];assert len(a)==len(b) and a
 scale=math.sqrt(sum(x*x for x in b));assert scale>1e-12;delta=math.sqrt(sum((x-y)**2 for x,y in zip(a,b)))/scale;work=abs(r['applied_work_j']-m['applied_work_j'])/abs(m['applied_work_j'])
 receipt={'fixture':'unqualified_fieldcraft_hex8_bracket_synthetic','nodes':r['nodes'],'cells':r['cells'],'displacement_relative_l2':delta,'work_relative_error':work,'rust_work_j':r['applied_work_j'],'mfem_work_j':m['applied_work_j'],'rust_residual':r['free_relative_residual'],'mfem_residual':m['free_relative_residual'],'rust_iterations':r['iterations'],'mfem_iterations':m['iterations'],'rust_force_imbalance_n':r['force_imbalance_n'],'rust_moment_imbalance_nm':r['moment_imbalance_nm'],'rust_solve_seconds':r['elapsed_seconds'],'rust_peak_rss_kib':rss(TMP/'fieldcraft-hex-block.time'),'mfem_peak_rss_kib':rss(TMP/'fieldcraft-hex-mfem.time'),'case_sha256':sha(TMP/'fieldcraft-hex-case.json'),'reference_input_sha256':sha(TMP/'fieldcraft-hex-mfem.in'),'model_sha256':sha(OUT/'fieldcraft-bracket-octree.fieldcraft'),'rust_source_sha256':sha(ROOT/'crates/analysis/src/fem.rs'),'rust_executable_sha256':sha(ROOT/'target/release/examples/hex_block_probe'),'mfem_source_sha256':sha(ROOT/'benchmarks/mfem_hex_bracket_reference.cpp'),'mfem_executable_sha256':sha(TMP/'stage2-mfem-hex'),'limits':'2 GiB address space per process','geometry_qualified':False,'physical_calibration':False,'uniform_load_moment_transfer_qualified':False,'threshold_relative':1e-6,'threshold_residual':1e-8}
 receipt['passed_discrete_comparison']=delta<=1e-6 and work<=1e-6 and r['free_relative_residual']<=1e-8 and m['free_relative_residual']<=1e-8
 (OUT/'large-hex-comparison.json').write_text(json.dumps(receipt,indent=2)+'\n');print(json.dumps(receipt,indent=2))
 if not receipt['passed_discrete_comparison']:raise SystemExit(1)
if __name__=='__main__':main()
