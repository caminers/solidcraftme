#!/usr/bin/env python3
"""Check bounded interpolation against exact rational synthetic values."""
import argparse,csv,hashlib,json,subprocess,tempfile
from fractions import Fraction
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];PAIR=ROOT/'scripts/pair-interpolated-tensile-series.py'
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def run(args):return subprocess.run(list(map(str,args)),capture_output=True,text=True,timeout=120)
def must(args):
 p=run(args)
 if p.returncode:raise ValueError(p.stderr)
 return p
def main():
 p=argparse.ArgumentParser();p.add_argument('--output',type=Path,required=True);a=p.parse_args()
 if a.output.exists():raise ValueError('DESTINATION_EXISTS')
 with tempfile.TemporaryDirectory(prefix='interpolated-tensile-',dir=ROOT/'.work') as d:
  root=Path(d);force=root/'force.csv';axial=root/'axial.csv';lateral=root/'lateral.csv';force.write_text('time_s,force_n\n0,0\n1,200\n2,400\n3,600\n');axial.write_text('time_s,axial_strain\n0,0\n1.5,.0015\n3,.003\n');lateral.write_text('time_s,lateral_strain\n0,0\n1.5,-.000375\n3,-.00075\n');dest=root/'paired';base=['python3',PAIR,'--force',force,'--axial-strain',axial,'--lateral-strain',lateral,'--same-clock-evidence','synthetic clock','--maximum-gap-s','1.5','--output',dest];must(base);manifest=json.loads((dest/'manifest.json').read_bytes())
  with (dest/'paired.csv').open(newline='') as f:rows=list(csv.DictReader(f))
  for row in rows:
   t=Fraction(row['time_s']);assert Fraction(row['force_n'])==200*t and Fraction(row['axial_strain'])==t/1000 and Fraction(row['lateral_strain'])==-t/4000
  assert manifest['interpolation_stats']['axial_strain']['interpolated_count']==2 and manifest['interpolation_stats']['lateral_strain']['maximum_used_gap_s']=='1.5'
  short=base.copy();short[short.index('--maximum-gap-s')+1]='1.4';short[-1]=root/'too-wide';r=run(short);assert r.returncode!=0 and 'INTERPOLATION_GAP_EXCEEDED' in r.stderr and not (root/'too-wide').exists()
  original=force.read_text()
  for name,text in [('before','-1,-200\n'+original.split('\n',1)[1]),('after',original+'4,800\n')]:
   force.write_text('time_s,force_n\n'+text if name=='before' else text);out=root/name;args=base.copy();args[-1]=out;r=run(args);assert r.returncode!=0 and 'EXTRAPOLATION_REQUIRED' in r.stderr and not out.exists()
  force.write_text(original);bad=base.copy();bad[bad.index('--maximum-gap-s')+1]='NaN';bad[-1]=root/'bad-limit';assert run(bad).returncode!=0
  assert run(base).returncode!=0
  receipt={'status':'passed','synthetic':True,'independent_exact_linear_values_matched':True,'gap_and_extrapolation_refused':True,'invalid_limit_and_existing_destination_refused':True,'pairing_manifest_sha256':sha(dest/'manifest.json'),'pairing_sha256':sha(PAIR),'script_sha256':sha(Path(__file__)),'limitations':['linear interpolation, common clock and gap choice are not physically validated','only synthetic linear streams were compared; no uncertainty or timing error model','not a fit, calibration, socket or desktop validation']}
  with a.output.open('x') as f:json.dump(receipt,f,indent=2);f.write('\n')
  print('Bounded tensile interpolation and refusal checks passed.')
if __name__=='__main__':main()
