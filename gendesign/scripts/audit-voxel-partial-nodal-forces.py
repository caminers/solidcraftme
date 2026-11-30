#!/usr/bin/env python3
"""Independently integrate bilinear nodal loads on retained voxel patch faces."""
import argparse
import hashlib
import json
import math
from pathlib import Path

import numpy as np
import shapely
from shapely.geometry import Polygon

ROOT = Path(__file__).resolve().parents[1]
RUN = ROOT / 'outputs/stage2-benchmarks/bracket-index-voxel-partial-overlap-20261027'


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--output', required=True, type=Path)
    args = parser.parse_args()
    if args.output.exists():
        raise ValueError('DESTINATION_EXISTS')
    receipt_path = RUN / 'receipt.json'
    receipt = json.loads(receipt_path.read_bytes())
    record = next(x for x in receipt['results'] if x['name'] == 'load')
    inp, out = RUN / 'load-input.json', RUN / 'load-result.json'
    if record['status'] != 'computed' or sha(inp) != record['input_sha256'] or sha(out) != record['result_sha256']:
        raise ValueError('INPUT_IDENTITY')
    data, result = json.loads(inp.read_bytes()), json.loads(out.read_bytes())
    load = data['load']
    nodes = np.asarray(data['mesh']['nodes_m'], dtype=float)
    origin, u, v = map(np.asarray, (load['plane_origin_m'], load['plane_u'], load['plane_v']))
    def project(p):
        q = np.asarray(p) - origin
        return (float(q @ u), float(q @ v))
    source = [Polygon([project(p) for p in tri]) for tri in load['source_triangles_m']]
    if any(not g.is_valid or g.area <= 0 for g in source):
        raise ValueError('INVALID_SOURCE')
    union = shapely.union_all(source)
    if union.area <= 0 or abs(sum(g.area for g in source) - union.area) > 1e-12:
        raise ValueError('OVERLAPPING_SOURCE')
    density = np.asarray(load['resultant_n']) / union.area
    assembled = {}
    for face in load['faces']:
        coords = np.asarray([project(nodes[i]) for i in face])
        lo, hi = coords.min(axis=0), coords.max(axis=0)
        if np.any(hi <= lo) or len({tuple(p) for p in coords}) != 4 or any(not all(abs(p[j] - lo[j]) < 1e-12 or abs(p[j] - hi[j]) < 1e-12 for j in range(2)) for p in coords):
            raise ValueError('NON_RECTANGULAR_FACE')
        polygon = Polygon(coords)
        if not polygon.is_valid or abs(polygon.area - np.prod(hi-lo)) > 1e-12:
            raise ValueError('INVALID_FACE')
        intersection = polygon.intersection(union)
        if intersection.is_empty or intersection.area == 0:
            continue
        pieces = list(shapely.constrained_delaunay_triangles(intersection).geoms)
        if abs(sum(t.area for t in pieces) - intersection.area) > 1e-12:
            raise ValueError('TRIANGULATION_AREA')
        for tri in pieces:
            vertices = np.asarray(tri.exterior.coords[:3])
            for i in range(3):
                point = (vertices.sum(axis=0) + 3 * vertices[i]) / 6.0
                t = (point - lo) / (hi-lo)
                for node, corner in zip(face, coords):
                    weights = [t[j] if abs(corner[j]-hi[j]) < 1e-12 else 1-t[j] for j in range(2)]
                    assembled[node] = assembled.get(node, np.zeros(3)) + density * (tri.area / 3) * weights[0] * weights[1]
    actual = {}
    for item in result['forces']:
        node = item['node']
        if node in actual:
            raise ValueError('DUPLICATE_FORCE_NODE')
        actual[node] = np.asarray(item['force_n'])
    keys = sorted(set(assembled) | set(actual))
    ref = math.sqrt(sum(float(actual.get(i, np.zeros(3)) @ actual.get(i, np.zeros(3))) for i in keys))
    difference = math.sqrt(sum(float((assembled.get(i, np.zeros(3))-actual.get(i, np.zeros(3))) @ (assembled.get(i, np.zeros(3))-actual.get(i, np.zeros(3)))) for i in keys))
    force = sum(assembled.values(), np.zeros(3))
    moment_origin = np.asarray(load['moment_origin_m'])
    moment = sum((np.cross(nodes[i]-moment_origin, f) for i, f in assembled.items()), np.zeros(3))
    fe = float(np.linalg.norm(force - result['transferred_force_n']))
    me = float(np.linalg.norm(moment - result['transferred_moment_nm']))
    rel = difference / ref if ref > 0 else None
    passed = set(assembled) == set(actual) and rel is not None and math.isfinite(rel) and rel <= 1e-7 and fe <= 1e-8 and me <= 1e-10
    report = {'status': 'passed' if passed else 'failed', 'nodes_expected': len(assembled), 'nodes_actual': len(actual), 'matching_node_sets': set(assembled) == set(actual), 'nodal_force_relative_l2': rel, 'force_difference_n': fe, 'moment_difference_nm': me, 'input_sha256': sha(inp), 'output_sha256': sha(out), 'receipt_sha256': sha(receipt_path), 'script_sha256': sha(Path(__file__)), 'numpy_version': np.__version__, 'shapely_version': shapely.__version__, 'limitations': ['same captured triangles and voxel faces', 'floating polygon union and triangulation', 'does not qualify CAD, support, mesh, or physical material', 'previous boundary acceptance screens remain failed']}
    with args.output.open('x') as f:
        json.dump(report, f, indent=2, allow_nan=False)
        f.write('\n')
    print(json.dumps(report, indent=2))
    if not passed:
        raise SystemExit(1)


if __name__ == '__main__':
    main()
