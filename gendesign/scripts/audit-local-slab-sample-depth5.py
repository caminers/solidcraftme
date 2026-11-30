#!/usr/bin/env python3
"""Independent rational spot audit of three depth-five shared-cell certificates."""
from collections import defaultdict
from fractions import Fraction as F
import hashlib,importlib.util,itertools,json
from pathlib import Path
import numpy as np
ROOT=Path(__file__).resolve().parents[1]
CASE=ROOT/'outputs/stage2-benchmarks/native-six-uniform-overlap-case.json'
PRIOR=ROOT/'outputs/stage2-benchmarks/local-shared-hex-slabs-depth5.json'
SOURCE=ROOT/'scripts/check-local-shared-hex-slabs.py'
spec=importlib.util.spec_from_file_location('prior_slabs',SOURCE);prior=importlib.util.module_from_spec(spec);spec.loader.exec_module(prior)
BITS=((0,0,0),(1,0,0),(1,1,0),(0,1,0),(0,0,1),(1,0,1),(1,1,1),(0,1,1));LOOK={v:i for i,v in enumerate(BITS)}
FACES=((0,1,2,3),(4,5,6,7),(0,1,5,4),(1,2,6,5),(2,3,7,6),(3,0,4,7));BOUND=((2,0),(2,1),(1,0),(0,1),(1,1),(0,0))
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def sub(a,b):return tuple(x-y for x,y in zip(a,b))
def det(a,b,c):return a[0]*(b[1]*c[2]-b[2]*c[1])-a[1]*(b[0]*c[2]-b[2]*c[0])+a[2]*(b[0]*c[1]-b[1]*c[0])
def blend(a,b,t):return tuple((1-t)*x+t*y for x,y in zip(a,b))
def slabs(cell,axis):
    out=[]
    for k in range(32):
        slab=[]
        for bits in BITS:
            x=list(bits);x[axis]=0;y=list(bits);y[axis]=1
            slab.append(blend(cell[LOOK[tuple(x)]],cell[LOOK[tuple(y)]],F(k+bits[axis],32)))
        out.append(slab)
    return out

def midpoint_sign_coefficients(cell,face,bound):
    a,b,c,d=face;v=sub(b,a);w=sub(d,a);t=tuple(a[k]-b[k]+c[k]-d[k] for k in range(3));D=det(v,w,t)
    if not D:return 0
    grid={}
    for i,j,k in itertools.product(range(3),repeat=3):
        u,vv,z=F(i,2),F(j,2),F(k,2)
        p=tuple(sum(point[axis]*(u if bits[0] else 1-u)*(vv if bits[1] else 1-vv)*(z if bits[2] else 1-z) for bits,point in zip(BITS,cell)) for axis in range(3))
        q=sub(p,a);grid[(i,j,k)]=D*det(v,w,q)-det(q,w,t)*det(v,q,t)
    mid=grid[(1,1,1)];sgn=1 if mid>0 else -1 if mid<0 else 0
    if not sgn:return 0
    for axis in range(3):
        out={}
        for i,j,k in itertools.product(range(3),repeat=3):
            point=[i,j,k];row=point[axis];point[axis]=0;x=grid[tuple(point)];point[axis]=1;y=grid[tuple(point)];point[axis]=2;z=grid[tuple(point)]
            out[(i,j,k)]=(x,2*y-(x+z)/2,z)[row]
        grid=out
    axis,side=bound
    for key,value in grid.items():
        on_face=key[axis]==(0 if side==0 else 2)
        if (on_face and value!=0) or (not on_face and sgn*value<=0):return 0
    return sgn

def strict_hull(a,b):
    for axis in range(3):
        if max(p[axis] for p in a)<min(p[axis] for p in b) or max(p[axis] for p in b)<min(p[axis] for p in a):return True
    fa=np.asarray([[float(x) for x in p] for p in a]);fb=np.asarray([[float(x) for x in p] for p in b]);candidates=[fa.mean(axis=0)-fb.mean(axis=0)]
    for q in (fa,fb):
        for face in FACES:
            for i,j,k in itertools.combinations(face,3):candidates.append(np.cross(q[j]-q[i],q[k]-q[i]))
    for n in candidates:
        if not np.isfinite(n).all() or not np.any(n):continue
        pa=fa@n;pb=fb@n
        if not(max(pa)<min(pb) or max(pb)<min(pa)):continue
        exact=tuple(F.from_float(float(x)) for x in n)
        da=[sum(x*y for x,y in zip(exact,p)) for p in a];db=[sum(x*y for x,y in zip(exact,p)) for p in b]
        if max(da)<min(db) or max(db)<min(da):return True
    return False

def check(a,b,face,fa,fb):
    axis_a,side_a=BOUND[fa];axis_b,side_b=BOUND[fb];aa=slabs(a,axis_a);bb=slabs(b,axis_b)
    ia=0 if side_a==0 else 31;ib=0 if side_b==0 else 31
    sa=midpoint_sign_coefficients(aa[ia],face,BOUND[fa]);sb=midpoint_sign_coefficients(bb[ib],face,BOUND[fb])
    if sa*sb!=-1:return {'near_signs':[sa,sb],'far_checked':0,'unresolved':1}
    checked=unresolved=0
    for i,x in enumerate(aa):
        for j,y in enumerate(bb):
            if i==ia and j==ib:continue
            checked+=1
            if not strict_hull(x,y):unresolved+=1
    return {'near_signs':[sa,sb],'far_checked':checked,'unresolved':unresolved}

def main():
    left=[(0,0,0),(1000,0,0),(1000,1000,0),(0,1000,0),(0,0,1000),(1000,0,1000),(1001,1000,1000),(0,1000,1000)]
    right=[(1000,0,0),(2000,0,0),(2000,1000,0),(1000,1000,0),(1000,0,1000),(2000,0,1000),(2000,1000,1000),(1001,1000,1000)]
    left=[tuple(map(F,p)) for p in left];right=[tuple(map(F,p)) for p in right];face=[left[k] for k in (1,2,6,5)]
    if check(left,right,face,3,5)['unresolved'] or not check(left,left,face,3,3)['unresolved']:raise ValueError('adjacent or overlapping fixture failed')
    receipt=json.loads(PRIOR.read_bytes())
    if receipt['mesh_case_sha256']!=sha(CASE) or receipt['slab_source_sha256']!=sha(SOURCE):raise ValueError('identity mismatch')
    data=json.loads(CASE.read_bytes());nodes=data['mesh']['nodes_m'];cells=data['mesh']['cells']
    ratios=[[float(x).as_integer_ratio() for x in p] for p in nodes];den=max(d for p in ratios for _,d in p)
    integer=[tuple(n*(den//d) for n,d in p) for p in ratios];rational=[tuple(F.from_float(float(x)) for x in p) for p in nodes]
    owners=defaultdict(list)
    for i,cell in enumerate(cells):
        for fi,loc in enumerate(FACES):
            face=tuple(cell[k] for k in loc);owners[frozenset(face)].append((i,fi,face))
    selected=[]
    for shared,occ in owners.items():
        if len(occ)!=2:continue
        (i,fa,ordered),(j,fb,other)=occ;a=[integer[k] for k in cells[i]];b=[integer[k] for k in cells[j]];sp=[integer[k] for k in sorted(shared)]
        if prior.base.certify(a,b,sp):continue
        face=[integer[k] for k in ordered]
        if prior.old.trial(a,b,face)=='opposite_interior_signs' or not prior.cyclic(list(ordered),list(other)):continue
        if any(prior.certify(a,b,face,fa,fb,d)[0] for d in (1,2,3,4)):continue
        if not prior.certify(a,b,face,fa,fb,5)[0]:continue
        outcome=check([rational[k] for k in cells[i]],[rational[k] for k in cells[j]],[rational[k] for k in ordered],fa,fb)
        selected.append({'cells':[i,j],**outcome})
        if len(selected)==3:break
    passed=len(selected)==3 and all(x['far_checked']==1023 and x['unresolved']==0 and x['near_signs'][0]*x['near_signs'][1]==-1 for x in selected)
    report={'mesh_case_sha256':sha(CASE),'depth5_receipt_sha256':sha(PRIOR),'prior_slab_source_sha256':sha(SOURCE),'script_sha256':sha(Path(__file__)),'sample_selection':'first three certified at depth five in indexed face enumeration order','pairs':selected,'adjacent_and_overlap_fixtures_passed':True,'passed':passed,'limitations':['only three of 980 depth-five certificates sampled','same mesh, Hex8 face convention and implicit-surface definition as original','floating directions are proposals; final hull inequalities are exact rationals','no individual injectivity, CAD correspondence or physical calibration']}
    (ROOT/'outputs/stage2-benchmarks/local-shared-hex-depth5-sample-audit.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
    if not passed:raise SystemExit(1)
if __name__=='__main__':main()
