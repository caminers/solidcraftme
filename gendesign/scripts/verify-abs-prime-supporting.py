#!/usr/bin/env python3
"""Verify retained supporting archive members and summarize the environmental log."""
import argparse,hashlib,json,math,struct,zlib
from pathlib import Path
from datetime import datetime
import openpyxl
ROOT=Path(__file__).resolve().parents[1];DATA=ROOT/'data/measurements/abs-prime-aon3d-reference';SUPPORT=DATA/'supporting-selected-20261027'
def sha(b):return hashlib.sha256(b).hexdigest()
def main():
 p=argparse.ArgumentParser();p.add_argument('--support',type=Path,default=SUPPORT);p.add_argument('--output',type=Path,required=True);a=p.parse_args()
 if a.output.exists():raise ValueError('DESTINATION_EXISTS')
 source=json.loads((DATA/'source.json').read_bytes());central=(DATA/'archive-central-directory.bin').read_bytes();receipt=json.loads((a.support/'receipt.json').read_bytes())
 if sha(central)!=source['stored_files']['archive-central-directory.bin'] or receipt['central_directory_sha256']!=sha(central):raise ValueError('CENTRAL_IDENTITY')
 expected={'dic-notes':'5-2-Notes.txt','calibration-notes':'5-2-1-Notes.txt','temperature-logger':'Logger_Dog-bone tensile.xlsx','calibration-image':'B00001.tif'}
 if set(expected)!={v['label'] for v in receipt['members']}:raise ValueError('MEMBER_SET')
 entries={};pos=0
 for _ in range(source['central_entry_count']):
  h=struct.unpack_from('<4s6H3L5H2L',central,pos)
  if h[0]!=b'PK\x01\x02':raise ValueError('CENTRAL_INVALID')
  n=central[pos+46:pos+46+h[10]].decode();pos+=46+h[10]+h[11]+h[12]
  if n in [v['member'] for v in receipt['members']]:
   if n in entries:raise ValueError('DUPLICATE_MEMBER')
   entries[n]=h
 if pos!=len(central) or len(entries)!=len(expected):raise ValueError('CENTRAL_MEMBER_IDENTITY')
 for item in receipt['members']:
  label=item['label'];h=entries[item['member']];raw=(a.support/expected[label]).read_bytes();compressed=(a.support/(label+'.deflate')).read_bytes()
  if not item['member'].endswith('/'+expected[label]) or h[4]!=8 or len(raw)!=h[9] or len(compressed)!=h[8] or zlib.crc32(raw)!=h[7] or zlib.decompress(compressed,-15)!=raw or sha(raw)!=item['content_sha256'] or sha(compressed)!=item['compressed_sha256']:raise ValueError('MEMBER_INTEGRITY')
 w=openpyxl.load_workbook(a.support/expected['temperature-logger'],read_only=True,data_only=True)
 if w.sheetnames!=['Data','Events','Details']:raise ValueError('LOGGER_SHEETS')
 sheet=w['Data'];header=[sheet.cell(1,i).value for i in range(1,5)]
 if header!=['#','Date-Time (EST)','Ch: 1 - Temperature   (°C )','Ch: 2 - RH   (%)']:raise ValueError('LOGGER_COLUMNS')
 rows=[]
 for row in sheet.iter_rows(min_row=2,max_col=4,values_only=True):
  if isinstance(row[1],datetime) and all(isinstance(row[i],(int,float)) and not isinstance(row[i],bool) and math.isfinite(row[i]) for i in (2,3)):rows.append((row[1],float(row[2]),float(row[3])))
 if not rows or any(b[0]<=a[0] for a,b in zip(rows,rows[1:])):raise ValueError('LOGGER_TIME_INVALID')
 report={'status':'passed','members_verified':len(expected),'support_receipt_sha256':sha((a.support/'receipt.json').read_bytes()),'central_directory_sha256':sha(central),'logger':{'finite_rows':len(rows),'first_timestamp_recorded_est':rows[0][0].isoformat(),'last_timestamp_recorded_est':rows[-1][0].isoformat(),'temperature_c_range':[min(r[1] for r in rows),max(r[1] for r in rows)],'relative_humidity_percent_range':[min(r[2] for r in rows),max(r[2] for r in rows)]},'script_sha256':sha(Path(__file__).read_bytes()),'limitations':['timestamps and units relayed from workbook; instrument calibration not independently verified','logger not joined to individual specimen events','DIC notes say TIFF images are converted; acquisition originals not retained','complete publisher archive digest and specimen lineage remain unverified']}
 with a.output.open('x') as f:json.dump(report,f,indent=2,allow_nan=False);f.write('\n')
 print(json.dumps(report,indent=2))
if __name__=='__main__':main()
