#!/usr/bin/env python3
"""Conservative floating-point broad-phase diagnostic; not an intersection certificate."""
import hashlib
import json
import sys
import xml.etree.ElementTree as ET
import zipfile
from pathlib import Path

import numpy as np

ROOT = Path(__file__).resolve().parents[1]
GUARD_MM = 1e-12


def screen(points, triangles):
    points = np.asarray(points, dtype=np.float64)
    triangles = np.asarray(triangles, dtype=np.int64)
    if points.ndim != 2 or points.shape[1] != 3 or not np.isfinite(points).all():
        raise ValueError("invalid points")
    if triangles.ndim != 2 or triangles.shape[1] != 3 or (triangles < 0).any() or (triangles >= len(points)).any():
        raise ValueError("invalid triangles")
    vertices = points[triangles]
    lower, upper = vertices.min(axis=1), vertices.max(axis=1)
    normals = np.cross(vertices[:, 1] - vertices[:, 0], vertices[:, 2] - vertices[:, 0])
    norm = np.linalg.norm(normals, axis=1)
    if (norm == 0).any() or not np.isfinite(norm).all():
        raise ValueError("degenerate or nonfinite triangles")
    order = np.argsort(lower[:, 0], kind="stable")
    sorted_lower = lower[order, 0]
    aabb_pairs = shared_pairs = separated_pairs = axis_separated_pairs = unresolved_pairs = 0
    examples = []
    for pos, i in enumerate(order):
        end = np.searchsorted(sorted_lower, upper[i, 0], side="right")
        candidates = order[pos + 1:end]
        overlap = np.all(lower[candidates, 1:] <= upper[i, 1:], axis=1) & np.all(upper[candidates, 1:] >= lower[i, 1:], axis=1)
        candidates = candidates[overlap]
        aabb_pairs += len(candidates)
        shared = np.any(triangles[candidates, :, None] == triangles[i][None, None, :], axis=(1, 2))
        shared_pairs += int(shared.sum())
        candidates = candidates[~shared]
        if not len(candidates):
            continue
        # Plane evaluations use a guard in physical distance, scaled by normal length.
        d1 = np.einsum("ijk,k->ij", vertices[candidates] - vertices[i, 0], normals[i])
        d2 = np.einsum("ijk,ik->ij", vertices[i][None, :, :] - vertices[candidates, 0, None, :], normals[candidates])
        separated = ((d1 > GUARD_MM * norm[i]).all(axis=1) | (d1 < -GUARD_MM * norm[i]).all(axis=1)
                     | (d2 > GUARD_MM * norm[candidates, None]).all(axis=1)
                     | (d2 < -GUARD_MM * norm[candidates, None]).all(axis=1))
        separated_pairs += int(separated.sum())
        unresolved = candidates[~separated]
        # Any separating projection proves separation in exact arithmetic. Add
        # edge cross-products and in-plane axes for coplanar triangles. Floating
        # arithmetic and the guard still make this a diagnostic, not a proof.
        if len(unresolved):
            a = vertices[i] - vertices[i, 0]
            b = vertices[unresolved] - vertices[i, 0]
            ea = np.roll(a, -1, axis=0) - a
            eb = np.roll(b, -1, axis=1) - b
            cleared = np.zeros(len(unresolved), dtype=bool)
            axes = [np.cross(ea[x], eb[:, y, :]) for x in range(3) for y in range(3)]
            axes += [np.broadcast_to(np.cross(normals[i], ea[x]), (len(unresolved), 3)) for x in range(3)]
            axes += [np.cross(normals[unresolved], eb[:, x, :]) for x in range(3)]
            for axis in axes:
                size = np.linalg.norm(axis, axis=1)
                pa = np.einsum("jk,ik->ij", a, axis)
                pb = np.einsum("ijk,ik->ij", b, axis)
                gap = GUARD_MM * size
                cleared |= (pa.max(axis=1) + gap < pb.min(axis=1)) | (pb.max(axis=1) + gap < pa.min(axis=1))
            axis_separated_pairs += int(cleared.sum())
            unresolved = unresolved[~cleared]
        unresolved_pairs += len(unresolved)
        examples.extend([[int(i), int(j)] for j in unresolved[:max(0, 25-len(examples))]])
    return {"triangles": len(triangles), "overlapping_aabb_pairs": int(aabb_pairs),
            "shared_vertex_pairs_skipped": int(shared_pairs), "plane_separated_pairs": int(separated_pairs),
            "other_axis_separated_pairs": int(axis_separated_pairs),
            "unresolved_nonadjacent_pairs": int(unresolved_pairs), "first_unresolved_pairs": examples}


def main():
    path = ROOT / "outputs/stage2-benchmarks/host-tight-welded.3mf"
    raw = path.read_bytes()
    with zipfile.ZipFile(path) as archive:
        root = ET.fromstring(archive.read("3D/3dmodel.model"))
    if root.get("unit") != "millimeter":
        raise ValueError("unexpected units")
    objects = [o for o in root.iter() if o.tag.endswith("object") and o.get("id") == "2"]
    if len(objects) != 1:
        raise ValueError("object not uniquely identified")
    obj = objects[0]
    points = [[float(v.get(k)) for k in ("x", "y", "z")] for v in obj.iter() if v.tag.endswith("vertex")]
    triangles = [[int(t.get(k)) for k in ("v1", "v2", "v3")] for t in obj.iter() if t.tag.endswith("triangle")]
    result = screen(points, triangles)
    result.update({"source_sha256": hashlib.sha256(raw).hexdigest(),
                   "script_sha256": hashlib.sha256(Path(__file__).read_bytes()).hexdigest(),
                   "object_id": 2, "distance_guard_mm": GUARD_MM, "numpy_version": np.__version__,
                   "qualification": "diagnostic_only_not_intersection_certification",
                   "limitations": ["floating-point plane predicates are not certified",
                                   "all pairs sharing a vertex are skipped",
                                   "unresolved pairs are not classified as intersections",
                                   "does not prove CAD geometry fidelity"]})
    out = ROOT / "outputs/stage2-benchmarks/host-tight-triangle-screen.json"
    out.write_text(json.dumps(result, indent=2) + "\n")
    print(json.dumps(result, indent=2))


if __name__ == "__main__":
    if len(sys.argv) != 1:
        raise SystemExit("No arguments accepted")
    main()
