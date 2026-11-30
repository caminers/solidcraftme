#!/usr/bin/env python3
"""Compare experimental projected ray boxes with exhaustive voxel predicates."""
import argparse,hashlib,json,math,sys
from pathlib import Path
import numpy as np
ROOT=Path(__file__).resolve().parents[1]
SRC=ROOT/'outputs/stage2-benchmarks/spatial-surface-pair-bracket-hashchecked-20261027/surface.json'
SOURCE_3MF=ROOT/'outputs/stage2-benchmarks/service-surface-pairs-20261027/bracket-surface.3mf'
SOURCE_RECEIPT=ROOT/'outputs/stage2-benchmarks/spatial-surface-pair-bracket-hashchecked-20261027/receipt.json'
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def main():
 p=argparse.ArgumentParser();p.add_argument('--output',type=Path,required=True);arg=p.parse_args()
 if arg.output.exists():raise ValueError('DESTINATION_EXISTS')
 surface=json.loads(SRC.read_bytes());receipt=json.loads(SOURCE_RECEIPT.read_bytes())
 if sha(SRC) not in json.dumps(receipt):raise ValueError('INSPECTION_IDENTITY_NOT_RECORDED')
 pts=np.array(surface['points_m'],dtype=np.float64);indices=np.array([t['vertices'] for t in surface['triangles']],dtype=np.int64)
 if len(indices)!=47806 or not np.isfinite(pts).all():raise ValueError('FIXTURE_SCOPE')
 tri=pts[indices];a=tri[:,0,:];e1=tri[:,1,:]-a;e2=tri[:,2,:]-a;scale=np.linalg.norm(e1,axis=1)*np.linalg.norm(e2,axis=1);lo=np.array(surface['bounds_min_m']);hi=np.array(surface['bounds_max_m']);weld=surface['weld_tolerance_m'];dirs=[[1.,.371,.529],[.317,1.,.613],[.719,.293,1.],[1.,-.447,.191]]
 centers=[]
 for spacing,limit in ((.01,None),(.002,128)):
  dims=np.ceil((hi-lo)/spacing).astype(int);count=int(np.prod(dims));selected=np.arange(count,dtype=np.int64) if limit is None else np.unique(np.linspace(0,count-1,limit,dtype=np.int64));actual=(hi-lo)/dims
  for q in selected:
   i=int(q%dims[0]);j=int((q//dims[0])%dims[1]);k=int(q//(dims[0]*dims[1]));centers.append((spacing,lo+(np.array([i,j,k])+.5)*actual))
 results=[]
 for d in dirs:
  direction=np.array(d);major=int(np.argmax(abs(direction)));axes=[i for i in range(3) if i!=major];ratio=direction[axes]/direction[major];projection=tri[:,:,axes]-tri[:,:,major,None]*ratio
  lower=projection.min(axis=1);upper=projection.max(axis=1);span=upper-lower
  h=np.cross(direction,e2);det=np.sum(e1*h,axis=1);valid=(scale!=0)&(np.abs(det)>1e-13*scale);inv=np.zeros_like(det);inv[valid]=1/det[valid]
  counts={'candidate':0,'possible':0,'relevant':0,'missed_relevant':0,'ambiguous_rays':0}
  for spacing,point in centers:
   projected=point[axes]-point[major]*ratio
   mag=np.maximum(np.maximum(np.abs(lower),np.abs(upper)),np.abs(projected));pad=1e-9*span+64*np.finfo(float).eps*mag+8*weld*(1+np.abs(ratio))
   candidate=np.all((lower-pad<=projected)&(projected<=upper+pad),axis=1)
   off=point-a;u=inv*np.sum(off*h,axis=1);q=np.cross(off,e1);v=inv*np.sum(q*direction,axis=1);distance=inv*np.sum(e2*q,axis=1)
   eligible=valid&(u>=-1e-10)&(u<=1+1e-10)&(v>=-1e-10)&(u+v<=1+1e-10)
   near=np.abs(distance)<=weld*4;edge=(u<=1e-10)|(v<=1e-10)|(1-u-v<=1e-10);relevant=eligible&(near|(distance>=0));ambiguous=eligible&(near|((distance>=0)&edge))
   missed=relevant&~candidate
   counts['candidate']+=int(candidate.sum());counts['possible']+=len(indices);counts['relevant']+=int(relevant.sum());counts['missed_relevant']+=int(missed.sum());counts['ambiguous_rays']+=int(ambiguous.any())
  counts['candidate_fraction']=counts['candidate']/counts['possible'];results.append({'direction':d,**counts})
 if len(centers)!=200:raise ValueError('CENTER_SAMPLE_COUNT')
 report={'status':'passed' if all(x['missed_relevant']==0 for x in results) else 'failed','centers':len(centers),'coarse_all':72,'finer_sample':128,'triangles':len(indices),'results':results,'inspection_sha256':sha(SRC),'source_3mf_sha256':sha(SOURCE_3MF),'source_receipt_sha256':sha(SOURCE_RECEIPT),'script_sha256':sha(Path(__file__)),'numpy_version':np.__version__,'python_version':sys.version,'limitations':['200 sampled rays per direction on one captured bracket; not all fine-grid rays','same f64 coordinates and same floating parity arithmetic, not independent exact geometry','padding is heuristic and not a formal conservative bound','counts triangle predicates not tree traversal or runtime','self-intersections, CAD fidelity, boundary transfer and physical qualification remain unresolved']}
 with arg.output.open('x') as out:json.dump(report,out,indent=2);out.write('\n')
 print(json.dumps(report,indent=2))
 if report['status']!='passed':raise SystemExit(1)
if __name__=='__main__':main()
