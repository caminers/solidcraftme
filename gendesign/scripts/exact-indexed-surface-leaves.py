#!/usr/bin/env python3
"""Priority refinement of exact dyadic surface witness upper bounds."""
import contextlib, gzip, hashlib, heapq, io, json, math, runpy
from pathlib import Path
import numpy as np
from scipy.spatial import cKDTree
from rtree import index as rtree_index
ROOT=Path(__file__).resolve().parents[1];OUT=ROOT/'outputs/stage2-benchmarks'
sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
with contextlib.redirect_stdout(io.StringIO()):
    base=runpy.run_path(str(ROOT/'scripts/estimate-surface-patch-upper.py'));helper=runpy.run_path(str(ROOT/'scripts/check-all-shared-exact.py'));dist=runpy.run_path(str(ROOT/'scripts/compare-whole-captured-surface.py'))
tri=base['triangles'];quad=base['quads']; coords,den=helper['integer_points'](np.concatenate([tri.reshape(-1,3),quad.reshape(-1,3)]).tolist())
ti=[coords[3*i:3*i+3] for i in range(len(tri))];offset=3*len(tri);qi=[coords[offset+4*i:offset+4*i+4] for i in range(len(quad))]
FACTOR=2**24;scale=den*FACTOR; TARGET=scale//2; MAX_SPLITS=100_000;MAX_N=4096;QN=8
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
facets=np.stack([quad[:,[0,1,2]],quad[:,[0,2,3]]],axis=1)
properties=rtree_index.Property();properties.dimension=3
def make_index(elements):return rtree_index.Index(((i,tuple(np.r_[p.min(axis=0),p.max(axis=0)]),None) for i,p in enumerate(elements)),properties=properties)
tindex=make_index(tri);qindex=make_index(quad)
def controls(kind,source,n,param):
    return [tw(ti[source],u,v,n) for u,v in param] if kind=='triangle' else [qw(qi[source],u,v,n) for u,v in param]
def children(kind,n,p):
    if kind=='triangle':
        a,b,c=p;A=tuple(2*x for x in a);B=tuple(2*x for x in b);C=tuple(2*x for x in c);ab=tuple(a[k]+b[k] for k in range(2));bc=tuple(b[k]+c[k] for k in range(2));ca=tuple(c[k]+a[k] for k in range(2))
        return [(A,ab,ca),(ab,B,bc),(ca,bc,C),(ab,bc,ca)]
    u,v=p[0];return [((2*u+i,2*v+j),(2*u+i+1,2*v+j),(2*u+i+1,2*v+j+1),(2*u+i,2*v+j+1)) for i in range(2) for j in range(2)]
def target_point(kind,w):
    element,i,j,n=w
    return qw(qi[element],i,j,n) if kind=='triangle' else tw(ti[element],i,j,n)
def refined(kind,witness,center):
    n=4096
    element,i,j,base_n=witness
    if kind=='triangle':
        u=i/base_n;v=j/base_n;p=quad[element]
        # Gauss-Newton is only a candidate selector; exact evaluation follows.
        for _ in range(5):
            a=p[0];e=p[1]-a;f=p[3]-a;g=p[2]-p[1]-p[3]+a
            delta=a+u*e+v*f+u*v*g-center;du=e+v*g;dv=f+u*g
            aa=float(du@du);bb=float(du@dv);cc=float(dv@dv);r=float(du@delta);s=float(dv@delta);det=aa*cc-bb*bb
            if not math.isfinite(det) or det<=1e-30:break
            u=min(1.,max(0.,u-(cc*r-bb*s)/det));v=min(1.,max(0.,v-(aa*s-bb*r)/det))
        return (element,round(u*n),round(v*n),n)
    p=tri[element];a=p[0];e=p[1]-a;f=p[2]-a;d=center-a
    aa=float(e@e);bb=float(e@f);cc=float(f@f);det=aa*cc-bb*bb
    if not math.isfinite(det) or det<=1e-30:return (element,i,j,base_n)
    r=float(e@d);s=float(f@d);u=max(0.,(cc*r-bb*s)/det);v=max(0.,(aa*s-bb*r)/det)
    if u+v>1.:u/=u+v;v=1.-u
    ui=round(u*n);vi=round(v*n)
    if ui+vi>n:vi=n-ui
    return (element,ui,vi,n)
def grid_witness(kind,index):
    if kind=='triangle':
        slot,element=divmod(index,len(qi));i,j,n=qparams[slot];return (element,i,j,n)
    i,j,n=tp[index];return (te[index],i,j,n)
def parameter_area2(poly):
    return abs(sum(poly[i][0]*poly[(i+1)%len(poly)][1]-poly[i][1]*poly[(i+1)%len(poly)][0] for i in range(len(poly))))
def run(kind,tree,count):
    heap=[];serial=0;fallbacks=0;indexed=0
    def add(source,n,param,parent=None):
        nonlocal serial,fallbacks,indexed
        points=controls(kind,source,n,param);center=np.asarray([sum(p[k] for p in points)/len(points)/scale for k in range(3)])
        radius,index=tree.query(center,workers=1);index=int(index);grid=grid_witness(kind,index); pad=max(1e-9,float(radius)*1e-10);bounds=tuple(np.r_[center-radius-pad,center+radius+pad]);ids=list((qindex if kind=='triangle' else tindex).intersection(bounds));candidates=[grid,refined(kind,grid,center)]
        if 0<len(ids)<=4096:
            try:
                if kind=='triangle':
                    d=dist['closest_distances'](center,facets[ids].reshape(-1,3,3)).reshape(-1,2).min(axis=1);chosen=(int(ids[int(np.argmin(d))]),1,1,2)
                else:
                    d=dist['closest_distances'](center,tri[ids]);chosen=(int(ids[int(np.argmin(d))]),0,0,1)
                candidates.append(refined(kind,chosen,center));indexed+=1
            except (ValueError,FloatingPointError):fallbacks+=1
        else:fallbacks+=1
        if parent is not None:candidates.append(parent)
        def bound(w):
            witness=target_point(kind,w);return max(sum((p[k]-witness[k])**2 for k in range(3)) for p in points)
        value,witness=min((bound(w),w) for w in candidates)
        heapq.heappush(heap,(-value,serial,source,n,param,witness));serial+=1
        return value
    for source in range(count):add(source,1,((0,0),(1,0),(0,1)) if kind=='triangle' else ((0,0),(1,0),(1,1),(0,1)))
    splits=0;reason='threshold_met'
    while -heap[0][0] > TARGET*TARGET:
        if splits>=MAX_SPLITS:reason='split_cap';break
        neg,_,source,n,param,witness=heapq.heappop(heap)
        if n>=MAX_N:
            heapq.heappush(heap,(neg,serial,source,n,param,witness));reason='depth_cap';break
        pieces=children(kind,n,param)
        if sum(parameter_area2(child) for child in pieces)!=4*parameter_area2(param):raise ValueError('dyadic parameter area not conserved')
        for child in pieces:
            if add(source,n*2,child,witness) > -neg:raise ValueError('child bound increased despite inherited witness')
        splits+=1
    if len(heap)!=count+3*splits:raise ValueError('leaf count mismatch')
    leaf_path=OUT/('indexed-surface-'+kind+'-leaves.jsonl.gz')
    with leaf_path.open('wb') as output:
        with gzip.GzipFile(fileobj=output,mode='wb',mtime=0) as compressed:
            for _,_,source,n,param,witness in heap:
                compressed.write((json.dumps([source,n,param,witness],separators=(',',':'))+'\n').encode())
    neg,_,source,n,param,witness=heap[0];value=-neg;up=math.isqrt(value);up+=up*up<value
    return {'approximate_upward_mm':up/scale,'upward_distance_numerator':str(up),'distance_denominator':str(scale),'maximum_squared_numerator':str(value),'squared_denominator':str(scale*scale),'leaf_patches':len(heap),'leaf_file':leaf_path.name,'leaf_file_sha256':sha(leaf_path),'splits':splits,'indexed_candidate_selections':indexed,'grid_fallbacks':fallbacks,'stop_reason':reason,'worst_patch':{'source_element':source,'denominator':n,'parameter_corners':param,'target_witness':{'element':witness[0],'u':witness[1],'v':witness[2],'denominator':witness[3]}}}
assert sum(abs((b[0]-a[0])*(c[1]-a[1])-(b[1]-a[1])*(c[0]-a[0])) for a,b,c in children('triangle',1,((0,0),(1,0),(0,1))))==4
assert len(children('quad',1,((0,0),(1,0),(1,1),(0,1))))==4
capture=run('triangle',qtree,len(ti));mesh=run('quad',ttree,len(qi));prior=json.loads((OUT/'whole-surface-exact-projected-witness.json').read_text())
for actual,key in [(capture,'capture_to_mesh'),(mesh,'mesh_to_capture')]:
    actual['previous_bound_mm']=prior[key]['approximate_upward_mm']
report={'source_sha256':sha(base['SOURCE']),'mesh_model_sha256':sha(base['mesh']['model']),'script_sha256':sha(Path(__file__)),'integer_helper_sha256':sha(ROOT/'scripts/check-all-shared-exact.py'),'previous_receipt_sha256':sha(OUT/'whole-surface-exact-projected-witness.json'),'target_threshold_mm':0.5,'max_splits_per_direction':MAX_SPLITS,'max_dyadic_subdivisions':MAX_N,'refined_witness_denominator':4096,'capture_to_mesh':capture,'mesh_to_capture':mesh,'qualification':'research_only_unqualified','limitations':['conditional on parser, coverage and exact patch/witness implementation','floating spatial search selects on-surface dyadic witnesses; not a certified nearest point','captured surface is a tessellation, not exact CAD','no accepted tolerance, region correspondence, global injectivity or physical calibration']}
(OUT/'whole-surface-exact-indexed-leaves.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
