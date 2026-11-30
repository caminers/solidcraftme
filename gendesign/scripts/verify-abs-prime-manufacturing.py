#!/usr/bin/env python3
"""Check preserved ABS manufacturing records without claiming specimen linkage."""
import argparse
from collections import Counter
from datetime import datetime
import hashlib
import json
import math
from pathlib import Path
import re
import struct
import zlib

import openpyxl

ROOT = Path(__file__).resolve().parents[1]
DATA = ROOT / 'data/measurements/abs-prime-aon3d-reference'


def require(value, message):
    if not value:
        raise ValueError(message)


def sha(path):
    with path.open('rb') as stream:
        return hashlib.file_digest(stream, 'sha256').hexdigest()


def code_commands(text):
    """Only executable lines; semicolon comments are never treated as commands."""
    commands = []
    for line_no, line in enumerate(text.splitlines(), 1):
        active = line.split(';', 1)[0].strip()
        if not active:
            continue
        parts = active.split()
        command = parts[0]
        if command not in {'M104', 'M109', 'M140', 'M190', 'M141', 'M191'} and not re.fullmatch(r'T\d+', command):
            continue
        args = {}
        for word in parts[1:]:
            require(re.fullmatch(r'[A-Z][-+]?\d+(?:\.\d+)?', word), 'unsupported selected G-code argument')
            require(word[0] not in args, 'duplicate selected G-code argument')
            value = float(word[1:])
            require(math.isfinite(value), 'nonfinite G-code value')
            args[word[0]] = value
        commands.append({'line': line_no, 'command': command, 'arguments': args})
    return commands


def cooling_rows(sheet):
    require(tuple(c.value for c in sheet[2])[:5] ==
            ('Script Timestamp', 'Chamber current', 'Chanber target', ' Bed current', ' Bed target'), 'cooling columns changed')
    rows, incomplete = [], []
    for index, row in enumerate(sheet.iter_rows(min_row=3, values_only=True), 3):
        if all(v is None for v in row[:5]):
            continue
        if not isinstance(row[0], str):
            raise ValueError('unsupported timestamp value')
        try:
            timestamp = datetime.fromisoformat(row[0])
        except ValueError:
            require(row[0] == '2023-01-11T' and all(v is None for v in row[1:5]) and not incomplete,
                    'unexpected incomplete cooling record')
            incomplete.append({'row': index, 'timestamp_text': row[0], 'reason': 'truncated timestamp; no channel values'})
            continue
        require(not incomplete, 'valid cooling data follows incomplete tail')
        require(timestamp.tzinfo is None and all(isinstance(v, (int, float)) and not isinstance(v, bool)
                and math.isfinite(v) for v in row[1:5]), 'invalid cooling values')
        require(not rows or timestamp > rows[-1][1], 'nonmonotonic cooling clock')
        rows.append((index, timestamp, *row[1:5]))
    require(rows, 'empty cooling series')
    return rows, incomplete


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--data', type=Path, default=DATA)
    p.add_argument('--output', type=Path, required=True)
    a = p.parse_args()
    require(not a.output.exists(), 'output exists')
    folder = a.data / 'manufacturing-selected-20261028'
    receipt = json.loads((folder / 'receipt.json').read_bytes())
    source = json.loads((a.data / 'source.json').read_bytes())
    central = (a.data / 'archive-central-directory.bin').read_bytes()
    require(sha(a.data / 'archive-central-directory.bin') == source['stored_files']['archive-central-directory.bin']
            == receipt['central_directory_sha256'], 'central directory identity')
    entries, pos = {}, 0
    while pos < len(central):
        h = struct.unpack_from('<4s6H3I5H2I', central, pos)
        require(h[0] == b'PK\x01\x02', 'central signature')
        n, extra, comment = h[10:13]
        name = central[pos + 46:pos + 46 + n].decode()
        require(name not in entries, 'duplicate central name')
        entries[name] = h
        pos += 46 + n + extra + comment
    require(pos == len(central), 'central length')
    required = {'factory-notes.txt', 'cooling-notes.txt', 'D638-14-coupons-v1.gcode', 'printer-cooling-profile.xlsx'}
    require({x['retained_name'] for x in receipt['members']} == required and len(receipt['members']) == len(required), 'member set')
    for item in receipt['members']:
        name = item['retained_name']
        raw = (folder / name).read_bytes()
        packed = (folder / (name + '.deflate')).read_bytes()
        h = entries[item['archive_member']]
        require(sha(folder / name) == item['content_sha256'] and
                sha(folder / (name + '.deflate')) == item['compressed_sha256'] and
                len(raw) == item['uncompressed_bytes'] == h[9] and len(packed) == h[8] and
                h[16] == item['local_header_offset'] and zlib.crc32(raw) == h[7] and
                zlib.decompress(packed, -15) == raw, 'retained member mismatch')
    text = (folder / 'D638-14-coupons-v1.gcode').read_text()
    settings = {}
    for line in text.splitlines():
        match = re.fullmatch(r';\s{3}([A-Za-z][A-Za-z0-9]*),(.*)', line)
        if match:
            require(match[1] not in settings, 'duplicate setting header')
            settings[match[1]] = match[2]
    keys = ['processName', 'applyToModels', 'profileName', 'profileVersion', 'extruderDiameter',
            'extruderWidth', 'primaryExtruder', 'layerHeight', 'infillPercentage',
            'perimeterOutlines', 'topSolidLayers', 'bottomSolidLayers', 'defaultSpeed',
            'temperatureName', 'temperatureSetpointTemperatures', 'temperatureSetpointLayers',
            'temperatureSetpointCount', 'temperatureHeatedBed', 'endingGcode']
    require(all(key in settings for key in keys), 'settings header incomplete')
    require(settings['primaryExtruder'] == '0' and settings['layerHeight'] == '0.2', 'reference configuration changed')
    commands = code_commands(text)
    processes = sorted(set(re.findall(r'^; process (.+)$', text, re.M)))
    require(processes == ['Process-v6 Type1', 'Process-v6 Type2'], 'process marker set')
    rows, incomplete = cooling_rows(openpyxl.load_workbook(folder / 'printer-cooling-profile.xlsx', read_only=True, data_only=True)['Temperatures'])
    # Run segments preserve the original clock and target channels. They are not
    # joined to tensile records without an explicit specimen/run association.
    segments = []
    for row in rows:
        targets = (row[3], row[5])
        if not segments or segments[-1]['target_c'] != list(targets):
            segments.append({'first_row': row[0], 'first_timestamp': row[1].isoformat(),
                             'target_c': list(targets), 'rows': 0})
        segments[-1].update(last_row=row[0], last_timestamp=row[1].isoformat(), rows=segments[-1]['rows'] + 1)
    logger = a.data / 'supporting-selected-20261027/Logger_Dog-bone tensile.xlsx'
    logger_receipt = json.loads((a.data / 'supporting-selected-20261027/receipt.json').read_bytes())
    expected = next(x for x in logger_receipt['members'] if x['label'] == 'temperature-logger')['content_sha256']
    require(sha(logger) == expected, 'tensile logger identity')
    w = openpyxl.load_workbook(logger, read_only=True, data_only=True)
    sheet = w['Data']
    require(sheet.cell(1, 2).value == 'Date-Time (EST)', 'tensile logger clock header')
    logger_rows = [row for row in sheet.iter_rows(min_row=2, max_col=4, values_only=True)
                   if isinstance(row[1], datetime) and all(isinstance(v, (int, float)) and
                   not isinstance(v, bool) and math.isfinite(v) for v in row[2:4])]
    require(len(logger_rows) == 283, 'tensile logger data row count')
    dates = sorted({row[1].date().isoformat() for row in logger_rows})
    report = {'status': 'verified_records_not_specimen_qualified', 'analysis_admitted': False,
              'manufacturing_receipt_sha256': sha(folder / 'receipt.json'),
              'script_sha256': sha(Path(__file__)), 'header_settings': {k: settings[k] for k in keys},
              'generator_line': text.splitlines()[0], 'generated_time_text': text.splitlines()[1],
              'process_markers': processes, 'executable_thermal_and_tool_commands': commands,
              'cooling': {'valid_rows': len(rows), 'incomplete_rows_preserved': incomplete,
                          'first_timestamp': rows[0][1].isoformat(), 'last_timestamp': rows[-1][1].isoformat(),
                          'timezone': 'not_reported', 'units': 'degrees C per author notes; timestamps relayed without conversion',
                          'chamber_current_c_range': [min(x[2] for x in rows), max(x[2] for x in rows)],
                          'bed_current_c_range': [min(x[4] for x in rows), max(x[4] for x in rows)],
                          'target_segments': segments}, 'tensile_environment_logger_dates': dates,
              'specimen_links': {'gcode_to_DB_I_1_through_6': 'not_established',
                                 'cooling_to_DB_I_1_through_6': 'not_established',
                                 'individual_specimen_to_environment_clock': 'not_established'},
              'limitations': ['settings and active commands are reported files, not verified printer execution',
                              'one settings header accompanies two process names; do not apply it blindly to every process',
                              'January 2023 cooling run is later than November 2022 tensile environment log',
                              'the cooling experiment is not established as the actual pre-test thermal history of the tensile specimens',
                              'converted coupon measurements and missing acquisition originals remain unresolved',
                              'no elastic constants fitted and no material or process applicability admitted']}
    with a.output.open('x') as stream:
        json.dump(report, stream, indent=2, allow_nan=False)
        stream.write('\n')
    print(json.dumps({'status': report['status'], 'cooling_rows': len(rows), 'tensile_logger_dates': dates}))


if __name__ == '__main__':
    main()
