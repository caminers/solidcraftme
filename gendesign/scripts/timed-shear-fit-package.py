#!/usr/bin/env python3
"""Retain and replay an unverified shear fit from two time-stamped streams."""
import argparse,hashlib,json,shutil,subprocess,tempfile
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];PAIRER=ROOT/'scripts/pair-timed-shear-series.py';FITTER=ROOT/'scripts/shear-fit-package.py'
def read(path,limit):
 if path.is_symlink() or not path.is_file():raise ValueError('REGULAR_FILE_REQUIRED')
 with path.open('rb') as f:data=f.read(limit+1)
 if not data or len(data)>limit:raise ValueError('FILE_SIZE_INVALID')
 return data
def sha(data):return hashlib.sha256(data).hexdigest()
def call(args):
 r=subprocess.run(args,capture_output=True,text=True,timeout=120)
 if r.returncode:raise ValueError('REPLAY_REFUSED: '+r.stderr[-500:])
def verify_pairing(path):
 manifest=json.loads(read(path/'manifest.json',65536));names=('stress.csv','strain.csv','paired.csv');data={n:read(path/n,32*1024*1024) for n in names}
 if manifest.get('schema_version')!=1 or manifest.get('status')!='paired_unverified' or manifest.get('pairing')!='exact_equal_decimal_timestamps_seconds' or manifest.get('script_sha256')!=sha(read(PAIRER,2*1024*1024)) or any(manifest.get(k)!=sha(data[n]) for k,n in [('stress_sha256','stress.csv'),('strain_sha256','strain.csv'),('paired_sha256','paired.csv')]):raise ValueError('PAIRING_IDENTITY_INVALID')
 claim=manifest.get('same_clock_evidence_claim')
 if not isinstance(claim,str):raise ValueError('CLOCK_CLAIM_INVALID')
 with tempfile.TemporaryDirectory(prefix='timed-shear-pair-replay-') as d:
  tmp=Path(d);(tmp/'stress.csv').write_bytes(data['stress.csv']);(tmp/'strain.csv').write_bytes(data['strain.csv'])
  call(['python3',str(PAIRER),'--stress',str(tmp/'stress.csv'),'--strain',str(tmp/'strain.csv'),'--same-clock-evidence',claim,'--output',str(tmp/'out')])
  if read(tmp/'out'/'paired.csv',32*1024*1024)!=data['paired.csv'] or json.loads(read(tmp/'out'/'manifest.json',65536))!=manifest:raise ValueError('PAIRING_REPLAY_MISMATCH')
 return data

def main():
 p=argparse.ArgumentParser(description=__doc__);sub=p.add_subparsers(dest='action',required=True)
 create=sub.add_parser('prepare');create.add_argument('--pairing',type=Path,required=True);create.add_argument('--mapping',type=Path,required=True);create.add_argument('--cli',type=Path,required=True);create.add_argument('--output',type=Path,required=True)
 verify=sub.add_parser('verify');verify.add_argument('--package',type=Path,required=True);verify.add_argument('--cli',type=Path,required=True)
 a=p.parse_args();cli=a.cli.resolve(strict=True)
 if a.action=='prepare':
  data=verify_pairing(a.pairing);read(a.mapping,65536)
  if a.output.exists():raise ValueError('DESTINATION_EXISTS')
  with tempfile.TemporaryDirectory(prefix='timed-shear-fit-',dir=a.output.parent) as d:
   tmp=Path(d);call(['python3',str(FITTER),'prepare','--csv',str(a.pairing/'paired.csv'),'--mapping',str(a.mapping),'--cli',str(cli),'--output',str(tmp/'fit')])
   pairing=tmp/'pairing';pairing.mkdir()
   for name in ('stress.csv','strain.csv','paired.csv','manifest.json'): (pairing/name).write_bytes(read(a.pairing/name,32*1024*1024 if name!='manifest.json' else 65536))
   if read(tmp/'fit'/'source.csv',32*1024*1024)!=data['paired.csv']:raise ValueError('FIT_SOURCE_MISMATCH')
   wrapper={'schema_version':1,'status':'unverified_pilot_fit','pairing_manifest_sha256':sha(read(pairing/'manifest.json',65536)),'fit_manifest_sha256':sha(read(tmp/'fit'/'manifest.json',65536)),'wrapper_sha256':sha(read(Path(__file__),2*1024*1024)),'limitations':['caller clock evidence, units and input provenance are not authenticated','same-tool replay is not independent physical validation','not a qualified material profile']}
   a.output.mkdir();shutil.move(str(pairing),str(a.output/'pairing'));shutil.move(str(tmp/'fit'),str(a.output/'fit'));(a.output/'manifest.json').write_text(json.dumps(wrapper,indent=2)+'\n')
  print('Prepared unverified timed shear pilot package.')
 else:
  root=a.package;manifest=json.loads(read(root/'manifest.json',65536))
  if manifest.get('schema_version')!=1 or manifest.get('status')!='unverified_pilot_fit' or manifest.get('wrapper_sha256')!=sha(read(Path(__file__),2*1024*1024)) or manifest.get('pairing_manifest_sha256')!=sha(read(root/'pairing'/'manifest.json',65536)) or manifest.get('fit_manifest_sha256')!=sha(read(root/'fit'/'manifest.json',65536)):raise ValueError('MANIFEST_IDENTITY_INVALID')
  data=verify_pairing(root/'pairing')
  if data['paired.csv']!=read(root/'fit'/'source.csv',32*1024*1024):raise ValueError('FIT_SOURCE_MISMATCH')
  call(['python3',str(FITTER),'verify','--package',str(root/'fit'),'--cli',str(cli)])
  print('Pairing and fit replay match; physical source and applicability remain unverified.')
if __name__=='__main__':
 try:main()
 except (OSError,ValueError,KeyError,TypeError,subprocess.TimeoutExpired,json.JSONDecodeError) as e:raise SystemExit(f'Timed shear package failed: {e}')
