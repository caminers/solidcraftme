#!/usr/bin/env python3
"""Register and export separately scoped, unverified ULTEM reference intakes."""
import argparse
import hashlib
import json
import os
import subprocess
import tempfile
from pathlib import Path

ROOT=Path(__file__).resolve().parents[1]
INTAKES=ROOT/'data/measurements/ultem-fortus-reference/representative-tensile-intakes-20261027'
CAPTURE=ROOT/'outputs/stage1-acceptance-host/exact-export'
HELPER=ROOT/'target/debug/examples/calibration_reference_lifecycle'
CLI=ROOT/'target/debug/gendesign'
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def main():
    p=argparse.ArgumentParser();p.add_argument('--output',type=Path,required=True);p.add_argument('--bundles',type=Path,required=True);a=p.parse_args()
    if a.output.exists() or a.bundles.exists():raise ValueError('DESTINATION_EXISTS')
    manifest=json.loads((INTAKES/'manifest.json').read_bytes());a.bundles.mkdir();results=[]
    with tempfile.TemporaryDirectory(prefix='ultem-registration-',dir=ROOT/'.work') as temp:
        root=Path(temp)
        for item in manifest['specimens']:
            n=item['specimen'];intake=INTAKES/f'specimen-{n:02}'/'intake';bundle=a.bundles/f'specimen-{n:02}';env=os.environ.copy();env['GENDESIGN_REFERENCE_EXPORT_DEST']=str(bundle.resolve())
            args=[str(HELPER),str(CAPTURE),str(intake/'dataset.json'),str(intake/'raw'),str(intake/'process.json'),str(root/f'state-{n:02}')]
            proc=subprocess.run(args,env=env,check=True,capture_output=True,text=True,timeout=60);result=json.loads(proc.stdout)
            inspected=subprocess.run([str(CLI),'inspect-calibration-export',str(bundle)],capture_output=True,text=True,check=True,timeout=60);verified=json.loads(inspected.stdout)
            if result['calibration_ready'] is not False or not result['retained_bundle_verified'] or result['process_sha256']!=item['process_sha256'] or result['specimen_count']!=1 or verified['calibration_ready'] is not False or not verified['revision_process_checked'] or not verified['captured_artifacts_checked'] or verified['reference_provenance']['source_and_contents']!='unverified':raise ValueError('REGISTRATION_SCOPE_INVALID')
            if sha(bundle/'blobs'/item['raw_sha256'])!=item['raw_sha256']:raise ValueError('RAW_IDENTITY_INVALID')
            results.append({'specimen':n,'label':item['label'],'process_sha256':item['process_sha256'],'raw_sha256':item['raw_sha256'],'export_manifest_sha256':sha(bundle/'manifest.json'),'record':result})
        first=INTAKES/'specimen-01'/'intake';second=INTAKES/'specimen-02'/'intake';env=os.environ.copy();env.pop('GENDESIGN_REFERENCE_EXPORT_DEST',None)
        mismatch=subprocess.run([str(HELPER),str(CAPTURE),str(first/'dataset.json'),str(first/'raw'),str(second/'process.json'),str(root/'mismatch-state')],env=env,capture_output=True,text=True,timeout=60)
        if mismatch.returncode==0 or 'CALIBRATION_PROCESS_REVISION_MISMATCH' not in mismatch.stderr:raise ValueError('WRONG_PROCESS_NOT_CORRECTLY_REFUSED')
    report={'status':'passed','specimens':results,'wrong_process_refused':True,'source_manifest_sha256':sha(INTAKES/'manifest.json'),'helper_sha256':sha(HELPER),'helper_source_sha256':sha(ROOT/'crates/service/examples/calibration_reference_lifecycle.rs'),'cli_sha256':sha(CLI),'script_sha256':sha(Path(__file__)),'limitations':['synthetic captured revisions carry source-derived unverified process drafts','one in-process service state per specimen; no socket or desktop','source and measurement authenticity, axes, executed recipe and applicability not established','separate configurations are not replicate tests']}
    with a.output.open('x') as f:json.dump(report,f,indent=2,allow_nan=False);f.write('\n')
    print('Registered and verified 18 separate unqualified reference exports; mismatched process refused.')
if __name__=='__main__':main()
