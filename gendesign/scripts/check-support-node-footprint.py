#!/usr/bin/env python3
"""Research diagnostic of support nodes against captured planar support footprint."""
import contextlib,hashlib,io,json,runpy,zipfile
from pathlib import Path
import xml.etree.ElementTree as ET
import numpy as np,shapely
from shapely.geometry import Point,Polygon
from shapely.ops import unary_union
ROOT=Path(__file__).resolve().parents[1];OUT=ROOT/'outputs/stage2-benchmarks';SOURCE=OUT/'host-tight-welded.3mf';CASE=OUT/'native-six-uniform-overlap-case.json';REFERENCE=OUT/'tight-native-six-boundary-coverage.json'
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
p=Polygon([(0,0),(1,0),(1,1),(0,1)])
assert p.covers(Point(.5,.5)) and p.covers(Point(0,0)) and abs(p.distance(Point(2,.5))-1)<1e-12
with contextlib.redirect_stdout(io.StringIO()):native=runpy.run_path(str(ROOT/'scripts/inspect-native-six-boundary.py'))
with zipfile.ZipFile(SOURCE) as archive:xml=ET.fromstring(archive.read('3D/3dmodel.model'))
if xml.get('unit')!='millimeter':raise ValueError('units')
objects=[e for e in xml.iter() if e.tag.endswith('object') and e.get('id')=='2']
if len(objects)!=1:raise ValueError('object identity')
obj=objects[0];vertices=[tuple(float(e.get(k)) for k in ('x','y','z')) for e in obj.iter() if e.tag.endswith('vertex')]
face='{https://github.com/bherbruck/solidcraft/formats/3mf-face-tags/2026/10}face';polys=[]
for el in obj.iter():
    if not el.tag.endswith('triangle') or el.get(face)!='0':continue
    points=[vertices[int(el.get(k))] for k in ('v1','v2','v3')]
    if any(abs(p[1]+60)>1e-7 for p in points):raise ValueError('support plane')
    poly=shapely.set_precision(Polygon([(p[0],p[2]) for p in points]),1e-8)
    if not poly.is_valid or poly.area<=0:raise ValueError('invalid triangle')
    polys.append(poly)
union=unary_union(polys)
if not union.is_valid or union.is_empty:raise ValueError('invalid union')
labels=sorted(native['nodes']);indices={v:i for i,v in enumerate(labels)};selected=set();face_count=0
for (element,side),tags in native['face_tags'].items():
    matching=[t for t in tags if t[0]==1 and t[2]=='F2:bottom']
    if not matching:continue
    if len(matching)!=1 or any(t[0]==1 and t[2]!='F2:bottom' for t in tags):raise ValueError('ambiguous face')
    ids=[native['elements'][element][i] for i in native['v'].faces[side-1]]
    if native['inc'][tuple(sorted(ids))]!=1:raise ValueError('interior face')
    selected.update(indices[i] for i in ids);face_count+=1
case=json.loads(CASE.read_bytes());expected_mesh={'nodes_m':[[x/1000 for x in native['nodes'][n]] for n in labels], 'cells':[[indices[n] for n in native['elements'][e]] for e in sorted(native['elements'])]}
if case['mesh']!=expected_mesh:raise ValueError('case mesh does not match native mesh')
expected={(n,axis,0.0) for n in selected for axis in range(3)};actual={(c['node'],c['axis'],c['displacement_m']) for c in case['constraints']}
if expected!=actual or len(actual)!=len(case['constraints']):raise ValueError('constraint mismatch')
force_nodes={f['node'] for f in case['forces'] if any(v!=0 for v in f['force_n'])}
measure=[]
for idx in sorted(selected):
    p=case['mesh']['nodes_m'][idx];x,z=p[0]*1000,p[2]*1000
    point=shapely.set_precision(Point(x,z),1e-8);distance=float(union.distance(point));measure.append((distance,idx,[x,p[1]*1000,z]))
measure.sort(reverse=True);dist=np.asarray([v[0] for v in measure]);reference=json.loads(REFERENCE.read_bytes())
if reference['source_sha256']!=sha(SOURCE) or reference['model_sha256']!=sha(native['model']):raise ValueError('reference identity')
if len(polys)!=reference['regions']['support']['source_triangles'] or face_count!=reference['regions']['support']['mesh_quads']:raise ValueError('reference face counts')
report={'source_sha256':sha(SOURCE),'mesh_model_sha256':sha(native['model']),'case_sha256':sha(CASE),'reference_sha256':sha(REFERENCE),'script_sha256':sha(Path(__file__)),'precision_grid_mm':1e-8,'source_triangles':len(polys),'support_faces':face_count,'support_nodes':len(selected),'case_constraint_count':len(actual),'support_force_overlap_nodes':len(selected&force_nodes),'nodes_outside_union':int(np.count_nonzero(dist>0)),'nodes_over_1e-6_mm':int(np.count_nonzero(dist>1e-6)),'nodes_over_0_001_mm':int(np.count_nonzero(dist>.001)),'maximum_node_to_support_distance_mm':float(dist.max()),'worst_10':[{'distance_mm':d,'node_index':i,'position_mm':p} for d,i,p in measure[:10]],'inside_boundary_outside_fixtures_passed':True,'qualification':'research_only_unqualified','limitations':['precision-grid planar comparison to captured triangles, not exact CAD','distance thresholds are exploratory, not accepted tolerances','does not validate contact, boundary mapping, stress concentrations or physical material']}
(OUT/'support-node-footprint.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
