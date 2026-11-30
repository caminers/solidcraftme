#!/usr/bin/env python3
"""Exercise the headless native adapter against a real research service on Unix."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import socket
import subprocess
import sys
import time


def digest(path):
    h = hashlib.sha256()
    with path.open('rb') as f:
        for block in iter(lambda: f.read(1024 * 1024), b''):
            h.update(block)
    return h.hexdigest()


def main():
    p = argparse.ArgumentParser(description=__doc__)
    for name in ('cli', 'worker', 'host', 'output'):
        p.add_argument('--' + name, required=True, type=Path)
    args = p.parse_args()
    for name in ('cli', 'worker', 'host'):
        path = getattr(args, name)
        if not path.is_absolute() or not path.is_file() or not os.access(path, os.X_OK):
            p.error(f'--{name} must be an absolute executable file')
    if not args.output.is_absolute():
        p.error('--output must be an absolute new directory')
    args.output.mkdir()
    failure = args.output / 'failure.json'
    probe = args.output / 'probe.sock'
    try:
        with socket.socket(socket.AF_UNIX) as sock:
            sock.bind(str(probe))
    except OSError as e:
        failure.write_text(json.dumps({'status': 'environment_unavailable', 'operation': 'unix_socket_bind', 'errno': e.errno, 'message': str(e)}, indent=2) + '\n')
        print(f'Unix socket preflight failed: {e}; see {failure}', file=sys.stderr)
        return 1
    finally:
        probe.unlink(missing_ok=True)
    state = args.output / 'service'
    service_sock = state / 'service.sock'
    with (args.output / 'service.log').open('wb') as log:
        server = subprocess.Popen([str(args.cli), 'serve-research', str(state), str(args.worker)], stdout=log, stderr=subprocess.STDOUT)
        try:
            deadline = time.monotonic() + 30
            while not service_sock.exists():
                if server.poll() is not None:
                    raise RuntimeError(f'service exited with {server.returncode}')
                if time.monotonic() > deadline:
                    raise RuntimeError('service startup timed out')
                time.sleep(.1)
            env = os.environ.copy()
            env['GENDESIGN_SOCKET'] = str(service_sock)
            host_output = args.output / 'host'
            host = subprocess.run([str(args.host), str(host_output)], env=env, capture_output=True, text=True, timeout=300)
            (args.output / 'host.stdout').write_text(host.stdout)
            (args.output / 'host.stderr').write_text(host.stderr)
            if host.returncode:
                raise RuntimeError(f'host workflow exited with {host.returncode}; see host.stderr')
            result = json.loads((host_output / 'result.json').read_text())
            if result.get('qualification') != 'live_socket_headless_research_only' or result['status']['state'] != 'completed':
                raise RuntimeError('host result does not prove completion')
            if (result.get('later_revision_id') == result.get('revision_id')
                    or not result.get('later_revision_id')
                    or result['historical_summary'].get('revision_id') != result['revision_id']
                    or result['historical_field'].get('revision_id') != result['revision_id']
                    or result['historical_summary'].get('host_revision_status') != 'historical_or_changed'
                    or result['historical_field'].get('host_revision_status') != 'historical_or_changed'):
                raise RuntimeError('historical revision checks failed')
            if (not result.get('reopened_source_sha256') or not result.get('reopened_revision_id')
                    or result['reopened_revision_id'] == result['revision_id']
                    or result['reopened_summary'].get('revision_id') != result['revision_id']
                    or result['reopened_summary'].get('host_revision_status') != 'unknown'
                    or result['reopened_summary'].get('mesh_policy_status') != 'required'
                    or result['reopened_summary'].get('mesh_screen_policy', {}).get('require_rectilinear_partition') is not True
                    or result['reopened_summary'].get('cuboid_guard_status') != 'declared'
                    or result['reopened_summary'].get('cuboid_guard', {}).get('require_complete_boundary_replay') is not True
                    or result['reopened_historical_field'].get('revision_id') != result['revision_id']
                    or result['reopened_historical_field'].get('host_revision_status') != 'historical_or_changed'):
                raise RuntimeError('reopened study checks failed')
            for command, tail in [('inspect-research-jacobian', []), ('inspect-research-summary', ['service']), ('inspect-research-field', ['service', 'stress', '0'])]:
                proc = subprocess.run([str(args.cli), command, str(host_output / 'bundle'), *tail], capture_output=True, text=True, timeout=60)
                (args.output / (command + '.stdout')).write_text(proc.stdout)
                (args.output / (command + '.stderr')).write_text(proc.stderr)
                if proc.returncode:
                    raise RuntimeError(f'{command} exited with {proc.returncode}')
                inspected = json.loads(proc.stdout)
                if inspected.get('job_id') != result['job_id'] or inspected.get('revision_id') != result['revision_id'] or inspected.get('analysis_admitted') is not False:
                    raise RuntimeError(f'{command} identity or admission mismatch')
                if command == 'inspect-research-field':
                    for key in ('project_id', 'study_id', 'quantity', 'units', 'record_index', 'mesh_entity', 'values'):
                        if inspected.get(key) != result['historical_field'].get(key):
                            raise RuntimeError(f'field inspection mismatch: {key}')
            (args.output / 'run.json').write_text(json.dumps({'status': 'passed', 'scope': 'synthetic headless research workflow over Unix socket', 'project_id': result['project_id'], 'revision_id': result['revision_id'], 'job_id': result['job_id'], 'executables_sha256': {name: digest(getattr(args, name)) for name in ('cli', 'worker', 'host')}, 'limitations': ['not desktop UI acceptance', 'not physical material calibration', 'not qualified structural analysis']}, indent=2) + '\n')
            print(f'Passed; evidence: {args.output}')
            return 0
        except (OSError, RuntimeError, subprocess.TimeoutExpired, ValueError, KeyError) as e:
            failure.write_text(json.dumps({'status': 'failed', 'message': str(e)}, indent=2) + '\n')
            print(str(e), file=sys.stderr)
            return 1
        finally:
            server.terminate()
            try:
                server.wait(timeout=10)
            except subprocess.TimeoutExpired:
                server.kill()
                server.wait()


if __name__ == '__main__':
    sys.exit(main())
