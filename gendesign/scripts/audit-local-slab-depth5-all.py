#!/usr/bin/env python3
"""Audit all depth-five certified shared-cell pairs with rational reconstruction."""
from collections import Counter,defaultdict
from fractions import Fraction as F
import hashlib,importlib.util,json,sys
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
CASE=ROOT/'outputs/stage2-benchmarks/native-six-uniform-overlap-case.json'
PRIOR=ROOT/'outputs/stage2-benchmarks/local-shared-hex-slabs-depth5.json'
SAMPLE=ROOT/'outputs/stage2-benchmarks/local-shared-hex-depth5-sample-audit.json'
SOURCE=ROOT/'scripts/audit-local-slab-sample-depth5.py'
spec=importlib.util.spec_from_file_location('sample',SOURCE);audit=importlib.util.module_from_spec(spec);spec.loader.exec_module(audit)
prior=audit.prior;base=prior.base;old=prior.old

def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def main():
    receipt=json.loads(PRIOR.read_bytes());sample=json.loads(SAMPLE.read_bytes())
    if receipt['mesh_case_sha256']!=sha(CASE) or sample['depth5_receipt_sha256']!=sha(PRIOR) or sample['script_sha256']!=sha(SOURCE) or not sample['passed']:raise ValueError('receipt identity mismatch')
    data=json.loads(CASE.read_bytes());nodes=data['mesh']['nodes_m'];cells=data['mesh']['cells']
    ratios=[[float(x).as_integer_ratio() for x in p] for p in nodes];den=max(d for p in ratios for _,d in p)
    integer=[tuple(n*(den//d) for n,d in p) for p in ratios];rational=[tuple(F.from_float(float(x)) for x in p) for p in nodes]
    owners=defaultdict(list)
    for i,cell in enumerate(cells):
        for fi,loc in enumerate(audit.FACES):
            face=tuple(cell[k] for k in loc);owners[frozenset(face)].append((i,fi,face))
    baseline=Counter();d3=Counter();d4=Counter();d5=Counter();checked=0;far_checked=0;unresolved=Counter();examples=[]
    for shared,occ in owners.items():
        if len(occ)!=2:continue
        (i,fa,ordered),(j,fb,other)=occ;a=[integer[k] for k in cells[i]];b=[integer[k] for k in cells[j]];sp=[integer[k] for k in sorted(shared)]
        if base.certify(a,b,sp):continue
        face=[integer[k] for k in ordered]
        if old.trial(a,b,face)=='opposite_interior_signs':baseline['previous_interior_certified']+=1;continue
        baseline['revisited']+=1
        if not prior.cyclic(list(ordered),list(other)):baseline['face_order_inconclusive']+=1;continue
        ok=False;reason=''
        for depth in (1,2):
            ok,reason=prior.certify(a,b,face,fa,fb,depth)
            if ok:baseline[f'certified_depth_{depth}']+=1;break
        if ok:continue
        baseline[reason]+=1;d3['revisited']+=1
        ok,reason=prior.certify(a,b,face,fa,fb,3)
        if ok:d3['certified_depth_3']+=1;continue
        d3[reason]+=1;d4['revisited']+=1
        ok,reason=prior.certify(a,b,face,fa,fb,4)
        if ok:d4['certified_depth_4']+=1;continue
        d4[reason]+=1;d5['revisited']+=1
        ok,reason=prior.certify(a,b,face,fa,fb,5)
        if not ok:d5[reason]+=1;continue
        d5['certified_depth_5']+=1;checked+=1
        if checked>980:raise ValueError('certificate cap')
        result=audit.check([rational[k] for k in cells[i]],[rational[k] for k in cells[j]],[rational[k] for k in ordered],fa,fb)
        far_checked+=result['far_checked']
        if result['near_signs'][0]*result['near_signs'][1]!=-1 or result['far_checked']!=1023 or result['unresolved']:
            unresolved['pairs']+=1;unresolved['far_comparisons']+=result['unresolved']
            if len(examples)<25:examples.append({'cells':[i,j],**result})
        if checked%100==0:print(f'audited {checked}/980',file=sys.stderr,flush=True)
    match=dict(baseline)==receipt['baseline_counts'] and dict(d3)==receipt['depth3_counts'] and dict(d4)==receipt['depth4_counts'] and dict(d5)==receipt['depth5_counts']
    passed=match and checked==980 and far_checked==980*1023 and not unresolved
    report={'mesh_case_sha256':sha(CASE),'depth5_receipt_sha256':sha(PRIOR),'sample_receipt_sha256':sha(SAMPLE),'sample_source_sha256':sha(SOURCE),'script_sha256':sha(Path(__file__)),
            'baseline_matches':match,'certified_pairs_checked':checked,'far_slab_comparisons':far_checked,'unresolved':dict(unresolved),'first_unresolved':examples,'passed':passed,
            'qualification':'research_only_unqualified','limitations':['independent arithmetic reconstruction shares the indexed mesh, face convention and implicit-surface definition','floating directions are candidate proposals, with exact rational final verification','does not test inconclusive pairs or individual injectivity, CAD correspondence, clearance or physical calibration']}
    (ROOT/'outputs/stage2-benchmarks/local-shared-hex-depth5-full-audit.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
    if not passed:raise SystemExit(1)
if __name__=='__main__':main()
