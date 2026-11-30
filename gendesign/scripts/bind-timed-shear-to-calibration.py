#!/usr/bin/env python3
"""Bind an unverified paired shear fit to a converted calibration measurement."""
import argparse,hashlib,json,subprocess,tempfile
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];TIMED=ROOT/'scripts/timed-shear-fit-package.py';BIND=ROOT/'scripts/bind-shear-fit-to-calibration.py'
def read(path,limit):
 if path.is_symlink() or not path.is_file():raise ValueError('REGULAR_FILE_REQUIRED')
 with path.open('rb') as f:data=f.read(limit+1)
 if not data or len(data)>limit:raise ValueError('FILE_SIZE_INVALID')
 return data
def sha(b):return hashlib.sha256(b).hexdigest()
def command(args):
 r=subprocess.run(args,capture_output=True,text=True,timeout=120)
 if r.returncode:raise ValueError('VERIFY_FAILED: '+r.stderr[-700:])
 return r.stdout
def compute(export,package,cli,specimen_id):
 command(['python3',str(TIMED),'verify','--package',str(package),'--cli',str(cli)])
 manifest=json.loads(read(export/'manifest.json',2*1024*1024));desc=manifest['record']['receipt']['dataset'];dataset_bytes=read(export/'blobs'/desc['digest'],2*1024*1024)
 if sha(dataset_bytes)!=desc['digest']:raise ValueError('DATASET_DIGEST_INVALID')
 dataset=json.loads(dataset_bytes);matches=[x for x in dataset['specimens'] if x['specimen_id']==specimen_id]
 if len(matches)!=1 or matches[0]['origin']!='converted_measurement_file':raise ValueError('CONVERTED_SPECIMEN_REQUIRED')
 with tempfile.TemporaryDirectory(prefix='timed-shear-binding-') as d:
  binding=Path(d)/'binding.json';command(['python3',str(BIND),'--calibration-export',str(export),'--fit-package',str(package/'fit'),'--cli',str(cli),'--specimen-id',specimen_id,'--output',str(binding)]);base=json.loads(read(binding,65536))
 paired=json.loads(read(package/'pairing'/'manifest.json',65536));wrapper=read(package/'manifest.json',65536)
 if base['source_sha256']!=paired['paired_sha256']:raise ValueError('PAIRED_SOURCE_MISMATCH')
 result={'schema_version':1,'status':'unverified_timed_shear_fit_binding','binding':base,'timed_package_manifest_sha256':sha(wrapper),'pairing_manifest_sha256':sha(read(package/'pairing'/'manifest.json',65536)),'source_stress_sha256':paired['stress_sha256'],'source_strain_sha256':paired['strain_sha256'],'paired_measurement_sha256':paired['paired_sha256'],'calibration_ready':False,'limitations':['two source streams remain in the external timed fit package, not the calibration export','same-clock assertion and source conversion are not authenticated','fit and binding do not establish material axes or calibration applicability']}
 if dataset['schema_version']==3:
  streams=dataset.get('additional_streams',[]);selected={}
  for channel,key,filename in [('shear_stress','stress_sha256','stress.csv'),('engineering_shear_strain','strain_sha256','strain.csv')]:
   found=[s for s in streams if s['specimen_id']==specimen_id and s['channel']==channel]
   if len(found)!=1 or found[0]['measurement']['digest']!=paired[key]:raise ValueError('TIMED_STREAM_ASSOCIATION_MISMATCH: '+channel)
   item=found[0];source=read(package/'pairing'/filename,32*1024*1024);stored=read(export/'blobs'/paired[key],32*1024*1024)
   if source!=stored or sha(stored)!=paired[key] or len(stored)!=item['measurement']['bytes']:raise ValueError('TIMED_STREAM_BYTES_MISMATCH: '+channel)
   selected[channel]={'sha256':paired[key],'origin':item['origin'],'original_sha256':item['original_sha256']}
  result.update({'schema_version':2,'stream_evidence':selected,'limitations':['stream specimen association, origin and common-clock assertion are caller claims','matching hashes and timestamps do not authenticate source conversion, measurement or synchronization','fit and binding do not establish material axes or calibration applicability']})
 return result
def main():
 p=argparse.ArgumentParser();p.add_argument('--calibration-export',type=Path,required=True);p.add_argument('--timed-package',type=Path,required=True);p.add_argument('--cli',type=Path,required=True);p.add_argument('--specimen-id',required=True);g=p.add_mutually_exclusive_group(required=True);g.add_argument('--output',type=Path);g.add_argument('--verify',type=Path);a=p.parse_args()
 r=compute(a.calibration_export,a.timed_package,a.cli.resolve(strict=True),a.specimen_id)
 if a.output:
  with a.output.open('x') as f:json.dump(r,f,indent=2);f.write('\n')
 elif json.loads(read(a.verify,65536))!=r:raise ValueError('BINDING_MISMATCH')
 print('Timed fit binding and source identities match; clock and physical applicability remain unverified.')
if __name__=='__main__':
 try:main()
 except (OSError,ValueError,KeyError,TypeError,subprocess.TimeoutExpired,json.JSONDecodeError) as e:raise SystemExit(f'Timed binding failed: {e}')
