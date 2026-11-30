#!/usr/bin/env python3
"""Verify the deliberate wrong-shear control is distinguishable from the worker."""
import argparse,hashlib,importlib.util,json,math
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
spec=importlib.util.spec_from_file_location('comparison',ROOT/'scripts/compare-distinct-orthotropic-mfem-fields.py');m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m)
sha=lambda b:hashlib.sha256(b).hexdigest()
def main():
 p=argparse.ArgumentParser(description=__doc__);p.add_argument('--receipt',type=Path,required=True);p.add_argument('--artifacts',type=Path,required=True);a=p.parse_args();j=json.loads(a.receipt.read_bytes())
 good=(ROOT/'benchmarks/mfem_distinct_orthotropic_fields.cpp').read_text();bad=(ROOT/'benchmarks/mfem_distinct_orthotropic_swapped_shear.cpp').read_text();expected='// Deliberate wrong-model sensitivity control: G23 and G31 are swapped.\n'+good.replace('G[3]={1.1e9,0.65e9,0.83e9}','G[3]={1.1e9,0.83e9,0.65e9}')
 if bad!=expected or j['status']!='failed' or sha(bad.encode())!=j['mfem_source_sha256'] or len(j['cases'])!=6:raise ValueError('CONTROL_IDENTITY')
 maxerr=0.
 for c in j['cases']:
  n=c['subdivisions'];name=c['case'];i={'axial':0,'lateral':1,'transverse':2}.get(name)
  if n not in (2,4) or i is None:raise ValueError('CASE')
  raw=(a.artifacts/f'{n}.json').read_bytes();study=json.loads(raw)['study'];nodes=study['mesh']['nodes_m'];cells=study['mesh']['cells']
  if sha(raw)!=c['study_sha256'] or study['material']['shear_moduli_pa']!=[1.1e9,.65e9,.83e9]:raise ValueError('STUDY')
  data=(a.artifacts/f'{n}-{i}.fields').read_bytes()
  if sha(data)!=c['mfem_fields_sha256']:raise ValueError('REFERENCE_DIGEST')
  values=[float(x) for x in data.split()]
  if len(values)!=96*len(cells) or not all(map(math.isfinite,values)):raise ValueError('REFERENCE')
  ref=[values[t+k] for t in range(0,len(values),12) for k in range(6,12)]
  path=a.artifacts/f'worker-{n}'/f'case-{i:03}';child_raw=(path/'manifest.json').read_bytes();child=json.loads(child_raw)
  if sha(child_raw)!=c['case_manifest_sha256']:raise ValueError('CASE_DIGEST')
  actual,h=m.field(path,child,'stress',name,8*len(cells),6)
  if h!=c['worker_field_manifests']['stress'] or m.norm(ref)<=1e-20:raise ValueError('FIELD_IDENTITY')
  error=m.norm([a-b for a,b in zip(actual,ref)])/m.norm(ref)
  if not math.isfinite(error) or not math.isclose(error,c['stress_relative_l2'],rel_tol=1e-12,abs_tol=1e-18):raise ValueError('COMPARISON')
  maxerr=max(maxerr,error)
 if maxerr<=1e-3:raise ValueError('CONTROL_NOT_SENSITIVE')
 print(f'wrong-shear control detected; maximum stress relative L2 {maxerr:.9g}')
if __name__=='__main__':main()
