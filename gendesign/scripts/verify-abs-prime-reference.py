#!/usr/bin/env python3
"""Check retained selected publisher workbook bytes and specimen-sheet structure."""
import argparse, hashlib, json, math, struct, zlib
from pathlib import Path
import openpyxl
ROOT=Path(__file__).resolve().parents[1]
DATA=ROOT/'data/measurements/abs-prime-aon3d-reference'
def sha(data):return hashlib.sha256(data).hexdigest()
def main():
 p=argparse.ArgumentParser(description=__doc__);p.add_argument('--data',type=Path,default=DATA);p.add_argument('--output',type=Path,required=True);a=p.parse_args()
 if a.output.exists():raise ValueError('DESTINATION_EXISTS')
 info=json.loads((a.data/'source.json').read_bytes())
 for name,digest in info['stored_files'].items():
  if sha((a.data/name).read_bytes())!=digest:raise ValueError('STORED_FILE_DIGEST_MISMATCH')
 raw=(a.data/'dogbone-workbook.deflate').read_bytes();workbook=(a.data/'dogbone-tensile-results-summary.xlsx').read_bytes();central=(a.data/'archive-central-directory.bin').read_bytes()
 if len(raw)!=info['member_compressed_bytes'] or len(workbook)!=info['member_uncompressed_bytes'] or len(central)!=info['central_directory_bytes'] or zlib.decompress(raw,-15)!=workbook or format(zlib.crc32(workbook),'08x')!=info['member_crc32']:raise ValueError('MEMBER_INTEGRITY')
 pos=0;match=[]
 for _ in range(info['central_entry_count']):
  h=struct.unpack_from('<4s6H3L5H2L',central,pos)
  if h[0]!=b'PK\x01\x02':raise ValueError('CENTRAL_DIRECTORY_INVALID')
  name=central[pos+46:pos+46+h[10]].decode('utf-8');extra=central[pos+46+h[10]:pos+46+h[10]+h[11]];pos+=46+h[10]+h[11]+h[12]
  if name==info['member']:
   if h[4]!=8 or h[7]!=zlib.crc32(workbook) or h[8]!=len(raw) or h[9]!=len(workbook) or h[16]!=0xffffffff or extra[:4]!=b'\x01\x00\x08\x00':raise ValueError('CENTRAL_ENTRY_MISMATCH')
   match.append(struct.unpack_from('<Q',extra,4)[0])
 if pos!=len(central) or len(match)!=1 or match[0]+30+len(info['member'].encode('utf-8'))!=info['member_compressed_offset']:raise ValueError('CENTRAL_DIRECTORY_IDENTITY')
 w=openpyxl.load_workbook(a.data/'dogbone-tensile-results-summary.xlsx',read_only=True,data_only=True)
 expected=['Summary_DB-I']+[f'DB-I-{n}' for n in range(1,7)]
 if w.sheetnames!=expected:raise ValueError('SPECIMEN_SHEETS')
 sheets=[]
 for sheet in list(w)[1:]:
  headers=[sheet.cell(1,i).value for i in range(1,7)]
  if headers!=['Time','Distance L(t) (Extensometer ID: 1)','Image index (Image index)','Load (ADC channel 3)','Change in distance (Extensometer ID: 1)','Strain (Extensometer ID: 1)']:raise ValueError('COLUMN_IDENTITY')
  count=0
  for row in sheet.iter_rows(min_row=3,max_col=6,values_only=True):
   if all(isinstance(row[i],(float,int)) and not isinstance(row[i],bool) and math.isfinite(row[i]) for i in (0,3,5)):count+=1
  if count==0:raise ValueError('SPECIMEN_NO_FINITE_SAMPLES')
  sheets.append({'specimen':sheet.title,'finite_time_load_and_dic_strain_rows':count})
 report={'status':'passed','source_manifest_sha256':sha((a.data/'source.json').read_bytes()),'workbook_sha256':sha(workbook),'source_script_sha256':sha(Path(__file__).read_bytes()),'specimens':sheets,'limitations':['publisher archive SHA-256 not verified from selected ranges','file hashes and CRC do not establish authenticity or lineage','DIC results are derived measurements; no original instrument data or raw images retained','one orientation; not orthotropic calibration or applicability approval']}
 with a.output.open('x') as f:json.dump(report,f,indent=2,allow_nan=False);f.write('\n')
 print(json.dumps(report,indent=2))
if __name__=='__main__':main()
