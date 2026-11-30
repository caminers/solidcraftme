#!/usr/bin/env python3
"""Refine one replayed immutable prism capture with verified worker and MFEM fields."""
import argparse
import fcntl
import hashlib
import json
import os
from pathlib import Path
import shutil
import socket
import subprocess
import time

import numpy as np

ROOT = Path(__file__).resolve().parents[1]
LEVELS = (8, 16, 32, 48)
SPEC = ROOT / 'docs/benchmarks/prism-fine-refinement.md'
REF_BUILD = ROOT / 'outputs/stage2-mfem-reference-rebuild-20261027/receipt.json'


def sha(path):
    with path.open('rb') as stream:
        return hashlib.file_digest(stream, 'sha256').hexdigest()


def require(condition, message):
    if not condition:
        raise ValueError(message)


def fields(folder, quantity):
    manifest = json.loads((folder / 'manifest.json').read_bytes())
    pointer = manifest['chunked_fields'][quantity]
    path = folder / pointer['file']
    require(sha(path) == pointer['sha256'], 'field manifest digest')
    descriptor = json.loads(path.read_bytes())
    parts, offset = [], 0
    for i, chunk in enumerate(descriptor['chunks']):
        path = folder / f'{quantity}-{i:06}.bin'
        require(sha(path) == chunk['sha256'] and path.stat().st_size == chunk['bytes']
                and chunk['start_record'] == offset, 'field chunk identity/order')
        width = 3 if quantity == 'displacement' else 6
        part = np.frombuffer(path.read_bytes(), dtype='<f8').reshape(-1, width)
        parts.append(part)
        offset += len(part)
    result = np.concatenate(parts)
    require(np.isfinite(result).all(), 'nonfinite fields')
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ('seed', 'cli', 'worker', 'verifier', 'mfem', 'output'):
        parser.add_argument('--' + name, type=Path, required=True)
    parser.add_argument('--resume', action='store_true', help='resume a retained preparation failure without repeating verified levels')
    args = parser.parse_args()
    for name in ('cli', 'worker', 'verifier', 'mfem'):
        path = getattr(args, name)
        require(path.is_absolute() and path.is_file() and os.access(path, os.X_OK), name + ' must be an absolute executable')
    require(args.output.is_absolute() and len(os.fsencode(args.output / 'service/service.sock')) < 108, 'output must be an absolute short Unix socket path')
    if not args.resume:
        args.output.mkdir()
    identities = {name: sha(getattr(args, name)) for name in ('cli', 'worker', 'verifier', 'mfem')}
    report = {'status': 'failed', 'qualification': 'research_only_unqualified', 'identities': identities,
              'script_sha256': sha(Path(__file__)), 'spec_sha256': sha(SPEC), 'rows': [], 'events': []}
    suffix = ''
    if args.resume:
        previous = json.loads((args.output / 'receipt.json').read_bytes())
        require(previous['status'] == 'failed', 'resume requires a retained failed run')
        require(all(previous['identities'][name] == identities[name] for name in ('worker', 'verifier', 'mfem')), 'numerical executable changed on resume')
        require([r['divisions'] for r in previous['rows']] == list(LEVELS[:len(previous['rows'])])
                and all('reference_field_relative_l2' in r for r in previous['rows']), 'only a verified prefix can be resumed')
        # Confirm the former owner is absent; never replace a live service.
        with (args.output / 'service/service.lock').open('rb') as lock:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        count = len(previous.get('resumes', [])) + 1
        suffix = f'-resume-{count}'
        shutil.copyfile(args.output / 'receipt.json', args.output / f'receipt-before{suffix}.json')
        report = previous
        report.setdefault('resumes', []).append({'previous_identities': previous['identities'].copy(),
            'previous_script_sha256': previous['script_sha256'], 'previous_spec_sha256': previous['spec_sha256'],
            'cli_sha256': identities['cli'], 'reason': 'bounded mesh-validation response timeout remediation'})
        report.update(status='failed', identities=identities, script_sha256=sha(Path(__file__)), spec_sha256=sha(SPEC))
        report.pop('error', None)
    shutil.copyfile(SPEC, args.output / f'spec-at-execution{suffix}.md')
    shutil.copyfile(Path(__file__), args.output / f'runner-at-execution{suffix}.py')
    server = None
    log = None
    started = time.monotonic()
    def event(phase, n=None):
        value = {'phase': phase, 'divisions': n, 'elapsed_s': time.monotonic() - started, 'run': suffix or 'initial'}
        report['events'].append(value)
        print(json.dumps(value), flush=True)
    def execute(command, prefix, timeout=1800):
        proc = subprocess.run([str(x) for x in command], capture_output=True, text=True, timeout=timeout)
        prefix.with_suffix('.stdout').write_text(proc.stdout)
        prefix.with_suffix('.stderr').write_text(proc.stderr)
        require(proc.returncode == 0, 'command failed: ' + proc.stderr[-2000:])
        return json.loads(proc.stdout)
    try:
        build = json.loads(REF_BUILD.read_bytes())
        require(identities['mfem'] == build['files']['bracket-reference'], 'MFEM executable differs from retained build')
        require(sha(ROOT / 'benchmarks/mfem_cuboid_fields.cpp') == build['reference_source_sha256'], 'MFEM source differs from retained build')
        require(sha(REF_BUILD.parent / 'mfem-4.10.tar.gz') == build['files']['mfem-4.10.tar.gz'], 'MFEM archive identity mismatch')
        report['reference_build_receipt_sha256'] = sha(REF_BUILD)
        execute([args.cli, 'inspect-research-summary', args.seed, 'units'], args.output / 'seed-verification')
        seed = json.loads((args.seed / 'manifest.json').read_bytes())
        revision = seed['revision']
        def blob(key):
            path = args.seed / 'blobs' / revision[key]['digest']
            require(sha(path) == revision[key]['digest'], 'seed artifact digest')
            return path.read_bytes()
        base = args.seed / 'blobs' / seed['base_input_sha256']
        require(sha(base) == seed['base_input_sha256'], 'seed input digest')
        seed_input = json.loads(base.read_bytes())
        capture = {key: revision[key] for key in ('study', 'host_commit', 'geometry_fingerprint', 'source_units', 'source_to_analysis_scale')}
        capture.update(source={'media_type': revision['source']['media_type'], 'bytes': list(blob('source'))},
                       surface={'media_type': revision['surface']['media_type'], 'bytes': list(blob('surface'))},
                       face_map=json.loads(blob('face_map')))
        state = args.output / 'service'
        sock = state / 'service.sock'
        log = (args.output / f'service{suffix}.log').open('wb')
        server = subprocess.Popen([str(args.cli), 'serve-research', str(state), str(args.worker)], stdout=log, stderr=subprocess.STDOUT)
        def rpc(op, **params):
            with socket.socket(socket.AF_UNIX) as client:
                client.settimeout(120)
                client.connect(str(sock))
                client.sendall((json.dumps(dict(op=op, **params), separators=(',', ':')) + '\n').encode())
                reply = json.loads(client.makefile('rb').readline())
            require(reply.get('ok') is True, str(reply))
            return reply['result']
        deadline = time.monotonic() + 30
        while True:
            require(server.poll() is None and time.monotonic() < deadline, 'service startup failed')
            try:
                rpc('capabilities')
                break
            except (FileNotFoundError, ConnectionRefusedError):
                pass
            time.sleep(.02)
        if args.resume:
            captured = report['captured_revision']
            revisions = rpc('revisions', project_id=captured['study']['project_id'], study_id=captured['study']['study_id'])['revisions']
            require(captured in revisions, 'retained catalog revision missing or changed')
        else:
            captured = rpc('capture', capture=capture)
        for key in ('source', 'surface', 'face_map', 'geometry_fingerprint'):
            require(captured[key] == revision[key], 'replayed source identity changed: ' + key)
        project, new_revision = revision['study']['project_id'], captured['revision_id']
        report.update(seed_manifest_sha256=sha(args.seed / 'manifest.json'), original_revision_id=revision['revision_id'], captured_revision=captured)
        (args.output / 'capture.json').write_text(json.dumps(captured, indent=2) + '\n')
        spec = {'schema_version': 1, 'material': seed_input['study']['material'], 'surface_weld_tolerance_m': 1e-9,
                'plane_tolerance_m': 1e-9, 'moment_origin_m': [0, 0, 0], 'include_captured_cuboid_guard': True,
                'mesh_screen_policy': seed_input['mesh_screen_policy'],
                'cases': [{'name': 'units', 'load_case_name': 'load', 'support_case_name': 'support'}]}
        require(spec['mesh_screen_policy']['require_rectilinear_partition'] is True, 'seed rectilinear guard missing')
        (args.output / 'preparation-spec.json').write_text(json.dumps(spec))
        object_id = seed_input['captured_cuboid_guard']['object_id']
        for n in LEVELS:
            out = args.output / str(n)
            retained = next((r for r in report['rows'] if r['divisions'] == n), None)
            if retained:
                require(sha(out / 'input.json') == retained['input_sha256'] and sha(out / 'bundle/manifest.json') == retained['bundle_manifest_sha256'], 'retained level identity changed')
                require(json.loads((out / 'bundle/manifest.json').read_bytes())['revision'] == captured, 'retained level revision changed')
                if n == 8:
                    require(json.loads((out / 'input.json').read_bytes())['study'] == seed_input['study'], 'retained coarse arrays differ from seed')
                event('retained_level_verified', n)
                continue
            out.mkdir(exist_ok=args.resume)
            event('mesh', n)
            if args.resume and (out / 'mesh.json').exists():
                generated = json.loads((out / 'mesh-command.stdout').read_bytes())
                require(sha(out / 'mesh.json') == generated['mesh_sha256'] and generated['revision_id'] == new_revision, 'retained pending mesh identity changed')
            else:
                execute([args.cli, 'research-cuboid-mesh', sock, project, new_revision, object_id, n, n, n, out / 'mesh.json'], out / ('mesh-command' + suffix))
            preparation_seconds = None
            preparation_reused = (out / 'input.json').exists()
            if preparation_reused:
                proofs = []
                for path in out.glob('prepare-command*.stdout'):
                    if path.stat().st_size:
                        proofs.append(json.loads(path.read_bytes()))
                require(any(p.get('input_sha256') == sha(out / 'input.json') and p.get('revision_id') == new_revision for p in proofs), 'cached preparation lacks matching receipt')
                event('retained_preparation_verified', n)
            else:
                preparation_started = time.monotonic()
                execute([args.cli, 'research-prepare-cuboid', sock, project, new_revision, out / 'mesh.json', args.output / 'preparation-spec.json', out / 'input.json'], out / ('prepare-command' + suffix))
                preparation_seconds = time.monotonic() - preparation_started
            frozen = json.loads((out / 'input.json').read_bytes())
            require(frozen['revision_id'] == new_revision and frozen['captured_cuboid_guard']['require_complete_boundary_replay'] is True, 'frozen capture/guard mismatch')
            if n == 8:
                require(frozen['study'] == seed_input['study'], 'coarse replay physical arrays differ from seed')
            mesh, case = frozen['study']['mesh'], frozen['study']['cases'][0]
            nodes = np.asarray(mesh['nodes_m'])
            require(len(mesh['cells']) == n**3, 'mesh size mismatch')
            force = np.sum([f['force_n'] for f in case['forces']], axis=0)
            moment = np.sum([np.cross(nodes[f['node']], f['force_n']) for f in case['forces']], axis=0)
            require(np.linalg.norm(force - [0, -10, 0]) <= 1e-10 and np.linalg.norm(moment - [1.875, 0, -1.25]) <= 1e-12, 'load force/moment mismatch')
            expected = {(i, axis, 0.) for i, p in enumerate(nodes) if p[2] == 0 for axis in range(3)}
            require({(c['node'], c['axis'], c['displacement_m']) for c in case['constraints']} == expected
                    and len(case['constraints']) == len(expected), 'support DOFs mismatch')
            coverage_error = 0.
            for evidence in frozen['boundary_evidence']:
                for key, area in [('load_source_triangle_coverage', .09375), ('support_source_triangle_coverage', .03125)]:
                    entries = evidence[key]
                    require(len(entries) == 2 and abs(sum(x['source_area_m2'] for x in entries) - area) <= 1e-12, 'source patch area mismatch')
                    for item in entries:
                        require(item['source_area_m2'] > 0, 'zero source triangle area')
                        coverage_error = max(coverage_error, abs(item['overlap_area_m2'] / item['source_area_m2'] - 1))
            require(coverage_error <= 1e-10, 'patch coverage mismatch')
            # The same key safely resolves an uncertain prior submission outcome.
            submitted = execute([args.cli, 'research-submit', sock, project, new_revision, f'fine-{n}', out / 'input.json'], out / ('submit-command' + suffix))
            job = submitted['job_id']
            event('submitted', n)
            deadline = time.monotonic() + 1800
            while True:
                status = rpc('research_status', project_id=project, job_id=job)
                if status['state'] == 'interrupted' and (status.get('last_attempt') or {}).get('failure_kind') == 'service_restart':
                    rpc('research_retry', project_id=project, job_id=job)
                    event('retry_after_verified_service_restart', n)
                    continue
                if status['state'] == 'completed':
                    break
                require(status['state'] in ('queued', 'running') and time.monotonic() < deadline, 'job failed/timed out: ' + str(status))
                time.sleep(.5)
            event('export', n)
            bundle = out / 'bundle'
            execute([args.cli, 'research-export', sock, project, job, bundle], out / 'export-command')
            manifest = json.loads((bundle / 'manifest.json').read_bytes())
            require(manifest['revision'] == captured, 'export revision changed')
            attempt_hash = manifest['attempt_input_sha256']
            imported = execute([args.verifier, bundle / 'worker', bundle / 'blobs' / attempt_hash, attempt_hash], out / 'importer')
            require([x['case_id'] for x in imported['cases']] == ['units'], 'importer case identity')
            balance = imported['cases'][0]['global_equilibrium']
            require(balance['relative_force_imbalance'] <= 1e-6 and balance['relative_moment_imbalance'] <= 1e-6, 'global equilibrium gate')
            child = bundle / 'worker/case-000'
            summary = json.loads((child / 'summary.json').read_bytes())
            require(summary['free_relative_residual'] <= 1e-8, 'worker residual')
            u = fields(child, 'displacement')
            corner = np.flatnonzero(np.all(nodes == [.25, .125, .375], axis=1))
            require(len(corner) == 1, 'selected physical corner not unique')
            uy = float(u[corner[0], 1])
            require(np.isfinite(uy) and abs(uy) > 0 and summary['applied_work_j'] > 0, 'zero/nonfinite response scale')
            row = {'divisions': n, 'nodes': len(nodes), 'cells': n**3, 'job_id': job, 'revision_id': new_revision,
                   'input_sha256': sha(out / 'input.json'), 'bundle_manifest_sha256': sha(bundle / 'manifest.json'),
                   'force_n': force.tolist(), 'moment_nm': moment.tolist(), 'coverage_relative_error': coverage_error,
                   'fixed_dofs': len(expected), 'applied_work_j': summary['applied_work_j'], 'corner_y_m': uy,
                   'worker_residual': summary['free_relative_residual'], 'global_equilibrium': balance,
                   'preparation_elapsed_s': preparation_seconds, 'preparation_reused': preparation_reused, 'cli_sha256': identities['cli']}
            report['rows'].append(row)
            event('reference', n)
            def line(values):
                return ' '.join(format(x, '.17g') if isinstance(x, float) else str(x) for x in values) + '\n'
            text = [f"{len(nodes)} {len(mesh['cells'])} {len(case['constraints'])} {len(case['forces'])}\n"]
            text += [line(x) for x in mesh['nodes_m']] + [line(x) for x in mesh['cells']]
            text += [line([c['node'], c['axis'], c['displacement_m']]) for c in case['constraints']]
            text += [line([f['node'], *f['force_n']]) for f in case['forces']]
            (out / 'mfem.in').write_text(''.join(text))
            reference = execute([args.mfem, out / 'mfem.in', out / 'mfem.u', out / 'mfem.fields'], out / 'mfem')
            ref_u = np.loadtxt(out / 'mfem.u').reshape(-1, 3)
            ref_fields = np.loadtxt(out / 'mfem.fields').reshape(-1, 12)
            errors = {}
            for quantity, actual, target in [('displacement', u, ref_u), ('strain', fields(child, 'strain'), ref_fields[:, :6]), ('stress', fields(child, 'stress'), ref_fields[:, 6:])]:
                require(actual.shape == target.shape and np.isfinite(target).all(), 'reference field shape/nonfinite')
                norm = np.linalg.norm(target)
                require(np.isfinite(norm) and norm > 0, 'reference field norm')
                errors[quantity] = float(np.linalg.norm(actual - target) / norm)
                require(errors[quantity] <= 1e-6, 'independent field discrepancy')
            require(reference['applied_work_j'] > 0 and reference['free_relative_residual'] <= 1e-8, 'reference scale/residual')
            work_error = abs(summary['applied_work_j'] - reference['applied_work_j']) / reference['applied_work_j']
            require(work_error <= 1e-6, 'reference work discrepancy')
            row.update(reference_field_relative_l2=errors, reference_work_relative_error=work_error,
                       reference_residual=reference['free_relative_residual'], reference_input_sha256=sha(out / 'mfem.in'),
                       reference_fields_sha256=sha(out / 'mfem.fields'), reference_displacement_sha256=sha(out / 'mfem.u'))
            event('level_verified', n)
            (args.output / 'progress.json').write_text(json.dumps(report, indent=2, allow_nan=False) + '\n')
        changes = []
        for old, new in zip(report['rows'], report['rows'][1:]):
            values = {key: abs(new[key] - old[key]) / abs(new[key]) for key in ('applied_work_j', 'corner_y_m')}
            changes.append({'from': old['divisions'], 'to': new['divisions'], 'relative_changes': values, 'passed': all(x < .02 for x in values.values())})
        require(all(sha(getattr(args, name)) == value for name, value in identities.items()), 'executable changed')
        passed = all(c['passed'] for c in changes[-2:])
        report.update(status='passed' if passed else 'refinement_failed', changes=changes, last_two_refinements_passed=passed,
            limitations=['same-source replay into a new catalog revision ID', 'synthetic isotropic prism and shared discrete inputs in the reference',
                         'parsed cuboid guard does not qualify native CAD/domain or physical material', 'no peak-stress or universal convergence claim'])
        require(passed, 'last two displacement/work changes exceed unchanged 2 percent criterion')
    except Exception as error:
        report['error'] = str(error)
        raise
    finally:
        if server is not None and server.poll() is None:
            server.terminate()
            try:
                server.wait(timeout=15)
            except subprocess.TimeoutExpired:
                server.kill()
                server.wait(timeout=10)
        if log:
            log.close()
        (args.output / 'receipt.json').write_text(json.dumps(report, indent=2, allow_nan=False) + '\n')
    print(json.dumps({'status': report['status'], 'changes': report['changes']}), flush=True)


if __name__ == '__main__':
    main()
