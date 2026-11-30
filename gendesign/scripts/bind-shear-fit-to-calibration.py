#!/usr/bin/env python3
"""Bind an unverified shear pilot package to one specimen in a verified calibration export."""
import argparse,hashlib,json,subprocess
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];PACKAGE_TOOL=ROOT/'scripts/shear-fit-package.py';sha=lambda b:hashlib.sha256(b).hexdigest()
def read(path,limit):
 if path.is_symlink() or not path.is_file():raise ValueError(f'not a regular file: {path}')
 with path.open('rb') as f:b=f.read(limit+1)
 if not b or len(b)>limit:raise ValueError(f'empty or oversized file: {path}')
 return b

def command(args):
 p=subprocess.run(args,capture_output=True,text=True,timeout=120)
 if p.returncode:raise ValueError(f'verification failed: {p.stderr[-1000:]}')
 return p.stdout

def compute(export,package,cli,specimen_id):
 command(['python3',str(PACKAGE_TOOL),'verify','--package',str(package),'--cli',str(cli)])
 inspected=json.loads(command([str(cli),'inspect-calibration-export',str(export)]))
 if inspected.get('status')!='integrity_checked_unverified' or inspected.get('calibration_ready') is not False:raise ValueError('calibration export status invalid')
 export_manifest=read(export/'manifest.json',2*1024*1024);manifest=json.loads(export_manifest);descriptor=manifest['record']['receipt']['dataset'];dataset_bytes=read(export/'blobs'/descriptor['digest'],2*1024*1024)
 if sha(dataset_bytes)!=descriptor['digest']:raise ValueError('dataset digest mismatch')
 dataset=json.loads(dataset_bytes);matches=[s for s in dataset['specimens'] if s['specimen_id']==specimen_id]
 if len(matches)!=1:raise ValueError('specimen not found or ambiguous')
 specimen=matches[0];fit_manifest=read(package/'manifest.json',65536);fit=json.loads(read(package/'fit.json',2*1024*1024));source=read(package/'source.csv',32*1024*1024)
 if fit['source_sha256']!=sha(source) or specimen['measurement']['digest']!=sha(source):raise ValueError('fit source does not match specimen raw measurement')
 if dataset.get('mapping_scheme'):
  docs=[d for d in dataset['supporting_documents'] if d['role']=='specimen_label_mapping']
  if len(docs)!=1:raise ValueError('specimen mapping missing')
  mapping_bytes=read(export/'blobs'/docs[0]['digest'],2*1024*1024)
  if sha(mapping_bytes)!=docs[0]['digest']:raise ValueError('specimen mapping digest mismatch')
  entries=[x for x in json.loads(mapping_bytes)['specimens'] if x['specimen_id']==specimen_id]
  if len(entries)!=1 or entries[0]['label']!=fit['specimen_id'] or entries[0]['raw_sha256']!=fit['source_sha256']:raise ValueError('specimen label mapping mismatch')
  label_checked=True
 else:
  if fit['specimen_id']!=specimen_id:raise ValueError('unmapped dataset requires exact specimen UUID in fit')
  label_checked=False
 return {'schema_version':1,'status':'unverified_shear_fit_binding','project_id':inspected['project_id'],'dataset_id':inspected['dataset_id'],'revision_id':inspected['revision_id'],'specimen_id':specimen_id,'mode':fit['mode'],'source_sha256':sha(source),'dataset_sha256':descriptor['digest'],'calibration_export_manifest_sha256':sha(export_manifest),'fit_package_manifest_sha256':sha(fit_manifest),'fit_sha256':sha(read(package/'fit.json',2*1024*1024)),'label_mapping_checked':label_checked,'calibration_ready':False,'limitations':['hashes and same-tool replay are not source authentication','measurement method, stress conversion and specimen axes are not verified','binding does not register a fit with the service or establish calibration applicability']}

def main():
 p=argparse.ArgumentParser(description=__doc__);p.add_argument('--calibration-export',type=Path,required=True);p.add_argument('--fit-package',type=Path,required=True);p.add_argument('--cli',type=Path,required=True);p.add_argument('--specimen-id',required=True);g=p.add_mutually_exclusive_group(required=True);g.add_argument('--output',type=Path);g.add_argument('--verify',type=Path);a=p.parse_args();result=compute(a.calibration_export,a.fit_package,a.cli.resolve(strict=True),a.specimen_id)
 if a.output:
  with a.output.open('x',encoding='utf-8') as f:json.dump(result,f,indent=2);f.write('\n')
 else:
  if json.loads(read(a.verify,65536))!=result:raise ValueError('binding record mismatch')
 print('Binding identities match; the measurement, fit and physical applicability remain unverified.')
if __name__=='__main__':
 try:main()
 except (OSError,ValueError,KeyError,TypeError,subprocess.TimeoutExpired,json.JSONDecodeError) as e:raise SystemExit(f'Binding failed: {e}')
