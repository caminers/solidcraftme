#!/usr/bin/env python3
"""Independently check exact coarse-to-candidate surface movement maximum."""
import contextlib,hashlib,io,json,runpy
from collections import Counter
from fractions import Fraction as F
from pathlib import Path
root=Path(__file__).resolve().parents[1];out=root/'outputs/stage2-benchmarks';receipt=out/'support-inward-per-face-movement.json';base=out/'native-six-uniform-overlap-case.json';candidate=out/'native-six-support-boundary-inward-2x-case.json';source=out/'host-tight-welded.3mf';sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
r=json.loads(receipt.read_bytes())
with contextlib.redirect_stdout(io.StringIO()):
 native=runpy.run_path(str(root/'scripts/inspect-native-six-boundary.py'));ref=runpy.run_path(str(root/'scripts/refine_hex_uniform.py'))
if r['captured_surface_sha256']!=sha(source) or r['mesh_model_sha256']!=sha(native['model']) or r['coarse_case_sha256']!=sha(base) or r['candidate_case_sha256']!=sha(candidate):raise ValueError('identity mismatch')
coarse=json.loads(base.read_bytes());fine=json.loads(candidate.read_bytes());labels=sorted(native['nodes']);elements=sorted(native['elements']);lookup={label:i for i,label in enumerate(labels)};original=[[lookup[n] for n in native['elements'][e]] for e in elements]
if original!=coarse['mesh']['cells']:raise ValueError('coarse mismatch')
_,cells,grids=ref['refine'](coarse['mesh']['nodes_m'],coarse['mesh']['cells'],2)
if cells!=fine['mesh']['cells']:raise ValueError('subdivision mismatch')
faces=ref['FACES'];inc=Counter(tuple(sorted(cell[i] for i in face)) for cell in original for face in faces)
if any(v not in (1,2) for v in inc.values()):raise ValueError('invalid face incidence')
# side fixed natural-coordinate dimension and value, independently of face-corner interpolation
planes=[(2,0),(2,2),(1,0),(0,2),(1,2),(0,0)];corners=ref['CORNERS'];maximum=F(0);face_count=0;point_count=0;per_face=[]
for e,cell,grid in zip(elements,original,grids,strict=True):
 old=[tuple(F(x) for x in native['nodes'][label]) for label in native['elements'][e]]
 for side,face in enumerate(faces):
  if inc[tuple(sorted(cell[i] for i in face))]!=1:continue
  face_count+=1;face_max=F(0);axis,fixed=planes[side]
  for coord,node in grid.items():
   if coord[axis]!=fixed:continue
   weights=[(coord[0] if x else 2-coord[0])*(coord[1] if y else 2-coord[1])*(coord[2] if z else 2-coord[2]) for x,y,z in corners]
   if sum(weights)!=8:raise ValueError('invalid weight partition')
   reference=[sum(old[i][k]*weights[i] for i in range(8))/8 for k in range(3)];actual=[F(x)*1000 for x in fine['mesh']['nodes_m'][node]];squared=sum((reference[k]-actual[k])**2 for k in range(3));maximum=max(maximum,squared);face_max=max(face_max,squared);point_count+=1
  per_face.append(face_max)
if any(a!=F(b) for a,b in zip(per_face,r['per_face_maximum_squared_mm2'],strict=True)):raise ValueError('per-face maximum mismatch')
if maximum!=F(r['maximum_squared_movement_mm2']) or face_count!=r['original_exterior_faces'] or point_count!=r['control_points_checked']:raise ValueError('exact movement mismatch')
upper=F(r['maximum_movement_upper_mm']);step=F(1,10**12)
if upper*upper<maximum or (upper-step)*(upper-step)>=maximum:raise ValueError('upward rounding invalid')
if not (upper-step)*(upper-step)<maximum:raise ValueError('reduced upper not refused')
report={'script_sha256':sha(Path(__file__)),'transfer_receipt_sha256':sha(receipt),'candidate_sha256':sha(candidate),'original_exterior_faces':face_count,'control_points_checked':point_count,'maximum_squared_movement_matches':True,'per_face_maxima_match':True,'upward_rounding_minimal_at_1e_12_mm':True,'reduced_bound_refused':True,'qualification':'research_only_unqualified','limitations':['shares native mesh reader and subdivision map with transfer','does not independently re-audit the previous source-to-coarse bound','does not establish exact CAD, face identity, volume injectivity or physical calibration']}
(out/'support-inward-per-face-movement-audit.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
