#!/usr/bin/env python3
"""Pair two time-stamped shear series by identical timestamps; never infer timing."""
import argparse
import csv
from decimal import Decimal, InvalidOperation
import hashlib
import io
import json
from pathlib import Path

MAX_BYTES=32*1024*1024
MAX_ROWS=1_000_000

def read(path):
 with path.open('rb') as f: data=f.read(MAX_BYTES+1)
 if not data or len(data)>MAX_BYTES:raise ValueError('SOURCE_SIZE_INVALID')
 return data

def parse(data,value_name):
 reader=csv.DictReader(io.StringIO(data.decode('utf-8-sig'),newline=''),strict=True)
 if reader.fieldnames!=['time_s',value_name]:raise ValueError('TIMESTAMPED_HEADERS_REQUIRED')
 values=[];previous=None
 for row in reader:
  if None in row or any(v is None for v in row.values()):raise ValueError('MALFORMED_ROW')
  t,v=(Decimal(row[x]) for x in ('time_s',value_name))
  if not t.is_finite() or not v.is_finite() or previous is not None and t<=previous:raise ValueError('TIME_OR_VALUE_INVALID')
  previous=t;values.append((t,v))
  if len(values)>MAX_ROWS:raise ValueError('ROW_LIMIT')
 if not values:raise ValueError('EMPTY_SERIES')
 return values

def main():
 p=argparse.ArgumentParser(description=__doc__)
 p.add_argument('--stress',type=Path,required=True);p.add_argument('--strain',type=Path,required=True)
 p.add_argument('--same-clock-evidence',required=True,help='reference describing evidence of a common synchronized clock; caller claim only')
 p.add_argument('--output',type=Path,required=True);a=p.parse_args()
 evidence=a.same_clock_evidence
 if not evidence.strip() or len(evidence.encode())>1024 or any(ord(c)<32 for c in evidence):raise ValueError('CLOCK_EVIDENCE_REQUIRED')
 if a.output.exists():raise ValueError('DESTINATION_EXISTS')
 stress_bytes=read(a.stress);strain_bytes=read(a.strain);stress=parse(stress_bytes,'shear_stress_pa');strain=parse(strain_bytes,'engineering_shear_strain')
 if len(stress)!=len(strain) or any(x[0]!=y[0] for x,y in zip(stress,strain)):raise ValueError('TIMESTAMPS_DO_NOT_MATCH')
 output=io.StringIO(newline='');w=csv.writer(output,lineterminator='\n');w.writerow(['time_s','shear_stress_pa','engineering_shear_strain'])
 for x,y in zip(stress,strain):w.writerow([str(x[0]),str(x[1]),str(y[1])])
 csv_bytes=output.getvalue().encode();sha=lambda b:hashlib.sha256(b).hexdigest()
 manifest={'schema_version':1,'status':'paired_unverified','pairing':'exact_equal_decimal_timestamps_seconds','row_count':len(stress),'stress_sha256':sha(stress_bytes),'strain_sha256':sha(strain_bytes),'paired_sha256':sha(csv_bytes),'same_clock_evidence_claim':evidence,'script_sha256':sha(Path(__file__).read_bytes()),'limitations':['common clock assertion is not authenticated','no interpolation, inferred timestamps or dropped rows','input unit conversion and source provenance require independent review','not a calibrated material or physical validation']}
 a.output.mkdir()
 for name,data in [('stress.csv',stress_bytes),('strain.csv',strain_bytes),('paired.csv',csv_bytes),('manifest.json',(json.dumps(manifest,indent=2)+'\n').encode())]:
  with (a.output/name).open('xb') as f:f.write(data)
 print(json.dumps({'status':manifest['status'],'row_count':len(stress),'paired_sha256':manifest['paired_sha256']}))
if __name__=='__main__':
 try:main()
 except (OSError,ValueError,InvalidOperation,UnicodeError,csv.Error) as e:raise SystemExit(f'Pairing refused: {e}')
