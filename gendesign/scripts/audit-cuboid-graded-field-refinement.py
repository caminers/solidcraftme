#!/usr/bin/env python3
"""Scalar independent aggregation of the retained graded 8-to-16 field difference."""
import argparse,hashlib,importlib.util,json,math
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
SOURCE=ROOT/'scripts/compare-cuboid-graded-field-refinement.py';PRIOR=ROOT/'outputs/stage2-benchmarks/cuboid-graded-orthotropic-field-refinement-20261027.json'
spec=importlib.util.spec_from_file_location('graded',SOURCE);m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m)
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def main():
 p=argparse.ArgumentParser();p.add_argument('--output',type=Path,required=True);a=p.parse_args()
 if a.output.exists():raise ValueError('DESTINATION_EXISTS')
 prior=json.loads(PRIOR.read_bytes())
 if prior['script_sha256']!=sha(SOURCE):raise ValueError('SOURCE_MISMATCH')
 cp,coarse,cid=m.read(8);fp,fine,fid=m.read(16);g=(1-1/math.sqrt(3))/2;gp=(g,1-g);results=[]
 if prior['manifest_sha256']['8']!=cid or prior['manifest_sha256']['16']!=fid:raise ValueError('BUNDLE_MISMATCH')
 for name in ('strain','stress'):
  num=0.;den=0.
  for z in range(16):
   for y in range(16):
    for x in range(16):
     xyz=(x,y,z);parent=(x//2,y//2,z//2);volume=math.prod(float(fp[k][xyz[k]+1]-fp[k][xyz[k]]) for k in range(3))
     for a1 in range(2):
      for b in range(2):
       for c in range(2):
        weight=[]
        for k,q in enumerate((a1,b,c)):
         point=float(fp[k][xyz[k]]+gp[q]*(fp[k][xyz[k]+1]-fp[k][xyz[k]]));lo=float(cp[k][parent[k]]);hi=float(cp[k][parent[k]+1]);t=(point-lo)/(hi-lo)
         weight.append(((1-g-t)/(1-2*g),(t-g)/(1-2*g)))
        for comp in range(6):
         estimate=0.
         for i in range(2):
          for j in range(2):
           for k in range(2):estimate+=weight[0][i]*weight[1][j]*weight[2][k]*float(coarse[name][parent[2],parent[1],parent[0],i,j,k,comp])
         actual=float(fine[name][z,y,x,a1,b,c,comp]);num+=(estimate-actual)**2*volume;den+=actual*actual*volume
  value=math.sqrt(num/den);reference=next(x for x in prior['results'] if x['from']==8 and x['field']==name)['graded_relative_l2']
  if not math.isfinite(value) or abs(value-reference)>1e-12:raise ValueError('CROSS_CHECK_MISMATCH')
  results.append({'field':name,'scalar_relative_l2':value,'tensor_relative_l2':reference,'absolute_difference':abs(value-reference)})
 report={'status':'passed','results':results,'script_sha256':sha(Path(__file__)),'source_sha256':sha(SOURCE),'prior_sha256':sha(PRIOR),'limitations':['same retained mesh, field parsing, conventions and Gauss ordering','only 8-to-16 pair independently aggregated','not a continuum error bound or physical qualification']}
 with a.output.open('x') as f:json.dump(report,f,indent=2);f.write('\n')
 print(json.dumps(report,indent=2))
if __name__=='__main__':main()
