#!/usr/bin/env python3
"""Verify publisher file hashes and inspect specimen/test identities without fitting."""
import csv
import hashlib
import json
import math
from pathlib import Path
import openpyxl

ROOT = Path(__file__).resolve().parents[1]
DATA = ROOT / 'data/measurements/onyx-reference'
OUT = ROOT / 'outputs/stage2-benchmarks/onyx-reference-audit.json'


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def main():
    manifest = json.loads((DATA/'source-manifest.json').read_text())
    records = manifest['publisher_files']
    for rec in records:
        name = rec['filename']
        if Path(name).name != name:
            raise ValueError('unsafe source filename')
        path = DATA/name
        if path.stat().st_size != rec['bytes'] or sha(path) != rec['sha256']:
            raise ValueError(f'publisher file mismatch: {name}')
    with (DATA/'Properties.csv').open(encoding='utf-8-sig', newline='') as handle:
        properties = list(csv.DictReader(handle, delimiter=';'))
    if not properties or len({row['Sample'] for row in properties}) != len(properties):
        raise ValueError('missing or duplicate specimen IDs')
    by_id = {row['Sample']:row for row in properties}
    books = [r for r in records if r['filename'].endswith('.xlsx')]
    if set(by_id) != {Path(r['filename']).stem for r in books}:
        raise ValueError('test file and specimen identities differ')
    findings = []
    for rec in books:
        path=DATA/rec['filename']; sample=path.stem
        work=openpyxl.load_workbook(path,read_only=True,data_only=True)
        if len(work.worksheets)!=1: raise ValueError('unexpected workbook sheets')
        rows=work.active.iter_rows(values_only=True); header=next(rows)
        if tuple(header[:4]) != (' ', 'Horário [s]', 'Extensão [mm]', 'Carga [N]'):
            raise ValueError(f'unexpected measurement columns: {sample}')
        first=None;last=None;count=0;previous=None;monotonic=True
        for row in rows:
            if all(x is None for x in row):continue
            if len(row)<4 or any(not isinstance(x,(int,float)) or not math.isfinite(x) for x in row[:4]):
                raise ValueError(f'invalid numeric row: {sample}')
            _,t,extension,force=row[:4]
            if previous is not None and t<=previous:monotonic=False
            previous=t;first=first or [t,extension,force];last=[t,extension,force];count+=1
        values={k:float(v) for k,v in by_id[sample].items() if k!='Sample'}
        if any(not math.isfinite(v) or v<=0 for v in values.values()) or not count:raise ValueError('invalid specimen metadata')
        findings.append({'specimen_label':sample,'raw_file':rec['filename'],'raw_sha256':rec['sha256'],'rows':count,'time_strictly_increasing':monotonic,'first_time_extension_force':first,'last_time_extension_force':last,'reported_mass_and_dimensions':values})
    report={'dataset_doi':manifest['dataset_doi'],'source_manifest_sha256':sha(DATA/'source-manifest.json'),'script_sha256':sha(Path(__file__).resolve()),'openpyxl_version':openpyxl.__version__,'all_publisher_hashes_verified':True,'specimens':findings,'specimen_count':len(findings),'groups':{k:sum(r['specimen_label'].split('_')[0]==k for r in findings) for k in ('0','45','90')},'all_times_strictly_increasing':all(r['time_strictly_increasing'] for r in findings),'calibration_ready':False,'limitations':['publisher describes UTM test files as raw; unchanged instrument export provenance is not independently authenticated','extension is machine-reported and not assumed to be local gauge strain','print axes, filament lot, full effective recipe and other conditions require verification','no shear or full orthotropic material identification','DIC and SEM images not downloaded; fracture locations and visual strain not independently reviewed']}
    OUT.write_text(json.dumps(report,indent=2)+'\n')
    print(json.dumps({k:v for k,v in report.items() if k not in ('specimens','limitations')},indent=2))


if __name__=='__main__':main()
