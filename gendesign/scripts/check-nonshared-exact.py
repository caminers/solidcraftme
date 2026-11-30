#!/usr/bin/env python3
"""Exact integer separating-axis diagnostic for nonshared triangle pairs."""
import hashlib
import importlib.util
import json
import xml.etree.ElementTree as ET
import zipfile
from pathlib import Path

import numpy as np

ROOT = Path(__file__).resolve().parents[1]
HELPER = ROOT / "scripts/check-all-shared-exact.py"
spec = importlib.util.spec_from_file_location("shared_exact", HELPER)
helper = importlib.util.module_from_spec(spec)
spec.loader.exec_module(helper)
sub, cross, dot = helper.exact.sub, helper.exact.cross, helper.exact.dot


def intersect(a, b):
    ea = [sub(a[(i+1) % 3], a[i]) for i in range(3)]
    eb = [sub(b[(i+1) % 3], b[i]) for i in range(3)]
    na, nb = cross(ea[0], ea[1]), cross(eb[0], eb[1])
    if dot(na, na) == 0 or dot(nb, nb) == 0:
        raise ValueError("degenerate triangle")
    axes = [na, nb] + [cross(x, y) for x in ea for y in eb]
    axes += [cross(na, x) for x in ea] + [cross(nb, x) for x in eb]
    for axis in axes:
        if not any(axis):
            continue
        pa = [dot(axis, p) for p in a]
        pb = [dot(axis, p) for p in b]
        if max(pa) < min(pb) or max(pb) < min(pa):
            return False
    return True


def classify(points, triangles):
    p = np.asarray(points, dtype=float)
    t = np.asarray(triangles, dtype=np.int64)
    if p.ndim != 2 or p.shape[1] != 3 or not np.isfinite(p).all():
        raise ValueError("invalid points")
    if t.ndim != 2 or t.shape[1] != 3 or (t < 0).any() or (t >= len(p)).any():
        raise ValueError("invalid triangles")
    ip, denominator = helper.integer_points(points)
    vertices = p[t]
    lower, upper = vertices.min(axis=1), vertices.max(axis=1)
    order = np.argsort(lower[:, 0], kind="stable")
    sorted_lower = lower[order, 0]
    examined = shared = hits = 0
    examples = []
    for pos, i in enumerate(order):
        end = np.searchsorted(sorted_lower, upper[i, 0], side="right")
        candidates = order[pos+1:end]
        overlap = np.all(lower[candidates, 1:] <= upper[i, 1:], axis=1) & np.all(upper[candidates, 1:] >= lower[i, 1:], axis=1)
        candidates = candidates[overlap]
        sharing = np.any(t[candidates, :, None] == t[i][None, None, :], axis=(1, 2))
        shared += int(sharing.sum())
        for j in candidates[~sharing]:
            examined += 1
            if intersect([ip[k] for k in t[i]], [ip[k] for k in t[j]]):
                hits += 1
                if len(examples) < 25:
                    examples.append([int(i), int(j)])
    return {"shared_index_pairs_skipped": shared, "nonshared_aabb_pairs_examined": examined,
            "intersecting_nonshared_pairs": hits, "first_intersections": examples,
            "integer_grid_denominator_power_of_two": denominator.bit_length()-1}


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
    report.update({"source_sha256": hashlib.sha256(raw).hexdigest(), "object_id": 2,
                   "script_sha256": hashlib.sha256(Path(__file__).read_bytes()).hexdigest(),
                   "helper_sha256": hashlib.sha256(HELPER.read_bytes()).hexdigest(),
                   "qualification": "research_diagnostic_only",
                   "limitations": ["exact for parsed binary64 coordinates only", "shared-index pairs checked separately",
                                   "algorithm and parser need independent review", "no near-contact or CAD fidelity guarantee"]})
    (ROOT / "outputs/stage2-benchmarks/host-tight-nonshared-exact.json").write_text(json.dumps(report, indent=2) + "\n")
    print(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
