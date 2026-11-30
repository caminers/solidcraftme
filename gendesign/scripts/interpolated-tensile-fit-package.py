#!/usr/bin/env python3
"""Retain and replay an unverified bounded-interpolation tensile fit."""
import argparse,hashlib,json,shutil,subprocess,tempfile
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];PAIRER=ROOT/'scripts/pair-interpolated-tensile-series.py';PARSER=ROOT/'scripts/pair-timed-tensile-series.py';FITTER=ROOT/'scripts/tensile-fit-package.py'
def read(path,limit):
 if path.is_symlink() or not path.is_file():raise ValueError('REGULAR_FILE_REQUIRED')
 with path.open('rb') as f:data=f.read(limit+1)
 if not data or len(data)>limit:raise ValueError('FILE_SIZE_INVALID')
 return data
def sha(data):return hashlib.sha256(data).hexdigest()
def call(args):
 r=subprocess.run(list(map(str,args)),capture_output=True,text=True,timeout=120)
 if r.returncode:raise ValueError('REPLAY_REFUSED: '+r.stderr[-1000:])
def verify_pairing(path):
 manifest=json.loads(read(path/'manifest.json',65536));channels=manifest.get('channels')
 if not isinstance(channels,dict) or set(channels) not in ({'force_n','axial_strain'},{'force_n','axial_strain','lateral_strain'}):raise ValueError('PAIRING_CHANNELS_INVALID')
 names={'force_n':'force.csv','axial_strain':'axial-strain.csv','lateral_strain':'lateral-strain.csv'};data={}
 for name in channels:
  if not isinstance(channels[name],dict) or channels[name].get('file')!=names[name]:raise ValueError('PAIRING_CHANNELS_INVALID')
  data[name]=read(path/names[name],32*1024*1024)
  if channels[name].get('sha256')!=sha(data[name]):raise ValueError('PAIRING_IDENTITY_INVALID')
 paired=read(path/'paired.csv',32*1024*1024)
 if manifest.get('schema_version')!=1 or manifest.get('status')!='paired_unverified' or manifest.get('pairing')!='linear_decimal_on_force_timestamps_v1' or manifest.get('script_sha256')!=sha(read(PAIRER,2*1024*1024)) or manifest.get('parser_sha256')!=sha(read(PARSER,2*1024*1024)) or manifest.get('paired_sha256')!=sha(paired):raise ValueError('PAIRING_IDENTITY_INVALID')
 claim=manifest.get('same_clock_evidence_claim')
 if not isinstance(claim,str):raise ValueError('CLOCK_CLAIM_INVALID')
 with tempfile.TemporaryDirectory(prefix='timed-tensile-pair-replay-') as d:
  tmp=Path(d)
  for channel in channels:(tmp/names[channel]).write_bytes(data[channel])
  args=['python3',PAIRER,'--force',tmp/'force.csv','--axial-strain',tmp/'axial-strain.csv','--same-clock-evidence',claim,'--maximum-gap-s',manifest['maximum_gap_s'],'--output',tmp/'out']
  if 'lateral_strain' in channels:args+=['--lateral-strain',tmp/'lateral-strain.csv']
  call(args)
  if read(tmp/'out'/'paired.csv',32*1024*1024)!=paired or json.loads(read(tmp/'out'/'manifest.json',65536))!=manifest:raise ValueError('PAIRING_REPLAY_MISMATCH')
 return manifest,paired
def check_mapping(raw,has_lateral):
 mapping=json.loads(raw)
 if any(isinstance(mapping.get(k),bool) for k in ('force_to_n','axial_strain_to_fraction','transverse_strain_to_fraction')):raise ValueError('TIMED_MAPPING_INVALID')
 if mapping.get('force_column')!='force_n' or mapping.get('force_to_n')!=1 or mapping.get('axial_strain_column')!='axial_strain' or mapping.get('axial_strain_to_fraction')!=1 or mapping.get('transverse_strain_column')!=('lateral_strain' if has_lateral else None) or mapping.get('transverse_strain_to_fraction')!=(1 if has_lateral else None):raise ValueError('TIMED_MAPPING_INVALID')
def main():
 p=argparse.ArgumentParser(description=__doc__);sub=p.add_subparsers(dest='action',required=True)
 create=sub.add_parser('prepare');create.add_argument('--pairing',type=Path,required=True);create.add_argument('--mapping',type=Path,required=True);create.add_argument('--cli',type=Path,required=True);create.add_argument('--output',type=Path,required=True)
 verify=sub.add_parser('verify');verify.add_argument('--package',type=Path,required=True);verify.add_argument('--cli',type=Path,required=True)
 a=p.parse_args();cli=a.cli.resolve(strict=True)
 if a.action=='prepare':
  manifest,paired=verify_pairing(a.pairing);mapping=read(a.mapping,65536);check_mapping(mapping,'lateral_strain' in manifest['channels'])
  if a.output.exists():raise ValueError('DESTINATION_EXISTS')
  with tempfile.TemporaryDirectory(prefix='timed-tensile-fit-',dir=a.output.parent) as d:
   tmp=Path(d);call(['python3',FITTER,'prepare','--csv',a.pairing/'paired.csv','--mapping',a.mapping,'--cli',cli,'--output',tmp/'fit'])
   pairing=tmp/'pairing';pairing.mkdir()
   for name in [*(v['file'] for v in manifest['channels'].values()),'paired.csv','manifest.json']:(pairing/name).write_bytes(read(a.pairing/name,32*1024*1024 if name!='manifest.json' else 65536))
   if read(tmp/'fit'/'source.csv',32*1024*1024)!=paired:raise ValueError('FIT_SOURCE_MISMATCH')
   wrapper={'schema_version':1,'status':'unverified_pilot_fit','pairing_manifest_sha256':sha(read(pairing/'manifest.json',65536)),'fit_manifest_sha256':sha(read(tmp/'fit'/'manifest.json',65536)),'wrapper_sha256':sha(read(Path(__file__),2*1024*1024)),'limitations':['caller clock evidence, interpolation gap, units and source provenance are not authenticated','interpolation may introduce bias and correlation not captured by fit uncertainty','same-tool replay is not independent physical validation','not a qualified material profile']}
   a.output.mkdir();shutil.move(str(pairing),str(a.output/'pairing'));shutil.move(str(tmp/'fit'),str(a.output/'fit'));(a.output/'manifest.json').write_text(json.dumps(wrapper,indent=2)+'\n')
  print('Prepared unverified interpolated tensile pilot package.')
 else:
  root=a.package;manifest=json.loads(read(root/'manifest.json',65536))
  if manifest.get('schema_version')!=1 or manifest.get('status')!='unverified_pilot_fit' or manifest.get('wrapper_sha256')!=sha(read(Path(__file__),2*1024*1024)) or manifest.get('pairing_manifest_sha256')!=sha(read(root/'pairing'/'manifest.json',65536)) or manifest.get('fit_manifest_sha256')!=sha(read(root/'fit'/'manifest.json',65536)):raise ValueError('MANIFEST_IDENTITY_INVALID')
  pairing,paired=verify_pairing(root/'pairing');check_mapping(read(root/'fit'/'mapping.json',65536),'lateral_strain' in pairing['channels'])
  if paired!=read(root/'fit'/'source.csv',32*1024*1024):raise ValueError('FIT_SOURCE_MISMATCH')
  call(['python3',FITTER,'verify','--package',root/'fit','--cli',cli]);print('Pairing and fit replay match; physical source and applicability remain unverified.')
if __name__=='__main__':
 try:main()
 except (OSError,ValueError,KeyError,TypeError,subprocess.TimeoutExpired,json.JSONDecodeError) as e:raise SystemExit(f'Timed tensile package failed: {e}')
