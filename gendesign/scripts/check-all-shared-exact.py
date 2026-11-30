#!/usr/bin/env python3
"""Exact integer-grid intersection screening for all shared-index triangle pairs."""
import hashlib
import importlib.util
import json
import math
import xml.etree.ElementTree as ET
import zipfile
from collections import defaultdict
from itertools import combinations
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SOURCE = ROOT / "scripts/check-shared-vertex-exact.py"
spec = importlib.util.spec_from_file_location("vertex_exact", SOURCE)
exact = importlib.util.module_from_spec(spec)
spec.loader.exec_module(exact)


def integer_points(points):
    ratios = [[float(x).as_integer_ratio() for x in p] for p in points]
    denominator = max(d for p in ratios for _, d in p)
    assert denominator & (denominator-1) == 0
    return [tuple(n * (denominator // d) for n, d in p) for p in ratios], denominator


def intersects(points, ta, tb):
    shared = set(ta) & set(tb)
    if len(shared) == 3:
        return True
    if len(shared) == 0 or len(shared) > 3:
        raise ValueError("expected shared indices")
    common = sorted(shared)
    origin = points[common[0]]
    aa = [exact.sub(points[i], origin) for i in ta if i not in shared]
    bb = [exact.sub(points[i], origin) for i in tb if i not in shared]
    if len(shared) == 2:
        edge = exact.sub(points[common[1]], origin)
        na = exact.cross(edge, aa[0])
        nb = exact.cross(edge, bb[0])
        if exact.dot(na, na) == 0 or exact.dot(nb, nb) == 0:
            raise ValueError("degenerate triangle")
        normal_cross = exact.cross(na, nb)
        if exact.dot(normal_cross, normal_cross) != 0:
            return False
        return exact.dot(na, nb) > 0
    na, nb = exact.cross(*aa), exact.cross(*bb)
    if exact.dot(na, na) == 0 or exact.dot(nb, nb) == 0:
        raise ValueError("degenerate triangle")
    line = exact.cross(na, nb)
    if exact.dot(line, line) != 0:
        return any(exact.member(ray, *aa, na) and exact.member(ray, *bb, nb)
                   for ray in (line, tuple(-x for x in line)))
    return any(exact.member(ray, *bb, nb) for ray in aa) or any(exact.member(ray, *aa, na) for ray in bb)


def classify(points, triangles):
    if any(not math.isfinite(x) for p in points for x in p):
        raise ValueError("nonfinite coordinates")
    integer, denominator = integer_points(points)
    by_vertex = defaultdict(list)
    for i, tri in enumerate(triangles):
        if len(set(tri)) != 3 or any(v < 0 or v >= len(integer) for v in tri):
            raise ValueError("invalid triangle")
        for v in tri:
            by_vertex[v].append(i)
    pairs = sorted({pair for group in by_vertex.values() for pair in combinations(group, 2)})
    counts = {"shared_vertex_pairs": 0, "shared_edge_pairs": 0, "duplicate_pairs": 0,
              "beyond_shared_vertex": 0, "beyond_shared_edge": 0}
    examples = []
    for a, b in pairs:
        shared = len(set(triangles[a]) & set(triangles[b]))
        counts[{1: "shared_vertex_pairs", 2: "shared_edge_pairs", 3: "duplicate_pairs"}[shared]] += 1
        if intersects(integer, triangles[a], triangles[b]):
            if shared == 1:
                counts["beyond_shared_vertex"] += 1
            elif shared == 2:
                counts["beyond_shared_edge"] += 1
            if len(examples) < 25:
                examples.append([a, b])
    counts.update({"pairs": len(pairs), "integer_grid_denominator_power_of_two": denominator.bit_length()-1,
                   "first_intersections": examples})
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
    report.update({"source_sha256": hashlib.sha256(raw).hexdigest(), "object_id": 2,
                   "script_sha256": hashlib.sha256(Path(__file__).read_bytes()).hexdigest(),
                   "predicate_source_sha256": hashlib.sha256(SOURCE.read_bytes()).hexdigest(),
                   "qualification": "research_diagnostic_only",
                   "limitations": ["exact for parsed binary64 coordinates only", "no nonshared-index pair checks",
                                   "does not establish near-contact clearance or CAD fidelity"]})
    (ROOT / "outputs/stage2-benchmarks/host-tight-all-shared-exact.json").write_text(json.dumps(report, indent=2) + "\n")
    print(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
