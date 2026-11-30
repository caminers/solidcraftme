#!/usr/bin/env python3
"""Run a traceable subset of Stage 2 worker benchmarks; this never admits analysis."""
import argparse
import hashlib
import json
import math
import os
from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]

def sha(path):
    with path.open('rb') as f:
        return hashlib.file_digest(f, 'sha256').hexdigest()

def check_report(name, report, worker_sha, verifier_sha):
    if report.get('passed') is not True or report.get('qualification') != 'research_only_unqualified':
        raise ValueError(f'{name}: benchmark did not pass')
    if report.get('worker_sha256') != worker_sha or report.get('verifier_sha256') != verifier_sha:
        raise ValueError(f'{name}: executable identity mismatch')
    if name == 'material_refusals':
        expected = {'valid_rotated_orthotropic': None, 'valid_isotropic': None,
                    'zero_young': 'ELASTIC_CONSTANT_INVALID', 'negative_shear': 'ELASTIC_CONSTANT_INVALID',
                    'indefinite_compliance': 'ELASTIC_NOT_POSITIVE_DEFINITE_OR_ILL_CONDITIONED',
                    'ill_conditioned_shear': 'ELASTIC_NOT_POSITIVE_DEFINITE_OR_ILL_CONDITIONED',
                    'mirrored_frame': 'FRAME_NOT_RIGHT_HANDED', 'nonorthonormal_frame': 'FRAME_NOT_ORTHONORMAL',
                    'unknown_material_field': 'unknown field'}
        cases = report.get('cases')
        if not isinstance(cases, list) or len(cases) != len(expected) or {c.get('case') for c in cases} != set(expected):
            raise ValueError('material_refusals: case set mismatch')
        for case in cases:
            error = expected[case['case']]
            if error is None:
                if case.get('exit_code') != 0 or case.get('complete_manifest_present') is not True or case.get('verified') is not True:
                    raise ValueError('material_refusals: valid control failed')
            elif (not isinstance(case.get('exit_code'), int) or case['exit_code'] == 0
                  or case.get('complete_manifest_present') is not False or case.get('verified') is not False
                  or error not in case.get('stderr', '')):
                raise ValueError('material_refusals: invalid control was not refused')
        return
    if name == 'rigid':
        patterns = report.get('patterns')
        if (report.get('deficient_count') != 20 or report.get('full_rank_count') != 20
            or report.get('later_failure_has_no_study_manifest') is not True
            or report.get('full_rank_verification') is not True or not isinstance(patterns, list)
            or len(patterns) != 40
            or sum(p.get('rank') == 6 and p.get('outcome') == 'completed' for p in patterns) != 20
            or sum(isinstance(p.get('rank'), int) and p['rank'] < 6 and p.get('outcome') == 'refused_without_manifest' for p in patterns) != 20):
            raise ValueError('rigid: incomplete rank outcomes')
        return
    expected = {'shear': {'shear-12', 'shear-23', 'shear-31'},
                'extension': {'extension-1', 'extension-2', 'extension-3'},
                'rotated_patch': {'rotated-free-0', 'rotated-free-1'}}[name]
    cases = report.get('cases')
    if not isinstance(cases, list) or len(cases) != len(expected) or {c.get('case') for c in cases} != expected:
        raise ValueError(f'{name}: case set mismatch')
    for case in cases:
        fields = case.get('relative_l2', {})
        if case.get('passed') is not True or set(fields) != {'displacement', 'strain', 'stress'}:
            raise ValueError(f'{name}: missing field result')
        for value in fields.values():
            if not isinstance(value, (int, float)) or isinstance(value, bool) or not math.isfinite(value) or not 0 <= value <= 1e-6:
                raise ValueError(f'{name}: field limit failed')
        for key, limit in (('free_relative_residual', 1e-8), ('force_imbalance_scaled', 1e-6), ('moment_imbalance_scaled', 1e-6)):
            value = case.get(key)
            if not isinstance(value, (int, float)) or isinstance(value, bool) or not math.isfinite(value) or not 0 <= value <= limit:
                raise ValueError(f'{name}: {key} failed')

def main():
    p = argparse.ArgumentParser(description=__doc__)
    for name in ('worker', 'verifier', 'output'):
        p.add_argument('--' + name, type=Path, required=True)
    a = p.parse_args()
    for path in (a.worker, a.verifier):
        if not path.is_absolute() or not path.is_file() or not os.access(path, os.X_OK):
            raise ValueError('worker and verifier must be absolute executable files')
    if a.output.exists() or a.output.is_symlink():
        raise ValueError('output already exists')
    a.output.mkdir()
    output = a.output.resolve()
    worker_sha, verifier_sha = sha(a.worker), sha(a.verifier)
    tests = [
        ('shear', 'check-orthotropic-shear-worker.py', 'GENDESIGN_SHEAR'),
        ('extension', 'check-orthotropic-extension-worker.py', 'GENDESIGN_EXTENSION'),
        ('rigid', 'check-worker-rigid-rank.py', 'GENDESIGN_RIGID'),
        ('rotated_patch', 'check-rotated-free-patch-integrated.py', None),
        ('material_refusals', 'check-worker-material-refusals.py', None),
    ]
    results = []
    try:
        for name, script, prefix in tests:
            path = ROOT / 'scripts' / script
            receipt = output / (name + '.json')
            env = os.environ.copy()
            if prefix:
                env[prefix + '_WORKER'] = str(a.worker)
                env[prefix + '_VERIFIER'] = str(a.verifier)
                env[prefix + '_RECEIPT'] = str(receipt)
                cmd = [sys.executable, str(path)]
            else:
                cmd = [sys.executable, str(path), '--worker', str(a.worker), '--verifier', str(a.verifier), '--output', str(receipt)]
            run = subprocess.run(cmd, env=env, capture_output=True, timeout=300)
            (output / (name + '.stdout')).write_bytes(run.stdout)
            (output / (name + '.stderr')).write_bytes(run.stderr)
            if run.returncode != 0:
                raise ValueError(f'{name}: process exited {run.returncode}')
            report = json.loads(receipt.read_bytes())
            check_report(name, report, worker_sha, verifier_sha)
            if report.get('script_sha256') != sha(path):
                raise ValueError(f'{name}: script identity mismatch')
            results.append({'name': name, 'script_sha256': sha(path), 'receipt_sha256': sha(receipt)})
        if sha(a.worker) != worker_sha or sha(a.verifier) != verifier_sha:
            raise ValueError('executable changed during suite')
        result = {'schema_version': 1, 'status': 'subset_passed', 'qualification': 'research_only_unqualified',
                  'worker_sha256': worker_sha, 'verifier_sha256': verifier_sha,
                  'suite_script_sha256': sha(Path(__file__)), 'results': results,
                  'limitations': ['synthetic fixtures only', 'verifier shares project libraries with worker',
                                  'subset does not cover all Stage 2 benchmarks', 'no CAD, physical material or desktop qualification']}
        (output / 'suite.json').write_text(json.dumps(result, indent=2) + '\n')
        print(json.dumps(result, indent=2))
    except (OSError, ValueError, KeyError, TypeError, subprocess.TimeoutExpired, json.JSONDecodeError) as error:
        (output / 'failure.json').write_text(json.dumps({'status': 'failed', 'error': str(error), 'completed': results}, indent=2) + '\n')
        raise

if __name__ == '__main__':
    main()
