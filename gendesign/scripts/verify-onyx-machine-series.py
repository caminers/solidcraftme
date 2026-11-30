#!/usr/bin/env python3
"""Independently check exported numeric rows against preserved publisher workbooks."""
import argparse,csv,hashlib,io,json,math
from pathlib import Path
import openpyxl
root=Path(__file__).resolve().parents[1];original=root/'data/measurements/onyx-reference';p=argparse.ArgumentParser();p.add_argument('directory',type=Path);a=p.parse_args();sha=lambda b:hashlib.sha256(b).hexdigest();m=json.loads((a.directory/'manifest.json').read_bytes());source=(original/'source-manifest.json').read_bytes()
if m['status']!='converted_unverified' or m['source_manifest_sha256']!=sha(source):raise ValueError('manifest identity mismatch')
publisher={r['filename']:r for r in json.loads(source)['publisher_files']};records=m['specimens']
if len(records)!=15 or len({r['specimen_label'] for r in records})!=15:raise ValueError('invalid record list')
count=0
for r in records:
 for key in ('publisher_filename','output_file'):
  if Path(r[key]).name!=r[key]:raise ValueError('unsafe filename')
 path=original/r['publisher_filename'];raw=path.read_bytes();csv_path=a.directory/r['output_file'];converted=csv_path.read_bytes()
 if sha(raw)!=r['publisher_sha256'] or r['publisher_sha256']!=publisher[r['publisher_filename']]['sha256'] or sha(converted)!=r['output_sha256']:raise ValueError('digest mismatch')
 book=openpyxl.load_workbook(io.BytesIO(raw),read_only=True,data_only=True);rows=book.active.iter_rows(values_only=True);next(rows)
 reader=csv.DictReader(io.StringIO(converted.decode(),newline=''))
 if reader.fieldnames!=['source_row_index','time_s','machine_extension_mm','force_n']:raise ValueError('unexpected output fields')
 csvrows=iter(reader);n=0
 for row in rows:
  if all(v is None for v in row):continue
  c=next(csvrows);values=[float(c[k]) for k in reader.fieldnames]
  if any(not math.isfinite(v) for v in values) or any(x!=float(y) for x,y in zip(values,row[:4])):raise ValueError(f'row mismatch {r["specimen_label"]}')
  n+=1
 if next(csvrows,None) is not None or n!=r['rows']:raise ValueError('row count mismatch')
 count+=n
report={'specimens':len(records),'rows_compared':count,'passed':True,'status':'converted_unverified','manifest_sha256':sha((a.directory/'manifest.json').read_bytes()),'script_sha256':sha(Path(__file__).read_bytes()),'limitations':['same published workbooks; comparison does not authenticate acquisition','machine extension is not local strain; no calibration or material validation']}
(root/'outputs/stage2-benchmarks/onyx-machine-series-verification.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
