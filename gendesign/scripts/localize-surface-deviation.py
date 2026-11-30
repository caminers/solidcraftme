#!/usr/bin/env python3
"""Locate existing sampled surface maxima in source tags and Hex8 faces."""
import contextlib
import hashlib
import io
import json
import runpy
import zipfile
import xml.etree.ElementTree as ET
from pathlib import Path
import numpy as np
from scipy.optimize import minimize

ROOT=Path(__file__).resolve().parents[1]
OUT=ROOT/'outputs/stage2-benchmarks'
SOURCE=OUT/'host-tight-welded.3mf'
REFERENCE=OUT/'whole-surface-sampled-distance.json'
def sha(p): return hashlib.sha256(p.read_bytes()).hexdigest()

with contextlib.redirect_stdout(io.StringIO()):
    mesh=runpy.run_path(str(ROOT/'scripts/inspect-native-six-boundary.py'))
    distance=runpy.run_path(str(ROOT/'scripts/compare-whole-captured-surface.py'))
ref=json.loads(REFERENCE.read_bytes())
if ref['source_sha256']!=sha(SOURCE) or ref['mesh_model_sha256']!=sha(mesh['model']): raise ValueError('input mismatch')
exterior=[]; face_info=[]; middle_two_sided=0
for elem,conn in mesh['elements'].items():
    for side,face in enumerate(mesh['v'].faces,1):
        ids=[conn[i] for i in face]; count=mesh['inc'][tuple(sorted(ids))]
        pts=np.asarray([mesh['nodes'][n] for n in ids])
        if count==2 and all(abs(p[1]+30)<1e-7 for p in pts): middle_two_sided+=1
        if count!=1: continue
        exterior.extend((pts[[0,1,2]],pts[[0,2,3]]))
        face_info.extend([(elem,side,ids,pts)]*2)
exterior=np.asarray(exterior)
with zipfile.ZipFile(SOURCE) as z: xml=ET.fromstring(z.read('3D/3dmodel.model'))
objs=[o for o in xml.iter() if o.tag.endswith('object') and o.get('id')=='2']
if len(objs)!=1 or xml.get('unit')!='millimeter': raise ValueError('source identity')
obj=objs[0]; vertices=[tuple(float(v.get(k)) for k in ('x','y','z')) for v in obj.iter() if v.tag.endswith('vertex')]
source=[];tags=[]
for t in obj.iter():
    if not t.tag.endswith('triangle'):continue
    source.append([vertices[int(t.get(k))] for k in ('v1','v2','v3')])
    tags.append(t.get('{https://github.com/bherbruck/solidcraft/formats/3mf-face-tags/2026/10}face'))
source=np.asarray(source)

def closest(point, tris):
    d=distance['closest_distances'](point,tris);i=int(np.argmin(d));return i,float(d[i])
def bilinear(point, quad):
    def surface(t):
        u,v=t
        return (1-u)*(1-v)*quad[0]+u*(1-v)*quad[1]+u*v*quad[2]+(1-u)*v*quad[3]
    def objective(t):
        d=surface(t)-point;return float(d@d)
    def gradient(t):
        u,v=t
        du=(1-v)*(quad[1]-quad[0])+v*(quad[2]-quad[3])
        dv=(1-u)*(quad[3]-quad[0])+u*(quad[2]-quad[1])
        d=surface(t)-point
        return np.array([2*d@du,2*d@dv])
    runs=[minimize(objective,[u,v],jac=gradient,method='L-BFGS-B',bounds=[(0,1),(0,1)],options={'ftol':1e-15,'gtol':1e-11,'maxiter':200}) for u in (0,.5,1) for v in (0,.5,1)]
    good=[r for r in runs if r.success and np.isfinite(r.fun)]
    if not good:raise ValueError('optimizer failed')
    best=min(good,key=lambda r:r.fun)
    return {'distance_mm':float(np.sqrt(max(best.fun,0))), 'parameters':best.x.tolist(), 'successful_starts':len(good),'attempted_starts':len(runs)}
results={}
for direction in ('captured_to_faceted_mesh','faceted_mesh_to_captured'):
    p=np.asarray(ref[direction]['max_sample_point_mm']);i,dm=closest(p,exterior);j,ds=closest(p,source)
    elem,side,ids,quad=face_info[i]
    if abs((dm if direction=='captured_to_faceted_mesh' else ds)-ref[direction]['max_mm'])>1e-9:raise ValueError('sample mismatch')
    results[direction]={'point_mm':p.tolist(),'nearest_mesh_triangle_distance_mm':dm,'nearest_captured_triangle_distance_mm':ds,
        'captured_face_tag':tags[j], 'captured_triangle_index':j,'mesh_element':elem,'mesh_face':side,'mesh_face_node_ids':ids,
        'mesh_face_tags':mesh['face_tags'].get((elem,side),[]),'mesh_quad_mm':quad.tolist(),
        'quad_triangulation_parameterwise_distance_bound_mm':float(np.linalg.norm(quad[0]-quad[1]+quad[2]-quad[3])/4),
        'same_quad_bilinear_optimization':bilinear(p,quad)}
report={'source_sha256':sha(SOURCE),'model_sha256':sha(mesh['model']),'sample_receipt_sha256':sha(REFERENCE),
        'distance_script_sha256':sha(ROOT/'scripts/compare-whole-captured-surface.py'),'script_sha256':sha(Path(__file__)),
        'results':results,'middle_plane_two_sided_element_face_occurrences':middle_two_sided,
        'qualification':'research_only_unqualified','limitations':['only two selected samples analyzed',
        'bilinear minimization is numerical and limited to nearest faceted quad',
        'quad warp bound compares matching parameter points and is not a global CAD or mesh distance bound',
        'incidence count alone cannot prove coverage or CAD conformity','captured surface and mesh both approximate CAD']}
(OUT/'whole-surface-deviation-localization.json').write_text(json.dumps(report,indent=2)+'\n')
print(json.dumps(report,indent=2))
