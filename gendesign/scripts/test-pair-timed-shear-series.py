#!/usr/bin/env python3
"""Exercise synchronized pairing and explicit refusal conditions."""
import csv,json,subprocess,sys,tempfile
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];SCRIPT=ROOT/'scripts/pair-timed-shear-series.py'
with tempfile.TemporaryDirectory() as d:
 d=Path(d);stress=d/'stress.csv';strain=d/'strain.csv';stress.write_text('time_s,shear_stress_pa\n0,0\n0.1,100\n0.20,200\n');strain.write_text('time_s,engineering_shear_strain\n0.00,0\n0.10,0.01\n0.2,0.02\n')
 def run(dest):return subprocess.run([sys.executable,str(SCRIPT),'--stress',str(stress),'--strain',str(strain),'--same-clock-evidence','synthetic shared clock','--output',str(dest)],capture_output=True,text=True)
 good=d/'good';assert run(good).returncode==0
 with (good/'paired.csv').open() as f: rows=list(csv.DictReader(f))
 assert len(rows)==3 and rows[1]['shear_stress_pa']=='100' and rows[1]['engineering_shear_strain']=='0.01'
 assert json.loads((good/'manifest.json').read_text())['status']=='paired_unverified'
 assert run(good).returncode!=0
 for n,body in enumerate(['engineering_shear_strain\n0\n0.01\n0.02\n','time_s,engineering_shear_strain\n0,0\n0.11,0.01\n0.2,0.02\n','time_s,engineering_shear_strain\n0,0\n0,0.01\n0.2,0.02\n','time_s,engineering_shear_strain\n0,0\n0.1,NaN\n0.2,0.02\n']):
  strain.write_text(body);dest=d/f'bad{n}';assert run(dest).returncode!=0 and not dest.exists()
 print('Timed shear pairing and refusal cases passed; synthetic data only.')
