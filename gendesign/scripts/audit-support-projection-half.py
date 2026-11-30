#!/usr/bin/env python3
"""Independently check saved half-projection identities and planar metrics."""
import contextlib, hashlib, io, json, runpy, struct, zipfile, xml.etree.ElementTree as ET
from collections import Counter
from pathlib import Path
from shapely.geometry import Polygon
from shapely.ops import unary_union
root=Path(__file__).resolve().parents[1];out=root/'outputs/stage2-benchmarks'
base_path=out/'native-six-nested2-uniform-case.json';new_path=out/'native-six-support-boundary-projected-half-2x-case.json';coarse_path=out/'native-six-uniform-overlap-case.json';surface_path=out/'host-tight-welded.3mf';receipt_path=out/'support-boundary-projection-half-trial.json'
sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
base=json.loads(base_path.read_bytes());new=json.loads(new_path.read_bytes());coarse=json.loads(coarse_path.read_bytes());receipt=json.loads(receipt_path.read_bytes())
if receipt['base_case_sha256']!=sha(base_path) or receipt['candidate_case_sha256']!=sha(new_path):raise ValueError('digest mismatch')
if any(base[k]!=new[k] for k in base if k!='mesh') or base['mesh']['cells']!=new['mesh']['cells']:raise ValueError('case changed outside coordinates')
with contextlib.redirect_stdout(io.StringIO()):
    n=runpy.run_path(str(root/'scripts/inspect-native-six-boundary.py'));r=runpy.run_path(str(root/'scripts/refine_hex_uniform.py'))
_,cells,grids=r['refine'](coarse['mesh']['nodes_m'],coarse['mesh']['cells'],2)
if cells!=base['mesh']['cells']:raise ValueError('refinement mismatch')
faces=[]
for element,grid in zip(sorted(n['elements']),grids,strict=True):
    conn=n['elements'][element]
    for side,face in enumerate(n['v'].faces,1):
        if n['inc'][tuple(sorted(conn[i] for i in face))]!=1:continue
        tags=[t[2] for t in n['face_tags'].get((element,side),[]) if t[0]==1]
        if tags==['F2:bottom']:faces.extend(r['face_children'](grid,side-1,2))
edges=Counter(tuple(sorted((f[i],f[(i+1)%4]))) for f in faces for i in range(4)); boundary={i for e,count in edges.items() if count==1 for i in e};loaded={f['node'] for f in base['forces']}
bits=lambda v: struct.pack('>d',v)
changed={i for i,(a,b) in enumerate(zip(base['mesh']['nodes_m'],new['mesh']['nodes_m'],strict=True)) if any(bits(x)!=bits(y) for x,y in zip(a,b,strict=True))}
if not changed or any(i not in boundary or i<len(coarse['mesh']['nodes_m']) or i in loaded for i in changed):raise ValueError('unauthorized moved nodes')
if any(bits(a[1])!=bits(b[1]) for a,b in zip(base['mesh']['nodes_m'],new['mesh']['nodes_m'],strict=True)):raise ValueError('support plane changed')
with zipfile.ZipFile(surface_path) as z: xml=ET.fromstring(z.read('3D/3dmodel.model'))
obj=next(o for o in xml.iter() if o.tag.endswith('object') and o.get('id')=='2');verts=[tuple(float(v.get(k)) for k in ('x','y','z')) for v in obj.iter() if v.tag.endswith('vertex')];attr='{https://github.com/bherbruck/solidcraft/formats/3mf-face-tags/2026/10}face'
tris=[Polygon([(verts[int(t.get(k))][0],verts[int(t.get(k))][2]) for k in ('v1','v2','v3')]) for t in obj.iter() if t.tag.endswith('triangle') and t.get(attr)=='0'];source=unary_union(tris)
def measure(case):
    nodes=case['mesh']['nodes_m'];polys=[Polygon([(nodes[i][0]*1000,nodes[i][2]*1000) for i in face]) for face in faces];mesh=unary_union(polys)
    return {'source_uncovered_fraction':source.difference(mesh).area/source.area,'mesh_excess_fraction':mesh.difference(source).area/mesh.area,'worst_source_triangle_fraction':max(t.difference(mesh).area/t.area for t in tris)}
actual={k:measure(v) for k,v in [('baseline',base),('candidate',new)]}
errors={f'{level}.{name}':abs(value-receipt[level][name]) for level,metrics in actual.items() for name,value in metrics.items()}
if max(errors.values())>1e-12:raise ValueError(f'recorded polygon metrics mismatch: {errors}')
report={'script_sha256':sha(Path(__file__)),'trial_receipt_sha256':sha(receipt_path),'base_sha256':sha(base_path),'candidate_sha256':sha(new_path),'changed_nodes':len(changed),'support_plane_bitwise_unchanged':True,'loaded_nodes_bitwise_unchanged':True,'changed_nodes_confined_to_new_support_boundary':True,'constraints_and_force_arrays_unchanged':True,'independent_saved_coordinate_polygon_metrics':actual,'max_fraction_discrepancy':max(errors.values()),'passed':True,'limitations':['shares input parser, refinement, support labels and shapely library with trial','checks planar polygon areas and bitwise coordinate scope, not exact CAD, global injectivity, mechanical response or physical calibration']}
(out/'support-boundary-projection-half-audit.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
