#!/usr/bin/env python3
"""Replay fit bindings, workbook conversion and V3 supporting-stream identity."""
import argparse,hashlib,importlib.util,json,subprocess,sys,tempfile
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];DATA=ROOT/'data/measurements/abs-prime-aon3d-reference';CLI=ROOT/'target/debug/gendesign';BINDER=ROOT/'scripts/bind-tensile-fit-to-calibration.py'
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def main():
 p=argparse.ArgumentParser(description=__doc__);p.add_argument('--output',type=Path,required=True);p.add_argument('--export',type=Path,default=DATA/'multistream-export-20261027');p.add_argument('--bindings',type=Path,default=DATA/'multistream-fit-bindings-20261027');p.add_argument('--cli',type=Path,default=CLI);a=p.parse_args()
 if a.output.exists():raise ValueError('DESTINATION_EXISTS')
 receipt=json.loads((a.bindings/'receipt.json').read_bytes());manifest=json.loads((a.export/'manifest.json').read_bytes());desc=manifest['record']['receipt']['dataset'];dataset_path=a.export/'blobs'/desc['digest']
 if sha(dataset_path)!=desc['digest'] or receipt['dataset_sha256']!=desc['digest'] or sha(a.export/'manifest.json')!=receipt['export_manifest_sha256']:raise ValueError('EXPORT_IDENTITY')
 dataset=json.loads(dataset_path.read_bytes());expected_book=json.loads((DATA/'source.json').read_bytes())['stored_files']['dogbone-tensile-results-summary.xlsx'];spec=importlib.util.spec_from_file_location('binding',BINDER);binder=importlib.util.module_from_spec(spec);spec.loader.exec_module(binder)
 with tempfile.TemporaryDirectory(prefix='abs-multi-verify-',dir=ROOT/'.work') as td:
  check=Path(td)/'conversion.json';subprocess.run([sys.executable,str(ROOT/'scripts/verify-abs-prime-pilot-conversion.py'),'--output',str(check),'--cli',str(a.cli.resolve())],check=True,capture_output=True,text=True,timeout=120)
  check_hash=sha(check)
  if check_hash!=receipt['conversion_check_sha256']:raise ValueError('CONVERSION_CHECK_MISMATCH')
  results=[]
  for item in receipt['results']:
   label=item['label'];sid=item['specimen_id'];stored_path=a.bindings/(label+'-binding.json');stored=json.loads(stored_path.read_bytes())
   if sha(stored_path)!=item['binding_sha256'] or sha(a.bindings/label/'fit.json')!=item['fit_sha256']:raise ValueError('BINDING_FILE_DIGEST')
   actual=binder.compute(a.export,a.bindings/label,a.cli.resolve(),sid)
   if actual!=stored['binding'] or stored['calibration_ready'] is not False or stored['workbook_stream_sha256']!=expected_book or stored['workbook_stream_origin']!='converted_measurement_file' or stored['workbook_stream_association']!='caller_declared_unverified' or stored['conversion_check_sha256']!=check_hash:raise ValueError('BINDING_REPLAY_MISMATCH')
   streams=[x for x in dataset['additional_streams'] if x['specimen_id']==sid and x['channel']=='source_workbook']
   if len(streams)!=1 or streams[0]['measurement']['digest']!=expected_book or streams[0]['origin']!='converted_measurement_file' or streams[0]['original_sha256'] is not None or sha(a.export/'blobs'/expected_book)!=expected_book:raise ValueError('WORKBOOK_STREAM_MISMATCH')
   results.append({'label':label,'specimen_id':sid,'source_sha256':actual['source_sha256'],'fit_sha256':actual['fit_sha256']})
 if len(results)!=6 or len({x['specimen_id'] for x in results})!=6:raise ValueError('SPECIMENS_INVALID')
 report={'status':'passed_unverified_bindings','dataset_sha256':desc['digest'],'workbook_sha256':expected_book,'conversion_check_sha256':check_hash,'bindings':results,'calibration_ready':False,'script_sha256':sha(Path(__file__)),'limitations':['caller-declared workbook associations and conversion do not authenticate source or DIC','not a physical calibration, uncertainty or material applicability decision']}
 with a.output.open('x') as f:json.dump(report,f,indent=2,allow_nan=False);f.write('\n')
 print(json.dumps(report,indent=2))
if __name__=='__main__':main()
