#!/usr/bin/env python3
"""Check coarse Gauss interpolation on a known bilinear field and a mutation."""
import argparse,hashlib,importlib.util,json,math
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
SOURCE=ROOT/'scripts/compare-cuboid-orthotropic-field-refinement.py'
s=importlib.util.spec_from_file_location('refine',SOURCE);m=importlib.util.module_from_spec(s);s.loader.exec_module(m)
g=(1-1/math.sqrt(3))/2
def field(n):
 out=[]
 for z in range(n):
  for y in range(n):
   for x in range(n):
    for a in (g,1-g):
     for b in (g,1-g):
      for c in (g,1-g):
       X=(x+a)/n;Y=(y+b)/n;Z=(z+c)/n
       out.extend([1+X+2*Y+3*Z+X*Y+Y*Z+Z*X]*6)
 return out
def main():
 p=argparse.ArgumentParser();p.add_argument('--output',type=Path,required=True);a=p.parse_args()
 coarse=field(1);fine=field(2);exact=m.compare(coarse,fine,1);fine[0]+=1;mutation=m.compare(coarse,fine,1)
 if exact>=1e-14 or mutation<=1e-4:raise ValueError('INTERPOLATION_CONTROL_FAILED')
 data={'status':'passed','analytic_relative_difference':exact,'mutated_relative_difference':mutation,'script_sha256':hashlib.sha256(Path(__file__).read_bytes()).hexdigest(),'comparison_script_sha256':hashlib.sha256(SOURCE.read_bytes()).hexdigest(),'limitations':['synthetic bilinear field with same component values','does not independently audit production field order or CAD data']}
 with a.output.open('x') as f:json.dump(data,f,indent=2);f.write('\n')
 print(json.dumps(data,indent=2))
if __name__=='__main__':main()
