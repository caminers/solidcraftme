#!/usr/bin/env python3
"""Verify a feature-specific Cargo inventory against locked archives and local sources.

Produces source identities and a complete root-notice bundle. This verifies bytes;
it does not infer complete licensing from source text or grant distribution approval.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path, PurePosixPath
import re
import subprocess
import tarfile
import tomllib

ROOT = Path(__file__).resolve().parents[1]
NOTICE = re.compile(r'^(?:licen[cs]e|unlicense|copying|copyright|notice|authors|contributors)(?:$|[._-])', re.I)
FORBIDDEN = re.compile(r'(?<![A-Za-z])(?:A?GPL|LGPL)(?:-|\b)', re.I)
IGNORED = {'.cargo-ok', '.cargo-checksum.json'}


def require(value, message):
    if not value:
        raise ValueError(message)


def sha(data):
    return hashlib.sha256(data).hexdigest()


def check_archive(archive, source, expected):
    """Compare every regular member, path, and file set without extracting code."""
    require(not archive.is_symlink() and archive.is_file(), 'archive must be regular')
    require(sha(archive.read_bytes()) == expected, 'archive checksum mismatch')
    require(not source.is_symlink() and source.is_dir(), 'source must be a real directory')
    records = {}
    total = 0
    with tarfile.open(archive) as stream:
        for member in stream:
            path = PurePosixPath(member.name)
            require(not path.is_absolute() and '..' not in path.parts and
                    path.parts[0] == source.name and path.as_posix() == member.name,
                    'unsafe archive path')
            rel = PurePosixPath(*path.parts[1:])
            if member.isdir():
                continue
            require(member.isfile() and rel.parts and str(rel) not in records,
                    'unsupported or duplicate archive member')
            total += member.size
            require(member.size <= 64 * 1024 * 1024 and total <= 256 * 1024 * 1024,
                    'archive size bound')
            dest = source / str(rel)
            require(all(not p.is_symlink() for p in [dest, *dest.parents] if p != source.parent),
                    'source symlink')
            require(dest.is_file(), 'source member missing')
            content = stream.extractfile(member).read()
            require(len(content) == member.size, 'archive length mismatch')
            require(dest.stat().st_size == member.size and sha(dest.read_bytes()) == sha(content),
                    'source member checksum mismatch')
            records[str(rel)] = {'sha256': sha(content), 'bytes': len(content)}
    seen = set()
    for parent, dirs, files in os.walk(source, followlinks=False):
        require(all(not (Path(parent) / n).is_symlink() for n in dirs + files), 'source symlink')
        for name in files:
            rel = (Path(parent) / name).relative_to(source).as_posix()
            if rel not in IGNORED:
                seen.add(rel)
    require(seen == set(records), 'source file set mismatch')
    return records


def selection(expression):
    # Explicit reviewed choices for this graph; do not parse unknown expressions
    # optimistically or drop AND terms.
    mit = {'MIT', 'MIT OR Apache-2.0', 'Apache-2.0 OR MIT', 'MIT/Apache-2.0',
           'Unlicense/MIT', 'Unlicense OR MIT',
           'Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT'}
    if expression in mit:
        return 'MIT'
    if expression == '(MIT OR Apache-2.0) AND Unicode-3.0':
        return 'MIT AND Unicode-3.0'
    if expression in {'Apache-2.0', 'Apache-2.0 OR BSL-1.0'}:
        return 'Apache-2.0'
    if expression == 'Zlib':
        return 'Zlib'
    raise ValueError('unreviewed license expression: ' + str(expression))


def selected_notices(choice, notices):
    # Check supplied root text supports the chosen alternative, retaining ALL
    # notices rather than replacing copyright statements with generic templates.
    normalized = [' '.join(data.decode('utf-8').split()).lower() for data in notices.values()]
    checks = {
        'MIT': 'permission is hereby granted, free of charge',
        'Unicode-3.0': 'unicode license v3',
        'Apache-2.0': 'version 2.0, january 2004',
        'Zlib': 'the origin of this software must not be misrepresented',
    }
    for term in choice.split(' AND '):
        require(any(checks[term] in text for text in normalized), 'selected license text missing')


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--inventory', type=Path, required=True)
    p.add_argument('--output', type=Path, required=True)
    a = p.parse_args()
    require(not a.output.exists(), 'output exists')
    inventory_raw = a.inventory.read_bytes()
    inventory = json.loads(inventory_raw)
    lock_raw = (ROOT / 'Cargo.lock').read_bytes()
    require(sha(lock_raw) == inventory['cargo_lock_sha256'], 'inventory lock mismatch')
    features = inventory.get('requested_features', [])
    feature_args = ['--features', ','.join(features)] if features else []
    command = ['cargo', 'metadata', '--locked', '--offline', '--format-version', '1',
               '--filter-platform', inventory['target'], *feature_args]
    metadata_raw = subprocess.check_output(command, cwd=ROOT)
    metadata = json.loads(metadata_raw)
    packages = {(x['name'], x['version']): x for x in metadata['packages']}
    require(len(packages) == len(metadata['packages']), 'ambiguous metadata identities')
    locks = {(x['name'], x['version']): x for x in tomllib.loads(lock_raw.decode())['package']}
    trees = {}
    required = set()
    for package in ('gendesign-cli', 'gendesign-analysis'):
        tree = subprocess.check_output(['cargo', 'tree', '--locked', '--offline',
            '--target', inventory['target'], '-p', package, '--edges', 'normal,build',
            '--no-dedupe', '--prefix', 'none', '--format', '{p}', *feature_args], cwd=ROOT, text=True)
        trees[package] = tree
        for line in tree.splitlines():
            match = re.match(r'^([^ ]+) v([^ ]+)', line)
            require(match is not None, 'unrecognized Cargo tree record')
            required.add(match.groups())
    require({(x['name'], x['version']) for x in inventory['packages']} == required,
            'inventory does not match requested feature graph')
    require(len(inventory['packages']) == len(required), 'duplicate inventory entry')
    entries, collected, nested = [], {}, []
    for item in inventory['packages']:
        if not item['source']:
            continue
        key = (item['name'], item['version'])
        meta = packages[key]
        require(item['source'] == meta['source'] == locks[key]['source'] and
                item['license_expression'] == meta['license'] and
                not item['prohibited_expression'] and not FORBIDDEN.search(meta['license']),
                'package metadata/policy mismatch')
        base = Path(meta['manifest_path']).parent
        archive = base.parents[2] / 'cache' / base.parent.name / (base.name + '.crate')
        records = check_archive(archive, base, locks[key]['checksum'])
        notices = {name: (base / name).read_bytes() for name in records
                   if NOTICE.match(PurePosixPath(name).name)}
        roots = {name: data for name, data in notices.items() if '/' not in name}
        require(roots, 'root notice missing')
        choice = selection(meta['license'])
        selected_notices(choice, roots)
        for name, data in notices.items():
            collected[f'{base.name}/{name}'] = data
            if '/' in name:
                nested.append({'package': base.name, 'path': name, 'sha256': sha(data)})
        # Filename/header searches are leads for manual bundled/inline review,
        # not a claim that all licensing obligations are machine detectable.
        native = [name for name in records if PurePosixPath(name).suffix.lower()
                  in {'.c', '.h', '.cc', '.cpp', '.s', '.asm'}]
        entries.append({'name': key[0], 'version': key[1], 'source': meta['source'],
                        'declared_license': meta['license'], 'selected_alternative': choice,
                        'archive_sha256': locks[key]['checksum'],
                        'source_files': records, 'notice_paths': sorted(notices),
                        'native_source_paths': native,
                        'build_scripts': [str(Path(t['src_path']).relative_to(base))
                                          for t in meta['targets'] if 'custom-build' in t['kind']],
                        'features': item['features']})
    a.output.mkdir()
    for name, data in sorted(collected.items()):
        dest = a.output / 'notices' / name
        dest.parent.mkdir(parents=True, exist_ok=True)
        dest.write_bytes(data)
    (a.output / 'cargo-metadata.json').write_bytes(metadata_raw)
    (a.output / 'Cargo.lock').write_bytes(lock_raw)
    for name, tree in trees.items():
        (a.output / (name + '.tree.txt')).write_text(tree)
    report = {'status': 'locked_archive_and_local_source_bytes_verified',
              'distribution_approved': False, 'target': inventory['target'],
              'requested_features': features, 'inventory_sha256': sha(inventory_raw),
              'cargo_lock_sha256': sha(lock_raw),
              'metadata_sha256': sha(metadata_raw), 'script_sha256': sha(Path(__file__).read_bytes()),
              'packages': entries, 'package_count': len(entries),
              'file_count': sum(len(x['source_files']) for x in entries),
              'notice_file_count': len(collected), 'nested_notices': nested,
              'limitations': ['Cargo lock checksums and local cache are not independent author authentication',
                              'normal/build package graph, not a per-binary linker inventory',
                              'source-byte equality and selected root terms do not establish absence of inline third-party obligations',
                              'native files, generated/toolchain code and system libraries require explicit boundary review',
                              'excludes SolidCraft host, external solvers and physical qualification']}
    (a.output / 'manifest.json').write_text(json.dumps(report, indent=2) + '\n')
    print(json.dumps({k: v for k, v in report.items() if k not in {'packages', 'limitations'}}))


if __name__ == '__main__':
    main()
