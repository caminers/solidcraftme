#!/usr/bin/env python3
"""Bind retained frame comparisons to the pinned reference and current importer."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[1]
BUILD = ROOT / 'outputs/stage2-mfem-reference-rebuild-20261027/frame-rebuild-receipt.json'


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def require(condition, message):
    if not condition:
        raise ValueError(message)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ('suite', 'worker', 'verifier', 'mfem', 'output'):
        parser.add_argument('--' + name, type=Path, required=True)
    args = parser.parse_args()
    for name in ('suite', 'worker', 'verifier', 'mfem'):
        setattr(args, name, getattr(args, name).resolve(strict=True))
    args.output.mkdir()
    report = {'status': 'failed', 'qualification': 'research_only_unqualified', 'studies': []}
    try:
        require(not (args.suite / 'exclusion.json').exists(), 'suite excluded from gate evidence')
        suite = json.loads((args.suite / 'suite.json').read_bytes())
        build = json.loads(BUILD.read_bytes())
        worker_hash, verifier_hash, mfem_hash = (sha(getattr(args, name)) for name in ('worker', 'verifier', 'mfem'))
        require(mfem_hash == build['frame_reference_sha256'], 'reference executable identity mismatch')
        require(sha(ROOT / 'benchmarks/mfem_3d_frame_fields.cpp') == build['reference_source_sha256'], 'reference source identity mismatch')
        require(suite['status'] == 'subset_passed' and suite['identities']['worker'] == worker_hash
                and suite['identities']['mfem'] == mfem_hash, 'suite status/executable mismatch')
        require({x['frame'] for x in suite['results']} == {'x', 'y', 'mixed'} and len(suite['results']) == 3, 'frame set mismatch')
        for item in suite['results']:
            frame = item['frame']
            receipt = args.suite / (frame + '.json')
            require(sha(receipt) == item['receipt_sha256'], 'frame receipt identity mismatch')
            result = json.loads(receipt.read_bytes())
            require(result['status'] == 'passed' and result['worker_sha256'] == worker_hash
                    and result['mfem_executable_sha256'] == mfem_hash, 'frame status/executable mismatch')
            artifacts = args.suite / (frame + '-artifacts')
            for n in (2, 4):
                inp = artifacts / f'{n}.json'
                selected = [case for case in result['cases'] if case['subdivisions'] == n]
                require(len(selected) == 2 and {c['case'] for c in selected} == {'axial', 'transverse'}, 'case set mismatch')
                require(all(c['study_sha256'] == sha(inp) and c['passed'] is True for c in selected), 'input identity/case failure')
                for index, name in enumerate(('axial', 'transverse')):
                    case = next(c for c in selected if c['case'] == name)
                    for suffix, key in [('in', 'mfem_input_sha256'), ('u', 'mfem_displacement_sha256'), ('fields', 'mfem_fields_sha256')]:
                        require(sha(artifacts / f'{n}-{index}.{suffix}') == case[key], 'retained MFEM input/output identity mismatch')
                proc = subprocess.run([str(args.verifier), str(artifacts / f'worker-{n}'), str(inp), sha(inp)], capture_output=True, text=True, timeout=120)
                (args.output / f'{frame}-{n}.stdout').write_text(proc.stdout)
                (args.output / f'{frame}-{n}.stderr').write_text(proc.stderr)
                require(proc.returncode == 0, f'{frame}/{n}: importer failed: {proc.stderr}')
                verified = json.loads(proc.stdout)
                require([c['case_id'] for c in verified['cases']] == ['axial', 'transverse'], 'importer case set/order mismatch')
                for case in verified['cases']:
                    balance = case['global_equilibrium']
                    require(balance['qualification'] == 'research_only_unqualified' and balance['relative_force_imbalance'] <= 1e-6
                            and balance['relative_moment_imbalance'] <= 1e-6, 'importer equilibrium gate failed')
                report['studies'].append({'frame': frame, 'subdivisions': n, 'input_sha256': sha(inp),
                    'verification_sha256': sha(args.output / f'{frame}-{n}.stdout'), 'cases': verified['cases']})
        require(sha(args.worker) == worker_hash and sha(args.verifier) == verifier_hash and sha(args.mfem) == mfem_hash, 'executable changed')
        report.update(status='passed', case_count=12, worker_sha256=worker_hash, verifier_sha256=verifier_hash,
            mfem_sha256=mfem_hash, reference_build_receipt_sha256=sha(BUILD), suite_sha256=sha(args.suite / 'suite.json'),
            script_sha256=sha(Path(__file__)), limitations=['reference is bound to retained local build receipt; no independent source authentication',
                'shared discrete meshes and boundary arrays; synthetic material', 'no continuum refinement, CAD/boundary, physical or production qualification'])
    except Exception as error:
        report['error'] = str(error)
        raise
    finally:
        (args.output / 'receipt.json').write_text(json.dumps(report, indent=2, allow_nan=False) + '\n')
    print(json.dumps({'status': report['status'], 'case_count': report['case_count']}))


if __name__ == '__main__':
    main()
