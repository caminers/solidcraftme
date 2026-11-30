#!/usr/bin/env python3
"""Pair already-normalized tensile channels at exactly equal timestamps."""
import argparse
import csv
from decimal import Decimal, InvalidOperation
import hashlib
import io
import json
from pathlib import Path

MAX_BYTES=32*1024*1024
MAX_ROWS=1_000_000
def sha(data):return hashlib.sha256(data).hexdigest()
def read(path):
    if path.is_symlink() or not path.is_file():raise ValueError('REGULAR_FILE_REQUIRED')
    with path.open('rb') as f:data=f.read(MAX_BYTES+1)
    if not data or len(data)>MAX_BYTES:raise ValueError('SOURCE_SIZE_INVALID')
    return data
def parse(data,value_name):
    reader=csv.DictReader(io.StringIO(data.decode('utf-8-sig'),newline=''),strict=True)
    if reader.fieldnames!=['time_s',value_name]:raise ValueError('TIMESTAMPED_HEADERS_REQUIRED')
    values=[];previous=None
    for row in reader:
        if None in row or any(v is None for v in row.values()):raise ValueError('MALFORMED_ROW')
        t,v=(Decimal(row[key]) for key in ('time_s',value_name))
        if not t.is_finite() or not v.is_finite() or (previous is not None and t<=previous):raise ValueError('TIME_OR_VALUE_INVALID')
        previous=t;values.append((t,v))
        if len(values)>MAX_ROWS:raise ValueError('ROW_LIMIT')
    if not values:raise ValueError('EMPTY_SERIES')
    return values
def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--force',type=Path,required=True);p.add_argument('--axial-strain',type=Path,required=True);p.add_argument('--lateral-strain',type=Path);p.add_argument('--same-clock-evidence',required=True);p.add_argument('--output',type=Path,required=True);a=p.parse_args()
    claim=a.same_clock_evidence
    if not claim.strip() or len(claim.encode())>1024 or any(ord(c)<32 for c in claim):raise ValueError('CLOCK_EVIDENCE_REQUIRED')
    if a.output.exists():raise ValueError('DESTINATION_EXISTS')
    channels=[('force.csv',a.force,'force_n'),('axial-strain.csv',a.axial_strain,'axial_strain')]
    if a.lateral_strain is not None:channels.append(('lateral-strain.csv',a.lateral_strain,'lateral_strain'))
    data={name:read(path) for name,path,_ in channels};series=[parse(data[name],column) for name,_,column in channels]
    if any(len(rows)!=len(series[0]) or any(a[0]!=b[0] for a,b in zip(rows,series[0])) for rows in series[1:]):raise ValueError('TIMESTAMPS_DO_NOT_MATCH')
    output=io.StringIO(newline='');writer=csv.writer(output,lineterminator='\n');writer.writerow(['time_s']+[column for _,_,column in channels])
    for i in range(len(series[0])):writer.writerow([str(series[0][i][0])]+[str(rows[i][1]) for rows in series])
    paired=output.getvalue().encode()
    if len(paired)>MAX_BYTES:raise ValueError('PAIRED_SIZE_INVALID')
    manifest={'schema_version':1,'status':'paired_unverified','pairing':'exact_equal_decimal_timestamps_seconds','row_count':len(series[0]),'channels':{column:{'file':name,'sha256':sha(data[name])} for name,_,column in channels},'paired_sha256':sha(paired),'same_clock_evidence_claim':claim,'script_sha256':sha(Path(__file__).read_bytes()),'limitations':['common-clock assertion and specimen association are not authenticated','no interpolation, inferred timestamps or dropped rows','force and dimensionless strain are caller-normalized; source conversion and local gauge interpretation require review','not a calibrated material or physical validation']}
    a.output.mkdir()
    for name,blob in [*data.items(),('paired.csv',paired),('manifest.json',(json.dumps(manifest,indent=2,allow_nan=False)+'\n').encode())]:
        with (a.output/name).open('xb') as f:f.write(blob)
    print(json.dumps({'status':manifest['status'],'row_count':len(series[0]),'paired_sha256':manifest['paired_sha256']}))
if __name__=='__main__':
    try:main()
    except (OSError,ValueError,InvalidOperation,UnicodeError,csv.Error) as e:raise SystemExit(f'Pairing refused: {e}')
