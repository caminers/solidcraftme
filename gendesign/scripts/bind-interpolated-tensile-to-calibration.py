#!/usr/bin/env python3
"""Bind an interpolated tensile fit and its sources to unverified calibration data."""
import argparse,hashlib,json,subprocess,tempfile
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];TIMED=ROOT/'scripts/interpolated-tensile-fit-package.py';BIND=ROOT/'scripts/bind-tensile-fit-to-calibration.py'
def read(path,limit):
 if path.is_symlink() or not path.is_file():raise ValueError('REGULAR_FILE_REQUIRED')
 with path.open('rb') as f:data=f.read(limit+1)
 if not data or len(data)>limit:raise ValueError('FILE_SIZE_INVALID')
 return data
def sha(data):return hashlib.sha256(data).hexdigest()
def call(args):
 p=subprocess.run(list(map(str,args)),capture_output=True,text=True,timeout=120)
 if p.returncode:raise ValueError('VERIFY_FAILED: '+p.stderr[-1000:])
def compute(export,package,cli,specimen_id):
 call(['python3',TIMED,'verify','--package',package,'--cli',cli])
 manifest=json.loads(read(export/'manifest.json',2*1024*1024));desc=manifest['record']['receipt']['dataset'];data=read(export/'blobs'/desc['digest'],2*1024*1024)
 if sha(data)!=desc['digest']:raise ValueError('DATASET_DIGEST_INVALID')
 dataset=json.loads(data);matches=[s for s in dataset['specimens'] if s['specimen_id']==specimen_id]
 if dataset['schema_version']!=3 or len(matches)!=1 or matches[0]['origin']!='converted_measurement_file':raise ValueError('V3_CONVERTED_SPECIMEN_REQUIRED')
 with tempfile.TemporaryDirectory(prefix='timed-tensile-binding-') as d:
  dest=Path(d)/'binding.json';call(['python3',BIND,'--calibration-export',export,'--fit-package',package/'fit','--cli',cli,'--specimen-id',specimen_id,'--output',dest]);base=json.loads(read(dest,65536))
 pair_bytes=read(package/'pairing'/'manifest.json',65536);pair=json.loads(pair_bytes);wrapper=read(package/'manifest.json',65536)
 if base['source_sha256']!=pair['paired_sha256']:raise ValueError('PAIRED_SOURCE_MISMATCH')
 expected={'force_n':'tensile_force','axial_strain':'tensile_axial_strain','lateral_strain':'tensile_lateral_strain'};channels=pair['channels'];streams=dataset.get('additional_streams',[]);selected={}
 for key in channels:
  channel=expected[key];items=[s for s in streams if s['specimen_id']==specimen_id and s['channel']==channel]
  if len(items)!=1 or items[0]['measurement']['digest']!=channels[key]['sha256']:raise ValueError('TIMED_STREAM_ASSOCIATION_MISMATCH: '+channel)
  item=items[0];source=read(package/'pairing'/channels[key]['file'],32*1024*1024);stored=read(export/'blobs'/channels[key]['sha256'],32*1024*1024)
  if source!=stored or sha(stored)!=channels[key]['sha256'] or len(stored)!=item['measurement']['bytes']:raise ValueError('TIMED_STREAM_BYTES_MISMATCH: '+channel)
  selected[channel]={'sha256':sha(stored),'origin':item['origin'],'original_sha256':item['original_sha256']}
 return {'schema_version':1,'status':'unverified_interpolated_tensile_fit_binding','binding':base,'timed_package_manifest_sha256':sha(wrapper),'pairing_manifest_sha256':sha(pair_bytes),'paired_measurement_sha256':pair['paired_sha256'],'stream_evidence':selected,'maximum_gap_s':pair['maximum_gap_s'],'interpolation_stats':pair['interpolation_stats'],'calibration_ready':False,'limitations':['stream specimen association, origin and common-clock assertion are caller claims','interpolation may introduce bias and correlated errors; gap choice is not validated','matching hashes and timestamps do not authenticate source conversion, measurement or synchronization','fit and binding do not establish material axes or calibration applicability']}
def main():
 p=argparse.ArgumentParser();p.add_argument('--calibration-export',type=Path,required=True);p.add_argument('--timed-package',type=Path,required=True);p.add_argument('--cli',type=Path,required=True);p.add_argument('--specimen-id',required=True);g=p.add_mutually_exclusive_group(required=True);g.add_argument('--output',type=Path);g.add_argument('--verify',type=Path);a=p.parse_args();result=compute(a.calibration_export,a.timed_package,a.cli.resolve(strict=True),a.specimen_id)
 if a.output:
  with a.output.open('x') as f:json.dump(result,f,indent=2,allow_nan=False);f.write('\n')
 elif json.loads(read(a.verify,65536))!=result:raise ValueError('BINDING_MISMATCH')
 print('Timed tensile source and fit identities match; physical applicability remains unverified.')
if __name__=='__main__':
 try:main()
 except (OSError,ValueError,KeyError,TypeError,subprocess.TimeoutExpired,json.JSONDecodeError) as e:raise SystemExit(f'Timed tensile binding failed: {e}')
