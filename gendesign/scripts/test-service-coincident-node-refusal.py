#!/usr/bin/env python3
"""Verify service failure persistence when the direct worker rejects a mesh."""
import argparse
import hashlib
import json
import os
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]

def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()

def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--output', type=Path, required=True)
    p.add_argument('--export', type=Path, default=ROOT/'outputs/stage1-host-verified/exact-export')
    p.add_argument('--worker', type=Path, default=ROOT/'target/debug/gendesign-research-worker')
    p.add_argument('--service-example', type=Path, default=ROOT/'target/debug/examples/research_multicase_lifecycle')
    a = p.parse_args()
    if a.output.exists():
        raise ValueError('DESTINATION_EXISTS')
    env = os.environ.copy()
    env['GENDESIGN_TEST_COINCIDENT_NODE_FAILURE'] = '1'
    env['TMPDIR'] = str(ROOT/'.work')
    command = [str(a.service_example.resolve()),str(a.export.resolve()),'/bin/false','/bin/false',str(a.worker.resolve())]
    run = subprocess.run(command, env=env, capture_output=True, text=True, check=True, timeout=90)
    result = json.loads(run.stdout)
    if result['status'] != 'passed' or result['worker_failure'] != 'MESH_COINCIDENT_NODES' or not all(result[k] for k in ('failed_state_durable','result_absent','manifest_absent','export_and_stale_publication_refused')):
        raise ValueError('LIFECYCLE_FAILED')
    report = {'result':result,'worker_sha256':sha(a.worker),'service_example_sha256':sha(a.service_example),'source_sha256':sha(ROOT/'crates/service/examples/research_multicase_lifecycle.rs'),'export_manifest_sha256':sha(a.export/'manifest.json'),'script_sha256':sha(Path(__file__)),'limitations':['in-process service and one synthetic mesh','no live socket or desktop','not CAD, solver or physical qualification']}
    with a.output.open('x') as f:
        json.dump(report,f,indent=2,allow_nan=False); f.write('\n')
    print(json.dumps(report,indent=2))

if __name__ == '__main__':
    main()
