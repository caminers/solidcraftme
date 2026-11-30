#!/usr/bin/env python3
"""Stage six paired CSV measurements with the shared converted workbook as supporting streams."""
import argparse,csv,hashlib,json,shutil,subprocess,sys,tempfile
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];DATA=ROOT/'data/measurements/abs-prime-aon3d-reference';OLD=DATA/'six-specimen-intake-20261027';FITS=DATA/'six-specimen-pilot-fits-20261027';CLI=ROOT/'target/debug/gendesign'
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def main():
 p=argparse.ArgumentParser(description=__doc__);p.add_argument('--output',type=Path,required=True);p.add_argument('--cli',type=Path,default=CLI);a=p.parse_args()
 if a.output.exists():raise ValueError('DESTINATION_EXISTS')
 with tempfile.TemporaryDirectory(prefix='abs-multistream-',dir=a.output.resolve().parent) as d:
  stage=Path(d)/'package';raw=stage/'source/raw';raw.mkdir(parents=True);temp=Path(d)/'conversion-check.json'
  subprocess.run([sys.executable,str(ROOT/'scripts/verify-abs-prime-pilot-conversion.py'),'--output',str(temp),'--cli',str(a.cli.resolve())],check=True,capture_output=True,text=True,timeout=120)
  book=DATA/'dogbone-tensile-results-summary.xlsx';shutil.copyfile(book,raw/book.name)
  for n in range(1,7):shutil.copyfile(FITS/f'DB-I-{n}.csv',raw/f'DB-I-{n}.csv')
  process=stage/'source/process.json';shutil.copyfile(OLD/'source/process.json',process)
  provenance=json.loads((OLD/'source/provenance.json').read_bytes());provenance['conversion']='Each primary CSV preserves the paired time, image index, ADC load and DIC strain rows of the correspondingly named workbook sheet; unpaired force tails are recorded separately in pilot evidence.';provenance['conversion_check_sha256']=sha(temp);provenance['limitations'].append('CSV-to-workbook conversion checked by same-workspace tooling; source and measurement not authenticated')
  prov=stage/'source/provenance.json';prov.write_text(json.dumps(provenance,indent=2)+'\n')
  with (OLD/'source/metadata.csv').open(newline='') as f:reader=csv.DictReader(f);headers=reader.fieldnames;rows=list(reader)
  for row in rows:
   name=row['specimen_id']+'.csv';row['raw_file_relative_path']=name;row['raw_file_sha256']=sha(raw/name);row['test_method']='Reported ASTM D638 Type I tensile; paired DIC and ADC columns converted from workbook'
  metadata=stage/'source/metadata.csv'
  with metadata.open('x',newline='') as f:w=csv.DictWriter(f,fieldnames=headers);w.writeheader();w.writerows(rows)
  entries=[{'specimen_label':row['specimen_id'],'channel':'source_workbook','raw_file_relative_path':book.name,'sha256':sha(book),'origin':'converted_measurement_file','original_sha256':None} for row in rows]
  streams=stage/'source/streams.json';streams.write_text(json.dumps(entries,indent=2)+'\n')
  prep=[sys.executable,str(ROOT/'scripts/prepare-calibration-intake.py'),'--metadata',str(metadata),'--raw-root',str(raw),'--process',str(process),'--origin','converted_measurement_file','--source-title','Rodrigues AON3D ABS Prime reference','--provenance-json',str(prov),'--streams-json',str(streams),'--output',str(stage/'intake')]
  subprocess.run(prep,check=True,capture_output=True,text=True,timeout=120)
  result=json.loads(subprocess.run([str(a.cli.resolve()),'calibration-check',str(stage/'intake/dataset.json'),str(stage/'intake/raw')],check=True,capture_output=True,text=True,timeout=120).stdout)
  if result['specimen_count']!=6 or result['additional_stream_count']!=6 or result['dataset_schema_version']!=3 or result['calibration_ready'] is not False or result['mapping_consistency_checked'] is not True:raise ValueError('MULTISTREAM_SCOPE')
  receipt={'status':'prepared_unverified','workbook_sha256':sha(book),'conversion_check_sha256':sha(temp),'dataset_sha256':sha(stage/'intake/dataset.json'),'process_sha256':sha(process),'checker_report':result,'script_sha256':sha(Path(__file__)),'limitations':['shared workbook and associated CSV conversions are not authenticated measurements','source_workbook stream association is a caller claim','no actual revision-bound printer profile or physical material qualification']}
  (stage/'receipt.json').write_text(json.dumps(receipt,indent=2)+'\n');stage.rename(a.output)
 print(json.dumps({'status':'prepared_unverified','specimens':6,'streams':6}))
if __name__=='__main__':main()
