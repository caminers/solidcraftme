#!/usr/bin/env python3
"""Compare research stress extrema with NumPy on one synthetic cuboid."""
import hashlib
import json
import subprocess
from pathlib import Path
import numpy as np

ROOT=Path(__file__).resolve().parents[1]
BUNDLE=ROOT/'outputs/stage2-benchmarks/cuboid-single-revision-refinement-final-20261027/bundle-8'
CLI=ROOT/'target/debug/gendesign'
OUT=ROOT/'outputs/stage2-benchmarks/cuboid-stress-extrema-independent-20261027.json'
sha=lambda b:hashlib.sha256(b).hexdigest()
if OUT.exists(): raise ValueError('DESTINATION_EXISTS')
result=json.loads(subprocess.run([str(CLI),'inspect-research-stress-extrema',str(BUNDLE),'service'],check=True,capture_output=True,text=True,timeout=120).stdout)
if result['analysis_admitted'] is not False or result['qualification']!='research_only_unqualified':raise ValueError('SCOPE')
worker=BUNDLE/'worker/case-000';manifest_bytes=(worker/'stress.manifest.json').read_bytes();manifest=json.loads(manifest_bytes);records=[]
for i,c in enumerate(manifest['chunks']):
    raw=(worker/f'stress-{i:06}.bin').read_bytes()
    if sha(raw)!=c['sha256'] or len(raw)!=c['bytes'] or c['start_record']!=len(records):raise ValueError('CHUNK')
    records.extend(np.frombuffer(raw,dtype='<f8').reshape(-1,6).tolist())
values=np.asarray(records)
if len(values)!=manifest['record_count'] or not np.isfinite(values).all():raise ValueError('FIELD')
matrix=np.zeros((len(values),3,3));matrix[:,0,0]=values[:,0];matrix[:,1,1]=values[:,1];matrix[:,2,2]=values[:,2]
matrix[:,0,1]=matrix[:,1,0]=values[:,3];matrix[:,1,2]=matrix[:,2,1]=values[:,4];matrix[:,0,2]=matrix[:,2,0]=values[:,5]
eigen=np.linalg.eigvalsh(matrix);maximum=eigen[:,2].max();minimum=eigen[:,0].min();scale=max(abs(maximum),abs(minimum))
if not np.isfinite(scale) or scale<=1e-20:raise ValueError('SCALE')
errors=[]
for name,component,expected in [('maximum_principal',2,maximum),('minimum_principal',0,minimum)]:
    item=result[name];index=item['record_index']; reported=item['principal_stress_pa'][2-component]
    if index<0 or index>=len(values) or not np.array_equal(values[index],item['stress_pa']):raise ValueError('RECORD_IDENTITY')
    errors.extend([abs(reported-expected)/scale,abs(reported-eigen[index,component])/scale])
if max(errors)>1e-9:raise ValueError('EIGENVALUE_MISMATCH')
receipt={'status':'passed','records':len(values),'maximum_reference_pa':float(maximum),'minimum_reference_pa':float(minimum),'relative_errors':errors,'maximum_record':result['maximum_principal']['record_index'],'minimum_record':result['minimum_principal']['record_index'],'bundle_manifest_sha256':sha((BUNDLE/'manifest.json').read_bytes()),'stress_manifest_sha256':sha(manifest_bytes),'cli_sha256':sha(CLI.read_bytes()),'script_sha256':sha(Path(__file__).read_bytes()),'spec_sha256':sha((ROOT/'docs/benchmarks/stage-2-numerics.md').read_bytes()),'numpy_version':np.__version__,'result':result,'limitations':['same retained field; independent eigenvalue calculation only','synthetic mesh and material, no CAD or physical qualification','stored integration points are not continuum extrema or strength criteria']}
with OUT.open('x') as f:json.dump(receipt,f,indent=2,allow_nan=False);f.write('\n')
print(json.dumps({k:v for k,v in receipt.items() if k!='result'},indent=2))
