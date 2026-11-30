#!/usr/bin/env python3
"""Replay comparisons against retained MFEM and worker fields and their hashes."""
import argparse, hashlib, importlib.util, json, math
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
spec=importlib.util.spec_from_file_location('comparison',ROOT/'scripts/compare-distinct-orthotropic-mfem-fields.py');m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m)
sha=lambda b:hashlib.sha256(b).hexdigest()
def main():
 p=argparse.ArgumentParser(description=__doc__);p.add_argument('--receipt',type=Path,required=True);p.add_argument('--artifacts',type=Path,required=True);a=p.parse_args();report=json.loads(a.receipt.read_bytes())
 if report['status']!='passed' or len(report['cases'])!=6:raise ValueError('RECEIPT')
 rotation=(a.artifacts/'rotation.txt').read_bytes()
 if sha(rotation)!=report['rotation_sha256'] or [float(x) for x in rotation.split()]!=[v for row in report['frame'] for v in row]:raise ValueError('ROTATION_DIGEST')
 seen=set()
 for item in report['cases']:
  n=item['subdivisions'];case=item['case'];i={'axial':0,'lateral':1,'transverse':2}.get(case)
  if n not in (2,4) or i is None or (n,case) in seen:raise ValueError('CASE');
  seen.add((n,case));study_raw=(a.artifacts/f'{n}.json').read_bytes()
  if sha(study_raw)!=item['study_sha256']:raise ValueError('STUDY_DIGEST')
  study=json.loads(study_raw)['study'];nodes=study['mesh']['nodes_m'];cells=study['mesh']['cells'];path=a.artifacts/f'worker-{n}'/f'case-{i:03}';child_raw=(path/'manifest.json').read_bytes();child=json.loads(child_raw)
  if study['material']['material_to_part']!=report['frame']:raise ValueError('FRAME_MISMATCH')
  if sha(child_raw)!=item['case_manifest_sha256'] or child['case_id']!=case:raise ValueError('CASE_DIGEST')
  for ext,key in [('in','mfem_input_sha256'),('u','mfem_displacement_sha256'),('fields','mfem_fields_sha256')]:
   if sha((a.artifacts/f'{n}-{i}.{ext}').read_bytes())!=item[key]:raise ValueError('MFEM_DIGEST')
  vals=[float(x) for x in (a.artifacts/f'{n}-{i}.fields').read_text().split()];u=[float(x) for x in (a.artifacts/f'{n}-{i}.u').read_text().split()]
  if len(vals)!=96*len(cells) or len(u)!=3*len(nodes) or not all(math.isfinite(x) for x in vals+u):raise ValueError('REFERENCE')
  re=[vals[t+j] for t in range(0,len(vals),12) for j in range(6)];rs=[vals[t+j] for t in range(0,len(vals),12) for j in range(6,12)]
  for quantity,ref,records,components,key in [('displacement',u,len(nodes),3,'displacement_relative_l2'),('strain',re,8*len(cells),6,'strain_relative_l2'),('stress',rs,8*len(cells),6,'stress_relative_l2')]:
   actual,h=m.field(path,child,quantity,case,records,components)
   if h!=item['worker_field_manifests'][quantity] or m.norm(ref)<=1e-20:raise ValueError('FIELD_IDENTITY')
   error=m.norm([x-y for x,y in zip(actual,ref)])/m.norm(ref)
   if not math.isfinite(error) or error>1e-6 or not math.isclose(error,item[key],rel_tol=1e-12,abs_tol=1e-18):raise ValueError('COMPARISON')
 if len(seen)!=6:raise ValueError('CASE_COVERAGE')
 print('six retained field comparisons replayed successfully')
if __name__=='__main__':main()
