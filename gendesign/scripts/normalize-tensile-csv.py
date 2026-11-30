#!/usr/bin/env python3
"""Normalize explicitly mapped measured CSV columns for the unverified tensile fit."""
import argparse
import csv
import hashlib
import io
import json
import math
from pathlib import Path

MAX_SOURCE = 32 * 1024 * 1024
MAX_SAMPLES = 1_000_000
MAX_MAPPING = 65536


def read_limited(path, limit):
    with path.open('rb') as stream:
        data = stream.read(limit + 1)
    if not data or len(data) > limit:
        raise ValueError(f'{path}: input is empty or exceeds size limit')
    return data


def unique_object(pairs):
    result = {}
    for key, value in pairs:
        if key in result:
            raise ValueError(f'duplicate mapping key: {key}')
        result[key] = value
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--csv', required=True, type=Path)
    parser.add_argument('--mapping', required=True, type=Path)
    parser.add_argument('--output', required=True, type=Path, help='new JSON file; existing files are refused')
    args = parser.parse_args()
    source = read_limited(args.csv, MAX_SOURCE)
    mapping_bytes = read_limited(args.mapping, MAX_MAPPING)
    mapping = json.loads(mapping_bytes, object_pairs_hook=unique_object)
    fields = {'specimen_id', 'delimiter', 'force_column', 'force_to_n', 'axial_strain_column',
              'axial_strain_to_fraction', 'transverse_strain_column', 'transverse_strain_to_fraction',
              'cross_section_m2', 'sample_start', 'sample_end', 'normalization_notes'}
    if not isinstance(mapping, dict) or set(mapping) != fields:
        raise ValueError('mapping must contain exactly the documented fields')
    for field, limit in [('specimen_id',128),('normalization_notes',600)]:
        value = mapping[field]
        if not isinstance(value,str) or not value.strip() or len(value.encode()) > limit or any(ord(c)<32 for c in value):
            raise ValueError(f'invalid {field}')
    if mapping['delimiter'] not in [',',';','\t']:
        raise ValueError('delimiter must be comma, semicolon or tab')
    for name in ['force_to_n','axial_strain_to_fraction','cross_section_m2']:
        value = mapping[name]
        if isinstance(value,bool) or not isinstance(value,(int,float)) or not math.isfinite(value) or value <= 0:
            raise ValueError(f'{name} must be finite and positive')
    transverse = mapping['transverse_strain_column']
    transverse_scale = mapping['transverse_strain_to_fraction']
    if transverse is None:
        if transverse_scale is not None: raise ValueError('transverse scale must be null without a transverse column')
    elif isinstance(transverse_scale,bool) or not isinstance(transverse_scale,(int,float)) or not math.isfinite(transverse_scale) or transverse_scale <= 0:
        raise ValueError('transverse scale must be finite and positive')
    names = [mapping['force_column'],mapping['axial_strain_column']] + ([] if transverse is None else [transverse])
    if any(not isinstance(name,str) or not name or len(name)>256 for name in names) or len(set(names)) != len(names):
        raise ValueError('column names must be distinct nonempty strings')
    reader = csv.DictReader(io.StringIO(source.decode('utf-8-sig'), newline=''), delimiter=mapping['delimiter'], strict=True)
    if not reader.fieldnames or len(set(reader.fieldnames)) != len(reader.fieldnames) or not set(names).issubset(reader.fieldnames):
        raise ValueError('missing or duplicate CSV headers')
    samples = []
    for row in reader:
        if None in row or any(v is None for v in row.values()): raise ValueError(f'malformed CSV record {reader.line_num}')
        def value(column, factor):
            number = float(row[column]) * factor
            if not math.isfinite(number): raise ValueError(f'nonfinite value at CSV line {reader.line_num}')
            return number
        samples.append({'axial_strain':value(mapping['axial_strain_column'],mapping['axial_strain_to_fraction']),
                        'force_n':value(mapping['force_column'],mapping['force_to_n']),
                        'transverse_strain':None if transverse is None else value(transverse,transverse_scale)})
        if len(samples) > MAX_SAMPLES: raise ValueError('too many samples')
    start,end = mapping['sample_start'],mapping['sample_end']
    if isinstance(start,bool) or isinstance(end,bool) or not isinstance(start,int) or not isinstance(end,int) or start<0 or end>len(samples) or end-start<3:
        raise ValueError('invalid explicit sample window')
    mapping_sha = hashlib.sha256(mapping_bytes).hexdigest()
    description = f"CSV mapping SHA-256 {mapping_sha}; {mapping['normalization_notes']}"
    result = {'schema_version':1, 'specimen_id':mapping['specimen_id'], 'source_sha256':hashlib.sha256(source).hexdigest(),
              'normalization_description':description, 'cross_section_m2':mapping['cross_section_m2'],
              'sample_start':start, 'sample_end':end, 'samples':samples}
    encoded = (json.dumps(result,indent=2,allow_nan=False)+'\n').encode()
    with args.output.open('xb') as output:
        output.write(encoded)
    print(f'Prepared {len(samples)} unverified samples. Preserve the CSV and exact mapping with the output.')


if __name__ == '__main__':
    try: main()
    except (OSError, ValueError, OverflowError, UnicodeError, json.JSONDecodeError, csv.Error) as error:
        raise SystemExit(f'Normalization failed: {error}')
