#!/usr/bin/env python3
"""Transfer audited witness bounds using exact per-face movement limits."""
import contextlib,gzip,hashlib,io,json,math,runpy,sys,zipfile,xml.etree.ElementTree as ET
from fractions import Fraction as F
from pathlib import Path
root=Path(__file__).resolve().parents[1];out=root/'outputs/stage2-benchmarks';movement=out/'support-inward-per-face-movement.json';movement_audit=out/'support-inward-per-face-movement-audit.json';combined=out/'combined-resumed3-surface-bounds.json';source=out/'host-tight-welded.3mf';sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
with contextlib.redirect_stdout(io.StringIO()):native=runpy.run_path(str(root/'scripts/inspect-native-six-boundary.py'));helper=runpy.run_path(str(root/'scripts/check-all-shared-exact.py'));refiner=runpy.run_path(str(root/'scripts/refine_hex_uniform.py'))
m=json.loads(movement.read_bytes());ma=json.loads(movement_audit.read_bytes());prior=json.loads(combined.read_bytes())
if ma['transfer_receipt_sha256']!=sha(movement) or not ma['per_face_maxima_match'] or m['prior_bounds_sha256']!=sha(combined) or prior['source_sha256']!=sha(source) or prior['mesh_model_sha256']!=sha(native['model']):raise ValueError('identity mismatch')
if list(native['elements'])!=sorted(native['elements']):raise ValueError('face ordering mismatch')
quads=[]
for conn in native['elements'].values():
 for face in native['v'].faces:
  labels=[conn[i] for i in face]
  if native['inc'][tuple(sorted(labels))]==1:quads.append([native['nodes'][i] for i in labels])
with zipfile.ZipFile(source) as z:xml=ET.fromstring(z.read('3D/3dmodel.model'))
obj=next(o for o in xml.iter() if o.tag.endswith('object') and o.get('id')=='2');vs=[tuple(float(v.get(k)) for k in ('x','y','z')) for v in obj.iter() if v.tag.endswith('vertex')];triangles=[[vs[int(t.get(k))] for k in ('v1','v2','v3')] for t in obj.iter() if t.tag.endswith('triangle')]
flat=[p for t in triangles for p in t]+[p for q in quads for p in q];ints,den=helper['integer_points'](flat);ti=[ints[3*i:3*i+3] for i in range(len(triangles))];offset=3*len(triangles);qi=[ints[offset+4*i:offset+4*i+4] for i in range(len(quads))];FACTOR=2**24;scale=den*FACTOR
if len(qi)!=m['original_exterior_faces'] or len(qi)!=len(m['per_face_maximum_squared_mm2']):raise ValueError('face count mismatch')
def ceil_sqrt(value):
 n=value.numerator*10**24;d=value.denominator;x=math.isqrt(n//d)
 return F(x if x*x*d==n else x+1,10**12)
face_move=[ceil_sqrt(F(v)) for v in m['per_face_maximum_squared_mm2']];affected={i for i,v in enumerate(m['per_face_maximum_squared_mm2']) if F(v)>F(1,10**18)};other=max((x for i,x in enumerate(face_move) if i not in affected),default=F(0))
if not affected:raise ValueError('no affected faces')
coarse_path=out/'native-six-uniform-overlap-case.json';candidate_path=out/'native-six-support-boundary-inward-2x-case.json';coarse=json.loads(coarse_path.read_bytes());fine=json.loads(candidate_path.read_bytes());_,cells,grids=refiner['refine'](coarse['mesh']['nodes_m'],coarse['mesh']['cells'],2)
if m['candidate_case_sha256']!=sha(candidate_path) or m['coarse_case_sha256']!=sha(coarse_path) or cells!=fine['mesh']['cells']:raise ValueError('candidate subdivision mismatch')
lookup={};idx=0;corners=refiner['CORNERS']
for element,grid in zip(sorted(native['elements']),grids,strict=True):
 conn=native['elements'][element]
 for side,face in enumerate(native['v'].faces):
  ids=[conn[i] for i in face]
  if native['inc'][tuple(sorted(ids))]!=1:continue
  if idx in affected:
   old=[tuple(F(x) for x in native['nodes'][i]) for i in ids];local=[corners[i] for i in refiner['FACES'][side]];controls={}
   for i in range(3):
    for j in range(3):
     w=[(2-i)*(2-j),i*(2-j),i*j,(2-i)*j];xyz=tuple(sum(local[k][axis]*w[k] for k in range(4))//2 for axis in range(3));controls[i,j]=tuple(F(x)*1000 for x in fine['mesh']['nodes_m'][grid[xyz]])
   lookup[idx]=(old,controls)
  idx+=1
if idx!=len(qi) or set(lookup)!=affected:raise ValueError('affected face mapping invalid')
def blend(points,u,v):
 w=[(1-u)*(1-v),u*(1-v),u*v,(1-u)*v]
 return tuple(sum(points[i][k]*w[i] for i in range(4)) for k in range(3))
def candidate_point(face,u,v,n):
 if n<1 or n>4096 or n&(n-1) or not 0<=u<=n or not 0<=v<=n:raise ValueError('invalid candidate parameter')
 u=F(u,n);v=F(v,n);_,controls=lookup[face];x=0 if u<F(1,2) else 1;y=0 if v<F(1,2) else 1;local_u=2*u-x;local_v=2*v-y
 child=[controls[x,y],controls[x+1,y],controls[x+1,y+1],controls[x,y+1]]
 return blend(child,local_u,local_v)
def tri(p,u,v,n):
 if n<1 or n>4096 or n&(n-1) or min(u,v)<0 or u+v>n:raise ValueError('invalid triangle param')
 return tuple(sum(p[a][k]*w for a,w in enumerate((n-u-v,u,v)))*(FACTOR//n) for k in range(3))
def quad(p,u,v,n):
 if n<1 or n>4096 or n&(n-1) or not 0<=u<=n or not 0<=v<=n:raise ValueError('invalid quad param')
 return tuple(sum(p[a][k]*w for a,w in enumerate(((n-u)*(n-v),u*(n-v),u*v,(n-u)*v)))*(FACTOR//(n*n)) for k in range(3))
def process(direction,trial_name,audit_name):
 trial_path=out/trial_name;audit_path=out/audit_name;trial=json.loads(trial_path.read_bytes());audit=json.loads(audit_path.read_bytes());old=prior[direction]
 if old['trial_sha256']!=sha(trial_path) or old['audit_sha256']!=sha(audit_path) or audit['trial_receipt_sha256']!=sha(trial_path):raise ValueError('prior receipt identity')
 item=trial[direction];check=audit[direction];leaf=out/item['leaf_file']
 if not check['complete_four_child_subdivision'] or not check['exact_maximum_matches'] or check['leaf_file_sha256']!=sha(leaf) or check['leaf_file_sha256']!=item['leaf_file_sha256']:raise ValueError('prior leaf audit invalid')
 old_upper=F(int(old['upper_numerator']),int(old['upper_denominator']));unaffected=old_upper+other;best=F(0);selected=0;count=0;worst=None
 with gzip.open(leaf,'rt',encoding='utf-8') as f:
  for line in f:
   count+=1
   if len(line)>2048:raise ValueError('leaf too large')
   source_index,n,params,w=json.loads(line);target_index,u,v,wn=w
   face=target_index if direction=='capture_to_mesh' else source_index
   if not 0<=face<len(qi):raise ValueError('invalid face index')
   if face not in affected:continue
   selected+=1
   if direction=='capture_to_mesh':
    if not 0<=source_index<len(ti):raise ValueError('invalid source')
    witness=quad(qi[face],u,v,wn);controls=[tri(ti[source_index],x,y,n) for x,y in params]
   else:
    if not 0<=target_index<len(ti):raise ValueError('invalid target')
    witness=tri(ti[target_index],u,v,wn);controls=[quad(qi[face],x,y,n) for x,y in params]
   square=max(sum((x-y)**2 for x,y in zip(point,witness)) for point in controls)
   old_leaf=ceil_sqrt(F(square,scale*scale))
   if old_leaf>old_upper+F(1,10**12):raise ValueError('leaf exceeds audited prior bound')
   if direction=='capture_to_mesh':
    candidate_witness=candidate_point(face,u,v,wn)
    direct_square=max(sum((F(point[k],scale)-candidate_witness[k])**2 for k in range(3)) for point in controls)
   else:
    parameters=[(i,j,2) for i in range(3) for j in range(3)] if n==1 else [(x,y,n) for x,y in params]
    candidate_controls=[candidate_point(face,x,y,level) for x,y,level in parameters]
    direct_square=max(sum((point[k]-F(witness[k],scale))**2 for k in range(3)) for point in candidate_controls)
   bound=ceil_sqrt(direct_square)
   if bound>best:best=bound;worst={'face_index':face,'leaf_number':count,'old_leaf_upper_mm':str(old_leaf),'direct_upper_mm':str(bound)}
 if count!=item['leaf_patches'] or count!=check['leaf_count']:raise ValueError('leaf count mismatch')
 total=max(unaffected,best)
 return {'leaf_count':count,'affected_leaf_count':selected,'unaffected_upper_mm':str(unaffected),'affected_upper_mm':str(best),'combined_upper_mm':str(total),'approximate_upper_mm':float(total),'worst_affected_leaf':worst,'leaf_sha256':sha(leaf)}
capture=process('capture_to_mesh','whole-surface-exact-resumed3-leaves.json','resumed3-surface-leaf-coverage-audit.json');print('capture complete',capture['affected_leaf_count'],flush=True)
mesh=process('mesh_to_capture','whole-surface-exact-indexed-leaves.json','indexed-surface-leaf-coverage-audit.json');print('mesh complete',mesh['affected_leaf_count'],flush=True)
report={'script_sha256':sha(Path(__file__)),'movement_receipt_sha256':sha(movement),'movement_audit_sha256':sha(movement_audit),'prior_bounds_sha256':sha(combined),'candidate_sha256':m['candidate_case_sha256'],'affected_faces':len(affected),'affected_face_indices':sorted(affected),'unaffected_movement_upper_mm':str(other),'capture_to_mesh':capture,'mesh_to_capture':mesh,'qualification':'research_only_unqualified','limitations':['conditional on previous leaf coverage audits, exact source readers and subdivision correspondence','per-face maxima and leaf reconstruction are independently implemented but share coordinate and face conventions','old global bound is retained for unaffected leaves and may be conservative','affected candidate patches assume dyadic leaves remain within a 2x child except the explicitly subdivided root','captured tessellation is not exact CAD; no geometric acceptance tolerance, global injectivity or physical calibration']}
(out/'support-inward-direct-witness-surface-bounds.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
