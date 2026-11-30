#!/usr/bin/env python3
"""Research trial: relax load-face interior nodes and recompute uniform load."""
import contextlib,hashlib,io,itertools,json,math,os,runpy,subprocess,tempfile,zipfile,xml.etree.ElementTree as ET
from collections import Counter
from pathlib import Path
import numpy as np
import torch
from scipy.optimize import minimize
ROOT=Path(__file__).resolve().parents[1];OUT=ROOT/'outputs/stage2-benchmarks'
BASE=OUT/'native-six-projected-blend-2x-half-case.json';PROBE=OUT/'blend-projection-half-probe.json';COARSE=OUT/'native-six-uniform-overlap-case.json'
SOURCE=OUT/'host-tight-welded.3mf';TRANSFER=ROOT/'target/release/examples/planar_overlap_probe'
MODE=os.environ.get('LOAD_RELAX_MODE','shortfall')
if MODE not in ('shortfall','count'):raise ValueError('unsupported objective')
MAXITER=int(os.environ.get('LOAD_RELAX_MAXITER','80'))
if MAXITER not in (80,400):raise ValueError('unsupported iteration limit')
if MAXITER==400 and MODE!='count':raise ValueError('unsupported trial combination')
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
with contextlib.redirect_stdout(io.StringIO()):
    native=runpy.run_path(str(ROOT/'scripts/inspect-native-six-boundary.py'))
    quality=runpy.run_path(str(ROOT/'scripts/check-refined-hex-jacobians.py'))
    refine=runpy.run_path(str(ROOT/'scripts/refine_hex_uniform.py'))
case=json.loads(BASE.read_bytes());probe=json.loads(PROBE.read_bytes());coarse=json.loads(COARSE.read_bytes())
if sha(BASE)!=probe['candidate_case_sha256'] or not probe['jacobian_trial_pass']:raise ValueError('identity or quality')
labels=sorted(native['elements']);base_cells=coarse['mesh']['cells'];_,refined,grids=refine['refine'](coarse['mesh']['nodes_m'],base_cells,2)
if refined!=case['mesh']['cells']:raise ValueError('connectivity differs from subdivision')
cells=np.asarray(refined,dtype=np.int64);points=np.asarray(case['mesh']['nodes_m'],dtype=float)*1000
loadfaces=[];loadnodes=set();othernodes=set()
for e,grid in zip(labels,grids,strict=True):
    conn=native['elements'][e]
    for side,face in enumerate(native['v'].faces,1):
        ids=[conn[i] for i in face]
        if native['inc'][tuple(sorted(ids))]!=1:continue
        child=refine['face_children'](grid,side-1,2);tags=[t[2] for t in native['face_tags'].get((e,side),[]) if t[0]==1]
        if tags==['F2:side:a']:
            loadfaces.extend(child);loadnodes.update(n for f in child for n in f)
        else:othernodes.update(n for f in child for n in f)
fixed={c['node'] for c in case['constraints']}
load_interior=(loadnodes-othernodes)-fixed
if not load_interior or not loadfaces:raise ValueError('missing load face')
g=1/math.sqrt(3);locs=list(itertools.product((-1.,1.),repeat=3))+list(itertools.product((-g,g),repeat=3))+[(0.,0.,0.)]
min_j=np.empty(len(cells))
for start in range(0,len(cells),4096):
    p=points[cells[start:start+4096]];min_j[start:start+len(p)]=np.min(np.stack([quality['jacobians'](p,x)[1] for x in locs]),axis=0)
bad=min_j<.5;badnodes=set(cells[bad].flatten());eligible_load=load_interior&badnodes
# Interior nodes near bad load faces; exclude every exterior node and support.
focus=np.any(np.isin(cells,list(eligible_load)),axis=1)
interior=(set(cells[focus].flatten())-(loadnodes|othernodes))-fixed
movable=np.asarray(sorted(eligible_load|interior),dtype=np.int64)
if not eligible_load or not len(movable):raise ValueError('no candidate nodes')
localmask=np.any(np.isin(cells,movable),axis=1);local=cells[localmask]
lookupmap={int(n):i for i,n in enumerate(movable)};lookup=np.asarray([[lookupmap.get(int(n),len(movable)) for n in row] for row in local])
torch.set_num_threads(1);dtype=torch.float64;base=torch.tensor(points[local],dtype=dtype);lookup_t=torch.tensor(lookup,dtype=torch.long)
signs=np.asarray(quality['SIGNS']);grads=[]
for r,s,t in locs:
    a,b,c=signs.T;grads.append(np.stack((a*(1+b*s)*(1+c*t)/8,b*(1+a*r)*(1+c*t)/8,c*(1+a*r)*(1+b*s)/8),axis=1))
grad=torch.tensor(np.asarray(grads),dtype=dtype)
def objective(x):
    delta=torch.tensor(x.reshape(-1,3),dtype=dtype,requires_grad=True);pad=torch.cat((delta,torch.zeros((1,3),dtype=dtype)),dim=0)
    p=base+pad[lookup_t];jac=torch.einsum('cpi,spj->scij',p-p[:,:1,:],grad)
    a,b,c=jac[:,:,:,0],jac[:,:,:,1],jac[:,:,:,2];det=(a*torch.linalg.cross(b,c,dim=2)).sum(dim=2)
    scale=torch.linalg.vector_norm(a,dim=2)*torch.linalg.vector_norm(b,dim=2)*torch.linalg.vector_norm(c,dim=2)
    scaled=det/scale
    if MODE=='count':
        worst=scaled.min(dim=0).values
        loss=torch.sigmoid((.5-worst)/.015).sum()+1000*torch.relu(.3-scaled).square().sum()+.005*(delta/.05).square().sum()
    else:
        loss=torch.relu(.5-scaled).square().sum()+.001*(delta/.05).square().sum()
    loss.backward()
    return float(loss.detach()),delta.grad.detach().numpy().reshape(-1)
bounds=[(0,0) if int(n) in eligible_load and axis==2 else (-.05,.05) for n in movable for axis in range(3)]
x0=np.zeros(len(movable)*3);initial,_=objective(x0)
res=minimize(objective,x0,jac=True,method='L-BFGS-B',bounds=bounds,options={'maxiter':MAXITER,'ftol':1e-12,'gtol':1e-7,'maxls':30})
if not np.isfinite(res.fun) or res.fun>initial:raise ValueError('objective worsened')
oldnodes=case['mesh']['nodes_m'];newnodes=[p.copy() for p in oldnodes];delta=res.x.reshape(-1,3)
for i,n in enumerate(movable):newnodes[n]=((points[n]+delta[i])/1000).tolist()
if any(newnodes[n]!=oldnodes[n] for n in othernodes|fixed) or any(newnodes[n][2]!=oldnodes[n][2] for n in eligible_load):raise ValueError('protected boundary moved')
case['mesh']['nodes_m']=newnodes
with zipfile.ZipFile(SOURCE) as z:root=ET.fromstring(z.read('3D/3dmodel.model'))
obj=next(o for o in root.iter() if o.tag.endswith('object') and o.get('id')=='2')
vertices=[[float(v.get(k))/1000 for k in ('x','y','z')] for v in obj.iter() if v.tag.endswith('vertex')]
attr='{https://github.com/bherbruck/solidcraft/formats/3mf-face-tags/2026/10}face'
triangles=[[vertices[int(t.get(k))] for k in ('v1','v2','v3')] for t in obj.iter() if t.tag.endswith('triangle') and t.get(attr)=='1']
request={'mesh':case['mesh'],'load':{'faces':loadfaces,'source_triangles_m':triangles,'plane_origin_m':[0,0,0],
    'plane_u':[1,0,0],'plane_v':[0,1,0],'plane_tolerance_m':1e-9,'resultant_n':[0,-10,0],'moment_origin_m':[0,0,0]}}
with tempfile.TemporaryDirectory(prefix='gendesign-load-relax-') as td:
    path=Path(td)/'request.json';path.write_text(json.dumps(request,separators=(',',':'),allow_nan=False));request_hash=sha(path)
    run=subprocess.run([str(TRANSFER),str(path)],check=True,capture_output=True,text=True,timeout=300)
    load=json.loads(run.stdout)
source_moment=load['source_moment_nm'][2];actual_moment=load['transferred_moment_nm'][2]
force_err=abs(load['transferred_force_n'][1]+10)/10;moment_err=abs(actual_moment-source_moment)/abs(source_moment)
analytic=json.loads((OUT/'analytic-load-face-comparison.json').read_bytes())['analytic_moment_nm'][2]
analytic_err=abs(actual_moment-analytic)/abs(analytic)
case['forces']=load['forces'];output=OUT/('native-six-relaxed-load-count-400-2x-case.json' if MAXITER==400 else ('native-six-relaxed-load-count-2x-case.json' if MODE=='count' else 'native-six-relaxed-load-2x-case.json'));output.write_text(json.dumps(case,separators=(',',':'),allow_nan=False)+'\n')
qb=quality['inspect'](BASE);qc=quality['inspect'](output)
valid=all(v['nonpositive_elements']==0 and v['below_0_3_elements']==0 for v in qc['samples'].values()) and qc['elements_with_nonpositive_coefficient']==0
report={'base_case_sha256':sha(BASE),'candidate_case_sha256':sha(output),'script_sha256':sha(Path(__file__)),'transfer_executable_sha256':sha(TRANSFER),'transfer_request_sha256':request_hash,
 'eligible_load_nodes':len(eligible_load),'movable_interior_nodes':len(interior),'local_cells':len(local),'load_faces':len(loadfaces),'support_and_nonload_boundary_fixed':True,'load_z_fixed':True,
 'objective_mode':MODE,'iteration_limit':MAXITER,'optimizer':{'success':bool(res.success),'status':int(res.status),'message':str(res.message),'iterations':int(res.nit),'initial_objective':initial,'final_objective':float(res.fun)},
 'max_node_movement_mm':float(np.linalg.norm(delta,axis=1).max()),'baseline_quality':qb,'candidate_quality':qc,'jacobian_trial_pass':valid,
 'force_relative_error':force_err,'source_moment_relative_error':moment_err,'analytic_moment_relative_error':analytic_err,'load_gate_pass':force_err<=1e-6 and moment_err<=1e-6 and analytic_err<=1e-6,
 'qualification':'research_only_unqualified','limitations':['same Rust overlap algorithm, no independent nodal verification',
  'floating point quality samples and face selection unqualified','experimental geometry, synthetic material, no physical validation']}
(OUT/('relaxed-load-count-400-probe.json' if MAXITER==400 else ('relaxed-load-count-probe.json' if MODE=='count' else 'relaxed-load-mesh-probe.json'))).write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
