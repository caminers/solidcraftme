#!/usr/bin/env python3
"""Exhaustively check two retained sampled surface-distance witnesses."""
import argparse,collections,hashlib,importlib.util,json,math
from pathlib import Path
import numpy as np
ROOT=Path(__file__).resolve().parents[1];BASE=ROOT/'outputs/stage2-benchmarks';RECEIPT=BASE/'bracket-explicit-voxel-surface-samples-20261027.json';SURFACE=BASE/'spatial-surface-pair-bracket-hashchecked-20261027/surface.json';SERVICE=BASE/'bracket-index-voxel-explicit-grid-confirmed-20261027.json';HELPER=ROOT/'scripts/compare-whole-captured-surface.py'
spec=importlib.util.spec_from_file_location('helper',HELPER);h=importlib.util.module_from_spec(spec);spec.loader.exec_module(h)
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def main():
 p=argparse.ArgumentParser();p.add_argument('--output',type=Path,required=True);a=p.parse_args()
 if a.output.exists():raise ValueError('DESTINATION_EXISTS')
 r=json.loads(RECEIPT.read_bytes());surface=json.loads(SURFACE.read_bytes());service=json.loads(SERVICE.read_bytes())['result'];
 if r['surface_inspection_sha256']!=sha(SURFACE) or r['mesh_service_sha256']!=sha(SERVICE) or r['helper_sha256']!=sha(HELPER):raise ValueError('IDENTITY_MISMATCH')
 points=np.asarray(surface['points_m'])*1000.;source=points[np.asarray([t['vertices'] for t in surface['triangles']],dtype=int)];mesh=service['voxel']['mesh'];nodes=np.asarray(mesh['nodes_m'])*1000.;owners=collections.defaultdict(list);orders=((0,3,2,1),(4,5,6,7),(0,1,5,4),(1,2,6,5),(2,3,7,6),(3,0,4,7))
 for cell in mesh['cells']:
  for order in orders:
   face=[cell[i] for i in order];owners[tuple(sorted(face))].append(face)
 if any(len(v)>2 for v in owners.values()):raise ValueError('NONMANIFOLD')
 quads=nodes[np.asarray([v[0] for v in owners.values() if len(v)==1])];target=np.stack([quads[:,[0,1,2]],quads[:,[0,2,3]]],axis=1).reshape(-1,3,3)
 if len(source)!=r['captured_triangles'] or len(quads)!=r['voxel_exterior_quads']:raise ValueError('SURFACE_COUNT_MISMATCH')
 rows=[]
 for key,origin,dest in [('capture_to_voxel',source,target),('voxel_to_capture',target,source)]:
  point=np.asarray(r[key]['max_sample_point_mm']);dsource=float(h.closest_distances(point,origin).min());dist=float(h.closest_distances(point,dest).min());difference=abs(dist-r[key]['max_mm'])
  if not all(math.isfinite(x) for x in (dsource,dist,difference)) or dsource>1e-9 or difference>1e-10:raise ValueError('WITNESS_MISMATCH')
  rows.append({'direction':key,'point_mm':point.tolist(),'origin_surface_distance_mm':dsource,'exhaustive_target_distance_mm':dist,'reported_sample_distance_mm':r[key]['max_mm'],'difference_mm':difference,'origin_triangles_scanned':len(origin),'target_triangles_scanned':len(dest)})
 report={'status':'passed','witnesses':rows,'sample_receipt_sha256':sha(RECEIPT),'script_sha256':sha(Path(__file__)),'helper_sha256':sha(HELPER),'numpy_version':np.__version__,'limitations':['same floating nearest-triangle helper and same triangulated inputs','two sample points only, not a global maximum or certified distance bound','captured surface is not independent exact CAD and physical applicability is not assessed']}
 with a.output.open('x') as f:json.dump(report,f,indent=2);f.write('\n')
 print(json.dumps(report,indent=2))
if __name__=='__main__':main()
