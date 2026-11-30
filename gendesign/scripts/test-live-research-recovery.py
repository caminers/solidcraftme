#!/usr/bin/env python3
"""Exercise real research socket-server startup recovery and solver cancellation."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import select
import signal
import socket
import subprocess
import time

ROOT = Path(__file__).resolve().parents[1]


def sha(path):
    with path.open('rb') as stream:
        return hashlib.file_digest(stream, 'sha256').hexdigest()


def require(condition, message):
    if not condition:
        raise RuntimeError(message)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--cli', type=Path, required=True)
    parser.add_argument('--worker', type=Path, required=True)
    parser.add_argument('--bundle', type=Path, required=True)
    parser.add_argument('--case', type=Path, default=ROOT / 'outputs/stage2-benchmarks/native-six-conservative-case.json')
    parser.add_argument('--output', type=Path, required=True)
    parser.add_argument('--require-sealed', action='store_true')
    args = parser.parse_args()
    for name in ('cli', 'worker'):
        path = getattr(args, name)
        require(path.is_absolute() and path.is_file() and os.access(path, os.X_OK), name + ' must be an absolute executable')
    require(args.output.is_absolute(), 'output must be absolute')
    require(len(os.fsencode(args.output / 'service/service.sock')) < 108,
            'output path is too long for a Linux Unix socket')
    args.output.mkdir()
    state = args.output / 'service'
    sock = state / 'service.sock'
    server = None
    handles, pidfds = [], []
    report = {'status': 'failed', 'checks': {}, 'qualification': 'research_only_unqualified'}

    def rpc(op, **params):
        with socket.socket(socket.AF_UNIX) as client:
            client.settimeout(60)
            client.connect(str(sock))
            client.sendall(json.dumps(dict(op=op, **params), separators=(',', ':')).encode() + b'\n')
            reply = json.loads(client.makefile('rb').readline())
        require(reply.get('ok') is True, str(reply))
        return reply['result']

    def start(index):
        nonlocal server
        log = (args.output / f'server-{index}.log').open('wb')
        handles.append(log)
        # The former server is confirmed dead before removing its stale endpoint.
        sock.unlink(missing_ok=True)
        server = subprocess.Popen([str(args.cli), 'serve-research', str(state), str(args.worker)], stdout=log, stderr=subprocess.STDOUT)
        deadline = time.monotonic() + 30
        while True:
            require(server.poll() is None, 'server exited during startup')
            try:
                rpc('capabilities')
                return
            except (OSError, ValueError):
                require(time.monotonic() < deadline, 'server startup timed out')
                time.sleep(.02)

    def status(job):
        return rpc('research_status', project_id=project, job_id=job)

    def active(job):
        deadline = time.monotonic() + 180
        while time.monotonic() < deadline:
            current = status(job)
            require(current['state'] not in ('failed', 'completed', 'cancelled', 'interrupted'), 'job ended before active observation: ' + str(current))
            attempt = state / 'research-attempts' / job / str(current['generation'])
            try:
                pid = int((attempt / 'worker.pid').read_text())
                if (attempt / 'output/case-000').is_dir() and not (attempt / 'output/case-000/manifest.json').exists():
                    fd = os.pidfd_open(pid)
                    try:
                        parent = int(next(line for line in Path(f'/proc/{pid}/status').read_text().splitlines() if line.startswith('PPid:')).split()[1])
                        require(parent == server.pid, 'solver child identity mismatch')
                    except Exception:
                        os.close(fd)
                        raise
                    pidfds.append(fd)
                    poller = select.poll()
                    poller.register(fd, select.POLLIN)
                    require(not poller.poll(0), 'solver child already exited')
                    require(status(job)['state'] == 'running', 'job no longer running')
                    return current, poller
            except (OSError, ValueError, StopIteration):
                pass
            time.sleep(.01)
        raise RuntimeError('active solver observation timed out')

    def completed(job):
        deadline = time.monotonic() + 600
        while time.monotonic() < deadline:
            current = status(job)
            if current['state'] == 'completed':
                return current
            require(current['state'] in ('queued', 'running'), 'solve failed: ' + str(current))
            time.sleep(.1)
        raise RuntimeError('solve timed out')

    try:
        # Verify the source bundle before using any captured artifacts.
        verified = subprocess.run([str(args.cli), 'inspect-research-summary', str(args.bundle), 'service'], capture_output=True, text=True, check=True, timeout=60)
        (args.output / 'source-verification.json').write_text(verified.stdout)
        manifest = json.loads((args.bundle / 'manifest.json').read_text())
        revision = manifest['revision']
        project = revision['study']['project_id']
        def blob(key):
            ref = revision[key]
            path = args.bundle / 'blobs' / ref['digest']
            require(sha(path) == ref['digest'], 'capture blob identity mismatch')
            return path.read_bytes()
        capture = {key: revision[key] for key in ('study', 'host_commit', 'geometry_fingerprint', 'source_units', 'source_to_analysis_scale')}
        capture.update(source={'media_type': revision['source']['media_type'], 'bytes': list(blob('source'))}, surface={'media_type': revision['surface']['media_type'], 'bytes': list(blob('surface'))}, face_map=json.loads(blob('face_map')))
        start(1)
        captured = rpc('capture', capture=capture)
        revision_id = captured['revision_id']
        preflight = rpc('analysis_preflight', project_id=project, revision_id=revision_id, material_to_part=[[1, 0, 0], [0, 1, 0], [0, 0, 1]])
        case = json.loads(args.case.read_text())
        request = {'schema_version': 1, 'revision_id': revision_id, 'source_surface_sha256': preflight['surface_sha256'], 'process_sha256': preflight['process_sha256'], 'experimental_unqualified': True, 'study': {'schema_version': 1, 'mesh': case['mesh'], 'material': case['material'], 'cases': [{'name': 'active', 'constraints': case['constraints'], 'forces': case['forces']}]}}
        raw = json.dumps(request, separators=(',', ':'), allow_nan=False).encode()
        (args.output / 'input.json').write_bytes(raw)
        def submit(key):
            return rpc('research_submit_multi', project_id=project, revision_id=revision_id, idempotency_key=key, input=list(raw))['job_id']
        job = submit('startup-recovery')
        before, old_child = active(job)
        if args.require_sealed:
            observed = before['last_attempt']['worker_path_observation']
            require(observed['status'] == 'sealed_elf_snapshot' and observed['sha256'] == sha(args.worker), 'active worker is not sealed')
            report['checks']['sealed_active_worker'] = True
        server.kill()
        server.wait(timeout=10)
        require(bool(old_child.poll(10000)), 'guarded child survived server kill')
        report['checks']['actual_solver_exited_after_server_kill'] = True
        start(2)
        after = status(job)
        require(after['state'] == 'interrupted' and after['generation'] > before['generation'] and after['last_attempt']['failure_kind'] == 'service_restart' and after['result'] is None, 'automatic startup recovery failed')
        report['checks']['automatic_startup_recovery'] = True
        rpc('research_retry', project_id=project, job_id=job)
        result = completed(job)
        require(result['input_sha256'] == before['input_sha256'] and result['revision_id'] == revision_id, 'retry changed frozen input/revision')
        bundle = args.output / 'bundle'
        subprocess.run([str(args.cli), 'research-export', str(sock), project, job, str(bundle)], capture_output=True, text=True, check=True, timeout=180)
        inspected = subprocess.run([str(args.cli), 'inspect-research-summary', str(bundle), 'active'], capture_output=True, text=True, check=True, timeout=180)
        (args.output / 'verified-summary.json').write_text(inspected.stdout)
        summary = json.loads(inspected.stdout)
        require(summary['job_id'] == job and summary['revision_id'] == revision_id and summary['analysis_admitted'] is False, 'export identity mismatch')
        if args.require_sealed:
            require(summary['worker_observation_status'] == 'sealed_elf_snapshot', 'retry/export lost sealed scope')
            report['checks']['sealed_retry_export'] = True
        report['checks']['same_input_retry_export_verified'] = True
        cancel_job = submit('active-cancellation')
        _, cancel_child = active(cancel_job)
        rpc('research_cancel', project_id=project, job_id=cancel_job)
        require(bool(cancel_child.poll(10000)), 'cancelled child survived')
        cancelled = status(cancel_job)
        require(cancelled['state'] == 'cancelled' and cancelled['result'] is None, 'cancelled job published a result')
        refused = subprocess.run([str(args.cli), 'research-export', str(sock), project, cancel_job, str(args.output / 'cancelled-export')], capture_output=True, text=True, timeout=60)
        (args.output / 'cancelled-export.stderr').write_text(refused.stderr)
        require(refused.returncode != 0 and not (args.output / 'cancelled-export/manifest.json').exists(), 'cancelled export accepted')
        report['checks']['active_cancellation_reaped_and_export_refused'] = True
        server.terminate()
        server.wait(timeout=10)
        start(3)
        require(status(cancel_job)['state'] == 'cancelled' and status(job)['state'] == 'completed', 'terminal states changed on restart')
        report['checks']['terminal_states_survive_restart'] = True
        report.update(status='passed', project_id=project, revision_id=revision_id, job_id=job, cancelled_job_id=cancel_job, before_crash=before, after_restart=after, input_sha256=sha(args.output / 'input.json'), case_sha256=sha(args.case), source_bundle_manifest_sha256=sha(args.bundle / 'manifest.json'), bundle_manifest_sha256=sha(bundle / 'manifest.json'), executables_sha256={name: sha(getattr(args, name)) for name in ('cli', 'worker')}, script_sha256=sha(Path(__file__)), limitations=['Linux direct trusted worker only; no descendants or power loss', 'case directory marks solve entry, not a specific iteration', 'synthetic mesh is not qualified against captured CAD', 'no desktop or physical material qualification', 'stale-publication API covered separately in in-process tests'])
    except Exception as error:
        report['error'] = str(error)
        raise
    finally:
        if server is not None and server.poll() is None:
            server.kill()
            server.wait(timeout=10)
        for fd in pidfds:
            # Only handles to children confirmed owned by this test are retained.
            try:
                signal.pidfd_send_signal(fd, signal.SIGKILL)
            except ProcessLookupError:
                pass
            os.close(fd)
        for handle in handles:
            handle.close()
        (args.output / 'receipt.json').write_text(json.dumps(report, indent=2, allow_nan=False) + '\n')
    print(json.dumps({'status': report['status'], 'checks': report['checks']}))


if __name__ == '__main__':
    main()
