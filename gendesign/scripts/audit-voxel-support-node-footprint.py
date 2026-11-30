#!/usr/bin/env python3
"""Measure support candidate-node distances from the source polygon union."""
import argparse,hashlib,json,math
from pathlib import Path
import numpy as np,shapely
from shapely.geometry import Point,Polygon
ROOT=Path(__file__).resolve().parents[1];RUN=ROOT/'outputs/stage2-benchmarks/bracket-index-voxel-partial-overlap-20261027'
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def main():
 p=argparse.ArgumentParser();p.add_argument('--output',type=Path,required=True);p.add_argument('--run',type=Path,default=RUN);a=p.parse_args()
 if a.output.exists():raise ValueError('DESTINATION_EXISTS')
 receipt=json.loads((a.run/'receipt.json').read_bytes());rec=next(v for v in receipt['results'] if v['name']=='support');inp=a.run/'support-input.json';result=a.run/'support-result.json'
 if rec['status']!='computed' or sha(inp)!=rec['input_sha256'] or sha(result)!=rec['result_sha256']:raise ValueError('INPUT_IDENTITY')
 data=json.loads(inp.read_bytes());load=data['load'];nodes=np.asarray(data['mesh']['nodes_m']);origin=np.asarray(load['plane_origin_m']);u=np.asarray(load['plane_u']);v=np.asarray(load['plane_v']);project=lambda q:(float(np.dot(np.asarray(q)-origin,u)),float(np.dot(np.asarray(q)-origin,v)))
 polygons=[Polygon([project(p) for p in tri]) for tri in load['source_triangles_m']]
 if any(not x.is_valid or x.area<=0 for x in polygons):raise ValueError('SOURCE_INVALID')
 source=shapely.union_all(polygons);indices=sorted(set(i for face in load['faces'] for i in face));rows=[]
 for i in indices:
  point=Point(project(nodes[i]));d=float(source.distance(point))
  if not math.isfinite(d):raise ValueError('DISTANCE_INVALID')
  rows.append({'node':i,'distance_m':d})
 maximum=max(rows,key=lambda x:x['distance_m']);report={'status':'measured_not_qualified','nodes':len(rows),'distance_zero_count':sum(x['distance_m']==0 for x in rows),'over_1e-9_m_count':sum(x['distance_m']>1e-9 for x in rows),'maximum_distance_m':maximum['distance_m'],'maximum_node':maximum['node'],'rows':rows,'input_sha256':sha(inp),'probe_receipt_sha256':sha(a.run/'receipt.json'),'script_sha256':sha(Path(__file__)),'shapely_version':shapely.__version__,'limitations':['unsnapped floating planar distance to captured triangulation','does not prove CAD or fixity suitability','all candidates included, including partial faces','1e-9 m is a diagnostic threshold only']}
 with a.output.open('x') as f:json.dump(report,f,indent=2);f.write('\n')
 print(json.dumps({k:v for k,v in report.items() if k!='rows'},indent=2))
if __name__=='__main__':main()
