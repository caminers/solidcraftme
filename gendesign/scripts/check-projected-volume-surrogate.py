#!/usr/bin/env python3
"""Check local tetrahedral surrogates around moved nodes, not true Hex8 volumes."""
import contextlib,hashlib,io,os,itertools,json,resource,runpy,sys
from collections import Counter,defaultdict
from pathlib import Path
import numpy as np
from rtree import index
from scipy.optimize import linprog
ROOT=Path(__file__).resolve().parents[1];OUT=ROOT/'outputs/stage2-benchmarks'
BASE=OUT/os.environ.get('INTERSECTION_BASE','native-six-nested2-refined-quadrature-case.json');CAND=OUT/os.environ.get('INTERSECTION_CAND','native-six-projected-blend-2x-half-case.json');PROBE=OUT/os.environ.get('INTERSECTION_PROBE','blend-projection-half-probe.json')
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
with contextlib.redirect_stdout(io.StringIO()):
    shared=runpy.run_path(str(ROOT/'scripts/check-all-shared-exact.py'))
    refine=runpy.run_path(str(ROOT/'scripts/refine_hex_uniform.py'))
sub,cross,dot=shared['exact'].sub,shared['exact'].cross,shared['exact'].dot
TETS=((0,1,2,6),(0,2,3,6),(0,3,7,6),(0,7,4,6),(0,4,5,6),(0,5,1,6))
EDGES=list(itertools.combinations(range(4),2));FACES=list(itertools.combinations(range(4),3))
def determinant(t):return dot(sub(t[1],t[0]),cross(sub(t[2],t[0]),sub(t[3],t[0])))
def interior_overlap(a,b):
    if not determinant(a) or not determinant(b):raise ValueError('degenerate tetrahedron')
    def axes():
        for t in (a,b):
            for i,j,k in FACES:
                yield cross(sub(t[j],t[i]),sub(t[k],t[i]))
        ea=[sub(a[j],a[i]) for i,j in EDGES];eb=[sub(b[j],b[i]) for i,j in EDGES]
        for x in ea:
            for y in eb:
                yield cross(x,y)
    for axis in axes():
        if not any(axis):continue
        pa=[dot(axis,p) for p in a];pb=[dot(axis,p) for p in b]
        if max(pa)<=min(pb) or max(pb)<=min(pa):return False
    return True

def lp_overlap(a,b):
    a=np.asarray(a,dtype=float);b=np.asarray(b,dtype=float)
    eq=np.zeros((5,9));eq[:3,:4]=a.T;eq[:3,4:8]=-b.T;eq[3,:4]=1;eq[4,4:8]=1
    rhs=np.array([0.,0.,0.,1.,1.]);ineq=np.zeros((8,9));ineq[:,:8]=-np.eye(8);ineq[:,8]=1
    objective=np.zeros(9);objective[8]=-1
    r=linprog(objective,A_ub=ineq,b_ub=np.zeros(8),A_eq=eq,b_eq=rhs,bounds=[(0,None)]*8+[(None,None)],method='highs')
    if r.status==2:return -1.0
    if not r.success:raise ValueError('linear program failed')
    return r.x[8]
# Identical tetrahedra overlap; translation by an edge length yields contact only.
unit=[(0,0,0),(2,0,0),(0,2,0),(0,0,2)];contact=[(x+2,y,z) for x,y,z in unit]
if not interior_overlap(unit,unit) or interior_overlap(unit,contact):raise ValueError('analytic fixtures failed')
rng=np.random.default_rng(20261026);tested=0;mismatch=0;ambiguous=0
while tested<80:
    a=[tuple(int(x) for x in p) for p in rng.integers(-4,5,(4,3))];b=[tuple(int(x) for x in p) for p in rng.integers(-4,5,(4,3))]
    if not determinant(a) or not determinant(b):continue
    margin=lp_overlap(a,b);exact=interior_overlap(a,b);tested+=1
    if abs(margin)<1e-8:ambiguous+=1
    elif exact!=(margin>0):mismatch+=1
if mismatch:raise ValueError('linear program cross-check mismatch')
probe=json.loads(PROBE.read_bytes());base=json.loads(BASE.read_bytes());cand=json.loads(CAND.read_bytes())
if probe['base_case_sha256']!=sha(BASE) or probe['candidate_case_sha256']!=sha(CAND) or not probe['jacobian_trial_pass']:raise ValueError('case identity')
if base['mesh']['cells']!=cand['mesh']['cells']:raise ValueError('connectivity changed')
cells=np.asarray(cand['mesh']['cells'],dtype=np.int64);p0=np.asarray(base['mesh']['nodes_m']);p1=np.asarray(cand['mesh']['nodes_m'])
if p0.shape!=p1.shape or not np.isfinite(p1).all():raise ValueError('bad coordinates')
moved=np.any(p0!=p1,axis=1);changed=np.flatnonzero(np.any(moved[cells],axis=1))
if len(changed)==0:raise ValueError('no affected cells')
all_mode=os.environ.get('INTERSECTION_ALL','0')=='1'
shard_count=int(os.environ.get('VOLUME_SHARDS','1'));shard_index=int(os.environ.get('VOLUME_SHARD','0'))
if shard_count not in (1,4) or not 0<=shard_index<shard_count or (shard_count>1 and not all_mode):raise ValueError('invalid shard')
selected=np.arange(shard_index,len(cells),shard_count) if all_mode else changed
if all_mode:resource.setrlimit(resource.RLIMIT_AS,(4*1024**3,4*1024**3))
# Verify the six-tet template covers the reference cube with unit total volume.
unitcube=[(0,0,0),(1,0,0),(1,1,0),(0,1,0),(0,0,1),(1,0,1),(1,1,1),(0,1,1)]
if sum(abs(determinant([unitcube[i] for i in t])) for t in TETS)!=6:raise ValueError('tet template invalid')
# Compare triangulation choices for every shared quadrilateral: diagonals can differ.
facetri=defaultdict(list)
for cell in cells:
    for face in refine['FACES']:
        quad=[int(cell[i]) for i in face];qset=set(quad)
        pieces=[]
        for tet in TETS:
            verts=[int(cell[i]) for i in tet]
            for f in FACES:
                tri=tuple(sorted(verts[i] for i in f))
                if set(tri)<=qset:pieces.append(tri)
        if len(pieces)!=2:raise ValueError('unexpected tet face decomposition')
        facetri[tuple(sorted(quad))].append(tuple(sorted(pieces)))
incompatible=sum(len(v)==2 and v[0]!=v[1] for v in facetri.values())
if any(len(v)>2 for v in facetri.values()):raise ValueError('nonmanifold element faces')

def scan(points):
    integer,den=shared['integer_points'](points.tolist());verts=points[cells];lo=verts.min(axis=1);hi=verts.max(axis=1)
    prop=index.Property();prop.dimension=3;tree=index.Index(((i,tuple(np.r_[lo[i],hi[i]]),None) for i in range(len(cells))),properties=prop)
    tet_ids=cells[:,np.asarray(TETS)];tet_points=points[tet_ids];tet_lo=tet_points.min(axis=2);tet_hi=tet_points.max(axis=2)
    tested_pairs=overlaps=internal=cell_pairs=0;examples=[];negative=zero=0
    selected_set=set(selected.tolist())
    for step,i in enumerate(selected):
        if all_mode and step%5000==0:print(f'shard {shard_index}: internal {step}/{len(selected)}',file=sys.stderr,flush=True)
        ts=[[integer[k] for k in ids] for ids in tet_ids[i]]
        dets=[determinant(t) for t in ts];negative+=sum(d<0 for d in dets);zero+=sum(d==0 for d in dets)
        if any(d==0 for d in dets):continue
        for a,b in itertools.combinations(ts,2):internal+=int(interior_overlap(a,b))
    for step,i in enumerate(selected):
        if all_mode and step%5000==0:print(f'shard {shard_index}: pairs {step}/{len(selected)}',file=sys.stderr,flush=True)
        i=int(i)
        for j in tree.intersection(tuple(np.r_[lo[i],hi[i]])):
            if i==j or ((all_mode or j in selected_set) and j<i):continue
            cell_pairs+=1
            if cell_pairs>5_000_000:raise ValueError('cell pair budget exceeded')
            possible=np.all(tet_hi[i,:,None,:]>tet_lo[j,None,:,:],axis=2)&np.all(tet_hi[j,None,:,:]>tet_lo[i,:,None,:],axis=2)
            for x,y in np.argwhere(possible):
                tested_pairs+=1
                if tested_pairs>50_000_000:raise ValueError('tetrahedron test budget exceeded')
                if interior_overlap([integer[k] for k in tet_ids[i,x]],[integer[k] for k in tet_ids[j,y]]):
                    overlaps+=1
                    if len(examples)<20:examples.append({'cells':[i,int(j)],'tetrahedra':[int(x),int(y)]})
    return {'cell_aabb_pairs':cell_pairs,'tetra_pairs_tested':tested_pairs,'positive_volume_cross_element_overlaps':overlaps,
            'positive_volume_within_element_overlaps':internal,'negative_oriented_evaluated_tetrahedra':negative,
            'zero_volume_evaluated_tetrahedra':zero,'examples':examples,'integer_grid_denominator_power_of_two':den.bit_length()-1}
report={'base_case_sha256':sha(BASE),'candidate_case_sha256':sha(CAND),'script_sha256':sha(Path(__file__)),
        'predicate_crosscheck':{'seed':20261026,'random_pairs':tested,'mismatches':mismatch,'near_zero_ambiguous':ambiguous,'analytic_fixtures_passed':True},
        'changed_cells':len(changed),'evaluated_cells':len(selected),'whole_mesh_evaluated':all_mode and shard_count==1,'shard_index':shard_index,'shard_count':shard_count,'shared_quad_diagonal_mismatches':incompatible,'baseline':None if all_mode else scan(p0),'candidate':scan(p1),
        'qualification':'research_only_unqualified','limitations':['six-tetra faceted surrogate differs from true trilinear Hex8 geometry']+([] if all_mode else ['only pairs involving changed cells and affected cell tetrahedra are tested'])+['positive volume intersection excludes contact and near contact',
          'integer exactness applies to parsed binary64; no CAD or material qualification']}
(OUT/os.environ.get('INTERSECTION_OUTPUT','blend-projection-volume-surrogate.json')).write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
