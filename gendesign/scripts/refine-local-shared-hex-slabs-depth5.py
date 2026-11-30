#!/usr/bin/env python3
"""Reproduce depth-four shared-face checks and extend unresolved pairs."""
from collections import Counter,defaultdict
import hashlib,importlib.util,json
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
SOURCE=ROOT/'scripts/check-local-shared-hex-slabs.py'
D3SOURCE=ROOT/'scripts/refine-local-shared-hex-slabs-depth4.py'
CASE=ROOT/'outputs/stage2-benchmarks/native-six-uniform-overlap-case.json'
PRIOR=ROOT/'outputs/stage2-benchmarks/local-shared-hex-slabs-depth4.json'
spec=importlib.util.spec_from_file_location('slabs',SOURCE);mod=importlib.util.module_from_spec(spec);spec.loader.exec_module(mod)
base=mod.base;old=mod.old

def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def main():
    prior=json.loads(PRIOR.read_bytes())
    if prior['mesh_case_sha256']!=sha(CASE) or prior['script_sha256']!=sha(D3SOURCE) or prior['slab_source_sha256']!=sha(SOURCE):raise ValueError('prior identity mismatch')
    data=json.loads(CASE.read_bytes());nodes=data['mesh']['nodes_m'];cells=data['mesh']['cells']
    ratios=[[float(x).as_integer_ratio() for x in p] for p in nodes];den=max(d for p in ratios for _,d in p)
    points=[tuple(n*(den//d) for n,d in p) for p in ratios];owners=defaultdict(list)
    for i,cell in enumerate(cells):
        for fi,local in enumerate(base.FACES):
            face=tuple(cell[k] for k in local);owners[frozenset(face)].append((i,fi,face))
    baseline=Counter();d3=Counter();d4=Counter();d5=Counter();examples=[]
    for shared,occ in owners.items():
        if len(occ)!=2:continue
        (i,fa,ordered),(j,fb,other)=occ;a=[points[k] for k in cells[i]];b=[points[k] for k in cells[j]];sp=[points[k] for k in sorted(shared)]
        if base.certify(a,b,sp):continue
        face=[points[k] for k in ordered]
        if old.trial(a,b,face)=='opposite_interior_signs':baseline['previous_interior_certified']+=1;continue
        baseline['revisited']+=1
        if not mod.cyclic(list(ordered),list(other)):baseline['face_order_inconclusive']+=1;continue
        ok=False;reason=''
        for depth in (1,2):
            ok,reason=mod.certify(a,b,face,fa,fb,depth)
            if ok:baseline[f'certified_depth_{depth}']+=1;break
        if ok:continue
        baseline[reason]+=1;d3['revisited']+=1
        ok,reason=mod.certify(a,b,face,fa,fb,3)
        if ok:d3['certified_depth_3']+=1;continue
        d3[reason]+=1;d4['revisited']+=1
        if d4['revisited']>8874:raise ValueError('prior pair cap')
        ok,reason=mod.certify(a,b,face,fa,fb,4)
        if ok:d4['certified_depth_4']+=1;continue
        d4[reason]+=1;d5['revisited']+=1
        if d5['revisited']>7902:raise ValueError('pair cap')
        ok,reason=mod.certify(a,b,face,fa,fb,5)
        if ok:d5['certified_depth_5']+=1
        else:
            d5[reason]+=1
            if len(examples)<25:examples.append({'cells':[i,j],'reason':reason})
    if dict(baseline)!=prior['baseline_counts'] or dict(d3)!=prior['depth3_counts'] or dict(d4)!=prior['depth4_counts'] or d5['revisited']!=7902:raise ValueError('baseline reproduction failed')
    report={'mesh_case_sha256':sha(CASE),'prior_sha256':sha(PRIOR),'prior_source_sha256':sha(D3SOURCE),'slab_source_sha256':sha(SOURCE),'script_sha256':sha(Path(__file__)),
            'baseline_counts':dict(baseline),'depth3_counts':dict(d3),'depth4_counts':dict(d4),'depth5_counts':dict(d5),'first_inconclusive':examples,'max_depth':5,'qualification':'research_only_unqualified',
            'limitations':['same sufficient arithmetic and algorithms as earlier screens; not independent review','inconclusive is not proof of intersection','individual injectivity, CAD, near clearance and physical calibration remain open']}
    (ROOT/'outputs/stage2-benchmarks/local-shared-hex-slabs-depth5.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
if __name__=='__main__':main()
