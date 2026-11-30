#!/usr/bin/env python3
"""Check bundle summaries expose the frozen guard without embedding surface bytes."""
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
    ('complete', 'cuboid-complete-guard-20261027/bundle', 'service'),
    ('mesh_only', 'cuboid-guard-lifecycle-final-20261027/bundle', 'service'),
    ('not_declared', 'host-rectilinear-policy-20261027/bundle', 'service'),
    ('legacy_not_available', 'cuboid-geometry-bundle-20261027', 'experimental-case-1'),
]

def sha(raw):
    return hashlib.sha256(raw).hexdigest()

def inspect(bundle, case):
    return subprocess.run([str(CLI), 'inspect-research-summary', str(bundle), case], capture_output=True, text=True, timeout=120)

def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--output', required=True, type=Path)
    a = p.parse_args()
    if a.output.exists():
        raise ValueError('destination exists')
    cases = []
    for kind, path, case in CASES:
        bundle = ROOT/'outputs/stage2-benchmarks'/path
        proc = inspect(bundle, case)
        if proc.returncode:
            raise RuntimeError(proc.stderr)
        report = json.loads(proc.stdout)
        expected_status = 'declared' if kind in ('complete', 'mesh_only') else kind
        if report['cuboid_guard_status'] != expected_status or report['analysis_admitted'] is not False:
            raise ValueError('guard status mismatch')
        if expected_status == 'declared':
            guard = report['cuboid_guard']
            if guard['object_id'] != 2 or guard['require_complete_boundary_replay'] != (kind == 'complete') or 'surface_bytes' in guard:
                raise ValueError('guard content mismatch')
        elif report['cuboid_guard'] is not None:
            raise ValueError('guard invented')
        cases.append({'kind':kind,'job_id':report['job_id'],'manifest_sha256':sha((bundle/'manifest.json').read_bytes())})
    with tempfile.TemporaryDirectory(prefix='guard-summary-') as tmp:
        source = ROOT/'outputs/stage2-benchmarks'/CASES[0][1]
        dest = Path(tmp)/'bundle'; shutil.copytree(source, dest)
        m = json.loads((dest/'manifest.json').read_text())
        blob = dest/'blobs'/m['base_input_sha256']; blob.write_bytes(blob.read_bytes()+b' ')
        if inspect(dest, 'service').returncode == 0:
            raise ValueError('corrupt input accepted')
    receipt = {'status':'passed','cases':cases,'corrupted_input_refused':True,
               'cli_sha256':sha(CLI.read_bytes()),'script_sha256':sha(Path(__file__).read_bytes()),
               'limitations':['declared boundary requirements do not prove independent replay','bundle is not authenticated','synthetic fixtures only']}
    with a.output.open('x') as f:
        json.dump(receipt,f,indent=2);f.write('\n')
    print('Guard summary cases passed; corrupted input refused.')

if __name__ == '__main__':
    main()
