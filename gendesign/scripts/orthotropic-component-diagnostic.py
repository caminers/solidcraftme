#!/usr/bin/env python3
"""Decompose the retained nested-field comparison by stored component."""
import argparse
import hashlib
import importlib.util
import json
import math
import sys
from pathlib import Path

import numpy as np

ROOT = Path(__file__).resolve().parents[1]
SOURCE = ROOT / 'scripts/compare-cuboid-orthotropic-finer-fields.py'
PRIOR = ROOT / 'outputs/stage2-benchmarks/cuboid-orthotropic-finer-field-difference-20261027.json'
spec = importlib.util.spec_from_file_location('prior', SOURCE)
prior_module = importlib.util.module_from_spec(spec)
spec.loader.exec_module(prior_module)


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def component_summary(difference_sq, reference_sq, count):
    if count <= 0 or not np.all(np.isfinite(difference_sq)) or not np.all(np.isfinite(reference_sq)):
        raise ValueError('INVALID_COMPONENT_NORM')
    if np.any(difference_sq < 0) or np.any(reference_sq < 0):
        raise ValueError('INVALID_COMPONENT_NORM')
    dt, rt = float(np.sum(difference_sq)), float(np.sum(reference_sq))
    return [{'component_index': i, 'fine_rms': math.sqrt(float(r) / count),
             'difference_rms': math.sqrt(float(d) / count),
             'relative_l2': math.sqrt(float(d / r)) if r > 0 else None,
             'difference_squared_fraction': float(d / dt) if dt > 0 else None,
             'fine_squared_fraction': float(r / rt) if rt > 0 else None}
            for i, (d, r) in enumerate(zip(difference_sq, reference_sq))]


def compare(coarse, fine, n):
    size = 2 * n
    coarse = np.asarray(coarse, dtype=np.float64).reshape((n, n, n, 2, 2, 2, 6))
    fine = np.asarray(fine, dtype=np.float64).reshape((size, size, size, 2, 2, 2, 6))
    ind = np.arange(size) // 2
    parity = np.arange(size) % 2
    parent = coarse[ind[:, None, None], ind[None, :, None], ind[None, None, :]]
    g = (1 - 1 / math.sqrt(3)) / 2
    weights = []
    for q in (g, 1 - g):
        t = (parity + q) / 2
        weights.append(np.column_stack(((1 - g - t) / (1 - 2 * g), (t - g) / (1 - 2 * g))))
    difference = np.zeros(6)
    reference = np.zeros(6)
    for a in range(2):
        for b in range(2):
            for c in range(2):
                interpolated = np.einsum('zyxijkq,xi,yj,zk->zyxq', parent, weights[a], weights[b], weights[c], optimize=True)
                actual = fine[:, :, :, a, b, c, :]
                difference += np.sum((interpolated - actual) ** 2, axis=(0, 1, 2))
                reference += np.sum(actual ** 2, axis=(0, 1, 2))
    return difference, reference, size ** 3 * 8


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--output', required=True, type=Path)
    args = parser.parse_args()
    if args.output.exists():
        raise ValueError('DESTINATION_EXISTS')
    prior = json.loads(PRIOR.read_bytes())
    if prior['script_sha256'] != sha(SOURCE):
        raise ValueError('PRIOR_SCRIPT_IDENTITY')
    fields, identities = {}, {}
    for n in (24, 48):
        fields[n], identities[n] = prior_module.read(n)
        if prior['bundle_manifest_sha256'][str(n)] != identities[n]:
            raise ValueError('BUNDLE_IDENTITY')
    results = {}
    for name in ('strain', 'stress'):
        difference, reference, count = compare(fields[24][name], fields[48][name], 24)
        combined = math.sqrt(float(difference.sum() / reference.sum()))
        expected = prior['results'][0]['relative_l2'][name]
        if not math.isfinite(combined) or abs(combined - expected) > 1e-12:
            raise ValueError('COMBINED_NORM_MISMATCH')
        results[name] = {'combined_relative_l2': combined, 'components': component_summary(difference, reference, count)}
    report = {'status': 'completed', 'results': results, 'bundle_manifest_sha256': identities,
              'prior_sha256': sha(PRIOR), 'script_sha256': sha(Path(__file__)),
              'numpy_version': np.__version__, 'python_version': sys.version,
              'limitations': ['stored component indices follow the worker convention', 'zero reference produces a null relative norm',
                              'same indexed Gauss interpolation and shared retained fields as prior diagnostic',
                              'descriptive only; no continuum, peak, CAD or physical qualification']}
    with args.output.open('x') as out:
        json.dump(report, out, indent=2, allow_nan=False)
        out.write('\n')
    print(json.dumps(report, indent=2))


if __name__ == '__main__':
    main()
