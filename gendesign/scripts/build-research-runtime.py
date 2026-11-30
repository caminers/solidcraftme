#!/usr/bin/env python3
"""Build a local exact-feature runtime and retain source/artifact identities."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
NAMES = ('gendesign', 'gendesign-research-worker', 'gendesign-research-launcher')


def sha(path):
    with path.open('rb') as stream:
        return hashlib.file_digest(stream, 'sha256').hexdigest()


def sources():
    paths = [ROOT / 'Cargo.lock', ROOT / 'Cargo.toml', *ROOT.glob('apps/**/Cargo.toml'),
             *ROOT.glob('apps/**/*.rs'), *ROOT.glob('crates/**/Cargo.toml'), *ROOT.glob('crates/**/*.rs')]
    return {str(p.relative_to(ROOT)): sha(p) for p in sorted(paths)}


def require(condition, message):
    if not condition:
        raise ValueError(message)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ('output', 'target-dir', 'source-review'):
        parser.add_argument('--' + name, type=Path, required=True)
    a = parser.parse_args()
    a.output, a.target_dir, a.source_review = (p.resolve() for p in (a.output, a.target_dir, a.source_review))
    require(not a.output.exists() and not a.target_dir.exists(), 'fresh output and target directories required')
    review = json.loads((a.source_review / 'manifest.json').read_bytes())
    require(review['status'] == 'locked_archive_and_local_source_bytes_verified' and
            review['requested_features'] == ['exact-jacobian'] and
            review['target'] == 'x86_64-unknown-linux-gnu' and
            review['cargo_lock_sha256'] == sha(ROOT / 'Cargo.lock'), 'source review mismatch')
    a.output.mkdir()
    before = sources()
    (a.output / 'source-before.json').write_text(json.dumps(before, indent=2) + '\n')
    # Retain actual build sources: this workspace has no Git history to recover
    # earlier source bytes after later edits.
    import shutil
    shutil.copy2(Path(__file__), a.output / 'runner-at-execution.py')
    for name, expected in before.items():
        destination = a.output / 'source' / name
        destination.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(ROOT / name, destination)
        require(sha(destination) == expected, 'source changed during snapshot retention')

    command = ['cargo', 'build', '--locked', '--offline', '--release', '-p', 'gendesign-cli',
               '-p', 'gendesign-analysis', '--features', 'exact-jacobian', '--bins',
               '--message-format', 'json-render-diagnostics']
    record = {'status': 'failed', 'target': 'x86_64-unknown-linux-gnu',
              'requested_features': ['exact-jacobian'], 'command': command,
              'target_dir': str(a.target_dir), 'cargo_lock_sha256': before['Cargo.lock'],
              'source_hashes': before, 'source_review_sha256': sha(a.source_review / 'manifest.json'),
              'script_sha256': sha(Path(__file__)),
              'limitations': ['local source/build records and hashes are not independently authenticated',
                              'compiler, dynamic libraries, and system components require separate review',
                              'fresh target directory on the same host/toolchain is not independent reproducibility']}
    try:
        env = os.environ.copy()
        env['CARGO_TARGET_DIR'] = str(a.target_dir)
        with (a.output / 'events.jsonl').open('wb') as out, (a.output / 'build.log').open('wb') as err:
            process = subprocess.run(command, cwd=ROOT, env=env, stdout=out, stderr=err)
        record['exit_code'] = process.returncode
        require(process.returncode == 0, 'build failed')
        after = sources()
        (a.output / 'source-after.json').write_text(json.dumps(after, indent=2) + '\n')
        require(before == after, 'sources changed during build')
        events = [json.loads(line) for line in (a.output / 'events.jsonl').read_bytes().splitlines()]
        require(events[-1] == {'reason': 'build-finished', 'success': True}, 'missing build completion')
        artifacts = {e['target']['name']: e for e in events if e['reason'] == 'compiler-artifact'
                     and e['executable'] and 'bin' in e['target']['kind']}
        binaries = {}
        for name in NAMES:
            event = artifacts[name]
            path = Path(event['executable'])
            require(path == a.target_dir / 'release' / name and 'exact-jacobian' in event['features'],
                    'artifact path/features mismatch')
            report = subprocess.check_output(['readelf', '-d', path])
            dynamic = a.output / (name + '.dynamic.txt')
            dynamic.write_bytes(report)
            binaries[name] = {'sha256': sha(path), 'bytes': path.stat().st_size,
                              'features': event['features'], 'package_id': event['package_id'],
                              'dynamic_report_sha256': sha(dynamic)}
        record.update(status='local_locked_source_build_completed', binaries=binaries,
                      events_sha256=sha(a.output / 'events.jsonl'), build_log_sha256=sha(a.output / 'build.log'),
                      rustc_verbose=subprocess.check_output(['rustc', '-vV'], text=True),
                      cargo_version=subprocess.check_output(['cargo', '--version'], text=True).strip())
    except Exception as error:
        record['error'] = str(error)
        raise
    finally:
        (a.output / 'receipt.json').write_text(json.dumps(record, indent=2) + '\n')
    print(json.dumps({'status': record['status'], 'binaries': record['binaries']}))


if __name__ == '__main__':
    try:
        main()
    except (OSError, ValueError, KeyError) as error:
        print(str(error), file=sys.stderr)
        raise SystemExit(1)
