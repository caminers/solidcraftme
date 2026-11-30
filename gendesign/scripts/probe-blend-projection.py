#!/usr/bin/env python3
"""Research-only blend projection of new nodes in a conforming 2x subdivision."""
import contextlib, hashlib, io, json, os, runpy, zipfile, xml.etree.ElementTree as ET
from collections import Counter
from pathlib import Path
import numpy as np
from rtree import index
from scipy.spatial import cKDTree
ROOT=Path(__file__).resolve().parents[1];OUT=ROOT/'outputs/stage2-benchmarks'
BASE=OUT/'native-six-nested2-refined-quadrature-case.json';SOURCE=OUT/'host-tight-welded.3mf'
BLEND='F3:blend:F2:side:b|F2:side:c'
FACTOR=float(os.environ.get('BLEND_PROJECTION_FACTOR','1'))
if FACTOR not in (0.5,1.):raise ValueError('unsupported trial factor')
SUFFIX='half' if FACTOR==0.5 else 'full'
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
with contextlib.redirect_stdout(io.StringIO()):
    mesh=runpy.run_path(str(ROOT/'scripts/inspect-native-six-boundary.py'))
    refiner=runpy.run_path(str(ROOT/'scripts/refine_hex_uniform.py'))
    quality=runpy.run_path(str(ROOT/'scripts/check-refined-hex-jacobians.py'))
    distance=runpy.run_path(str(ROOT/'scripts/compare-whole-captured-surface.py'))
case=json.loads(BASE.read_bytes()); labels=sorted(mesh['nodes']); remap={n:i for i,n in enumerate(labels)}
base_nodes=[[x/1000 for x in mesh['nodes'][n]] for n in labels]
elems=sorted(mesh['elements']);base_cells=[[remap[n] for n in mesh['elements'][e]] for e in elems]
nodes,cells,grids=refiner['refine'](base_nodes,base_cells,2)
if case['mesh']!={'nodes_m':nodes,'cells':cells}:raise ValueError('baseline mesh identity')
exterior=[];blend=set();protected=set()
for e,grid in zip(elems,grids,strict=True):
    conn=mesh['elements'][e]
    for side,face in enumerate(mesh['v'].faces,1):
        ids=[conn[i] for i in face]
        if mesh['inc'][tuple(sorted(ids))]!=1:continue
        children=refiner['face_children'](grid,side-1,2);exterior.extend(children)
        tags=[t[2] for t in mesh['face_tags'].get((e,side),[]) if t[0]==1]
        target=blend if BLEND in tags and len(tags)==1 else protected
        target.update(n for face in children for n in face)
movable=sorted((blend-protected)-set(range(len(base_nodes))))
fixed={c['node'] for c in case['constraints']};loaded={f['node'] for f in case['forces']}
if (fixed|loaded)&set(movable):raise ValueError('load or support node would move')
with zipfile.ZipFile(SOURCE) as z:root=ET.fromstring(z.read('3D/3dmodel.model'))
objects=[o for o in root.iter() if o.tag.endswith('object') and o.get('id')=='2']
if len(objects)!=1 or root.get('unit')!='millimeter':raise ValueError('source identity')
obj=objects[0];vertices=np.asarray([[float(v.get(k)) for k in ('x','y','z')] for v in obj.iter() if v.tag.endswith('vertex')])
attr='{https://github.com/bherbruck/solidcraft/formats/3mf-face-tags/2026/10}face'
alltri=[t for t in obj.iter() if t.tag.endswith('triangle')]
tri=np.asarray([[vertices[int(t.get(k))] for k in ('v1','v2','v3')] for t in alltri if t.get(attr)=='8'])
full=np.asarray([[vertices[int(t.get(k))] for k in ('v1','v2','v3')] for t in alltri])
if not len(tri) or not len(movable):raise ValueError('empty blend or nodes')
prop=index.Property();prop.dimension=3
boxes=index.Index(((i,tuple(np.r_[t.min(axis=0),t.max(axis=0)]),None) for i,t in enumerate(tri)),properties=prop)
tree=cKDTree(np.unique(tri.reshape(-1,3),axis=0))
def closest_point(p,ts):
    a,b,c=ts[:,0],ts[:,1],ts[:,2];ab=b-a;ac=c-a;ap=p-a
    aa=np.einsum('ij,ij->i',ab,ab);bb=np.einsum('ij,ij->i',ab,ac);cc=np.einsum('ij,ij->i',ac,ac)
    pa=np.einsum('ij,ij->i',ap,ab);pc=np.einsum('ij,ij->i',ap,ac);den=aa*cc-bb*bb
    if np.any(den<=0):raise ValueError('degenerate triangle')
    u=(pa*cc-pc*bb)/den;v=(pc*aa-pa*bb)/den
    candidates=[a+u[:,None]*ab+v[:,None]*ac];valid=[(u>=0)&(v>=0)&(u+v<=1)]
    for x,y in ((a,b),(b,c),(c,a)):
        edge=y-x;t=np.clip(np.einsum('ij,ij->i',p-x,edge)/np.einsum('ij,ij->i',edge,edge),0,1)
        candidates.append(x+t[:,None]*edge);valid.append(np.ones(len(ts),dtype=bool))
    choices=np.stack(candidates);d=np.linalg.norm(choices-p,axis=2);d[~np.stack(valid)]=np.inf
    which=np.unravel_index(np.argmin(d),d.shape);return choices[which],float(d[which])
positions=np.asarray(nodes)*1000;new=positions.copy();moves=[]
for n in movable:
    p=positions[n];bound=float(tree.query(p)[0]);pad=max(1e-10,bound*1e-12)
    ids=list(boxes.intersection(tuple(np.r_[p-bound-pad,p+bound+pad])))
    if not ids:raise ValueError('missing source candidate')
    target,d=closest_point(p,tri[ids]);moves.append(d)
    if d>1.:raise ValueError('projection exceeds trial 1 mm limit')
    new[n]=p+FACTOR*(target-p)
candidate_nodes=[p.copy() for p in nodes]
for n in movable:candidate_nodes[n]=(new[n]/1000).tolist()
if any(candidate_nodes[n]!=nodes[n] for n in fixed|loaded):raise ValueError('boundary node changed')
case['mesh']['nodes_m']=candidate_nodes
candidate=OUT/f'native-six-projected-blend-2x-{SUFFIX}-case.json'
candidate.write_text(json.dumps(case,separators=(',',':'),allow_nan=False)+'\n')
baseline_quality=quality['inspect'](BASE);candidate_quality=quality['inspect'](candidate)
positive=all(v['nonpositive_elements']==0 and v['below_0_3_elements']==0 for v in candidate_quality['samples'].values()) and candidate_quality['elements_with_nonpositive_coefficient']==0
# Compare same captured sample points to two subdivisions of every refined exterior face.
points,_=distance['samples'](full,20261026)
def facets(pos):
    q=pos[np.asarray(exterior)];out=[]
    def surface(u,v):return (1-u)*(1-v)*q[:,0]+u*(1-v)*q[:,1]+u*v*q[:,2]+(1-u)*v*q[:,3]
    for i in range(2):
        for j in range(2):
            a=surface(i/2,j/2);b=surface((i+1)/2,j/2);c=surface((i+1)/2,(j+1)/2);d=surface(i/2,(j+1)/2)
            out.extend([np.stack((a,b,c),axis=1),np.stack((a,c,d),axis=1)])
    return np.concatenate(out)
before=distance['measure'](points,facets(positions));after=distance['measure'](points,facets(new))
report={'base_case_sha256':sha(BASE),'source_sha256':sha(SOURCE),'model_sha256':sha(mesh['model']),
 'script_sha256':sha(Path(__file__)),'candidate_case_sha256':sha(candidate),'projection_factor':FACTOR,'eligible_nodes':len(movable),
 'projected_movement_max_mm':FACTOR*max(moves),'projected_movement_mean_mm':FACTOR*float(np.mean(moves)),
 'support_and_load_nodes_unchanged':True,'connectivity_unchanged':True,'baseline_quality':baseline_quality,'candidate_quality':candidate_quality,
 'jacobian_trial_pass':positive,'sampled_capture_to_mesh_baseline':before,'sampled_capture_to_mesh_candidate':after,
 'qualification':'research_only_unqualified','limitations':['surface projection to captured triangles, not exact CAD',
 'unmoved coarse and shared boundary nodes still approximate geometry','sampled distances are not a continuous bound',
 'no independent mesh intersection check or structural solve on this candidate']}
(OUT/f'blend-projection-{SUFFIX}-probe.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
