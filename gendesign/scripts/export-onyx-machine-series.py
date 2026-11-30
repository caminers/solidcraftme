#!/usr/bin/env python3
"""Export preserved Onyx machine series without interpreting extension as strain."""
import argparse,csv,hashlib,io,json,math
from pathlib import Path
import openpyxl
root=Path(__file__).resolve().parents[1];data=root/'data/measurements/onyx-reference';sha=lambda b:hashlib.sha256(b).hexdigest()
p=argparse.ArgumentParser(description=__doc__);p.add_argument('--output',type=Path,required=True);a=p.parse_args()
source=(data/'source-manifest.json').read_bytes();manifest=json.loads(source);audit_bytes=(root/'outputs/stage2-benchmarks/onyx-reference-audit.json').read_bytes();audit=json.loads(audit_bytes)
if manifest['dataset_doi']!='10.17632/9nnf4vmg8p.2' or audit['source_manifest_sha256']!=sha(source) or not audit['all_publisher_hashes_verified']:raise ValueError('source identity invalid')
expected={x['specimen_label']:x for x in audit['specimens']};books=[x for x in manifest['publisher_files'] if x['filename'].endswith('.xlsx')]
if len(books)!=15 or len(expected)!=15:raise ValueError('unexpected specimen count')
results=[];contents=[]
for rec in books:
 name=rec['filename']; path=Path(name);label=path.stem
 if path.name!=name or label not in expected:raise ValueError('invalid specimen identity')
 raw=(data/name).read_bytes()
 if sha(raw)!=rec['sha256'] or len(raw)!=rec['bytes'] or expected[label]['raw_sha256']!=sha(raw):raise ValueError('source hash mismatch')
 book=openpyxl.load_workbook(io.BytesIO(raw),read_only=True,data_only=True)
 if len(book.worksheets)!=1:raise ValueError('unexpected sheets')
 rows=book.active.iter_rows(values_only=True)
 if tuple(next(rows)[:4])!=(' ','Horário [s]','Extensão [mm]','Carga [N]'):raise ValueError('unexpected columns')
 buf=io.StringIO(newline='');writer=csv.writer(buf,lineterminator='\n');writer.writerow(['source_row_index','time_s','machine_extension_mm','force_n']);count=0
 for row in rows:
  if all(x is None for x in row):continue
  if len(row)<4 or any(isinstance(v,bool) or not isinstance(v,(int,float)) or not math.isfinite(v) for v in row[:4]):raise ValueError('invalid row')
  writer.writerow(row[:4]);count+=1
 if count!=expected[label]['rows']:raise ValueError('row count mismatch')
 encoded=buf.getvalue().encode();filename=label+'.csv';contents.append((filename,encoded))
 results.append({'specimen_label':label,'publisher_filename':name,'publisher_sha256':sha(raw),'output_file':filename,'output_sha256':sha(encoded),'rows':count})
if a.output.exists():raise ValueError('output already exists')
a.output.mkdir()
for name,content in contents:(a.output/name).write_bytes(content)
report={'schema_version':1,'status':'converted_unverified','dataset_doi':manifest['dataset_doi'],'dataset_url':manifest['dataset_url'],'authors':manifest['authors'],'license':manifest['license'],'source_manifest_sha256':sha(source),'prior_audit_sha256':sha(audit_bytes),'script_sha256':sha(Path(__file__).read_bytes()),'openpyxl_version':openpyxl.__version__,'specimens':results,'limitations':['machine extension is not local gauge strain','original publisher workbooks remain authoritative','conversion does not verify acquisition, test validity, material axes or physical applicability','do not use as a material fit without measured strain and independent review']}
(a.output/'manifest.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps({'specimens':len(results),'status':report['status']},indent=2))
