#!/usr/bin/env python3
"""Check policy preservation and independent worker refusal using a retained bundle."""
import argparse
import hashlib
import json
import subprocess
import tempfile
from pathlib import Path


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('bundle', type=Path)
    parser.add_argument('enabled_worker', type=Path)
    parser.add_argument('disabled_worker', type=Path)
    parser.add_argument('receipt', type=Path)
    args = parser.parse_args()
    manifest = json.loads((args.bundle / 'manifest.json').read_text())
    base = json.loads((args.bundle / 'blobs' / manifest['base_input_sha256']).read_text())
    attempt = json.loads((args.bundle / 'blobs' / manifest['attempt_input_sha256']).read_text())
    expected = {'schema_version': 1, 'near_node_tolerance_m': 1e-9}
    assert base['mesh_screen_policy'] == expected == attempt['mesh_screen_policy']
    results = {}
    with tempfile.TemporaryDirectory() as temp:
        root = Path(temp)
        def reject(name, worker, input_value, expected_error):
            src = root / (name + '.json')
            dst = root / (name + '-out')
            src.write_text(json.dumps(input_value, separators=(',', ':')))
            run = subprocess.run([str(worker.resolve()), str(src), str(dst)], capture_output=True, text=True, timeout=120)
            assert run.returncode != 0 and expected_error in run.stderr, (name, run.stderr)
            assert not (dst / 'manifest.json').exists()
            results[name] = {'error': expected_error, 'manifest_absent': True}
        reject('feature_disabled', args.disabled_worker, attempt, 'RESEARCH_MESH_POLICY_FEATURE_DISABLED')
        near = json.loads(json.dumps(attempt))
        near['mesh_screen_policy']['near_node_tolerance_m'] = 1.0
        reject('near_nodes', args.enabled_worker, near, 'RESEARCH_MESH_POLICY_NEAR_NODES_FOUND')
        null = json.loads(json.dumps(attempt))
        null['mesh_screen_policy'] = None
        reject('null_policy', args.enabled_worker, null, 'invalid type')
    receipt = {'base_input_sha256': manifest['base_input_sha256'], 'attempt_input_sha256': manifest['attempt_input_sha256'],
               'policy_preserved': True, 'worker_sha256': hashlib.sha256(args.enabled_worker.read_bytes()).hexdigest(),
               'disabled_worker_sha256': hashlib.sha256(args.disabled_worker.read_bytes()).hexdigest(),
               'refusals': results, 'qualification': 'research_only_unqualified'}
    args.receipt.write_text(json.dumps(receipt, indent=2) + '\n')
    print(json.dumps(receipt, indent=2))

if __name__ == '__main__':
    main()
