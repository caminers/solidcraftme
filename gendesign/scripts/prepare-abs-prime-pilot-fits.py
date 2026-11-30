#!/usr/bin/env python3
"""Replayably convert six recorded workbook sheets to unverified tensile pilot fits."""
import argparse,csv,hashlib,json,math,shutil,subprocess,sys,tempfile
from pathlib import Path
import openpyxl
ROOT=Path(__file__).resolve().parents[1];DATA=ROOT/'data/measurements/abs-prime-aon3d-reference';CLI=ROOT/'target/debug/gendesign';PACKAGE=ROOT/'scripts/tensile-fit-package.py'
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def finite(v):return isinstance(v,(int,float)) and not isinstance(v,bool) and math.isfinite(v)
def main():
 p=argparse.ArgumentParser(description=__doc__);p.add_argument('--output',type=Path,required=True);p.add_argument('--cli',type=Path,default=CLI);a=p.parse_args()
 if a.output.exists():raise ValueError('DESTINATION_EXISTS')
 source=json.loads((DATA/'source.json').read_bytes());book=DATA/'dogbone-tensile-results-summary.xlsx'
 if sha(book)!=source['stored_files'][book.name]:raise ValueError('WORKBOOK_DIGEST')
 mapping=json.loads((DATA/'six-specimen-intake-20261027/intake/mapping.json').read_bytes());ids={v['label']:v['specimen_id'] for v in mapping['specimens']}
 wb=openpyxl.load_workbook(book,read_only=True,data_only=True)
 if set(ids)!={f'DB-I-{i}' for i in range(1,7)}:raise ValueError('SPECIMEN_MAPPING')
 with tempfile.TemporaryDirectory(prefix='abs-pilot-',dir=a.output.resolve().parent) as td:
  stage=Path(td)/'fits';stage.mkdir();results=[]
  for n in range(1,7):
   label=f'DB-I-{n}';s=wb[label];head=[s.cell(1,i).value for i in (1,3,4,6)]
   if head!=['Time','Image index (Image index)','Load (ADC channel 3)','Strain (Extensometer ID: 1)']:raise ValueError('COLUMN_IDENTITY')
   width,thickness,area=(s['L9'].value,s['M9'].value,s['N9'].value)
   if not all(finite(v) and v>0 for v in (width,thickness,area)) or abs(width*thickness-area)>1e-10*area:raise ValueError('AREA_MISMATCH')
   rows=[];ended=False;tail=[]
   for rownum,row in enumerate(s.iter_rows(min_row=3,max_col=6,values_only=True),start=3):
    vals=[row[i] for i in (0,2,3,5)]
    if all(v is None for v in vals):ended=True;continue
    if ended:raise ValueError('NONEMPTY_AFTER_EMPTY_ROW '+label)
    if finite(vals[0]) and vals[1] is None and finite(vals[2]) and vals[3] is None:
     if not rows or float(vals[0]) <= (tail[-1][1] if tail else rows[-1][1]):raise ValueError('TAIL_TIME_ORDER '+label)
     tail.append((rownum,float(vals[0]),float(vals[2])));continue
    if tail or not all(finite(v) for v in vals):raise ValueError('MISSING_OR_NONFINITE_ROW '+label)
    if vals[1]!=int(vals[1]) or vals[1]<1 or (rows and (vals[0]<=rows[-1][1] or int(vals[1])<=rows[-1][2])):raise ValueError('TIME_OR_INDEX_ORDER '+label)
    rows.append([rownum,float(vals[0]),int(vals[1]),float(vals[2]),float(vals[3])])
   stresses=[v[3]/area for v in rows];start=next((i for i,v in enumerate(stresses) if v>=5),None)
   if start is None:raise ValueError('LOW_STRESS_MISSING')
   end=next((i for i in range(start,len(rows)) if stresses[i]>35),None)
   if end is None or end-start<3 or any(not 5<=v<=35 for v in stresses[start:end]):raise ValueError('FIT_WINDOW_INVALID '+label)
   csvpath=stage/f'{label}.csv'
   with csvpath.open('x',newline='') as f:
    w=csv.writer(f,lineterminator='\n');w.writerow(['workbook_row','time_ms','image_index','force_n','dic_axial_strain']);w.writerows(rows)
   spec={'specimen_id':ids[label],'delimiter':',','force_column':'force_n','force_to_n':1,'axial_strain_column':'dic_axial_strain','axial_strain_to_fraction':1,'transverse_strain_column':None,'transverse_strain_to_fraction':None,'cross_section_m2':area*1e-6,'sample_start':start,'sample_end':end,'normalization_notes':f'Converted from workbook {sha(book)} sheet {label}; exploratory first 5-35 MPa window; DIC derivation and area unverified.'}
   specpath=stage/f'{label}-mapping.json';specpath.write_text(json.dumps(spec,indent=2,allow_nan=False)+'\n')
   pkg=stage/label;subprocess.run([sys.executable,str(PACKAGE),'prepare','--csv',str(csvpath),'--mapping',str(specpath),'--output',str(pkg),'--cli',str(a.cli.resolve())],check=True,capture_output=True,text=True,timeout=120)
   subprocess.run([sys.executable,str(PACKAGE),'verify','--package',str(pkg),'--cli',str(a.cli.resolve())],check=True,capture_output=True,text=True,timeout=120)
   fit=json.loads((pkg/'fit.json').read_bytes());results.append({'label':label,'specimen_id':ids[label],'paired_rows':len(rows),'unpaired_force_tail_rows':len(tail),'unpaired_tail_first_workbook_row':tail[0][0] if tail else None,'unpaired_tail_last_workbook_row':tail[-1][0] if tail else None,'sample_start':start,'sample_end_exclusive':end,'first_workbook_row':rows[start][0],'last_workbook_row':rows[end-1][0],'area_mm2':area,'csv_sha256':sha(csvpath),'fit_sha256':sha(pkg/'fit.json'),'fit':fit})
  report={'status':'unverified_pilot_fits','workbook_sha256':sha(book),'specimen_mapping_sha256':sha(DATA/'six-specimen-intake-20261027/intake/mapping.json'),'process_sha256':sha(DATA/'six-specimen-intake-20261027/source/process.json'),'script_sha256':sha(Path(__file__)),'cli_sha256':sha(a.cli),'openpyxl_version':openpyxl.__version__,'results':results,'limitations':['six sheets of one converted workbook; source and DIC calculations not authenticated','paper-derived process context not an exact captured printer profile','5-35 MPa window exploratory and not attributed to printed specimens original method','area, axes, per-specimen conditions and uncertainty require independent verification','axial data alone cannot identify orthotropic material or demonstrate physical performance']}
  (stage/'receipt.json').write_text(json.dumps(report,indent=2,allow_nan=False)+'\n');stage.rename(a.output)
 print(json.dumps({'status':report['status'],'specimens':len(results),'output':str(a.output)},indent=2))
if __name__=='__main__':main()
