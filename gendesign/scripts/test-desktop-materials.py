#!/usr/bin/env python3
"""Exercise custom material editing and persistence in the real desktop UI."""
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
    ap.add_argument('--output', type=Path, required=True)
    a = ap.parse_args()
    out = a.output.absolute()
    out.mkdir(parents=True, exist_ok=False)
    # Keep Unix socket paths below the platform limit even with a long evidence path.
    import tempfile
    temporary = tempfile.TemporaryDirectory(prefix="gd-material-ui-")
    state = Path(temporary.name)
    report = {'checks': {}, 'screenshots': [], 'passed': False}
    processes, logs = [], []
    token = uuid.uuid4().hex + uuid.uuid4().hex
    env = dict(os.environ)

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
                    if name not in ('gendesign:material_custom', 'gendesign:material_pla') and y > height - 160:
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
            'title': 'Custom material desktop check', 'regions': [], 'load_cases': [],
            'process_profile': {'schema_version': 1, 'provisional': True}, 'material_card': None,
            'objective': {'kind': 'minimum_compliance', 'material_fraction': .5},
            'service_temperature_k': 293.15, 'load_duration_s': 1,
            'build_rotation': [[1, 0, 0], [0, 1, 0], [0, 0, 1]],
        }})
        def enter(name, value):
            click('gendesign:material_' + name)
            rpc('ui.key', {'key': 'A', 'cmd': True})
            rpc('ui.text', {'text': value})
            time.sleep(.2)

        click('gendesign:material_menu')
        click('gendesign:material_custom')
        before = inspect()['study']
        for name, value in {'label':'PETG desktop test', 'e_xy':'1800', 'e_z':'1200',
                            'tensile_xy':'48', 'tensile_z':'18', 'nu':'0.32', 'density':'1270'}.items():
            enter(name, value)
        # Refuse bad edits before mutating the study.
        enter('density', '0')
        click('gendesign:material_apply')
        assert inspect()['study'] == before, 'invalid material changed the study'
        report['checks']['invalid_edit_preserves_study'] = True
        shot('invalid-density-refused')
        enter('density', '1270')
        click('gendesign:material_apply')
        material = inspect()['study']['generation']['material']
        expected = {'label':'PETG desktop test', 'e_xy_pa':1.8e9, 'e_z_pa':1.2e9,
                    'tensile_xy_pa':48e6, 'tensile_z_pa':18e6, 'nu':.32, 'density_kg_m3':1270}
        assert material['datasheet'] == expected, material
        assert material.get('preset') is None, material
        report['checks']['custom_values_reach_study_in_si_units'] = True
        report['material'] = material
        shot('custom-material-saved')
        saved = out / 'custom-material.solidcraft'
        command('file.save_as', {'path':str(saved)})
        click('gendesign:material_menu')
        click('gendesign:material_pla')
        assert inspect()['study']['generation']['material']['preset'] == 'pla-nominal-v1'
        report['checks']['pla_preset_restored'] = True
        reopened = out / 'reopened-material.solidcraft'
        shutil.copy2(saved, reopened)
        command('doc.open', {'path':str(reopened), 'new_tab':True})
        assert inspect()['study']['generation']['material'] == material
        report['checks']['custom_material_survives_reopen'] = True
        shot('custom-material-reopened')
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
    print(json.dumps({k: report.get(k) for k in ('passed', 'checks', 'error', 'material')}, indent=2))
    return 0 if report['passed'] else 1


if __name__ == '__main__':
    raise SystemExit(main())
