#!/usr/bin/env python3
"""Replay retained accepted inputs and require byte-identical scientific outputs."""
import argparse
import hashlib
import json
from pathlib import Path
import shutil
import subprocess
import time


def sha(path):
    with path.open('rb') as stream:
        return hashlib.file_digest(stream, 'sha256').hexdigest()


def tree(folder):
    result = {}
    for path in folder.rglob('*'):
        if path.is_symlink():
            raise ValueError('symlink in result tree')
        if path.is_file():
            result[str(path.relative_to(folder))] = sha(path)
    return result


def require(condition, message):
    if not condition:
        raise ValueError(message)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    for name in ('worker', 'verifier', 'plan', 'output'):
        p.add_argument('--' + name, type=Path, required=True)
    a = p.parse_args()
    require(not a.output.exists(), 'output exists')
    plan = json.loads(a.plan.read_bytes())
    require(plan['criterion'] == 'exact_output_bytes' and plan['qualification'] == 'research_only_unqualified', 'plan scope')
    a.output.mkdir()
    shutil.copy2(a.plan, a.output / 'plan-at-execution.json')
    shutil.copy2(Path(__file__), a.output / 'runner-at-execution.py')
    report = {'status': 'failed', 'worker_sha256': sha(a.worker), 'verifier_sha256': sha(a.verifier),
              'plan_sha256': sha(a.plan), 'script_sha256': sha(Path(__file__)), 'rows': []}
    try:
        for index, case in enumerate(plan['cases']):
            require(sha(Path(case['input'])) == case['input_sha256'] and
                    tree(Path(case['expected'])) == case['expected_tree_sha256'], 'retained artifact changed')
            folder = a.output / str(index)
            folder.mkdir()
            start = time.monotonic()
            with (folder / 'worker.stdout').open('wb') as out, (folder / 'worker.stderr').open('wb') as err:
                run = subprocess.run([a.worker, case['input'], folder / 'worker'], stdout=out, stderr=err, timeout=900)
            require(run.returncode == 0, 'worker failed: ' + case['name'])
            actual = tree(folder / 'worker')
            require(actual == case['expected_tree_sha256'], 'scientific output differs: ' + case['name'])
            with (folder / 'verifier.stdout').open('wb') as out, (folder / 'verifier.stderr').open('wb') as err:
                check = subprocess.run([a.verifier, folder / 'worker', case['input'], case['input_sha256']], stdout=out, stderr=err, timeout=900)
            require(check.returncode == 0, 'verifier failed: ' + case['name'])
            report['rows'].append({'name': case['name'], 'input_sha256': case['input_sha256'],
                                   'identical_files': len(actual), 'elapsed_s': time.monotonic() - start,
                                   'verifier_output_sha256': sha(folder / 'verifier.stdout')})
            print(json.dumps(report['rows'][-1]), flush=True)
        require(sha(a.worker) == report['worker_sha256'] and sha(a.verifier) == report['verifier_sha256'], 'executable changed')
        report.update(status='passed', qualification='research_only_unqualified',
                      limitations=['exact scientific result replay is not a new independent reference calculation',
                                   'inherits original geometry/material/reference scope and qualification limits',
                                   'no source authentication or physical validation'])
    except Exception as error:
        report['error'] = str(error)
        raise
    finally:
        (a.output / 'receipt.json').write_text(json.dumps(report, indent=2) + '\n')


if __name__ == '__main__':
    main()
