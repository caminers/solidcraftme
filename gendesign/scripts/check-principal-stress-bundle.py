#!/usr/bin/env python3
"""Check a verified synthetic research bundle against NumPy eigenvalues."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import tempfile

import numpy as np

root = Path(__file__).resolve().parents[1]
parser = argparse.ArgumentParser()
parser.add_argument('--target', type=Path, default=root / 'target')
parser.add_argument('--export', type=Path, default=root / 'outputs/stage1-host-verified/exact-export')
args = parser.parse_args()
with tempfile.TemporaryDirectory(prefix='gendesign-principal-bundle-') as directory:
    bundle = Path(directory) / 'bundle'
    env = os.environ.copy()
    env['GENDESIGN_TEST_BUNDLE_COPY'] = str(bundle)
    subprocess.run([args.target / 'debug/examples/research_hex_lifecycle', args.export,
                    root / 'tests/fixtures/research-hex-small-synthetic.json',
                    args.target / 'release/examples/experimental_hex_worker',
                    args.target / 'debug/gendesign'], env=env, check=True, capture_output=True, text=True)
    response = subprocess.run([args.target / 'debug/gendesign', 'inspect-research-field', bundle,
                               'experimental-case-1', 'stress', '0'], check=True, capture_output=True, text=True)
    doc = json.loads(response.stdout)
    xx, yy, zz, xy, yz, zx = doc['values']
    expected = np.linalg.eigvalsh([[xx, xy, zx], [xy, yy, yz], [zx, yz, zz]])[::-1]
    actual = np.array(doc['principal_stress_pa'])
    error = float(max(abs(actual - expected)) / max(max(abs(expected)), 1e-30))
    assert doc['principal_stress_status'] == 'computed' and error < 1e-7
    assert doc['qualification'] == 'research_only_unqualified'
    report = {'synthetic_bundle_verified_and_inspected': True, 'principal_scaled_error': error,
              'numpy_version': np.__version__, 'qualification': doc['qualification'],
              'limitations': ['in-process synthetic bundle', 'not a physical strength or failure assessment']}
    (root / 'outputs/stage2-benchmarks/principal-stress-bundle.json').write_text(json.dumps(report, indent=2) + '\n')
    print(json.dumps(report, indent=2))
