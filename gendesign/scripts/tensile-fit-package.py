#!/usr/bin/env python3
"""Create or reproduce an unverified pilot tensile-fit evidence package."""
import argparse,hashlib,json,os,shutil,subprocess,tempfile
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];NORMALIZER=ROOT/'scripts/normalize-tensile-csv.py';NAMES=('source.csv','mapping.json','normalized.json','fit.json')

def sha(data):return hashlib.sha256(data).hexdigest()
def read(path,limit):
 if path.is_symlink() or not path.is_file():raise ValueError(f'not a regular file: {path}')
 with path.open('rb') as f:data=f.read(limit+1)
 if not data or len(data)>limit:raise ValueError(f'empty or oversized file: {path}')
 return data

def tool(cli):
 return {'normalizer_sha256':sha(read(NORMALIZER,2*1024*1024)), 'cli_sha256':sha(read(cli,128*1024*1024))}

def calculate(source,mapping,cli,tmp):
 src=tmp/'source.csv';mp=tmp/'mapping.json';normalized=tmp/'normalized.json';src.write_bytes(source);mp.write_bytes(mapping)
 p=subprocess.run(['python3',str(NORMALIZER),'--csv',str(src),'--mapping',str(mp),'--output',str(normalized)],capture_output=True,text=True,timeout=120)
 if p.returncode:raise ValueError(f'normalization refused: {p.stderr[-1000:]}')
 p=subprocess.run([str(cli),'calibration-fit-tensile',str(normalized),str(src)],capture_output=True,text=True,timeout=120)
 if p.returncode:raise ValueError(f'fit refused: {p.stderr[-1000:]}')
 fit=json.loads(p.stdout)
 if fit.get('qualification')!='unverified_pilot_fit' or fit.get('source_sha256')!=sha(source):raise ValueError('fit identity or qualification invalid')
 return normalized.read_bytes(),(json.dumps(fit,indent=2,allow_nan=False)+'\n').encode()

def main():
 p=argparse.ArgumentParser(description=__doc__);sub=p.add_subparsers(dest='action',required=True)
 create=sub.add_parser('prepare');create.add_argument('--csv',type=Path,required=True);create.add_argument('--mapping',type=Path,required=True);create.add_argument('--output',type=Path,required=True);create.add_argument('--cli',type=Path,required=True)
 verify=sub.add_parser('verify');verify.add_argument('--package',type=Path,required=True);verify.add_argument('--cli',type=Path,required=True)
 a=p.parse_args();cli=a.cli.resolve(strict=True);tools=tool(cli)
 if a.action=='prepare':
  source=read(a.csv,32*1024*1024);mapping=read(a.mapping,65536)
  if a.output.exists():raise ValueError('output already exists')
  with tempfile.TemporaryDirectory(prefix='tensile-fit-package-') as d:
   normalized,fit=calculate(source,mapping,cli,Path(d))
  files=dict(zip(NAMES,(source,mapping,normalized,fit)));manifest={'schema_version':1,'kind':'unverified_tensile_pilot','files_sha256':{name:sha(data) for name,data in files.items()},'tools':tools,'limitations':['input and method not authenticated','measured area, axes, fit window and physical applicability require independent review']}
  a.output.mkdir()
  for name,data in files.items():
   with (a.output/name).open('xb') as f:f.write(data)
  with (a.output/'manifest.json').open('x',encoding='utf-8') as f:json.dump(manifest,f,indent=2);f.write('\n')
  print('Prepared unverified tensile-fit package; preserve instrument-native originals separately.')
 else:
  root=a.package;manifest=json.loads(read(root/'manifest.json',65536));expected=manifest.get('files_sha256')
  if manifest.get('schema_version')!=1 or manifest.get('kind')!='unverified_tensile_pilot' or not isinstance(expected,dict) or set(expected)!=set(NAMES) or manifest.get('tools')!=tools:raise ValueError('manifest or tool identity mismatch')
  files={name:read(root/name,128*1024*1024 if name=='normalized.json' else 32*1024*1024) for name in NAMES}
  if any(sha(data)!=expected[name] for name,data in files.items()):raise ValueError('package file digest mismatch')
  with tempfile.TemporaryDirectory(prefix='tensile-fit-replay-') as d:normalized,fit=calculate(files['source.csv'],files['mapping.json'],cli,Path(d))
  if normalized!=files['normalized.json'] or json.loads(fit)!=json.loads(files['fit.json']):raise ValueError('normalization or fit replay mismatch')
  print('Package hashes and same-tool replay match; measurement and conversion remain unverified.')
if __name__=='__main__':
 try:main()
 except (OSError,ValueError,KeyError,TypeError,subprocess.TimeoutExpired,json.JSONDecodeError) as e:raise SystemExit(f'Package failed: {e}')
