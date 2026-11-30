#!/usr/bin/env python3
"""Normalize explicitly mapped measured CSV columns for the unverified shear fit."""
import argparse,csv,hashlib,io,json,math
from pathlib import Path
MAX_SOURCE=32*1024*1024;MAX_MAPPING=65536;MAX_SAMPLES=1_000_000

def read_limited(path,limit):
 with path.open('rb') as stream:data=stream.read(limit+1)
 if not data or len(data)>limit:raise ValueError(f'{path}: empty or exceeds size limit')
 return data

def unique_object(pairs):
 result={}
 for key,value in pairs:
  if key in result:raise ValueError(f'duplicate mapping key: {key}')
  result[key]=value
 return result

def main():
 p=argparse.ArgumentParser(description=__doc__);p.add_argument('--csv',type=Path,required=True);p.add_argument('--mapping',type=Path,required=True);p.add_argument('--output',type=Path,required=True,help='new JSON file; existing files refused');a=p.parse_args()
 source=read_limited(a.csv,MAX_SOURCE);mapping_bytes=read_limited(a.mapping,MAX_MAPPING);m=json.loads(mapping_bytes,object_pairs_hook=unique_object)
 fields={'specimen_id','mode','delimiter','shear_strain_column','shear_strain_to_fraction','shear_stress_column','shear_stress_to_pa','sample_start','sample_end','normalization_notes'}
 if not isinstance(m,dict) or set(m)!=fields:raise ValueError('mapping must contain exactly the documented fields')
 for key,limit in [('specimen_id',128),('normalization_notes',600)]:
  value=m[key]
  if not isinstance(value,str) or not value.strip() or len(value.encode())>limit or any(ord(c)<32 for c in value):raise ValueError(f'invalid {key}')
 if m['mode'] not in ('g12','g23','g31'):raise ValueError('invalid shear mode')
 if m['delimiter'] not in (',',';','\t'):raise ValueError('delimiter must be comma, semicolon or tab')
 for key in ('shear_strain_to_fraction','shear_stress_to_pa'):
  v=m[key]
  if isinstance(v,bool) or not isinstance(v,(int,float)) or not math.isfinite(v) or v<=0:raise ValueError(f'{key} must be finite and positive')
 names=[m['shear_strain_column'],m['shear_stress_column']]
 if any(not isinstance(n,str) or not n or len(n)>256 for n in names) or len(set(names))!=2:raise ValueError('column names must be distinct nonempty strings')
 reader=csv.DictReader(io.StringIO(source.decode('utf-8-sig'),newline=''),delimiter=m['delimiter'],strict=True)
 if not reader.fieldnames or len(set(reader.fieldnames))!=len(reader.fieldnames) or not set(names).issubset(reader.fieldnames):raise ValueError('missing or duplicate CSV headers')
 samples=[]
 for row in reader:
  if None in row or any(v is None for v in row.values()):raise ValueError(f'malformed CSV record {reader.line_num}')
  strain=float(row[names[0]])*m['shear_strain_to_fraction'];stress=float(row[names[1]])*m['shear_stress_to_pa']
  if not math.isfinite(strain) or not math.isfinite(stress):raise ValueError(f'nonfinite value at CSV line {reader.line_num}')
  samples.append({'engineering_shear_strain':strain,'shear_stress_pa':stress})
  if len(samples)>MAX_SAMPLES:raise ValueError('too many samples')
 start,end=m['sample_start'],m['sample_end']
 if isinstance(start,bool) or isinstance(end,bool) or not isinstance(start,int) or not isinstance(end,int) or start<0 or end>len(samples) or end-start<3:raise ValueError('invalid explicit sample window')
 result={'schema_version':1,'specimen_id':m['specimen_id'],'source_sha256':hashlib.sha256(source).hexdigest(),'normalization_description':f"CSV mapping SHA-256 {hashlib.sha256(mapping_bytes).hexdigest()}; {m['normalization_notes']}",'mode':m['mode'],'sample_start':start,'sample_end':end,'samples':samples}
 with a.output.open('xb') as output:output.write((json.dumps(result,indent=2,allow_nan=False)+'\n').encode())
 print(f'Prepared {len(samples)} unverified samples. Preserve the CSV and exact mapping with the output.')
if __name__=='__main__':
 try:main()
 except (OSError,ValueError,OverflowError,UnicodeError,json.JSONDecodeError,csv.Error) as e:raise SystemExit(f'Normalization failed: {e}')
