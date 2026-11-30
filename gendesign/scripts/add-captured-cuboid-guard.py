#!/usr/bin/env python3
"""Create a new research input carrying exact captured 3MF for cuboid screening."""
import argparse
import hashlib
import json
from pathlib import Path

MAX_ARTIFACT = 32 * 1024 * 1024

def read_bounded(path):
    with path.open('rb') as f:
        data = f.read(MAX_ARTIFACT + 1)
    if not data or len(data) > MAX_ARTIFACT:
        raise ValueError('input file is empty or exceeds 32 MiB')
    return data

def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--input', type=Path, required=True)
    p.add_argument('--surface', type=Path, required=True)
    p.add_argument('--object-id', type=int, required=True)
    p.add_argument('--output', type=Path, required=True)
    a = p.parse_args()
    if a.object_id <= 0 or a.object_id > 2**64 - 1:
        p.error('object ID must be a positive 64-bit integer')
    raw = read_bounded(a.input)
    surface = read_bounded(a.surface)
    value = json.loads(raw, parse_constant=lambda _: (_ for _ in ()).throw(ValueError('nonfinite JSON')))
    if not isinstance(value, dict) or value.get('schema_version') != 1 or value.get('experimental_unqualified') is not True or not isinstance(value.get('study'), dict):
        raise ValueError('not a multi-case research input')
    if 'captured_cuboid_guard' in value:
        raise ValueError('input already declares a guard')
    if hashlib.sha256(surface).hexdigest() != value.get('source_surface_sha256'):
        raise ValueError('surface digest differs from frozen input')
    value['captured_cuboid_guard'] = {'schema_version': 1, 'object_id': a.object_id, 'surface_bytes': list(surface)}
    encoded = json.dumps(value, sort_keys=True, separators=(',', ':'), allow_nan=False).encode()
    if len(encoded) > MAX_ARTIFACT:
        raise ValueError('guarded input exceeds the 32 MiB service input limit')
    with a.output.open('xb') as f:
        f.write(encoded)
    print(json.dumps({'output': str(a.output), 'input_sha256': hashlib.sha256(encoded).hexdigest(), 'object_id': a.object_id, 'surface_sha256': hashlib.sha256(surface).hexdigest(), 'qualification': 'research_only_unqualified'}))

if __name__ == '__main__':
    main()
