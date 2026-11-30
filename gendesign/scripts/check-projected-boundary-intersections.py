#!/usr/bin/env python3
"""Exact-grid triangle-pair diagnostic around modified Hex8 boundary nodes."""
import contextlib,hashlib,io,os,json,runpy
from collections import Counter
from pathlib import Path
import numpy as np
from rtree import index
ROOT=Path(__file__).resolve().parents[1];OUT=ROOT/'outputs/stage2-benchmarks'
BASE=OUT/os.environ.get('INTERSECTION_BASE','native-six-nested2-refined-quadrature-case.json');CAND=OUT/os.environ.get('INTERSECTION_CAND','native-six-projected-blend-2x-half-case.json');PROBE=OUT/os.environ.get('INTERSECTION_PROBE','blend-projection-half-probe.json')
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
with contextlib.redirect_stdout(io.StringIO()):
    refine=runpy.run_path(str(ROOT/'scripts/refine_hex_uniform.py'))
    predicates=runpy.run_path(str(ROOT/'scripts/check-nonshared-exact.py'))
shared=predicates['helper'];intersect=predicates['intersect']
probe=json.loads(PROBE.read_bytes());base=json.loads(BASE.read_bytes());cand=json.loads(CAND.read_bytes())
if probe['base_case_sha256']!=sha(BASE) or probe['candidate_case_sha256']!=sha(CAND) or not probe['jacobian_trial_pass']:raise ValueError('case identity')
if base['mesh']['cells']!=cand['mesh']['cells']:raise ValueError('connectivity changed')
p0=np.asarray(base['mesh']['nodes_m']);p1=np.asarray(cand['mesh']['nodes_m']);cells=cand['mesh']['cells']
if p0.shape!=p1.shape or not np.isfinite(p1).all():raise ValueError('invalid nodes')
moved=set(np.flatnonzero(np.any(p0!=p1,axis=1)).tolist())
if not moved:raise ValueError('no changes')
faces=Counter(tuple(sorted(cell[i] for i in face)) for cell in cells for face in refine['FACES'])
if any(x not in (1,2) for x in faces.values()):raise ValueError('nonmanifold mesh incidence')
tris=[]
for cell in cells:
    for f in refine['FACES']:
        face=[cell[i] for i in f]
        if faces[tuple(sorted(face))]==1:tris.extend(([face[0],face[1],face[2]],[face[0],face[2],face[3]]))
t=np.asarray(tris,dtype=np.int64)
edges=Counter(tuple(sorted((int(tri[i]),int(tri[(i+1)%3])))) for tri in t for i in range(3))
if any(n!=2 for n in edges.values()):raise ValueError('open triangulated exterior')
changed=[i for i,tri in enumerate(t) if any(int(n) in moved for n in tri)]
all_mode=os.environ.get('INTERSECTION_ALL','0')=='1'
selected=range(len(t)) if all_mode else changed

def scan(points):
    coords=points[t];lower=coords.min(axis=1);upper=coords.max(axis=1)
    prop=index.Property();prop.dimension=3
    tree=index.Index(((i,tuple(np.r_[lower[i],upper[i]]),None) for i in range(len(t))),properties=prop)
    pairs=set()
    for i in selected:
        for j in tree.intersection(tuple(np.r_[lower[i],upper[i]])):
            if i!=j:pairs.add((min(i,j),max(i,j)))
            if len(pairs)>5_000_000:raise ValueError('pair enumeration limit')
    # Compare a fixed sample of spatial-index candidates with direct vectorized AABBs.
    check_indices=np.linspace(0,len(t)-1,min(20,len(t)),dtype=int) if all_mode else np.asarray(changed[:20])
    for i in check_indices:
        expected=set(np.flatnonzero(np.all(lower<=upper[i],axis=1)&np.all(upper>=lower[i],axis=1)).tolist())-{int(i)}
        actual=set(tree.intersection(tuple(np.r_[lower[i],upper[i]])))-{int(i)}
        if expected!=actual:raise ValueError('broad-phase mismatch')
    # Exact rational binary64 grid; broad phase retains all closed AABB overlaps.
    integer,den=shared.integer_points(points.tolist())
    counts={'aabb_pairs':len(pairs),'shared_vertex_pairs':0,'shared_edge_pairs':0,'duplicate_pairs':0,'nonshared_pairs':0,
            'shared_beyond_contact':0,'nonshared_intersections':0,'examples':[]}
    for i,j in sorted(pairs):
        a,b=t[i].tolist(),t[j].tolist();n=len(set(a)&set(b))
        key={0:'nonshared_pairs',1:'shared_vertex_pairs',2:'shared_edge_pairs',3:'duplicate_pairs'}[n];counts[key]+=1
        hit=shared.intersects(integer,a,b) if n else intersect([integer[k] for k in a],[integer[k] for k in b])
        if hit:
            counts['shared_beyond_contact' if n else 'nonshared_intersections']+=1
            if len(counts['examples'])<25:counts['examples'].append({'triangle_indices':[i,j],'shared_nodes':n})
    counts['integer_grid_denominator_power_of_two']=den.bit_length()-1
    counts['direct_aabb_crosscheck_triangles']=len(check_indices)
    return counts
# Known crossings and a shared edge with opposite-side coplanar triangles.
testpoints=[(0,0,0),(2,0,0),(0,2,0),(0,-2,0),(1,-1,-1),(1,1,1),(1,2,-1)]
if shared.intersects(testpoints,[0,1,2],[1,0,3]) or not intersect([testpoints[k] for k in (0,1,2)],[testpoints[k] for k in (4,5,6)]):raise ValueError('predicate fixture failed')
a=None if all_mode else scan(p0);b=scan(p1)
report={'base_case_sha256':sha(BASE),'candidate_case_sha256':sha(CAND),'projection_receipt_sha256':sha(PROBE),'script_sha256':sha(Path(__file__)),
        'nonshared_predicate_sha256':sha(ROOT/'scripts/check-nonshared-exact.py'),'shared_predicate_sha256':sha(ROOT/'scripts/check-all-shared-exact.py'),
        'moved_nodes':len(moved),'boundary_triangles':len(t),'changed_boundary_triangles':len(changed),'whole_boundary_evaluated':all_mode,'edge_incidence_all_two':True,
        'analytic_predicate_fixtures_passed':True,'baseline':a,'candidate':b,'qualification':'research_only_unqualified',
        'limitations':([] if all_mode else ['only pairs involving changed triangles examined'])+[ 'exterior quads triangulated; bilinear faces differ',
                       'no volume element overlap or near contact check','exact grid refers to parsed binary64, not exact CAD']}
(OUT/os.environ.get('INTERSECTION_OUTPUT','blend-projection-boundary-intersections.json')).write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
