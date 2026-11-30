#!/usr/bin/env python3
"""Exercise desktop CUDA selection and actual packaged service execution locally."""
import argparse
import json
import os
from pathlib import Path
import shutil
import socket
import subprocess
import time
import uuid

ROOT = Path(__file__).resolve().parents[1]


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument('--binary', type=Path, required=True)
    ap.add_argument('--service', type=Path, required=True)
    ap.add_argument('--spec', type=Path, required=True)
    ap.add_argument('--output', type=Path, required=True)
    ap.add_argument('--before', action='store_true', help='Capture the previous panel without running CUDA')
    ap.add_argument('--expect-fallback', action='store_true')
    a = ap.parse_args()
    out = a.output.absolute()
    out.mkdir(parents=True, exist_ok=False)
    # Keep Unix socket paths below the platform limit even with a long evidence path.
    import tempfile
    temporary = tempfile.TemporaryDirectory(prefix="gd-cuda-ui-")
    state = Path(temporary.name)
    report = {'checks': {}, 'screenshots': [], 'passed': False}
    processes, logs = [], []
    token = uuid.uuid4().hex + uuid.uuid4().hex
    env = dict(os.environ)
    env.pop('GENDESIGN_CUDA_WORKER', None)
    if a.expect_fallback:
        env['GENDESIGN_CUDA_WORKER'] = str(out / 'missing-worker')

    def log(name):
        f = (out / name).open('w')
        logs.append(f)
        return f

    try:
        r, w = os.pipe()
        xvfb = subprocess.Popen(['Xvfb', '-displayfd', str(w), '-screen', '0', '1280x720x24', '-noreset', '-nolisten', 'tcp'],
                                pass_fds=(w,), stdout=log('xvfb.log'), stderr=subprocess.STDOUT)
        processes.append(xvfb)
        os.close(w)
        display = os.read(r, 32).decode().strip()
        os.close(r)
        assert display
        service = subprocess.Popen([str(a.service.resolve()), 'serve', str(state / 'service')],
                                   env=env, stdout=log('service.log'), stderr=subprocess.STDOUT)
        processes.append(service)
        sock = state / 'service/service.sock'
        for _ in range(400):
            if sock.exists():
                break
            assert service.poll() is None, 'service exited'
            time.sleep(.025)
        assert sock.exists()
        with socket.socket() as port_socket:
            port_socket.bind(('127.0.0.1', 0))
            port = port_socket.getsockname()[1]
        app_env = dict(env, DISPLAY=':' + display, GENDESIGN_SOCKET=str(sock),
                       SOLIDCRAFT_SETTINGS_DIR=str(state / 'settings'), XDG_DATA_HOME=str(state / 'data'),
                       SOLIDCRAFT_CONTROL_TOKEN=token)
        app = subprocess.Popen([str(a.binary.resolve()), '--control', str(port)], env=app_env,
                               stdout=log('desktop.log'), stderr=subprocess.STDOUT)
        processes.insert(0, app)

        def rpc(method, params=None):
            with socket.create_connection(('127.0.0.1', port), timeout=15) as connection:
                connection.settimeout(120)
                connection.sendall((json.dumps({'id': 1, 'token': token, 'method': method, 'params': params or {}}) + '\n').encode())
                reply = json.loads(connection.makefile('rb').readline())
            if not reply.get('ok'):
                raise RuntimeError(f'{method}: {reply}')
            return reply['result']

        def command(name, params=None):
            return rpc('engine.execute', {'command': name, 'params': params or {}})

        def inspect():
            return command('study.inspect')

        def handles():
            got = rpc('ui.handles', {'prefix': 'gendesign:'})
            return {h['name']: (h['x'], h['y']) for h in (got.get('handles', got) if isinstance(got, dict) else got)}

        width, height = 1280, 720

        def click(name):
            for _ in range(60):
                hs = handles()
                if name in hs:
                    x, y = hs[name]
                    if not name.startswith('gendesign:solver_') and y > height - 160:
                        rpc('ui.scroll', {'x': width - 140, 'y': height // 2, 'delta': -180, 'unit': 'point'})
                        time.sleep(.3)
                        continue
                    if 65 < y < height - 30:
                        rpc('ui.move', {'x': x, 'y': y})
                        time.sleep(.2)
                        # Scroll animation can move a target after the hover frame.
                        x, y = handles().get(name, (x, y))
                        rpc('ui.click', {'x': x, 'y': y})
                        time.sleep(.4)
                        report.setdefault('clicks', []).append({'name': name, 'x': x, 'y': y})
                        if name == 'gendesign:solver' and 'gendesign:solver_cuda' not in handles():
                            continue
                        return
                    delta = -180 if y >= height - 30 else 180
                else:
                    delta = -180
                rpc('ui.scroll', {'x': width - 140, 'y': height // 2, 'delta': delta, 'unit': 'point'})
                time.sleep(.4)
            raise AssertionError('Control not reachable: ' + name)

        def shot(name):
            time.sleep(.5)
            rpc('ui.screenshot', {'path': str(out / (name + '.png'))})
            report['screenshots'].append(name + '.png')

        for _ in range(1200):
            assert app.poll() is None, 'desktop exited'
            try:
                rpc('ui.inspect')
                break
            except (OSError, RuntimeError, ValueError):
                time.sleep(.05)
        rpc('ui.resize', {'width': width, 'height': height})
        graphics = rpc('ui.inspect')
        report['graphics'] = {k: graphics.get(k) for k in ('renderer', 'adapter')}
        command('study.create', {'study': {
            'schema_version': 1, 'project_id': str(uuid.uuid4()), 'study_id': str(uuid.uuid4()),
            'title': 'CUDA generation check', 'regions': [], 'load_cases': [],
            'process_profile': {'schema_version': 1, 'provisional': True}, 'material_card': None,
            'objective': {'kind': 'minimum_compliance', 'material_fraction': .5},
            'service_temperature_k': 293.15, 'load_duration_s': 1,
            'build_rotation': [[1, 0, 0], [0, 1, 0], [0, 0, 1]],
        }})
        if a.before:
            for _ in range(3):
                rpc('ui.scroll', {'x': width - 140, 'y': height // 2, 'delta': -180, 'unit': 'point'})
                time.sleep(.2)
            shot('before-1280x720')
            report['passed'] = True
        else:
            click('gendesign:solver')
            shot('choices-1280x720')
            click('gendesign:solver_cuda')
            assert inspect()['study']['generation']['settings']['solver'] == 'cuda'
            report['checks']['cuda_click_saved'] = True
            shot('cuda-selected-1280x720')
            command('edit.undo')
            assert 'solver' not in (inspect()['study'].get('generation') or {}).get('settings', {})
            command('edit.redo')
            assert inspect()['study']['generation']['settings']['solver'] == 'cuda'
            report['checks']['undo_redo'] = True
            # A fresh study copy must round-trip through the existing document format.
            saved = out / 'solver-choice.sc'
            command('file.save_as', {'path': str(saved)})
            command('file.new')
            assert inspect().get('study') is None
            command('doc.open', {'path': str(saved)})
            assert inspect()['study']['generation']['settings']['solver'] == 'cuda'
            report['checks']['save_reopen'] = True
            width, height = 900, 640
            rpc('ui.resize', {'width': width, 'height': height})
            click('gendesign:solver')
            shot('choices-small-900x640')
            click('gendesign:solver_auto')
            assert 'solver' not in inspect()['study']['generation'].get('settings', {})
            report['checks']['small_window_cpu_selection'] = True
            width, height = 1280, 720
            rpc('ui.resize', {'width': width, 'height': height})
            spec_path = a.spec.resolve()
            spec = json.loads(spec_path.read_text())
            for key in ('mesh_design_space', 'mesh_preserve', 'mesh_obstacles'):
                for body in spec.get(key, []):
                    command('file.insert_mesh', {'path': str(spec_path.parent / body['file'])})
            command('study.generation_from_spec', {'path': str(spec_path)})
            # Prove that the visible control, rather than a spec override, chooses CUDA.
            command('study.generation_options', {'settings': {'solver': None}})
            click('gendesign:solver')
            click('gendesign:solver_cuda')
            click('gendesign:generate')
            end = time.monotonic() + 300
            job = None
            while time.monotonic() < end:
                current = inspect()
                job = current.get('generation_job')
                work = state / 'service/generations' / (job or 'pending') / 'work'
                if job and (work / 'out/report.json').is_file():
                    break
                time.sleep(.2)
            assert job and (work / 'out/report.json').is_file(), current
            generated = json.loads((work / 'out/report.json').read_text())
            info = generated['solver_info']
            report['solver_info'] = info
            report['checks']['actual_backend'] = (
                info['cpu_rhs_solved'] > 0 and info['gpu_rhs_solved'] == 0 and info['fallback_reason'] is not None
                if a.expect_fallback else
                info['gpu_rhs_solved'] > 0 and info['cpu_rhs_solved'] == 0 and info['fallback_reason'] is None)
            report['checks']['part_written'] = generated['part']['written']
            shutil.copy2(work / 'out/report.json', out / 'generation-report.json')
            end = time.monotonic() + 120
            while time.monotonic() < end:
                hs = handles()
                uses = [n for n in hs if n.startswith('gendesign:use:')]
                if uses:
                    break
                rpc('ui.scroll', {'x': width - 140, 'y': height // 2, 'delta': -220, 'unit': 'point'})
                time.sleep(.2)
            assert uses, inspect()
            before = command('inspect.measure')['body_count']
            click(uses[0])
            end = time.monotonic() + 60
            while time.monotonic() < end and command('inspect.measure')['body_count'] <= before:
                time.sleep(.2)
            report['checks']['outcome_imported'] = command('inspect.measure')['body_count'] > before
            shot('outcome-imported')
            report['passed'] = all(report['checks'].values())
        rpc('app.quit', {'force': True})
        app.wait(timeout=30)
    except Exception as e:
        report['error'] = repr(e)
        try:
            shot('failure')
            report['handles'] = handles()
            report['study'] = inspect()
        except Exception:
            pass
    finally:
        for process in processes:
            if process.poll() is None:
                process.terminate()
                try:
                    process.wait(timeout=20)
                except subprocess.TimeoutExpired:
                    process.kill()
                    process.wait(timeout=20)
        for f in logs:
            f.close()
        temporary.cleanup()
    (out / 'result.json').write_text(json.dumps(report, indent=2) + '\n')
    print(json.dumps({k: report.get(k) for k in ('passed', 'checks', 'error', 'solver_info')}, indent=2))
    return 0 if report['passed'] else 1


if __name__ == '__main__':
    raise SystemExit(main())
