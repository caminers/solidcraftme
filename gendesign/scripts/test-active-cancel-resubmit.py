#!/usr/bin/env python3
"""Cancel an active research solve, then complete a new job with identical inputs."""
import argparse
import hashlib
import json
import os
import subprocess
import tempfile
from pathlib import Path

ROOT=Path(__file__).resolve().parents[1]
HOST=ROOT/'.work/solidcraft/target/ci/examples/experimental_capture'
SERVICE=ROOT/'target/debug/examples/research_tight_capture_multicase'
WORKER=ROOT/'target/release/gendesign-research-worker'
CASE=ROOT/'outputs/stage2-benchmarks/native-six-relaxed-load-count-2x-case.json'
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()

def main():
    p=argparse.ArgumentParser();p.add_argument('--bundle',type=Path,required=True);p.add_argument('--output',type=Path,required=True);a=p.parse_args()
    if a.bundle.exists() or a.output.exists():raise ValueError('DESTINATION_EXISTS')
    with tempfile.TemporaryDirectory(prefix='cancel-resubmit-',dir=ROOT/'.work') as tmp:
        capture=Path(tmp)/'capture'
        host=json.loads(subprocess.run([str(HOST),str(capture)],capture_output=True,text=True,check=True,timeout=90).stdout)
        env=os.environ.copy();env['GENDESIGN_TEST_CANCEL_ACTIVE_SOLVE']='1';env['GENDESIGN_TEST_RESUBMIT_AFTER_CANCEL']='1';env['GENDESIGN_RESEARCH_BUNDLE_DEST']=str(a.bundle.resolve());env['TMPDIR']=str((ROOT/'.work').resolve())
        proc=subprocess.run([str(SERVICE),str(capture/'request.json'),str(CASE),str(WORKER)],env=env,capture_output=True,text=True,check=True,timeout=600)
        result=json.loads(proc.stdout);cancel=result['cancelled_predecessor']
        if result['elements']!=118272 or result['preflight_admitted'] is not False or result['qualification']!='research_only_unqualified' or not all(result[k] for k in ('supervised_publication','export_verified','field_ids_and_counts_verified')) or not all(cancel[k] for k in ('active_solve_cancelled','worker_reaped','result_absent','export_refused','stale_publication_refused')):raise ValueError('LIFECYCLE_FAILED')
        receipt={'status':'passed','host':host,'result':result,'bundle_manifest_sha256':sha(a.bundle/'manifest.json'),'capture_request_sha256':sha(capture/'request.json'),'host_executable_sha256':sha(HOST),'service_executable_sha256':sha(SERVICE),'service_example_sha256':sha(ROOT/'crates/service/examples/research_tight_capture_multicase.rs'),'service_source_sha256':sha(ROOT/'crates/service/src/research_jobs.rs'),'script_sha256':sha(Path(__file__)),'limitations':['one Linux in-process service lifecycle; no live socket or desktop','case marker indicates entered solve path, not a measured iteration','new job after cancellation, not retry of the cancelled job','supplied mesh and synthetic material unqualified against capture','not production or physical qualification']}
        with a.output.open('x') as f:json.dump(receipt,f,indent=2,allow_nan=False);f.write('\n')
        print(json.dumps(result,indent=2))
if __name__=='__main__':main()
