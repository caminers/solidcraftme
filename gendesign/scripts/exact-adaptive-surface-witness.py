#!/usr/bin/env python3
"""Exact dyadic adaptive witness bounds on captured triangles and Hex8 quads."""
import contextlib,hashlib,io,json,math,runpy
from pathlib import Path
import numpy as np
from scipy.spatial import cKDTree
ROOT=Path(__file__).resolve().parents[1];OUT=ROOT/'outputs/stage2-benchmarks'
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
with contextlib.redirect_stdout(io.StringIO()):
    base=runpy.run_path(str(ROOT/'scripts/estimate-surface-patch-upper.py')); helper=runpy.run_path(str(ROOT/'scripts/check-all-shared-exact.py'))
tri=base['triangles'];quad=base['quads']
if len(tri)>100000 or len(quad)>20000:raise ValueError('surface cap')
coords,den=helper['integer_points'](np.concatenate([tri.reshape(-1,3),quad.reshape(-1,3)]).tolist());ti=[coords[3*i:3*i+3] for i in range(len(tri))];start=3*len(tri);qi=[coords[start+4*i:start+4*i+4] for i in range(len(quad))];scale=den*4096
def tw(p,i,j,n):return tuple((4096//n)*((n-i-j)*p[0][k]+i*p[1][k]+j*p[2][k]) for k in range(3))
def qw(p,i,j,n):return tuple((4096//(n*n))*((n-i)*(n-j)*p[0][k]+i*(n-j)*p[1][k]+i*j*p[2][k]+(n-i)*j*p[3][k]) for k in range(3))
assert tw([(0,0,0),(4,0,0),(0,4,0)],1,1,4)==(4096,4096,0)
assert qw([(0,0,0),(4,0,0),(4,4,0),(0,4,0)],2,2,4)==(8192,8192,0)
length=np.max(np.linalg.norm(tri[:,[1,2,0]]-tri[:,[0,1,2]],axis=2),axis=1);required=np.maximum(1,np.ceil(length/2).astype(int));steps=np.array([1<<(int(x)-1).bit_length() for x in required])
if steps.max()>64 or int(np.sum(steps.astype(np.int64)**2))>3_000_000:raise ValueError('triangle cap')
def tf(group,i,j,n):
    a=tri[group];return a[:,0]+(a[:,1]-a[:,0])*(i/n)+(a[:,2]-a[:,0])*(j/n)
def qf(i,j):
    u=i/4;v=j/4;return (1-u)*(1-v)*quad[:,0]+u*(1-v)*quad[:,1]+u*v*quad[:,2]+(1-u)*v*quad[:,3]
# Target grid points retain source-element and exact parameter provenance.
tcoords=[];te=[];tp=[]
for n in np.unique(steps):
    group=np.flatnonzero(steps==n)
    for i in range(n+1):
        for j in range(n+1-i):
            tcoords.append(tf(group,i,j,n));te.extend(group.tolist());tp.extend([(i,j,int(n))]*len(group))
target_t=np.concatenate(tcoords);target_q=np.concatenate([qf(i,j) for i in range(5) for j in range(5)]);qparams=[(i,j,4) for i in range(5) for j in range(5)]
if len(target_t)>5_000_000:raise ValueError('witness cap')
ttree=cKDTree(target_t);qtree=cKDTree(target_q)
def squared(a,b):return sum((a[k]-b[k])**2 for k in range(3))
def collect(best,source_controls,witness):return max(best,max(squared(p,witness) for p in source_controls))
def query(tree,centers,targets,checks):
    _,ids=tree.query(centers,workers=1)
    for row in range(min(2-checks,len(centers))):
        got=np.linalg.norm(centers[row]-targets[ids[row]]);brute=np.linalg.norm(targets-centers[row],axis=1).min()
        if abs(got-brute)>1e-9:raise ValueError('witness query mismatch')
        checks+=1
    return ids,checks
a=-1;b=-1;checks_a=0;checks_b=0;count_a=0
for n0 in np.unique(steps):
    n=int(n0);group=np.flatnonzero(steps==n)
    for i in range(n):
        for j in range(n-i):
            ps=[[(i,j),(i+1,j),(i,j+1)]]
            if i+j<n-1:ps.append([(i+1,j),(i+1,j+1),(i,j+1)])
            for corners in ps:
                centers=np.stack([tf(group,x,y,n) for x,y in corners],axis=1).mean(axis=1);ids,checks_a=query(qtree,centers,target_q,checks_a)
                for source_id,wid in zip(group,ids,strict=True):
                    pidx,element=divmod(int(wid),len(qi));u,v,m=qparams[pidx];w=qw(qi[element],u,v,m)
                    a=collect(a,[tw(ti[int(source_id)],x,y,n) for x,y in corners],w)
                count_a+=len(group)
for i in range(4):
    for j in range(4):
        corners=[(i,j),(i+1,j),(i+1,j+1),(i,j+1)];centers=np.stack([qf(x,y) for x,y in corners],axis=1).mean(axis=1);ids,checks_b=query(ttree,centers,target_t,checks_b)
        for source_id,wid in enumerate(ids):
            idx=int(wid);u,v,n=tp[idx];w=tw(ti[te[idx]],u,v,n)
            b=collect(b,[qw(qi[source_id],x,y,4) for x,y in corners],w)
def result(value,patches,witnesses,checks):
    r=math.isqrt(value);up=r if r*r==value else r+1
    return {'patches':patches,'witness_points':witnesses,'maximum_squared_numerator':str(value),'squared_denominator':str(scale*scale),'upward_distance_numerator':str(up),'distance_denominator':str(scale),'approximate_upward_mm':up/scale,'witness_query_bruteforce_checks':checks}
a=result(a,count_a,len(target_q),checks_a);b=result(b,len(quad)*16,len(target_t),checks_b)
prior=json.loads((OUT/'whole-surface-exact-subdivided-witness.json').read_bytes())
if a['approximate_upward_mm']>prior['capture_to_mesh']['approximate_upward_mm']+1e-8 or b['approximate_upward_mm']>prior['mesh_to_capture']['approximate_upward_mm']+1e-8:raise ValueError('bound regressed')
report={'source_sha256':sha(base['SOURCE']),'mesh_model_sha256':sha(base['mesh']['model']),'script_sha256':sha(Path(__file__)),'source_script_sha256':sha(ROOT/'scripts/estimate-surface-patch-upper.py'),'integer_helper_sha256':sha(ROOT/'scripts/check-all-shared-exact.py'),'prior_exact_receipt_sha256':sha(OUT/'whole-surface-exact-subdivided-witness.json'),'max_triangle_subdivisions':int(steps.max()),'capture_to_mesh':a,'mesh_to_capture':b,'exact_planar_interpolation_fixtures_passed':True,'qualification':'research_only_unqualified','limitations':['conditional exact bounds on parsed binary64 geometry and correct implementation','captured tessellation is not exact CAD','no acceptance tolerance, region identity, injectivity or physical calibration established']}
(OUT/'whole-surface-exact-adaptive-witness.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
