#!/usr/bin/env python3
"""Bidirectional sampled distances between a captured surface and voxel exterior."""
import argparse,collections,hashlib,importlib.util,json,math
from pathlib import Path
import numpy as np
ROOT=Path(__file__).resolve().parents[1];BASE=ROOT/'outputs/stage2-benchmarks'
SURFACE=BASE/'spatial-surface-pair-bracket-hashchecked-20261027/surface.json';PROV=BASE/'spatial-surface-pair-bracket-hashchecked-20261027/receipt.json';SOURCE=BASE/'service-surface-pairs-20261027/bracket-surface.3mf';SERVICE=BASE/'bracket-index-voxel-explicit-grid-confirmed-20261027.json';GRID=BASE/'bracket-index-voxel-explicit-grid-receipt-20261027.json';HELPER=ROOT/'scripts/compare-whole-captured-surface.py'
spec=importlib.util.spec_from_file_location('distance_helper',HELPER);helper=importlib.util.module_from_spec(spec);spec.loader.exec_module(helper)
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def main():
 p=argparse.ArgumentParser();p.add_argument('--output',type=Path,required=True);args=p.parse_args()
 if args.output.exists():raise ValueError('DESTINATION_EXISTS')
 surface=json.loads(SURFACE.read_bytes());provenance=json.dumps(json.loads(PROV.read_bytes()));service=json.loads(SERVICE.read_bytes())['result'];grid=json.loads(GRID.read_bytes())
 if sha(SOURCE) not in provenance or sha(SURFACE) not in provenance or service['source_surface_sha256']!=sha(SOURCE) or grid['sha256']['service_output']!=sha(SERVICE) or grid['analysis_admitted'] is not False:raise ValueError('INPUT_IDENTITY')
 points=np.asarray(surface['points_m'],dtype=float)*1000.;captured=points[np.asarray([t['vertices'] for t in surface['triangles']],dtype=int)];mesh=service['voxel']['mesh'];nodes=np.asarray(mesh['nodes_m'],dtype=float)*1000.;orders=((0,3,2,1),(4,5,6,7),(0,1,5,4),(1,2,6,5),(2,3,7,6),(3,0,4,7));owners=collections.defaultdict(list)
 for cell in mesh['cells']:
  for order in orders:
   face=[cell[i] for i in order];owners[tuple(sorted(face))].append(face)
 if any(len(v)>2 for v in owners.values()):raise ValueError('NONMANIFOLD_FACE')
 faces=[v[0] for v in owners.values() if len(v)==1];quads=nodes[np.asarray(faces)]
 for q in quads:
  axes=[i for i in range(3) if max(q[:,i])-min(q[:,i])<=1e-10]
  if len(axes)!=1 or np.linalg.norm(q[0]+q[2]-q[1]-q[3])>1e-10:raise ValueError('FACE_NOT_RECTANGULAR')
  active=[i for i in range(3) if i!=axes[0]]
  if any(len(set(q[:,axis]))!=2 for axis in active):raise ValueError('FACE_NOT_RECTANGULAR')
 meshtri=np.stack([quads[:,[0,1,2]],quads[:,[0,2,3]]],axis=1).reshape(-1,3,3)
 control=np.array([[[0.,0.,0.],[1.,0.,0.],[0.,1.,0.]]]);assert abs(float(helper.closest_distances(np.array([.2,.2,2.]),control)[0])-2.)<1e-14
 cap_samples,cap_area=helper.samples(captured,20261027);mesh_samples,mesh_area=helper.samples(meshtri,20261028)
 one=helper.measure(cap_samples,meshtri);two=helper.measure(mesh_samples,captured)
 result={'status':'measured_not_qualified','captured_triangles':len(captured),'voxel_exterior_quads':len(quads),'voxel_triangles':len(meshtri),'captured_area_mm2':cap_area,'voxel_exterior_area_mm2':mesh_area,'capture_to_voxel':one,'voxel_to_capture':two,'seeds':[20261027,20261028],'surface_inspection_sha256':sha(SURFACE),'source_3mf_sha256':sha(SOURCE),'mesh_service_sha256':sha(SERVICE),'grid_receipt_sha256':sha(GRID),'helper_sha256':sha(HELPER),'script_sha256':sha(Path(__file__)),'limitations':['sampled maxima are not whole-surface error bounds','floating nearest-triangle calculations and only eight exhaustive spot checks per direction','captured triangulation is not exact CAD','no engineering tolerance, boundary, index-conservativeness or physical qualification']}
 with args.output.open('x') as f:json.dump(result,f,indent=2);f.write('\n')
 print(json.dumps(result,indent=2))
if __name__=='__main__':main()
