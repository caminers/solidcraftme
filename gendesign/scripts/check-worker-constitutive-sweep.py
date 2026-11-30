#!/usr/bin/env python3
"""Recover constitutive matrices from packaged-worker fields; research evidence only."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import runpy
import subprocess

import numpy as np

ROOT = Path(__file__).resolve().parents[1]
REFERENCE = ROOT / 'scripts/compare-constitutive-sweep.py'
PRIOR = ROOT / 'outputs/stage2-benchmarks/constitutive-matrix-sweep.json'
SPEC = ROOT / 'docs/benchmarks/worker-constitutive-sweep.md'
AMPLITUDE = 1e-6
PAIRS = ((0, 0), (1, 1), (2, 2), (0, 1), (1, 2), (2, 0))
NODES = np.array([[0, 0, 0], [1, 0, 0], [1, 1, 0], [0, 1, 0],
                  [0, 0, 1], [1, 0, 1], [1, 1, 1], [0, 1, 1]], dtype=float)


def sha(path):
    with path.open('rb') as stream:
        return hashlib.file_digest(stream, 'sha256').hexdigest()


def encoded(value):
    return json.dumps(value, separators=(',', ':'), allow_nan=False).encode()


def require(condition, message):
    if not condition:
        raise ValueError(message)


def samples():
    rng = np.random.default_rng(20261026)
    result = []
    for index in range(288):
        if index < 256:
            e = (10**rng.uniform(np.log10(.5e9), np.log10(5e9), 3)).tolist()
            g = (10**rng.uniform(np.log10(.5e9), np.log10(5e9), 3)).tolist()
            n = rng.uniform(-.05, .05, 3).tolist()
        else:
            young = float(10**rng.uniform(np.log10(.5e9), np.log10(5e9)))
            nu = float(rng.uniform(-.5, .4))
            e, g, n = [young] * 3, [young / (2 * (1 + nu))] * 3, [nu] * 3
        q, _ = np.linalg.qr(rng.normal(size=(3, 3)))
        if np.linalg.det(q) < 0:
            q[:, 0] *= -1
        if index == 0:
            q = np.eye(3)
        if index == 1:
            q = np.array([[0., 0., 1.], [1., 0., 0.], [0., 1., 0.]])
        result.append({'young_moduli_pa': e, 'shear_moduli_pa': g,
                       'poisson_ratios': n, 'material_to_part': q.tolist()})
    bad = [dict(result[0], material_to_part=[[-1, 0, 0], [0, 1, 0], [0, 0, 1]]),
           dict(result[0], material_to_part=[[1, 0, 0], [0, 1, 0], [0, 0, 2]]),
           dict(result[0], young_moduli_pa=[0, 1e9, 1e9]),
           dict(result[0], poisson_ratios=[100, 100, 100])]
    return result, bad


def field(folder, manifest, quantity, shape):
    pointer = manifest['chunked_fields'][quantity]
    path = folder / pointer['file']
    require(sha(path) == pointer['sha256'], 'field manifest digest')
    descriptor = json.loads(path.read_bytes())
    require(descriptor['quantity'] == quantity and descriptor['case_id'] == manifest['case_id'], 'field identity')
    parts, offset = [], 0
    for index, chunk in enumerate(descriptor['chunks']):
        path = folder / f'{quantity}-{index:06}.bin'
        require(sha(path) == chunk['sha256'] and path.stat().st_size == chunk['bytes']
                and chunk['start_record'] == offset, 'field chunk identity/order')
        values = np.frombuffer(path.read_bytes(), dtype='<f8').reshape(-1, shape[1])
        parts.append(values)
        offset += len(values)
    values = np.concatenate(parts)
    require(values.shape == shape and np.isfinite(values).all(), 'field shape/nonfinite')
    return values


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ('worker', 'verifier', 'output'):
        parser.add_argument('--' + name, type=Path, required=True)
    args = parser.parse_args()
    for name in ('worker', 'verifier'):
        path = getattr(args, name)
        require(path.is_absolute() and path.is_file() and os.access(path, os.X_OK), name + ' must be an absolute executable')
    args.output.mkdir()
    identities = {name: sha(getattr(args, name)) for name in ('worker', 'verifier')}
    identities.update(reference=sha(REFERENCE), prior=sha(PRIOR), spec=sha(SPEC), script=sha(Path(__file__)))
    report = {'status': 'failed', 'qualification': 'research_only_unqualified', 'identities': identities,
              'seed': 20261026, 'numpy_version': np.__version__, 'materials': [], 'refusals': []}
    try:
        materials, bad = samples()
        source = args.output / 'samples.json'
        source.write_bytes(encoded(materials + bad))
        require(sha(source) == json.loads(PRIOR.read_bytes())['input_sha256'], 'sample identity differs from earlier library sweep')
        report['samples_sha256'] = sha(source)
        valid_materials = materials + [dict(materials[0], material_to_part=[[0, -1, 0], [1, 0, 0], [0, 0, 1]])]
        reference = runpy.run_path(str(REFERENCE))['reference']
        cases, prescribed = [], []
        for index, (i, j) in enumerate(PAIRS):
            gradient = np.zeros((3, 3))
            gradient[i, j] = gradient[j, i] = AMPLITUDE / (1 if i == j else 2)
            u = NODES @ gradient.T
            prescribed.append(u)
            cases.append({'name': f'basis-{index}', 'constraints': [
                {'node': node, 'axis': axis, 'displacement_m': float(u[node, axis])}
                for node in range(8) for axis in range(3)], 'forces': []})
        for index, material in enumerate(valid_materials + bad):
            folder = args.output / f'material-{index:03}'
            folder.mkdir()
            inp, out = folder / 'input.json', folder / 'result'
            inp.write_bytes(encoded({'schema_version': 1, 'revision_id': 'synthetic-constitutive-worker',
                'source_surface_sha256': '1' * 64, 'process_sha256': '2' * 64, 'experimental_unqualified': True,
                'study': {'schema_version': 1, 'mesh': {'nodes_m': NODES.tolist(), 'cells': [list(range(8))]},
                          'material': material, 'cases': cases}}))
            worker = subprocess.run([str(args.worker), str(inp), str(out)], capture_output=True, timeout=60)
            (folder / 'worker.stdout').write_bytes(worker.stdout)
            (folder / 'worker.stderr').write_bytes(worker.stderr)
            if index >= len(valid_materials):
                expected = ('FRAME_NOT_RIGHT_HANDED', 'FRAME_NOT_ORTHONORMAL', 'ELASTIC_CONSTANT_INVALID',
                            'ELASTIC_NOT_POSITIVE_DEFINITE_OR_ILL_CONDITIONED')[index - len(valid_materials)]
                require(worker.returncode != 0 and not (out / 'manifest.json').exists()
                        and expected in worker.stderr.decode(), 'invalid sample not refused')
                report['refusals'].append({'sample': index, 'input_sha256': sha(inp), 'error': expected, 'exit_code': worker.returncode})
                continue
            require(worker.returncode == 0, f'material {index}: worker failed: {worker.stderr.decode()}')
            verifier = subprocess.run([str(args.verifier), str(out), str(inp), sha(inp)], capture_output=True, timeout=60)
            (folder / 'verifier.stdout').write_bytes(verifier.stdout)
            (folder / 'verifier.stderr').write_bytes(verifier.stderr)
            require(verifier.returncode == 0, f'material {index}: verifier failed: {verifier.stderr.decode()}')
            verified = json.loads(verifier.stdout)
            require([c['case_id'] for c in verified['cases']] == [c['name'] for c in cases], 'verified case set/order')
            expected_matrix = reference(material)
            closed = None
            if 256 <= index < 288:
                young, nu = material['young_moduli_pa'][0], material['poisson_ratios'][0]
                mu, lame = young / (2 * (1 + nu)), young * nu / ((1 + nu) * (1 - 2 * nu))
                closed = np.diag([2 * mu] * 3 + [mu] * 3)
                closed[:3, :3] += lame
            matrix, results = np.zeros((6, 6)), []
            top = json.loads((out / 'manifest.json').read_bytes())
            require(top['input_sha256'] == sha(inp) and len(top['cases']) == 6, 'study input/case identity')
            for column, entry in enumerate(top['cases']):
                child = out / entry['directory']
                require(entry['name'] == cases[column]['name'] and sha(child / 'manifest.json') == entry['manifest_sha256'], 'case identity')
                manifest = json.loads((child / 'manifest.json').read_bytes())
                strain = np.eye(6)[column] * AMPLITUDE
                # Closed-form isotropy supplies exact known zeros even when a
                # floating-point rotation leaves tiny reference cross terms.
                stress = (closed if closed is not None else expected_matrix) @ strain
                expected = {'displacement': prescribed[column], 'strain': np.tile(strain, (8, 1)), 'stress': np.tile(stress, (8, 1))}
                errors, zeros = {}, {}
                for quantity, target in expected.items():
                    actual = field(child, manifest, quantity, target.shape)
                    norm = np.linalg.norm(target)
                    require(np.isfinite(norm) and norm > 0, 'zero/nonfinite reference norm')
                    error = float(np.linalg.norm(actual - target) / norm)
                    require(np.isfinite(error) and error <= 1e-6, f'{index}/{column}/{quantity}: field error {error}')
                    errors[quantity] = error
                    mask = target == 0
                    zero = float(np.max(np.abs(actual[mask]))) if mask.any() else 0.
                    require(zero <= (1e-6 if quantity == 'stress' else 1e-12), 'known-zero absolute tolerance')
                    zeros[quantity] = zero
                    if quantity == 'stress':
                        matrix[:, column] = actual.mean(axis=0) / AMPLITUDE
                require(sha(child / 'summary.json') == manifest['summary_sha256'], 'summary identity')
                summary = json.loads((child / 'summary.json').read_bytes())
                energy = float(.5 * strain @ expected_matrix @ strain)
                require(energy > 0 and summary['strain_energy_j'] > 0, 'nonpositive energy')
                energy_error = abs(summary['strain_energy_j'] - energy) / energy
                work_error = abs(summary['constraint_work_j'] - 2 * energy) / (2 * energy)
                balance = verified['cases'][column]['global_equilibrium']
                require(energy_error <= 1e-6 and work_error <= 1e-6 and summary['free_relative_residual'] <= 1e-8
                        and balance['relative_force_imbalance'] <= 1e-6 and balance['relative_moment_imbalance'] <= 1e-6,
                        'energy/residual/equilibrium failed')
                results.append({'case': entry['name'], 'relative_l2': errors, 'known_zero_max_absolute': zeros,
                    'relative_energy_error': energy_error, 'relative_constraint_work_error': work_error,
                    'free_relative_residual': summary['free_relative_residual'], 'global_equilibrium': balance})
            coefficient_error = float(np.max(np.abs(matrix - expected_matrix)) / np.max(np.abs(expected_matrix)))
            symmetry = float(np.max(np.abs(matrix - matrix.T)) / np.max(np.abs(matrix)))
            minimum = float(np.linalg.eigvalsh((matrix + matrix.T) / 2).min())
            np.linalg.cholesky(np.linalg.inv((matrix + matrix.T) / 2))
            require(coefficient_error <= 1e-6 and symmetry <= 1e-10 and minimum > 0, 'matrix gates')
            isotropic_error = None
            if closed is not None:
                isotropic_error = float(np.max(np.abs(matrix - closed)) / np.max(np.abs(closed)))
                require(isotropic_error <= 1e-6, 'closed-form isotropic limit failed')
            kind = 'orthotropic' if index < 256 else ('isotropic' if index < 288 else 'supplemental_quarter_turn')
            report['materials'].append({'sample': index, 'kind': kind,
                'input_sha256': sha(inp), 'result_manifest_sha256': sha(out / 'manifest.json'), 'coefficient_error_scaled': coefficient_error,
                'symmetry_error_scaled': symmetry, 'minimum_stiffness_eigenvalue_pa': minimum, 'compliance_cholesky': 'passed',
                'isotropic_closed_form_error_scaled': isotropic_error, 'cases': results})
        require(all(sha(getattr(args, name)) == digest for name, digest in identities.items() if name in ('worker', 'verifier')), 'executable changed')
        require(len(report['materials']) == 289 and len(report['refusals']) == 4, 'incomplete sweep')
        report.update(status='passed', orthotropic_materials=256, isotropic_materials=32, supplemental_quarter_turn_materials=1, valid_case_count=1734,
            limitations=['fully prescribed affine one-cell cases; free-interior solves covered separately',
                          'NumPy reference uses floating-point arithmetic; finite sample, not universal proof',
                          'importer shares project libraries', 'no production selection, CAD/boundary, refinement or physical qualification'])
    except Exception as error:
        report['error'] = str(error)
        raise
    finally:
        (args.output / 'receipt.json').write_text(json.dumps(report, indent=2, allow_nan=False) + '\n')
    print(json.dumps({'status': report['status'], 'valid_cases': report['valid_case_count'], 'refusals': len(report['refusals'])}))


if __name__ == '__main__':
    main()
