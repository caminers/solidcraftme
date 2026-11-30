#!/usr/bin/env python3
"""Cross-check each chord-bracket warped-face Bernstein coefficient."""
import argparse
from collections import defaultdict
import hashlib
import importlib.util
import json
from pathlib import Path

ROOT=Path(__file__).resolve().parents[1]
MESH=ROOT/'outputs/stage2-benchmarks/bracket-chord-expanded-trial-fixed-20261027/mesh.json'
INPUT=ROOT/'outputs/stage2-benchmarks/bracket-chord-shared-unresolved-20261027.json'
PRIOR=ROOT/'outputs/stage2-benchmarks/bracket-chord-warped-faces-20261027.json'
HELPER=ROOT/'scripts/audit-warped-hex-coefficients.py'

def sha(path):
    with path.open('rb') as f:return hashlib.file_digest(f,'sha256').hexdigest()

def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--output',type=Path,required=True);a=p.parse_args()
    if a.output.exists():raise ValueError('OUTPUT_EXISTS')
    prior=json.loads(PRIOR.read_bytes());pairs=json.loads(INPUT.read_bytes())
    if prior['mesh_sha256']!=sha(MESH) or prior['input_pairs_sha256']!=sha(INPUT) or prior['revisited']!=len(pairs):raise ValueError('PRIOR_IDENTITY')
    spec=importlib.util.spec_from_file_location('audit_coefficients',HELPER);helper=importlib.util.module_from_spec(spec);spec.loader.exec_module(helper)
    data=json.loads(MESH.read_bytes());nodes=data['nodes_m'];cells=data['cells'];ratios=[[float(x).as_integer_ratio() for x in node] for node in nodes];den=max(d for node in ratios for _,d in node);points=[tuple(n*(den//d) for n,d in node) for node in ratios]
    owners=defaultdict(list)
    for i,cell in enumerate(cells):
        for local in helper.base.FACES:
            face=tuple(cell[k] for k in local);owners[frozenset(face)].append((i,face))
    cells_checked=coefficients_checked=0;mismatches=[];signs=0
    for entry in pairs:
        i,j=entry['cells'];common=frozenset(entry['shared_nodes']);occ=owners[common]
        if len(occ)!=2 or {x[0] for x in occ}!={i,j}:raise ValueError('FACE_IDENTITY')
        ordered=occ[0][1];left=[points[k] for k in cells[i]];right=[points[k] for k in cells[j]];form=helper.old.surface([points[k] for k in ordered])
        if not form[-1]:raise ValueError('DEGENERATE_SURFACE')
        if helper.old.trial(left,right,[points[k] for k in ordered])!='opposite_interior_signs':raise ValueError('SIGN_MISMATCH')
        signs+=1
        for cell in (left,right):
            errors,_,_=helper.compare(cell,form);cells_checked+=1;coefficients_checked+=27
            if errors:mismatches.append({'pair':[i,j],'coefficients':errors})
    passed=not mismatches and signs==prior['counts']['opposite_interior_signs'] and cells_checked==2*len(pairs)
    report={'status':'passed' if passed else 'failed','pairs':len(pairs),'cells_compared':cells_checked,'coefficients_compared':coefficients_checked,'mismatches':mismatches[:20],
            'mesh_sha256':sha(MESH),'prior_sha256':sha(PRIOR),'input_pairs_sha256':sha(INPUT),'helper_sha256':sha(HELPER),'script_sha256':sha(Path(__file__)),
            'limitations':['two constructions share parsed mesh, face order and implicit surface equation','interior sign does not certify all shared boundary contacts or individual cell injectivity','no exact CAD or physical calibration']}
    with a.output.open('x') as f:json.dump(report,f,indent=2);f.write('\n')
    print(json.dumps({k:report[k] for k in ('status','pairs','cells_compared','coefficients_compared')},indent=2))
    if not passed:raise SystemExit(1)

if __name__=='__main__':main()
