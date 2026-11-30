#!/usr/bin/env python3
"""Exercise host cuboid preparation with guarded input and damaged replies."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[1]
HOST = ROOT / '.work/solidcraft/target/ci/debug/examples/inprocess_live_research_workflow'
WORKER = ROOT / 'target/release/gendesign-research-worker'

def digest(path):
    with path.open('rb') as f:
        return hashlib.file_digest(f, 'sha256').hexdigest()

def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--output', required=True, type=Path)
    args = p.parse_args()
    out = args.output.resolve()
    out.mkdir()
    def run(name, fault=None):
        env = os.environ.copy()
        env.pop('GENDESIGN_TEST_CUBOID_GUARD', None)
        env.pop('GENDESIGN_TEST_NO_BOUNDARY_EVIDENCE', None)
        env.pop('GENDESIGN_TEST_PREPARATION_FAULT', None)
        if fault:
            env['GENDESIGN_TEST_PREPARATION_FAULT'] = fault
        process = subprocess.run([str(HOST), str(out / name), str(WORKER)], env=env, capture_output=True, text=True, timeout=180)
        (out / (name + '.stdout')).write_text(process.stdout)
        (out / (name + '.stderr')).write_text(process.stderr)
        return process
    good = run('good')
    if good.returncode:
        raise RuntimeError(good.stderr)
    value = json.loads((out / 'good/input.json').read_bytes())
    manifest = json.loads((out / 'good/bundle/manifest.json').read_bytes())
    guard = value['captured_cuboid_guard']
    if (hashlib.sha256(bytes(guard['surface_bytes'])).hexdigest() != value['source_surface_sha256']
            or guard['object_id'] == 0 or guard.get('require_complete_boundary_replay') is not True or manifest['base_input_sha256'] != digest(out / 'good/input.json')):
        raise ValueError('guard or frozen input identity mismatch')
    refusals = {}
    for name, error in [('surface_bytes', 'RESEARCH_CUBOID_GUARD_IDENTITY_INVALID'),
                        ('surface_digest', 'CUBOID_GUARD_ARTIFACT_INVALID'),
                        ('prepared_digest', 'CUBOID_PREPARATION_RESPONSE_INVALID')]:
        result = run(name, name)
        if result.returncode == 0 or error not in result.stderr or (out / name / 'input.json').exists():
            raise ValueError(f'{name} was not refused before creating input: {result.stderr}')
        refusals[name] = error
    receipt = {'status': 'passed', 'scope': 'headless native engine and in-process service/scheduler',
               'input_sha256': manifest['base_input_sha256'], 'surface_sha256': value['source_surface_sha256'],
               'object_id': guard['object_id'], 'refusals': refusals,
               'host_sha256': digest(HOST), 'worker_sha256': digest(WORKER), 'script_sha256': digest(Path(__file__)),
               'limitations': ['parsed tessellation is not exact CAD', 'synthetic fixture', 'no physical calibration', 'no live socket or interactive desktop']}
    (out / 'receipt.json').write_text(json.dumps(receipt, indent=2) + '\n')
    print('Automatic captured-cuboid guard passed; damaged replies refused before output.')

if __name__ == '__main__':
    main()
