#!/usr/bin/env python3
"""Exact rational 4x surface patch/witness distance bounds; research only."""
import contextlib,hashlib,io,json,math,runpy
from pathlib import Path
import numpy as np
from scipy.spatial import cKDTree
ROOT=Path(__file__).resolve().parents[1];OUT=ROOT/'outputs/stage2-benchmarks'
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
with contextlib.redirect_stdout(io.StringIO()):
    base=runpy.run_path(str(ROOT/'scripts/estimate-surface-patch-upper.py'))
    helper=runpy.run_path(str(ROOT/'scripts/check-all-shared-exact.py'))
tris=base['triangles'];quads=base['quads'];n=4
if len(tris)>100_000 or len(quads)>20_000:raise ValueError('surface cap')
points,den=helper['integer_points'](np.concatenate([tris.reshape(-1,3),quads.reshape(-1,3)]).tolist())
t=[points[i*3:i*3+3] for i in range(len(tris))];pos=len(tris)*3;q=[points[pos+i*4:pos+i*4+4] for i in range(len(quads))];scale=den*16
def tw(p,i,j):return tuple(4*((4-i-j)*p[0][k]+i*p[1][k]+j*p[2][k]) for k in range(3))
def qw(p,i,j):return tuple((4-i)*(4-j)*p[0][k]+i*(4-j)*p[1][k]+i*j*p[2][k]+(4-i)*j*p[3][k] for k in range(3))
assert tw([(0,0,0),(4,0,0),(0,4,0)],1,1)==(16,16,0)
assert qw([(0,0,0),(4,0,0),(4,4,0),(0,4,0)],2,2)==(32,32,0)
target_tri_params=[(i,j) for i in range(5) for j in range(5-i)]
target_quad_params=[(i,j) for i in range(5) for j in range(5)]
def tfloat(i,j):return tris[:,0]+(tris[:,1]-tris[:,0])*(i/4)+(tris[:,2]-tris[:,0])*(j/4)
def qfloat(i,j):
    u=i/4;v=j/4
    return (1-u)*(1-v)*quads[:,0]+u*(1-v)*quads[:,1]+u*v*quads[:,2]+(1-u)*v*quads[:,3]
target_tri=np.concatenate([tfloat(i,j) for i,j in target_tri_params]); target_quad=np.concatenate([qfloat(i,j) for i,j in target_quad_params])
tree_tri=cKDTree(target_tri);tree_quad=cKDTree(target_quad)
def scan(patches,orig,params,tree,target_float,target_orig,target_params,source_weight,target_weight):
    best=-1;where=None;checks=0; total=0
    for indices,block in zip(params,patches,strict=True):
        centers=block.mean(axis=1);_,ids=tree.query(centers,workers=1)
        for row,(source,witness_index) in enumerate(zip(orig,ids,strict=True)):
            group,element=divmod(int(witness_index),len(target_orig));wi,wj=target_params[group];w=target_weight(target_orig[element],wi,wj)
            for i,j in indices:
                p=source_weight(source,i,j);dist=sum((p[k]-w[k])**2 for k in range(3))
                if dist>best:best=dist;where={'source_element':row,'source_parameters':indices,'witness_element':element,'witness_parameters':[wi,wj]}
        if checks<4:
            for row in range(min(4-checks,len(centers))):
                d=np.linalg.norm(centers[row]-target_float[ids[row]]);brute=np.linalg.norm(target_float-centers[row],axis=1).min()
                if abs(d-brute)>1e-9:raise ValueError('witness lookup')
                checks+=1
        total+=len(block)
    root=math.isqrt(best);up=root if root*root==best else root+1
    return {'patches':total,'witness_points':len(target_float),'maximum_squared_numerator':str(best),'squared_denominator':str(scale*scale),'upward_distance_numerator':str(up),'distance_denominator':str(scale),'approximate_upward_mm':float(up/scale),'worst':where,'witness_query_bruteforce_checks':checks}
tparams=[]
for i in range(4):
    for j in range(4-i):
        tparams.append([(i,j),(i+1,j),(i,j+1)])
        if i+j<3:tparams.append([(i+1,j),(i+1,j+1),(i,j+1)])
qparams=[[(i,j),(i+1,j),(i+1,j+1),(i,j+1)] for i in range(4) for j in range(4)]
tblocks=[np.stack([tfloat(i,j) for i,j in p],axis=1) for p in tparams]
qblocks=[np.stack([qfloat(i,j) for i,j in p],axis=1) for p in qparams]
a=scan(tblocks,t,tparams,tree_quad,target_quad,q,target_quad_params,tw,qw)
b=scan(qblocks,q,qparams,tree_tri,target_tri,t,target_tri_params,qw,tw)
coarse=json.loads((OUT/'whole-surface-exact-coarse-witness.json').read_bytes())
if a['approximate_upward_mm']>coarse['capture_to_mesh']['approximate_upward_mm']+1e-8 or b['approximate_upward_mm']>coarse['mesh_to_capture']['approximate_upward_mm']+1e-8:raise ValueError('bound regressed')
report={'source_sha256':sha(base['SOURCE']),'mesh_model_sha256':sha(base['mesh']['model']),'script_sha256':sha(Path(__file__)),'integer_helper_sha256':sha(ROOT/'scripts/check-all-shared-exact.py'),'source_script_sha256':sha(ROOT/'scripts/estimate-surface-patch-upper.py'),'prior_exact_receipt_sha256':sha(OUT/'whole-surface-exact-coarse-witness.json'),'subdivisions':4,'capture_to_mesh':a,'mesh_to_capture':b,'exact_planar_interpolation_fixtures_passed':True,'qualification':'research_only_unqualified','limitations':['exact rational bounds conditional on implementation and parsed binary64 geometry','captured triangulation is not exact CAD','no engineering tolerance, region correspondence, global injectivity or physical calibration established']}
(OUT/'whole-surface-exact-subdivided-witness.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
