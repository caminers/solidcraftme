#!/usr/bin/env python3
"""Exact sufficient separation for closed Hex8 cells at a shared warped face."""
import argparse
from collections import Counter, defaultdict
import hashlib
import importlib.util
import json
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
BASE = ROOT / 'outputs/stage2-benchmarks'
MESH = BASE / 'bracket-chord-expanded-trial-fixed-20261027/mesh.json'
PAIRS = BASE / 'bracket-chord-shared-unresolved-20261027.json'
PRIOR = BASE / 'bracket-chord-warped-faces-20261027.json'
HELPER = ROOT / 'scripts/audit-warped-hex-coefficients.py'
spec = importlib.util.spec_from_file_location('coefficients_audit', HELPER)
h = importlib.util.module_from_spec(spec)
spec.loader.exec_module(h)

def sha(path):
    with path.open('rb') as f:
        return hashlib.file_digest(f, 'sha256').hexdigest()

def same_cycle(a, b):
    return any(tuple(b) == tuple((list(a[i:])+list(a[:i]))[::direction])
               for i in range(4) for direction in (1,-1))

def sign_and_zero_face(cell, face_ids, points, form):
    local = [i for i, node in enumerate(cell) if node in face_ids]
    shared_planes = [(axis, side) for axis in range(3) for side in (0, 1)
                     if len(local) == 4 and all(h.old.BITS[i][axis] == side for i in local)]
    if len(shared_planes) != 1:
        raise ValueError('FACE_PARAMETER_INVALID')
    axis, shared_side = shared_planes[0]
    errors, _, coeff = h.compare([points[i] for i in cell], form)
    if errors: raise ValueError('COEFFICIENT_CONSTRUCTIONS_DISAGREE')
    if all(x >= 0 for x in coeff) and any(x > 0 for x in coeff): sign = 1
    elif all(x <= 0 for x in coeff) and any(x < 0 for x in coeff): sign = -1
    else: return 0
    def at(idx): return coeff[(idx[0]*3+idx[1])*3+idx[2]]
    for i in range(3):
        for j in range(3):
            pos = [0, 0, 0]; other = [k for k in range(3) if k != axis]
            pos[axis] = 2 * shared_side; pos[other[0]] = i; pos[other[1]] = j
            if at(pos) != 0: raise ValueError('SHARED_FACE_NOT_ZERO')
    other = [k for k in range(3) if k != axis]
    for i in (0, 2):
        for j in (0, 2):
            pos = [0, 0, 0]; pos[axis] = 2 * (1-shared_side); pos[other[0]] = i; pos[other[1]] = j
            if sign * at(pos) <= 0: return 0
    return sign

def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--output', type=Path, required=True)
    p.add_argument('--remaining', type=Path, required=True)
    args = p.parse_args()
    if args.output.exists() or args.remaining.exists(): raise ValueError('OUTPUT_EXISTS')
    previous = json.loads(PRIOR.read_bytes()); pairs = json.loads(PAIRS.read_bytes())
    if previous['mesh_sha256'] != sha(MESH) or previous['input_pairs_sha256'] != sha(PAIRS) or previous['revisited'] != len(pairs):
        raise ValueError('PRIOR_IDENTITY')
    mesh = json.loads(MESH.read_bytes()); cells = mesh['cells']
    ratios = [[float(x).as_integer_ratio() for x in row] for row in mesh['nodes_m']]
    den = max(d for row in ratios for _, d in row)
    points = [tuple(n * (den // d) for n,d in row) for row in ratios]
    owners = defaultdict(list)
    for i, cell in enumerate(cells):
        for face in h.base.FACES:
            ordered = tuple(cell[k] for k in face)
            owners[frozenset(ordered)].append((i, ordered))
    counts = Counter(); remaining = []
    for pair in pairs:
        i,j = pair['cells']; shared = frozenset(pair['shared_nodes']); owners_pair = owners[shared]
        if (len(owners_pair) != 2 or {v[0] for v in owners_pair} != {i,j}
            or frozenset(cells[i]) & frozenset(cells[j]) != shared
            or not same_cycle(owners_pair[0][1], owners_pair[1][1])):
            raise ValueError('FACE_IDENTITY_OR_CYCLE_INVALID')
        form = h.old.surface([points[k] for k in owners_pair[0][1]])
        if not form[-1]: raise ValueError('SURFACE_DEGENERATE')
        signs = [sign_and_zero_face(cells[k], shared, points, form) for k in (i,j)]
        if signs[0]*signs[1] == -1:
            counts['closed_images_separated_except_shared_face'] += 1
        else:
            counts['inconclusive'] += 1; remaining.append(pair)
    with args.remaining.open('x') as f: json.dump(remaining, f, separators=(',',':')); f.write('\n')
    report = {'status':'completed_sufficient_screen','pairs':len(pairs),'counts':dict(counts),
              'mesh_sha256':sha(MESH),'input_pairs_sha256':sha(PAIRS),'prior_sha256':sha(PRIOR),
              'remaining_sha256':sha(args.remaining),'helper_sha256':sha(HELPER),'script_sha256':sha(Path(__file__)),
              'method':'opposite weak Bernstein signs plus strictly signed opposite-face corner coefficients; exact dyadic input',
              'limitations':['sufficient condition only; inconclusive is not an intersection','two coefficient constructions share input, face ordering and implicit surface equation','does not prove individual cell injectivity or contacts outside this pair set','parsed binary64 mesh only; no native CAD or physical validation']}
    with args.output.open('x') as f: json.dump(report, f, indent=2); f.write('\n')
    print(json.dumps(report, indent=2))

if __name__ == '__main__': main()
