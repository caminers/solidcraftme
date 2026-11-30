#!/usr/bin/env python3
"""Synthetic end-to-end timed-shear binding and tamper checks."""
import csv,hashlib,json,os,subprocess,tempfile
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];CLI=ROOT/'target/debug/gendesign';EXAMPLE=ROOT/'target/debug/examples/calibration_prepared_intake';EXPORT=ROOT/'outputs/stage1-acceptance-host/exact-export';BIND=ROOT/'scripts/bind-timed-shear-to-calibration.py'
def run(args,**kw):return subprocess.run(list(map(str,args)),capture_output=True,text=True,**kw)
def checked(args,**kw):
 r=run(args,**kw)
 if r.returncode:raise ValueError(r.stderr[-1000:])
 return r
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
with tempfile.TemporaryDirectory(prefix='timed-binding-') as d:
 p=Path(d);stress=p/'stress.csv';strain=p/'strain.csv';stress.write_text('time_s,shear_stress_pa\n0,0\n1,1500000\n2,3000000\n3,4500000\n');strain.write_text('time_s,engineering_shear_strain\n0,0\n1,0.001\n2,0.002\n3,0.003\n');paired=p/'pairing';checked(['python3',ROOT/'scripts/pair-timed-shear-series.py','--stress',stress,'--strain',strain,'--same-clock-evidence','synthetic clock','--output',paired])
 mapping=p/'fit-mapping.json';mapping.write_text(json.dumps({'specimen_id':'coupon-01','mode':'g12','delimiter':',','shear_strain_column':'engineering_shear_strain','shear_strain_to_fraction':1,'shear_stress_column':'shear_stress_pa','shear_stress_to_pa':1,'sample_start':0,'sample_end':4,'normalization_notes':'synthetic only'}));fit=p/'timed-fit';checked(['python3',ROOT/'scripts/timed-shear-fit-package.py','prepare','--pairing',paired,'--mapping',mapping,'--cli',CLI,'--output',fit])
 process=p/'process.json';checked([CLI,'calibration-process',EXPORT,process]);metadata=p/'metadata.csv'
 with (ROOT/'calibration/starter/specimen-metadata-template.csv').open(newline='') as f:headers=next(csv.reader(f))
 row=dict.fromkeys(headers,'');row.update({'specimen_id':'coupon-01','test_status':'measured','test_method':'synthetic test','raw_file_relative_path':'paired.csv','raw_file_sha256':sha(paired/'paired.csv')})
 with metadata.open('w',newline='') as f:w=csv.DictWriter(f,fieldnames=headers);w.writeheader();w.writerow(row)
 provenance=p/'provenance.json';provenance.write_text('{"source":"synthetic","status":"unverified"}');intake=p/'intake';checked(['python3',ROOT/'scripts/prepare-calibration-intake.py','--provenance-json',provenance,'--metadata',metadata,'--raw-root',paired,'--process',process,'--origin','converted_measurement_file','--source-title','synthetic','--output',intake]);dataset=json.loads((intake/'dataset.json').read_bytes());specimen=dataset['specimens'][0]['specimen_id'];export=p/'export';checked([EXAMPLE,EXPORT,intake],env=dict(os.environ,GENDESIGN_TEST_CALIBRATION_EXPORT_COPY=str(export)))
 base=['python3',BIND,'--calibration-export',export,'--timed-package',fit,'--cli',CLI,'--specimen-id',specimen];binding=p/'binding.json';checked(base+['--output',binding]);checked(base+['--verify',binding]);data=json.loads(binding.read_text());assert data['calibration_ready'] is False and data['source_stress_sha256']==sha(stress) and data['source_strain_sha256']==sha(strain)
 assert run(base+['--output',binding]).returncode!=0
 original=p/'original-intake';checked(['python3',ROOT/'scripts/prepare-calibration-intake.py','--provenance-json',provenance,'--metadata',metadata,'--raw-root',paired,'--process',process,'--origin','original_instrument_file','--source-title','synthetic','--output',original]);original_export=p/'original-export';checked([EXAMPLE,EXPORT,original],env=dict(os.environ,GENDESIGN_TEST_CALIBRATION_EXPORT_COPY=str(original_export)))
 original_specimen=json.loads((original/'dataset.json').read_bytes())['specimens'][0]['specimen_id'];wrong=['python3',BIND,'--calibration-export',original_export,'--timed-package',fit,'--cli',CLI,'--specimen-id',original_specimen,'--output',p/'wrong.json'];r=run(wrong);assert r.returncode!=0 and 'CONVERTED_SPECIMEN_REQUIRED' in r.stderr
 source=fit/'pairing/strain.csv';source.write_text(source.read_text().replace('0.001','0.009'));assert run(base+['--verify',binding]).returncode!=0
 print('Synthetic timed shear calibration binding and source-tamper refusal passed.')
