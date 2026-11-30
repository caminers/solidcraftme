#!/usr/bin/env python3
"""Verify strict numeric JSON refusal in the packaged research worker."""
import argparse
import copy
import hashlib
import json
from pathlib import Path
import subprocess


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ('worker', 'verifier', 'input', 'output'):
        parser.add_argument('--' + name, type=Path, required=True)
    args = parser.parse_args()
    for name in ('worker', 'verifier', 'input'):
        setattr(args, name, getattr(args, name).resolve(strict=True))
    args.output.mkdir()
    base = json.loads(args.input.read_bytes())
    cases = [('valid_control', None), ('nan_token', b'NaN'), ('infinity_token', b'Infinity'),
             ('negative_infinity_token', b'-Infinity'), ('overflow_number', b'1e400'), ('nan_string', b'"NaN"')]
    report = {'status': 'failed', 'qualification': 'research_only_unqualified', 'source_input_sha256': sha(args.input),
              'worker_sha256': sha(args.worker), 'verifier_sha256': sha(args.verifier), 'script_sha256': sha(Path(__file__)), 'cases': []}
    try:
        for name, token in cases:
            directory = args.output / name
            directory.mkdir()
            inp, result = directory / 'input.json', directory / 'result'
            value = copy.deepcopy(base)
            if token is None:
                raw = args.input.read_bytes()
            else:
                value['study']['material']['young_moduli_pa'][0] = 'NONFINITE_TOKEN'
                raw = json.dumps(value, separators=(',', ':'), allow_nan=False).encode()
                if raw.count(b'"NONFINITE_TOKEN"') != 1:
                    raise ValueError('ambiguous mutation marker')
                raw = raw.replace(b'"NONFINITE_TOKEN"', token)
            inp.write_bytes(raw)
            proc = subprocess.run([str(args.worker), str(inp), str(result)], capture_output=True, timeout=60)
            (directory / 'worker.stdout').write_bytes(proc.stdout)
            (directory / 'worker.stderr').write_bytes(proc.stderr)
            complete = (result / 'manifest.json').is_file()
            if token is None:
                if proc.returncode != 0 or not complete:
                    raise ValueError('valid control failed')
                check = subprocess.run([str(args.verifier), str(result), str(inp), sha(inp)], capture_output=True, timeout=60)
                (directory / 'verifier.stdout').write_bytes(check.stdout)
                (directory / 'verifier.stderr').write_bytes(check.stderr)
                if check.returncode:
                    raise ValueError('valid control verification failed')
            elif proc.returncode == 0 or complete:
                raise ValueError(name + ': malformed/nonfinite numeric value accepted')
            report['cases'].append({'case': name, 'input_sha256': sha(inp), 'exit_code': proc.returncode,
                                    'complete_manifest_present': complete, 'stderr': proc.stderr.decode().strip()})
        if sha(args.worker) != report['worker_sha256'] or sha(args.verifier) != report['verifier_sha256']:
            raise ValueError('executable changed')
        report.update(status='passed', limitations=['JSON/schema refusal; nonfinite numerical operator checks are separate',
                                                  'synthetic direct worker control; no CAD/material qualification'])
    except Exception as error:
        report['error'] = str(error)
        raise
    finally:
        (args.output / 'receipt.json').write_text(json.dumps(report, indent=2, allow_nan=False) + '\n')
    print(json.dumps({'status': report['status'], 'controls': len(report['cases'])}))


if __name__ == '__main__':
    main()
