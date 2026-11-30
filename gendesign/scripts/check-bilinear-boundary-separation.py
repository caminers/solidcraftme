#!/usr/bin/env python3
"""Exact dyadic AABB subdivision for nonadjacent bilinear boundary quads."""
import contextlib,hashlib,io,json,runpy
from collections import Counter
from pathlib import Path
import numpy as np
from rtree import index
ROOT=Path(__file__).resolve().parents[1];OUT=ROOT/'outputs/stage2-benchmarks';CASE=OUT/'native-six-relaxed-load-count-2x-case.json'
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
with contextlib.redirect_stdout(io.StringIO()):
    ref=runpy.run_path(str(ROOT/'scripts/refine_hex_uniform.py'));helper=runpy.run_path(str(ROOT/'scripts/check-all-shared-exact.py'))
def add(a,b):return tuple(x+y for x,y in zip(a,b))
def mul(a,k):return tuple(x*k for x in a)
def split(q):
    a,b,c,d=q;aa,bb,cc,dd=[mul(x,4) for x in q];ab=mul(add(a,b),2);bc=mul(add(b,c),2);cd=mul(add(c,d),2);da=mul(add(d,a),2);mid=add(add(a,b),add(c,d))
    return [(aa,ab,mid,da),(ab,bb,bc,mid),(mid,bc,cc,cd),(da,mid,cd,dd)]
def separated(a,sa,b,sb):
    common=max(sa,sb);aa=[tuple(x<<(common-sa) for x in p) for p in a];bb=[tuple(x<<(common-sb) for x in p) for p in b]
    return any(max(p[j] for p in aa)<min(p[j] for p in bb) or max(p[j] for p in bb)<min(p[j] for p in aa) for j in range(3))
def resolve(a,b,max_tests=20_000):
    stack=[(a,0,b,0,0)];tests=0
    while stack:
        a,sa,b,sb,depth=stack.pop();tests+=1
        if tests>max_tests:return False,tests,'pair_budget'
        if separated(a,sa,b,sb):continue
        if depth>=12:return False,tests,'depth_limit'
        if depth%2==0:stack.extend((q,sa+2,b,sb,depth+1) for q in split(a))
        else:stack.extend((a,sa,q,sb+2,depth+1) for q in split(b))
    return True,tests,'separated'
# Tests exercise strict separation, crossings, and a gap requiring refinement.
square=((0,0,0),(4,0,0),(4,4,0),(0,4,0))
separate=((5,0,0),(9,0,0),(9,4,0),(5,4,0))
crossing=((2,-1,-1),(2,5,-1),(2,5,1),(2,-1,1))
near=((4,5,0),(5,4,0),(6,5,0),(5,6,0))
if not resolve(square,separate)[0] or resolve(square,crossing)[0] or not resolve(square,near)[0]:raise ValueError('bilinear fixture failed')
case=json.loads(CASE.read_bytes());points=np.asarray(case['mesh']['nodes_m']);cells=case['mesh']['cells']
if not np.isfinite(points).all():raise ValueError('nonfinite mesh')
inc=Counter(tuple(sorted(cell[i] for i in f)) for cell in cells for f in ref['FACES'])
if any(v not in (1,2) for v in inc.values()):raise ValueError('nonmanifold')
faces=[]
for cell in cells:
    for f in ref['FACES']:
        q=tuple(cell[i] for i in f)
        if inc[tuple(sorted(q))]==1:faces.append(q)
q=np.asarray(faces,dtype=np.int64);verts=points[q];lo=verts.min(axis=1);hi=verts.max(axis=1)
prop=index.Property();prop.dimension=3;tree=index.Index(((i,tuple(np.r_[lo[i],hi[i]]),None) for i in range(len(q))),properties=prop)
for i in np.linspace(0,len(q)-1,20,dtype=int):
    direct=set(np.flatnonzero(np.all(lo<=hi[i],axis=1)&np.all(hi>=lo[i],axis=1)).tolist())
    if direct!=set(tree.intersection(tuple(np.r_[lo[i],hi[i]]))):raise ValueError('index mismatch')
integer,den=helper['integer_points'](points.tolist());shared=nonshared=resolved=unresolved=tests=0;reasons=Counter();examples=[]
for i in range(len(q)):
    for j in tree.intersection(tuple(np.r_[lo[i],hi[i]])):
        if j<=i:continue
        if set(q[i])&set(q[j]):shared+=1;continue
        nonshared+=1
        if nonshared>1_000_000:raise ValueError('pair enumeration budget')
        answer,n,reason=resolve(tuple(integer[k] for k in q[i]),tuple(integer[k] for k in q[j]));tests+=n
        if tests>5_000_000:raise ValueError('subdivision budget')
        if answer:resolved+=1
        else:
            unresolved+=1;reasons[reason]+=1
            if len(examples)<25:examples.append({'face_indices':[i,int(j)],'reason':reason})
report={'case_sha256':sha(CASE),'script_sha256':sha(Path(__file__)),'integer_helper_sha256':sha(ROOT/'scripts/check-all-shared-exact.py'),
        'boundary_quads':len(q),'shared_node_pairs_skipped':shared,'nonshared_aabb_pairs':nonshared,'proven_separated_pairs':resolved,
        'unresolved_pairs':unresolved,'unresolved_reasons':dict(reasons),'subdivision_tests':tests,'max_depth':12,
        'direct_aabb_crosschecks':20,'fixtures_passed':True,'integer_grid_denominator_power_of_two':den.bit_length()-1,
        'first_unresolved':examples,'qualification':'research_only_unqualified',
        'limitations':['shared-node patch pairs and self-injectivity not checked','AABB subdivision can leave separated pairs unresolved',
        'exact arithmetic uses parsed binary64 coordinates, not exact CAD','no volume injectivity or physical calibration']}
(OUT/'relaxed-load-count-bilinear-boundary-separation.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
