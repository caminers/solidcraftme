#!/usr/bin/env python3
"""Build or verify a local Linux CUDA generation runtime. Output must be new."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]


def sha(path):
    with path.open('rb') as stream:
        return hashlib.file_digest(stream, 'sha256').hexdigest()


def sources():
    files = [ROOT / 'Cargo.lock', ROOT / 'Cargo.toml',
             ROOT / 'benchmarks/topopt-cuda/worker.cu', Path(__file__),
             *ROOT.glob('crates/**/Cargo.toml'), *ROOT.glob('crates/**/*.rs'),
             *ROOT.glob('apps/**/Cargo.toml'), *ROOT.glob('apps/**/*.rs')]
    return {str(p.relative_to(ROOT)): sha(p) for p in sorted(files)}


def verify(out):
    record = json.loads((out / 'manifest.json').read_text())
    if record.get('schema_version') != 1 or record.get('status') != 'local_build_completed':
        raise ValueError('CUDA_PACKAGE_MANIFEST_INVALID')
    for name, expected in record['files'].items():
        relative = Path(name)
        if (relative.is_absolute() or '..' in relative.parts or relative.as_posix() != name
                or not relative.parts):
            raise ValueError('CUDA_PACKAGE_PATH_INVALID')
        path = out / relative
        if (any((out / Path(*relative.parts[:i])).is_symlink()
                for i in range(1, len(relative.parts) + 1))
                or not path.is_file() or sha(path) != expected):
            raise ValueError('CUDA_PACKAGE_FILE_MISMATCH: ' + name)
    for name in ('bin/gendesign', 'bin/gendesign-cuda-worker'):
        if name not in record['files'] or not os.access(out / name, os.X_OK):
            raise ValueError('CUDA_PACKAGE_EXECUTABLE_INVALID')
    return record


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument('--output', required=True, type=Path)
    ap.add_argument('--verify-only', action='store_true')
    ap.add_argument('--arch', default='sm_120')
    ap.add_argument('--nvcc', default='/usr/local/cuda-13.0/bin/nvcc')
    ap.add_argument('--cxx', default='/usr/bin/g++-14')
    ap.add_argument('--rust-toolchain', default='1.99.1')
    ap.add_argument('--jobs', type=int, default=2)
    a = ap.parse_args()
    out = a.output.absolute()
    if a.verify_only:
        verify(out)
        print(json.dumps({'status': 'local_package_hashes_match', 'output': str(out)}))
        return
    if sys.platform != 'linux' or not re.fullmatch(r'sm_[0-9]{2,3}', a.arch) or not 1 <= a.jobs <= 64:
        raise ValueError('CUDA_BUILD_CONFIGURATION_INVALID')
    # Reserving the destination first prevents concurrent builds from clobbering it.
    # A failed build retains logs but never has a completed manifest.
    out.mkdir(parents=False, exist_ok=False)
    (out / 'bin').mkdir()
    before = sources()
    record = {'schema_version': 1, 'status': 'building', 'architecture': a.arch,
              'source_hashes': before, 'commands': [], 'files': {},
              'scope': 'Local numerical generation; no physical qualification or distribution approval',
              'external_dependencies': 'Compatible NVIDIA driver and CUDA runtime/cuBLAS libraries; none are copied'}
    commands = [
        ['cargo', '+' + a.rust_toolchain, 'build', '--release', '--locked',
         '-j' + str(a.jobs), '-p', 'gendesign-cli'],
        [a.nvcc, '-O3', '-std=c++17', '-arch=' + a.arch, '--fmad=false',
         '-ccbin', a.cxx, '-Xcompiler=-Wall,-Wextra,-Werror',
         'benchmarks/topopt-cuda/worker.cu', '-lcublas', '-o', str(out / 'bin/gendesign-cuda-worker')],
    ]
    for index, command in enumerate(commands):
        with (out / f'build-{index}.log').open('wb') as log:
            result = subprocess.run(command, cwd=ROOT, stdout=log, stderr=subprocess.STDOUT)
        record['commands'].append({'args': command, 'exit_code': result.returncode})
        if result.returncode:
            raise ValueError(f'CUDA_BUILD_FAILED: see {out}/build-{index}.log')
    if sources() != before:
        raise ValueError('CUDA_BUILD_SOURCE_CHANGED')
    # An inherited target directory must not silently select a stale executable.
    target = Path(os.environ.get('CARGO_TARGET_DIR', ROOT / 'target'))
    if not target.is_absolute():
        target = ROOT / target
    shutil.copy2(target / 'release/gendesign', out / 'bin/gendesign')
    for name in before:
        dest = out / 'source' / name
        dest.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(ROOT / name, dest)
        if sha(dest) != before[name]:
            raise ValueError('CUDA_BUILD_SOURCE_CHANGED')
    for name in ('LICENSE-MIT', 'LICENSE-APACHE'):
        shutil.copy2(ROOT / name, out / name)
    (out / 'README.md').write_text(
        '# Local CUDA generation runtime\n\n'
        'Run bin/gendesign serve STATE or bin/gendesign generate --spec SPEC --out NEW_DIR --solver cuda.\n'
        'The service discovers bin/gendesign-cuda-worker beside itself. GENDESIGN_CUDA_WORKER overrides it.\n'
        'Default auto remains CPU. CUDA failures fall back to CPU and are reported.\n'
        'Requires a compatible NVIDIA driver and external CUDA runtime/cuBLAS libraries.\n'
        'Architecture: ' + a.arch + '. Built for this local Linux machine; not a portable distribution.\n'
        'Nominal numerical results do not establish physical qualification.\n')
    for path in sorted(out.rglob('*')):
        if path.is_file() and not path.name.startswith('build-'):
            record['files'][str(path.relative_to(out))] = sha(path)
    record['status'] = 'local_build_completed'
    (out / 'manifest.json').write_text(json.dumps(record, indent=2) + '\n')
    verify(out)
    print(json.dumps({'status': record['status'], 'output': str(out), 'architecture': a.arch}))


if __name__ == '__main__':
    try:
        main()
    except (OSError, ValueError, KeyError, TypeError, json.JSONDecodeError) as e:
        sys.exit(str(e))
