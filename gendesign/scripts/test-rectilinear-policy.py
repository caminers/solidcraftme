#!/usr/bin/env python3
"""Exercise opt-in rectilinear policy on a captured synthetic research input."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[1]
BUNDLE = ROOT / 'outputs/stage2-benchmarks/inprocess-reopened-scheduler-20261027/bundle'
WORKER = ROOT / 'target/release/gendesign-research-worker'
VERIFIER = ROOT / 'target/release/examples/verify_multicase'
OLD_WORKER = ROOT / 'outputs/stage2-research-runtime-20261027/bin/gendesign-research-worker'

def sha(data):
    return hashlib.sha256(data).hexdigest()

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--output', required=True, type=Path)
    args = parser.parse_args()
    args.output.mkdir()
    manifest = json.loads((BUNDLE / 'manifest.json').read_bytes())
    source = (BUNDLE / 'blobs' / manifest['attempt_input_sha256']).read_bytes()
    if sha(source) != manifest['attempt_input_sha256']:
        raise ValueError('input digest mismatch')
    study = json.loads(source)
    study['mesh_screen_policy']['require_rectilinear_partition'] = True
    raw = json.dumps(study, separators=(',', ':'), allow_nan=False).encode()
    inp = args.output / 'input.json'
    inp.write_bytes(raw)
    out = args.output / 'worker-result'
    run = subprocess.run([str(WORKER), str(inp.resolve()), str(out.resolve())], capture_output=True, text=True, timeout=120)
    if run.returncode:
        raise RuntimeError('worker failed: ' + run.stderr)
    verified = subprocess.run([str(VERIFIER), str(out.resolve()), str(inp.resolve()), sha(raw)], capture_output=True, text=True, timeout=120)
    if verified.returncode:
        raise RuntimeError('verification failed: ' + verified.stderr)
    (args.output / 'verification.json').write_text(verified.stdout)
    old = subprocess.run([str(OLD_WORKER), str(inp.resolve()), str((args.output / 'old-result').resolve())], capture_output=True, text=True, timeout=120)
    if old.returncode == 0 or 'unknown field' not in old.stderr:
        raise RuntimeError('old worker did not refuse new policy: ' + old.stderr)
    # Shear every point affinely: positive Jacobians and topology are preserved,
    # while the resulting mesh is not an axis-aligned rectilinear partition.
    for point in study['study']['mesh']['nodes_m']:
        point[0] += .25 * point[2]
    warped = args.output / 'sheared.json'
    warped.write_text(json.dumps(study, separators=(',', ':'), allow_nan=False))
    bad = subprocess.run([str(WORKER), str(warped.resolve()), str((args.output / 'sheared-result').resolve())], capture_output=True, text=True, timeout=120)
    if bad.returncode == 0 or 'RESEARCH_MESH_POLICY_RECTILINEAR_FAILED' not in bad.stderr or (args.output / 'sheared-result/manifest.json').exists():
        raise RuntimeError('sheared mesh not refused: ' + bad.stderr)
    receipt = {'status': 'passed', 'input_sha256': sha(raw), 'source_attempt_sha256': sha(source),
        'rectilinear_worker_and_verifier': 'passed', 'sheared_input': 'refused before manifest',
        'old_worker': 'unknown new field refused',
        'worker_sha256': sha(WORKER.read_bytes()), 'verifier_sha256': sha(VERIFIER.read_bytes()),
        'old_worker_sha256': sha(OLD_WORKER.read_bytes()), 'script_sha256': sha(Path(__file__).read_bytes()),
        'qualification': 'research_only_unqualified',
        'limitations': ['no CAD correspondence or boundary qualification', 'synthetic material and loads', 'no socket or desktop']}
    (args.output / 'receipt.json').write_text(json.dumps(receipt, indent=2) + '\n')
    print(json.dumps(receipt, indent=2))

if __name__ == '__main__':
    main()
