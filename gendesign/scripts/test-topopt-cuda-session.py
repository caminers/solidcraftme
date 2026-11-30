#!/usr/bin/env python3
"""Validate persistent CUDA sessions without enabling the application's GPU backend."""
import argparse
import hashlib
import json
import math
import os
from pathlib import Path
import select
import shutil
import signal
import struct
import subprocess
import time

ROOT = Path(__file__).resolve().parents[1]


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def load_json(text):
    def invalid(value):
        raise ValueError('nonfinite JSON: ' + value)
    return json.loads(text, parse_constant=invalid)


class Session:
    def __init__(self, worker, fixture, directory, log, launcher=False):
        self.directory, self.buffer, self.request = directory, b'', 0
        self.log = log.open('wb')
        prefix = list(map(str, worker)) if isinstance(worker, list) else [str(worker)]
        args = [*prefix, '--persistent', str(fixture / 'input.bin'), str(directory)]
        if launcher:
            # Only this intermediate parent owns the worker's stdin write end.
            code = '''import json,subprocess,sys
p=subprocess.Popen(sys.argv[1:],stdin=subprocess.PIPE)
print(json.dumps({'op':'child','pid':p.pid}),flush=True)
for line in sys.stdin.buffer:
 p.stdin.write(line);p.stdin.flush()
p.stdin.close();sys.exit(p.wait())
'''
            args = ['python3', '-u', '-c', code, *args]
        start = time.monotonic()
        self.proc = subprocess.Popen(args, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                     stderr=self.log, bufsize=0)
        self.worker_pid = self.proc.pid
        try:
            if launcher:
                child = self.read()
                assert child['op'] == 'child'
                self.worker_pid = child['pid']
            self.ready = self.read()
            assert self.ready['op'] == 'ready' and self.ready['protocol_version'] == 1
            self.startup_seconds = time.monotonic() - start
        except BaseException:
            self.cleanup()
            raise

    def read(self, timeout=120):
        end = time.monotonic() + timeout
        while b'\n' not in self.buffer:
            remaining = end - time.monotonic()
            if remaining <= 0 or not select.select([self.proc.stdout], [], [], remaining)[0]:
                raise TimeoutError('CUDA protocol response')
            chunk = os.read(self.proc.stdout.fileno(), 8192)
            if not chunk:
                raise RuntimeError('CUDA protocol EOF before response')
            self.buffer += chunk
            if len(self.buffer) > 16384:
                raise RuntimeError('CUDA protocol line limit')
        line, self.buffer = self.buffer.split(b'\n', 1)
        return load_json(line)

    def send(self, fixture):
        self.request += 1
        path = os.fsencode(fixture / 'input.bin').hex().encode()
        self.proc.stdin.write(b'SOLVE ' + path + b'\n')
        self.proc.stdin.flush()

    def solve(self, fixture):
        start = time.monotonic()
        self.send(fixture)
        events = []
        while True:
            event = self.read()
            assert event['request'] == self.request, event
            assert event['op'] in ['started', 'solving', 'done'], event
            events.append(event)
            if event['op'] == 'done':
                assert event['output'] == f'solve-{self.request}'
                return self.directory / event['output'], time.monotonic() - start, events

    def await_solving(self, fixture):
        self.send(fixture)
        assert self.read()['op'] == 'started'
        event = self.read()
        assert event == {'op': 'solving', 'request': self.request, 'case': 0}, event

    def finish(self, eof=False):
        if eof:
            self.proc.stdin.close()
        else:
            self.proc.stdin.write(b'QUIT\n')
            self.proc.stdin.flush()
        assert self.read() == {'op': 'closed', 'reason': 'eof' if eof else 'quit'}
        assert self.proc.wait(timeout=10) == 0

    def failed(self, message):
        assert self.proc.wait(timeout=10) != 0
        remaining = self.buffer + self.proc.stdout.read()
        assert b'"op":"done"' not in remaining
        self.log.flush()
        assert message in Path(self.log.name).read_text(), Path(self.log.name).read_text()

    def cleanup(self):
        if self.proc.poll() is None:
            self.proc.terminate()
            try:
                self.proc.wait(timeout=10)
            except subprocess.TimeoutExpired:
                self.proc.kill()
                self.proc.wait(timeout=10)
        for pipe in [self.proc.stdin, self.proc.stdout]:
            if pipe and not pipe.closed:
                pipe.close()
        self.log.close()


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument('--worker', type=Path, required=True)
    ap.add_argument('--fixture', type=Path, default=ROOT / 'target/release/examples/cuda_fixture')
    ap.add_argument('--output', type=Path, required=True)
    args = ap.parse_args()
    worker, fixture, out = [p.resolve() for p in [args.worker, args.fixture, args.output]]
    out.mkdir(parents=True, exist_ok=False)
    report = {'status': 'running', 'analysis_admitted': False, 'cases': [], 'controls': [],
              'commands': [], 'sources': {}}

    def run(command, label, success=True):
        start = time.monotonic()
        p = subprocess.run(list(map(str, command)), cwd=ROOT, capture_output=True, text=True, timeout=300)
        (out / (label + '.log')).write_text(p.stdout + p.stderr)
        report['commands'].append({'command': list(map(str, command)), 'exit_code': p.returncode,
                                   'wall_seconds': time.monotonic() - start, 'log': label + '.log'})
        assert (p.returncode == 0) == success, label + ': ' + p.stderr
        return p.stdout

    def session(source, label, launcher=False):
        return Session(worker, source, out / label, out / (label + '.stderr'), launcher)

    def partial_unaccepted(s):
        p = s.directory / f'solve-{s.request}' / 'stats.json'
        if p.exists():
            try:
                load_json(p.read_text())
            except (ValueError, json.JSONDecodeError):
                return
            raise AssertionError('cancelled request unexpectedly has a complete stats receipt')

    try:
        for p in [worker, fixture, ROOT / 'benchmarks/topopt-cuda/worker.cu',
                  ROOT / 'crates/topopt/examples/cuda_fixture.rs', Path(__file__).resolve()]:
            report['sources'][str(p)] = sha(p)
        report['device'] = run(['nvidia-smi', '--query-gpu=name,driver_version,compute_cap',
                                '--format=csv,noheader'], 'device').strip()
        sources = []
        for index, dims in enumerate([(8, 4, 3), (16, 8, 4), (32, 12, 8)]):
            a, b = out / f'case-{index}-cpu-a', out / f'case-{index}-cpu-b'
            run([fixture, *dims, '0.001', a], f'case-{index}-export-a')
            run([fixture, *dims, '0.000001', b], f'case-{index}-export-b')
            alias = out / f'case {index} input with spaces µ'
            shutil.copytree(a, alias)
            sources.append(a)
            s = session(a, f'case-{index}-session')
            try:
                results = []
                for step, source in enumerate([a, b, alias]):
                    target, wall, events = s.solve(source)
                    check = load_json(run([fixture, '--verify', source, target], f'case-{index}-verify-{step}'))
                    assert check['status'] == 'passed'
                    stats = load_json((target / 'stats.json').read_text())
                    assert stats['persistent'] and stats['request_index'] == step + 1
                    assert stats['context_reused'] == (step > 0)
                    assert stats['device_allocation_bytes'] == s.ready['device_allocation_bytes']
                    results.append({'input_sha256': sha(source / 'input.bin'), 'wall_seconds': wall,
                                    'events': events, 'stats': stats, 'verification': check,
                                    'solution_sha256': [sha(target / f'solution-{c}.bin') for c in range(3)]})
                assert results[0]['solution_sha256'] == results[2]['solution_sha256']
                baseline = out / f'case-{index}-one-shot'
                run([worker, a / 'input.bin', baseline], f'case-{index}-one-shot')
                assert [sha(baseline / f'solution-{c}.bin') for c in range(3)] == results[0]['solution_sha256']
                s.finish(eof=index == 1)
                report['cases'].append({'grid': dims, 'worker_pid': s.worker_pid, 'startup_seconds': s.startup_seconds,
                                        'ready': s.ready, 'density_order': ['a', 'b', 'a'], 'runs': results,
                                        'return_to_a_bytes_identical': True, 'one_shot_bytes_identical': True,
                                        'closed_with': 'eof' if index == 1 else 'quit'})
            finally:
                s.cleanup()
            print('Passed persistent density updates and CPU verification:', dims, flush=True)

        source = sources[0]
        raw = (source / 'input.bin').read_bytes()
        nx, ny, nz = struct.unpack_from('<QQQ', raw, 8)
        cells = nx * ny * nz
        scale_offset, mask_offset = 56 + 576 * 8, 56 + 576 * 8 + cells * 8
        mutations = {
            'supports': (mask_offset, b'\0', 'SESSION_SUPPORTS_CHANGED'),
            'stiffness': (56, struct.pack('<d', struct.unpack_from('<d', raw, 56)[0] * 1.01), 'SESSION_STIFFNESS_CHANGED'),
            'nonfinite-update': (scale_offset, struct.pack('<d', math.nan), 'NONFINITE_INPUT'),
        }
        for name, (offset, value, error) in mutations.items():
            changed = out / (name + '-input')
            changed.mkdir()
            (changed / 'input.bin').write_bytes(raw[:offset] + value + raw[offset + len(value):])
            s = session(source, name + '-session')
            try:
                accepted, _, _ = s.solve(source)
                retained = sha(accepted / 'stats.json')
                s.send(changed)
                s.failed(error)
                assert not (s.directory / 'solve-2').exists()
                assert sha(accepted / 'stats.json') == retained
            finally:
                s.cleanup()
            report['controls'].append(name)

        for name, command, error in [
            ('grid-change', b'SOLVE ' + os.fsencode(sources[1] / 'input.bin').hex().encode() + b'\n', 'SESSION_GRID_CHANGED'),
            ('command-limit', b'X' * 8201 + b'\n', 'COMMAND_LIMIT'),
            ('bad-hex', b'SOLVE xx\n', 'COMMAND_PATH_HEX'),
            ('path-control', b'SOLVE 00\n', 'COMMAND_PATH_CONTROL'),
            ('unknown-command', b'RESET\n', 'COMMAND_INVALID'),
        ]:
            s = session(source, name + '-session')
            try:
                s.proc.stdin.write(command)
                s.proc.stdin.flush()
                s.failed(error)
                assert not list(s.directory.glob('solve-*'))
            finally:
                s.cleanup()
            report['controls'].append(name)

        s = session(source, 'truncated-command-session')
        try:
            s.proc.stdin.write(b'SOLVE 00')
            s.proc.stdin.close()
            s.failed('TRUNCATED_COMMAND')
            assert not list(s.directory.glob('solve-*'))
        finally:
            s.cleanup()
        report['controls'].append('truncated-command')

        existing = out / 'existing-session'
        existing.mkdir()
        marker = existing / 'marker'
        marker.write_text('preserve')
        run([worker, '--persistent', source / 'input.bin', existing], 'existing-session', success=False)
        assert 'DESTINATION_EXISTS' in (out / 'existing-session.log').read_text()
        assert marker.read_text() == 'preserve' and len(list(existing.iterdir())) == 1
        report['controls'].append('session-no-clobber')

        s = session(source, 'no-clobber-session')
        try:
            target = s.directory / 'solve-1'
            target.mkdir()
            marker = target / 'marker'
            marker.write_text('preserve')
            s.send(source)
            s.failed('DESTINATION_EXISTS')
            assert marker.read_text() == 'preserve' and len(list(target.iterdir())) == 1
        finally:
            s.cleanup()
        report['controls'].append('request-no-clobber')

        for mode in ['terminate', 'eof', 'parent-death']:
            s = session(sources[-1], 'cancel-' + mode, launcher=mode == 'parent-death')
            try:
                s.await_solving(sources[-1])
                if mode == 'terminate':
                    s.proc.terminate()
                    assert s.proc.wait(timeout=10) == -signal.SIGTERM
                elif mode == 'eof':
                    s.proc.stdin.close()
                    s.failed('PARENT_DISCONNECTED')
                else:
                    s.proc.kill()  # The GPU worker's actual parent dies mid-solve.
                    assert s.proc.wait(timeout=10) == -signal.SIGKILL
                    deadline = time.monotonic() + 10
                    while True:
                        status = Path(f'/proc/{s.worker_pid}/stat')
                        try:
                            stopped = status.read_text().split()[2] == 'Z'
                        except FileNotFoundError:
                            stopped = True
                        if stopped:
                            break
                        if time.monotonic() > deadline:
                            os.kill(s.worker_pid, signal.SIGKILL)
                            raise AssertionError('GPU worker outlived its parent')
                        time.sleep(.02)
                    s.log.flush()
                    assert 'PARENT_DISCONNECTED' in Path(s.log.name).read_text()
                tail = s.buffer + s.proc.stdout.read()
                assert b'"op":"done"' not in tail
                partial_unaccepted(s)
            finally:
                s.cleanup()
            report['controls'].append('inflight-' + mode)
        report['status'] = 'passed'
        report['scope'] = 'Persistent research worker only; application selection/fallback, service cancellation integration, checkpoint identity and optimizer performance remain separate work.'
    except BaseException as error:
        report.update(status='failed', error=repr(error))
        raise
    finally:
        (out / 'report.json').write_text(json.dumps(report, indent=2, allow_nan=False) + '\n')


if __name__ == '__main__':
    main()
