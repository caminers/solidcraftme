#!/usr/bin/env python3
"""Compare the publisher's tensile workbook values with the preserved CSV conversion."""
import csv
import hashlib
import io
import json
import math
import tarfile
from pathlib import Path
import openpyxl

ROOT = Path(__file__).resolve().parents[1]
RAW = ROOT / 'data/measurements/huang-zhang-v2-original-material-tests.xlsx'
ARCHIVE = ROOT / 'data/measurements/bambu-reference-curves.tar.gz'
RECEIPT = ROOT / 'data/measurements/huang-zhang-v2-source-receipt.json'
OUTPUT = ROOT / 'outputs/stage2-benchmarks/huang-zhang-curve-comparison.json'
COLUMNS = ['force_N', 'crosshead_displacement_mm', 'extensometer_deformation_mm', 'engineering_stress_MPa', 'engineering_strain']


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def main():
    receipt = json.loads(RECEIPT.read_text())
    record = next(x for x in receipt['files'] if x['local_file'] == RAW.name)
    if sha(RAW) != record['publisher_sha256'] or RAW.stat().st_size != record['bytes']:
        raise ValueError('publisher workbook hash or length mismatch')
    with tarfile.open(ARCHIVE, 'r:gz') as tar:
        manifest = list(csv.DictReader(io.TextIOWrapper(tar.extractfile('manifest.csv'), encoding='utf-8', newline='')))
        converted = {}
        for item in manifest:
            label = item['source_specimen_label']
            if label in converted:
                raise ValueError('duplicate converted label')
            data = tar.extractfile(item['file']).read()
            converted[label] = list(csv.DictReader(io.StringIO(data.decode('utf-8'), newline='')))
    workbook = openpyxl.load_workbook(RAW, read_only=True, data_only=True)
    if len(workbook.worksheets) != 1:
        raise ValueError('unexpected sheet count')
    rows = workbook.worksheets[0].iter_rows(values_only=True)
    labels = next(rows)
    headers = next(rows)
    if len(labels) % 5:
        raise ValueError('unexpected block width')
    blocks = [labels[i] for i in range(0, len(labels), 5)]
    if len(set(blocks)) != len(blocks) or set(blocks) != set(converted):
        raise ValueError('workbook and converted labels do not match')
    if any(list(headers[i:i+5]) != ['Force', 'Displacement', 'Deformation', 'Stress', 'Strain'] for i in range(0, len(headers), 5)):
        raise ValueError('unexpected workbook columns')
    counts = {label: 0 for label in blocks}
    mismatches = []
    for row_number, row in enumerate(rows, start=3):
        for n, label in enumerate(blocks):
            values = row[n*5:n*5+5]
            if all(x is None for x in values):
                continue
            index = counts[label]
            counts[label] += 1
            if index >= len(converted[label]):
                mismatches.append({'label': label, 'row': row_number, 'reason': 'converted_row_missing'})
                continue
            saved = converted[label][index]
            for column, value in zip(COLUMNS, values):
                try:
                    actual = float(saved[column])
                    if value is None or not math.isfinite(actual) or float(value) != actual:
                        raise ValueError('value mismatch')
                except (KeyError, TypeError, ValueError):
                    if len(mismatches) < 100:
                        mismatches.append({'label': label, 'row': row_number, 'column': column})
    for label in blocks:
        if counts[label] != len(converted[label]):
            mismatches.append({'label': label, 'reason': 'row_count_mismatch', 'workbook': counts[label], 'converted': len(converted[label])})
    result = {'dataset_doi': receipt['dataset_doi'], 'publisher_workbook_sha256': sha(RAW), 'converted_archive_sha256': sha(ARCHIVE), 'script_sha256': sha(Path(__file__).resolve()), 'publisher_block_count': len(blocks), 'publisher_labels_in_order': blocks, 'row_counts': counts, 'numeric_values_compared': sum(counts.values())*5, 'mismatch_examples': mismatches, 'comparison_passed': not mismatches, 'scope': 'binary64 values and labels only; no specimen relabeling, experimental validity, units interpretation, fitting or instrument-native provenance established'}
    OUTPUT.write_text(json.dumps(result, indent=2)+'\n')
    print(json.dumps(result, indent=2))
    if mismatches:
        raise SystemExit('comparison failed')


if __name__ == '__main__':
    main()
