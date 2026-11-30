#!/usr/bin/env python3
"""Independently check voxel boundary incidence, area, centroid and moment."""
import argparse,collections,hashlib,json,math
from pathlib import Path
import numpy as np
ROOT=Path(__file__).resolve().parents[1];OUT=ROOT/'outputs/stage2-benchmarks'
CAP=OUT/'service-surface-pairs-20261027/bracket-capture.json';SVC=OUT/'bracket-index-voxel-explicit-grid-confirmed-20261027.json';REPORT=OUT/'bracket-index-voxel-boundaries-20261027.json';SURFACE=OUT/'spatial-surface-pair-bracket-hashchecked-20261027/surface.json';SOURCE=OUT/'service-surface-pairs-20261027/bracket-surface.3mf';PROV=OUT/'spatial-surface-pair-bracket-hashchecked-20261027/receipt.json'
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def main():
 p=argparse.ArgumentParser();p.add_argument('--output',type=Path,required=True);a=p.parse_args()
 if a.output.exists():raise ValueError('DESTINATION_EXISTS')
 r=json.loads(REPORT.read_bytes());svc=json.loads(SVC.read_bytes())['result'];cap=json.loads(CAP.read_bytes())['capture'];surface=json.loads(SURFACE.read_bytes());provenance=json.dumps(json.loads(PROV.read_bytes()))
 if r['source_sha256']!=sha(SOURCE) or svc['source_surface_sha256']!=sha(SOURCE) or r['mesh_sha256']!=svc['mesh_sha256'] or sha(SURFACE) not in provenance or sha(SOURCE) not in provenance:raise ValueError('SOURCE_IDENTITY')
 mesh=svc['voxel']['mesh'];nodes=np.asarray(mesh['nodes_m']);points=np.asarray(surface['points_m']);tris=surface['triangles'];counts=collections.Counter()
 order=[[0,1,2,3],[4,5,6,7],[0,1,5,4],[1,2,6,5],[2,3,7,6],[3,0,4,7]]
 for cell in mesh['cells']:
  for indices in order:counts[tuple(sorted(cell[i] for i in indices))]+=1
 results=[]
 for region in r['regions']:
  if 'error' in region:results.append({'name':region['name'],'status':'refused','error':region['error']});continue
  tag=region['face_index'];binding=[b for b in cap['face_map']['bindings'] if b['face_index']==tag and b['object_id']==svc['object_id'] and b['exact']]
  if len(binding)!=1:raise ValueError('FACE_IDENTITY')
  triangles=np.asarray([t['vertices'] for t in tris if t['face_index']==tag]);xyz=points[triangles];areas=np.linalg.norm(np.cross(xyz[:,1]-xyz[:,0],xyz[:,2]-xyz[:,0]),axis=1)/2;source_area=float(areas.sum());source_centroid=np.sum(areas[:,None]*xyz.mean(axis=1),axis=0)/source_area
  faces=region['faces'];keys=[tuple(sorted(face)) for face in faces]
  if len(set(keys))!=len(keys) or any(counts[k]!=1 for k in keys):raise ValueError('FACE_NOT_UNIQUE_EXTERIOR')
  q=nodes[np.asarray(faces)];qa=np.linalg.norm(np.cross(q[:,1]-q[:,0],q[:,3]-q[:,0]),axis=1);mapped_area=float(qa.sum());mapped_centroid=np.sum(qa[:,None]*q.mean(axis=1),axis=0)/mapped_area
  unique_nodes=len(set(i for face in faces for i in face));relative=abs(mapped_area/source_area-1)
  if abs(source_area-region['source_area_m2'])>1e-13*source_area or abs(mapped_area-region['mapped_area_m2'])>1e-13*mapped_area or not np.allclose(source_centroid,region['source_centroid_m'],atol=1e-14,rtol=0) or not np.allclose(mapped_centroid,region['mapped_centroid_m'],atol=1e-14,rtol=0) or abs(relative-region['relative_area_difference'])>1e-12 or unique_nodes!=region['unique_nodes']:raise ValueError('INDEPENDENT_AREA_MISMATCH')
  cases=[]
  for c in region['load_cases']:
   source_case=[v for v in cap['study']['load_cases'] if v['name']==c['name'] and v['region']==region['name']]
   if len(source_case)!=1 or source_case[0]['force_n']!=c['force_n']:raise ValueError('FORCE_IDENTITY')
   force=np.asarray(c['force_n']);sm=np.cross(source_centroid,force);dm=np.cross(mapped_centroid,force);rel=float(np.linalg.norm(sm-dm)/np.linalg.norm(sm))
   if not np.allclose(sm,c['source_moment_nm'],atol=1e-14,rtol=0) or not np.allclose(dm,c['mapped_moment_nm'],atol=1e-14,rtol=0) or abs(rel-c['moment_relative_difference'])>1e-12:raise ValueError('MOMENT_MISMATCH')
   cases.append({'name':c['name'],'source_moment_nm':sm.tolist(),'mapped_moment_nm':dm.tolist(),'relative_difference':rel})
  results.append({'name':region['name'],'source_area_m2':source_area,'mapped_area_m2':mapped_area,'relative_area_difference':relative,'unique_nodes':unique_nodes,'faces':len(faces),'cases':cases,'status':'matched_independent_recalculation'})
 if r['status']!='screens_failed_or_refused' or any(v['status']!='matched_independent_recalculation' for v in results):raise ValueError('UNEXPECTED_SCREEN_OR_REGION')
 report={'status':'passed_for_independent_recalculation','results':results,'probe_report_sha256':sha(REPORT),'service_output_sha256':sha(SVC),'surface_inspection_sha256':sha(SURFACE),'capture_sha256':sha(CAP),'script_sha256':sha(Path(__file__)),'numpy_version':np.__version__,'limitations':['shared captured triangulation, voxel mesh, face tags and selected faces','exterior incidence and aggregate force/moment checks are not geometric coverage or independent CAD proof','same force normalization model; no nodal transfer or physical validation']}
 with a.output.open('x') as f:json.dump(report,f,indent=2);f.write('\n')
 print(json.dumps(report,indent=2))
if __name__=='__main__':main()
