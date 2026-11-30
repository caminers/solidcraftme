#!/usr/bin/env python3
"""Create or verify a source-bound local research runtime, without distribution approval."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import struct
import tempfile

ROOT = Path(__file__).resolve().parents[1]
BINARIES = ('gendesign', 'gendesign-research-worker', 'gendesign-research-launcher')
NOTICE = re.compile(r'^(?:licen[cs]e|unlicense|copying|copyright|notice|authors|contributors)(?:$|[._-])', re.I)
README = b'''# Research runtime candidate

Linux x86_64 only; experimental and unqualified. No engineering analysis is
admitted. SolidCraft and its integration are supplied separately.

Run `bin/gendesign help` for commands. Pass an absolute worker path to the
research service. The optional Linux launcher is configured through
GENDESIGN_RESEARCH_LAUNCHER and requires a memory cap. Resource limits are
not a security sandbox. Other platforms are outside this package.

The manifest binds the supplied binaries to retained local build records,
source hashes, explicit Cargo features and source/notice identities. It is
not authenticated. THIRD-PARTY-NOTICES.txt preserves supplied legal notices.
third-party/sources/ preserves every original file from the reviewed dependency
archives, including inline attributions and unused source/test material. These
files are data, not additional executable dependencies or a ready-made build SDK.
Byte preservation is not a complete licensing, toolchain, host, system-library
or security audit. This package is not approved for distribution or production
analysis.
'''


def sha(data):
    return hashlib.sha256(data).hexdigest()


def read(path):
    if path.is_symlink() or not path.is_file():
        raise ValueError('INPUT_NOT_REGULAR')
    return path.read_bytes()


def require(condition, message):
    if not condition:
        raise ValueError(message)


def check_elf_x86_64(data):
    require(len(data) >= 64 and data[:6] == b'\x7fELF\x02\x01' and
            struct.unpack_from('<H', data, 18)[0] == 62, 'BINARY_TARGET_INVALID')


def safe(value):
    p = Path(value)
    require(value and p.parts and not p.is_absolute() and not any(x in ('.', '..') for x in p.parts)
            and p.as_posix() == value, 'UNSAFE_PATH')
    return p


def source_hashes():
    files = [ROOT / 'Cargo.lock', ROOT / 'Cargo.toml', *ROOT.glob('apps/**/Cargo.toml'),
             *ROOT.glob('apps/**/*.rs'), *ROOT.glob('crates/**/Cargo.toml'), *ROOT.glob('crates/**/*.rs')]
    return {str(p.relative_to(ROOT)): sha(read(p)) for p in sorted(files)}


def validate_records(inventory_raw, review_raw, build_raw, lock, binaries):
    inv, review, build = map(json.loads, (inventory_raw, review_raw, build_raw))
    require(inv['requested_features'] == review['requested_features'] == build['requested_features']
            == ['exact-jacobian'], 'FEATURE_GRAPH_MISMATCH')
    require(inv['target'] == review['target'] == build['target'] == 'x86_64-unknown-linux-gnu',
            'TARGET_MISMATCH')
    require(inv['cargo_lock_sha256'] == review['cargo_lock_sha256'] == build['cargo_lock_sha256']
            == sha(lock), 'LOCK_IDENTITY_MISMATCH')
    require(review['inventory_sha256'] == sha(inventory_raw) and
            review['status'] == 'locked_archive_and_local_source_bytes_verified' and
            review['distribution_approved'] is False and
            build['source_review_sha256'] == sha(review_raw) and
            build['status'] in ('local_locked_source_build_completed', 'container_locked_source_build_completed'), 'REVIEW_IDENTITY_MISMATCH')
    if build['status'] == 'container_locked_source_build_completed':
        image = build.get('container_image_id', '')
        require(image.startswith('sha256:') and len(image) == 71 and
                all(c in '0123456789abcdef' for c in image[7:]), 'CONTAINER_BUILD_IDENTITY_INVALID')
    expected = {(p['name'], p['version']) for p in inv['packages'] if p['source']}
    require(expected == {(p['name'], p['version']) for p in review['packages']} and
            len(expected) == len(review['packages']), 'REVIEW_PACKAGE_SET_MISMATCH')
    for name in BINARIES:
        record = build['binaries'][name]
        require(record['sha256'] == sha(binaries[name]) and record['bytes'] == len(binaries[name]) and
                'exact-jacobian' in record['features'], 'BINARY_BUILD_MISMATCH')
    return inv, review, build


def dependency_sources(source_review, review):
    """Collect only complete files already bound to the build's source review."""
    raw = read(source_review / 'cargo-metadata.json')
    require(sha(raw) == review['metadata_sha256'], 'REVIEW_METADATA_MISMATCH')
    metadata = json.loads(raw)
    packages = {(p['name'], p['version']): p for p in metadata['packages']}
    require(len(packages) == len(metadata['packages']), 'AMBIGUOUS_SOURCE_PACKAGE')
    collected = {}
    for package in review['packages']:
        identity = (package['name'], package['version'])
        meta = packages[identity]
        require(meta['source'] == package['source'] and meta['license'] == package['declared_license'],
                'SOURCE_PACKAGE_MISMATCH')
        base = Path(meta['manifest_path']).parent
        package_name = safe(package['name'] + '-' + package['version'])
        require(len(package_name.parts) == 1, 'UNSAFE_PATH')
        for name, entry in package['source_files'].items():
            rel = safe(name)
            path = base / rel
            require(not any((base / Path(*rel.parts[:i])).is_symlink() for i in range(len(rel.parts))),
                    'SOURCE_SYMLINK')
            data = read(path)
            require(len(data) == entry['bytes'] and sha(data) == entry['sha256'], 'SOURCE_FILE_MISMATCH')
            key = 'third-party/sources/' + (package_name / rel).as_posix()
            require(key not in collected, 'DUPLICATE_FILE')
            collected[key] = data
    require(len(collected) == review['file_count'], 'SOURCE_FILE_SET_MISMATCH')
    return collected


def notice_bundle(review, source):
    text = ['Third-party notices for the exact-jacobian Linux research runtime.\n',
            'All supplied alternatives are preserved; selected terms are recorded per package.\n',
            'Build dependencies and unused bundled-source notices may be included conservatively.\n',
            'This is not a complete distribution approval.\n']
    notices = {}
    for package in review['packages']:
        package_name = package['name'] + '-' + package['version']
        text.append(f"\n=== {package_name}: {package['selected_alternative']} ===\n")
        legal_names = set(package['notice_paths']) | {name for name in package['source_files']
                                                     if NOTICE.match(Path(name).name)}
        for name in sorted(legal_names):
            rel = safe(package_name) / safe(name)
            data = source(rel)
            entry = package['source_files'][name]
            require(sha(data) == entry['sha256'] and len(data) == entry['bytes'], 'REVIEW_FILE_MISMATCH')
            key = 'third-party/notices/' + rel.as_posix()
            require(key not in notices, 'DUPLICATE_FILE')
            notices[key] = data
            text.append('\n--- ' + rel.as_posix() + ' ---\n' + data.decode('utf-8') + '\n')
    return notices, ''.join(text).encode()


def create(output, inventory, source_review, build_receipt, bin_dir):
    require(not output.exists() and not output.is_symlink(), 'DESTINATION_EXISTS')
    require(all(x is not None for x in (inventory, source_review, build_receipt, bin_dir)),
            'CREATION_INPUTS_REQUIRED')
    inv_raw = read(inventory)
    review_raw = read(source_review / 'manifest.json')
    build_raw = read(build_receipt)
    lock = read(ROOT / 'Cargo.lock')
    binaries = {n: read(bin_dir / n) for n in BINARIES}
    inv, review, build = validate_records(inv_raw, review_raw, build_raw, lock, binaries)
    require(build['source_hashes'] == source_hashes(), 'BUILD_SOURCE_MISMATCH')
    events_raw = read(build_receipt.parent / 'events.jsonl')
    log_raw = read(build_receipt.parent / 'build.log')
    require(sha(events_raw) == build['events_sha256'] and sha(log_raw) == build['build_log_sha256'],
            'BUILD_LOG_MISMATCH')
    events = [json.loads(line) for line in events_raw.splitlines()]
    require(events[-1] == {'reason': 'build-finished', 'success': True}, 'BUILD_NOT_FINISHED')
    artifacts = {e['target']['name']: e for e in events if e['reason'] == 'compiler-artifact'
                 and 'bin' in e['target']['kind'] and e['executable']}
    files = {'README.md': (README, 0o644), 'Cargo.lock': (lock, 0o644),
             'LICENSE-MIT': (read(ROOT / 'LICENSE-MIT'), 0o644),
             'LICENSE-APACHE': (read(ROOT / 'LICENSE-APACHE'), 0o644),
             'dependency-inventory.json': (inv_raw, 0o644), 'build-receipt.json': (build_raw, 0o644),
             'third-party/manifest.json': (review_raw, 0o644)}
    for name in BINARIES:
        binary = bin_dir / name
        require(os.access(binary, os.X_OK), 'BINARY_NOT_EXECUTABLE')
        check_elf_x86_64(binaries[name])
        if build['status'] == 'container_locked_source_build_completed':
            require(binary.resolve() == Path(build['target_dir']).resolve() / 'release' / name,
                    'BUILD_ARTIFACT_MISMATCH')
            expected_artifact = '/target/release/' + name
        else:
            expected_artifact = str(binary.resolve())
        require(artifacts[name]['features'] == build['binaries'][name]['features'] and
                artifacts[name]['package_id'] == build['binaries'][name]['package_id'] and
                artifacts[name]['executable'] == expected_artifact, 'BUILD_ARTIFACT_MISMATCH')
        files['bin/' + name] = (binaries[name], 0o755)
    sources = dependency_sources(source_review, review)
    files.update({name: (data, 0o644) for name, data in sources.items()})
    files['third-party/SOURCES.md'] = (b'''# Preserved dependency sources

Every original file in each reviewed dependency archive is retained in sources/.
The review manifest binds their paths, lengths and SHA-256 values to the binary
build's source-review record. Root notices, inline copyrights and legal metadata
remain intact. Unused targets, test fixtures and bundled native code may be
present; preservation does not assert that all files were compiled or linked.
All source files are non-executable data. This is not a complete build SDK,
license/security approval or production/physical qualification.
''', 0o644)
    notices, text = notice_bundle(review, lambda rel: sources['third-party/sources/' + rel.as_posix()])
    files.update({name: (data, 0o644) for name, data in notices.items()})
    files['THIRD-PARTY-NOTICES.txt'] = (text, 0o644)
    require(output.parent.is_dir(), 'PARENT_MISSING')
    with tempfile.TemporaryDirectory(prefix='.research-package-', dir=output.parent) as td:
        stage = Path(td) / 'stage'
        stage.mkdir()
        records = []
        for name, (data, mode) in sorted(files.items()):
            dest = stage / safe(name)
            dest.parent.mkdir(parents=True, exist_ok=True)
            dest.write_bytes(data)
            dest.chmod(mode)
            records.append({'path': name, 'sha256': sha(data), 'bytes': len(data), 'mode': oct(mode)})
        manifest = {'schema_version': 3, 'status': 'research_candidate_not_distribution_approved',
                    'target': inv['target'], 'qualification': 'research_only_unqualified',
                    'requested_features': inv['requested_features'], 'cargo_lock_sha256': sha(lock),
                    'inventory_sha256': sha(inv_raw), 'review_manifest_sha256': sha(review_raw),
                    'build_receipt_sha256': sha(build_raw), 'files': records,
                    'dependency_source_file_count': len(sources),
                    'dependency_source_bytes': sum(map(len, sources.values())),
                    'limitations': ['local build records and manifest are not authenticated',
                                    'complete reviewed source bytes are preserved; legal interpretation remains separate',
                                    'SolidCraft, system/toolchain components and external solvers require separate review',
                                    'no qualified engineering or physical calibration admission']}
        (stage / 'manifest.json').write_text(json.dumps(manifest, indent=2, sort_keys=True) + '\n')
        os.mkdir(output)
        for child in stage.iterdir():
            os.rename(child, output / child.name)
    print(json.dumps({'status': manifest['status'], 'files': len(records),
                      'manifest_sha256': sha(read(output / 'manifest.json'))}))


def verify(path):
    require(not path.is_symlink() and path.is_dir(), 'PACKAGE_INVALID')
    manifest = json.loads(read(path / 'manifest.json'))
    require(manifest['schema_version'] in (1, 2, 3) and
            manifest['status'] == 'research_candidate_not_distribution_approved' and
            manifest['target'] == 'x86_64-unknown-linux-gnu' and
            manifest['qualification'] == 'research_only_unqualified', 'MANIFEST_INVALID')
    expected = {'manifest.json'}
    for entry in manifest['files']:
        require(set(entry) == {'path', 'sha256', 'bytes', 'mode'}, 'MANIFEST_ENTRY_INVALID')
        rel = safe(entry['path'])
        name = rel.as_posix()
        require(name not in expected, 'DUPLICATE_FILE')
        expected.add(name)
        require(not any((path / Path(*rel.parts[:i])).is_symlink() for i in range(1, len(rel.parts))),
                'PACKAGE_SYMLINK')
        src = path / rel
        data = read(src)
        require(len(data) == entry['bytes'] and sha(data) == entry['sha256'] and
                oct(src.stat().st_mode & 0o777) == entry['mode'], 'FILE_MISMATCH')
    required = {'README.md', 'Cargo.lock', 'LICENSE-MIT', 'LICENSE-APACHE', 'third-party/manifest.json',
                *('bin/' + n for n in BINARIES)}
    require(required.issubset(expected) and sha(read(path / 'Cargo.lock')) == manifest['cargo_lock_sha256']
            and sha(read(path / 'third-party/manifest.json')) == manifest['review_manifest_sha256'],
            'PACKAGE_IDENTITY_INVALID')
    binaries = {n: read(path / 'bin' / n) for n in BINARIES}
    for name in BINARIES:
        require((path / 'bin' / name).stat().st_mode & 0o777 == 0o755, 'PACKAGE_MODE_INVALID')
        check_elf_x86_64(binaries[name])
    if manifest['schema_version'] in (2, 3):
        require({'dependency-inventory.json', 'build-receipt.json', 'THIRD-PARTY-NOTICES.txt'}.issubset(expected),
                'SOURCE_RECORDS_MISSING')
        inv_raw, build_raw = read(path / 'dependency-inventory.json'), read(path / 'build-receipt.json')
        require(sha(inv_raw) == manifest['inventory_sha256'] and
                sha(build_raw) == manifest['build_receipt_sha256'], 'SOURCE_RECORD_MISMATCH')
        inv, review, _ = validate_records(inv_raw, read(path / 'third-party/manifest.json'), build_raw,
                                         read(path / 'Cargo.lock'), binaries)
        require(manifest.get('requested_features') == inv['requested_features'], 'FEATURE_GRAPH_MISMATCH')
        for p in review['packages']:
            for name in p['notice_paths']:
                rel = 'third-party/notices/' + p['name'] + '-' + p['version'] + '/' + safe(name).as_posix()
                data = read(path / rel)
                require(rel in expected and sha(data) == p['source_files'][name]['sha256'], 'REVIEW_FILE_MISMATCH')
        if manifest['schema_version'] == 3:
            indexed = {entry['path']: entry for entry in manifest['files']}
            source_paths = set()
            source_bytes = 0
            require('third-party/SOURCES.md' in expected, 'SOURCE_RECORDS_MISSING')
            for p in review['packages']:
                package_name = safe(p['name'] + '-' + p['version'])
                require(len(package_name.parts) == 1, 'UNSAFE_PATH')
                for name, source in p['source_files'].items():
                    rel = 'third-party/sources/' + (package_name / safe(name)).as_posix()
                    require(rel in indexed, 'DEPENDENCY_SOURCE_MISSING')
                    require(indexed[rel]['sha256'] == source['sha256'] and indexed[rel]['bytes'] == source['bytes']
                            and indexed[rel]['mode'] == '0o644', 'DEPENDENCY_SOURCE_MISMATCH')
                    source_paths.add(rel)
                    source_bytes += source['bytes']
                    if NOTICE.match(Path(name).name):
                        notice = 'third-party/notices/' + (package_name / safe(name)).as_posix()
                        require(notice in indexed and indexed[notice]['sha256'] == source['sha256'], 'LEGAL_NOTICE_MISSING')
            require({name for name in expected if name.startswith('third-party/sources/')} == source_paths,
                    'DEPENDENCY_SOURCE_SET_MISMATCH')
            require(len(source_paths) == manifest['dependency_source_file_count'] == review['file_count']
                    and source_bytes == manifest['dependency_source_bytes'], 'DEPENDENCY_SOURCE_COUNT_MISMATCH')
            notices, text = notice_bundle(review, lambda rel: read(path / 'third-party/sources' / rel))
            require({name for name in expected if name.startswith('third-party/notices/')} == set(notices),
                    'LEGAL_NOTICE_SET_MISMATCH')
            require(read(path / 'THIRD-PARTY-NOTICES.txt') == text, 'CONSOLIDATED_NOTICES_MISMATCH')
    seen = set()
    for parent, dirs, files in os.walk(path, followlinks=False):
        require(not any((Path(parent) / d).is_symlink() for d in dirs), 'PACKAGE_SYMLINK')
        seen.update((Path(parent) / f).relative_to(path).as_posix() for f in files)
    require(seen == expected, 'PACKAGE_FILE_SET_MISMATCH')
    print(json.dumps({'status': 'package_bytes_consistent_not_authenticated',
                      'files': len(manifest['files']), 'manifest_sha256': sha(read(path / 'manifest.json'))}))


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('operation', choices=['create', 'verify'])
    p.add_argument('path', type=Path)
    for name in ('inventory', 'source-review', 'build-receipt', 'bin-dir'):
        p.add_argument('--' + name, type=Path)
    a = p.parse_args()
    if a.operation == 'create':
        create(a.path, a.inventory, a.source_review, a.build_receipt, a.bin_dir)
    else:
        verify(a.path)


if __name__ == '__main__':
    try:
        main()
    except (OSError, ValueError, KeyError, TypeError, json.JSONDecodeError) as e:
        raise SystemExit('Research runtime package failed: ' + str(e))
