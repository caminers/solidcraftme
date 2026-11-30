#!/usr/bin/env python3
"""Bounded exact local-slab separation around a shared bilinear Hex8 face."""
from collections import Counter,defaultdict
import hashlib,importlib.util,json
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
CASE=ROOT/'outputs/stage2-benchmarks/native-six-uniform-overlap-case.json'
PRIOR=ROOT/'outputs/stage2-benchmarks/warped-shared-hex-interiors.json'
REFINE=ROOT/'scripts/refine-warped-hex-interiors.py'
HULL=ROOT/'scripts/check-nonshared-hex-hulls.py'
def module(name,path):
    spec=importlib.util.spec_from_file_location(name,path);obj=importlib.util.module_from_spec(spec);spec.loader.exec_module(obj);return obj
ref=module('refine',REFINE);hull=module('hull',HULL);old=ref.old;base=old.base
BITS=old.BITS
LOOKUP={b:i for i,b in enumerate(BITS)}
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def split(cell,axis):
    lo=[];hi=[]
    for bits in BITS:
        p=list(bits);p[axis]=0;q=list(bits);q[axis]=1
        a=cell[LOOKUP[tuple(p)]];b=cell[LOOKUP[tuple(q)]]
        mid=tuple(x+y for x,y in zip(a,b))
        lo.append(tuple(2*x for x in a) if bits[axis]==0 else mid)
        hi.append(mid if bits[axis]==0 else tuple(2*x for x in b))
    return lo,hi

def slabs(cell,axis,depth):
    result=[cell]
    for _ in range(depth):result=[child for slab in result for child in split(slab,axis)]
    return result

def cyclic(a,b):
    return any(tuple(b)==tuple(a[k:]+a[:k]) or tuple(b)==tuple(list(reversed(a))[k:]+list(reversed(a))[:k]) for k in range(4))

def certify(a,b,face,fa,fb,depth):
    ax,sidea=ref.FACE_BOUND[fa];bx,sideb=ref.FACE_BOUND[fb];aslabs=slabs(a,ax,depth);bslabs=slabs(b,bx,depth)
    ai=0 if sidea==0 else len(aslabs)-1;bi=0 if sideb==0 else len(bslabs)-1
    scaled_face=[tuple(x*(1<<depth) for x in p) for p in face];form=old.surface(scaled_face)
    if form[-1]==0:return False,'degenerate_surface'
    ca,ma=ref.sample_coefficients(aslabs[ai],form);cb,mb=ref.sample_coefficients(bslabs[bi],form)
    if ma*mb>=0:return False,'near_same_or_zero_sign'
    oka,_=ref.sign_screen(ca,ma,ref.FACE_BOUND[fa],depth_limit=0);okb,_=ref.sign_screen(cb,mb,ref.FACE_BOUND[fb],depth_limit=0)
    if not oka or not okb:return False,'near_coefficients_inconclusive'
    for i,x in enumerate(aslabs):
        for j,y in enumerate(bslabs):
            if i==ai and j==bi:continue
            if not hull.separated(x,y):return False,'other_slab_hulls_inconclusive'
    return True,'certified'

def main():
    a=[(0,0,0),(10,0,0),(10,10,0),(0,10,0),(0,0,10),(10,0,10),(11,10,10),(0,10,10)]
    b=[(10,0,0),(20,0,0),(20,10,0),(10,10,0),(10,0,10),(20,0,10),(20,10,10),(11,10,10)]
    face=[a[k] for k in (1,2,6,5)]
    if not certify(a,b,face,3,5,1)[0] or certify(a,a,face,3,3,1)[0]:raise ValueError('slab fixtures failed')
    prev=json.loads(PRIOR.read_bytes());
    if prev['mesh_case_sha256']!=sha(CASE) or prev['script_sha256']!=sha(ROOT/'scripts/check-warped-shared-hex-interiors.py'):raise ValueError('prior identity mismatch')
    data=json.loads(CASE.read_bytes());nodes=data['mesh']['nodes_m'];cells=data['mesh']['cells']
    ratios=[[float(x).as_integer_ratio() for x in p] for p in nodes];den=max(d for p in ratios for _,d in p)
    points=[tuple(n*(den//d) for n,d in p) for p in ratios]
    owners=defaultdict(list)
    for i,cell in enumerate(cells):
        for fi,local in enumerate(base.FACES):
            face=tuple(cell[k] for k in local);owners[frozenset(face)].append((i,fi,face))
    counts=Counter();examples=[]
    for shared,occ in owners.items():
        if len(occ)!=2:continue
        (i,fa,ordered),(j,fb,other)=occ;a=[points[k] for k in cells[i]];b=[points[k] for k in cells[j]];sp=[points[k] for k in sorted(shared)]
        if base.certify(a,b,sp):continue
        face=[points[k] for k in ordered]
        if old.trial(a,b,face)=='opposite_interior_signs':counts['previous_interior_certified']+=1;continue
        counts['revisited']+=1
        if counts['revisited']>10964:raise ValueError('pair cap')
        if not cyclic(list(ordered),list(other)):
            counts['face_order_inconclusive']+=1;continue
        ok=False;reason=''
        for depth in (1,2):
            ok,reason=certify(a,b,face,fa,fb,depth)
            if ok:counts[f'certified_depth_{depth}']+=1;break
        if not ok:
            counts[reason]+=1
            if len(examples)<25:examples.append({'cells':[i,j],'reason':reason})
    if counts['revisited']!=prev['counts']['inconclusive_coefficients'] or counts['previous_interior_certified']!=prev['counts']['opposite_interior_signs']:raise ValueError('prior count mismatch')
    report={'mesh_case_sha256':sha(CASE),'prior_sha256':sha(PRIOR),'refinement_source_sha256':sha(REFINE),'hull_source_sha256':sha(HULL),'script_sha256':sha(Path(__file__)),
            'counts':dict(counts),'first_inconclusive':examples,'max_depth':2,'fixtures_passed':True,'qualification':'research_only_unqualified',
            'limitations':['sufficient bounded screen; inconclusive is not proof of intersection','depends on exact Bernstein/hull implementations and indexed face cycles','individual cell injectivity, CAD fidelity, near clearance and calibration remain open']}
    (ROOT/'outputs/stage2-benchmarks/local-shared-hex-slabs.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
if __name__=='__main__':main()
