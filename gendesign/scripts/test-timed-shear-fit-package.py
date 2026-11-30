#!/usr/bin/env python3
"""Synthetic integration and tamper checks for timed shear fit packages."""
import hashlib,json,os,subprocess,sys,tempfile
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];PAIR=ROOT/'scripts/pair-timed-shear-series.py';WRAPPER=ROOT/'scripts/timed-shear-fit-package.py';CLI=Path(os.environ.get('GENDESIGN_CLI','/tmp/gendesign-stage2-fresh-20261026/release/gendesign'))
def run(*args):return subprocess.run([sys.executable,*map(str,args)],capture_output=True,text=True)
def sha(path):return hashlib.sha256(path.read_bytes()).hexdigest()
with tempfile.TemporaryDirectory() as d:
 d=Path(d);stress=d/'stress.csv';strain=d/'strain.csv';stress.write_text('time_s,shear_stress_pa\n0,0\n1,1000000\n2,2000000\n3,3000000\n');strain.write_text('time_s,engineering_shear_strain\n0,0\n1,0.001\n2,0.002\n3,0.003\n')
 pairing=d/'pairing';r=run(PAIR,'--stress',stress,'--strain',strain,'--same-clock-evidence','synthetic clock','--output',pairing);assert r.returncode==0,r.stderr
 mapping=d/'mapping.json';mapping.write_text(json.dumps({'specimen_id':'synthetic','mode':'g12','delimiter':',','shear_strain_column':'engineering_shear_strain','shear_strain_to_fraction':1,'shear_stress_column':'shear_stress_pa','shear_stress_to_pa':1,'sample_start':0,'sample_end':4,'normalization_notes':'synthetic only'}))
 package=d/'package';r=run(WRAPPER,'prepare','--pairing',pairing,'--mapping',mapping,'--cli',CLI,'--output',package);assert r.returncode==0,r.stderr
 r=run(WRAPPER,'verify','--package',package,'--cli',CLI);assert r.returncode==0,r.stderr
 fit=json.loads((package/'fit/fit.json').read_text());assert abs(fit['shear_modulus_pa']-1e9)<0.001 and fit['qualification']=='unverified_pilot_fit'
 assert run(WRAPPER,'prepare','--pairing',pairing,'--mapping',mapping,'--cli',CLI,'--output',package).returncode!=0
 data=package/'pairing/paired.csv';data.write_text(data.read_text().replace('1000000','1000001'));mfile=package/'pairing/manifest.json';m=json.loads(mfile.read_text());m['paired_sha256']=sha(data);mfile.write_text(json.dumps(m,indent=2)+'\n');wrapper=package/'manifest.json';v=json.loads(wrapper.read_text());v['pairing_manifest_sha256']=sha(mfile);wrapper.write_text(json.dumps(v,indent=2)+'\n')
 r=run(WRAPPER,'verify','--package',package,'--cli',CLI);assert r.returncode!=0 and 'PAIRING_REPLAY_MISMATCH' in r.stderr,r.stderr
 print('Synthetic timed shear fit, replay, overwrite and rehashed tampering checks passed.')
