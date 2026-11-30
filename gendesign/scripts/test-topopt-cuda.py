#!/usr/bin/env python3
"""Bounded CUDA research parity/rejection harness; Python standard library only."""
import argparse
import hashlib
import json
import math
import pathlib
import shutil
import statistics
import struct
import subprocess
import time

ROOT = pathlib.Path(__file__).resolve().parents[1]


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--worker', type=pathlib.Path, required=True)
    parser.add_argument('--fixture', type=pathlib.Path,
                        default=ROOT / 'target/release/examples/cuda_fixture')
    parser.add_argument('--output', type=pathlib.Path, required=True)
    parser.add_argument('--repeats', type=int, default=3)
    args = parser.parse_args()
    if not 2 <= args.repeats <= 10:
        parser.error('repeats must be between 2 and 10')
    worker, fixture, out = (p.resolve() for p in
                            (args.worker, args.fixture, args.output))
    out.mkdir(parents=True, exist_ok=False)
    report = {'status': 'running', 'analysis_admitted': False, 'cases': [],
              'commands': [], 'negative_controls': [], 'sources': {},
              'thresholds': {'operator_energy_inverse_l2': 1e-12,
                             'displacement_l2': 1e-6, 'compliance': 1e-7,
                             'cpu_true_residual': 1.1e-9, 'work_energy': 1e-7}}

    def run(command, name, success=True):
        command = [str(x) for x in command]
        start = time.perf_counter()
        result = subprocess.run(command, cwd=ROOT, capture_output=True,
                                text=True, timeout=300)
        duration = time.perf_counter() - start
        (out / (name + '.log')).write_text(result.stdout + result.stderr)
        report['commands'].append({'argv': command, 'exit_code': result.returncode,
                                   'wall_seconds': duration, 'log': name + '.log'})
        if (result.returncode == 0) != success:
            raise RuntimeError(f'{name}: unexpected exit {result.returncode}')
        return result.stdout

    def load(path):
        def reject(value):
            raise ValueError(f'nonfinite JSON: {value}')
        return json.loads(path.read_text(), parse_constant=reject)

    try:
        for path in [worker, fixture, ROOT / 'benchmarks/topopt-cuda/worker.cu',
                     ROOT / 'crates/topopt/examples/cuda_fixture.rs',
                     ROOT / 'scripts/test-topopt-cuda.py',
                     ROOT / 'benchmarks/topopt-cuda/README.md']:
            report['sources'][str(path)] = digest(path)
        report['device'] = run(['nvidia-smi', '--query-gpu=name,driver_version,memory.total,compute_cap',
                                '--format=csv,noheader'], 'device').strip()
        report['cuda_compiler'] = run(['/usr/local/cuda-13.0/bin/nvcc', '--version'], 'nvcc')
        for index, (dims, contrast) in enumerate([
                ((8, 4, 3), 1e-3), ((16, 8, 4), 1e-6), ((32, 12, 8), 1e-3)]):
            fixtures, gpu_stats, cpu_times, gpu_times, hashes = [], [], [], [], []
            for repeat in range(args.repeats):
                label = f'case-{index}-repeat-{repeat}'
                source = out / (label + '-cpu')
                target = out / (label + '-gpu')
                run([fixture, *dims, contrast, source], label + '-export')
                fixtures.append(digest(source / 'input.bin'))
                run([worker, source / 'input.bin', target], label + '-worker')
                verification = json.loads(run([fixture, '--verify', source, target],
                                               label + '-verify'))
                if verification['status'] != 'passed':
                    raise RuntimeError('verification did not pass')
                reference, stats = load(source / 'reference.json'), load(target / 'stats.json')
                gpu_stats.append({'stats': stats, 'verification': verification})
                # Only nonzero-load cases, matched initial vectors; cold extra CPU solve excluded.
                cpu_times.append(sum(c['solve_seconds'] for c in reference['cases'][:2]))
                gpu_times.append(sum(c['solve_seconds'] for c in stats['cases'][:2]))
                hashes.append([digest(target / f'solution-{i}.bin') for i in range(3)])
            if len(set(fixtures)) != 1 or any(h != hashes[0] for h in hashes):
                raise RuntimeError('repeat input or GPU solution bytes differ')
            report['cases'].append({'grid': dims, 'minimum_scale': contrast,
                                    'input_sha256': fixtures[0], 'gpu_solution_sha256': hashes[0],
                                    'same_build_repeat_bytes_identical': True,
                                    'cpu_four_thread_solve_seconds': cpu_times,
                                    'gpu_solve_seconds': gpu_times,
                                    'median_solve_cpu_over_gpu': statistics.median(cpu_times) / statistics.median(gpu_times),
                                    'runs': gpu_stats})
            print(f'Passed {dims}, contrast {contrast}, {args.repeats} repeats', flush=True)

        source = out / 'case-0-repeat-0-cpu'
        raw = (source / 'input.bin').read_bytes()
        nx, ny, nz = struct.unpack_from('<QQQ', raw, 8)
        cells, dofs = nx * ny * nz, 3 * (nx + 1) * (ny + 1) * (nz + 1)
        scale_offset, mask_offset = 56 + 576 * 8, 56 + 576 * 8 + cells * 8
        rhs_offset = mask_offset + dofs + dofs * 8
        controls = {'bad-magic': (0, b'X'), 'oversized-grid': (8, struct.pack('<Q', 129)),
                    'nonfinite-scale': (scale_offset, struct.pack('<d', math.nan)),
                    'invalid-mask': (mask_offset, b'\x02'),
                    'fixed-rhs': (rhs_offset, struct.pack('<d', 1.0))}
        malformed = {'truncated': raw[:-1], 'trailing': raw + b'X'}
        for name, (offset, value) in controls.items():
            malformed[name] = raw[:offset] + value + raw[offset + len(value):]
        for name, value in malformed.items():
            path, target = out / (name + '.bin'), out / (name + '-gpu')
            path.write_bytes(value)
            run([worker, path, target], name, success=False)
            if (target / 'stats.json').exists():
                raise RuntimeError(f'{name}: malformed input produced stats')
            report['negative_controls'].append(name)
        existing = out / 'existing'
        existing.mkdir()
        marker = existing / 'marker'
        marker.write_text('preserve')
        run([worker, source / 'input.bin', existing], 'existing-destination', success=False)
        if marker.read_text() != 'preserve' or len(list(existing.iterdir())) != 1:
            raise RuntimeError('existing destination modified')
        report['negative_controls'].append('existing-destination')
        corrupt = out / 'corrupt-solution'
        shutil.copytree(out / 'case-0-repeat-0-gpu', corrupt)
        solution = corrupt / 'solution-0.bin'
        damaged = bytearray(solution.read_bytes())
        struct.pack_into('<d', damaged, 0, 1.0)  # clamped DOF must remain exactly zero
        solution.write_bytes(damaged)
        run([fixture, '--verify', source, corrupt], 'corrupt-solution', success=False)
        report['negative_controls'].append('corrupt-solution')
        # Exercise independent residual/parity checks beyond the fixed-DOF guard.
        shutil.copyfile(out / 'case-0-repeat-0-gpu/solution-0.bin', solution)
        damaged = bytearray(solution.read_bytes())
        struct.pack_into('<d', damaged, 3 * 8, 1.0)  # x component of first free node
        solution.write_bytes(damaged)
        run([fixture, '--verify', source, corrupt], 'corrupt-free-solution', success=False)
        report['negative_controls'].append('corrupt-free-solution')
        shutil.copyfile(out / 'case-0-repeat-0-gpu/solution-0.bin', solution)
        corrupt_stats = load(corrupt / 'stats.json')
        corrupt_stats['cases'][0]['true_relative_residual'] = 0.01
        (corrupt / 'stats.json').write_text(json.dumps(corrupt_stats))
        run([fixture, '--verify', source, corrupt], 'false-residual-receipt', success=False)
        report['negative_controls'].append('false-residual-receipt')
        nonconverging = bytearray(raw)
        struct.pack_into('<Q', nonconverging, 40, 1)
        path, target = out / 'iteration-limit.bin', out / 'iteration-limit-gpu'
        path.write_bytes(nonconverging)
        run([worker, path, target], 'iteration-limit', success=False)
        if 'PCG_NOT_CONVERGED' not in (out / 'iteration-limit.log').read_text():
            raise RuntimeError('iteration-limit did not reach nonconvergence check')
        report['negative_controls'].append('iteration-limit')
        report['status'] = 'passed'
    except Exception as error:
        report['status'], report['error'] = 'failed', str(error)
        raise
    finally:
        (out / 'report.json').write_text(json.dumps(report, indent=2, allow_nan=False) + '\n')


if __name__ == '__main__':
    main()
