#!/usr/bin/env python3
"""Exercise a source-bound research package in a digest-pinned clean Linux userland."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import socket
import subprocess
import time
import uuid

ROOT = Path(__file__).resolve().parents[1]


def sha(path):
    with path.open('rb') as stream:
        return hashlib.file_digest(stream, 'sha256').hexdigest()


def require(condition, message):
    if not condition:
        raise ValueError(message)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    for name in ('package', 'seed', 'output', 'verifier'):
        p.add_argument('--' + name, type=Path, required=True)
    p.add_argument('--image', required=True, help='immutable local image ID or repo@sha256 digest')
    p.add_argument('--require-sealed', action='store_true', help='require sealed ELF worker and launcher evidence')
    a = p.parse_args()
    require(a.image.startswith('sha256:') or '@sha256:' in a.image, 'image must be immutable')
    for name in ('package', 'seed', 'output', 'verifier'):
        require(getattr(a, name).is_absolute(), name + ' must be absolute')
    require(not a.output.exists(), 'output exists')
    require(len(os.fsencode(a.output / 'service/service.sock')) < 108, 'Unix socket path too long')
    a.output.mkdir()
    report = {'status': 'failed', 'analysis_admitted': False, 'image': a.image,
              'package_manifest_sha256': sha(a.package / 'manifest.json'),
              'script_sha256': sha(Path(__file__)), 'verifier_sha256': sha(a.verifier)}
    name = 'gendesign-runtime-' + uuid.uuid4().hex[:12]
    started = False

    def run(command, label, *, check=True, timeout=180):
        result = subprocess.run([str(x) for x in command], capture_output=True, timeout=timeout)
        (a.output / (label + '.stdout')).write_bytes(result.stdout)
        (a.output / (label + '.stderr')).write_bytes(result.stderr)
        if check:
            require(result.returncode == 0, label + ' exited ' + str(result.returncode))
        return result

    def execute(label, *args):
        result = run(['docker', 'exec', name, '/package/bin/gendesign', *args], label)
        return json.loads(result.stdout)

    host_socket = a.output / 'service/service.sock'
    inside_socket = '/evidence/service/service.sock'

    def live():
        state = json.loads(subprocess.check_output(['docker', 'inspect', '--format', '{{json .State}}', name]))
        return state['Running']

    def ready():
        deadline = time.monotonic() + 30
        while time.monotonic() < deadline:
            require(live(), 'container service exited')
            if host_socket.exists():
                try:
                    with socket.socket(socket.AF_UNIX) as s:
                        s.settimeout(1)
                        s.connect(str(host_socket))
                    return
                except OSError:
                    pass
            time.sleep(.1)
        raise ValueError('service readiness timeout')

    def rpc(op, **kwargs):
        with socket.socket(socket.AF_UNIX) as s:
            s.settimeout(180)
            s.connect(str(host_socket))
            s.sendall(json.dumps({'op': op, **kwargs}).encode() + b'\n')
            with s.makefile('rb') as stream:
                line = stream.readline(16 * 1024 * 1024)
        response = json.loads(line)
        require(response['ok'], str(response))
        return response['result']

    def tree(folder):
        return {str(p.relative_to(folder)): sha(p) for p in folder.rglob('*') if p.is_file()}

    try:
        run(['python3', ROOT / 'scripts/package-research-runtime.py', 'verify', a.package], 'verify-package')
        seed = json.loads((a.seed / 'manifest.json').read_bytes())
        revision = seed['revision']

        def blob(key):
            path = a.seed / 'blobs' / revision[key]['digest']
            require(sha(path) == revision[key]['digest'], 'seed blob identity')
            return path.read_bytes()

        base = a.seed / 'blobs' / seed['base_input_sha256']
        require(sha(base) == seed['base_input_sha256'], 'seed input identity')
        original = json.loads(base.read_bytes())
        capture = {k: revision[k] for k in ('study', 'host_commit', 'geometry_fingerprint',
                                           'source_units', 'source_to_analysis_scale')}
        capture.update(source={'media_type': revision['source']['media_type'], 'bytes': list(blob('source'))},
                       surface={'media_type': revision['surface']['media_type'], 'bytes': list(blob('surface'))},
                       face_map=json.loads(blob('face_map')))
        command = ['docker', 'run', '--detach', '--name', name, '--network', 'none', '--read-only',
                   '--cap-drop', 'ALL', '--security-opt', 'no-new-privileges', '--pids-limit', '128',
                   '--memory', '512m', '--cpus', '2', '--user', f'{os.getuid()}:{os.getgid()}',
                   '--mount', f'type=bind,src={a.package},dst=/package,readonly',
                   '--mount', f'type=bind,src={a.output},dst=/evidence',
                   '--tmpfs', '/tmp:rw,noexec,nosuid,size=32m',
                   '--env', 'GENDESIGN_RESEARCH_LAUNCHER=/package/bin/gendesign-research-launcher',
                   '--env', 'GENDESIGN_RESEARCH_MAX_VIRTUAL_BYTES=1073741824',
                   '--env', 'GENDESIGN_RESEARCH_MAX_CPU_SECONDS=60',
                   '--env', 'GENDESIGN_RESEARCH_MAX_FILE_BYTES=268435456',
                   a.image, '/package/bin/gendesign', 'serve-research', '/evidence/service',
                   '/package/bin/gendesign-research-worker']
        report['launch_command'] = command
        run(command, 'launch')
        started = True
        ready()
        run(['docker', 'exec', name, 'cat', '/etc/os-release'], 'os-release')
        run(['docker', 'exec', name, 'getconf', 'GNU_LIBC_VERSION'], 'glibc')
        run(['docker', 'image', 'inspect', a.image], 'image-inspect')
        run(['docker', 'inspect', name], 'container-inspect')
        captured = rpc('capture', capture=capture)
        require(all(captured[k] == revision[k] for k in ('source', 'surface', 'face_map', 'geometry_fingerprint')),
                'replayed capture identity')
        project, rev = captured['study']['project_id'], captured['revision_id']
        (a.output / 'capture.json').write_text(json.dumps(captured, indent=2) + '\n')
        spec = {'schema_version': 1, 'material': original['study']['material'],
                'surface_weld_tolerance_m': 1e-9, 'plane_tolerance_m': 1e-9,
                'moment_origin_m': [0, 0, 0], 'include_captured_cuboid_guard': True,
                'mesh_screen_policy': original['mesh_screen_policy'],
                'cases': [{'name': 'units', 'load_case_name': 'load', 'support_case_name': 'support'}]}
        (a.output / 'spec.json').write_text(json.dumps(spec))
        obj = original['captured_cuboid_guard']['object_id']
        execute('mesh', 'research-cuboid-mesh', inside_socket, project, rev, obj, 4, 4, 4, '/evidence/mesh.json')
        execute('prepare', 'research-prepare-cuboid', inside_socket, project, rev,
                '/evidence/mesh.json', '/evidence/spec.json', '/evidence/input.json')
        submitted = execute('submit', 'research-submit', inside_socket, project, rev, 'container-smoke', '/evidence/input.json')
        job = submitted['job_id']
        again = execute('submit-deduplicated', 'research-submit', inside_socket, project, rev, 'container-smoke', '/evidence/input.json')
        require(again['job_id'] == job, 'idempotency changed job')
        deadline = time.monotonic() + 120
        while True:
            status = rpc('research_status', project_id=project, job_id=job)
            if status['state'] == 'completed':
                break
            require(status['state'] in ('queued', 'running') and live() and time.monotonic() < deadline,
                    'container job failed or timeout: ' + str(status))
            time.sleep(.1)
        (a.output / 'status.json').write_text(json.dumps(status, indent=2) + '\n')
        if a.require_sealed:
            record = status['last_attempt']['worker_path_observation']
            build = json.loads((a.package / 'build-receipt.json').read_bytes())
            require(record['status'] == 'sealed_elf_snapshot' and
                    record['execution_binding'] == 'linux_sealed_memfd' and
                    record['authenticated'] is False and
                    record['sha256'] == build['binaries']['gendesign-research-worker']['sha256'] and
                    record['launcher']['sha256'] == build['binaries']['gendesign-research-launcher']['sha256'],
                    'sealed launch chain evidence missing or incorrect')
            report['sealed_worker_and_launcher'] = record

        execute('export', 'research-export', inside_socket, project, job, '/evidence/bundle')
        manifest = json.loads((a.output / 'bundle/manifest.json').read_bytes())
        require(manifest['revision'] == captured, 'bundle revision changed')
        attempt = manifest['attempt_input_sha256']
        imported = json.loads(run([a.verifier, a.output / 'bundle/worker', a.output / 'bundle/blobs' / attempt,
                                  attempt], 'importer').stdout)
        require(imported['qualification'] == 'research_only_unqualified', 'unexpected qualification')
        summary = execute('summary', 'inspect-research-summary', '/evidence/bundle', 'units')
        if a.require_sealed:
            require(summary['worker_observation_status'] == 'sealed_elf_snapshot', 'summary lost sealed scope')
        for quantity in ('displacement', 'strain', 'stress'):
            execute('field-' + quantity, 'inspect-research-field', '/evidence/bundle', 'units', quantity, 0)
        capture['study']['title'] += ' later container capture'
        try:
            rpc('capture', capture=capture)
        except ValueError as error:
            require('SOURCE_STUDY_MISMATCH' in str(error), 'unexpected capture refusal')
            (a.output / 'source-study-mismatch.txt').write_text(str(error) + '\n')
        else:
            raise ValueError('inconsistent embedded study accepted')
        later_source = json.loads(bytes(capture['source']['bytes']))
        later_source['gendesign_study'] = capture['study']
        capture['source']['bytes'] = list(json.dumps(later_source, separators=(',', ':')).encode())
        later = rpc('capture', capture=capture)
        require(later['revision_id'] != rev, 'new study capture did not change revision')
        run(['docker', 'stop', '--time', '5', name], 'stop-before-restart')
        require(not live(), 'container did not stop')
        run(['docker', 'start', name], 'restart')
        ready()
        retained = rpc('research_status', project_id=project, job_id=job)
        require(retained == status, 'completed job changed after restart')
        execute('historical-export', 'research-export', inside_socket, project, job, '/evidence/historical-bundle')
        require(tree(a.output / 'bundle') == tree(a.output / 'historical-bundle'), 'historical bytes changed')
        report.update(status='passed', job_id=job, revision_id=rev, later_revision_id=later['revision_id'],
                      input_sha256=sha(a.output / 'input.json'), bundle_manifest_sha256=sha(a.output / 'bundle/manifest.json'),
                      same_job_on_duplicate_submission=True, historical_export_identical_after_restart=True,
                      all_three_field_inspections=True, source_study_mismatch_refused=True, importer=imported,
                      limitations=['clean Ubuntu userland on the same host kernel and architecture',
                                   'one synthetic 64-cell replay; native desktop and physical calibration excluded',
                                   'container configuration is observed isolation, not a security qualification',
                                   'no clean-container compiler/build reproducibility claim'])
    except Exception as e:
        report['error'] = str(e)
        raise
    finally:
        if started:
            run(['docker', 'logs', name], 'service-log', check=False)
            run(['docker', 'inspect', name], 'final-container-inspect', check=False)
            run(['docker', 'rm', '--force', name], 'cleanup', check=False)
        shutil.copy2(Path(__file__), a.output / 'runner-at-execution.py')
        (a.output / 'receipt.json').write_text(json.dumps(report, indent=2) + '\n')
    print(json.dumps({'status': report['status'], 'job_id': report['job_id']}))


if __name__ == '__main__':
    main()
