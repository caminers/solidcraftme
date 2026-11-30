#!/usr/bin/env python3
"""Transfer audited coarse-surface bounds to a conforming modified 2x mesh."""
import contextlib,hashlib,io,json,math,runpy
from fractions import Fraction as F
from pathlib import Path
root=Path(__file__).resolve().parents[1];out=root/'outputs/stage2-benchmarks';baseline=out/'native-six-uniform-overlap-case.json';candidate=out/'native-six-support-boundary-inward-2x-case.json';prior=out/'combined-resumed3-surface-bounds.json';source=out/'host-tight-welded.3mf';sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
with contextlib.redirect_stdout(io.StringIO()):
 native=runpy.run_path(str(root/'scripts/inspect-native-six-boundary.py'));refiner=runpy.run_path(str(root/'scripts/refine_hex_uniform.py'))
record=json.loads(prior.read_bytes());coarse=json.loads(baseline.read_bytes());fine=json.loads(candidate.read_bytes())
if record['source_sha256']!=sha(source) or record['mesh_model_sha256']!=sha(native['model']):raise ValueError('surface identity mismatch')
labels=sorted(native['nodes']);remap={v:i for i,v in enumerate(labels)};elements=sorted(native['elements']);native_cells=[[remap[n] for n in native['elements'][e]] for e in elements]
if native_cells!=coarse['mesh']['cells']:raise ValueError('native connectivity mismatch')
_,cells,grids=refiner['refine'](coarse['mesh']['nodes_m'],coarse['mesh']['cells'],2)
if cells!=fine['mesh']['cells'] or len(fine['mesh']['nodes_m'])<len(coarse['mesh']['nodes_m']):raise ValueError('refinement identity mismatch')
if list(map(list,native['v'].faces))!=refiner['FACES']:raise ValueError('face convention differs')

def dist2(a,b):return sum((a[i]-b[i])**2 for i in range(3))
def bilinear(points,u,v):return tuple(sum(points[i][k]*w for i,w in enumerate(((1-u)*(1-v),u*(1-v),u*v,(1-u)*v))) for k in range(3))
def ceil_sqrt_scaled(v,scale):
 n=v.numerator*scale*scale;d=v.denominator;x=math.isqrt(n//d)
 if x*x*d<n:x+=1
 return F(x,scale)
# The difference of bilinear patches is a convex combination of corner differences.
deltas=[(F(0),F(0),F(0)),(F(1,3),F(0),F(0)),(F(0),F(1,5),F(0)),(F(0),F(0),F(1,7))];bound=max(dist2(p,(F(0),)*3) for p in deltas)
for u in [F(0),F(1,3),F(1,2),F(1)]:
 for v in [F(0),F(1,3),F(1,2),F(1)]:
  if dist2(bilinear(deltas,u,v),(F(0),)*3)>bound:raise ValueError('synthetic bilinear bound failed')
max2=F(0);worst=None;faces=0;controls=0;face_maxima=[];corners=refiner['CORNERS']
for element,grid in zip(elements,grids,strict=True):
 conn=native['elements'][element]
 for side,face in enumerate(native['v'].faces):
  ids=[conn[i] for i in face]
  if native['inc'][tuple(sorted(ids))]!=1:continue
  faces+=1;face_max2=F(0);old=[tuple(F(x) for x in native['nodes'][i]) for i in ids];local=[corners[i] for i in refiner['FACES'][side]]
  for i in range(3):
   for j in range(3):
    weights=[(2-i)*(2-j),i*(2-j),i*j,(2-i)*j]
    xyz=tuple(sum(local[k][axis]*weights[k] for k in range(4))//2 for axis in range(3));node=grid[xyz]
    original=bilinear(old,F(i,2),F(j,2));corrected=tuple(F(value)*1000 for value in fine['mesh']['nodes_m'][node]);squared=dist2(original,corrected);face_max2=max(face_max2,squared);controls+=1
    if squared>max2:max2=squared;worst={'element_label':element,'side':side,'node':node,'u_half_steps':i,'v_half_steps':j}
  face_maxima.append(str(face_max2))
upper=ceil_sqrt_scaled(max2,10**12)
if upper*upper<max2:raise ValueError('sqrt rounding failed')
directions={}
for name in ('capture_to_mesh','mesh_to_capture'):
 old=F(int(record[name]['upper_numerator']),int(record[name]['upper_denominator']));new=old+upper
 directions[name]={'old_upper_mm':str(old),'transferred_upper_mm':str(new),'approximate_upper_mm':float(new)}
report={'script_sha256':sha(Path(__file__)),'prior_bounds_sha256':sha(prior),'captured_surface_sha256':sha(source),'mesh_model_sha256':sha(native['model']),'coarse_case_sha256':sha(baseline),'candidate_case_sha256':sha(candidate),'original_exterior_faces':faces,'control_points_checked':controls,'per_face_maximum_squared_mm2':face_maxima,'maximum_squared_movement_mm2':str(max2),'maximum_movement_upper_mm':str(upper),'approximate_maximum_movement_upper_mm':float(upper),'worst_control':worst,'directions':directions,'synthetic_bilinear_fixture_passed':True,'qualification':'research_only_unqualified','limitations':['conditional on prior complete surface bounds, surface-reader and face-correspondence correctness','original coarse and candidate coordinates treated as exact parsed binary64, not exact CAD','coarse-to-candidate bound is pointwise and may be conservative','no face-region identity, global injectivity, engineering tolerance or physical calibration']}
(out/'support-inward-per-face-movement.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps({'faces':faces,'controls':controls,'maximum_movement_mm':float(upper),'affected_faces':sum(F(v)>F(1,10**18) for v in face_maxima)},indent=2))
