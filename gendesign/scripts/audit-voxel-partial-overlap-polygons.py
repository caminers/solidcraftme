#!/usr/bin/env python3
"""Independent polygon union/intersection check of the partial-face study."""
import argparse,hashlib,json,math
from pathlib import Path
import numpy as np
import shapely
from shapely.geometry import Polygon
ROOT=Path(__file__).resolve().parents[1];RUN=ROOT/'outputs/stage2-benchmarks/bracket-index-voxel-partial-overlap-20261027'
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def main():
 p=argparse.ArgumentParser();p.add_argument('--output',type=Path,required=True);p.add_argument('--run',type=Path,default=RUN);a=p.parse_args()
 if a.output.exists():raise ValueError('DESTINATION_EXISTS')
 receipt=json.loads((a.run/'receipt.json').read_bytes());results=[]
 for rec in receipt['results']:
  if rec['status']!='computed':raise ValueError('MISSING_TRANSFER')
  inp=a.run/(rec['name']+'-input.json');out=a.run/(rec['name']+'-result.json')
  if sha(inp)!=rec['input_sha256'] or sha(out)!=rec['result_sha256']:raise ValueError('INPUT_IDENTITY')
  data=json.loads(inp.read_bytes());r=json.loads(out.read_bytes());load=data['load'];nodes=np.asarray(data['mesh']['nodes_m']);origin=np.asarray(load['plane_origin_m']);u=np.asarray(load['plane_u']);v=np.asarray(load['plane_v']);project=lambda q:[float(np.dot(np.asarray(q)-origin,u)),float(np.dot(np.asarray(q)-origin,v))]
  source=[Polygon([project(p) for p in tri]) for tri in load['source_triangles_m']];target=[Polygon([project(nodes[i]) for i in face]) for face in load['faces']]
  if any(not g.is_valid or g.area<=0 or not math.isfinite(g.area) for g in source+target):raise ValueError('INVALID_POLYGON')
  su=shapely.union_all(source);tu=shapely.union_all(target);intersection=su.intersection(tu)
  source_sum=sum(g.area for g in source);mesh_sum=sum(g.area for g in target);sa=su.area;ma=tu.area;ov=intersection.area
  if sa<=0 or ov<=0 or source_sum-sa>1e-12 or mesh_sum-ma>1e-12:raise ValueError('OVERLAPPING_INPUT_POLYGONS')
  def centroid3(g):return origin+u*g.centroid.x+v*g.centroid.y
  force=np.asarray(load['resultant_n']);scaled=force*(ov/sa);moment_origin=np.asarray(load['moment_origin_m']);source_m=np.cross(centroid3(su)-moment_origin,force);mapped_m=np.cross(centroid3(intersection)-moment_origin,scaled)
  ae=max(abs(sa-r['source_area_m2']),abs(ma-r['mesh_area_m2']),abs(ov-r['overlap_area_m2']));fe=float(np.linalg.norm(scaled-np.asarray(r['transferred_force_n'])));me=float(np.linalg.norm(mapped_m-np.asarray(r['transferred_moment_nm'])));se=float(np.linalg.norm(source_m-np.asarray(r['source_moment_nm'])))
  passed=all(math.isfinite(x) for x in (ae,fe,me,se)) and ae<=1e-12 and fe<=1e-8 and me<=1e-10 and se<=1e-10
  results.append({'name':rec['name'],'source_area_m2':sa,'mesh_area_m2':ma,'intersection_area_m2':ov,'source_overlap_sum_difference_m2':source_sum-sa,'mesh_overlap_sum_difference_m2':mesh_sum-ma,'area_absolute_difference_m2':ae,'force_absolute_difference_n':fe,'mapped_moment_absolute_difference_nm':me,'source_moment_absolute_difference_nm':se,'passed':passed})
 report={'status':'passed' if all(v['passed'] for v in results) else 'failed','results':results,'probe_receipt_sha256':sha(a.run/'receipt.json'),'script_sha256':sha(Path(__file__)),'shapely_version':shapely.__version__,'thresholds':{'area_m2':1e-12,'force_n':1e-8,'moment_nm':1e-10},'limitations':['floating unsnapped polygon calculations on the same captured triangles and selected mesh faces','aggregate force/moment only; does not verify nodal force distribution or support constraints','no independent CAD, index conservativeness or physical validation']}
 with a.output.open('x') as f:json.dump(report,f,indent=2);f.write('\n')
 print(json.dumps(report,indent=2))
 if report['status']!='passed':raise SystemExit(1)
if __name__=='__main__':main()
