#!/usr/bin/env python3
"""Compare synthetic 3D rotated engineering compliance with the Rust operator."""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile
import numpy as np

ROOT = Path(__file__).resolve().parents[1]
BINARY = Path(os.environ.get('GENDESIGN_CONSTITUTIVE_PROBE', 'target/release/examples/constitutive_sweep')).resolve()
SEED = 20261026
PAIRS = ((0, 0), (1, 1), (2, 2), (0, 1), (1, 2), (2, 0))

def digest(data):
    return hashlib.sha256(data).hexdigest()

def reference(case):
    e = case['young_moduli_pa']; g = case['shear_moduli_pa']; n = case['poisson_ratios']
    c = np.diag([1/e[0], 1/e[1], 1/e[2], 1/g[0], 1/g[1], 1/g[2]])
    for i, j, v in ((0, 1, -n[0]/e[0]), (1, 2, -n[1]/e[1]), (2, 0, -n[2]/e[2])):
        c[i, j] = c[j, i] = v
    r = np.array(case['material_to_part'])
    compliance = np.zeros((6, 6))
    for col, (i, j) in enumerate(PAIRS):
        stress = np.zeros((3, 3)); stress[i, j] = stress[j, i] = 1
        local = r.T @ stress @ r
        v = np.array([local[a, b] for a, b in PAIRS])
        strain = c @ v
        tensor = np.zeros((3, 3))
        for k, (a, b) in enumerate(PAIRS):
            tensor[a, b] = tensor[b, a] = strain[k] / (1 if a == b else 2)
        rotated = r @ tensor @ r.T
        compliance[:, col] = [rotated[a, b] * (1 if a == b else 2) for a, b in PAIRS]
    return np.linalg.inv(compliance)

def main():
    rng = np.random.default_rng(SEED)
    cases = []
    for i in range(288):
        if i < 256:
            e = (10**rng.uniform(np.log10(0.5e9), np.log10(5e9), 3)).tolist()
            g = (10**rng.uniform(np.log10(0.5e9), np.log10(5e9), 3)).tolist()
            n = rng.uniform(-0.05, 0.05, 3).tolist()
        else:
            young = float(10**rng.uniform(np.log10(0.5e9), np.log10(5e9)))
            nu = float(rng.uniform(-0.5, 0.4))
            e = [young] * 3; g = [young / (2*(1+nu))] * 3; n = [nu] * 3
        q, _ = np.linalg.qr(rng.normal(size=(3, 3)))
        if np.linalg.det(q) < 0: q[:, 0] *= -1
        if i == 0: q = np.eye(3)
        if i == 1: q = np.array([[0., 0., 1.], [1., 0., 0.], [0., 1., 0.]])
        cases.append({'young_moduli_pa': e, 'shear_moduli_pa': g, 'poisson_ratios': n, 'material_to_part': q.tolist()})
    bad = [dict(cases[0], material_to_part=[[-1,0,0],[0,1,0],[0,0,1]]),
           dict(cases[0], material_to_part=[[1,0,0],[0,1,0],[0,0,2]]),
           dict(cases[0], young_moduli_pa=[0,1e9,1e9]),
           dict(cases[0], poisson_ratios=[100,100,100])]
    encoded = json.dumps(cases + bad, separators=(',', ':'), allow_nan=False).encode()
    with tempfile.TemporaryDirectory(prefix='constitutive-sweep-') as td:
        path = Path(td) / 'cases.json'; path.write_bytes(encoded)
        result = json.loads(subprocess.run([str(BINARY), str(path)], check=True, capture_output=True, text=True).stdout)
    if len(result) != len(cases) + len(bad): raise ValueError('case count mismatch')
    max_error = max_symmetry = 0.; min_eigen = float('inf')
    for case, report in zip(cases, result):
        actual = np.array(report['stiffness']); expected = reference(case)
        scale = np.max(np.abs(expected))
        max_error = max(max_error, float(np.max(np.abs(actual-expected))/scale))
        max_symmetry = max(max_symmetry, float(np.max(np.abs(actual-actual.T))/np.max(np.abs(actual))))
        min_eigen = min(min_eigen, float(np.min(np.linalg.eigvalsh((actual+actual.T)/2))))
    errors = [r.get('error') for r in result[len(cases):]]
    passed = max_error <= 1e-6 and max_symmetry <= 1e-10 and min_eigen > 0 and all(errors)
    report = {'seed':SEED, 'orthotropic_cases':256, 'isotropic_cases':32, 'invalid_cases':len(bad),
              'max_coefficient_error_scaled':max_error, 'max_symmetry_error_scaled':max_symmetry,
              'minimum_stiffness_eigenvalue_pa':min_eigen, 'invalid_refusals':errors,
              'numpy_version':np.__version__, 'input_sha256':digest(encoded),
              'script_sha256':digest(Path(__file__).read_bytes()), 'probe_source_sha256':digest((ROOT/'crates/analysis/examples/constitutive_sweep.rs').read_bytes()),
              'analysis_source_sha256':digest((ROOT/'crates/analysis/src/lib.rs').read_bytes()), 'executable_sha256':digest(BINARY.read_bytes()),
              'passed':bool(passed), 'qualification':'synthetic_numerical_evidence_only',
              'limitations':['finite sample; no universal proof', 'independent compliance rotation is not a production worker test', 'no geometry or physical calibration qualification']}
    (ROOT/'outputs/stage2-benchmarks/constitutive-matrix-sweep.json').write_text(json.dumps(report, indent=2)+'\n')
    print(json.dumps(report, indent=2))
    if not passed: raise SystemExit(1)

if __name__ == '__main__': main()
