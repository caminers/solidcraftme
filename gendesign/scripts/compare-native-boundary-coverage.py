#!/usr/bin/env python3
"""Compare captured source and native Hex8 planar patches as 2D polygons."""
import hashlib,importlib.util,json,math,platform,runpy,zipfile,xml.etree.ElementTree as ET
from pathlib import Path
import shapely
from shapely.geometry import Polygon
from shapely.ops import unary_union
root=Path(__file__).resolve().parents[1];out=root/'outputs/stage2-benchmarks'
source=root/'outputs/stage1-acceptance-host/exact-export/engineering-surface.3mf'
sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
# This invokes the earlier independent archive reader, which writes its diagnostic receipt.
mesh=runpy.run_path(str(root/'scripts/inspect-native-six-boundary.py'))
with zipfile.ZipFile(source) as z:xml=ET.fromstring(z.read('3D/3dmodel.model'))
if xml.get('unit')!='millimeter':raise ValueError('unexpected units')
objects=[o for o in xml.iter() if o.tag.endswith('object') and o.get('id')=='2']
if len(objects)!=1:raise ValueError('ambiguous source object')
obj=objects[0];vertices=[tuple(float(x.get(k)) for k in ('x','y','z')) for x in obj.iter() if x.tag.endswith('vertex')]
source_faces={0:[],1:[]}
for e in obj.iter():
    if not e.tag.endswith('triangle'):continue
    tag=e.get('{https://github.com/bherbruck/solidcraft/formats/3mf-face-tags/2026/10}face')
    if tag is not None and int(tag) in source_faces:source_faces[int(tag)].append([vertices[int(e.get(k))] for k in ('v1','v2','v3')])

def poly(points,normal_axis,plane):
    if any(abs(p[normal_axis]-plane)>1e-7 for p in points):raise ValueError('nonplanar or wrong plane')
    axes=[i for i in range(3) if i!=normal_axis];p=Polygon([(q[axes[0]],q[axes[1]]) for q in points])
    if not p.is_valid or p.is_empty or p.area<=0:raise ValueError('invalid or degenerate polygon')
    p=shapely.set_precision(p,1e-8)
    if not p.is_valid or p.is_empty or p.area<=0:raise ValueError('precision collapsed polygon')
    return p
reports={}
for name,target,tag,axis,plane in [('support','F2:bottom',0,1,-60.),('load','F2:side:a',1,2,0.)]:
    ref=[poly(t,axis,plane) for t in source_faces[tag]];quads=[]
    for (elem,side),tags in mesh['face_tags'].items():
        if any(t[0]==1 and t[2]==target for t in tags):
            ids=[mesh['elements'][elem][i] for i in mesh['v'].faces[side-1]]
            if mesh['inc'][tuple(sorted(ids))]!=1:raise ValueError('nonexterior target')
            quads.append(poly([mesh['nodes'][n] for n in ids],axis,plane))
    if not ref or not quads:raise ValueError('empty patch')
    a,b=unary_union(ref),unary_union(quads)
    if not a.is_valid or not b.is_valid:raise ValueError('invalid polygon union')
    reports[name]={'source_triangles':len(ref),'mesh_quads':len(quads),'source_union_area_mm2':a.area,'mesh_union_area_mm2':b.area,'source_overlap_area_mm2':sum(p.area for p in ref)-a.area,'mesh_overlap_area_mm2':sum(p.area for p in quads)-b.area,'source_minus_mesh_area_mm2':a.difference(b).area,'mesh_minus_source_area_mm2':b.difference(a).area,'symmetric_difference_area_mm2':a.symmetric_difference(b).area,'boundary_discrete_hausdorff_mm':a.boundary.hausdorff_distance(b.boundary)}
result={'source_sha256':sha(source),'model_sha256':sha(mesh['model']),'reader_sha256':sha(root/'scripts/inspect-native-six-boundary.py'),'script_sha256':sha(Path(__file__)),'python':platform.python_version(),'shapely':shapely.__version__,'geos':shapely.geos_version_string,'precision_grid_mm':1e-8,'regions':reports,'qualification':'research_only_unqualified','limitations':['2D projection compares mesh to captured triangulation rather than exact CAD','discrete Hausdorff is not a certified continuous surface-distance bound','no declared polygon acceptance tolerance; force transfer gate still fails','no assembled nodal loads, complete 3D geometry or physical calibration']}
(out/'fieldcraft-native-six-boundary-coverage.json').write_text(json.dumps(result,indent=2)+'\n');print(json.dumps(result,indent=2))
