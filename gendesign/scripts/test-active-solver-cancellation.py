#!/usr/bin/env python3
"""Cancel an active, unqualified research Hex8 worker through the service."""
import argparse
import hashlib
import json
import os
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
HOST = ROOT/'.work/solidcraft/target/ci/examples/experimental_capture'
SERVICE = ROOT/'target/debug/examples/research_tight_capture_multicase'
WORKER = ROOT/'target/release/gendesign-research-worker'
CASE = ROOT/'outputs/stage2-benchmarks/native-six-relaxed-load-count-2x-case.json'

def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()

def main():
    parser=argparse.ArgumentParser()
    parser.add_argument('--output', type=Path, required=True)
    out=parser.parse_args().output
    if out.exists():
        raise ValueError('DESTINATION_EXISTS')
    with tempfile.TemporaryDirectory(prefix='active-cancel-', dir=ROOT/'.work') as tmp:
        capture=Path(tmp)/'capture'
        host=json.loads(subprocess.run([str(HOST), str(capture)], check=True, capture_output=True, text=True, timeout=90).stdout)
        env=os.environ.copy()
        env['GENDESIGN_TEST_CANCEL_ACTIVE_SOLVE']='1'
        result=json.loads(subprocess.run([str(SERVICE), str(capture/'request.json'), str(CASE), str(WORKER)], env=env, check=True, capture_output=True, text=True, timeout=90).stdout)
        if result['elements'] != 118272 or not all(result[k] for k in ('active_solve_cancelled','worker_reaped','result_absent','export_refused','stale_publication_refused')):
            raise ValueError('CANCELLATION_CHECK_FAILED')
        receipt={'status':'passed','host':host,'result':result,'capture_request_sha256':sha(capture/'request.json'),'host_executable_sha256':sha(HOST),'service_executable_sha256':sha(SERVICE),'service_example_sha256':sha(ROOT/'crates/service/examples/research_tight_capture_multicase.rs'),'service_source_sha256':sha(ROOT/'crates/service/src/research_jobs.rs'),'script_sha256':sha(Path(__file__)),'limitations':['one Linux in-process service test; no live socket or desktop','case marker indicates entered solve path, not a measured iteration or stage','supplied mesh and synthetic material are not qualified against the capture','not production backend or physical validation']}
        with out.open('x') as f:
            json.dump(receipt,f,indent=2,allow_nan=False)
            f.write('\n')
        print(json.dumps(result,indent=2))

if __name__=='__main__':
    main()
