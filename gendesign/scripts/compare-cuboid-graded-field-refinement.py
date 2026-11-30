#!/usr/bin/env python3
"""Compare nested graded fields at fine Gauss points with physical volume weights."""
import argparse,hashlib,importlib.util,json,math,subprocess,sys
from pathlib import Path
import numpy as np
ROOT=Path(__file__).resolve().parents[1]
RUN=ROOT/'outputs/stage2-benchmarks/cuboid-graded-orthotropic-refinement-20261027'
CLI=Path('/tmp/gendesign-stage2-fresh-20261026/release/gendesign')
HELPER=ROOT/'scripts/compare-distinct-orthotropic-mfem-fields.py'
UNIFORM=ROOT/'outputs/stage2-benchmarks/cuboid-orthotropic-field-refinement-20261027.json'
spec=importlib.util.spec_from_file_location('helper',HELPER);helper=importlib.util.module_from_spec(spec);spec.loader.exec_module(helper)
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def read(n):
 bundle=RUN/f'bundle-{n}';manifest=json.loads((bundle/'manifest.json').read_bytes());raw=(bundle/'blobs'/manifest['base_input_sha256']).read_bytes()
 if hashlib.sha256(raw).hexdigest()!=manifest['base_input_sha256']:raise ValueError('INPUT_DIGEST')
 check=json.loads(subprocess.run([str(CLI),'inspect-research-jacobian',str(bundle)],capture_output=True,text=True,check=True,timeout=1800).stdout)
 if check['rectilinear_surface_match']['status']!='matched_parsed_tessellation_only' or check['analysis_admitted'] is not False:raise ValueError('BUNDLE_SCOPE')
 study=json.loads(raw)['study'];mesh=study['mesh'];expected={'young_moduli_pa':[4e9,2.5e9,1.3e9],'shear_moduli_pa':[1.1e9,.65e9,.83e9],'poisson_ratios':[.17,.12,.08],'material_to_part':[[.6,-.8,0],[.8,.6,0],[0,0,1]]}
 if study['material']!=expected or len(mesh['cells'])!=n**3 or len(mesh['nodes_m'])!=(n+1)**3:raise ValueError('INPUT_SCOPE')
 t=np.arange(n+1,dtype=float)/n;planes=[.01*t,.01*(.5*t+.5*t*t),.01*(.5*t+.5*t*t)]
 idx=lambda x,y,z:(z*(n+1)+y)*(n+1)+x
 for z in range(n+1):
  for y in range(n+1):
   for x in range(n+1):
    if not np.array_equal(mesh['nodes_m'][idx(x,y,z)],[planes[0][x],planes[1][y],planes[2][z]]):raise ValueError('NODE_POSITIONS')
 for z in range(n):
  for y in range(n):
   for x in range(n):
    if mesh['cells'][(z*n+y)*n+x]!=[idx(x,y,z),idx(x+1,y,z),idx(x+1,y+1,z),idx(x,y+1,z),idx(x,y,z+1),idx(x+1,y,z+1),idx(x+1,y+1,z+1),idx(x,y+1,z+1)]:raise ValueError('CELL_ORDER')
 path=bundle/'worker/case-000';child=json.loads((path/'manifest.json').read_bytes());fields={}
 for name in ('strain','stress'):fields[name]=np.asarray(helper.field(path,child,name,'service',8*n**3,6)[0],dtype=float).reshape(n,n,n,2,2,2,6)
 return planes,fields,sha(bundle/'manifest.json')
def main():
 p=argparse.ArgumentParser();p.add_argument('--output',type=Path,required=True);a=p.parse_args()
 if a.output.exists():raise ValueError('DESTINATION_EXISTS')
 data={n:read(n) for n in (8,16,32)};prior=json.loads(UNIFORM.read_bytes());g=(1-1/math.sqrt(3))/2;points=(g,1-g);results=[]
 for n in (8,16):
  cp,cf,_=data[n];fp,ff,_=data[2*n];N=2*n;idx=np.arange(N)//2
  for axis in range(3):
   if not np.array_equal(cp[axis],fp[axis][::2]):raise ValueError('GRID_NOT_NESTED')
  h=[np.diff(axis) for axis in fp];volume=h[2][:,None,None]*h[1][None,:,None]*h[0][None,None,:];z,y,x=np.indices((N,N,N));cz=(fp[2][:-1]+fp[2][1:])/2;cy=(fp[1][:-1]+fp[1][1:])/2;nearz=cz[z]<.0025;neary=cy[y]<.0025
  for name in ('strain','stress'):
   parent=cf[name][idx[:,None,None],idx[None,:,None],idx[None,None,:]];fine=ff[name];err=np.zeros((N,N,N));den=0.
   for ax in range(2):
    for ay in range(2):
     for az in range(2):
      weights=[]
      for axis,q in enumerate((ax,ay,az)):
       loc=(fp[axis][:-1]+points[q]*h[axis]-cp[axis][idx])/(cp[axis][idx+1]-cp[axis][idx]);weights.append(np.column_stack(((1-g-loc)/(1-2*g),(loc-g)/(1-2*g))))
      interp=np.einsum('zyxijkq,xi,yj,zk->zyxq',parent,weights[0],weights[1],weights[2],optimize=True);actual=fine[:,:,:,ax,ay,az,:]
      err+=np.sum((interp-actual)**2,axis=-1)*volume;den+=float(np.sum(np.sum(actual*actual,axis=-1)*volume))
   total=float(err.sum());relative=math.sqrt(total/den)
   if not math.isfinite(relative) or den<=0 or total<=0:raise ValueError('FIELD_NORM')
   near=nearz&neary;u=next(x for x in prior['results'] if x['from']==n)['relative_l2'][name]
   results.append({'from':n,'to':N,'field':name,'graded_relative_l2':relative,'uniform_relative_l2':u,'difference_ratio_graded_to_uniform':relative/u,'near_fixed_and_loaded_volume_fraction':float(volume[near].sum()/volume.sum()),'near_fixed_and_loaded_squared_difference_fraction':float(err[near].sum()/total),'exploratory_screen_passed':relative<=.1})
 report={'status':'passed' if all(x['exploratory_screen_passed'] for x in results) else 'failed','results':results,'manifest_sha256':{str(n):data[n][2] for n in data},'uniform_receipt_sha256':sha(UNIFORM),'script_sha256':sha(Path(__file__)),'helper_sha256':sha(HELPER),'numpy_version':np.__version__,'python_version':sys.version,'threshold':.1,'limitations':['same synthetic case, Gauss ordering and element model','different mesh-sequence differences are not independent continuum error estimates','no stress peak, CAD or physical qualification']}
 with a.output.open('x') as f:json.dump(report,f,indent=2);f.write('\n')
 print(json.dumps(report,indent=2))
 if report['status']!='passed':raise SystemExit(1)
if __name__=='__main__':main()
