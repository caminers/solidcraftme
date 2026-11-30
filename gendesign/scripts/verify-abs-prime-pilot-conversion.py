#!/usr/bin/env python3
"""Verify every derived CSV record against the preserved workbook and replay its pilot fit."""
import argparse,csv,hashlib,json,math,subprocess,sys
from pathlib import Path
import openpyxl
ROOT=Path(__file__).resolve().parents[1];DATA=ROOT/'data/measurements/abs-prime-aon3d-reference';CLI=ROOT/'target/debug/gendesign';PACKAGE=ROOT/'scripts/tensile-fit-package.py'
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def main():
 p=argparse.ArgumentParser(description=__doc__);p.add_argument('--fits',type=Path,default=DATA/'six-specimen-pilot-fits-20261027');p.add_argument('--output',type=Path,required=True);p.add_argument('--cli',type=Path,default=CLI);a=p.parse_args()
 if a.output.exists():raise ValueError('DESTINATION_EXISTS')
 source=json.loads((DATA/'source.json').read_bytes());book=DATA/'dogbone-tensile-results-summary.xlsx';receipt=json.loads((a.fits/'receipt.json').read_bytes())
 if sha(book)!=source['stored_files'][book.name] or receipt['workbook_sha256']!=sha(book):raise ValueError('WORKBOOK_DIGEST')
 wb=openpyxl.load_workbook(book,read_only=True,data_only=True);reports=[]
 for item in receipt['results']:
  label=item['label'];sheet=wb[label];csvpath=a.fits/(label+'.csv');pkg=a.fits/label
  if sha(csvpath)!=item['csv_sha256'] or sha(pkg/'fit.json')!=item['fit_sha256'] or csvpath.read_bytes()!=(pkg/'source.csv').read_bytes():raise ValueError('FIT_SOURCE_MISMATCH')
  with csvpath.open(newline='') as f:
   reader=csv.DictReader(f)
   if reader.fieldnames!=['workbook_row','time_ms','image_index','force_n','dic_axial_strain']:raise ValueError('CSV_HEADER')
   rows=list(reader)
  if len(rows)!=item['paired_rows']:raise ValueError('CSV_ROW_COUNT')
  for index,(row,source_row) in enumerate(zip(rows,sheet.iter_rows(min_row=3,max_row=len(rows)+2,max_col=6,values_only=True))):
   number=int(row['workbook_row'])
   if number!=index+3:raise ValueError('WORKBOOK_ROW_ORDER')
   expected=tuple(source_row[i] for i in (0,2,3,5))
   actual=(float(row['time_ms']),int(row['image_index']),float(row['force_n']),float(row['dic_axial_strain']))
   if actual!=expected or not all(math.isfinite(x) for x in actual):raise ValueError('CONVERSION_MISMATCH '+label)
  tail=[];last_time=float(rows[-1]['time_ms']);blank=False
  for row in sheet.iter_rows(min_row=len(rows)+3,max_col=6,values_only=True):
   values=tuple(row[i] for i in (0,2,3,5))
   if all(v is None for v in values):blank=True;continue
   if blank or not isinstance(values[0],(int,float)) or not isinstance(values[2],(int,float)) or not math.isfinite(values[0]) or not math.isfinite(values[2]) or values[1] is not None or values[3] is not None or values[0]<=last_time:raise ValueError('UNPAIRED_TAIL_INVALID')
   tail.append(values);last_time=values[0]
  if len(tail)!=item['unpaired_force_tail_rows']:raise ValueError('UNPAIRED_TAIL_COUNT')
  area=sheet['N9'].value;mapping=json.loads((pkg/'mapping.json').read_bytes());first=mapping['sample_start'];last=mapping['sample_end'];fit=json.loads((pkg/'fit.json').read_bytes())
  if mapping['cross_section_m2']!=area*1e-6 or (first,last)!=(item['sample_start'],item['sample_end_exclusive']) or fit['specimen_id']!=item['specimen_id'] or fit['qualification']!='unverified_pilot_fit' or fit['poisson_ratio'] is not None:raise ValueError('FIT_CONTEXT')
  stresses=[float(row['force_n'])/area for row in rows]
  if any(x>=5 for x in stresses[:first]) or any(not 5<=x<=35 for x in stresses[first:last]) or last>=len(stresses) or stresses[last]<=35:raise ValueError('WINDOW_MISMATCH')
  subprocess.run([sys.executable,str(PACKAGE),'verify','--package',str(pkg),'--cli',str(a.cli.resolve())],capture_output=True,text=True,check=True,timeout=120)
  reports.append({'label':label,'rows_checked':len(rows),'first_row':3,'last_row':len(rows)+2,'unpaired_force_tail_rows':item['unpaired_force_tail_rows'],'fit_window':[first,last],'young_modulus_pa':fit['young_modulus_pa'],'workbook_cached_modulus_gpa':sheet['P5'].value})
 if len(reports)!=6 or len({x['label'] for x in reports})!=6:raise ValueError('SPECIMENS_INVALID')
 report={'status':'passed_conversion_and_same_tool_replay','workbook_sha256':sha(book),'fit_receipt_sha256':sha(a.fits/'receipt.json'),'script_sha256':sha(Path(__file__)),'specimens':reports,'limitations':['cell equality and replay do not authenticate specimen measurements or conversion origin','not independent validation of DIC, fitting assumptions, dimensions or process','one orientation does not establish an orthotropic material model']}
 with a.output.open('x') as f:json.dump(report,f,indent=2,allow_nan=False);f.write('\n')
 print(json.dumps(report,indent=2))
if __name__=='__main__':main()
