#!/usr/bin/env python3
"""Evaluate a bounded projection of newly refined support-boundary nodes."""
import contextlib, hashlib, io, json, runpy, zipfile, xml.etree.ElementTree as ET
from collections import Counter
from pathlib import Path
import numpy as np
from shapely.geometry import Point, Polygon
from shapely.ops import nearest_points, unary_union

root=Path(__file__).resolve().parents[1]; out=root/'outputs/stage2-benchmarks'
coarse_path=out/'native-six-uniform-overlap-case.json'; fine_path=out/'native-six-nested2-uniform-case.json'; source_path=out/'host-tight-welded.3mf'
sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
with contextlib.redirect_stdout(io.StringIO()):
    native=runpy.run_path(str(root/'scripts/inspect-native-six-boundary.py'))
    refiner=runpy.run_path(str(root/'scripts/refine_hex_uniform.py'))
    quality=runpy.run_path(str(root/'scripts/check-refined-hex-jacobians.py'))
coarse=json.loads(coarse_path.read_bytes()); case=json.loads(fine_path.read_bytes())
_, cells, grids=refiner['refine'](coarse['mesh']['nodes_m'],coarse['mesh']['cells'],2)
if cells!=case['mesh']['cells']:raise ValueError('refined mesh identity mismatch')
faces=[]
for element,grid in zip(sorted(native['elements']),grids,strict=True):
    conn=native['elements'][element]
    for side,face in enumerate(native['v'].faces,1):
        ids=[conn[i] for i in face]
        if native['inc'][tuple(sorted(ids))]!=1:continue
        tags=[t[2] for t in native['face_tags'].get((element,side),[]) if t[0]==1]
        if tags==['F2:bottom']:faces.extend(refiner['face_children'](grid,side-1,2))
if not faces:raise ValueError('support missing')
edges=Counter(tuple(sorted((f[i],f[(i+1)%4]))) for f in faces for i in range(4))
if any(v not in (1,2) for v in edges.values()):raise ValueError('nonmanifold support')
boundary={n for e,c in edges.items() if c==1 for n in e}
loaded={f['node'] for f in case['forces']}; original=len(coarse['mesh']['nodes_m'])
movable=sorted(n for n in boundary if n>=original and n not in loaded)
with zipfile.ZipFile(source_path) as z: xml=ET.fromstring(z.read('3D/3dmodel.model'))
obj=next(o for o in xml.iter() if o.tag.endswith('object') and o.get('id')=='2')
vertices=[tuple(float(v.get(k)) for k in ('x','y','z')) for v in obj.iter() if v.tag.endswith('vertex')]
attr='{https://github.com/bherbruck/solidcraft/formats/3mf-face-tags/2026/10}face'
triangles=[Polygon([(vertices[int(t.get(k))][0],vertices[int(t.get(k))][2]) for k in ('v1','v2','v3')]) for t in obj.iter() if t.tag.endswith('triangle') and t.get(attr)=='0']
source=unary_union(triangles)
if source.is_empty or not source.is_valid or any(not t.is_valid or t.area<=0 for t in triangles):raise ValueError('invalid source')
base=np.asarray(case['mesh']['nodes_m'],dtype=float)*1000; candidate=base.copy(); moves=[]
for n in movable:
    p=Point(base[n,0],base[n,2]); near=nearest_points(p,source.boundary)[1]; delta=np.array([near.x-base[n,0],near.y-base[n,2]])
    distance=float(np.linalg.norm(delta))
    if distance>0.5:raise ValueError(f'projection move exceeds limit: {distance}')
    candidate[n,0]+=0.5*delta[0];candidate[n,2]+=0.5*delta[1];moves.append(0.5*distance)
if not movable or any(not np.array_equal(base[n],candidate[n]) for n in loaded):raise ValueError('load node moved or no eligible nodes')
def area_metrics(pos):
    polys=[Polygon([(pos[n,0],pos[n,2]) for n in f]) for f in faces]
    if any(not p.is_valid or p.area<=0 for p in polys):raise ValueError('invalid candidate support face')
    mesh=unary_union(polys)
    areas=[t.difference(mesh).area/t.area for t in triangles]
    return {'source_uncovered_fraction':source.difference(mesh).area/source.area,'mesh_excess_fraction':mesh.difference(source).area/mesh.area,'worst_source_triangle_fraction':max(areas),'worst_source_triangle_index':int(np.argmax(areas)),'union_area_mm2':mesh.area,'sum_face_area_mm2':sum(p.area for p in polys)}
before=area_metrics(base);after=area_metrics(candidate)
old_nodes=case['mesh']['nodes_m']; new_nodes=[p.copy() for p in old_nodes]
for n in movable:new_nodes[n]=(candidate[n]/1000).tolist()
if any(new_nodes[n]!=old_nodes[n] for n in range(len(old_nodes)) if n not in set(movable)):raise ValueError('protected node changed')
case['mesh']['nodes_m']=new_nodes
candidate_path=out/'native-six-support-boundary-projected-half-2x-case.json';candidate_path.write_text(json.dumps(case,separators=(',',':'),allow_nan=False)+'\n')
q=quality['inspect'](candidate_path)
positive=all(v['nonpositive_elements']==0 and v['below_0_3_elements']==0 for v in q['samples'].values()) and q['elements_with_nonpositive_coefficient']==0
passed=positive and after['worst_source_triangle_fraction']<0.1 and after['source_uncovered_fraction']<=before['source_uncovered_fraction'] and after['mesh_excess_fraction']<=before['mesh_excess_fraction']
report={'base_case_sha256':sha(fine_path),'coarse_case_sha256':sha(coarse_path),'captured_surface_sha256':sha(source_path),'candidate_case_sha256':sha(candidate_path),'script_sha256':sha(Path(__file__)),'quality_script_sha256':sha(root/'scripts/check-refined-hex-jacobians.py'),'protected_nodes_unchanged':True,'projection_fraction':0.5,'boundary_nodes':len(boundary),'movable_nodes':len(movable),'protected_loaded_boundary_nodes':len(boundary&loaded),'max_move_mm':max(moves),'source_triangles':len(triangles),'baseline':before,'candidate':after,'quality':q,'quality_pass':positive,'exploratory_trial_pass':passed,'qualification':'research_only_unqualified','limitations':['nearest floating-point projection to captured tessellation, not exact CAD','changes support nodes and adjacent exterior surfaces; loads and support must be remapped','floating polygon metrics and sampled/Bernstein Jacobian checks do not establish global injectivity or face correspondence','no response, physical material or production validation']}
(out/'support-boundary-projection-half-trial.json').write_text(json.dumps(report,indent=2)+'\n'); print(json.dumps({k:report[k] for k in ('boundary_nodes','movable_nodes','protected_loaded_boundary_nodes','max_move_mm','baseline','candidate','quality_pass','exploratory_trial_pass')},indent=2))
