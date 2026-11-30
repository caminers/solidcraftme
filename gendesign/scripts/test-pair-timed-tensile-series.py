#!/usr/bin/env python3
"""Exercise explicit synthetic tensile pairing and downstream pilot fit."""
import argparse,csv,hashlib,json,subprocess,tempfile,zipfile
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];PAIR=ROOT/'scripts/pair-timed-tensile-series.py';FIT=ROOT/'scripts/tensile-fit-package.py';CLI=ROOT/'target/debug/gendesign'
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def run(args):return subprocess.run(list(map(str,args)),capture_output=True,text=True,timeout=120)
def must(args):
 p=run(args)
 if p.returncode:raise ValueError(p.stderr)
 return p
def main():
 p=argparse.ArgumentParser();p.add_argument('--output',type=Path,required=True);a=p.parse_args()
 if a.output.exists():raise ValueError('DESTINATION_EXISTS')
 with tempfile.TemporaryDirectory(prefix='timed-tensile-',dir=ROOT/'.work') as d:
  root=Path(d);force=root/'force.csv';axial=root/'axial.csv';lateral=root/'lateral.csv';force.write_text('time_s,force_n\n0,0\n1,200\n2,400\n3,600\n');axial.write_text('time_s,axial_strain\n0,0\n1,.001\n2,.002\n3,.003\n');lateral.write_text('time_s,lateral_strain\n0,0\n1,-.00025\n2,-.0005\n3,-.00075\n')
  dest=root/'paired';base=['python3',PAIR,'--force',force,'--axial-strain',axial,'--lateral-strain',lateral,'--same-clock-evidence','synthetic clock claim','--output',dest];must(base);manifest=json.loads((dest/'manifest.json').read_bytes());assert manifest['status']=='paired_unverified' and manifest['row_count']==4 and len(manifest['channels'])==3
  with (dest/'paired.csv').open(newline='') as f:rows=list(csv.DictReader(f))
  assert rows[2]['force_n']=='400' and float(rows[2]['axial_strain'])==.002 and float(rows[2]['lateral_strain'])==-.0005
  mapping=root/'mapping.json';mapping.write_text(json.dumps({'specimen_id':'synthetic','delimiter':',','axial_strain_column':'axial_strain','axial_strain_to_fraction':1,'force_column':'force_n','force_to_n':1,'transverse_strain_column':'lateral_strain','transverse_strain_to_fraction':1,'cross_section_m2':.0001,'sample_start':0,'sample_end':4,'normalization_notes':'synthetic'}));fit=root/'fit';must(['python3',FIT,'prepare','--csv',dest/'paired.csv','--mapping',mapping,'--cli',CLI,'--output',fit]);must(['python3',FIT,'verify','--package',fit,'--cli',CLI]);values=json.loads((fit/'fit.json').read_bytes());assert abs(values['young_modulus_pa']-2e9)<1 and abs(values['poisson_ratio']-.25)<1e-12
  original=axial.read_text()
  for name,content,error in [('offset',original.replace('2,.002','2.1,.002'),'TIMESTAMPS_DO_NOT_MATCH'),('duplicate',original.replace('2,.002','1,.002'),'TIME_OR_VALUE_INVALID'),('nonfinite',original.replace('.002','NaN'),'TIME_OR_VALUE_INVALID'),('header',original.replace('time_s','index'),'TIMESTAMPED_HEADERS_REQUIRED')]:
   axial.write_text(content);out=root/('bad-'+name);r=run(base[:-1]+[out]);assert r.returncode!=0 and error in r.stderr and not out.exists(),name
  axial.write_text(original);no_lateral=root/'without-lateral';must(['python3',PAIR,'--force',force,'--axial-strain',axial,'--same-clock-evidence','synthetic','--output',no_lateral]);assert len(json.loads((no_lateral/'manifest.json').read_bytes())['channels'])==2
  original_reference=root/'fortus-1.txt'
  with zipfile.ZipFile(ROOT/'data/measurements/ultem-fortus-reference/astm-d638.zip') as z:original_reference.write_bytes(z.read('ASTM D638/Solid configurations/Test data/1.txt'))
  refused=root/'unclocked-reference';r=run(['python3',PAIR,'--force',original_reference,'--axial-strain',axial,'--same-clock-evidence','not established','--output',refused]);assert r.returncode!=0 and 'TIMESTAMPED_HEADERS_REQUIRED' in r.stderr and not refused.exists()
  assert run(base).returncode!=0
  receipt={'status':'passed','synthetic':True,'matched_three_channels':True,'without_lateral_supported':True,'fit_young_modulus_pa':values['young_modulus_pa'],'fit_poisson_ratio':values['poisson_ratio'],'mismatched_duplicate_nonfinite_and_missing_headers_refused':True,'unclocked_fortus_source_refused':True,'fortus_source_sha256':sha(original_reference),'pairing_manifest_sha256':sha(dest/'manifest.json'),'paired_sha256':sha(dest/'paired.csv'),'fit_manifest_sha256':sha(fit/'manifest.json'),'pairer_sha256':sha(PAIR),'script_sha256':sha(Path(__file__)),'limitations':['same-clock and source normalization are synthetic caller claims','paired source is not proof of specimen, timing, local strain, dimensions or material applicability','Fortus input is used only to demonstrate refusal, not association to a DIC file','no physical calibration, socket or desktop']}
  with a.output.open('x') as f:json.dump(receipt,f,indent=2,allow_nan=False);f.write('\n')
  print('Synthetic timed tensile pairing, pilot fit and refusals passed.')
if __name__=='__main__':main()
