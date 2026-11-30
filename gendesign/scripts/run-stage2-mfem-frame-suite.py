#!/usr/bin/env python3
"""Rerun predeclared 3D-frame worker/MFEM comparisons; research only."""
import argparse
import hashlib
import json
import math
import os
from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
SCRIPT = ROOT / 'scripts/compare-3d-frame-mfem-fields.py'
NUMERICS = ROOT / 'docs/benchmarks/stage-2-numerics.md'
SOURCE = ROOT / 'benchmarks/mfem_3d_frame_fields.cpp'

def sha(path):
    with path.open('rb') as f:
        return hashlib.file_digest(f, 'sha256').hexdigest()

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ('worker', 'mfem', 'output'):
        parser.add_argument('--' + name, type=Path, required=True)
    args = parser.parse_args()
    for path in (args.worker, args.mfem):
        if not path.is_absolute() or not path.is_file() or not os.access(path, os.X_OK):
            raise ValueError('worker and MFEM must be absolute executable files')
    if args.output.exists() or args.output.is_symlink():
        raise ValueError('output already exists')
    args.output.mkdir()
    output = args.output.resolve()
    hashes = {'worker': sha(args.worker), 'mfem': sha(args.mfem), 'script': sha(SCRIPT), 'source': sha(SOURCE), 'spec': sha(NUMERICS)}
    results = []
    try:
        for frame in ('x', 'y', 'mixed'):
            receipt = output / f'{frame}.json'
            cmd = [sys.executable, str(SCRIPT), '--worker', str(args.worker), '--mfem', str(args.mfem),
                   '--frame', frame, '--artifacts', str(output / (frame + '-artifacts')), '--output', str(receipt)]
            proc = subprocess.run(cmd, capture_output=True, timeout=600)
            (output / (frame + '.stdout')).write_bytes(proc.stdout)
            (output / (frame + '.stderr')).write_bytes(proc.stderr)
            if proc.returncode:
                raise ValueError(f'{frame}: process exited {proc.returncode}')
            report = json.loads(receipt.read_bytes())
            if (report.get('status') != 'passed' or report.get('frame_name') != frame
                or report.get('worker_sha256') != hashes['worker'] or report.get('mfem_executable_sha256') != hashes['mfem']
                or report.get('script_sha256') != hashes['script'] or report.get('mfem_source_sha256') != hashes['source']
                or report.get('numerics_sha256') != hashes['spec']):
                raise ValueError(f'{frame}: identity or status mismatch')
            cases = report.get('cases')
            if not isinstance(cases, list) or len(cases) != 4 or {(c.get('subdivisions'), c.get('case')) for c in cases} != {(n, k) for n in (2, 4) for k in ('axial', 'transverse')}:
                raise ValueError(f'{frame}: incomplete cases')
            for c in cases:
                if c.get('passed') is not True:
                    raise ValueError(f'{frame}: case failed')
                for key, limit in (('displacement_relative_l2', 1e-6), ('strain_relative_l2', 1e-6), ('stress_relative_l2', 1e-6), ('worker_residual', 1e-8), ('mfem_residual', 1e-8)):
                    value = c.get(key)
                    if not isinstance(value, (int, float)) or isinstance(value, bool) or not math.isfinite(value) or not 0 <= value <= limit:
                        raise ValueError(f'{frame}: {key} failed')
            results.append({'frame': frame, 'receipt_sha256': sha(receipt)})
        if sha(args.worker) != hashes['worker'] or sha(args.mfem) != hashes['mfem']:
            raise ValueError('executable changed during suite')
        result = {'schema_version': 1, 'status': 'subset_passed', 'qualification': 'research_only_unqualified',
                  'identities': hashes, 'suite_script_sha256': sha(Path(__file__)), 'results': results,
                  'limitations': ['same synthetic meshes, materials and boundary arrays in both solvers',
                                  'reference executable and archive are not authenticated by this runner',
                                  'not the full benchmark program or CAD, physical material, or desktop qualification']}
        (output / 'suite.json').write_text(json.dumps(result, indent=2) + '\n')
        print(json.dumps(result, indent=2))
    except (OSError, ValueError, KeyError, TypeError, subprocess.TimeoutExpired, json.JSONDecodeError) as error:
        (output / 'failure.json').write_text(json.dumps({'status': 'failed', 'error': str(error), 'completed': results}, indent=2) + '\n')
        raise

if __name__ == '__main__':
    main()
