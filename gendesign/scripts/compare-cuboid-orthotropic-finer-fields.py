#!/usr/bin/env python3
"""Compare nested cuboid fields by parent Gauss interpolation and fine quadrature."""
import argparse, hashlib, importlib.util, json, math, subprocess
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
RUN=ROOT/'outputs/stage2-benchmarks/cuboid-orthotropic-finer-compact-final-20261027'
CLI=Path('/tmp/gendesign-stage2-fresh-20261026/release/gendesign')
HELPER=ROOT/'scripts/compare-distinct-orthotropic-mfem-fields.py'
spec=importlib.util.spec_from_file_location('field_helper',HELPER);helper=importlib.util.module_from_spec(spec);spec.loader.exec_module(helper)
def sha(b):return hashlib.sha256(b).hexdigest()
def read(n):
 bundle=RUN/f'bundle-{n}';manifest_raw=(bundle/'manifest.json').read_bytes();manifest=json.loads(manifest_raw);raw=(bundle/'blobs'/manifest['base_input_sha256']).read_bytes()
 if sha(raw)!=manifest['base_input_sha256']:raise ValueError('INPUT_DIGEST')
 check=json.loads(subprocess.run([str(CLI),'inspect-research-jacobian',str(bundle)],capture_output=True,text=True,check=True,timeout=1800).stdout)
 if check['rectilinear_surface_match']['status']!='matched_parsed_tessellation_only' or check['analysis_admitted'] is not False:raise ValueError('SCOPE')
 study=json.loads(raw)['study'];mesh=study['mesh'];material=study['material'];expected={'young_moduli_pa':[4e9,2.5e9,1.3e9],'shear_moduli_pa':[1.1e9,.65e9,.83e9],'poisson_ratios':[.17,.12,.08],'material_to_part':[[.6,-.8,0],[.8,.6,0],[0,0,1]]}
 if material!=expected or len(mesh['cells'])!=n**3 or len(mesh['nodes_m'])!=(n+1)**3:raise ValueError('INPUT_SCOPE')
 idx=lambda x,y,z:(z*(n+1)+y)*(n+1)+x
 for z in range(n):
  for y in range(n):
   for x in range(n):
    cell=mesh['cells'][(z*n+y)*n+x]
    if cell!=[idx(x,y,z),idx(x+1,y,z),idx(x+1,y+1,z),idx(x,y+1,z),idx(x,y,z+1),idx(x+1,y,z+1),idx(x+1,y+1,z+1),idx(x,y+1,z+1)]:raise ValueError('CELL_ORDER')
 for z in range(n+1):
  for y in range(n+1):
   for x in range(n+1):
    if mesh['nodes_m'][idx(x,y,z)]!=[.01*x/n,.01*y/n,.01*z/n]:raise ValueError('NODE_COORDINATES')
 path=bundle/'worker/case-000';child=json.loads((path/'manifest.json').read_bytes());fields={}
 for name in ('strain','stress'):fields[name]=helper.field(path,child,name,'service',8*n**3,6)[0]
 return fields,sha(manifest_raw)
def compare(coarse,fine,n):
 g=(1-1/math.sqrt(3))/2;points=(g,1-g);acc=[0.,0.];
 for z in range(2*n):
  for y in range(2*n):
   for x in range(2*n):
    ci=((z//2*n+y//2)*n+x//2)*48;fi=((z*(2*n)+y)*(2*n)+x)*48
    for a in range(2):
     for b in range(2):
      for c in range(2):
       t=[((x%2)+points[a])/2,((y%2)+points[b])/2,((z%2)+points[c])/2]
       weights=[((1-g-v)/(1-2*g),(v-g)/(1-2*g)) for v in t]
       fbase=fi+6*(4*a+2*b+c)
       for comp in range(6):
        estimate=sum(weights[0][i]*weights[1][j]*weights[2][k]*coarse[ci+6*(4*i+2*j+k)+comp] for i in range(2) for j in range(2) for k in range(2))
        v=fine[fbase+comp];acc[0]+=(estimate-v)**2;acc[1]+=v*v
 if not all(math.isfinite(x) for x in acc) or acc[1]<=1e-40:raise ValueError('FIELD_NORM')
 return math.sqrt(acc[0]/acc[1])
def main():
 p=argparse.ArgumentParser();p.add_argument('--output',type=Path,required=True);args=p.parse_args()
 if args.output.exists():raise ValueError('DESTINATION_EXISTS')
 allfields={};identities={}
 for n in (24,48):allfields[n],identities[n]=read(n)
 results=[]
 for n in (24,):
  errors={name:compare(allfields[n][name],allfields[2*n][name],n) for name in ('strain','stress')}
  results.append({'from':n,'to':2*n,'relative_l2':errors,'exploratory_screen_passed':all(v<=.1 for v in errors.values())})
 report={'status':'passed' if all(v['exploratory_screen_passed'] for v in results) else 'failed','results':results,'bundle_manifest_sha256':identities,'script_sha256':sha(Path(__file__).read_bytes()),'helper_sha256':sha(HELPER.read_bytes()),'cli_sha256':sha(CLI.read_bytes()),'threshold':.1,'limitations':['one synthetic case; 10% is exploratory','discrete field difference is not an exact continuum error bound or local peak check','assumes recorded Gauss point order and Cartesian grid','no CAD or physical qualification']}
 with args.output.open('x') as f:json.dump(report,f,indent=2);f.write('\n')
 print(json.dumps(report,indent=2))
 if report['status']!='passed':raise SystemExit(1)
if __name__=='__main__':main()
