#!/usr/bin/env python3
"""Exact dyadic planar area audit for the 2x support projection trial."""
import contextlib,hashlib,io,json,runpy,zipfile,xml.etree.ElementTree as ET
from fractions import Fraction as F
from pathlib import Path
root=Path(__file__).resolve().parents[1];out=root/'outputs/stage2-benchmarks';base=out/'native-six-nested2-uniform-case.json';candidate=out/'native-six-support-boundary-local-corrected-2x-case.json';coarse=out/'native-six-uniform-overlap-case.json';source_path=out/'host-tight-welded.3mf';prior=out/'support-boundary-projection-half-trial.json'
sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
def sub(a,b):return (a[0]-b[0],a[1]-b[1])
def cross(a,b):return a[0]*b[1]-a[1]*b[0]
def orient(a,b,c):return cross(sub(b,a),sub(c,a))
def signed(poly):return sum(cross(poly[i],poly[(i+1)%len(poly)]) for i in range(len(poly)))/2
def poly(points):
 p=[(F(x),F(y)) for x,y in points]; area=signed(p)
 if not area:raise ValueError('zero area')
 if area<0:p.reverse();area=-area
 if any(orient(p[i],p[(i+1)%len(p)],p[(i+2)%len(p)])<0 for i in range(len(p))):raise ValueError('nonconvex polygon')
 return p
def box(p):return (min(x for x,y in p),max(x for x,y in p),min(y for x,y in p),max(y for x,y in p))
def boxes_overlap(a,b):return a[0]<b[1] and b[0]<a[1] and a[2]<b[3] and b[2]<a[3]
def clip(subject,clipper):
 points=subject
 for i,a in enumerate(clipper):
  b=clipper[(i+1)%len(clipper)];out=[]
  if not points:break
  prev=points[-1];dp=orient(a,b,prev)
  for cur in points:
   dc=orient(a,b,cur)
   if (dp>=0)!=(dc>=0):
    t=dp/(dp-dc);out.append((prev[0]+t*(cur[0]-prev[0]),prev[1]+t*(cur[1]-prev[1])))
   if dc>=0:out.append(cur)
   prev,dp=cur,dc
  points=out
 return points
def area_intersection(a,b):
 p=clip(a,b)
 return abs(signed(p)) if len(p)>=3 else F(0)
def screen(polys):
 bounds=list(map(box,polys)); tests=0
 for i in range(len(polys)):
  for j in range(i):
   if boxes_overlap(bounds[i],bounds[j]):
    tests+=1
    if area_intersection(polys[i],polys[j])>0:raise ValueError(f'positive overlap {i} {j}')
 return tests
def measure(source,mesh):
 sb=list(map(box,source));mb=list(map(box,mesh));areas=[abs(signed(p)) for p in source];ma=sum(abs(signed(p)) for p in mesh);tot=sum(areas);inter=[F(0) for _ in source];pairs=0
 for i,t in enumerate(source):
  for j,q in enumerate(mesh):
   if boxes_overlap(sb[i],mb[j]):pairs+=1;inter[i]+=area_intersection(t,q)
 if any(v>a for v,a in zip(inter,areas,strict=True)):raise ValueError('overcoverage')
 uncovered=tot-sum(inter);excess=ma-sum(inter)
 if uncovered<0 or excess<0:raise ValueError('invalid areas')
 missed=[(a-v)/a for a,v in zip(areas,inter,strict=True)];worst=max(range(len(missed)),key=missed.__getitem__)
 return {'source_area_mm2':str(tot),'mesh_area_mm2':str(ma),'uncovered_area_mm2':str(uncovered),'excess_area_mm2':str(excess),'uncovered_fraction':str(uncovered/tot),'excess_fraction':str(excess/ma),'worst_triangle_index':worst,'worst_triangle_fraction':str(missed[worst]),'intersecting_bbox_pairs':pairs}
q=lambda points:poly([(F(x),F(y)) for x,y in points])
a=q([(0,0),(1,0),(1,1),(0,1)]);b=q([(F(1,2),0),(F(3,2),0),(F(3,2),1),(F(1,2),1)]);c=q([(1,0),(2,0),(2,1),(1,1)]);d=q([(3,0),(4,0),(4,1),(3,1)])
assert area_intersection(a,b)==F(1,2) and area_intersection(a,c)==0 and area_intersection(a,d)==0
try:screen([a,b]);raise AssertionError('overlap accepted')
except ValueError:pass
screen([a,c,d])
with contextlib.redirect_stdout(io.StringIO()):
 native=runpy.run_path(str(root/'scripts/inspect-native-six-boundary.py'));refiner=runpy.run_path(str(root/'scripts/refine_hex_uniform.py'))
old=json.loads(coarse.read_bytes());base_case=json.loads(base.read_bytes());new_case=json.loads(candidate.read_bytes());_,cells,grids=refiner['refine'](old['mesh']['nodes_m'],old['mesh']['cells'],2)
if cells!=base_case['mesh']['cells'] or cells!=new_case['mesh']['cells']:raise ValueError('connectivity mismatch')
faces=[]
for element,grid in zip(sorted(native['elements']),grids,strict=True):
 conn=native['elements'][element]
 for side,face in enumerate(native['v'].faces,1):
  if native['inc'][tuple(sorted(conn[i] for i in face))]!=1:continue
  tags=[t[2] for t in native['face_tags'].get((element,side),[]) if t[0]==1]
  if tags==['F2:bottom']:faces.extend(refiner['face_children'](grid,side-1,2))
with zipfile.ZipFile(source_path) as z:xml=ET.fromstring(z.read('3D/3dmodel.model'))
obj=next(o for o in xml.iter() if o.tag.endswith('object') and o.get('id')=='2');verts=[tuple(float(v.get(k)) for k in ('x','y','z')) for v in obj.iter() if v.tag.endswith('vertex')];attr='{https://github.com/bherbruck/solidcraft/formats/3mf-face-tags/2026/10}face';triangles=[q([(verts[int(t.get(k))][0],verts[int(t.get(k))][2]) for k in ('v1','v2','v3')]) for t in obj.iter() if t.tag.endswith('triangle') and t.get(attr)=='0']
def mesh_polys(case):
 nodes=case['mesh']['nodes_m'];return [q([(nodes[i][0]*1000,nodes[i][2]*1000) for i in face]) for face in faces]
source_pairs=screen(triangles);bmesh=mesh_polys(base_case);cmesh=mesh_polys(new_case);baseline_pairs=screen(bmesh);candidate_pairs=screen(cmesh);before=measure(triangles,bmesh);after=measure(triangles,cmesh)
report={'script_sha256':sha(Path(__file__)),'base_sha256':sha(base),'candidate_sha256':sha(candidate),'coarse_sha256':sha(coarse),'source_sha256':sha(source_path),'previous_receipt_sha256':sha(prior),'source_triangles':len(triangles),'mesh_faces':len(faces),'source_self_screen_candidate_pairs':source_pairs,'baseline_self_screen_candidate_pairs':baseline_pairs,'candidate_self_screen_candidate_pairs':candidate_pairs,'baseline':before,'candidate':after,'candidate_excess_no_worse_exact':F(after['excess_fraction'])<=F(before['excess_fraction']),'worst_triangle_below_exploratory_10_percent':F(after['worst_triangle_fraction'])<F(1,10),'synthetic_checks_passed':True,'qualification':'research_only_unqualified','limitations':['exact rationals represent parsed binary64 millimetre coordinates, not exact CAD','assumes correct face selection, planar patches, subdivision and clipping implementation','no global volume injectivity, source identity, physical calibration or engineering tolerance']}
(out/'support-projection-local-corrected-exact-area.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps({k:v for k,v in report.items() if k not in ('baseline','candidate')},indent=2));print('baseline', {k:float(F(v)) for k,v in before.items() if k.endswith('fraction')});print('candidate',{k:float(F(v)) for k,v in after.items() if k.endswith('fraction')})
