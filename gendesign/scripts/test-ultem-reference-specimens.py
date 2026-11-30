#!/usr/bin/env python3
"""Verify source identities and corruption refusal for the unverified intakes."""
import argparse
import hashlib
import json
import shutil
import subprocess
import tempfile
import zipfile
from pathlib import Path

ROOT=Path(__file__).resolve().parents[1]
BASE=ROOT/'data/measurements/ultem-fortus-reference'
INTAKES=BASE/'representative-tensile-intakes-20261027'
CLI=ROOT/'target/debug/gendesign'
def sha(b):return hashlib.sha256(b).hexdigest()
def check(path):return subprocess.run([str(CLI),'calibration-check',str(path/'dataset.json'),str(path/'raw')],capture_output=True,text=True,timeout=60)
def main():
    p=argparse.ArgumentParser();p.add_argument('--output',type=Path,required=True);a=p.parse_args()
    if a.output.exists():raise ValueError('DESTINATION_EXISTS')
    manifest_bytes=(INTAKES/'manifest.json').read_bytes();manifest=json.loads(manifest_bytes)
    if len(manifest['specimens'])!=18 or len({e['label'] for e in manifest['specimens']})!=18:raise ValueError('SPECIMEN_SET_INVALID')
    checks=[]
    with zipfile.ZipFile(BASE/'astm-d638.zip') as z:
        for item in manifest['specimens']:
            n=item['specimen'];src=z.read(f'ASTM D638/Solid configurations/Test data/{n}.txt');intake=INTAKES/f'specimen-{n:02}'/'intake';dataset=(intake/'dataset.json').read_bytes();result=check(intake)
            if sha(src)!=item['raw_sha256'] or sha(dataset)!=item['dataset_sha256'] or result.returncode:raise ValueError('SOURCE_OR_INTAKE_INVALID')
            report=json.loads(result.stdout)
            if report['calibration_ready'] is not False or report['specimen_count']!=1 or (intake/'raw'/item['raw_sha256']).read_bytes()!=src:raise ValueError('SOURCE_SCOPE_INVALID')
            checks.append({'specimen':n,'raw_sha256':sha(src),'dataset_sha256':sha(dataset)})
    with tempfile.TemporaryDirectory(prefix='ultem-intake-corruption-',dir=ROOT/'.work') as tmp:
        copy=Path(tmp)/'intake';shutil.copytree(INTAKES/'specimen-01'/'intake',copy);item=manifest['specimens'][0];raw=copy/'raw'/item['raw_sha256'];raw.write_bytes(raw.read_bytes()+b' ')
        if check(copy).returncode==0:raise ValueError('CORRUPT_RAW_ACCEPTED')
    report={'status':'passed','count':len(checks),'checks':checks,'raw_corruption_refused':True,'reference_manifest_sha256':sha(manifest_bytes),'script_sha256':sha(Path(__file__).read_bytes()),'limitations':['publisher-export bytes and metadata checked, not instrument authentication','independent specimens span different reported configurations','no DIC synchronization, executed-recipe or physical applicability verification']}
    with a.output.open('x') as f:json.dump(report,f,indent=2,allow_nan=False);f.write('\n')
    print('All 18 raw files and intakes verified; altered raw file refused.')
if __name__=='__main__':main()
