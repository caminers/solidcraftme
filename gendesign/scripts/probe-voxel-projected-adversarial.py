#!/usr/bin/env python3
"""Adversarial single-triangle checks of the proposed projected ray boxes."""
import argparse,hashlib,json,math
from collections import Counter
from pathlib import Path
import numpy as np
ROOT=Path(__file__).resolve().parents[1];SRC=ROOT/'scripts/probe-voxel-projected-broadphase.py'
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def main():
 p=argparse.ArgumentParser();p.add_argument('--output',type=Path,required=True);a=p.parse_args()
 if a.output.exists():raise ValueError('DESTINATION_EXISTS')
 rng=np.random.default_rng(231027);dirs=np.array([[1.,.371,.529],[.317,1.,.613],[.719,.293,1.],[1.,-.447,.191]]);counts=Counter();examples=[];weld=1e-9
 for _ in range(10000):
  d=dirs[int(rng.integers(4))];length=10.**rng.uniform(-5,1);offset=10.**rng.uniform(-6,8);a0=rng.uniform(-1,1,3)*offset;basis=rng.normal(size=3);basis/=np.linalg.norm(basis);normal=rng.normal(size=3);normal/=np.linalg.norm(normal)
  if rng.random()<.5:e1=length*basis
  else:e1=length*(d+10.**rng.uniform(-13,-7)*basis)
  e2=length*normal;tri=np.array([a0,a0+e1,a0+e2]);e1=tri[1]-tri[0];e2=tri[2]-tri[0];h=np.cross(d,e2);det=np.dot(e1,h);scale=np.linalg.norm(e1)*np.linalg.norm(e2)
  if scale==0 or abs(det)<=1e-13*scale:counts['degenerate_or_parallel_skipped']+=1;continue
  u=float(rng.choice([-1e-10,-1e-11,0.,1e-11,.1,.49999999999,.9,1.-1e-11]));v=float(rng.choice([-1e-10,-1e-11,0.,1e-11,.1,1.-u,1.-u+1e-11]));distance=float(rng.choice([-1e-9,0.,1e-9,1e-7,.01,1.]))*length
  point=tri[0]+u*e1+v*e2-distance*d;off=point-tri[0];inv=1./det;uu=inv*np.dot(off,h);q=np.cross(off,e1);vv=inv*np.dot(d,q);dist=inv*np.dot(e2,q)
  if not (-1e-10<=uu<=1+1e-10 and vv>=-1e-10 and uu+vv<=1+1e-10):counts['outside_predicate']+=1;continue
  near=abs(dist)<=4*weld;edge=uu<=1e-10 or vv<=1e-10 or 1-uu-vv<=1e-10
  if not near and dist<0:counts['behind_ray']+=1;continue
  counts['relevant']+=1
  if near:counts['near_surface']+=1
  if edge and dist>=0:counts['edge_ambiguous']+=1
  major=int(np.argmax(abs(d)));axes=[i for i in range(3) if i!=major];ratio=d[axes]/d[major];projection=tri[:,axes]-tri[:,major,None]*ratio;lower=projection.min(axis=0);upper=projection.max(axis=0);point_proj=point[axes]-point[major]*ratio;mag=np.maximum(np.maximum(abs(lower),abs(upper)),abs(point_proj));pad=1e-9*(upper-lower)+64*np.finfo(float).eps*mag+8*weld*(1+abs(ratio));candidate=bool(np.all((lower-pad<=point_proj)&(point_proj<=upper+pad)))
  if not candidate:
   counts['missed_relevant']+=1
   if len(examples)<5:examples.append({'triangle':tri.tolist(),'point':point.tolist(),'direction':d.tolist(),'u':uu,'v':vv,'distance':dist,'near':near,'edge':edge,'padding':pad.tolist()})
 report={'status':'passed' if not counts['missed_relevant'] else 'failed','seed':231027,'cases':10000,'counts':dict(counts),'first_misses':examples,'script_sha256':sha(Path(__file__)),'prototype_sha256':sha(SRC),'numpy_version':np.__version__,'limitations':['single triangle tests and heuristic numerical padding','does not prove broadphase is conservative','not a CAD or analysis qualification']}
 with a.output.open('x') as out:json.dump(report,out,indent=2);out.write('\n')
 print(json.dumps(report,indent=2))
 if report['status']!='passed':raise SystemExit(1)
if __name__=='__main__':main()
