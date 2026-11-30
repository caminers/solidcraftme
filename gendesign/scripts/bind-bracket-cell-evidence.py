#!/usr/bin/env python3
"""Bind prior bracket geometry screens to one retained worker input and output."""
import argparse
import hashlib
import json
from pathlib import Path
import struct

ROOT=Path(__file__).resolve().parents[1]; BASE=ROOT/'outputs/stage2-benchmarks'
TRIAL=BASE/'bracket-chord-expanded-trial-fixed-20261027'
RUN=BASE/'bracket-chord-current-code-lifecycle-20261027'

def sha(p):
    with p.open('rb') as f:return hashlib.file_digest(f,'sha256').hexdigest()
def load(p):return json.loads(p.read_bytes())
def mesh_equal(a,b):
    if a['cells']!=b['cells'] or len(a['nodes_m'])!=len(b['nodes_m']):return False
    for x,y in zip(a['nodes_m'],b['nodes_m'],strict=True):
        if len(x)!=3 or len(y)!=3 or any(struct.pack('>d',float(i))!=struct.pack('>d',float(j)) for i,j in zip(x,y,strict=True)):return False
    return True

def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--output',type=Path,required=True);a=p.parse_args()
    if a.output.exists():raise ValueError('OUTPUT_EXISTS')
    source=TRIAL/'mesh.json';trial=load(TRIAL/'receipt.json');input_path=RUN/'input.json';bundle=RUN/'bundle';manifest_path=bundle/'manifest.json';manifest=load(manifest_path);result=load(RUN/'result.json')
    if sha(source)!=trial['mesh_sha256'] or sha(input_path)!=manifest['base_input_sha256'] or sha(input_path)!=result['input_sha256'] or sha(manifest_path)!=result['bundle_manifest_sha256']:
        raise ValueError('LIFECYCLE_IDENTITY')
    if sha(bundle/'blobs'/manifest['base_input_sha256'])!=sha(input_path):raise ValueError('EXPORTED_INPUT_MISMATCH')
    if manifest['result']['job_id']!=result['job_id'] or manifest['qualification']!='research_only_unqualified' or result['analysis_admitted'] is not False:raise ValueError('JOB_IDENTITY')
    source_mesh=load(source);frozen=load(input_path)['study']['mesh'];worker_path=bundle/'worker/case-000/mesh.json';worker=load(worker_path)
    if not mesh_equal(source_mesh,frozen) or not mesh_equal(source_mesh,worker):raise ValueError('MESH_MISMATCH')
    cases=manifest['result']['receipt']['cases']
    if len(cases)!=1 or cases[0]['case_id']!='service':raise ValueError('CASE_IDENTITY')
    records=[x for x in cases[0]['receipt']['artifacts'] if x['role']=='research_mesh']
    if len(records)!=1 or records[0]['digest']!=sha(worker_path) or records[0]['bytes']!=worker_path.stat().st_size:raise ValueError('WORKER_MESH_ARTIFACT')
    items={
      'jacobian':TRIAL/'jacobian.json',
      'monotonicity':BASE/'bracket-cell-monotonicity-20261027.json',
      'symmetric_minors':BASE/'bracket-cell-symmetric-minors-20261027.json',
      'p_matrix':BASE/'bracket-cell-p-matrix-20261027.json',
      'p_symbolic':BASE/'bracket-cell-p-matrix-symbolic-audit-20261027.json',
      'nonshared_aabb':BASE/'bracket-chord-nonshared-hulls-20261027.json',
      'shared_hulls':BASE/'bracket-chord-shared-hulls-20261027.json',
      'warped_closed':BASE/'bracket-chord-warped-closed-cells-20261027.json',
    }
    evidence={k:load(v) for k,v in items.items()}
    for k in items:
        if k!='jacobian' and evidence[k]['mesh_sha256']!=sha(source):raise ValueError('EVIDENCE_MESH_IDENTITY: '+k)
    jac=evidence['jacobian']; sm=evidence['symmetric_minors']; pm=evidence['p_matrix']; sym=evidence['p_symbolic']; hull=evidence['shared_hulls']; warp=evidence['warped_closed']; nonshared=evidence['nonshared_aabb']
    if sha(items['jacobian'])!=trial['jacobian_sha256'] or jac['cells']!=7728 or jac['strictly_positive_cells']!=7728 or jac['inconclusive_cells']!=0:raise ValueError('JACOBIAN_SCREEN')
    if sm['counts'].get('strict_monotonicity_certified')!=7720 or sm['counts'].get('inconclusive')!=8 or pm['counts'].get('p_matrix_certified')!=8 or sym['counts'].get('certified')!=8 or sym['prior_sha256']!=sha(items['p_matrix']):raise ValueError('CELL_SCREEN')
    if pm['input_indices_sha256']!=sm['unresolved_sha256'] or sha(BASE/'bracket-cell-p-matrix-unresolved-20261027.json')!=pm['unresolved_sha256'] or load(BASE/'bracket-cell-p-matrix-unresolved-20261027.json')!=[]:raise ValueError('CELL_COVERAGE')
    if nonshared['nonshared_aabb_pairs']!=0 or nonshared['full_direct_aabb_queries_checked']!=7728 or hull['shared_pairs']!=81921 or warp['pairs']!=2283 or warp['counts'].get('closed_images_separated_except_shared_face')!=2283 or warp['input_pairs_sha256']!=hull['unresolved_sha256']:raise ValueError('CONTACT_SCREEN')
    out={'status':'same_frozen_and_worker_mesh_as_screened','qualification':'research_only_unqualified','analysis_admitted':False,'project_id':result['project_id'],'revision_id':result['revision_id'],'job_id':result['job_id'],'input_sha256':sha(input_path),'bundle_manifest_sha256':sha(manifest_path),'screen_mesh_sha256':sha(source),'worker_mesh_sha256':sha(worker_path),'nodes':len(source_mesh['nodes_m']),'cells':len(source_mesh['cells']), 'evidence_sha256':{k:sha(v) for k,v in items.items()},'script_sha256':sha(Path(__file__)),
      'limitations':['identity binding and count checks do not rerun or independently validate the screens','shared plane screen only bounds contact to shared hull, not necessarily exact shared face','floating AABB screen and geometric assumptions require review','no exact CAD, physical calibration, continuum convergence or production qualification']}
    with a.output.open('x') as f:json.dump(out,f,indent=2);f.write('\n')
    print(json.dumps(out,indent=2))
if __name__=='__main__':main()
