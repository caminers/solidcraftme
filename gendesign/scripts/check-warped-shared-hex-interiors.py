#!/usr/bin/env python3
"""Sufficient exact Bernstein sign test on cells sharing a warped bilinear face."""
from collections import Counter,defaultdict
import hashlib,importlib.util,itertools,json
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
SOURCE=ROOT/'scripts/check-shared-hex-hulls.py'
CASE=ROOT/'outputs/stage2-benchmarks/native-six-uniform-overlap-case.json'
PRIOR=ROOT/'outputs/stage2-benchmarks/shared-hex-hull-screen.json'
spec=importlib.util.spec_from_file_location('shared_hex',SOURCE);base=importlib.util.module_from_spec(spec);spec.loader.exec_module(base)
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def add(a,b):return tuple(x+y for x,y in zip(a,b))
def det(a,b,c):return base.dot(a,base.cross(b,c))
BITS=((0,0,0),(1,0,0),(1,1,0),(0,1,0),(0,0,1),(1,0,1),(1,1,1),(0,1,1))
def surface(face):
    a=face[0];b=base.sub(face[1],a);c=base.sub(face[3],a);d=add(base.sub(a,face[1]),base.sub(face[2],face[3]));return a,b,c,d,det(b,c,d)
def coefficients(cell,form):
    a,b,c,d,D=form
    alpha=[];beta=[];gamma=[]
    for p in cell:
        q=base.sub(p,a);alpha.append(det(q,c,d));beta.append(det(b,q,d));gamma.append(det(b,c,q))
    nums=[0]*27
    for i,bi in enumerate(BITS):
        for j,bj in enumerate(BITS):
            k=tuple(bi[z]+bj[z] for z in range(3));index=(k[0]*3+k[1])*3+k[2]
            nums[index]+=D*gamma[i]-alpha[i]*beta[j]
    # Direct midpoint evaluation: q is eight times the displacement from a.
    q=tuple(sum(p[k] for p in cell)-8*a[k] for k in range(3))
    midpoint_scaled=8*D*det(b,c,q)-det(q,c,d)*det(b,q,d)
    if sum(nums)!=midpoint_scaled:raise ValueError('midpoint identity failed')
    if all(v>=0 for v in nums) and any(v>0 for v in nums):return 1
    if all(v<=0 for v in nums) and any(v<0 for v in nums):return -1
    return 0

def trial(a,b,face):
    form=surface(face)
    if form[-1]==0:return 'degenerate_surface'
    s1=coefficients(a,form);s2=coefficients(b,form)
    return 'opposite_interior_signs' if s1*s2==-1 else 'inconclusive_coefficients'

def main():
    left=[(0,0,0),(10,0,0),(10,10,0),(0,10,0),(0,0,10),(10,0,10),(11,10,10),(0,10,10)]
    right=[(10,0,0),(20,0,0),(20,10,0),(10,10,0),(10,0,10),(20,0,10),(20,10,10),(11,10,10)]
    face=[left[i] for i in (1,2,6,5)]
    if trial(left,right,face)!='opposite_interior_signs' or trial(left,left,face)=='opposite_interior_signs':raise ValueError('warped fixture failed')
    prev=json.loads(PRIOR.read_bytes())
    if prev['mesh_case_sha256']!=sha(CASE) or prev['script_sha256']!=sha(SOURCE):raise ValueError('prior identity mismatch')
    data=json.loads(CASE.read_bytes());nodes=data['mesh']['nodes_m'];cells=data['mesh']['cells']
    ratios=[[float(x).as_integer_ratio() for x in p] for p in nodes];den=max(d for p in ratios for _,d in p)
    points=[tuple(n*(den//d) for n,d in p) for p in ratios]
    owners=defaultdict(list)
    for i,cell in enumerate(cells):
        for local in base.FACES:
            face=tuple(cell[k] for k in local);owners[frozenset(face)].append((i,face))
    counts=Counter();examples=[]
    for shared,occ in owners.items():
        if len(occ)>2:raise ValueError('nonmanifold face')
        if len(occ)!=2:continue
        (i,ordered),(j,_)=occ;ca=cells[i];cb=cells[j]
        if frozenset(ca)&frozenset(cb)!=shared:raise ValueError('unexpected shared nodes')
        a=[points[k] for k in ca];b=[points[k] for k in cb];shared_points=[points[k] for k in sorted(shared)]
        if base.certify(a,b,shared_points):counts['baseline_certified']+=1;continue
        counts['revisited']+=1
        if counts['revisited']>40156:raise ValueError('pair cap')
        result=trial(a,b,[points[k] for k in ordered]);counts[result]+=1
        if result!='opposite_interior_signs' and len(examples)<25:examples.append({'cells':[i,j],'reason':result})
    if counts['baseline_certified']!=prev['counts']['face_certified'] or counts['revisited']!=prev['counts']['face_inconclusive']:raise ValueError('baseline counts mismatch')
    report={'mesh_case_sha256':sha(CASE),'prior_screen_sha256':sha(PRIOR),'prior_screen_source_sha256':sha(SOURCE),'script_sha256':sha(Path(__file__)),
            'counts':dict(counts),'first_inconclusive':examples,'warped_adjacent_and_overlap_fixtures_passed':True,'midpoint_identity_checked_for_all_nondegenerate_pairs':True,
            'qualification':'research_only_unqualified','limitations':['Bernstein sign test is sufficient only; inconclusive is not a demonstrated intersection','only open interiors are separated, not all boundary contacts','shared face and Hex8 ordering assumed','no individual injectivity, CAD correspondence or physical calibration']}
    (ROOT/'outputs/stage2-benchmarks/warped-shared-hex-interiors.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
if __name__=='__main__':main()
