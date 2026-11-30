#!/usr/bin/env python3
"""Priority refinement of exact dyadic surface witness upper bounds."""
import contextlib, gzip, hashlib, heapq, io, json, math, runpy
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
def refined(kind,index,center):
    n=4096
    if kind=='triangle':
        slot,element=divmod(index,len(qi));i,j,base_n=qparams[slot];u=i/base_n;v=j/base_n;p=quad[element]
        # Gauss-Newton is only a candidate selector; exact evaluation follows.
        for _ in range(5):
            a=p[0];e=p[1]-a;f=p[3]-a;g=p[2]-p[1]-p[3]+a
            delta=a+u*e+v*f+u*v*g-center;du=e+v*g;dv=f+u*g
            aa=float(du@du);bb=float(du@dv);cc=float(dv@dv);r=float(du@delta);s=float(dv@delta);det=aa*cc-bb*bb
            if not math.isfinite(det) or det<=1e-30:break
            u=min(1.,max(0.,u-(cc*r-bb*s)/det));v=min(1.,max(0.,v-(aa*s-bb*r)/det))
        return (element,round(u*n),round(v*n),n)
    element=te[index];i,j,base_n=tp[index];p=tri[element];a=p[0];e=p[1]-a;f=p[2]-a;d=center-a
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
def resume():
    prior_path=OUT/'whole-surface-exact-resumed2-leaves.json';prior=json.loads(prior_path.read_bytes()); audit_path=OUT/'resumed2-surface-leaf-coverage-audit.json';audit=json.loads(audit_path.read_bytes()); info=prior['capture_to_mesh'];leaf_path=OUT/info['leaf_file']
    if prior['source_sha256']!=sha(base['SOURCE']) or prior['mesh_model_sha256']!=sha(base['mesh']['model']) or sha(leaf_path)!=info['leaf_file_sha256'] or audit['trial_receipt_sha256']!=sha(prior_path) or not audit['capture_to_mesh']['complete_four_child_subdivision'] or not audit['capture_to_mesh']['exact_maximum_matches']:raise ValueError('prior audit or identity mismatch')
    heap=[];serial=0
    def bound(points,witness):
        w=target_point('triangle',witness);return max(sum((p[k]-w[k])**2 for k in range(3)) for p in points)
    with gzip.open(leaf_path,'rt',encoding='utf-8') as stream:
        for line in stream:
            source,n,param,witness=json.loads(line);param=tuple(tuple(p) for p in param);witness=tuple(witness);value=bound(controls('triangle',source,n,param),witness);heap.append((-value,serial,source,n,param,witness));serial+=1
    heapq.heapify(heap)
    if len(heap)!=info['leaf_patches'] or -heap[0][0]!=int(info['maximum_squared_numerator']) or scale*scale!=int(info['squared_denominator']):raise ValueError('prior leaf maxima mismatch')
    def add(source,n,param,parent):
        nonlocal serial
        points=controls('triangle',source,n,param);center=np.asarray([sum(p[k] for p in points)/len(points)/scale for k in range(3)])
        _,index=qtree.query(center,workers=1);index=int(index);options=[grid_witness('triangle',index),refined('triangle',index,center),parent]
        value,witness=min((bound(points,w),w) for w in options);heapq.heappush(heap,(-value,serial,source,n,param,witness));serial+=1;return value
    splits=0;reason='threshold_met'
    while -heap[0][0]>TARGET*TARGET:
        if splits>=250_000:reason='additional_split_cap';break
        neg,_,source,n,param,witness=heapq.heappop(heap)
        if n>=MAX_N:heapq.heappush(heap,(neg,serial,source,n,param,witness));reason='depth_cap';break
        for child in children('triangle',n,param):
            if add(source,n*2,child,witness)>-neg:raise ValueError('child bound increased')
        splits+=1
    if len(heap)!=info['leaf_patches']+3*splits:raise ValueError('leaf count mismatch')
    leaf_out=OUT/'resumed3-surface-triangle-leaves.jsonl.gz'
    with leaf_out.open('wb') as output:
        with gzip.GzipFile(fileobj=output,mode='wb',mtime=0) as compressed:
            for _,_,source,n,param,witness in heap:compressed.write((json.dumps([source,n,param,witness],separators=(',',':'))+'\n').encode())
    neg,_,source,n,param,witness=heap[0];value=-neg;up=math.isqrt(value);up+=up*up<value
    result={'approximate_upward_mm':up/scale,'upward_distance_numerator':str(up),'distance_denominator':str(scale),'maximum_squared_numerator':str(value),'squared_denominator':str(scale*scale),'leaf_patches':len(heap),'leaf_file':leaf_out.name,'leaf_file_sha256':sha(leaf_out),'additional_splits':splits,'stop_reason':reason,'worst_patch':{'source_element':source,'denominator':n,'parameter_corners':param,'target_witness':{'element':witness[0],'u':witness[1],'v':witness[2],'denominator':witness[3]}}}
    report={'source_sha256':sha(base['SOURCE']),'mesh_model_sha256':sha(base['mesh']['model']),'script_sha256':sha(Path(__file__)),'prior_receipt_sha256':sha(prior_path),'prior_audit_sha256':sha(audit_path),'target_threshold_mm':0.5,'additional_split_cap':250000,'capture_to_mesh':result,'qualification':'research_only_unqualified','limitations':['conditional on shared source reader, exact arithmetic and auditor correctness','captured tessellation is not exact CAD','no accepted tolerance, region identity, injectivity or physical calibration']}
    (OUT/'whole-surface-exact-resumed3-leaves.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
resume()
