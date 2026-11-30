#!/usr/bin/env python3
"""Exercise the actual desktop with real research capture, solve and historical fields."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import socket
import statistics
import subprocess
import tempfile
import time
import uuid

ROOT = Path(__file__).resolve().parents[1]


def sha(path):
    with path.open('rb') as stream:
        return hashlib.file_digest(stream, 'sha256').hexdigest()


def require(condition, message):
    if not condition:
        raise RuntimeError(message)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ('binary', 'cli', 'worker', 'design', 'output'):
        parser.add_argument('--' + name, type=Path, required=True)
    parser.add_argument('--require-sealed', action='store_true')
    parser.add_argument('--divisions', type=int, choices=(24, 32, 48), default=24,
                        help='mesh workload; all 12 responsiveness samples must remain inside an active solve')
    args = parser.parse_args()
    for name in ('binary', 'cli', 'worker'):
        path = getattr(args, name)
        require(path.is_absolute() and path.is_file() and os.access(path, os.X_OK), name + ' must be an absolute executable')
    require(args.output.is_absolute(), 'output must be absolute')
    args.output.mkdir()
    report = {'status': 'failed', 'checks': {}, 'qualification': 'desktop_control_research_only',
              'mesh_divisions_per_axis': args.divisions, 'source_sha256': sha(args.design)}
    app = service = xvfb = None
    temporary = None
    handles = []
    try:
        temporary = tempfile.TemporaryDirectory(prefix='gd-desktop-')
        folder = temporary.name
        state = Path(folder)
        token = uuid.uuid4().hex + uuid.uuid4().hex
        def log(name):
            handle = (args.output / name).open('wb')
            handles.append(handle)
            return handle
        read, write = os.pipe()
        try:
            xvfb = subprocess.Popen(['Xvfb', '-displayfd', str(write), '-screen', '0', '1600x1100x24', '-nolisten', 'tcp'], pass_fds=(write,), stdout=log('xvfb.log'), stderr=subprocess.STDOUT)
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
        def rpc(method, params=None):
            with socket.create_connection(('127.0.0.1', port), timeout=15) as client:
                client.settimeout(60)
                client.sendall((json.dumps({'id': 1, 'method': method, 'params': params or {}, 'token': token}) + '\n').encode())
                reply = json.loads(client.makefile('rb').readline())
            require(reply.get('ok') is True, str(reply))
            return reply.get('result')
        def command(name, params=None):
            return rpc('engine.execute', {'command': name, 'params': params or {}})
        def inspect():
            return command('study.inspect')
        def call(name, params=None):
            dispatch = command(name, params)
            if 'ticket' not in dispatch:
                return dispatch
            deadline = time.monotonic() + 180
            while time.monotonic() < deadline:
                current = inspect()
                if not current['pending']:
                    return current['last']
                time.sleep(.025)
            raise TimeoutError(name)
        def launch(path, name):
            nonlocal app
            app = subprocess.Popen([str(args.binary), '--safe-mode', '--control', str(port), str(path)], env=env, stdout=log(name + '.log'), stderr=subprocess.STDOUT)
            deadline = time.monotonic() + 60
            while time.monotonic() < deadline:
                require(app.poll() is None, 'desktop exited; see ' + name + '.log')
                try:
                    if inspect().get('study'):
                        return
                except (OSError, RuntimeError, ValueError):
                    pass
                time.sleep(.05)
            raise TimeoutError('desktop startup')
        launch(args.design, 'desktop-first')
        rpc('ui.resize', {'width': 1500, 'height': 1000})
        saved = args.output / 'study.sc'
        command('file.save_as', {'path': str(saved)})
        captured = call('study.capture', {'tessellation_tolerance_mm': .00025})
        revision = captured['revision_id']
        definition = inspect()['study']
        project = definition['project_id']
        objects = call('study.list_research_objects')['objects']
        object_id = objects[0]['object_id']
        mesh, spec, input_path = (args.output / name for name in ('mesh.json', 'spec.json', 'input.json'))
        call('study.generate_research_cuboid_mesh', {'path': str(mesh), 'object_id': object_id, 'divisions': [args.divisions] * 3})
        spec.write_text(json.dumps({'schema_version': 1, 'material': {'young_moduli_pa': [2e9] * 3, 'shear_moduli_pa': [8e8] * 3, 'poisson_ratios': [.25] * 3, 'material_to_part': [[1, 0, 0], [0, 1, 0], [0, 0, 1]]}, 'surface_weld_tolerance_m': 1e-9, 'plane_tolerance_m': 1e-9, 'moment_origin_m': [0, 0, 0], 'cases': [{'name': 'desktop', 'load_case_name': 'load', 'support_case_name': 'support'}]}))
        prepared = call('study.prepare_research_cuboid', {'mesh': str(mesh), 'source': str(spec), 'destination': str(input_path), 'mesh_tolerance_m': 1e-9, 'require_rectilinear_partition': True, 'include_captured_cuboid_guard': True})
        require(prepared['analysis_admitted'] is False and prepared['revision_id'] == revision, 'preparation context mismatch')
        require(prepared.get('captured_cuboid_guard') is True
                and prepared.get('mesh_screen_policy', {}).get('require_rectilinear_partition') is True,
                'required mesh guards missing')
        job = call('study.research_submit', {'path': str(input_path), 'idempotency_key': uuid.uuid4().hex})['job_id']
        def status():
            return call('study.research_status', {'job_id': job})
        deadline = time.monotonic() + 180
        while time.monotonic() < deadline:
            current = status()
            require(current['state'] in ('queued', 'running'), 'solve ended before active observation: ' + str(current))
            attempt = state / 'service/research-attempts' / job / str(current['generation'])
            if (attempt / 'output/case-000').is_dir() and not (attempt / 'output/case-000/manifest.json').exists():
                require(current['state'] == 'running', 'case is not running')
                pid = int((attempt / 'worker.pid').read_text())
                parent = int(next(line for line in Path(f'/proc/{pid}/status').read_text().splitlines() if line.startswith('PPid:')).split()[1])
                require(parent == service.pid, 'active solver is not the service child')
                break
            time.sleep(.025)
        else:
            raise TimeoutError('active solve')
        samples = []
        report['ui_latency_ms'] = {'samples': samples}
        for _ in range(12):
            require(status()['state'] == 'running', 'worker ended before responsiveness sample')
            require(not (attempt / 'output/case-000/manifest.json').exists(), 'case ended before responsiveness sample')
            start = time.perf_counter()
            rpc('ui.inspect')
            samples.append((time.perf_counter() - start) * 1000)
            require(status()['state'] == 'running', 'worker ended during responsiveness sample')
            require(not (attempt / 'output/case-000/manifest.json').exists(), 'case ended during responsiveness sample')
        report['ui_latency_ms'] = {'samples': samples, 'p95': statistics.quantiles(samples, n=20, method='inclusive')[18]}
        require(report['ui_latency_ms']['p95'] < 250, 'UI responsiveness threshold failed')
        report['checks']['responsive_during_actual_research_solve'] = True
        rpc('ui.screenshot', {'path': str(args.output / 'running.png')})
        rpc('app.quit', {'force': True})
        app.wait(timeout=20)
        require(service.poll() is None, 'service exited with desktop')
        launch(saved, 'desktop-reopened')
        rpc('ui.resize', {'width': 1500, 'height': 1000})
        call('study.status', {'operation': 'revisions'})
        current = status()
        require(current['revision_id'] == revision and current['job_id'] == job, 'reopened context mismatch')
        deadline = time.monotonic() + 600
        while current['state'] != 'completed':
            require(current['state'] in ('running', 'queued') and time.monotonic() < deadline, 'research solve failed: ' + str(current))
            time.sleep(.1)
            current = status()
        report['checks']['close_reopen_same_research_job'] = True
        bundle = args.output / 'bundle'
        call('study.research_export', {'path': str(bundle)})
        summary = call('study.inspect_research_summary', {'path': str(bundle), 'case_id': 'desktop'})
        if args.require_sealed:
            require(summary['worker_observation_status'] == 'sealed_elf_snapshot', 'desktop summary lost sealed launch evidence')
            require(summary['worker_path_observation']['authenticated'] is False, 'false authentication claim')
            rpc('ui.click', {'x': 1300, 'y': 690})
            rpc('ui.scroll', {'x': 1400, 'y': 850, 'delta': -5000})
            rpc('ui.screenshot', {'path': str(args.output / 'summary.png')})
            report['checks']['sealed_snapshot_summary'] = True
        fields = {}
        for quantity in ('displacement', 'strain', 'stress'):
            field = call('study.inspect_research_field', {'path': str(bundle), 'case_id': 'desktop', 'quantity': quantity, 'record_index': 0})
            require(summary['job_id'] == job and field['revision_id'] == revision and summary['analysis_admitted'] is False, 'result context mismatch')
            independent = subprocess.run([str(args.cli), 'inspect-research-field', str(bundle), 'desktop', quantity, '0'], capture_output=True, text=True, check=True, timeout=180)
            (args.output / ('independent-' + quantity + '.json')).write_text(independent.stdout)
            checked = json.loads(independent.stdout)
            require(all(checked[k] == field[k] for k in ('values', 'mesh_entity', 'units', 'job_id', 'revision_id')), 'independent field mismatch: ' + quantity)
            fields[quantity] = field
        report['fields'] = fields
        report['checks']['desktop_export_summary_and_field_verified'] = True
        if not args.require_sealed:
            rpc('ui.click', {'x': 1300, 'y': 690})
        rpc('ui.scroll', {'x': 1400, 'y': 850, 'delta': -5000})
        rpc('ui.screenshot', {'path': str(args.output / 'field.png')})
        definition['title'] += ' changed'
        command('study.edit', {'study': definition})
        later = call('study.capture', {'tessellation_tolerance_mm': .00025})
        require(later['revision_id'] != revision, 'capture did not change revision')
        status()
        historical = call('study.inspect_research_field', {'path': str(bundle), 'case_id': 'desktop', 'quantity': 'stress', 'record_index': 0})
        require(historical['host_revision_status'] == 'historical_or_changed' and historical['values'] == field['values'], 'historical field changed or mislabeled')
        historical_bundle = args.output / 'historical-bundle'
        call('study.research_export', {'path': str(historical_bundle)})
        def identities(folder):
            return {str(p.relative_to(folder)): sha(p) for p in folder.rglob('*') if p.is_file()}
        require(identities(bundle) == identities(historical_bundle), 'historical export bytes changed')
        report['checks']['historical_field_and_exact_export'] = True
        call('study.inspect_research_field', {'path': str(bundle), 'case_id': 'desktop', 'quantity': 'stress', 'record_index': 0})
        rpc('ui.screenshot', {'path': str(args.output / 'historical.png')})
        report.update(status='passed', project_id=project, revision_id=revision, later_revision_id=later['revision_id'], job_id=job, summary=summary, field=field, historical_field=historical, bundle_manifest_sha256=sha(bundle / 'manifest.json'), executables_sha256={name: sha(getattr(args, name)) for name in ('binary', 'cli', 'worker')}, script_sha256=sha(Path(__file__)), limitations=['control-channel interaction, not manual pointer acceptance', 'Xvfb/Linux only', 'synthetic material and fixture', 'no CAD/boundary or physical qualification', 'analysis_admitted remains false'])
    except Exception as error:
        report['status'] = 'failed'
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
        cleanup_error = None
        if temporary is not None:
            try:
                temporary.cleanup()
            except OSError as error:
                cleanup_error = error
                report['status'] = 'failed'
                report['error'] = 'temporary state cleanup: ' + str(error)
        (args.output / 'receipt.json').write_text(json.dumps(report, indent=2, allow_nan=False) + '\n')
        if cleanup_error is not None:
            raise cleanup_error
    print(json.dumps({'status': report['status'], 'checks': report['checks']}))


if __name__ == '__main__':
    main()
