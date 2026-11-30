#!/usr/bin/env python3
"""Bounded exact Bernstein subdivision for warped shared-face Hex8 pairs."""
from collections import Counter,defaultdict
import hashlib,importlib.util,json
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
CASE=ROOT/'outputs/stage2-benchmarks/native-six-uniform-overlap-case.json'
PRIOR=ROOT/'outputs/stage2-benchmarks/warped-shared-hex-interiors.json'
SOURCE=ROOT/'scripts/check-warped-shared-hex-interiors.py'
spec=importlib.util.spec_from_file_location('warped',SOURCE);old=importlib.util.module_from_spec(spec);spec.loader.exec_module(old)
base=old.base
T=((2,0,0),(-1,4,-1),(0,0,2))
FACE_BOUND=((2,0),(2,1),(1,0),(0,1),(1,1),(0,0))
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def idx(i,j,k):return 9*i+3*j+k
def sample_coefficients(cell,form):
    a,b,c,d,D=form
    samples=[]
    for u in range(3):
        for v in range(3):
            for w in range(3):
                weights=((2,0),(1,1),(0,2))
                q=tuple(sum(weights[u][t[0]]*weights[v][t[1]]*weights[w][t[2]]*p[k] for t,p in zip(old.BITS,cell))-8*a[k] for k in range(3))
                samples.append(8*D*old.det(b,c,q)-old.det(q,c,d)*old.det(b,q,d))
    grid=samples
    for axis in range(3):
        out=[0]*27
        for i in range(3):
            for j in range(3):
                for k in range(3):
                    coord=[i,j,k]; row=coord[axis];value=0
                    for t in range(3):
                        coord[axis]=t;value+=T[row][t]*grid[idx(*coord)]
                    out[idx(i,j,k)]=value
        grid=out
    return grid,samples[13]
def split_axis(grid,axis):
    out=[[0]*27 for _ in range(2)]
    for i in range(3):
        for j in range(3):
            coords=[0,0,0];others=[a for a in range(3) if a!=axis];coords[others[0]]=i;coords[others[1]]=j
            line=[]
            for k in range(3):coords[axis]=k;line.append(grid[idx(*coords)])
            a,b,c=line;left=(4*a,2*(a+b),a+2*b+c);right=(a+2*b+c,2*(b+c),4*c)
            for k in range(3):
                coords[axis]=k;out[0][idx(*coords)]=left[k];out[1][idx(*coords)]=right[k]
    return out
def children(grid):
    parts=[(grid,(0,0,0))]
    for axis in range(3):
        next_parts=[]
        for values,offset in parts:
            for side,part in enumerate(split_axis(values,axis)):
                q=list(offset);q[axis]=side;next_parts.append((part,tuple(q)))
        parts=next_parts
    return parts
def sign_screen(grid,midpoint,bound,depth_limit=2):
    sign=1 if midpoint>0 else -1 if midpoint<0 else 0
    if not sign:return False,0
    stack=[(grid,0,(0,0,0))];splits=0;axis,side=bound
    while stack:
        values,depth,offset=stack.pop();size=1<<depth;valid=True
        for i in range(3):
            for j in range(3):
                for k in range(3):
                    coord=(i,j,k);on_face=(offset[axis]==(0 if side==0 else size-1) and coord[axis]==(0 if side==0 else 2))
                    value=sign*values[idx(i,j,k)]
                    if (on_face and value!=0) or (not on_face and value<=0):valid=False;break
                if not valid:break
            if not valid:break
        if valid:continue
        if depth>=depth_limit:return False,splits
        splits+=1
        for part,bits in children(values):stack.append((part,depth+1,tuple(offset[k]*2+bits[k] for k in range(3))))
    return True,splits
def main():
    left=[(0,0,0),(10,0,0),(10,10,0),(0,10,0),(0,0,10),(10,0,10),(11,10,10),(0,10,10)]
    right=[(10,0,0),(20,0,0),(20,10,0),(10,10,0),(10,0,10),(20,0,10),(20,10,10),(11,10,10)]
    form=old.surface([left[i] for i in (1,2,6,5)])
    a,ma=sample_coefficients(left,form);b,mb=sample_coefficients(right,form)
    if not sign_screen(a,ma,(0,1))[0] or not sign_screen(b,mb,(0,0))[0] or ma*mb>=0:raise ValueError('warped adjacent fixture failed')
    if not sign_screen(a,ma,(0,1))[0] or ma*ma<0:raise ValueError('same-side fixture failed')
    prior=json.loads(PRIOR.read_bytes())
    if prior['mesh_case_sha256']!=sha(CASE) or prior['script_sha256']!=sha(SOURCE):raise ValueError('prior identity mismatch')
    data=json.loads(CASE.read_bytes());nodes=data['mesh']['nodes_m'];cells=data['mesh']['cells']
    ratios=[[float(x).as_integer_ratio() for x in p] for p in nodes];den=max(d for p in ratios for _,d in p)
    points=[tuple(n*(den//d) for n,d in p) for p in ratios]
    owners=defaultdict(list)
    for i,cell in enumerate(cells):
        for fi,local in enumerate(base.FACES):
            face=tuple(cell[k] for k in local);owners[frozenset(face)].append((i,fi,face))
    counts=Counter();examples=[];splits=0
    for shared,occ in owners.items():
        if len(occ)!=2:continue
        (i,fa,ordered),(j,fb,_)=occ;a=[points[k] for k in cells[i]];b=[points[k] for k in cells[j]];sp=[points[k] for k in sorted(shared)]
        if base.certify(a,b,sp):continue
        form=old.surface([points[k] for k in ordered]);prior_result=old.trial(a,b,[points[k] for k in ordered])
        if prior_result=='opposite_interior_signs':counts['previous_interior_certified']+=1;continue
        counts['revisited']+=1
        if counts['revisited']>10964:raise ValueError('pair limit')
        if form[-1]==0:counts['degenerate_surface']+=1;continue
        ca,ma=sample_coefficients(a,form);cb,mb=sample_coefficients(b,form)
        def initial_sign(c):return 1 if all(x>=0 for x in c) and any(x>0 for x in c) else -1 if all(x<=0 for x in c) and any(x<0 for x in c) else 0
        if initial_sign(ca)!=old.coefficients(a,form) or initial_sign(cb)!=old.coefficients(b,form):raise ValueError('independent coefficient sign mismatch')
        if ma*mb>=0:
            reason='zero_midpoint' if ma==0 or mb==0 else 'same_midpoint_sign'
            counts[reason]+=1
            if len(examples)<25:examples.append({'cells':[i,j],'reason':reason})
            continue
        oka,na=sign_screen(ca,ma,FACE_BOUND[fa]);okb,nb=sign_screen(cb,mb,FACE_BOUND[fb]);splits+=na+nb
        if oka and okb:counts['subdivision_certified']+=1
        else:
            counts['subdivision_inconclusive']+=1
            if len(examples)<25:examples.append({'cells':[i,j],'reason':'subdivision_inconclusive'})
    if counts['previous_interior_certified']!=prior['counts']['opposite_interior_signs'] or counts['revisited']!=prior['counts']['inconclusive_coefficients']:raise ValueError('baseline counts mismatch')
    report={'mesh_case_sha256':sha(CASE),'prior_sha256':sha(PRIOR),'prior_source_sha256':sha(SOURCE),'script_sha256':sha(Path(__file__)),'counts':dict(counts),'subdivision_splits':splits,'max_depth':2,'first_inconclusive':examples,'fixtures_passed':True,'coefficient_signs_crosschecked':True,'qualification':'research_only_unqualified','limitations':['sufficient exact subdivision; inconclusive is not proof of intersection','same parsed mesh and indexed Hex8 face convention','does not prove CAD correspondence or global injectivity or physical calibration']}
    (ROOT/'outputs/stage2-benchmarks/warped-shared-hex-subdivision.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
if __name__=='__main__':main()
