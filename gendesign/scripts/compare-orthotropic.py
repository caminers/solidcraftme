#!/usr/bin/env python3
"""Compare two independent discrete 3D solvers on one synthetic Tet4 fixture."""
import hashlib, json, math, subprocess, sys, tempfile, time
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
def sha(path): return hashlib.sha256(path.read_bytes()).hexdigest()
def main():
 if len(sys.argv)!=3: raise SystemExit('usage: compare-orthotropic.py RUST_EXAMPLE MFEM_REFERENCE')
 rust,reference=map(lambda p:Path(p).resolve(),sys.argv[1:]);fixture=ROOT/'outputs/stage2-benchmarks/tetra-isotropic-result.json'
 case=json.loads(fixture.read_bytes())['case'];mesh=case['mesh'];forces=case['forces'];constraints=case['constraints']
 with tempfile.TemporaryDirectory(prefix='orthotropic-compare-') as td:
  temp=Path(td);inp=temp/'case.txt';lines=[f"{len(mesh['nodes_m'])} {len(mesh['cells'])} {len(constraints)} {len(forces)}"]
  def row(items):return ' '.join(format(x,'.17g') if isinstance(x,float) else str(x) for x in items)
  lines.extend(row(n) for n in mesh['nodes_m']);lines.extend(row(c) for c in mesh['cells']);lines.extend(row([c['node'],c['axis'],c['displacement_m']]) for c in constraints);lines.extend(row([f['node'],*f['force_n']]) for f in forces);inp.write_text('\n'.join(lines)+'\n')
  rp=temp/'rust.json';mp=temp/'mfem.txt';start=time.perf_counter();subprocess.run([str(rust),str(fixture),str(rp)],check=True);rust_elapsed=time.perf_counter()-start;start=time.perf_counter();run=subprocess.run([str(reference),str(inp),str(mp)],check=True,capture_output=True,text=True);mfem_elapsed=time.perf_counter()-start
  r=json.loads(rp.read_bytes())['solution'];m=json.loads(run.stdout);a=[x for node in r['displacement_m'] for x in node];b=[float(v) for v in mp.read_text().split()]
  if len(a)!=len(b) or not b: raise RuntimeError('vector size mismatch')
  scale=math.sqrt(sum(x*x for x in b)); assert scale>1e-12
  diff=math.sqrt(sum((x-y)**2 for x,y in zip(a,b)))/scale;work_ref=m['applied_work_j']; assert abs(work_ref)>1e-12
  work_error=abs(r['applied_work_j']-work_ref)/abs(work_ref)
  norm=lambda v:math.sqrt(sum(x*x for x in v))
  cross=lambda a,b:[a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0]]
  force_scale=sum(norm(f['force_n']) for f in forces);moment_scale=sum(norm(cross(mesh['nodes_m'][f['node']],f['force_n'])) for f in forces)
  assert force_scale>1e-12 and moment_scale>1e-12
  force_error=norm(r['force_imbalance_n'])/force_scale;moment_error=norm(r['moment_imbalance_nm'])/moment_scale
  report={'fixture':'rotated_orthotropic_synthetic_unqualified','rotation_z_radians':0.37,'nodes':len(mesh['nodes_m']),'cells':len(mesh['cells']),'displacement_relative_l2':diff,'work_relative_error':work_error,'rust_work_j':r['applied_work_j'],'mfem_work_j':work_ref,'rust_force_imbalance_relative':force_error,'rust_moment_imbalance_relative':moment_error,'rust_elapsed_seconds':rust_elapsed,'mfem_elapsed_seconds':mfem_elapsed,'rust_residual':r['relative_residual'],'mfem_residual':m['free_relative_residual'],'input_fixture_sha256':sha(fixture),'explicit_mfem_input_sha256':sha(inp),'rust_source_sha256':sha(ROOT/'crates/analysis/examples/orthotropic_reference.rs'),'mfem_source_sha256':sha(ROOT/'benchmarks/mfem_orthotropic_reference.cpp'),'rust_executable_sha256':sha(rust),'mfem_executable_sha256':sha(reference),'threshold_relative':1e-6,'threshold_residual':1e-8,'geometry_qualified':False,'physical_calibration':False}
  report['passed']=diff<=1e-6 and work_error<=1e-6 and r['relative_residual']<=1e-8 and m['free_relative_residual']<=1e-8 and force_error<=1e-6 and moment_error<=1e-6
  out=ROOT/'outputs/stage2-benchmarks/orthotropic-comparison.json';out.write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
  if not report['passed']: raise SystemExit(1)
if __name__=='__main__':main()
