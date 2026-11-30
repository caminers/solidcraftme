#!/usr/bin/env python3
"""Fixture-specific analytic rectangle-minus-two-circles load face comparison."""
import hashlib,json,math
from pathlib import Path
root=Path(__file__).resolve().parents[1];out=root/'outputs/stage2-benchmarks'
plan=out/'fieldcraft-native-plan.json';boundary=out/'fieldcraft-native-six-boundary.json';source=root/'outputs/stage1-acceptance-host/exact-export/source.solidcraft';face_map=root/'outputs/stage1-acceptance-host/exact-export/face-map.json'
sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
p=json.loads(plan.read_bytes());m=json.loads(boundary.read_bytes())
if p['source_sha256']!=sha(source) or m['face_map_sha256']!=sha(face_map):raise ValueError('source identity mismatch')
features=next(e['reply']['bodies'][0]['features'] for e in p['events'] if e['command']=='geometry.features')
if [(f['id'],f['type']) for f in features]!=[(2,'extrude'),(3,'fillet'),(5,'extrude')]:raise ValueError('unexpected feature sequence')
base,fillet,holes=features
if base['values']['distance']!=60.0 or fillet['values']['radius']!=2.0 or holes['values']['distance']!=6.0:raise ValueError('unexpected dimensions')
expected_lines=[([0,0],[40,0]),([40,0],[40,6]),([40,6],[6,6]),([6,6],[6,30]),([6,30],[0,30]),([0,30],[0,0])]
lines=base['sketch']['profiles'][0]['outer']
if [(e['a'],e['b']) for e in lines]!=expected_lines or base['direction']!=[0.,-1.,0.]:raise ValueError('unexpected cross-section')
profiles=holes['sketch']['profiles'];circles=[x['outer'][0] for x in profiles]
if len(circles)!=2 or any(x['type']!='circle' or x['radius']!=4.0 for x in circles) or sorted(x['center'] for x in circles)!=[[25.,-45.],[25.,-15.]]:raise ValueError('unexpected holes')
if holes['sketch']['origin']!=[0.,0.,0.] or holes['sketch']['normal']!=[0.,0.,1.]:raise ValueError('unexpected hole plane')
area=40*60-sum(math.pi*c['radius']**2 for c in circles)
x=(40*60*20-sum(math.pi*c['radius']**2*c['center'][0] for c in circles))/area
y=(40*60*(-30)-sum(math.pi*c['radius']**2*c['center'][1] for c in circles))/area
expected=[x,y,0.];moment=[0.,0.,-0.01*x];norm=lambda a:math.sqrt(sum(v*v for v in a));region=m['regions']['load'];reports={}
for name,ar,cent in [('captured_3mf',region['source_area_mm2'],region['source_centroid_mm']),('six_cell_mesh',region['mesh_area_mm2'],region['mesh_centroid_mm'])]:
    mom=[0.01*cent[2],0.,-0.01*cent[0]];err=norm([a-b for a,b in zip(mom,moment)])/norm(moment)
    reports[name]={'area_mm2':ar,'area_relative_error':abs(ar-area)/area,'centroid_mm':cent,'centroid_distance_mm':norm([a-b for a,b in zip(cent,expected)]),'moment_nm':mom,'moment_relative_error':err,'moment_gate_pass':err<=1e-6}
fm=json.loads(face_map.read_bytes());entries=[x for x in fm['bindings'] if x['body']=='Bracket' and x['face']=='F2:side:a']
if len(entries)!=1:raise ValueError('ambiguous map')
reports['captured_face_map']={'reported_area_mm2':entries[0]['area_mm2'],'area_relative_error':abs(entries[0]['area_mm2']-area)/area}
result={'fixture':'analytic_rectangle_minus_two_circles','source_sha256':sha(source),'plan_sha256':sha(plan),'boundary_receipt_sha256':sha(boundary),'face_map_sha256':sha(face_map),'script_sha256':sha(Path(__file__)),'analytic_area_mm2':area,'analytic_centroid_mm':expected,'force_n':[0.,-10.,0.],'analytic_moment_nm':moment,'relative_moment_tolerance':1e-6,'comparisons':reports,'qualification':'research_only_unqualified','limitations':['assumes recorded native feature sequence exactly describes the intended planar rectangle and circular holes','no independent CAD kernel verification or 3D geometry coverage','no assembled nodal load, calibration or physical validation']}
(out/'analytic-load-face-comparison.json').write_text(json.dumps(result,indent=2)+'\n');print(json.dumps(result,indent=2))
