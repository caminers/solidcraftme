#!/usr/bin/env python3
"""Independently check exact witness certificates for both saved surfaces."""
import argparse
import hashlib
import json
from collections import Counter
from pathlib import Path
import numpy as np

ROOT = Path(__file__).resolve().parents[1]
BASE = ROOT / 'outputs/stage2-benchmarks'
SURFACE = BASE / 'spatial-surface-pair-bracket-hashchecked-20261027/surface.json'
MESH = BASE / 'bracket-chord-expanded-trial-fixed-20261027/mesh.json'
FACES = ((0,3,2,1),(4,5,6,7),(0,1,5,4),(1,2,6,5),(2,3,7,6),(3,0,4,7))

def sha(path):
    with path.open('rb') as f:
        return hashlib.file_digest(f, 'sha256').hexdigest()

def midpoint(a, b):
    out = []
    for x, y in zip(a, b, strict=True):
        assert (x + y) % 2 == 0
        out.append((x + y) // 2)
    return tuple(out)

def within(points, witness, limit):
    return all(sum((a-b)**2 for a, b in zip(p, witness, strict=True)) <= limit**2 for p in points)

def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--report', type=Path, required=True)
    p.add_argument('--proof', type=Path, required=True)
    p.add_argument('--output', type=Path, required=True)
    args = p.parse_args()
    if args.output.exists():
        raise ValueError('OUTPUT_EXISTS')
    report = json.loads(args.report.read_bytes())
    assert sha(args.proof) == report['proof_sha256']
    assert sha(SURFACE) == report['source_sha256'] and sha(MESH) == report['mesh_sha256']
    surface, mesh = json.loads(SURFACE.read_bytes()), json.loads(MESH.read_bytes())
    scale = int(report['scale_denominator_per_m'])
    def convert(points):
        result = []
        for p in points:
            q = []
            for x in p:
                n, d = float(x).as_integer_ratio()
                assert scale % d == 0
                q.append(n * (scale // d))
            result.append(tuple(q))
        return result
    source, nodes = convert(surface['points_m']), convert(mesh['nodes_m'])
    # Recover exterior faces independently by multiplicity, preserving the first
    # occurrence order that defines the certificate's witness indexing.
    ordered = [tuple(cell[i] for i in face) for cell in mesh['cells'] for face in FACES]
    counts = Counter(tuple(sorted(face)) for face in ordered)
    assert max(counts.values()) <= 2
    faces = [face for face in ordered if counts[tuple(sorted(face))] == 1]
    witnesses, patches = [], []
    for face in faces:
        a, b, c, d = (nodes[i] for i in face)
        low, high = (a, midpoint(a,b), b), (d, midpoint(d,c), c)
        grid = {(i,j): (low[i], midpoint(low[i],high[i]), high[i])[j] for i in range(3) for j in range(3)}
        witnesses.extend(grid[i,j] for i in range(3) for j in range(3))
        patches.extend((grid[i,j],grid[i+1,j],grid[i+1,j+1],grid[i,j+1]) for i in range(2) for j in range(2))
    proof = np.load(args.proof, allow_pickle=False)
    leaf_w, patch_w = proof['leaf_witnesses'], proof['patch_witnesses']
    assert leaf_w.ndim == patch_w.ndim == 1
    assert len(leaf_w) == 4 * len(surface['triangles']) == report['capture_to_mesh']['leaves']
    assert len(patch_w) == len(patches) == report['mesh_to_capture']['patches']
    assert len(faces) == report['exterior_bilinear_faces'] and len(witnesses) == report['mesh_surface_witnesses']
    limit_a, limit_b = int(report['capture_to_mesh']['upper_numerator']), int(report['mesh_to_capture']['upper_numerator'])
    assert limit_a >= 0 and limit_b >= 0
    cursor = 0
    for tri in surface['triangles']:
        ids = tri['vertices']
        assert len(ids) == 3 and len(set(ids)) == 3 and all(0 <= i < len(source) for i in ids)
        a, b, c = (source[i] for i in ids)
        ab, bc, ca = midpoint(a,b), midpoint(b,c), midpoint(c,a)
        children = ((a,ab,ca),(ab,b,bc),(ca,bc,c),(ab,bc,ca))
        for child in children:
            index = int(leaf_w[cursor]); cursor += 1
            assert 0 <= index < len(witnesses) and within(child, witnesses[index], limit_a)
    for patch, index in zip(patches, patch_w, strict=True):
        index = int(index)
        assert 0 <= index < len(source) and within(patch, source[index], limit_b)
    result = {'status': 'all_control_point_inequalities_verified', 'report_sha256': sha(args.report),
              'proof_sha256': sha(args.proof), 'auditor_sha256': sha(Path(__file__)),
              'source_triangle_leaves_checked': cursor, 'mesh_bilinear_patches_checked': len(patches),
              'limitations': ['proof covers parsed binary64 representations, not native CAD', 'face extraction and input interpretations share assumptions with generator', 'bounds do not establish mesh injectivity or engineering acceptance']}
    with args.output.open('x') as f:
        json.dump(result, f, indent=2); f.write('\n')
    print(json.dumps(result, indent=2))

if __name__ == '__main__':
    main()
