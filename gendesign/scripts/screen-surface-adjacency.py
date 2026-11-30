#!/usr/bin/env python3
"""Diagnostic shared-vertex triangle-pair screening; not a robust predicate."""
import hashlib
import json
import xml.etree.ElementTree as ET
import zipfile
from collections import defaultdict
from itertools import combinations
from pathlib import Path

import numpy as np

ROOT = Path(__file__).resolve().parents[1]
GUARD = 1e-12  # mm


def classify(points, triangles, include_unresolved=False):
    p = np.asarray(points, dtype=float)
    t = np.asarray(triangles, dtype=np.int64)
    if p.ndim != 2 or p.shape[1] != 3 or not np.isfinite(p).all():
        raise ValueError("invalid points")
    if t.ndim != 2 or t.shape[1] != 3 or (t < 0).any() or (t >= len(p)).any():
        raise ValueError("invalid triangles")
    if any(len(set(row)) != 3 for row in t):
        raise ValueError("repeated vertex")
    vertices = p[t]
    normal = np.cross(vertices[:, 1]-vertices[:, 0], vertices[:, 2]-vertices[:, 0])
    lengths = np.linalg.norm(normal, axis=1)
    if (lengths == 0).any() or not np.isfinite(lengths).all():
        raise ValueError("degenerate triangles")
    by_vertex = defaultdict(list)
    for i, row in enumerate(t):
        for vertex in row:
            by_vertex[int(vertex)].append(i)
    pairs = sorted({pair for group in by_vertex.values() for pair in combinations(group, 2)})
    counts = {"pairs": len(pairs), "shared_vertex_only": 0, "shared_edge": 0,
              "duplicate_triangle": 0, "distinct_plane_edge": 0,
              "separated_at_contact": 0, "unresolved": 0,
              "unresolved_vertex_only": 0, "unresolved_edge": 0, "unresolved_duplicate": 0}
    examples = []
    all_unresolved = []
    for start in range(0, len(pairs), 4096):
        batch = np.asarray(pairs[start:start+4096], dtype=np.int64)
        if not len(batch):
            continue
        ia, ib = batch[:, 0], batch[:, 1]
        common_a = np.any(t[ia, :, None] == t[ib, None, :], axis=2)
        common_b = np.any(t[ib, :, None] == t[ia, None, :], axis=2)
        ncommon = common_a.sum(axis=1)
        counts["shared_vertex_only"] += int((ncommon == 1).sum())
        counts["shared_edge"] += int((ncommon == 2).sum())
        counts["duplicate_triangle"] += int((ncommon == 3).sum())
        origin = vertices[ia, np.argmax(common_a, axis=1)]
        a, b = vertices[ia] - origin[:, None, :], vertices[ib] - origin[:, None, :]
        # For a shared edge, only the nonshared vertex matters for the plane test.
        distance = np.einsum("ijk,ik->ij", b, normal[ia])
        distinct = (ncommon == 2) & np.any((~common_b) & (np.abs(distance) > GUARD * lengths[ia, None]), axis=1)
        counts["distinct_plane_edge"] += int(distinct.sum())
        ea = np.roll(a, -1, axis=1) - a
        eb = np.roll(b, -1, axis=1) - b
        axes = [np.cross(ea[:, x], eb[:, y]) for x in range(3) for y in range(3)]
        axes += [np.cross(normal[ia], ea[:, x]) for x in range(3)]
        axes += [np.cross(normal[ib], eb[:, x]) for x in range(3)]
        axes += [normal[ia] / lengths[ia, None] + normal[ib] / lengths[ib, None],
                 normal[ia] / lengths[ia, None] - normal[ib] / lengths[ib, None]]
        # Bisectors between in-plane edge normals can separate vertex fans when
        # either individual edge axis places another vertex exactly on contact.
        in_plane = axes[9:15]
        normalized = []
        for axis in in_plane:
            size = np.linalg.norm(axis, axis=1)
            normalized.append(np.divide(axis, size[:, None], out=np.zeros_like(axis), where=size[:, None] > 0))
        for x, y in combinations(range(6), 2):
            axes.append(normalized[x] + normalized[y])
            axes.append(normalized[x] - normalized[y])
        cleared = np.zeros(len(batch), dtype=bool)
        for axis in axes:
            size = np.linalg.norm(axis, axis=1)
            guard = GUARD * size
            pa = np.einsum("ijk,ik->ij", a, axis)
            pb = np.einsum("ijk,ik->ij", b, axis)
            shared_near_zero = (np.where(common_a, np.abs(pa), 0).max(axis=1) <= guard) & (np.where(common_b, np.abs(pb), 0).max(axis=1) <= guard)
            apos = np.all(common_a | (pa > guard[:, None]), axis=1)
            aneg = np.all(common_a | (pa < -guard[:, None]), axis=1)
            bpos = np.all(common_b | (pb > guard[:, None]), axis=1)
            bneg = np.all(common_b | (pb < -guard[:, None]), axis=1)
            cleared |= (size > 0) & (ncommon < 3) & shared_near_zero & ((apos & bneg) | (aneg & bpos))
        projected = cleared & ~distinct
        counts["separated_at_contact"] += int(projected.sum())
        unresolved = ~(distinct | projected)
        counts["unresolved"] += int(unresolved.sum())
        counts["unresolved_vertex_only"] += int((unresolved & (ncommon == 1)).sum())
        counts["unresolved_edge"] += int((unresolved & (ncommon == 2)).sum())
        counts["unresolved_duplicate"] += int((unresolved & (ncommon == 3)).sum())
        examples.extend(batch[unresolved][:max(0, 25-len(examples))].tolist())
        if include_unresolved:
            all_unresolved.extend(batch[unresolved].tolist())
    counts["first_unresolved_pairs"] = examples
    if include_unresolved:
        counts["unresolved_pairs"] = all_unresolved
    return counts


def main():
    path = ROOT / "outputs/stage2-benchmarks/host-tight-welded.3mf"
    raw = path.read_bytes()
    with zipfile.ZipFile(path) as archive:
        root = ET.fromstring(archive.read("3D/3dmodel.model"))
    if root.get("unit") != "millimeter":
        raise ValueError("unexpected units")
    objects = [o for o in root.iter() if o.tag.endswith("object") and o.get("id") == "2"]
    if len(objects) != 1:
        raise ValueError("object identity")
    obj = objects[0]
    points = [[float(v.get(k)) for k in ("x", "y", "z")] for v in obj.iter() if v.tag.endswith("vertex")]
    triangles = [[int(e.get(k)) for k in ("v1", "v2", "v3")] for e in obj.iter() if e.tag.endswith("triangle")]
    report = classify(points, triangles)
    report.update({"source_sha256": hashlib.sha256(raw).hexdigest(),
                   "script_sha256": hashlib.sha256(Path(__file__).read_bytes()).hexdigest(),
                   "object_id": 2, "distance_guard_mm": GUARD, "numpy_version": np.__version__,
                   "qualification": "diagnostic_only_not_intersection_certification",
                   "limitations": ["floating-point predicates are not certified",
                                   "near-zero shared projections are treated as contact for screening only",
                                   "unresolved pairs are not classified as intersections",
                                   "no CAD fidelity or near-contact clearance guarantee"]})
    (ROOT / "outputs/stage2-benchmarks/host-tight-adjacency-screen.json").write_text(json.dumps(report, indent=2) + "\n")
    print(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
