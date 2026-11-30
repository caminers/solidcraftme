#!/usr/bin/env python3
"""Stage one publisher tensile file without inventing missing test metadata."""
import argparse
import csv
import hashlib
import io
import json
from pathlib import Path
import subprocess
import sys
import zipfile
import openpyxl

ROOT=Path(__file__).resolve().parents[1]
BASE=ROOT/'data/measurements/ultem-fortus-reference'
AUDIT=ROOT/'outputs/stage2-benchmarks/ultem-fortus-source-audit-20261027.json'
MEMBER='ASTM D638/Solid configurations/Test data/1.txt'
WORKBOOK='ASTM D638/Solid configurations/SpecimenData.xlsx'
def sha(b):return hashlib.sha256(b).hexdigest()
def main():
 p=argparse.ArgumentParser();p.add_argument('--source',type=Path,required=True);p.add_argument('--output',type=Path,required=True);a=p.parse_args()
 if a.source.exists() or a.output.exists():raise ValueError('DESTINATION_EXISTS')
 audit=json.loads(AUDIT.read_bytes());record=next(r for r in audit['results'] if r['standard']=='D638');archive=(BASE/'astm-d638.zip').read_bytes()
 if sha(archive)!=record['archive_sha256']:raise ValueError('ARCHIVE_HASH_MISMATCH')
 with zipfile.ZipFile(io.BytesIO(archive)) as z:
  raw=z.read(MEMBER);workbook_bytes=z.read(WORKBOOK)
  if sha(raw)!=next(x['sha256'] for x in record['test_series'] if x['specimen_id']==1) or sha(workbook_bytes)!=record['workbook_sha256']:raise ValueError('SOURCE_HASH_MISMATCH')
  workbook=openpyxl.load_workbook(io.BytesIO(workbook_bytes),read_only=True,data_only=True);rows=list(workbook.active.values);row=next(v for v in rows[1:] if v[0]==1)
  if row[1]!='X - Flat - 0 deg':raise ValueError('SPECIMEN_LABEL_CHANGED')
 a.source.mkdir();rawdir=a.source/'raw';rawdir.mkdir();(rawdir/'1.txt').write_bytes(raw)
 process={'schema_version':1,'source':'https://doi.org/10.17632/xw37dn4549.1','metadata_basis':'published study DOI 10.1016/j.matdes.2020.108810 and representative specimen workbook; effective specimen CMB not inspected','printer':{'manufacturer':'Stratasys','model':'Fortus 400mc'},'filament':{'name':'ULTEM 9085','batch':None},'recipe':{'configuration':'solid','representative_specimen_label':row[1],'slice_height_mm':0.254,'external_contours':1,'model_extrusion_temperature_c':380,'oven_temperature_c':195,'effective_profile_sha256':None,'print_speed_mm_s':None},'conditions':{'temperature_k':None,'humidity':None,'conditioning':None}}
 (a.source/'process.json').write_bytes(json.dumps(process,sort_keys=True,separators=(',',':'),allow_nan=False).encode())
 provenance={'schema_version':1,'status':'unverified_reference_provenance','dataset_doi':'10.17632/xw37dn4549.1','paper_doi':'10.1016/j.matdes.2020.108810','license':'CC BY 4.0','archive_sha256':sha(archive),'archive_member':MEMBER,'member_sha256':sha(raw),'workbook_member':WORKBOOK,'workbook_sha256':sha(workbook_bytes),'workbook_label':row[1],'reported_width_mm':row[2],'reported_thickness_mm':row[3],'reported_mass_g':row[8],'limitations':['publisher test data text is treated as converted; original instrument file identity not established','specimen-to-material frame not established','effective specimen machine file not inspected','tensile DIC suffix correspondence not established','one representative specimen does not measure variability or establish tensor constants']}
 (a.source/'provenance.json').write_text(json.dumps(provenance,indent=2)+'\n')
 headers=['specimen_id','test_status','raw_file_relative_path','raw_file_sha256','test_method','length_m','width_m','thickness_m','mass_kg','age_seconds','test_temperature_k','relative_humidity_fraction','instrument_and_calibration','force_uncertainty_n','displacement_uncertainty_m']
 entry={h:'' for h in headers};entry.update({'specimen_id':'D638-solid-1','test_status':'measured','raw_file_relative_path':'1.txt','raw_file_sha256':sha(raw),'test_method':'ASTM D638 type IV tensile; load and crosshead displacement; publisher text export','mass_kg':str(row[8]/1000),'instrument_and_calibration':'ZwickRoell Z030; instrument calibration details not supplied in this intake'})
 with (a.source/'metadata.csv').open('x',newline='') as f:w=csv.DictWriter(f,fieldnames=headers);w.writeheader();w.writerow(entry)
 command=[sys.executable,str(ROOT/'scripts/prepare-calibration-intake.py'),'--metadata',str(a.source/'metadata.csv'),'--raw-root',str(rawdir),'--process',str(a.source/'process.json'),'--origin','converted_measurement_file','--source-title','Perez ULTEM 9085 Fortus reference','--provenance-json',str(a.source/'provenance.json'),'--output',str(a.output)]
 subprocess.run(command,check=True)
 print(json.dumps({'source_sha256':sha(raw),'process_sha256':sha((a.source/'process.json').read_bytes()),'status':'prepared_unverified'}))
if __name__=='__main__':main()
