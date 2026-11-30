#!/usr/bin/env python3
"""Bounded research relaxation of interior nodes near a projected boundary."""
import contextlib,hashlib,io,itertools,json,math,runpy
from collections import Counter
from pathlib import Path
import numpy as np
import torch
from scipy.optimize import minimize
ROOT=Path(__file__).resolve().parents[1];OUT=ROOT/'outputs/stage2-benchmarks'
ORIGINAL=OUT/'native-six-nested2-refined-quadrature-case.json';BASE=OUT/'native-six-projected-blend-2x-half-case.json';PROBE=OUT/'blend-projection-half-probe.json'
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
with contextlib.redirect_stdout(io.StringIO()):
    quality=runpy.run_path(str(ROOT/'scripts/check-refined-hex-jacobians.py'))
    refine=runpy.run_path(str(ROOT/'scripts/refine_hex_uniform.py'))
original=json.loads(ORIGINAL.read_bytes());case=json.loads(BASE.read_bytes());probe=json.loads(PROBE.read_bytes())
if sha(BASE)!=probe['candidate_case_sha256'] or sha(ORIGINAL)!=probe['base_case_sha256'] or not probe['jacobian_trial_pass']:raise ValueError('identity')
cells=np.asarray(case['mesh']['cells'],dtype=np.int64);points=np.asarray(case['mesh']['nodes_m'],dtype=float)*1000
old=np.asarray(original['mesh']['nodes_m']);changed_nodes=np.any(old!=np.asarray(case['mesh']['nodes_m']),axis=1);affected=np.any(changed_nodes[cells],axis=1)
faces=Counter(tuple(sorted(cell[i] for i in f)) for cell in cells for f in refine['FACES'])
if any(v not in (1,2) for v in faces.values()):raise ValueError('nonmanifold')
exterior={n for f,count in faces.items() if count==1 for n in f}
movable=np.asarray(sorted(set(cells[affected].flatten())-exterior),dtype=np.int64)
if not len(movable):raise ValueError('no interior nodes')
localmask=np.any(np.isin(cells,movable),axis=1);local=cells[localmask]
index={int(n):i for i,n in enumerate(movable)}
lookup=np.asarray([[index.get(int(n),len(movable)) for n in row] for row in local])
fixed={x['node'] for x in case['constraints']}|{x['node'] for x in case['forces']}
if fixed&set(movable):raise ValueError('load/support moved')
torch.set_num_threads(1);dtype=torch.float64
base=torch.tensor(points[local],dtype=dtype);lookup_t=torch.tensor(lookup,dtype=torch.long)
signs=np.asarray(quality['SIGNS']);g=1/math.sqrt(3)
locations=list(itertools.product((-1.,1.),repeat=3))+list(itertools.product((-g,g),repeat=3))+[(0.,0.,0.)]
grads=[]
for r,s,t in locations:
    a,b,c=signs.T;grads.append(np.stack((a*(1+b*s)*(1+c*t)/8,b*(1+a*r)*(1+c*t)/8,c*(1+a*r)*(1+b*s)/8),axis=1))
grad=torch.tensor(np.asarray(grads),dtype=dtype)
def objective(x):
    delta=torch.tensor(x.reshape(-1,3),dtype=dtype,requires_grad=True)
    padded=torch.cat((delta,torch.zeros((1,3),dtype=dtype)),dim=0)
    p=base+padded[lookup_t];jac=torch.einsum('cpi,spj->scij',p-p[:,:1,:],grad)
    a,b,c=jac[:,:,:,0],jac[:,:,:,1],jac[:,:,:,2]
    det=(a*torch.linalg.cross(b,c,dim=2)).sum(dim=2)
    norm=torch.linalg.vector_norm(a,dim=2)*torch.linalg.vector_norm(b,dim=2)*torch.linalg.vector_norm(c,dim=2)
    scaled=det/norm
    loss=torch.relu(0.5-scaled).square().sum()+0.001*(delta/0.05).square().sum()
    loss.backward();return float(loss.detach()),delta.grad.detach().numpy().reshape(-1)
x0=np.zeros(len(movable)*3);initial,_=objective(x0)
result=minimize(objective,x0,jac=True,method='L-BFGS-B',bounds=[(-.05,.05)]*len(x0),options={'maxiter':80,'ftol':1e-12,'gtol':1e-7,'maxls':30})
if not np.isfinite(result.fun) or result.fun>initial:raise ValueError('optimizer objective worsened')
newnodes=[p.copy() for p in case['mesh']['nodes_m']]
for i,n in enumerate(movable):newnodes[n]=((points[n]+result.x.reshape(-1,3)[i])/1000).tolist()
if any(newnodes[n]!=case['mesh']['nodes_m'][n] for n in exterior):raise ValueError('exterior changed')
case['mesh']['nodes_m']=newnodes;output=OUT/'native-six-projected-relaxed-2x-case.json'
output.write_text(json.dumps(case,separators=(',',':'),allow_nan=False)+'\n')
qa=quality['inspect'](BASE);qb=quality['inspect'](output)
valid=all(v['nonpositive_elements']==0 and v['below_0_3_elements']==0 for v in qb['samples'].values()) and qb['elements_with_nonpositive_coefficient']==0
report={'base_case_sha256':sha(BASE),'original_case_sha256':sha(ORIGINAL),'candidate_case_sha256':sha(output),'script_sha256':sha(Path(__file__)),
        'torch_version':torch.__version__,'movable_interior_nodes':len(movable),'locally_evaluated_cells':len(local),'all_exterior_nodes_unchanged':True,
        'support_and_load_nodes_unchanged':True,'connectivity_unchanged':True,'max_node_movement_mm':float(np.linalg.norm(result.x.reshape(-1,3),axis=1).max()),
        'optimizer':{'success':bool(result.success),'status':int(result.status),'message':str(result.message),'iterations':int(result.nit),'initial_objective':initial,'final_objective':float(result.fun)},
        'baseline_quality':qa,'candidate_quality':qb,'jacobian_trial_pass':valid,'qualification':'research_only_unqualified',
        'limitations':['only bounded interior-node research relaxation','objective samples, not global certification','no independent volume nonintersection or solve',
                       'geometry remains tied to unqualified half-projection surface and material is synthetic']}
(OUT/'blend-interior-relaxation.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
