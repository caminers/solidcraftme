#!/usr/bin/env python3
"""Compare two distinct synthetic multi-case worker results to MFEM Hex8."""
import hashlib,json,math,struct,subprocess,tempfile,time
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
worker=ROOT/'target/debug/examples/experimental_multicase_direct'
reference=Path('/tmp/stage2-mfem-hex')
sha=lambda b:hashlib.sha256(b).hexdigest()
nodes=[[0.,0.,0.],[1.,0.,0.],[1.,1.,0.],[0.,1.,0.],[0.,0.,1.],[1.,0.,1.],[1.,1.,1.],[0.,1.,1.]]
cells=[[0,1,2,3,4,5,6,7]]
constraints=[{'node':n,'axis':axis,'displacement_m':0.} for n in (0,3,4,7) for axis in range(3)]
forces=lambda direction:[{'node':n,'force_n':[25.*v for v in direction]} for n in (1,2,5,6)]
cases=[{'name':'axial','constraints':constraints,'forces':forces([1,0,0])},{'name':'transverse','constraints':constraints,'forces':forces([0,0,1])}]
material={'young_moduli_pa':[3e9,2.7e9,1.8e9],'shear_moduli_pa':[1e9,0.7e9,0.7e9],'poisson_ratios':[0.2,0.15,0.1],'material_to_part':[[1.,0.,0.],[0.,1.,0.],[0.,0.,1.]]}
request={'schema_version':1,'revision_id':'independent-synthetic','source_surface_sha256':'1'*64,'process_sha256':'2'*64,'experimental_unqualified':True,'study':{'schema_version':1,'mesh':{'nodes_m':nodes,'cells':cells},'material':material,'cases':cases}}
norm=lambda v:math.sqrt(sum(x*x for x in v))
def cross(a,b):return [a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0]]
def row(values):return ' '.join(format(x,'.17g') if isinstance(x,float) else str(x) for x in values)+'\n'
with tempfile.TemporaryDirectory(prefix='gendesign-multicase-mfem-') as td:
    temp=Path(td);inp=temp/'study.json';raw=json.dumps(request,separators=(',',':')).encode();inp.write_bytes(raw);dest=temp/'study'
    start=time.perf_counter();run=subprocess.run([str(worker),str(inp),str(dest)],capture_output=True,text=True,timeout=30);elapsed=time.perf_counter()-start
    if run.returncode:raise RuntimeError(run.stderr)
    top=json.loads((dest/'manifest.json').read_bytes());assert top['input_sha256']==sha(raw) and [c['name'] for c in top['cases']]==[c['name'] for c in cases]
    reports=[]
    for i,case in enumerate(cases):
        sub=dest/f'case-{i:03}';child=json.loads((sub/'manifest.json').read_bytes());assert child['case_id']==case['name']
        f=(sub/'displacement.manifest.json').read_bytes();field=json.loads(f);assert sha(f)==child['chunked_fields']['displacement']['sha256'] and field['case_id']==case['name']
        displacement=[]
        for j,chunk in enumerate(field['chunks']):
            data=(sub/f'displacement-{j:06}.bin').read_bytes();assert sha(data)==chunk['sha256'] and len(data)==chunk['bytes'];displacement.extend(v[0] for v in struct.iter_unpack('<d',data))
        summary_bytes=(sub/'summary.json').read_bytes();assert sha(summary_bytes)==child['summary_sha256'];rust=json.loads(summary_bytes)
        lines=[f'{len(nodes)} {len(cells)} {len(case["constraints"])} {len(case["forces"])}\n']
        lines += [row(v) for v in nodes]+[row(v) for v in cells]+[row([c['node'],c['axis'],c['displacement_m']]) for c in case['constraints']]+[row([f['node'],*f['force_n']]) for f in case['forces']]
        mfem_in=temp/f'{i}.txt';mfem_in.write_text(''.join(lines));mfem_out=temp/f'{i}-u.txt'
        start=time.perf_counter();run=subprocess.run([str(reference),str(mfem_in),str(mfem_out)],capture_output=True,text=True,timeout=30);seconds=time.perf_counter()-start
        if run.returncode:raise RuntimeError(run.stderr)
        mfem=json.loads(run.stdout);u=[float(x) for x in mfem_out.read_text().split()]
        assert len(u)==len(displacement)==24 and norm(u)>1e-12 and abs(mfem['applied_work_j'])>1e-12
        error=norm([a-b for a,b in zip(displacement,u)])/norm(u);work=abs(rust['applied_work_j']-mfem['applied_work_j'])/abs(mfem['applied_work_j'])
        force_scale=sum(norm(f['force_n']) for f in case['forces']);moment_scale=sum(norm(cross(nodes[f['node']],f['force_n'])) for f in case['forces']);assert force_scale>0 and moment_scale>0
        force_error=norm(rust['force_imbalance_n'])/force_scale;moment_error=norm(rust['moment_imbalance_nm'])/moment_scale
        passed=error<=1e-6 and work<=1e-6 and rust['free_relative_residual']<=1e-8 and mfem['free_relative_residual']<=1e-8 and force_error<=1e-6 and moment_error<=1e-6
        reports.append({'case':case['name'],'displacement_relative_l2':error,'applied_work_relative_error':work,'rust_residual':rust['free_relative_residual'],'mfem_residual':mfem['free_relative_residual'],'force_imbalance_relative':force_error,'moment_imbalance_relative':moment_error,'mfem_seconds':seconds,'mfem_input_sha256':sha(mfem_in.read_bytes()),'passed':passed})
    receipt={'fixture':'single_cube_two_noncollinear_nodal_loads','input_sha256':sha(raw),'worker_sha256':sha(worker.read_bytes()),'mfem_executable_sha256':sha(reference.read_bytes()),'mfem_source_sha256':sha((ROOT/'benchmarks/mfem_hex_bracket_reference.cpp').read_bytes()),'script_sha256':sha(Path(__file__).read_bytes()),'worker_seconds':elapsed,'relative_threshold':1e-6,'residual_threshold':1e-8,'cases':reports,'passed':all(c['passed'] for c in reports),'qualification':'research_only_unqualified','limitations':['synthetic one-element geometry and nodal forces','no CAD face transfer or calibration','does not independently verify stress fields or all possible load cases']}
    (ROOT/'outputs/stage2-benchmarks/multicase-mfem-comparison.json').write_text(json.dumps(receipt,indent=2)+'\n');print(json.dumps(receipt,indent=2))
    if not receipt['passed']:raise SystemExit(1)
