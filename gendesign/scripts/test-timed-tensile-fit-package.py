#!/usr/bin/env python3
"""Exercise timed tensile replay and rehashed tamper refusal on synthetic data."""
import argparse,hashlib,json,subprocess,tempfile
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];PAIR=ROOT/'scripts/pair-timed-tensile-series.py';WRAP=ROOT/'scripts/timed-tensile-fit-package.py';CLI=ROOT/'target/debug/gendesign'
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def run(args):return subprocess.run(list(map(str,args)),capture_output=True,text=True,timeout=120)
def must(args):
 p=run(args)
 if p.returncode:raise ValueError(p.stderr[-2000:])
 return p
def main():
 p=argparse.ArgumentParser();p.add_argument('--output',type=Path,required=True);a=p.parse_args()
 if a.output.exists():raise ValueError('DESTINATION_EXISTS')
 with tempfile.TemporaryDirectory(prefix='timed-tensile-package-',dir=ROOT/'.work') as d:
  root=Path(d);force=root/'force.csv';axial=root/'axial.csv';lateral=root/'lateral.csv';force.write_text('time_s,force_n\n0,0\n1,200\n2,400\n3,600\n');axial.write_text('time_s,axial_strain\n0,0\n1,.001\n2,.002\n3,.003\n');lateral.write_text('time_s,lateral_strain\n0,0\n1,-.00025\n2,-.0005\n3,-.00075\n')
  packages=[]
  for with_lateral in (False,True):
   pair=root/f'pair-{with_lateral}';cmd=['python3',PAIR,'--force',force,'--axial-strain',axial,'--same-clock-evidence','synthetic clock claim','--output',pair]
   if with_lateral:cmd+=['--lateral-strain',lateral]
   must(cmd);mapping=root/f'mapping-{with_lateral}.json';doc={'specimen_id':'synthetic','delimiter':',','axial_strain_column':'axial_strain','axial_strain_to_fraction':1,'force_column':'force_n','force_to_n':1,'transverse_strain_column':'lateral_strain' if with_lateral else None,'transverse_strain_to_fraction':1 if with_lateral else None,'cross_section_m2':.0001,'sample_start':0,'sample_end':4,'normalization_notes':'synthetic'};mapping.write_text(json.dumps(doc));package=root/f'fit-{with_lateral}';prepare=['python3',WRAP,'prepare','--pairing',pair,'--mapping',mapping,'--cli',CLI,'--output',package];must(prepare);must(['python3',WRAP,'verify','--package',package,'--cli',CLI]);values=json.loads((package/'fit'/'fit.json').read_bytes());assert abs(values['young_modulus_pa']-2e9)<1 and (abs(values['poisson_ratio']-.25)<1e-12 if with_lateral else values['poisson_ratio'] is None);assert run(prepare).returncode!=0
   badmap=dict(doc,force_to_n=1000);mapping.write_text(json.dumps(badmap));bad=run(prepare[:-1]+[root/f'bad-map-{with_lateral}']);assert bad.returncode!=0 and 'TIMED_MAPPING_INVALID' in bad.stderr;packages.append(package)
  package=packages[1];paired=package/'pairing/paired.csv';paired.write_bytes(paired.read_bytes()+b' ');pair_manifest=package/'pairing/manifest.json';m=json.loads(pair_manifest.read_text());m['paired_sha256']=sha(paired);pair_manifest.write_text(json.dumps(m,indent=2)+'\n');wrapper=package/'manifest.json';m=json.loads(wrapper.read_text());m['pairing_manifest_sha256']=sha(pair_manifest);wrapper.write_text(json.dumps(m,indent=2)+'\n');bad=run(['python3',WRAP,'verify','--package',package,'--cli',CLI]);assert bad.returncode!=0 and 'PAIRING_REPLAY_MISMATCH' in bad.stderr
  receipt={'status':'passed','synthetic':True,'two_and_three_channel_replays_passed':True,'wrong_mapping_and_existing_destination_refused':True,'rehashed_altered_pairing_refused':True,'young_modulus_pa':2e9,'poisson_ratio':.25,'wrapper_sha256':sha(WRAP),'script_sha256':sha(Path(__file__)),'limitations':['caller clock, specimen association, source units and conversion are not authenticated','same-tool replay is not independent physical validation','no calibration, socket or desktop qualification']}
  with a.output.open('x') as f:json.dump(receipt,f,indent=2);f.write('\n')
  print('Timed tensile package replay and refusal checks passed.')
if __name__=='__main__':main()
