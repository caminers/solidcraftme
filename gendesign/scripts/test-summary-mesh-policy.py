#!/usr/bin/env python3
"""Check verified bundle summaries report only their frozen mesh policy."""
import argparse
import hashlib
import json
from pathlib import Path
import shutil
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
CLI = ROOT / 'target/release/gendesign'
CASES = [
    ('required', ROOT / 'outputs/stage2-benchmarks/host-rectilinear-policy-20261027/bundle', 'service'),
    ('not_required', ROOT / 'outputs/stage2-benchmarks/host-cuboid-inspection-inprocess-20261027/bundle', 'synthetic'),
    ('legacy_not_available', ROOT / 'outputs/stage2-benchmarks/cuboid-geometry-bundle-20261027', 'experimental-case-1'),
]

def sha(data):
    return hashlib.sha256(data).hexdigest()

def run(bundle, case):
    return subprocess.run([str(CLI), 'inspect-research-summary', str(bundle), case], capture_output=True, text=True, timeout=120)

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--output', required=True, type=Path)
    args = parser.parse_args()
    if args.output.exists():
        raise ValueError('destination exists')
    results = []
    for status, bundle, case in CASES:
        proc = run(bundle, case)
        if proc.returncode:
            raise RuntimeError(proc.stderr)
        report = json.loads(proc.stdout)
        if report['mesh_policy_status'] != status or report['analysis_admitted'] is not False:
            raise ValueError('unexpected policy status')
        if status == 'required':
            if report['mesh_screen_policy']['require_rectilinear_partition'] is not True:
                raise ValueError('strict policy missing')
        elif report['mesh_screen_policy'] is not None:
            raise ValueError('invented policy')
        results.append({'status': status, 'manifest_sha256': sha((bundle / 'manifest.json').read_bytes()), 'job_id': report['job_id']})
    with tempfile.TemporaryDirectory(prefix='summary-policy-') as td:
        corrupt = Path(td) / 'bundle'
        shutil.copytree(CASES[0][1], corrupt)
        manifest = json.loads((corrupt / 'manifest.json').read_text())
        blob = corrupt / 'blobs' / manifest['base_input_sha256']
        blob.write_bytes(blob.read_bytes() + b' ')
        if run(corrupt, 'service').returncode == 0:
            raise ValueError('corrupted frozen input accepted')
    receipt = {'status': 'passed', 'cases': results, 'corrupted_input_refused': True,
               'cli_sha256': sha(CLI.read_bytes()), 'script_sha256': sha(Path(__file__).read_bytes()),
               'limitations': ['bundle integrity is not authentication', 'synthetic fixtures', 'no desktop or physical qualification']}
    with args.output.open('x') as f:
        json.dump(receipt, f, indent=2)
        f.write('\n')
    print(json.dumps(receipt, indent=2))

if __name__ == '__main__':
    main()
