#!/usr/bin/env python3
"""Build a retained Rust source snapshot twice in a pinned offline Linux userland."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import time

ROOT = Path(__file__).resolve().parents[1]
BINS = ('gendesign', 'gendesign-research-worker', 'gendesign-research-launcher')


def sha(path):
    with path.open('rb') as stream:
        return hashlib.file_digest(stream, 'sha256').hexdigest()


def run(command, output):
    with output.with_suffix('.stdout').open('wb') as out, output.with_suffix('.stderr').open('wb') as err:
        result = subprocess.run([str(x) for x in command], stdout=out, stderr=err)
    if result.returncode:
        raise ValueError(str(output) + ': command exited ' + str(result.returncode))


def main():
    p = argparse.ArgumentParser(description=__doc__)
    for name in ('source-build', 'vendor', 'config', 'toolchain', 'output'):
        p.add_argument('--' + name, type=Path, required=True)
    p.add_argument('--image', required=True)
    a = p.parse_args()
    for name in ('source_build', 'vendor', 'config', 'toolchain', 'output'):
        setattr(a, name, getattr(a, name).resolve())
    if a.output.exists() or not a.image.startswith('sha256:'):
        raise ValueError('fresh output and immutable image required')
    original = json.loads((a.source_build / 'receipt.json').read_bytes())
    source = a.source_build / 'source'
    for name, value in original['source_hashes'].items():
        if sha(source / name) != value or sha(ROOT / name) != value:
            raise ValueError('source snapshot changed: ' + name)
    a.output.mkdir()
    report = {'status': 'failed', 'source_build_receipt_sha256': sha(a.source_build / 'receipt.json'),
              'script_sha256': sha(Path(__file__)), 'image': a.image,
              'source_hashes': original['source_hashes'], 'config_sha256': sha(a.config), 'runs': []}
    started = time.monotonic()
    try:
        # Capture all toolchain bytes; this toolchain is shared read-only across
        # userlands, not an independently authenticated Rust distribution.
        report['rust_toolchain_files'] = {str(p.relative_to(a.toolchain)): sha(p)
                                         for p in sorted(a.toolchain.rglob('*')) if p.is_file()}
        run(['docker', 'image', 'inspect', a.image], a.output / 'image-inspect')
        for index in (1, 2):
            folder = a.output / str(index)
            folder.mkdir()
            (folder / 'target').mkdir()
            name = 'gd-clean-build-' + str(os.getpid()) + '-' + str(index)
            command = ['docker', 'run', '--name', name, '--network', 'none', '--read-only',
                       '--cap-drop', 'ALL', '--security-opt', 'no-new-privileges',
                       '--cpus', '2', '--memory', '8g', '--pids-limit', '256',
                       '--user', f'{os.getuid()}:{os.getgid()}', '--workdir', '/source',
                       '--mount', f'type=bind,src={source},dst=/source,readonly',
                       '--mount', f'type=bind,src={a.vendor},dst=/vendor,readonly',
                       '--mount', f'type=bind,src={a.config},dst=/config/config.toml,readonly',
                       '--mount', f'type=bind,src={a.toolchain},dst=/toolchain,readonly',
                       '--mount', f'type=bind,src={folder / "target"},dst=/target',
                       '--tmpfs', '/tmp:rw,nosuid,size=512m', '--tmpfs', '/cargo-home:rw,nosuid,size=64m',
                       '--env', 'PATH=/toolchain/bin:/usr/bin:/bin', '--env', 'CARGO_HOME=/cargo-home',
                       '--env', 'CARGO_TARGET_DIR=/target', '--env', 'RUSTC=/toolchain/bin/rustc',
                       '--env', 'TZ=UTC', '--env', 'LC_ALL=C', '--env', 'SOURCE_DATE_EPOCH=1793145600',
                       a.image, '/toolchain/bin/cargo', 'build', '--config', '/config/config.toml',
                       '--locked', '--offline', '--release', '--jobs', '2', '-p', 'gendesign-cli',
                       '-p', 'gendesign-analysis', '--features', 'exact-jacobian', '--bins',
                       '--message-format', 'json-render-diagnostics']
            try:
                run(command, folder / 'build')
                events = [json.loads(line) for line in (folder / 'build.stdout').read_bytes().splitlines()]
                if events[-1] != {'reason': 'build-finished', 'success': True}:
                    raise ValueError('build completion missing')
                artifacts = {e['target']['name']: e for e in events if e['reason'] == 'compiler-artifact'
                             and 'bin' in e['target']['kind'] and e['executable']}
                binaries = {}
                for binary in BINS:
                    item = artifacts[binary]
                    if item['executable'] != '/target/release/' + binary or 'exact-jacobian' not in item['features']:
                        raise ValueError('artifact identity/features mismatch')
                    path = folder / 'target/release' / binary
                    binaries[binary] = {'sha256': sha(path), 'bytes': path.stat().st_size}
                packages = sorted({e['package_id'] for e in events if e['reason'] == 'compiler-artifact'})
                if any('#r-efi@' in package for package in packages):
                    raise ValueError('unexpected UEFI compilation')
                report['runs'].append({'index': index, 'command': command, 'binaries': binaries,
                                       'compiled_packages': packages, 'build_stdout_sha256': sha(folder / 'build.stdout'),
                                       'build_stderr_sha256': sha(folder / 'build.stderr')})
                print(json.dumps({'completed': index, 'binaries': binaries}), flush=True)
            finally:
                run(['docker', 'inspect', name], folder / 'container-inspect')
                run(['docker', 'rm', '--force', name], folder / 'cleanup')
        same = report['runs'][0]['binaries'] == report['runs'][1]['binaries']
        if not same:
            raise ValueError('fresh container builds differ')
        report.update(status='passed', clean_builds_byte_identical=True,
                      previous_host_binary_comparison={name: report['runs'][0]['binaries'][name]['sha256'] ==
                                                      original['binaries'][name]['sha256'] for name in BINS},
                      elapsed_s=time.monotonic() - started,
                      limitations=['same host kernel/architecture and read-only Rust toolchain, separate clean compiler userland',
                                   'builder image records current apt packages; image digest fixes this particular environment',
                                   'does not establish Rust source authenticity or complete distribution/security review',
                                   'production engineering admission, geometry and physical calibration remain separate'])
    except Exception as error:
        report['error'] = str(error)
        raise
    finally:
        (a.output / 'receipt.json').write_text(json.dumps(report, indent=2) + '\n')
    print(json.dumps({'status': report['status'], 'byte_identical': True}))


if __name__ == '__main__':
    main()
