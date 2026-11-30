#!/usr/bin/env python3
"""Compare literal peak stresses with same-labeled publisher summary entries."""
import hashlib
import json
import math
from pathlib import Path
import openpyxl

ROOT = Path(__file__).resolve().parents[1]
RAW = ROOT / 'data/measurements/huang-zhang-v2-original-material-tests.xlsx'
SUMMARY = ROOT / 'data/measurements/huang-zhang-v2-material-property.xlsx'
SOURCE = ROOT / 'data/measurements/huang-zhang-v2-source-receipt.json'
OUT = ROOT / 'outputs/stage2-benchmarks/huang-zhang-summary-audit.json'
TOLERANCE_MPA = 0.0000051  # slightly above half of the five-decimal reporting interval


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def main():
    source = json.loads(SOURCE.read_text())
    for path in (RAW, SUMMARY):
        file = next(x for x in source['files'] if x['local_file'] == path.name)
        if sha(path) != file['publisher_sha256'] or path.stat().st_size != file['bytes']:
            raise ValueError(f'publisher file identity mismatch: {path.name}')
    raw = openpyxl.load_workbook(RAW, read_only=True, data_only=True)
    if len(raw.worksheets) != 1:
        raise ValueError('unexpected raw workbook structure')
    rows = raw.active.iter_rows(values_only=True)
    labels, headers = next(rows), next(rows)
    if len(labels) % 5 or any(headers[i+3] != 'Stress' for i in range(0, len(labels), 5)):
        raise ValueError('unexpected raw stress columns')
    names = list(labels[::5])
    if len(names) != len(set(names)) or any(not isinstance(n, str) for n in names):
        raise ValueError('invalid raw labels')
    peaks = {n: -math.inf for n in names}
    for row in rows:
        for i, label in enumerate(names):
            value = row[i*5+3]
            if value is not None:
                if not isinstance(value, (int, float)) or not math.isfinite(value):
                    raise ValueError('invalid raw stress')
                peaks[label] = max(peaks[label], float(value))
    if any(not math.isfinite(v) for v in peaks.values()):
        raise ValueError('empty raw block')
    book = openpyxl.load_workbook(SUMMARY, read_only=True, data_only=True)
    if len(book.worksheets) != 1:
        raise ValueError('unexpected summary workbook structure')
    summary = list(book.active.iter_rows(values_only=True))
    if len(summary) != 21:
        raise ValueError('unexpected summary row count')
    records = []
    for start in range(0, 21, 3):
        head, strength = summary[start], summary[start+1]
        if strength[0] != 'Maximum strengths/MPa':
            raise ValueError('unexpected summary strength row')
        for label, value in zip(head[1:4], strength[1:4]):
            if not isinstance(label, str) or not isinstance(value, (int, float)) or not math.isfinite(value):
                raise ValueError('invalid summary entry')
            # Publisher abbreviates 45Deg to 45 in summary labels only.
            canonical = label.replace('45-', '45Deg-', 1) if label.startswith('45-') else label
            same = peaks.get(canonical)
            matching = [name for name, peak in peaks.items() if abs(peak - value) <= TOLERANCE_MPA]
            records.append({'summary_label': label, 'literal_label_compared': canonical, 'summary_strength_mpa': value, 'same_label_peak_mpa': same, 'same_label_match': same is not None and abs(same-value) <= TOLERANCE_MPA, 'all_peak_value_matches': matching})
    if len({r['literal_label_compared'] for r in records}) != len(records):
        raise ValueError('duplicate summary labels')
    result = {'dataset_doi':'10.17632/8jxw5533py.2','raw_workbook_sha256':sha(RAW),'summary_workbook_sha256':sha(SUMMARY),'script_sha256':sha(Path(__file__).resolve()),'openpyxl_version':openpyxl.__version__,'absolute_peak_matching_tolerance_mpa':TOLERANCE_MPA,'literal_raw_block_count':len(names),'summary_label_count':len(records),'summary_labels_missing_from_raw':[r['literal_label_compared'] for r in records if r['same_label_peak_mpa'] is None], 'raw_labels_missing_from_summary': sorted(set(names)-{r['literal_label_compared'] for r in records}), 'same_label_matches':sum(r['same_label_match'] for r in records),'same_label_disagreements':sum(r['same_label_peak_mpa'] is not None and not r['same_label_match'] for r in records),'records':records,'limitations':['peak equality is not proof of specimen identity or independence','45Deg normalization is explicit string interpretation','no relabeling, fit, axis mapping, calibration or physical validation']}
    OUT.write_text(json.dumps(result, indent=2)+'\n')
    print(json.dumps({k:v for k,v in result.items() if k not in ('records','limitations')},indent=2))


if __name__ == '__main__':
    main()
