#!/usr/bin/env python3
"""Drive the real desktop "Make a part" panel end to end on a spec's mesh bodies.

Starts Xvfb, a gendesign service and the SolidCraft desktop with its control channel, inserts
the spec's STL bodies, sets two body roles by selecting a body and clicking the panel's role
buttons, loads the rest of the setup from the spec (the panel's "Load from spec" command),
then clicks Generate, Cancel, Resume and "Use this outcome" through their `gendesign:` handles,
and saves window screenshots of each panel state. Local only; nothing is uploaded.
"""
from pathlib import Path
import argparse, json, os, socket, subprocess, tempfile, time, uuid

ROOT = Path(__file__).resolve().parents[1]
W, H = 1600, 1100


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--output', type=Path, required=True)
    ap.add_argument('--spec', type=Path, default=ROOT / 'outputs/stage3-m3-20261102/nema17-mount/spec.json')
    ap.add_argument('--binary', type=Path, default=ROOT / '.work/solidcraft/target/ci/solidcraft')
    ap.add_argument('--service', type=Path, default=ROOT / 'target/release/gendesign')
    ap.add_argument('--cancel-at', type=int, default=40)
    ap.add_argument('--timeout-s', type=int, default=3 * 3600)
    ap.add_argument('--safe-mode', action='store_true', help='Use software graphics instead of the normal GPU path')
    a = ap.parse_args()
    out = a.output.resolve()
    out.mkdir(parents=True, exist_ok=True)
    spec_path = a.spec.resolve()
    spec = json.loads(spec_path.read_text())
    report = {'spec': str(spec_path), 'checks': {}, 'screenshots': [], 'clicks': []}
    procs, logs = [], []
    work = Path(os.environ.get('TMPDIR', tempfile.gettempdir()))
    with tempfile.TemporaryDirectory(prefix='gendesign-gen-ui-', dir=work) as folder:
        state = Path(folder)
        token = uuid.uuid4().hex + uuid.uuid4().hex

        def log(name):
            f = open(out / name, 'w')
            logs.append(f)
            return f
        try:
            r, w = os.pipe()
            xvfb = subprocess.Popen(['Xvfb', '-displayfd', str(w), '-screen', '0', f'{W}x{H}x24', '-nolisten', 'tcp'], pass_fds=(w,), stdout=log('xvfb.log'), stderr=subprocess.STDOUT)
            procs.append(xvfb)
            os.close(w)
            display = os.read(r, 32).decode().strip()
            os.close(r)
            assert display
            service = subprocess.Popen([str(a.service), 'serve', str(state / 'service')], stdout=log('service.log'), stderr=subprocess.STDOUT)
            procs.append(service)
            sock = state / 'service/service.sock'
            for _ in range(400):
                if sock.exists():
                    break
                time.sleep(.025)
            assert sock.exists(), 'service socket'
            with socket.socket() as s:
                s.bind(('127.0.0.1', 0))
                port = s.getsockname()[1]
            env = dict(os.environ, DISPLAY=':' + display, GENDESIGN_SOCKET=str(sock), SOLIDCRAFT_SETTINGS_DIR=str(state / 'settings'), XDG_DATA_HOME=str(state / 'data'), SOLIDCRAFT_CONTROL_TOKEN=token)

            def rpc(method, params=None):
                with socket.create_connection(('127.0.0.1', port), timeout=30) as s:
                    s.settimeout(120)
                    s.sendall((json.dumps({'id': 1, 'method': method, 'params': params or {}, 'token': token}) + '\n').encode())
                    reply = json.loads(s.makefile('rb').readline())
                if not reply.get('ok'):
                    raise RuntimeError(f'{method}: {reply}')
                return reply.get('result')

            def command(name, params=None):
                return rpc('engine.execute', {'command': name, 'params': params or {}})

            def inspect():
                return command('study.inspect')

            def settle(limit=300):
                end = time.monotonic() + limit
                while time.monotonic() < end:
                    cur = inspect()
                    if not cur.get('pending'):
                        return cur
                    time.sleep(.05)
                raise TimeoutError('study request')

            launch = [str(a.binary.resolve()), '--control', str(port)]
            if a.safe_mode:
                launch.append('--safe-mode')
            app = subprocess.Popen(launch, env=env, stdout=log('desktop.log'), stderr=subprocess.STDOUT)
            procs.insert(0, app)
            for _ in range(1200):
                assert app.poll() is None, 'desktop exited; see desktop.log'
                try:
                    rpc('ui.inspect')
                    break
                except (OSError, RuntimeError, ValueError):
                    time.sleep(.05)
            rpc('ui.resize', {'width': W, 'height': H})

            def shot(name):
                time.sleep(.6)
                p = out / f'{name}.png'
                rpc('ui.screenshot', {'path': str(p)})
                report['screenshots'].append(p.name)

            def handles(prefix='gendesign:'):
                got = rpc('ui.handles', {'prefix': prefix})
                return {h['name']: (h['x'], h['y']) for h in (got.get('handles', got) if isinstance(got, dict) else got)}

            def click(name, limit=20):
                """Click a panel control by handle, scrolling the panel until it is on screen."""
                end = time.monotonic() + limit
                while time.monotonic() < end:
                    hs = handles()
                    if name in hs:
                        x, y = hs[name]
                        if 60 < y < H - 30:
                            # Give hover and newly enabled controls a rendered frame
                            # before pressing; a move+press in the same frame can
                            # still see the preceding disabled interaction state.
                            rpc('ui.move', {'x': x, 'y': y})
                            time.sleep(.2)
                            report.setdefault('click_targets', []).append({'name': name, 'x': x, 'y': y, 'selection': rpc('ui.selection'), 'at': rpc('ui.at', {'handle': name})})
                            rpc('ui.click', {'x': x, 'y': y})
                            report['clicks'].append(name)
                            time.sleep(.3)
                            return
                        rpc('ui.scroll', {'x': W - 150, 'y': H // 2, 'delta': 300 if y < 60 else -300, 'unit': 'point'})
                    time.sleep(.2)
                raise TimeoutError(f'handle {name} not shown; seen {sorted(handles())}')

            def scroll_to(name):
                for _ in range(40):
                    hs = handles()
                    if name in hs and 60 < hs[name][1] < H - 120:
                        return
                    y = hs.get(name, (0, H * 2))[1]
                    rpc('ui.scroll', {'x': W - 150, 'y': H // 2, 'delta': 300 if y < 60 else -300, 'unit': 'point'})
                    time.sleep(.15)

            # Bodies: the spec's STLs as mesh bodies in the design.
            folder_of = spec_path.parent
            for key in ('mesh_preserve', 'mesh_obstacles'):
                for b in spec.get(key, []):
                    command('file.insert_mesh', {'path': str(folder_of / b['file'])})
            rpc('ui.view', {'view': 'iso'})
            rpc('ui.view', {'view': 'fit'})
            # The panel shows once the service is connected and a study exists.
            study = {'schema_version': 1, 'project_id': str(uuid.uuid4()), 'study_id': str(uuid.uuid4()), 'title': spec.get('name', 'part'),
                     'regions': [], 'load_cases': [], 'process_profile': {'schema_version': 1, 'provisional': True, 'printer': None, 'material': None, 'slicer': None},
                     'material_card': None, 'objective': {'kind': 'minimum_compliance', 'material_fraction': .5}, 'service_temperature_k': 293.15,
                     'load_duration_s': 0, 'build_rotation': [[1, 0, 0], [0, 1, 0], [0, 0, 1]]}
            command('study.create', {'study': study})
            for _ in range(200):
                if 'gendesign:role_keep' in handles():
                    break
                time.sleep(.1)
            shot('01-empty-setup')
            report['graphics'] = {k: rpc('ui.inspect').get(k) for k in ('renderer', 'adapter')}
            def wait_role(body, role):
                # A click is queued for a rendered frame. Keep the selection until
                # its role is committed before selecting the next body.
                end = time.monotonic() + 20
                while time.monotonic() < end:
                    setup = inspect()['study'].get('generation') or {}
                    roles = {b['body']: b['role'] for b in setup.get('bodies', [])}
                    if roles.get(body) == role:
                        return
                    time.sleep(.1)
                raise AssertionError(f'{body} role did not become {role}: {roles}')
            # Roles by clicking: select a body, then the panel's role button.
            command('select.set', {'items': [{'type': 'body', 'name': 'motor_plate'}]})
            report['first_role_selection'] = rpc('ui.selection')
            click('gendesign:role_keep')
            wait_role('motor_plate', 'preserve')
            command('select.set', {'items': [{'type': 'body', 'name': 'belt'}]})
            click('gendesign:role_keepout')
            wait_role('belt', 'obstacle')
            command('select.clear')
            setup = inspect()['study'].get('generation') or {}
            roles = {b['body']: b['role'] for b in setup.get('bodies', [])}
            report['roles_after_clicks'] = roles
            assert roles.get('motor_plate') == 'preserve' and roles.get('belt') == 'obstacle', roles
            report['checks']['role_buttons_set_roles'] = True
            shot('02-roles-clicked')
            # The rest of the setup (faces, load cases, print settings) from the spec.
            command('study.generation_from_spec', {'path': str(spec_path)})
            setup = inspect()['study']['generation']
            report['setup'] = {'bodies': len(setup['bodies']), 'faces': len(setup['faces']), 'supports': len(setup['supports']), 'load_cases': [c['name'] for c in setup['load_cases']], 'target_sf': setup.get('target_sf')}
            shot('03-setup-loaded')
            scroll_to('gendesign:generate')
            shot('04-ready-to-generate')
            # Generate: the panel captures at the spec's chord, then submits.
            click('gendesign:generate')
            job = None
            end = time.monotonic() + 600
            while time.monotonic() < end and not job:
                cur = inspect()
                job = cur.get('generation_job')
                time.sleep(.2)
            assert job, 'no generation job after Generate'
            report['job_id'] = job
            report['checks']['generate_button_captured_and_submitted'] = True

            def progress():
                return inspect().get('generation_progress') or {}

            def iteration():
                p = progress()
                return (p.get('progress') or {}).get('iteration') if isinstance(p.get('progress'), dict) else p.get('iteration')

            def job_state():
                p = progress()
                j = p.get('job') if isinstance(p.get('job'), dict) else {}
                return j.get('state') or p.get('state')

            end = time.monotonic() + 1800
            while time.monotonic() < end:
                it = iteration()
                if it is not None and it >= a.cancel_at // 2:
                    break
                time.sleep(.5)
            scroll_to('gendesign:cancel')
            shot('05-running')
            report['progress_at_running_shot'] = progress()
            while time.monotonic() < end:
                it = iteration()
                if it is not None and it >= a.cancel_at:
                    break
                time.sleep(.3)
            click('gendesign:cancel')
            end = time.monotonic() + 300
            while time.monotonic() < end and job_state() != 'cancelled':
                time.sleep(.3)
            assert job_state() == 'cancelled', progress()
            time.sleep(1.5)
            report['checks']['cancel_button_cancelled'] = True
            scroll_to('gendesign:resume')
            shot('06-cancelled')
            click('gendesign:resume')
            end = time.monotonic() + 300
            while time.monotonic() < end and job_state() not in ('running', 'queued', 'completed'):
                time.sleep(.3)
            report['checks']['resume_button_resumed'] = job_state() in ('running', 'queued', 'completed')
            end = time.monotonic() + a.timeout_s
            last_shot = time.monotonic()
            while time.monotonic() < end:
                st = job_state()
                if st in ('completed', 'failed', 'interrupted'):
                    break
                if time.monotonic() - last_shot > 240 and 'resumed_running' not in report:
                    scroll_to('gendesign:cancel')
                    shot('07-resumed-running')
                    report['resumed_running'] = progress()
                    last_shot = time.monotonic()
                time.sleep(1)
            report['final_progress'] = progress()
            assert job_state() == 'completed', progress()
            # The panel fetches the outcome itself once the job completes.
            end = time.monotonic() + 300
            while time.monotonic() < end and not (inspect().get('outcomes') or {}):
                time.sleep(.5)
            outcomes = inspect().get('outcomes') or {}
            report['outcomes'] = outcomes
            assert outcomes, 'no outcome listed'
            report['checks']['outcome_listed'] = True
            for _ in range(60):
                if any(n.startswith('gendesign:use:') for n in handles()):
                    break
                rpc('ui.scroll', {'x': W - 150, 'y': H // 2, 'delta': -300, 'unit': 'point'})
                time.sleep(.2)
            use = sorted(n for n in handles() if n.startswith('gendesign:use:'))
            assert use, 'no Use this outcome button'
            scroll_to(use[0])
            shot('08-outcome')
            before = command('inspect.measure')['body_count']
            click(use[0])
            settle(600)
            end = time.monotonic() + 600
            after = before
            while time.monotonic() < end and after <= before:
                after = command('inspect.measure')['body_count']
                time.sleep(.5)
            report['import'] = {'bodies_before': before, 'after': after}
            assert after > before, report['import']
            report['checks']['use_button_imported'] = True
            rpc('ui.view', {'view': 'fit'})
            shot('09-imported')
            command('edit.undo')
            undone = command('inspect.measure')['body_count']
            command('edit.redo')
            report['import']['after_undo'] = undone
            report['checks']['import_undo'] = undone == before
            rpc('ui.set', {'dark': False})
            shot('10-imported-light')
            report['passed'] = all(report['checks'].values())
            rpc('app.quit', {'force': True})
            app.wait(timeout=30)
        except Exception as e:  # keep the evidence of a failed run
            report['error'] = repr(e)
            report['passed'] = False
            try:
                report['failure_ui'] = rpc('ui.inspect')
                report['failure_selection'] = rpc('ui.selection')
                report['failure_handles'] = rpc('ui.handles', {'prefix': 'gendesign:'})
                rpc('ui.screenshot', {'path': str(out / 'failure.png')})
            except Exception:
                pass
        finally:
            for p in procs:
                if p.poll() is None:
                    p.terminate()
                    try:
                        p.wait(timeout=20)
                    except subprocess.TimeoutExpired:
                        p.kill()
            for f in logs:
                f.close()
    (out / 'desktop-generation-evidence.json').write_text(json.dumps(report, indent=2) + '\n')
    print(json.dumps({k: report.get(k) for k in ('passed', 'checks', 'error', 'import', 'screenshots')}, indent=2))
    return 0 if report.get('passed') else 1


if __name__ == '__main__':
    raise SystemExit(main())
