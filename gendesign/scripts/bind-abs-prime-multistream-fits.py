#!/usr/bin/env python3
"""Rebuild and bind six unverified CSV pilot fits to the V3 workbook-backed export."""
import argparse,hashlib,importlib.util,json,subprocess,sys,tempfile
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];DATA=ROOT/'data/measurements/abs-prime-aon3d-reference';FITS=DATA/'six-specimen-pilot-fits-20261027';INTAKE=DATA/'multistream-intake-20261027';EXPORT=DATA/'multistream-export-20261027';CLI=ROOT/'target/debug/gendesign';PACK=ROOT/'scripts/tensile-fit-package.py';BINDER=ROOT/'scripts/bind-tensile-fit-to-calibration.py'
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def main():
 p=argparse.ArgumentParser(description=__doc__);p.add_argument('--output',type=Path,required=True);p.add_argument('--cli',type=Path,default=CLI);a=p.parse_args()
 if a.output.exists():raise ValueError('DESTINATION_EXISTS')
 manifest=json.loads((EXPORT/'manifest.json').read_bytes());descriptor=manifest['record']['receipt']['dataset'];dataset_path=EXPORT/'blobs'/descriptor['digest']
 if sha(dataset_path)!=descriptor['digest']:raise ValueError('DATASET_DIGEST')
 dataset=json.loads(dataset_path.read_bytes());mapping=json.loads((INTAKE/'intake/mapping.json').read_bytes());ids={x['label']:x['specimen_id'] for x in mapping['specimens']};workbook_hash=json.loads((DATA/'source.json').read_bytes())['stored_files']['dogbone-tensile-results-summary.xlsx']
 if dataset['schema_version']!=3 or len(ids)!=6:raise ValueError('DATASET_SCOPE')
 spec=importlib.util.spec_from_file_location('tensile_binding',BINDER);binding=importlib.util.module_from_spec(spec);spec.loader.exec_module(binding)
 with tempfile.TemporaryDirectory(prefix='abs-multifit-',dir=a.output.resolve().parent) as td:
  stage=Path(td)/'package';stage.mkdir();check=Path(td)/'conversion.json'
  subprocess.run([sys.executable,str(ROOT/'scripts/verify-abs-prime-pilot-conversion.py'),'--output',str(check),'--cli',str(a.cli.resolve())],check=True,capture_output=True,text=True,timeout=120)
  results=[]
  for n in range(1,7):
   label=f'DB-I-{n}';specimen=ids[label];old=FITS/label;source=old/'source.csv';recipe=json.loads((old/'mapping.json').read_bytes());recipe['specimen_id']=label
   specs=[s for s in dataset['specimens'] if s['specimen_id']==specimen];streams=[v for v in dataset['additional_streams'] if v['specimen_id']==specimen and v['channel']=='source_workbook']
   if len(specs)!=1 or len(streams)!=1 or specs[0]['measurement']['digest']!=sha(source) or streams[0]['measurement']['digest']!=workbook_hash or sha(EXPORT/'blobs'/workbook_hash)!=workbook_hash or specs[0]['origin']!='converted_measurement_file' or streams[0]['origin']!='converted_measurement_file':raise ValueError('SOURCE_ASSOCIATION_MISMATCH '+label)
   mapping_path=Path(td)/(label+'-mapping.json');mapping_path.write_text(json.dumps(recipe,indent=2,allow_nan=False)+'\n');package=stage/label
   subprocess.run([sys.executable,str(PACK),'prepare','--csv',str(source),'--mapping',str(mapping_path),'--output',str(package),'--cli',str(a.cli.resolve())],check=True,capture_output=True,text=True,timeout=120)
   result=binding.compute(EXPORT,package,a.cli.resolve(),specimen)
   if result['calibration_ready'] is not False or result['source_sha256']!=sha(source) or result['label_mapping_checked'] is not True:raise ValueError('BINDING_INVALID')
   b={'binding':result,'workbook_stream_sha256':workbook_hash,'workbook_stream_origin':'converted_measurement_file','workbook_stream_association':'caller_declared_unverified','conversion_check_sha256':sha(check),'calibration_ready':False}
   (stage/(label+'-binding.json')).write_text(json.dumps(b,indent=2,allow_nan=False)+'\n');fit=json.loads((package/'fit.json').read_bytes())
   results.append({'label':label,'specimen_id':specimen,'csv_sha256':sha(source),'fit_sha256':sha(package/'fit.json'),'binding_sha256':sha(stage/(label+'-binding.json')),'young_modulus_pa':fit['young_modulus_pa']})
  report={'status':'unverified_six_fit_bindings','dataset_id':dataset['dataset_id'],'dataset_sha256':sha(dataset_path),'workbook_sha256':workbook_hash,'export_manifest_sha256':sha(EXPORT/'manifest.json'),'conversion_check_sha256':sha(check),'results':results,'calibration_ready':False,'script_sha256':sha(Path(__file__)),'limitations':['workbook-to-specimen stream and source provenance are caller claims','same-tool replay and matching hashes do not authenticate measurements or DIC conversion','only axial stiffness from one reported orientation; no complete orthotropic model or physical applicability']}
  (stage/'receipt.json').write_text(json.dumps(report,indent=2,allow_nan=False)+'\n');stage.rename(a.output)
 print(json.dumps({'status':report['status'],'bindings':len(results),'calibration_ready':False}))
if __name__=='__main__':main()
