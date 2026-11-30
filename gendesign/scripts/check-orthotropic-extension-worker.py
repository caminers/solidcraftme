#!/usr/bin/env python3
"""Three analytic load-driven principal extension cases through the unqualified research worker."""
import hashlib
import itertools
import json
import os
import shutil
import subprocess
import tempfile
from pathlib import Path
import numpy as np

ROOT = Path(__file__).resolve().parents[1]
WORKER = Path(os.environ.get('GENDESIGN_EXTENSION_WORKER', '/tmp/gendesign-release-csv-20261026/release/gendesign-research-worker'))
VERIFIER = Path(os.environ['GENDESIGN_EXTENSION_VERIFIER']) if os.environ.get('GENDESIGN_EXTENSION_VERIFIER') else None
sha = lambda data: hashlib.sha256(data).hexdigest()
index = lambda i, j, k: 9*i + 3*j + k
nodes = np.array(list(itertools.product([0., .5, 1.], repeat=3)))
cells = [[index(i,j,k), index(i+1,j,k), index(i+1,j+1,k), index(i,j+1,k),
          index(i,j,k+1), index(i+1,j,k+1), index(i+1,j+1,k+1), index(i,j+1,k+1)]
         for i,j,k in itertools.product(range(2), repeat=3)]
material = {'young_moduli_pa':[10e9,5e9,3e9], 'shear_moduli_pa':[2e9,1.2e9,1.5e9],
            'poisson_ratios':[.2,.15,.1], 'material_to_part':[[1,0,0],[0,1,0],[0,0,1]]}
cases=[]
for axis in range(3):
    fixed=[{'node':n,'axis':a,'displacement_m':0.} for n,p in enumerate(nodes) for a in range(3) if p[a]==0]
    forces=np.zeros_like(nodes); other=[a for a in range(3) if a!=axis]
    for i,j in itertools.product(range(2),repeat=2):
        for di,dj in itertools.product(range(2),repeat=2):
            xyz=[0,0,0]; xyz[axis]=2; xyz[other[0]]=i+di; xyz[other[1]]=j+dj
            forces[index(*xyz),axis] += 1000/16
    cases.append({'name':f'extension-{axis+1}','constraints':fixed,
                  'forces':[{'node':n,'force_n':v.tolist()} for n,v in enumerate(forces) if np.any(v)]})
request={'schema_version':1,'revision_id':'synthetic-load-driven-extension','source_surface_sha256':'1'*64,
         'process_sha256':'2'*64,'experimental_unqualified':True,
         'study':{'schema_version':1,'mesh':{'nodes_m':nodes.tolist(),'cells':cells},'material':material,'cases':cases}}
raw=json.dumps(request,separators=(',',':'),allow_nan=False).encode(); reports=[]
with tempfile.TemporaryDirectory(prefix='gendesign-extension-') as tmp:
    root=Path(tmp); inp=root/'input.json'; dest=root/'result'; inp.write_bytes(raw)
    subprocess.run([str(WORKER),str(inp),str(dest)],check=True,capture_output=True,text=True,timeout=60)
    verification = None
    if VERIFIER:
        proc=subprocess.run([str(VERIFIER),str(dest),str(inp),sha(raw)],capture_output=True,text=True,timeout=60)
        if proc.returncode:
            if os.environ.get('GENDESIGN_EXTENSION_FAILURE_DIR'):
                failure=Path(os.environ['GENDESIGN_EXTENSION_FAILURE_DIR']);failure.mkdir(exist_ok=False);shutil.copy2(inp,failure/'input.json');shutil.copytree(dest,failure/'result');(failure/'verifier.stderr').write_text(proc.stderr)
            raise ValueError("VERIFIER_FAILED: "+proc.stderr)
        verification=json.loads(proc.stdout)
        if [v['case_id'] for v in verification['cases']] != [c['name'] for c in cases] or any(v['global_equilibrium']['qualification'] != 'research_only_unqualified' or v['global_equilibrium']['relative_force_imbalance'] > 1e-6 or v['global_equilibrium']['relative_moment_imbalance'] > 1e-6 for v in verification['cases']): raise ValueError('VERIFIER_SCOPE')
    top=json.loads((dest/'manifest.json').read_bytes())
    if top['input_sha256'] != sha(raw) or len(top['cases']) != 3: raise ValueError('input or case identity')
    for k in range(3):
        entry=top['cases'][k]; child=dest/entry['directory']; child_raw=(child/'manifest.json').read_bytes()
        if entry['name'] != cases[k]['name'] or sha(child_raw) != entry['manifest_sha256']: raise ValueError('case manifest identity')
        manifest=json.loads(child_raw); strain=np.zeros(6); stress=np.zeros(6); stress[k]=1000
        e=material['young_moduli_pa']; n=material['poisson_ratios']
        compliance=np.array([[1/e[0],-n[0]/e[0],-n[2]/e[2]],
                             [-n[0]/e[0],1/e[1],-n[1]/e[1]],
                             [-n[2]/e[2],-n[1]/e[1],1/e[2]]])
        strain[:3]=1000*compliance[:,k]; displacement=nodes*strain[:3]
        expected={'displacement':displacement,'strain':np.tile(strain,(64,1)),'stress':np.tile(stress,(64,1))};errors={}
        for quantity, reference in expected.items():
            pointer=manifest['chunked_fields'][quantity]; field_raw=(child/pointer['file']).read_bytes()
            if sha(field_raw) != pointer['sha256']: raise ValueError('field manifest digest')
            field=json.loads(field_raw)
            if field['case_id'] != entry['name'] or field['quantity'] != quantity: raise ValueError('field identity')
            parts=[];offset=0
            for m,chunk in enumerate(field['chunks']):
                data=(child/f'{quantity}-{m:06}.bin').read_bytes()
                if len(data)!=chunk['bytes'] or sha(data)!=chunk['sha256'] or chunk['start_record']!=offset: raise ValueError('field chunk integrity')
                values=np.frombuffer(data,dtype='<f8').reshape(-1,reference.shape[1]); parts.append(values);offset+=len(values)
            values=np.concatenate(parts)
            if values.shape != reference.shape or not np.isfinite(values).all(): raise ValueError('field shape or values')
            errors[quantity]=float(np.linalg.norm(values-reference)/np.linalg.norm(reference))
        summary_raw=(child/'summary.json').read_bytes()
        if sha(summary_raw)!=manifest['summary_sha256']: raise ValueError('summary digest')
        summary=json.loads(summary_raw); force=float(np.linalg.norm(summary['force_imbalance_n'])/1000); moment=float(np.linalg.norm(summary['moment_imbalance_nm'])/1000);residual=summary['free_relative_residual']
        passed=all(v<=1e-6 for v in errors.values()) and residual<=1e-8 and force<=1e-6 and moment<=1e-6
        reports.append({'case':entry['name'],'relative_l2':errors,'free_relative_residual':residual,'force_imbalance_scaled':force,'moment_imbalance_scaled':moment,'passed':passed})
report={'fixture':'load_driven_three_orthotropic_principal_extensions_hex8','input_sha256':sha(raw),'worker_sha256':sha(WORKER.read_bytes()),'verifier_sha256':sha(VERIFIER.read_bytes()) if VERIFIER else None,'verified_global_balance':VERIFIER is not None,'script_sha256':sha(Path(__file__).read_bytes()),'numpy_version':np.__version__,'nodes':len(nodes),'elements':len(cells),'cases':reports,'passed':all(x['passed'] for x in reports),'qualification':'research_only_unqualified','limitations':['synthetic regular mesh and aligned orthotropy','research worker, not selected production path','no geometry correspondence, mesh convergence or physical calibration']}
Path(os.environ.get('GENDESIGN_EXTENSION_RECEIPT', ROOT/'outputs/stage2-benchmarks/orthotropic-extension-worker.json')).write_text(json.dumps(report,indent=2)+'\n')
print(json.dumps(report,indent=2))
if not report['passed']:raise SystemExit('extension benchmark failed')
