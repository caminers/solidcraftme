#!/usr/bin/env python3
"""Exercise the equilibrium screen against a retained synthetic bundle."""
import argparse
import hashlib
import json
import shutil
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
CLI = ROOT / 'target/debug/gendesign'
BUNDLE = ROOT / 'outputs/stage2-benchmarks/material-sensitivity-synthetic-20261027/bundle'

def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()

def run(bundle, case, force, moment):
    return subprocess.run([str(CLI), 'screen-research-equilibrium', str(bundle), case, force, moment], capture_output=True, text=True, timeout=60)

def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--output', required=True, type=Path)
    out = parser.parse_args().output
    if out.exists():
        raise ValueError('DESTINATION_EXISTS')
    passed = run(BUNDLE, 'service', '1e-6', '1e-6')
    if passed.returncode:
        raise ValueError(passed.stderr)
    a = json.loads(passed.stdout)
    failed = run(BUNDLE, 'service', '1e-30', '1e-30')
    if failed.returncode:
        raise ValueError(failed.stderr)
    b = json.loads(failed.stdout)
    if not a['screen_passed'] or b['screen_passed'] or b['force_within_limit'] or b['moment_within_limit'] or a['analysis_admitted'] or b['analysis_admitted']:
        raise ValueError('SCREEN_RESULT_INVALID')
    for force, moment in [('0','1'), ('1','nan'), ('-1','1'), ('1','inf')]:
        if run(BUNDLE, 'service', force, moment).returncode == 0:
            raise ValueError('INVALID_LIMIT_ACCEPTED')
    if run(BUNDLE, 'missing', '1','1').returncode == 0:
        raise ValueError('MISSING_CASE_ACCEPTED')
    with tempfile.TemporaryDirectory(dir=ROOT/'.work') as tmp:
        copy = Path(tmp)/'bundle'
        shutil.copytree(BUNDLE, copy)
        path = copy/'worker/case-000/summary.json'
        path.write_bytes(path.read_bytes()+b' ')
        if run(copy, 'service', '1','1').returncode == 0:
            raise ValueError('CORRUPT_BUNDLE_ACCEPTED')
    report = {'status':'passed', 'synthetic':True, 'passing_screen':a, 'strict_screen':b, 'invalid_limits_and_missing_case_refused':True, 'corrupt_bundle_refused':True, 'cli_sha256':digest(CLI), 'script_sha256':digest(Path(__file__)), 'limitations':['unqualified synthetic bundle and caller-declared limits', 'not live socket, desktop, physical calibration or solver qualification']}
    with out.open('x') as f:
        json.dump(report, f, indent=2, allow_nan=False)
        f.write('\n')
    print('Equilibrium screen and refusal checks passed.')

if __name__ == '__main__':
    main()
