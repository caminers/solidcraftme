#!/usr/bin/env python3
"""Audit affected witness bounds via independent trilinear child interpolation."""
import contextlib,gzip,hashlib,io,json,math,runpy,zipfile,xml.etree.ElementTree as ET
from fractions import Fraction as F
from pathlib import Path
root=Path(__file__).resolve().parents[1];out=root/'outputs/stage2-benchmarks';receipt=out/'support-inward-direct-witness-surface-bounds.json';movement=out/'support-inward-per-face-movement.json';source=out/'host-tight-welded.3mf';base_path=out/'native-six-uniform-overlap-case.json';fine_path=out/'native-six-support-boundary-inward-2x-case.json';sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
report=json.loads(receipt.read_bytes());m=json.loads(movement.read_bytes());affected=set(report['affected_face_indices'])
with contextlib.redirect_stdout(io.StringIO()):native=runpy.run_path(str(root/'scripts/inspect-native-six-boundary.py'));ref=runpy.run_path(str(root/'scripts/refine_hex_uniform.py'))
if report['movement_receipt_sha256']!=sha(movement) or report['candidate_sha256']!=sha(fine_path) or m['captured_surface_sha256']!=sha(source) or m['mesh_model_sha256']!=sha(native['model']):raise ValueError('identity mismatch')
coarse=json.loads(base_path.read_bytes());fine=json.loads(fine_path.read_bytes());_,cells,grids=ref['refine'](coarse['mesh']['nodes_m'],coarse['mesh']['cells'],2)
if cells!=fine['mesh']['cells'] or list(native['elements'])!=sorted(native['elements']):raise ValueError('refinement or ordering mismatch')
lookup={};face_index=0;corners=ref['CORNERS']
for element,grid in zip(sorted(native['elements']),grids,strict=True):
 conn=native['elements'][element]
 for side,face in enumerate(native['v'].faces):
  ids=[conn[i] for i in face]
  if native['inc'][tuple(sorted(ids))]!=1:continue
  if face_index in affected:lookup[face_index]=(grid,[corners[i] for i in face])
  face_index+=1
if set(lookup)!=affected or face_index!=m['original_exterior_faces']:raise ValueError('affected face mapping')
with zipfile.ZipFile(source) as z:xml=ET.fromstring(z.read('3D/3dmodel.model'))
obj=next(o for o in xml.iter() if o.tag.endswith('object') and o.get('id')=='2');vs=[tuple(F(float(v.get(k))) for k in ('x','y','z')) for v in obj.iter() if v.tag.endswith('vertex')];triangles=[[vs[int(t.get(k))] for k in ('v1','v2','v3')] for t in obj.iter() if t.tag.endswith('triangle')]
def tri(index,u,v,n):
 if not 0<=index<len(triangles) or n<1 or n>4096 or n&(n-1) or min(u,v)<0 or u+v>n:raise ValueError('invalid triangle witness')
 return tuple(sum(triangles[index][i][k]*w for i,w in enumerate((n-u-v,u,v)))/n for k in range(3))
def candidate(face,u,v,n):
 if n<1 or n>4096 or n&(n-1) or not 0<=u<=n or not 0<=v<=n:raise ValueError('invalid surface parameter')
 grid,fc=lookup[face];u=F(u,n);v=F(v,n);weights=((1-u)*(1-v),u*(1-v),u*v,(1-u)*v);xyz=[2*sum(F(fc[i][k])*weights[i] for i in range(4)) for k in range(3)]
 child=[0 if x<1 else 1 for x in xyz];local=[xyz[i]-child[i] for i in range(3)];value=[F(0),F(0),F(0)]
 for x,y,z in corners:
  w=(local[0] if x else 1-local[0])*(local[1] if y else 1-local[1])*(local[2] if z else 1-local[2]);node=grid[(child[0]+x,child[1]+y,child[2]+z)]
  for k in range(3):value[k]+=w*F(fine['mesh']['nodes_m'][node][k])*1000
 return value
def ceil_sqrt(x):
 n=x.numerator*10**24;d=x.denominator;a=math.isqrt(n//d);return F(a if a*a*d==n else a+1,10**12)
def direction(name,trial_file):
 trial=json.loads((out/trial_file).read_bytes());item=trial[name];leaf=out/item['leaf_file']
 if sha(leaf)!=report[name]['leaf_sha256']:raise ValueError('leaf hash mismatch')
 maximum=F(0);count=0;selected=0
 with gzip.open(leaf,'rt',encoding='utf8') as f:
  for line in f:
   count+=1;src,n,params,w=json.loads(line);target,u,v,wn=w;face=target if name=='capture_to_mesh' else src
   if face not in affected:continue
   selected+=1
   if name=='capture_to_mesh':
    point=candidate(face,u,v,wn);controls=[tri(src,x,y,n) for x,y in params]
   else:
    point=tri(target,u,v,wn)
    if n>1:
     if n%2 or max(x for x,y in params)-min(x for x,y in params)!=1 or max(y for x,y in params)-min(y for x,y in params)!=1:raise ValueError('unexpected leaf shape')
     if min(x for x,y in params)//(n//2)!=(max(x for x,y in params)-1)//(n//2) or min(y for x,y in params)//(n//2)!=(max(y for x,y in params)-1)//(n//2):raise ValueError('leaf crosses 2x child')
    locations=[(i,j,2) for i in range(3) for j in range(3)] if n==1 else [(x,y,n) for x,y in params];controls=[candidate(face,x,y,d) for x,y,d in locations]
   square=max(sum((p[k]-point[k])**2 for k in range(3)) for p in controls);maximum=max(maximum,ceil_sqrt(square))
 if count!=report[name]['leaf_count'] or selected!=report[name]['affected_leaf_count'] or maximum!=F(report[name]['affected_upper_mm']):raise ValueError('affected leaf maximum mismatch')
 if max(maximum,F(report[name]['unaffected_upper_mm']))!=F(report[name]['combined_upper_mm']):raise ValueError('combined bound mismatch')
 return {'leaf_count':count,'affected_leaf_count':selected,'affected_maximum_matches':True,'combined_maximum_matches':True}
a=direction('capture_to_mesh','whole-surface-exact-resumed3-leaves.json');print('capture audited',a['affected_leaf_count'],flush=True)
b=direction('mesh_to_capture','whole-surface-exact-indexed-leaves.json');print('mesh audited',b['affected_leaf_count'],flush=True)
result={'script_sha256':sha(Path(__file__)),'direct_receipt_sha256':sha(receipt),'candidate_sha256':sha(fine_path),'capture_to_mesh':a,'mesh_to_capture':b,'qualification':'research_only_unqualified','limitations':['shares captured XML parser, native reader, indexed leaf data and face conventions','relies on previous full-leaf coverage and unaffected-face bounds','does not establish exact CAD, engineering tolerance, volume injectivity or physical calibration']}
(out/'support-inward-direct-witness-audit.json').write_text(json.dumps(result,indent=2)+'\n');print(json.dumps(result,indent=2))
