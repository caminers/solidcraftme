#!/usr/bin/env python3
"""Stage six workbook sheets as a single unverified printed-ABS reference dataset."""
import argparse,csv,hashlib,json,shutil,subprocess,sys,tempfile
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];REFERENCE=ROOT/'data/measurements/abs-prime-aon3d-reference';CLI=ROOT/'target/debug/gendesign'
def sha(path):return hashlib.sha256(path.read_bytes()).hexdigest()
def main():
 p=argparse.ArgumentParser(description=__doc__);p.add_argument('--output',type=Path,required=True);p.add_argument('--cli',type=Path,default=CLI);a=p.parse_args()
 if a.output.exists():raise ValueError('DESTINATION_EXISTS')
 source=json.loads((REFERENCE/'source.json').read_bytes());book=REFERENCE/'dogbone-tensile-results-summary.xlsx'
 if sha(book)!=source['stored_files'][book.name]:raise ValueError('REFERENCE_DIGEST')
 with tempfile.TemporaryDirectory(prefix='abs-prime-intake-',dir=a.output.resolve().parent) as td:
  stage=Path(td)/'package';(stage/'source/raw').mkdir(parents=True);raw=stage/'source/raw'/book.name;shutil.copyfile(book,raw)
  process={'schema_version':1,'status':'reported_research_context_not_effective_printer_profile','dataset_doi':'10.17632/4h2v2yctf4.1','paper_doi':'10.1016/j.jmrt.2023.05.088','printer':{'manufacturer':'AON3D','model':'M2+'},'material':{'name':'ABS Prime','lot':None},'reported_process':{'build_orientation':'XYZ','gauge_raster_degrees':0,'nominal_infill_percent':100,'layer_height_mm':0.2,'nozzle_diameter_mm':0.4,'nozzle_temperature_c':240,'bed_temperature_c':100,'chamber_temperature_c':90,'printing_speed_mm_per_min':2400,'slicer':'Simplify3D 4.1.2','effective_profile_sha256':None},'limitations':['reported publication context only; actual individual toolpaths not inspected','same study recipe is not an exact target SolidCraft process profile','material axes and orientation per specimen unverified']}
  process_path=stage/'source/process.json';process_path.write_bytes(json.dumps(process,sort_keys=True,separators=(',',':'),allow_nan=False).encode())
  provenance={'schema_version':1,'status':'unverified_reference_provenance','dataset_doi':'10.17632/4h2v2yctf4.1','paper_doi':'10.1016/j.jmrt.2023.05.088','license':'CC BY 4.0','publisher_archive_sha256':source['publisher_archive_sha256'],'publisher_archive_sha256_verified':False,'workbook_sha256':sha(book),'workbook_sheet_mapping':{f'DB-I-{n}':f'DB-I-{n}' for n in range(1,7)},'limitations':['all specimens refer to different sheets of one shared derived workbook, not six original instrument files','source archive and individual specimen lineage unverified','converted DIC images available for one specimen only','instrument calibration, local axes, dimensions and individual environment not independently verified','one orientation does not determine a complete orthotropic tensor']}
  provenance_path=stage/'source/provenance.json';provenance_path.write_text(json.dumps(provenance,indent=2)+'\n')
  headers=['specimen_id','test_status','raw_file_relative_path','raw_file_sha256','test_method','length_m','width_m','thickness_m','mass_kg','age_seconds','test_temperature_k','relative_humidity_fraction','instrument_and_calibration','force_uncertainty_n','displacement_uncertainty_m'];metadata=stage/'source/metadata.csv'
  with metadata.open('x',newline='') as f:
   w=csv.DictWriter(f,fieldnames=headers);w.writeheader()
   for n in range(1,7):
    row={h:'' for h in headers};row.update({'specimen_id':f'DB-I-{n}','test_status':'measured','raw_file_relative_path':book.name,'raw_file_sha256':sha(book),'test_method':'Reported ASTM D638 Type I tensile; DIC-derived strain and ADC load; shared workbook','instrument_and_calibration':'Reported Instron E3000 and 2D DIC; individual calibration evidence not verified'});w.writerow(row)
  cmd=[sys.executable,str(ROOT/'scripts/prepare-calibration-intake.py'),'--metadata',str(metadata),'--raw-root',str(raw.parent),'--process',str(process_path),'--origin','converted_measurement_file','--source-title','Rodrigues AON3D ABS Prime reference','--provenance-json',str(provenance_path),'--output',str(stage/'intake')]
  subprocess.run(cmd,check=True,capture_output=True,text=True,timeout=120)
  check=subprocess.run([str(a.cli.resolve()),'calibration-check',str(stage/'intake/dataset.json'),str(stage/'intake/raw')],check=True,capture_output=True,text=True,timeout=120);result=json.loads(check.stdout)
  if result['calibration_ready'] is not False or result['status']!='locally_checked_unverified' or result['specimen_count']!=6 or result['unique_raw_files']!=1 or result['mapping_consistency_checked'] is not True:raise ValueError('INTAKE_SCOPE')
  report={'status':'prepared_unverified_reference_only','workbook_sha256':sha(book),'process_sha256':sha(process_path),'metadata_sha256':sha(metadata),'provenance_sha256':sha(provenance_path),'dataset_sha256':sha(stage/'intake/dataset.json'),'checker_report':result,'cli_sha256':sha(a.cli),'script_sha256':sha(Path(__file__)),'limitations':['shared converted workbook and author-reported context, not six original instrument files','no revision-bound actual printer process profile','not calibrated or applicable; specimen identity, calibration, axes and full orthotropy remain unverified']}
  (stage/'receipt.json').write_text(json.dumps(report,indent=2,allow_nan=False)+'\n');stage.rename(a.output)
 print(json.dumps(report,indent=2))
if __name__=='__main__':main()
