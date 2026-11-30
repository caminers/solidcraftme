#!/usr/bin/env python3
"""Report floating nearest-triangle distances for retained ambiguous centers."""
import argparse,hashlib,json,math,sys
from pathlib import Path
import numpy as np
ROOT=Path(__file__).resolve().parents[1]
AUDIT=ROOT/'outputs/stage2-benchmarks/bracket-voxel-index-full-grid-2mm-points-20261027.json'
SURFACE=ROOT/'outputs/stage2-benchmarks/spatial-surface-pair-bracket-hashchecked-20261027/surface.json'
SOURCE=ROOT/'outputs/stage2-benchmarks/service-surface-pairs-20261027/bracket-surface.3mf'
PROVENANCE=ROOT/'outputs/stage2-benchmarks/spatial-surface-pair-bracket-hashchecked-20261027/receipt.json'
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def distances(point,t):
 a,b,c=t[:,0],t[:,1],t[:,2];ab=b-a;ac=c-a;ap=point-a
 aa=np.einsum('ij,ij->i',ab,ab);bb=np.einsum('ij,ij->i',ab,ac);cc=np.einsum('ij,ij->i',ac,ac);pa=np.einsum('ij,ij->i',ap,ab);pc=np.einsum('ij,ij->i',ap,ac);den=aa*cc-bb*bb
 if np.any(den<=0) or not np.isfinite(den).all():raise ValueError('TRIANGLE_DEGENERATE')
 u=(pa*cc-pc*bb)/den;v=(pc*aa-pa*bb)/den;projection=a+u[:,None]*ab+v[:,None]*ac;delta=projection-point;d2=np.einsum('ij,ij->i',delta,delta);d2[(u<0)|(v<0)|(u+v>1)]=np.inf
 for x,y in ((a,b),(b,c),(c,a)):
  edge=y-x;length=np.einsum('ij,ij->i',edge,edge);q=np.clip(np.einsum('ij,ij->i',point-x,edge)/length,0.,1.);delta=x+q[:,None]*edge-point;d2=np.minimum(d2,np.einsum('ij,ij->i',delta,delta))
 return np.sqrt(np.maximum(d2,0.))
def main():
 p=argparse.ArgumentParser();p.add_argument('--output',type=Path,required=True);args=p.parse_args()
 if args.output.exists():raise ValueError('DESTINATION_EXISTS')
 audit=json.loads(AUDIT.read_bytes());surface=json.loads(SURFACE.read_bytes())
 if audit['source_surface_sha256']!=sha(SOURCE) or sha(SURFACE) not in json.dumps(json.loads(PROVENANCE.read_bytes())) or sha(SOURCE) not in json.dumps(json.loads(PROVENANCE.read_bytes())) or audit['problem_centers']!=len(audit['problem_points']) or audit['problem_centers']>64:raise ValueError('INPUT_IDENTITY_OR_TRUNCATED')
 points=np.array(surface['points_m']);tri=points[np.array([t['vertices'] for t in surface['triangles']],dtype=int)];result=[]
 for entry in audit['problem_points']:
  d=distances(np.array(entry['point_m']),tri);idx=int(np.argmin(d));value=float(d[idx])
  if not math.isfinite(value):raise ValueError('DISTANCE_INVALID')
  result.append({**entry,'nearest_triangle':idx,'nearest_triangle_face_tag':surface['triangles'][idx]['face_index'],'nearest_distance_m':value,'within_weld_tolerance':value<=surface['weld_tolerance_m']})
 test=np.array([[[0.,0.,0.],[1.,0.,0.],[0.,1.,0.]]]);assert abs(float(distances(np.array([.25,.25,2.]),test)[0])-2)<1e-14;assert abs(float(distances(np.array([2.,0.,0.]),test)[0])-1)<1e-14
 report={'status':'passed','count':len(result),'within_weld_tolerance_count':sum(v['within_weld_tolerance'] for v in result),'min_distance_m':min(v['nearest_distance_m'] for v in result),'max_distance_m':max(v['nearest_distance_m'] for v in result),'points':result,'audit_sha256':sha(AUDIT),'surface_inspection_sha256':sha(SURFACE),'source_surface_sha256':sha(SOURCE),'script_sha256':sha(Path(__file__)),'numpy_version':np.__version__,'python_version':sys.version,'limitations':['floating point nearest-triangle distances, not certified bounds','captured tessellation rather than independently certified CAD','common source representation and one bracket','proximity does not resolve inside/outside or physical applicability']}
 with args.output.open('x') as f:json.dump(report,f,indent=2);f.write('\n')
 print(json.dumps(report,indent=2))
if __name__=='__main__':main()
