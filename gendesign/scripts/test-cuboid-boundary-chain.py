#!/usr/bin/env python3
"""Exercise combined captured cuboid and boundary replay screening."""
import argparse
import hashlib
import json
from pathlib import Path
import shutil
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
CLI = ROOT / 'target/release/gendesign'
VALID = ROOT / 'outputs/stage2-benchmarks/host-rectilinear-policy-20261027/bundle'
NO_EVIDENCE = ROOT / 'outputs/stage2-benchmarks/cuboid-no-boundary-fixture-20261027/bundle'

def sha(data):
    return hashlib.sha256(data).hexdigest()

def call(command, path, obj):
    return subprocess.run([str(CLI), command, str(path), str(obj)], capture_output=True, text=True, timeout=120)

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--output', type=Path, required=True)
    args = parser.parse_args()
    if args.output.exists():
        raise ValueError('destination exists')
    success = call('inspect-research-cuboid-chain', VALID, 2)
    if success.returncode:
        raise RuntimeError(success.stderr)
    report = json.loads(success.stdout)
    if (report['analysis_admitted'] is not False or report['object_id'] != 2
            or report['boundary_replay']['replay_status'] != 'all_cases_replayed'
            or report['cuboid']['status'] != 'matched_parsed_tessellation_only'):
        raise ValueError('unexpected chain report')
    isolated = call('inspect-research-cuboid', NO_EVIDENCE, 2)
    if isolated.returncode or json.loads(isolated.stdout)['classification']['status'] != 'matched_parsed_tessellation_only':
        raise ValueError('negative fixture does not have a matching cuboid mesh')
    missing = call('inspect-research-cuboid-chain', NO_EVIDENCE, 2)
    if missing.returncode == 0 or 'CUBOID_CHAIN_REPLAY_INCOMPLETE' not in missing.stderr:
        raise ValueError('missing boundary evidence not refused')
    wrong = call('inspect-research-cuboid-chain', VALID, 999999)
    if wrong.returncode == 0:
        raise ValueError('wrong object accepted')
    with tempfile.TemporaryDirectory(prefix='cuboid-chain-') as td:
        dest = Path(td) / 'bundle'
        shutil.copytree(VALID, dest)
        manifest = json.loads((dest / 'manifest.json').read_text())
        blob = dest / 'blobs' / manifest['revision']['surface']['digest']
        blob.write_bytes(blob.read_bytes() + b' ')
        if call('inspect-research-cuboid-chain', dest, 2).returncode == 0:
            raise ValueError('corrupted surface accepted')
    receipt = {'status': 'passed', 'report': report, 'missing_requests_refused': True,
               'wrong_object_refused': True, 'corrupted_surface_refused': True,
               'source_manifest_sha256': sha((VALID / 'manifest.json').read_bytes()),
               'no_evidence_manifest_sha256': sha((NO_EVIDENCE / 'manifest.json').read_bytes()),
               'cli_sha256': sha(CLI.read_bytes()), 'script_sha256': sha(Path(__file__).read_bytes()),
               'limitations': ['same-implementation replay', 'parsed tessellation is not an exact CAD certificate', 'no physical material or structural qualification']}
    with args.output.open('x') as out:
        json.dump(receipt, out, indent=2)
        out.write('\n')
    print('Captured cuboid and all boundary requests replayed; negative cases refused.')

if __name__ == '__main__':
    main()
