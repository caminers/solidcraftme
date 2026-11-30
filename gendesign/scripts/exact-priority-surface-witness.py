#!/usr/bin/env python3
"""Priority refinement of exact dyadic surface witness upper bounds."""
import contextlib, hashlib, heapq, io, json, math, runpy
from pathlib import Path
import numpy as np
from scipy.spatial import cKDTree
ROOT=Path(__file__).resolve().parents[1];OUT=ROOT/'outputs/stage2-benchmarks'
sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
with contextlib.redirect_stdout(io.StringIO()):
    base=runpy.run_path(str(ROOT/'scripts/estimate-surface-patch-upper.py'));helper=runpy.run_path(str(ROOT/'scripts/check-all-shared-exact.py'))
tri=base['triangles'];quad=base['quads']; coords,den=helper['integer_points'](np.concatenate([tri.reshape(-1,3),quad.reshape(-1,3)]).tolist())
ti=[coords[3*i:3*i+3] for i in range(len(tri))];offset=3*len(tri);qi=[coords[offset+4*i:offset+4*i+4] for i in range(len(quad))]
FACTOR=2**24;scale=den*FACTOR; TARGET=scale//2; MAX_SPLITS=250_000;MAX_N=4096;QN=8
if den*FACTOR%2:raise ValueError('nonintegral threshold')
def tw(p,i,j,n):return tuple((FACTOR//n)*((n-i-j)*p[0][k]+i*p[1][k]+j*p[2][k]) for k in range(3))
def qw(p,i,j,n):return tuple((FACTOR//(n*n))*((n-i)*(n-j)*p[0][k]+i*(n-j)*p[1][k]+i*j*p[2][k]+(n-i)*j*p[3][k]) for k in range(3))
def tf(group,i,j,n):
    a=tri[group];return a[:,0]+(a[:,1]-a[:,0])*(i/n)+(a[:,2]-a[:,0])*(j/n)
def qf(i,j,n):
    u=i/n;v=j/n;return (1-u)*(1-v)*quad[:,0]+u*(1-v)*quad[:,1]+u*v*quad[:,2]+(1-u)*v*quad[:,3]
length=np.max(np.linalg.norm(tri[:,[1,2,0]]-tri[:,[0,1,2]],axis=2),axis=1);required=np.maximum(1,np.ceil(length/2).astype(int));steps=np.array([1<<(int(x)-1).bit_length() for x in required])
if len(tri)>100000 or len(quad)>20000 or steps.max()>64 or int(np.sum(steps.astype(np.int64)**2))>3_000_000:raise ValueError('surface cap')
tcoords=[];te=[];tp=[]
for n0 in np.unique(steps):
    n=int(n0);group=np.flatnonzero(steps==n)
    for i in range(n+1):
        for j in range(n+1-i):
            tcoords.append(tf(group,i,j,n));te.extend(group.tolist());tp.extend([(i,j,n)]*len(group))
target_t=np.concatenate(tcoords);target_q=np.concatenate([qf(i,j,QN) for i in range(QN+1) for j in range(QN+1)]);qparams=[(i,j,QN) for i in range(QN+1) for j in range(QN+1)]
if len(target_t)>5_000_000 or len(target_q)>2_000_000:raise ValueError('witness cap')
ttree=cKDTree(target_t);qtree=cKDTree(target_q)
def tri_witness(index):
    u,v,n=tp[index];return tw(ti[te[index]],u,v,n)
def quad_witness(index):
    pos,element=divmod(index,len(qi));u,v,n=qparams[pos];return qw(qi[element],u,v,n)
def controls(kind,source,n,param):
    return [tw(ti[source],u,v,n) for u,v in param] if kind=='triangle' else [qw(qi[source],u,v,n) for u,v in param]
def children(kind,n,p):
    if kind=='triangle':
        a,b,c=p;A=tuple(2*x for x in a);B=tuple(2*x for x in b);C=tuple(2*x for x in c);ab=tuple(a[k]+b[k] for k in range(2));bc=tuple(b[k]+c[k] for k in range(2));ca=tuple(c[k]+a[k] for k in range(2))
        return [(A,ab,ca),(ab,B,bc),(ca,bc,C),(ab,bc,ca)]
    u,v=p[0];return [((2*u+i,2*v+j),(2*u+i+1,2*v+j),(2*u+i+1,2*v+j+1),(2*u+i,2*v+j+1)) for i in range(2) for j in range(2)]
def run(kind,tree,witness,count):
    heap=[];serial=0
    def add(source,n,param):
        nonlocal serial
        points=controls(kind,source,n,param);center=[sum(p[k] for p in points)/len(points)/scale for k in range(3)]
        _,index=tree.query(center,workers=1);index=int(index);w=witness(index);bound=max(sum((p[k]-w[k])**2 for k in range(3)) for p in points)
        heapq.heappush(heap,(-bound,serial,source,n,param,index));serial+=1
    for source in range(count):add(source,1,((0,0),(1,0),(0,1)) if kind=='triangle' else ((0,0),(1,0),(1,1),(0,1)))
    splits=0;reason='threshold_met'
    while -heap[0][0] > TARGET*TARGET:
        if splits>=MAX_SPLITS:reason='split_cap';break
        neg,_,source,n,param,index=heapq.heappop(heap)
        if n>=MAX_N:
            heapq.heappush(heap,(neg,serial,source,n,param,index));reason='depth_cap';break
        for child in children(kind,n,param):add(source,n*2,child)
        splits+=1
    neg,_,source,n,param,index=heap[0];value=-neg;up=math.isqrt(value);up+=up*up<value
    return {'approximate_upward_mm':up/scale,'upward_distance_numerator':str(up),'distance_denominator':str(scale),'maximum_squared_numerator':str(value),'squared_denominator':str(scale*scale),'leaf_patches':len(heap),'splits':splits,'stop_reason':reason,'worst_patch':{'source_element':source,'denominator':n,'parameter_corners':param,'target_witness_index':index}}
# Verify subdivision covers the elementary unit square and triangle.
assert sum(abs((b[0]-a[0])*(c[1]-a[1])-(b[1]-a[1])*(c[0]-a[0])) for a,b,c in children('triangle',1,((0,0),(1,0),(0,1))))==4
assert len(children('quad',1,((0,0),(1,0),(1,1),(0,1))))==4
capture=run('triangle',qtree,quad_witness,len(ti));mesh=run('quad',ttree,tri_witness,len(qi));prior=json.loads((OUT/'whole-surface-exact-adaptive-witness.json').read_text())
for actual,key in [(capture,'capture_to_mesh'),(mesh,'mesh_to_capture')]:
    if actual['approximate_upward_mm']>prior[key]['approximate_upward_mm']+1e-8:raise ValueError('upper bound regressed')
report={'source_sha256':sha(base['SOURCE']),'mesh_model_sha256':sha(base['mesh']['model']),'script_sha256':sha(Path(__file__)),'integer_helper_sha256':sha(ROOT/'scripts/check-all-shared-exact.py'),'previous_receipt_sha256':sha(OUT/'whole-surface-exact-adaptive-witness.json'),'target_threshold_mm':0.5,'max_splits_per_direction':MAX_SPLITS,'max_dyadic_subdivisions':MAX_N,'quad_witness_subdivisions':QN,'triangle_witness_points':len(target_t),'quad_witness_points':len(target_q),'capture_to_mesh':capture,'mesh_to_capture':mesh,'qualification':'research_only_unqualified','limitations':['conditional on parser and exact patch/witness implementation','floating tree selects only an on-surface witness, not a certified closest point','captured surface is a tessellation, not exact CAD','no accepted tolerance, region correspondence, global injectivity or physical calibration']}
(OUT/'whole-surface-exact-priority-witness.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
