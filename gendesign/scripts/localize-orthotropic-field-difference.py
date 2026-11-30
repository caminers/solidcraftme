#!/usr/bin/env python3
"""Localize retained orthotropic cuboid field differences with tensor contractions."""
import argparse,hashlib,importlib.util,json,math,sys
from pathlib import Path
import numpy as np
ROOT=Path(__file__).resolve().parents[1]
SRC=ROOT/'scripts/compare-cuboid-orthotropic-field-refinement.py'
PRIOR=ROOT/'outputs/stage2-benchmarks/cuboid-orthotropic-field-refinement-20261027.json'
spec=importlib.util.spec_from_file_location('prior',SRC);m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m)
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def main():
 p=argparse.ArgumentParser();p.add_argument('--output',type=Path,required=True);args=p.parse_args()
 if args.output.exists():raise ValueError('DESTINATION_EXISTS')
 prior=json.loads(PRIOR.read_bytes())
 if prior['script_sha256']!=sha(SRC):raise ValueError('PRIOR_SCRIPT_IDENTITY')
 fields={};ids={}
 for n in (8,16,32):
  values,ids[n]=m.read(n);fields[n]={k:np.asarray(v,dtype=np.float64).reshape((n,n,n,2,2,2,6)) for k,v in values.items()}
  if prior['bundle_manifest_sha256'][str(n)]!=ids[n]:raise ValueError('BUNDLE_IDENTITY')
 g=(1-1/math.sqrt(3))/2;gp=(g,1-g);results=[]
 for n in (8,16):
  size=2*n;parity=np.arange(size)%2;ind=np.arange(size)//2;z,y,x=np.indices((size,size,size));near_z=z<size//4;near_y=y<size//4
  weights=[]
  for q in gp:
   t=(parity+q)/2;weights.append(np.column_stack(((1-g-t)/(1-2*g),(t-g)/(1-2*g))))
  for name in ('strain','stress'):
   coarse=fields[n][name][ind[:,None,None],ind[None,:,None],ind[None,None,:]];fine=fields[size][name];err=np.zeros((size,size,size));den=0.
   for a in range(2):
    for b in range(2):
     for c in range(2):
      interp=np.einsum('zyxijkq,xi,yj,zk->zyxq',coarse,weights[a],weights[b],weights[c],optimize=True)
      actual=fine[:,:,:,a,b,c,:];err+=np.sum((interp-actual)**2,axis=-1);den+=float(np.sum(actual*actual))
   total=float(err.sum());relative=math.sqrt(total/den)
   expected=next(v for v in prior['results'] if v['from']==n)['relative_l2'][name]
   if not math.isfinite(relative) or den<=0 or total<=0 or abs(relative-expected)>1e-12:raise ValueError('SCALAR_COMPARISON_MISMATCH')
   groups=[]
   for fixed in (False,True):
    for loaded in (False,True):
     mask=(near_z==fixed)&(near_y==loaded);groups.append({'near_fixed_z':fixed,'near_loaded_y':loaded,'cell_count':int(mask.sum()),'volume_fraction':float(mask.mean()),'squared_difference_fraction':float(err[mask].sum()/total)})
   zi,yi,xi=np.unravel_index(int(np.argmax(err)),err.shape)
   results.append({'from':n,'to':size,'field':name,'relative_l2':relative,'scalar_relative_l2':expected,'groups':groups,'largest_cell_index_xyz':[int(xi),int(yi),int(zi)],'largest_cell_squared_difference_fraction':float(err[zi,yi,xi]/total)})
 report={'status':'passed','results':results,'prior_sha256':sha(PRIOR),'prior_script_sha256':sha(SRC),'script_sha256':sha(Path(__file__)),'numpy_version':np.__version__,'python_version':sys.version,'limitations':['same retained fields, indexed mesh and Gauss ordering as scalar implementation','first-quarter regions are descriptive, not engineering acceptance criteria','no proof of singularity, continuum error, peak convergence or physical applicability']}
 with args.output.open('x') as f:json.dump(report,f,indent=2);f.write('\n')
 print(json.dumps(report,indent=2))
if __name__=='__main__':main()
