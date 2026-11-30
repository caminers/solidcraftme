#!/usr/bin/env python3
"""Use all coplanar voxel faces for captured bracket patch overlap diagnostics."""
import argparse,collections,hashlib,json,math,subprocess
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];OUT=ROOT/'outputs/stage2-benchmarks'
CAP=OUT/'service-surface-pairs-20261027/bracket-capture.json';SVC=OUT/'bracket-index-voxel-explicit-grid-confirmed-20261027.json';INS=OUT/'spatial-surface-pair-bracket-hashchecked-20261027/surface.json';SRC=OUT/'service-surface-pairs-20261027/bracket-surface.3mf';PROV=OUT/'spatial-surface-pair-bracket-hashchecked-20261027/receipt.json';PROBE=Path('/tmp/gendesign-stage2-fresh-20261026/release/examples/planar_overlap_probe')
def sha(path):return hashlib.sha256(path.read_bytes()).hexdigest()
def main():
 p=argparse.ArgumentParser();p.add_argument('--output',type=Path,required=True);p.add_argument('--service-output',type=Path,default=SVC);a=p.parse_args();a.output.mkdir(exist_ok=False)
 capture=json.loads(CAP.read_bytes())['capture'];service=json.loads(a.service_output.read_bytes())['result'];surface=json.loads(INS.read_bytes());prov=json.dumps(json.loads(PROV.read_bytes()))
 if service['source_surface_sha256']!=sha(SRC) or sha(SRC) not in prov or sha(INS) not in prov or service['project_id']!=capture['study']['project_id'] or service['analysis_admitted'] is not False:raise ValueError('SOURCE_IDENTITY')
 mesh=service['voxel']['mesh'];nodes=mesh['nodes_m'];points=surface['points_m'];triangles=surface['triangles'];owners=collections.defaultdict(list);orders=((0,3,2,1),(4,5,6,7),(0,1,5,4),(1,2,6,5),(2,3,7,6),(3,0,4,7))
 for cell in mesh['cells']:
  for order in orders:
   face=[cell[i] for i in order];owners[tuple(sorted(face))].append(face)
 exterior=[v[0] for v in owners.values() if len(v)==1];results=[]
 for region in capture['study']['regions']:
  binding=[x for x in capture['face_map']['bindings'] if x['body']==region['body'] and x['face']==region['face'] and x['exact'] and x['object_id']==service['object_id']]
  if len(binding)!=1:raise ValueError('BOUNDARY_IDENTITY')
  tag=binding[0]['face_index'];source=[[points[i] for i in t['vertices']] for t in triangles if t['face_index']==tag]
  if not source:raise ValueError('SOURCE_FACE_MISSING')
  flattened=[p for tri in source for p in tri];ranges=[max(v[i] for v in flattened)-min(v[i] for v in flattened) for i in range(3)];axes=[i for i,v in enumerate(ranges) if v<=1e-9]
  if len(axes)!=1:raise ValueError('SOURCE_FACE_NOT_AXIS_PLANAR')
  axis=axes[0];plane=sum(v[axis] for v in flattened)/len(flattened);faces=[face for face in exterior if all(abs(nodes[i][axis]-plane)<=1e-9 for i in face)]
  if not faces:raise ValueError('NO_COPLANAR_EXTERIOR_FACES')
  axis2=[i for i in range(3) if i!=axis];u=[0.,0.,0.];v=[0.,0.,0.];u[axis2[0]]=1.;v[axis2[1]]=1.;origin=[0.,0.,0.];origin[axis]=plane
  cases=[c for c in capture['study']['load_cases'] if c['region']==region['name'] and any(c['force_n'])];force=cases[0]['force_n'] if cases else [1.,0.,0.]
  if len(cases)>1:raise ValueError('MULTIPLE_LOADS_UNSUPPORTED_FOR_DIAGNOSTIC')
  request={'mesh':mesh,'load':{'faces':faces,'source_triangles_m':source,'plane_origin_m':origin,'plane_u':u,'plane_v':v,'plane_tolerance_m':1e-9,'resultant_n':force,'moment_origin_m':[0.,0.,0.]}}
  inp=a.output/(region['name']+'-input.json');inp.write_text(json.dumps(request,separators=(',',':'),allow_nan=False));result_path=a.output/(region['name']+'-result.json');proc=subprocess.run([str(PROBE),str(inp)],capture_output=True,text=True,timeout=180)
  if proc.returncode:
   result_path.write_text(json.dumps({'status':'refused','error':proc.stderr.strip()},indent=2)+'\n');results.append({'name':region['name'],'status':'refused','error':proc.stderr.strip(),'faces':len(faces)});continue
  result=json.loads(proc.stdout);result_path.write_text(json.dumps(result,indent=2)+'\n');norm=lambda x:math.sqrt(sum(v*v for v in x));force_error=norm([x-y for x,y in zip(result['transferred_force_n'],result['source_force_n'])])/norm(result['source_force_n']);ref=norm(result['source_moment_nm']);moment_error=norm([x-y for x,y in zip(result['transferred_moment_nm'],result['source_moment_nm'])])/ref if ref>1e-20 else None
  coverage=result['face_coverage'];partial=sum(1 for x in coverage if 0<x['overlap_area_m2']<x['mesh_area_m2']*(1-1e-10));disjoint=sum(1 for x in coverage if x['overlap_area_m2']==0)
  screen=result['uncovered_fraction']<=.01 and (result['excess_mesh_fraction']<=.01 if not cases else force_error<=1e-6 and moment_error is not None and moment_error<=1e-6)
  results.append({'name':region['name'],'status':'computed','face_index':tag,'faces':len(faces),'source_triangles':len(source),'partial_faces':partial,'disjoint_faces':disjoint,'uncovered_fraction':result['uncovered_fraction'],'excess_mesh_fraction':result['excess_mesh_fraction'],'relative_force_error':force_error,'relative_moment_error':moment_error,'screen_passed':screen,'input_sha256':sha(inp),'result_sha256':sha(result_path)})
 report={'status':'passed' if all(v.get('screen_passed') for v in results) else 'failed_or_refused','results':results,'service_output_sha256':sha(a.service_output),'capture_sha256':sha(CAP),'inspection_sha256':sha(INS),'probe_sha256':sha(PROBE),'script_sha256':sha(Path(__file__)),'limitations':['captured triangles are not independently certified CAD','same mesh and indexed voxel classification','load not renormalized to mask uncovered source','support unit resultant is diagnostic; constraining partial faces or nodes is not qualified','no physical calibration or production admission']}
 (a.output/'receipt.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
if __name__=='__main__':main()
