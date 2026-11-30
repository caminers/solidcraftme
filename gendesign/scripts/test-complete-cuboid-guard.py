#!/usr/bin/env python3
"""Check complete guarded boundary evidence against the worker and verifier."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
BUNDLE = ROOT / 'outputs/stage2-benchmarks/cuboid-complete-guard-20261027/bundle'
WORKER = ROOT / 'target/release/gendesign-research-worker'
VERIFY = ROOT / 'target/release/examples/verify_multicase'

def sha(data):
    return hashlib.sha256(data).hexdigest()

def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--output', required=True, type=Path)
    a = p.parse_args()
    if a.output.exists():
        raise ValueError('destination exists')
    manifest = json.loads((BUNDLE / 'manifest.json').read_bytes())
    raw = (BUNDLE / 'blobs' / manifest['attempt_input_sha256']).read_bytes()
    request = json.loads(raw)
    if sha(raw) != manifest['attempt_input_sha256'] or request['captured_cuboid_guard']['require_complete_boundary_replay'] is not True:
        raise ValueError('wrong guarded attempt')
    outcomes = {}
    with tempfile.TemporaryDirectory(prefix='complete-guard-') as d:
        root = Path(d); inp = root / 'input'; inp.write_bytes(raw); out = root / 'result'
        run = subprocess.run([str(WORKER), str(inp), str(out)], capture_output=True, text=True, timeout=120)
        if run.returncode:
            raise RuntimeError(run.stderr)
        check = subprocess.run([str(VERIFY), str(out), str(inp), sha(raw)], capture_output=True, text=True, timeout=120)
        if check.returncode:
            raise RuntimeError(check.stderr)
        for name in ('missing_evidence', 'missing_request'):
            altered = json.loads(raw)
            if name == 'missing_evidence':
                del altered['boundary_evidence']
            else:
                del altered['boundary_evidence'][0]['load_request']
            data = json.dumps(altered, separators=(',', ':')).encode()
            src = root / (name + '.json'); src.write_bytes(data)
            dst = root / (name + '-out')
            worker = subprocess.run([str(WORKER), str(src), str(dst)], capture_output=True, text=True, timeout=120)
            verifier = subprocess.run([str(VERIFY), str(out), str(src), sha(data)], capture_output=True, text=True, timeout=120)
            if worker.returncode == 0 or verifier.returncode == 0 or (dst / 'manifest.json').exists() or 'BOUNDARY_EVIDENCE' not in worker.stderr or 'BOUNDARY_EVIDENCE' not in verifier.stderr:
                raise ValueError(f'{name} not rejected by boundary check: {worker.stderr}, {verifier.stderr}')
            outcomes[name] = {'worker': worker.stderr.strip(), 'verifier': verifier.stderr.strip()}
    receipt = {'status':'passed','frozen_input_sha256':sha(raw),'bundle_manifest_sha256':sha((BUNDLE/'manifest.json').read_bytes()),
               'worker_and_verifier':'passed','refusals':outcomes,'worker_sha256':sha(WORKER.read_bytes()),
               'verifier_sha256':sha(VERIFY.read_bytes()), 'script_sha256':sha(Path(__file__).read_bytes()),
               'limitations':['worker checks evidence structure, not physical transfer','service replay uses same transfer implementation','captured tessellation not exact CAD','no physical calibration or desktop']}
    with a.output.open('x') as f:
        json.dump(receipt, f, indent=2); f.write('\n')
    print('Complete boundary guard passed; incomplete evidence refused by worker and verifier.')

if __name__ == '__main__':
    main()
