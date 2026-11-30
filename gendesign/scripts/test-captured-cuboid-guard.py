#!/usr/bin/env python3
"""Exercise the frozen captured-tessellation guard at the worker and verifier."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
BUNDLE = ROOT / 'outputs/stage2-benchmarks/cuboid-guard-lifecycle-20261027/bundle'
WORKER = ROOT / 'target/release/gendesign-research-worker'
VERIFIER = ROOT / 'target/release/examples/verify_multicase'
OLD = ROOT / 'outputs/stage2-research-runtime-20261027/bin/gendesign-research-worker'

def sha(data):
    return hashlib.sha256(data).hexdigest()

def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--output', type=Path, required=True)
    a = p.parse_args()
    if a.output.exists():
        raise ValueError('destination exists')
    manifest = json.loads((BUNDLE / 'manifest.json').read_bytes())
    attempt = (BUNDLE / 'blobs' / manifest['attempt_input_sha256']).read_bytes()
    if sha(attempt) != manifest['attempt_input_sha256']:
        raise ValueError('attempt digest mismatch')
    request = json.loads(attempt)
    guard = request['captured_cuboid_guard']
    if sha(bytes(guard['surface_bytes'])) != request['source_surface_sha256']:
        raise ValueError('captured surface mismatch')
    outcomes = {}
    with tempfile.TemporaryDirectory(prefix='cuboid-guard-') as d:
        root = Path(d)
        good = root / 'good.json'
        good.write_bytes(attempt)
        out = root / 'result'
        run = subprocess.run([str(WORKER), str(good), str(out)], capture_output=True, text=True, timeout=120)
        if run.returncode:
            raise RuntimeError(run.stderr)
        verify = subprocess.run([str(VERIFIER), str(out), str(good), sha(attempt)], capture_output=True, text=True, timeout=120)
        if verify.returncode:
            raise RuntimeError(verify.stderr)
        old = subprocess.run([str(OLD), str(good), str(root / 'old')], capture_output=True, text=True, timeout=120)
        if old.returncode == 0 or 'unknown field' not in old.stderr:
            raise ValueError('old worker did not refuse guard')
        for name in ('shifted_mesh', 'corrupt_surface', 'wrong_object', 'null_guard'):
            value = json.loads(attempt)
            if name == 'shifted_mesh':
                for point in value['study']['mesh']['nodes_m']:
                    point[0] += .1
            elif name == 'corrupt_surface':
                value['captured_cuboid_guard']['surface_bytes'][0] ^= 1
            elif name == 'wrong_object':
                value['captured_cuboid_guard']['object_id'] = 999999
            else:
                value['captured_cuboid_guard'] = None
            raw = json.dumps(value, separators=(',', ':'), allow_nan=False).encode()
            src = root / (name + '.json')
            src.write_bytes(raw)
            dst = root / (name + '-result')
            failed = subprocess.run([str(WORKER), str(src), str(dst)], capture_output=True, text=True, timeout=120)
            checked = subprocess.run([str(VERIFIER), str(out), str(src), sha(raw)], capture_output=True, text=True, timeout=120)
            if failed.returncode == 0 or checked.returncode == 0 or (dst / 'manifest.json').exists():
                raise ValueError(name + ' was not refused')
            outcomes[name] = {'worker_error': failed.stderr.strip(), 'verifier_error': checked.stderr.strip()}
    receipt = {'status': 'passed', 'worker_and_verifier': 'passed', 'old_worker_unknown_field_refused': True,
               'negative_cases': outcomes, 'input_sha256': sha(attempt),
               'bundle_manifest_sha256': sha((BUNDLE / 'manifest.json').read_bytes()),
               'worker_sha256': sha(WORKER.read_bytes()), 'verifier_sha256': sha(VERIFIER.read_bytes()),
               'script_sha256': sha(Path(__file__).read_bytes()),
               'limitations': ['captured tessellation, not exact CAD', 'bundle integrity is not authentication', 'no physical calibration or structural qualification']}
    with a.output.open('x') as f:
        json.dump(receipt, f, indent=2)
        f.write('\n')
    print('Captured cuboid guard passed; worker and verifier refused altered inputs.')

if __name__ == '__main__':
    main()
