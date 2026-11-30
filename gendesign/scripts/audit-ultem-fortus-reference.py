#!/usr/bin/env python3
"""Audit preserved publisher archives; no fitting or calibration admission."""
import argparse
import hashlib
import io
import json
import math
from pathlib import Path
import zipfile
import openpyxl

ROOT=Path(__file__).resolve().parents[1]
DATA=ROOT/'data/measurements/ultem-fortus-reference'

def sha(data): return hashlib.sha256(data).hexdigest()

def main():
    p=argparse.ArgumentParser();p.add_argument('--output',type=Path,required=True);a=p.parse_args()
    if a.output.exists():raise ValueError('DESTINATION_EXISTS')
    metadata=json.loads((DATA/'publisher-files.json').read_bytes());by_name={f['filename']:f for f in metadata};results=[]
    for code in ('D638','D5379','D790'):
        path=DATA/('astm-'+code.lower()+'.zip');raw=path.read_bytes();publisher=by_name['ASTM '+code+'.zip']
        if sha(raw)!=publisher['content_details']['sha256_hash'] or len(raw)!=publisher['size']:raise ValueError('PUBLISHER_HASH_MISMATCH')
        with zipfile.ZipFile(io.BytesIO(raw)) as z:
            if z.testzip() is not None:raise ValueError('CORRUPT_ZIP')
            names=z.namelist()
            if len(names)!=len(set(names)):raise ValueError('DUPLICATE_ARCHIVE_NAME')
            base='ASTM '+code+'/Solid configurations/'
            workbook=openpyxl.load_workbook(io.BytesIO(z.read(base+'SpecimenData.xlsx')),read_only=True,data_only=True)
            rows=list(workbook.active.values);ids=[row[0] for row in rows[1:] if row[0] is not None]
            if len(ids)!=len(set(ids)) or any(not isinstance(i,int) or i<=0 for i in ids):raise ValueError('SPECIMEN_ID_INVALID')
            tests={n[len(base+'Test data/'):]:n for n in names if n.startswith(base+'Test data/') and n.endswith('.txt') and '/' not in n[len(base+'Test data/'):]}
            if set(tests)!=set(str(i)+'.txt' for i in ids):raise ValueError('TEST_FILE_SPECIMEN_MISMATCH')
            files=[]
            for i in ids:
                name=tests[str(i)+'.txt'];content=z.read(name);encoding='utf-16' if content.startswith((b'\xff\xfe',b'\xfe\xff')) else 'utf-8-sig'; lines=content.decode(encoding).splitlines();columns=1 if code=='D5379' else 2; blank=sum(not line.strip() for line in lines); lines=[line for line in lines if line.strip()]
                for line in lines:
                    fields=line.split()
                    if len(fields)!=columns or any(not math.isfinite(float(v)) for v in fields):raise ValueError('TEST_SERIES_INVALID')
                if not lines:raise ValueError('TEST_SERIES_EMPTY')
                files.append({'specimen_id':i,'archive_member':name,'sha256':sha(content),'rows':len(lines),'blank_lines':blank,'encoding':encoding,'columns':columns})
            dic=sorted(n[len(base+'DIC post-process/'):] for n in names if n.startswith(base+'DIC post-process/') and n.endswith('.txt') and '/' not in n[len(base+'DIC post-process/'):])
            results.append({'standard':code,'archive_sha256':sha(raw),'specimens':len(ids),'test_series':files,'dic_files':dic,'workbook_sha256':sha(z.read(base+'SpecimenData.xlsx'))})
    report={'status':'raw_archive_screen_only','source_doi':'10.17632/xw37dn4549.1','source_license':'CC BY 4.0','results':results,'publisher_metadata_sha256':sha((DATA/'publisher-files.json').read_bytes()),'script_sha256':sha(Path(__file__).read_bytes()),'openpyxl_version':openpyxl.__version__,'limitations':['representative specimen files, not all replicates','tensile DIC suffix correspondence is not yet verified','shear load and DIC series alignment is not yet verified','workbook labels and manuscript axes require independent mapping','no material fitting, applicability admission or complete recipe validation']}
    with a.output.open('x') as f:json.dump(report,f,indent=2);f.write('\n')
    print(json.dumps({'status':report['status'],'series_counts':{r['standard']:r['specimens'] for r in results}},indent=2))
if __name__=='__main__':main()
