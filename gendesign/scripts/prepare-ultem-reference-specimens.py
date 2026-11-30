#!/usr/bin/env python3
"""Stage each representative tensile record separately as unverified reference data."""
import argparse
import csv
import hashlib
import io
import json
import math
import subprocess
import sys
import zipfile
from pathlib import Path
import openpyxl

ROOT=Path(__file__).resolve().parents[1]
BASE=ROOT/'data/measurements/ultem-fortus-reference'
AUDIT=ROOT/'outputs/stage2-benchmarks/ultem-fortus-source-audit-20261027.json'
WORKBOOK='ASTM D638/Solid configurations/SpecimenData.xlsx'
PREFIX='ASTM D638/Solid configurations/Test data/'
HEADERS=['specimen_id','test_status','raw_file_relative_path','raw_file_sha256','test_method','length_m','width_m','thickness_m','mass_kg','age_seconds','test_temperature_k','relative_humidity_fraction','instrument_and_calibration','force_uncertainty_n','displacement_uncertainty_m']
def sha(b):return hashlib.sha256(b).hexdigest()

def main():
    p=argparse.ArgumentParser();p.add_argument('--output',type=Path,required=True);p.add_argument('--cli',type=Path,required=True);a=p.parse_args()
    if a.output.exists():raise ValueError('DESTINATION_EXISTS')
    archive=(BASE/'astm-d638.zip').read_bytes();audit=json.loads(AUDIT.read_bytes());record=next(x for x in audit['results'] if x['standard']=='D638')
    if sha(archive)!=record['archive_sha256']:raise ValueError('ARCHIVE_HASH_MISMATCH')
    expected={r['specimen_id']:r['sha256'] for r in record['test_series']}
    if set(expected)!=set(range(1,19)):raise ValueError('SPECIMEN_SET_MISMATCH')
    cli=a.cli.resolve(strict=True);a.output.mkdir();entries=[]
    with zipfile.ZipFile(io.BytesIO(archive)) as z:
        book=z.read(WORKBOOK)
        if sha(book)!=record['workbook_sha256']:raise ValueError('WORKBOOK_HASH_MISMATCH')
        rows=list(openpyxl.load_workbook(io.BytesIO(book),read_only=True,data_only=True).active.values)
        if rows[0][:4]!=('#','Sample Description','Width (mm)','Thickness (mm)'):raise ValueError('WORKBOOK_HEADER_MISMATCH')
        records={r[0]:r for r in rows[1:] if isinstance(r[0],int)}
        if set(records)!=set(expected):raise ValueError('WORKBOOK_SPECIMEN_MISMATCH')
        for n in sorted(expected):
            row=records[n];member=f'{PREFIX}{n}.txt';raw=z.read(member)
            if sha(raw)!=expected[n] or not isinstance(row[1],str) or not row[1].strip():raise ValueError('SOURCE_IDENTITY_MISMATCH')
            d=a.output/f'specimen-{n:02}';source=d/'source';rawdir=source/'raw';rawdir.mkdir(parents=True);(rawdir/f'{n}.txt').write_bytes(raw)
            process={'schema_version':1,'source':'https://doi.org/10.17632/xw37dn4549.1','metadata_basis':'published study and specimen workbook; executed specimen recipe unverified','printer':{'manufacturer':'Stratasys','model':'Fortus 400mc'},'filament':{'name':'ULTEM 9085','batch':None},'recipe':{'configuration':'solid','representative_specimen_label':row[1],'slice_height_mm':0.254,'external_contours':1,'model_extrusion_temperature_c':380,'oven_temperature_c':195,'effective_profile_sha256':None,'print_speed_mm_s':None},'conditions':{'temperature_k':None,'humidity':None,'conditioning':None}}
            process_bytes=json.dumps(process,sort_keys=True,separators=(',',':'),allow_nan=False).encode();(source/'process.json').write_bytes(process_bytes)
            def finite_or_none(x):
                return x if isinstance(x,(int,float)) and not isinstance(x,bool) and math.isfinite(x) else None
            provenance={'schema_version':1,'status':'unverified_reference_provenance','dataset_doi':'10.17632/xw37dn4549.1','paper_doi':'10.1016/j.matdes.2020.108810','license':'CC BY 4.0','archive_sha256':sha(archive),'archive_member':member,'member_sha256':sha(raw),'workbook_member':WORKBOOK,'workbook_sha256':sha(book),'workbook_label':row[1],'reported_width_mm':finite_or_none(row[2]),'reported_thickness_mm':finite_or_none(row[3]),'reported_mass_g':finite_or_none(row[8]),'reported_longitudinal_dic_gauge_mm':finite_or_none(row[9]),'reported_transverse_dic_gauge_mm':finite_or_none(row[10]),'limitations':['text export; instrument-native source identity not established','specimen frame and effective executed recipe unverified','DIC correspondence and load synchronization unverified','one representative per listed configuration; no replicate variability or full tensor']}
            (source/'provenance.json').write_text(json.dumps(provenance,indent=2,allow_nan=False)+'\n')
            entry=dict.fromkeys(HEADERS,'');entry.update({'specimen_id':f'D638-solid-{n}','test_status':'measured','raw_file_relative_path':f'{n}.txt','raw_file_sha256':sha(raw),'test_method':'ASTM D638 type IV tensile; load and crosshead displacement; publisher text export','instrument_and_calibration':'ZwickRoell Z030; calibration details not supplied'})
            mass=finite_or_none(row[8])
            if mass is not None and mass>0:entry['mass_kg']=str(mass/1000)
            with (source/'metadata.csv').open('x',newline='') as f:w=csv.DictWriter(f,fieldnames=HEADERS);w.writeheader();w.writerow(entry)
            out=d/'intake';cmd=[sys.executable,str(ROOT/'scripts/prepare-calibration-intake.py'),'--metadata',str(source/'metadata.csv'),'--raw-root',str(rawdir),'--process',str(source/'process.json'),'--origin','converted_measurement_file','--source-title','Perez ULTEM 9085 Fortus reference','--provenance-json',str(source/'provenance.json'),'--output',str(out)]
            subprocess.run(cmd,check=True,capture_output=True,text=True,timeout=60)
            checked=subprocess.run([str(cli),'calibration-check',str(out/'dataset.json'),str(out/'raw')],check=True,capture_output=True,text=True,timeout=60)
            report=json.loads(checked.stdout)
            if report.get('status')!='locally_checked_unverified' or report.get('calibration_ready') is not False or report.get('specimen_count')!=1 or report.get('reference_provenance_present') is not True:raise ValueError('CHECKER_SCOPE_INVALID')
            entries.append({'specimen':n,'label':row[1],'raw_sha256':sha(raw),'process_sha256':sha(process_bytes),'dataset_sha256':sha((out/'dataset.json').read_bytes()),'checker_report_sha256':sha(checked.stdout.encode()),'checker_report':report})
    manifest={'status':'prepared_unverified_reference_only','specimens':entries,'source_archive_sha256':sha(archive),'workbook_sha256':sha(book),'source_audit_sha256':sha(AUDIT.read_bytes()),'cli_sha256':sha(cli.read_bytes()),'script_sha256':sha(Path(__file__).read_bytes()),'limitations':['separate unregistered specimen intakes do not certify executed recipes','representative specimens are different configurations, not replicate measurements','unknown specimen axes, DIC alignment, batch and physical applicability','no full orthotropic tensor or production admission']}
    (a.output/'manifest.json').write_text(json.dumps(manifest,indent=2,allow_nan=False)+'\n');print('Prepared and checked 18 separate unverified reference specimen intakes.')
if __name__=='__main__':main()
