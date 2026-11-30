#!/usr/bin/env python3
"""Evaluate exact bilinear-surface signs for unresolved shared bracket faces."""
import argparse
from collections import Counter,defaultdict
import hashlib
import importlib.util
import json
from pathlib import Path

ROOT=Path(__file__).resolve().parents[1]
MESH=ROOT/'outputs/stage2-benchmarks/bracket-chord-expanded-trial-fixed-20261027/mesh.json'
PRIOR=ROOT/'outputs/stage2-benchmarks/bracket-chord-shared-hulls-20261027.json'
UNRESOLVED=ROOT/'outputs/stage2-benchmarks/bracket-chord-shared-unresolved-20261027.json'
HELPER=ROOT/'scripts/check-warped-shared-hex-interiors.py'

def sha(path):
    with path.open('rb') as f:return hashlib.file_digest(f,'sha256').hexdigest()

def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--output',type=Path,required=True);p.add_argument('--unresolved',type=Path,required=True);a=p.parse_args()
    if a.output.exists() or a.unresolved.exists():raise ValueError('OUTPUT_EXISTS')
    prior=json.loads(PRIOR.read_bytes());todo=json.loads(UNRESOLVED.read_bytes())
    if prior['mesh_sha256']!=sha(MESH) or prior['unresolved_sha256']!=sha(UNRESOLVED) or prior['inconclusive_count']!=len(todo):raise ValueError('PRIOR_IDENTITY')
    if any(x['kind']!='face' for x in todo):raise ValueError('UNSUPPORTED_CONTACT_KIND')
    spec=importlib.util.spec_from_file_location('warped_helper',HELPER);helper=importlib.util.module_from_spec(spec);spec.loader.exec_module(helper)
    left=[(0,0,0),(10,0,0),(10,10,0),(0,10,0),(0,0,10),(10,0,10),(11,10,10),(0,10,10)]
    right=[(10,0,0),(20,0,0),(20,10,0),(10,10,0),(10,0,10),(20,0,10),(20,10,10),(11,10,10)];face=[left[i] for i in (1,2,6,5)]
    if helper.trial(left,right,face)!='opposite_interior_signs' or helper.trial(left,left,face)=='opposite_interior_signs':raise ValueError('CONTROL_FAILED')
    data=json.loads(MESH.read_bytes());nodes=data['nodes_m'];cells=data['cells'];ratios=[[float(x).as_integer_ratio() for x in q] for q in nodes];den=max(d for q in ratios for _,d in q)
    points=[tuple(n*(den//d) for n,d in q) for q in ratios];owners=defaultdict(list)
    for i,cell in enumerate(cells):
        for local in helper.base.FACES:
            face=tuple(cell[k] for k in local);owners[frozenset(face)].append((i,face))
    counts=Counter();remaining=[]
    for entry in todo:
        i,j=entry['cells'];common=frozenset(entry['shared_nodes']);occ=owners[common]
        if len(occ)!=2 or {x[0] for x in occ}!={i,j} or frozenset(cells[i])&frozenset(cells[j])!=common:raise ValueError('FACE_IDENTITY')
        ordered=occ[0][1];result=helper.trial([points[k] for k in cells[i]],[points[k] for k in cells[j]],[points[k] for k in ordered]);counts[result]+=1
        if result!='opposite_interior_signs':remaining.append({**entry,'reason':result})
    a.unresolved.write_text(json.dumps(remaining,separators=(',',':'))+'\n')
    report={'status':'completed_nonadmitting_screen','revisited':len(todo),'counts':dict(counts),'inconclusive_count':len(remaining),'remaining_sha256':sha(a.unresolved),
            'mesh_sha256':sha(MESH),'prior_sha256':sha(PRIOR),'input_pairs_sha256':sha(UNRESOLVED),'helper_sha256':sha(HELPER),'script_sha256':sha(Path(__file__)),
            'qualification':'research_only_unqualified','limitations':['strict opposite interior signs are sufficient only and do not establish all boundary-only contacts','inconclusive is not proof of intersection','shared implementation requires independent audit','no CAD or physical qualification']}
    with a.output.open('x') as f:json.dump(report,f,indent=2);f.write('\n')
    print(json.dumps({k:report[k] for k in ('status','revisited','counts','inconclusive_count')},indent=2))

if __name__=='__main__':main()
