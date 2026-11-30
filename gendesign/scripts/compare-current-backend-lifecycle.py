#!/usr/bin/env python3
"""Compare the current packaged worker and source-bound external MFEM reference."""
import argparse
import hashlib
import importlib.util
import json
import math
import os
from pathlib import Path
import platform
import signal
import statistics
import subprocess
import time
import numpy as np

R = Path(__file__).resolve().parents[1]
sha = lambda p: hashlib.sha256(p.read_bytes()).hexdigest()


def require(condition, message):
    if not condition:
        raise ValueError(message)


def load_module(name, path):
    spec = importlib.util.spec_from_file_location(name, path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def error(actual, reference):
    require(actual.shape == reference.shape and np.isfinite(actual).all() and np.isfinite(reference).all(), 'invalid field')
    scale = float(np.linalg.norm(reference))
    require(scale > 1e-20, 'zero reference scale')
    value = float(np.linalg.norm(actual - reference) / scale)
    require(math.isfinite(value) and value <= 1e-6, 'field/scalar comparison failed')
    return value


def reference_input(payload, path):
    study = payload['study']
    mesh, case = study['mesh'], study['cases'][0]
    rows = [[len(mesh['nodes_m']), len(mesh['cells']), len(case['constraints']), len(case['forces'])]]
    rows += mesh['nodes_m'] + mesh['cells']
    rows += [[v['node'], v['axis'], v['displacement_m']] for v in case['constraints']]
    rows += [[v['node'], *v['force_n']] for v in case['forces']]
    path.write_text(''.join(' '.join(format(x, '.17g') if isinstance(x, float) else str(x) for x in row) + '\n' for row in rows))


def timed(arguments, prefix):
    command = ['nice', '-n', '10', '/usr/bin/prlimit', '--as=2147483648', '--', '/usr/bin/time', '-f', '%M', '-o', str(prefix) + '.rss', *map(str, arguments)]
    started = time.perf_counter()
    with Path(str(prefix) + '.stdout').open('wb') as out, Path(str(prefix) + '.stderr').open('wb') as err:
        process = subprocess.Popen(command, stdout=out, stderr=err, start_new_session=True)
        try:
            code = process.wait(timeout=900)
        except subprocess.TimeoutExpired:
            os.killpg(process.pid, signal.SIGKILL)
            process.wait()
            raise
    require(code == 0, 'process failed: ' + str(prefix))
    return {'command': command, 'wall_seconds': time.perf_counter() - started,
            'peak_rss_kib': int(Path(str(prefix) + '.rss').read_text()), 'exit_code': code}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--output', type=Path, required=True)
    args = parser.parse_args()
    O = args.output.resolve()
    worker = R / 'outputs/stage2-research-runtime-clean-20261028/bin/gendesign-research-worker'
    verifier = R / 'target/release/examples/verify_multicase'
    C = R / 'outputs/stage2-cantilever-current-20261028'
    reference = C / 'reference'
    identities = {str(p): sha(p) for p in (worker, verifier, reference)}
    require(sha(worker) == '843d2d9b497d22393db9c401f5a8021d36339f11d2cb62c802494545c82ac443', 'current worker changed')
    require(sha(verifier) == 'c1079876bc30a92c71f2609ee49163d54580dfed22aa2f5417227a35837874f0', 'frozen verifier changed')
    build = json.loads((C / 'reference-build.json').read_text())
    require(build['status'] == 'local_reference_build_completed' and sha(reference) == build['executable_sha256'], 'reference build identity')
    require(sha(R / 'benchmarks/mfem_cantilever_fields.cpp') == build['source_sha256'], 'reference source changed')
    fixture_path = R / 'scripts/check-current-cantilever-refinement.py'
    helper_path = R / 'scripts/check-prism-fine-refinement.py'
    fixture = load_module('cantilever_fixture', fixture_path)
    helper = load_module('field_reader', helper_path)
    O.mkdir(parents=True, exist_ok=False)
    report = {'status': 'running', 'qualification': 'research_only_unqualified', 'runs': [], 'cancellation': [],
              'executable_sha256': identities, 'script_sha256': sha(Path(__file__)),
              'specification_sha256': sha(R / 'docs/benchmarks/current-backend-comparison.md'),
              'fixture_helper_sha256': sha(fixture_path), 'field_reader_sha256': sha(helper_path),
              'reference_build_sha256': sha(C / 'reference-build.json'), 'platform': platform.platform(),
              'loadavg_at_start': Path('/proc/loadavg').read_text().strip()}
    def save():
        (O / 'receipt.json').write_text(json.dumps(report, indent=2, allow_nan=False) + '\n')
    save()
    try:
        for kind in ('extension', 'bending'):
            for n in (8, 16):
                folder = O / f'{kind}-{n}'
                folder.mkdir()
                raw = (C / 'run' / str(n) / 'input.json').read_bytes()
                payload = json.loads(raw)
                mesh, case = payload['study']['mesh'], payload['study']['cases'][0]
                if kind == 'extension':
                    payload['revision_id'] = 'synthetic-uniform-traction-extension-v1'
                    case['name'] = 'extension'
                    case['constraints'] = [{'node': i, 'axis': axis, 'displacement_m': 0.0}
                                           for i, node in enumerate(mesh['nodes_m']) for axis in range(3) if node[axis] == 0.0]
                    for force in case['forces']:
                        force['force_n'] = [-force['force_n'][1], 0.0, 0.0]
                    raw = (json.dumps(payload, separators=(',', ':'), allow_nan=False) + '\n').encode()
                input_file = folder / 'input.json'
                input_file.write_bytes(raw)
                reference_input(payload, folder / 'reference.in')
                for trial in range(3):
                    trial_dir = folder / str(trial)
                    trial_dir.mkdir()
                    commands = [('worker', [worker, input_file, trial_dir / 'worker']),
                                ('reference', [reference, folder / 'reference.in', trial_dir / 'reference.u', trial_dir / 'reference.fields'])]
                    if trial % 2:
                        commands.reverse()
                    measures = {name: timed(command, trial_dir / name) for name, command in commands}
                    measures['importer'] = timed([verifier, trial_dir / 'worker', input_file, sha(input_file)], trial_dir / 'importer')
                    verified = json.loads((trial_dir / 'importer.stdout').read_text())
                    require(verified['status'] == 'verified_research_study_not_published' and verified['qualification'] == 'research_only_unqualified', 'importer scope')
                    child = trial_dir / 'worker/case-000'
                    worker_summary = json.loads((child / 'summary.json').read_text())
                    ref_summary = json.loads((trial_dir / 'reference.stdout').read_text())
                    actual = {name: helper.fields(child, name) for name in ('displacement', 'strain', 'stress')}
                    ref_fields = np.loadtxt(trial_dir / 'reference.fields').reshape(-1, 12)
                    ref_values = {'displacement': np.loadtxt(trial_dir / 'reference.u').reshape(-1, 3),
                                  'strain': ref_fields[:, :6], 'stress': ref_fields[:, 6:]}
                    metrics = {name: error(actual[name], ref_values[name]) for name in actual}
                    metrics['work'] = error(np.array([worker_summary['applied_work_j']]), np.array([ref_summary['applied_work_j']]))
                    for summary in (worker_summary, ref_summary):
                        residual = summary['free_relative_residual']
                        require(math.isfinite(residual) and 0 <= residual <= 1e-8, 'residual failed')
                    analytic = {}
                    if kind == 'extension':
                        nodes = np.array(mesh['nodes_m'])
                        u = nodes * np.array([1.0, -.3, -.3]) / 2e9
                        strain = np.tile(np.array([1.0, -.3, -.3, 0, 0, 0]) / 2e9, (len(mesh['cells']) * 8, 1))
                        stress = np.tile(np.array([1.0, 0, 0, 0, 0, 0]), (len(mesh['cells']) * 8, 1))
                        for name, values in [('worker', actual), ('reference', ref_values)]:
                            analytic[name] = {key: error(values[key], exact) for key, exact in [('displacement', u), ('strain', strain), ('stress', stress)]}
                        analytic['worker_work'] = error(np.array([worker_summary['applied_work_j']]), np.array([8 / 2e9]))
                        analytic['reference_work'] = error(np.array([ref_summary['applied_work_j']]), np.array([8 / 2e9]))
                    row = {'case': kind, 'n': n, 'trial': trial, 'order': [x[0] for x in commands], 'measurements': measures,
                           'relative_errors': metrics, 'analytic_extension_errors': analytic, 'worker_residual': worker_summary['free_relative_residual'],
                           'reference_residual': ref_summary['free_relative_residual'], 'input_sha256': sha(input_file),
                           'reference_input_sha256': sha(folder / 'reference.in'), 'worker_manifest_sha256': sha(trial_dir / 'worker/manifest.json'),
                           'reference_u_sha256': sha(trial_dir / 'reference.u'), 'reference_fields_sha256': sha(trial_dir / 'reference.fields'),
                           'worker_output_bytes': sum(p.stat().st_size for p in (trial_dir / 'worker').rglob('*') if p.is_file()),
                           'reference_output_bytes': (trial_dir / 'reference.u').stat().st_size + (trial_dir / 'reference.fields').stat().st_size}
                    report['runs'].append(row)
                    save()
                    print(kind, n, trial, 'passed', flush=True)
        cancel_dir = O / 'cancellation'
        cancel_dir.mkdir()
        payload = fixture.fixture(24)[0]
        input_file = cancel_dir / 'input.json'
        input_file.write_text(json.dumps(payload, separators=(',', ':'), allow_nan=False) + '\n')
        reference_input(payload, cancel_dir / 'reference.in')
        for trial in range(3):
            names = ('worker', 'reference') if trial % 2 == 0 else ('reference', 'worker')
            for name in names:
                folder = cancel_dir / f'{trial}-{name}'
                folder.mkdir()
                executable = worker if name == 'worker' else reference
                args = [worker, input_file, folder / 'worker'] if name == 'worker' else [reference, cancel_dir / 'reference.in', folder / 'reference.u', folder / 'reference.fields']
                command = ['nice', '-n', '10', '/usr/bin/prlimit', '--as=2147483648', '--', *map(str, args)]
                with (folder / 'stdout').open('wb') as out, (folder / 'stderr').open('wb') as err:
                    process = subprocess.Popen(command, stdout=out, stderr=err, start_new_session=True)
                    try:
                        time.sleep(.25)
                        require(process.poll() is None, 'process completed before direct-termination observation')
                        proc = Path('/proc') / str(process.pid)
                        executable_hash = sha(proc / 'exe')
                        require(executable_hash == identities[str(executable)], 'observed executable mismatch')
                        ticks = (proc / 'stat').read_text().rsplit(')', 1)[1].split()
                        cpu_ticks = int(ticks[11]) + int(ticks[12])
                        require(cpu_ticks > 0, 'no observed CPU work')
                        limits = (proc / 'limits').read_text()
                        require(next(line for line in limits.splitlines() if line.startswith('Max address space')).split()[3:5] == ['2147483648'] * 2, 'address-space cap mismatch')
                        children = {int(x) for path in (proc / 'task').glob('*/children') for x in path.read_text().split()}
                        require(not children, 'unexpected child process')
                        (folder / 'limits.txt').write_text(limits)
                        started = time.perf_counter()
                        process.send_signal(signal.SIGTERM)
                        code = process.wait(timeout=10)
                        elapsed = time.perf_counter() - started
                        require(code == -signal.SIGTERM, 'unexpected direct-termination exit')
                        require(not (folder / 'worker/manifest.json').exists() if name == 'worker' else not (folder / 'reference.u').exists(), 'success artifact before termination')
                    finally:
                        if process.poll() is None:
                            os.killpg(process.pid, signal.SIGKILL)
                            process.wait(timeout=10)
                report['cancellation'].append({'trial': trial, 'backend': name, 'command': command,
                                               'observed_proc_exe_sha256': executable_hash, 'observed_cpu_ticks': cpu_ticks,
                                               'observed_children': [], 'termination_seconds': elapsed, 'exit_code': code,
                                               'incomplete_files': [str(p.relative_to(folder)) for p in folder.rglob('*') if p.is_file()]})
                save()
        report['summary'] = {}
        for kind in ('extension', 'bending'):
            for n in (8, 16):
                rows = [r for r in report['runs'] if r['case'] == kind and r['n'] == n]
                report['summary'][f'{kind}-{n}'] = {name: {'median_wall_seconds': statistics.median(r['measurements'][name]['wall_seconds'] for r in rows),
                                                           'median_peak_rss_kib': statistics.median(r['measurements'][name]['peak_rss_kib'] for r in rows)}
                                                        for name in ('worker', 'reference', 'importer')}
                report['summary'][f'{kind}-{n}']['worker_plus_importer_median_seconds'] = statistics.median(r['measurements']['worker']['wall_seconds'] + r['measurements']['importer']['wall_seconds'] for r in rows)
        for path, identity in identities.items():
            require(sha(Path(path)) == identity, 'executable changed')
        report['binary_details'] = {}
        for name, binary in [('worker', worker), ('reference', reference), ('importer', verifier)]:
            dynamic = subprocess.check_output(['readelf', '-d', str(binary)], text=True)
            (O / (name + '-dynamic.txt')).write_text(dynamic)
            report['binary_details'][name] = {'bytes': binary.stat().st_size, 'dynamic_report_sha256': sha(O / (name + '-dynamic.txt'))}
        report.update(status='passed', loadavg_at_finish=Path('/proc/loadavg').read_text().strip(),
                      limitations=['concurrent full host CI and clean build; uncontrolled timing, not a speed ranking',
                                   'worker binary chunks and MFEM decimal files have different I/O costs',
                                   'MFEM has no equivalent product importer or packaged service in this comparison',
                                   'direct SIGTERM phase may include parsing/assembly; not service fencing or containment',
                                   'same host/kernel and synthetic fixtures; no production/CAD/material admission'])
    except Exception as exc:
        report.update(status='failed', error=str(exc))
        raise
    finally:
        save()
    print(json.dumps(report['summary'], indent=2))


if __name__ == '__main__':
    main()
