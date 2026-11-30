#!/usr/bin/env python3
"""Compare explicit six-cell Hex8 solutions; synthetic research only."""
import hashlib,json,math,re
from pathlib import Path
root=Path(__file__).resolve().parents[1];out=root/'outputs/stage2-benchmarks';case_path=out/'native-six-conservative-case.json';case=json.loads(case_path.read_bytes());rust_path=Path('/tmp/native-six-rust.json');ref_path=Path('/tmp/native-six-mfem-summary.json');rust=json.loads(rust_path.read_bytes());ref=json.loads(ref_path.read_bytes());u=[v for p in rust['displacement_m'] for v in p];w=[float(x) for x in Path('/tmp/native-six-mfem-u.txt').read_text().split()]
norm=lambda x:math.sqrt(sum(v*v for v in x))
def cross(a,b):return [a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0]]
if len(u)!=len(w) or len(w)!=3*len(case['mesh']['nodes_m']) or norm(w)<1e-12 or abs(ref['applied_work_j'])<1e-12:raise ValueError('invalid comparison scale')
force_scale=sum(norm(f['force_n']) for f in case['forces']);moment_scale=sum(norm(cross(case['mesh']['nodes_m'][f['node']],f['force_n'])) for f in case['forces'])
if force_scale<=1e-12 or moment_scale<=1e-12:raise ValueError('invalid equilibrium scale')
diff=norm([a-b for a,b in zip(u,w)])/norm(w);work=abs(rust['applied_work_j']-ref['applied_work_j'])/abs(ref['applied_work_j']);ferr=norm(rust['force_imbalance_n'])/force_scale;merr=norm(rust['moment_imbalance_nm'])/moment_scale
sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
def peak(path):
    s=path.read_text();m=re.search(r'Maximum resident set size \(kbytes\):\s*(\d+)',s)
    if not m:raise ValueError('missing resource measurement')
    return int(m.group(1))
report={'fixture':'six_cell_native_mesh_nonuniform_conservative_load','case_sha256':sha(case_path),'load_receipt_sha256':sha(out/'native-six-conservative-load.json'),'rust_source_sha256':sha(root/'crates/analysis/examples/hex_block_probe.rs'),'rust_executable_sha256':sha(root/'target/release/examples/hex_block_probe'),'mfem_source_sha256':sha(root/'benchmarks/mfem_hex_bracket_reference.cpp'),'mfem_executable_sha256':sha(Path('/tmp/stage2-mfem-hex')),'mfem_input_sha256':sha(Path('/tmp/native-six-mfem.in')),'script_sha256':sha(Path(__file__)),'nodes':len(case['mesh']['nodes_m']),'elements':len(case['mesh']['cells']),'displacement_relative_l2':diff,'applied_work_relative_error':work,'rust_residual':rust['free_relative_residual'],'mfem_residual':ref['free_relative_residual'],'force_imbalance_relative':ferr,'moment_imbalance_relative':merr,'rust_peak_rss_kib':peak(Path('/tmp/native-six-rust.time')),'mfem_peak_rss_kib':peak(Path('/tmp/native-six-mfem.time')),'relative_tolerance':1e-6,'residual_tolerance':1e-8,'qualification':'research_only_unqualified','limitations':['nonuniform traction is different from source uniform loading','geometry, face tags, mesh quality and support/load overlap remain unqualified','same discrete problem compared; no physical material validation or refinement']}
report['passed']=all(report[k]<=1e-6 for k in ('displacement_relative_l2','applied_work_relative_error','force_imbalance_relative','moment_imbalance_relative')) and all(report[k]<=1e-8 for k in ('rust_residual','mfem_residual'))
(out/'native-six-solver-comparison.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
if not report['passed']:raise SystemExit(1)
