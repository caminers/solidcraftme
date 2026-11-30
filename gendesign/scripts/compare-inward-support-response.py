#!/usr/bin/env python3
"""Descriptive same-solver response sensitivity of a support-boundary candidate."""
import hashlib,json,math,subprocess
from pathlib import Path
import numpy as np
root=Path(__file__).resolve().parents[1];out=root/'outputs/stage2-benchmarks';bundles=[out/'large-compact-boundary-bundle-20261027',out/'inward-support-boundary-bundle-20261027'];replay=Path('/tmp/gendesign-stage2-fresh-20261026/release/examples/verify_research_boundary_replay');prior=out/'nested3-bracket-mfem-comparison.json';sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
records=[]
for bundle in bundles:
 p=subprocess.run([str(replay),str(bundle)],capture_output=True,text=True,check=True,timeout=300)
 if json.loads(p.stdout)['replay_status']!='all_cases_replayed':raise ValueError('incomplete boundary replay')
 m=json.loads((bundle/'manifest.json').read_bytes());raw=(bundle/'blobs'/m['base_input_sha256']).read_bytes()
 if hashlib.sha256(raw).hexdigest()!=m['base_input_sha256']:raise ValueError('input hash mismatch')
 inp=json.loads(raw);case=inp['study']['cases'][0];child=bundle/'worker/case-000';summary=json.loads((child/'summary.json').read_bytes());manifest=json.loads((child/'displacement.manifest.json').read_bytes());data=[]
 for i,chunk in enumerate(manifest['chunks']):
  raw=(child/f'displacement-{i:06}.bin').read_bytes()
  if hashlib.sha256(raw).hexdigest()!=chunk['sha256']:raise ValueError('field hash mismatch')
  data.append(np.frombuffer(raw,dtype='<f8').copy())
 vector=np.concatenate(data)
 if len(vector)!=3*len(inp['study']['mesh']['nodes_m']) or not np.isfinite(vector).all():raise ValueError('invalid displacement')
 records.append((m,inp,case,summary,vector))
a,b=records
if a[1]['study']['mesh']['cells']!=b[1]['study']['mesh']['cells'] or a[1]['study']['material']!=b[1]['study']['material'] or a[2]['forces']!=b[2]['forces'] or a[2]['constraints']!=b[2]['constraints'] or a[1]['source_surface_sha256']!=b[1]['source_surface_sha256'] or a[1]['process_sha256']!=b[1]['process_sha256']:raise ValueError('fixture changed beyond geometry')
nodes0=a[1]['study']['mesh']['nodes_m'];nodes1=b[1]['study']['mesh']['nodes_m'];changed=[i for i,(x,y) in enumerate(zip(nodes0,nodes1,strict=True)) if x!=y]
index=json.loads(prior.read_bytes())['selected_node'];u=a[4];v=b[4];norm=float(np.linalg.norm(u));selected=float(u[3*index+1]);work=float(a[3]['applied_work_j'])
if min(norm,abs(selected),abs(work))<=1e-30:raise ValueError('zero comparison scale')
report={'baseline_bundle_manifest_sha256':sha(bundles[0]/'manifest.json'),'candidate_bundle_manifest_sha256':sha(bundles[1]/'manifest.json'),'baseline_input_sha256':a[0]['base_input_sha256'],'candidate_input_sha256':b[0]['base_input_sha256'],'selection_receipt_sha256':sha(prior),'replay_executable_sha256':sha(replay),'script_sha256':sha(Path(__file__)),'nodes':len(nodes0),'elements':len(a[1]['study']['mesh']['cells']),'changed_nodes':len(changed),'connectivity_material_loads_constraints_source_and_process_identical':True,'selected_node':index,'baseline_selected_y_m':selected,'candidate_selected_y_m':float(v[3*index+1]),'selected_y_relative_change':abs(float(v[3*index+1])-selected)/abs(selected),'displacement_relative_l2_change':float(np.linalg.norm(v-u))/norm,'baseline_work_j':work,'candidate_work_j':float(b[3]['applied_work_j']),'work_relative_change':abs(float(b[3]['applied_work_j'])-work)/abs(work),'baseline_residual':a[3]['free_relative_residual'],'candidate_residual':b[3]['free_relative_residual'],'qualification':'research_only_unqualified','limitations':['same solver and synthetic material on two related unqualified meshes','selected point and baseline summary seen before this comparison','no mesh convergence, CAD fidelity, strength or physical calibration claim']}
(out/'inward-support-response-sensitivity.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
