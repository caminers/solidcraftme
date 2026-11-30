#!/usr/bin/env python3
"""Compare native mm/m expression models through actual capture and research solves."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import socket
import subprocess
import tempfile
import time
import uuid

import numpy as np

ROOT = Path(__file__).resolve().parents[1]


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def require(condition, message):
    if not condition:
        raise ValueError(message)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ('binary', 'cli', 'worker', 'output'):
        parser.add_argument('--' + name, type=Path, required=True)
    args = parser.parse_args()
    for name in ('binary', 'cli', 'worker'):
        path = getattr(args, name)
        require(path.is_absolute() and path.is_file() and os.access(path, os.X_OK), name + ' must be an absolute executable')
    require(args.output.is_absolute(), 'output must be absolute')
    args.output.mkdir()
    report = {'status': 'failed', 'qualification': 'native_unit_research_only', 'models': [], 'commands': []}
    app = service = xvfb = None
    handles = []
    identities = {name: sha(getattr(args, name)) for name in ('binary', 'cli', 'worker')}
    try:
        with tempfile.TemporaryDirectory(prefix='gd-units-') as folder:
            state = Path(folder)
            token = uuid.uuid4().hex + uuid.uuid4().hex
            def log(name):
                handle = (args.output / name).open('wb')
                handles.append(handle)
                return handle
            read, write = os.pipe()
            try:
                xvfb = subprocess.Popen(['Xvfb', '-displayfd', str(write), '-screen', '0', '1500x1000x24', '-nolisten', 'tcp'], pass_fds=(write,), stdout=log('xvfb.log'), stderr=subprocess.STDOUT)
            finally:
                os.close(write)
            try:
                display = os.read(read, 32).decode().strip()
            finally:
                os.close(read)
            require(bool(display), 'Xvfb did not start')
            service = subprocess.Popen([str(args.cli), 'serve-research', str(state / 'service'), str(args.worker)], stdout=log('service.log'), stderr=subprocess.STDOUT)
            sock = state / 'service/service.sock'
            deadline = time.monotonic() + 30
            while not sock.exists():
                require(service.poll() is None and time.monotonic() < deadline, 'service startup failed')
                time.sleep(.02)
            with socket.socket() as probe:
                probe.bind(('127.0.0.1', 0))
                port = probe.getsockname()[1]
            env = dict(os.environ, DISPLAY=':' + display, GENDESIGN_SOCKET=str(sock), SOLIDCRAFT_SETTINGS_DIR=str(state / 'settings'), XDG_DATA_HOME=str(state / 'data'), SOLIDCRAFT_CONTROL_TOKEN=token)
            app = subprocess.Popen([str(args.binary), '--safe-mode', '--control', str(port)], env=env, stdout=log('desktop.log'), stderr=subprocess.STDOUT)
            def rpc(method, params=None):
                with socket.create_connection(('127.0.0.1', port), timeout=10) as client:
                    client.settimeout(60)
                    client.sendall((json.dumps({'id': 1, 'method': method, 'params': params or {}, 'token': token}) + '\n').encode())
                    reply = json.loads(client.makefile('rb').readline())
                require(reply.get('ok') is True, str(reply))
                return reply['result']
            def command(name, params=None):
                result = rpc('engine.execute', {'command': name, 'params': params or {}})
                report['commands'].append({'command': name, 'params': params or {}, 'result': result})
                return result
            def call(name, params=None):
                result = command(name, params)
                if 'ticket' not in result:
                    return result
                deadline = time.monotonic() + 180
                while time.monotonic() < deadline:
                    current = rpc('engine.execute', {'command': 'study.inspect', 'params': {}})
                    if not current['pending']:
                        report['commands'].append({'completed': name, 'result': current['last']})
                        return current['last']
                    time.sleep(.02)
                raise TimeoutError(name)
            deadline = time.monotonic() + 60
            while True:
                require(app.poll() is None and time.monotonic() < deadline, 'desktop startup failed')
                try:
                    rpc('ui.inspect')
                    break
                except OSError:
                    time.sleep(.05)
            # This is our newly launched blank session; no user document is discarded.
            command('document.inspect', {'measure': False})
            for unit, lengths in [('mm', ['250 mm', '125 mm', '375 mm']), ('m', ['0.25 m', '0.125 m', '0.375 m'])]:
                out = args.output / unit
                out.mkdir()
                command('file.new', {'name': 'Unit specimen'})
                zero = '0 ' + unit
                command('sketch.create', {'plane': 'XY', 'name': 'Profile'})
                command('sketch.line', {'points': [[zero, zero], [lengths[0], zero], [lengths[0], lengths[1]], [zero, lengths[1]]], 'closed': True, 'ids': ['a', 'b', 'c', 'd']})
                command('sketch.finish')
                command('solid.extrude', {'distance': lengths[2], 'body_name': 'Specimen'})
                measured = command('inspect.measure')
                require(measured['body_count'] == 1 and measured['bodies'][0]['closed'] is True, 'expected one closed prism')
                body = measured['bodies'][0]
                require(abs(body['volume_mm3'] / 11718750 - 1) <= 1e-10, 'native volume mismatch')
                require(np.max(np.abs(np.array(body['bbox']['min']))) <= 1e-9
                        and np.max(np.abs(np.array(body['bbox']['max']) - [250, 125, 375])) <= 1e-9, 'native bounding box mismatch')
                faces = command('model.faces', {'body': 'Specimen'})['faces']
                require({'F2:start', 'F2:side:a'} <= {f['name'] for f in faces if f['exact'] is True}, 'named exact face missing')
                study = {'schema_version': 1, 'project_id': str(uuid.uuid4()), 'study_id': str(uuid.uuid4()), 'title': 'Synthetic unit fixture',
                    'regions': [{'name': 'support', 'body': 'Specimen', 'face': 'F2:start', 'role': 'support'}, {'name': 'load', 'body': 'Specimen', 'face': 'F2:side:a', 'role': 'load'}],
                    'load_cases': [{'name': 'support', 'region': 'support', 'force_n': [0, 0, 0], 'fixed_dofs': [True] * 3}, {'name': 'load', 'region': 'load', 'force_n': [0, -10, 0], 'fixed_dofs': [False] * 3}],
                    'process_profile': {'schema_version': 1, 'provisional': True},
                    'material_card': {'schema_version': 1, 'designation': 'synthetic unit fixture', 'family': 'other', 'sources': [{'id': 'fixture'}], 'properties': [{'data': {'kind': 'elasticity', 'model': {'symmetry': 'isotropic', 'young_modulus_pa': 2e9, 'poisson_ratio': .25}}, 'source_id': 'fixture'}]},
                    'objective': {'kind': 'minimum_compliance', 'material_fraction': .5}, 'service_temperature_k': 293.15, 'load_duration_s': 1, 'build_rotation': [[1, 0, 0], [0, 1, 0], [0, 0, 1]]}
                command('study.create', {'study': study})
                command('file.save_as', {'path': str(out / 'specimen.sc')})
                captured = call('study.capture', {'tessellation_tolerance_mm': .00025})
                require(captured['source_units'] == 'millimeter' and captured['source_to_analysis_scale'] == .001, 'native capture units changed')
                object_id = call('study.list_research_objects')['objects'][0]['object_id']
                model_dir = out
                for divisions in (2, 4, 8):
                    out = model_dir / str(divisions)
                    out.mkdir()
                    call('study.generate_research_cuboid_mesh', {'path': str(out / 'mesh.json'), 'object_id': object_id, 'divisions': [divisions] * 3})
                    spec = {'schema_version': 1, 'material': {'young_moduli_pa': [2e9] * 3, 'shear_moduli_pa': [8e8] * 3, 'poisson_ratios': [.25] * 3, 'material_to_part': [[1, 0, 0], [0, 1, 0], [0, 0, 1]]}, 'surface_weld_tolerance_m': 1e-9, 'plane_tolerance_m': 1e-9, 'moment_origin_m': [0, 0, 0], 'cases': [{'name': 'units', 'load_case_name': 'load', 'support_case_name': 'support'}]}
                    (out / 'spec.json').write_text(json.dumps(spec))
                    prepared = call('study.prepare_research_cuboid', {'mesh': str(out / 'mesh.json'), 'source': str(out / 'spec.json'), 'destination': str(out / 'input.json'), 'mesh_tolerance_m': 1e-9, 'require_rectilinear_partition': True, 'include_captured_cuboid_guard': True})
                    require(prepared['analysis_admitted'] is False and prepared['captured_cuboid_guard'] is True
                            and prepared['mesh_screen_policy']['require_rectilinear_partition'] is True, 'required guards missing')
                    frozen = json.loads((out / 'input.json').read_bytes())['study']
                    nodes = np.array(frozen['mesh']['nodes_m'])
                    require(np.max(np.abs(nodes.min(axis=0))) <= 1e-12
                            and np.max(np.abs(nodes.max(axis=0) - [.25, .125, .375])) <= 1e-12, 'SI mesh bounds wrong')
                    case = frozen['cases'][0]
                    force = np.sum([f['force_n'] for f in case['forces']], axis=0)
                    moment = np.sum([np.cross(nodes[f['node']], f['force_n']) for f in case['forces']], axis=0)
                    require(np.linalg.norm(force - [0, -10, 0]) <= 1e-10 and np.linalg.norm(moment - [1.875, 0, -1.25]) <= 1e-12, 'physical load transfer mismatch')
                    expected_fixed = {(i, axis, 0.) for i, p in enumerate(nodes) if p[2] == 0 for axis in range(3)}
                    require({(c['node'], c['axis'], c['displacement_m']) for c in case['constraints']} == expected_fixed, 'support DOF mismatch')
                    job = call('study.research_submit', {'path': str(out / 'input.json'), 'idempotency_key': uuid.uuid4().hex})['job_id']
                    deadline = time.monotonic() + 180
                    while True:
                        status = call('study.research_status', {'job_id': job})
                        if status['state'] == 'completed':
                            break
                        require(status['state'] in ('queued', 'running') and time.monotonic() < deadline, 'solve failed: ' + str(status))
                        time.sleep(.05)
                    call('study.research_export', {'path': str(out / 'bundle')})
                    check = subprocess.run([str(args.cli), 'inspect-research-summary', str(out / 'bundle'), 'units'], capture_output=True, text=True, check=True, timeout=120)
                    (out / 'verified-summary.json').write_text(check.stdout)
                    summary = json.loads(check.stdout)
                    require(summary['analysis_admitted'] is False and summary['job_id'] == job
                            and summary['revision_id'] == captured['revision_id'] and summary['summary']['free_relative_residual'] <= 1e-8, 'verified context/residual mismatch')
                    attempt = state / 'service/research-attempts' / job / str(status['generation']) / 'output'
                    shutil.copytree(attempt, out / 'worker-result')
                    for path in (out / 'worker-result').rglob('*'):
                        if path.is_file():
                            require((out / 'bundle/blobs' / sha(path)).is_file(), 'worker output not bound to exported bundle: ' + path.name)
                    report['models'].append({'unit_expressions': unit, 'divisions': divisions, 'capture': captured, 'job_id': job, 'measured': measured,
                        'force_n': force.tolist(), 'moment_nm': moment.tolist(), 'fixed_dofs': len(expected_fixed),
                        'source_sha256': sha(model_dir / 'specimen.sc'), 'input_sha256': sha(out / 'input.json'), 'bundle_manifest_sha256': sha(out / 'bundle/manifest.json')})
            comparisons = []
            for divisions in (2, 4, 8):
                a, b = (json.loads((args.output / unit / str(divisions) / 'input.json').read_bytes())['study'] for unit in ('mm', 'm'))
                require(a == b, 'converted physical study arrays differ')
                errors = {}
                for quantity in ('displacement', 'strain', 'stress'):
                    arrays = []
                    for unit in ('mm', 'm'):
                        child = args.output / unit / str(divisions) / 'worker-result/case-000'
                        descriptor = json.loads((child / (quantity + '.manifest.json')).read_bytes())
                        arrays.append(np.concatenate([np.frombuffer((child / f'{quantity}-{i:06}.bin').read_bytes(), dtype='<f8') for i in range(len(descriptor['chunks']))]))
                    require(arrays[0].shape == arrays[1].shape and np.isfinite(arrays).all(), 'field shape/nonfinite')
                    norm = np.linalg.norm(arrays[0])
                    require(norm > 0, 'zero field reference scale')
                    errors[quantity] = float(np.linalg.norm(arrays[1] - arrays[0]) / norm)
                    require(errors[quantity] <= 1e-6, 'unit field discrepancy')
                work = [json.loads((args.output / unit / str(divisions) / 'worker-result/case-000/summary.json').read_bytes())['applied_work_j'] for unit in ('mm', 'm')]
                require(abs(work[0]) > 0 and abs(work[1] - work[0]) / abs(work[0]) <= 1e-6, 'work discrepancy')
                comparisons.append({'divisions': divisions, 'field_relative_l2': errors, 'applied_work_j': work,
                                    'applied_work_relative_difference': abs(work[1] - work[0]) / abs(work[0])})
            errors = {q: max(c['field_relative_l2'][q] for c in comparisons) for q in ('displacement', 'strain', 'stress')}
            require(all(sha(getattr(args, name)) == value for name, value in identities.items()), 'executable changed')
            report.update(status='passed', comparisons=comparisons, field_relative_l2=errors, applied_work_relative_difference=max(c['applied_work_relative_difference'] for c in comparisons),
                executables_sha256=identities, script_sha256=sha(Path(__file__)), limitations=['one synthetic native prism and isotropic material',
                    'native coordinates/captures are millimetres; m is an expression input unit', 'no general 3MF unit, CAD, physical calibration or production qualification'])
    except Exception as error:
        report['error'] = str(error)
        raise
    finally:
        for proc in (app, service, xvfb):
            if proc is not None and proc.poll() is None:
                proc.terminate()
                try:
                    proc.wait(timeout=15)
                except subprocess.TimeoutExpired:
                    proc.kill()
                    proc.wait(timeout=10)
        for handle in handles:
            handle.close()
        (args.output / 'receipt.json').write_text(json.dumps(report, indent=2, allow_nan=False) + '\n')
    print(json.dumps({'status': report['status'], 'field_relative_l2': report['field_relative_l2']}))


if __name__ == '__main__':
    main()
