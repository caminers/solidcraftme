#!/usr/bin/env python3
"""Exact binary64-coordinate cone test for pairs left by the adjacency screen."""
import hashlib
import importlib.util
import json
import xml.etree.ElementTree as ET
import zipfile
from fractions import Fraction
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SCREEN = ROOT / "scripts/screen-surface-adjacency.py"
spec = importlib.util.spec_from_file_location("adjacency", SCREEN)
adjacency = importlib.util.module_from_spec(spec)
spec.loader.exec_module(adjacency)


def sub(a, b):
    return tuple(x-y for x, y in zip(a, b))


def cross(a, b):
    return (a[1]*b[2]-a[2]*b[1], a[2]*b[0]-a[0]*b[2], a[0]*b[1]-a[1]*b[0])


def dot(a, b):
    return sum(x*y for x, y in zip(a, b))


def member(ray, a, b, normal):
    return dot(normal, cross(a, ray)) >= 0 and dot(normal, cross(ray, b)) >= 0


def intersect_beyond_vertex(points, ta, tb):
    shared = set(ta) & set(tb)
    if len(shared) != 1:
        raise ValueError("expected exactly one shared vertex")
    def exact(point):
        return tuple(Fraction.from_float(float(x)) for x in point)
    origin = exact(points[next(iter(shared))])
    aa = [sub(exact(points[i]), origin) for i in ta if i not in shared]
    bb = [sub(exact(points[i]), origin) for i in tb if i not in shared]
    na, nb = cross(*aa), cross(*bb)
    if dot(na, na) == 0 or dot(nb, nb) == 0:
        raise ValueError("degenerate triangle")
    line = cross(na, nb)
    if dot(line, line) != 0:
        return any(member(ray, *aa, na) and member(ray, *bb, nb)
                   for ray in (line, tuple(-x for x in line)))
    return any(member(ray, *bb, nb) for ray in aa) or any(member(ray, *aa, na) for ray in bb)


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
    screened = adjacency.classify(points, triangles, include_unresolved=True)
    pairs = screened["unresolved_pairs"]
    intersections = [pair for pair in pairs if intersect_beyond_vertex(points, triangles[pair[0]], triangles[pair[1]])]
    report = {"source_sha256": hashlib.sha256(raw).hexdigest(),
              "script_sha256": hashlib.sha256(Path(__file__).read_bytes()).hexdigest(),
              "screen_sha256": hashlib.sha256(SCREEN.read_bytes()).hexdigest(),
              "object_id": 2, "screen_unresolved_count": len(pairs),
              "exact_beyond_vertex_intersection_count": len(intersections),
              "first_intersections": intersections[:25],
              "qualification": "research_diagnostic_only",
              "limitations": ["exact over parsed binary64 coordinates, not original CAD geometry",
                              "only pairs left by the floating-point adjacency screen are examined",
                              "boundary-only contacts count as intersections beyond the shared vertex",
                              "not a complete robust whole-mesh self-intersection or clearance check"]}
    (ROOT / "outputs/stage2-benchmarks/host-tight-exact-vertex-pairs.json").write_text(json.dumps(report, indent=2) + "\n")
    print(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
