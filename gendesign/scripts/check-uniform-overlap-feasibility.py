#!/usr/bin/env python3
"""Test overlap-only uniform load transfer without compensating missing area."""
import contextlib
import hashlib
import io
import json
import math
import runpy
import xml.etree.ElementTree as ET
import zipfile
from pathlib import Path

import shapely
from shapely.geometry import Polygon
from shapely.ops import unary_union

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "outputs/stage2-benchmarks"
SOURCE = OUT / "host-tight-welded.3mf"
REFERENCE = OUT / "analytic-load-face-comparison.json"
READER = ROOT / "scripts/inspect-native-six-boundary.py"
GRID_MM = 1e-8
TOL = 1e-6


def polygon(points):
    if any(abs(p[2]) > 1e-7 for p in points):
        raise ValueError("nonplanar load patch")
    result = shapely.set_precision(Polygon([(p[0], p[1]) for p in points]), GRID_MM)
    if result.is_empty or not result.is_valid or result.area <= 0:
        raise ValueError("invalid or collapsed polygon")
    return result


def union_clean(polygons):
    result = unary_union(polygons)
    if result.is_empty or not result.is_valid or result.area <= 0:
        raise ValueError("invalid patch union")
    overlap = sum(p.area for p in polygons) - result.area
    if abs(overlap) > 1e-9 * result.area:
        raise ValueError("within-patch overlap")
    return result, overlap


def moment(centroid, force_y):
    return [0., 0., centroid.x * force_y / 1000.]


def main():
    with contextlib.redirect_stdout(io.StringIO()):
        mesh = runpy.run_path(str(READER))
    with zipfile.ZipFile(SOURCE) as package:
        root = ET.fromstring(package.read("3D/3dmodel.model"))
    if root.get("unit") != "millimeter":
        raise ValueError("units")
    objects = [o for o in root.iter() if o.tag.endswith("object") and o.get("id") == "2"]
    if len(objects) != 1:
        raise ValueError("object identity")
    obj = objects[0]
    vertices = [[float(v.get(k)) for k in ("x", "y", "z")] for v in obj.iter() if v.tag.endswith("vertex")]
    tag = "{https://github.com/bherbruck/solidcraft/formats/3mf-face-tags/2026/10}face"
    source_triangles = [polygon([vertices[int(t.get(k))] for k in ("v1", "v2", "v3")])
                        for t in obj.iter() if t.tag.endswith("triangle") and t.get(tag) == "1"]
    quads = []
    for (element, side), tags in mesh["face_tags"].items():
        matching = [t for t in tags if t[0] == 1 and t[2] == "F2:side:a"]
        if not matching:
            continue
        if len(matching) != 1 or any(t[0] == 1 and t[2] != "F2:side:a" for t in tags):
            raise ValueError("ambiguous boundary tag")
        ids = [mesh["elements"][element][i] for i in mesh["v"].faces[side-1]]
        if mesh["inc"][tuple(sorted(ids))] != 1:
            raise ValueError("non-exterior patch")
        quads.append(polygon([mesh["nodes"][i] for i in ids]))
    src, src_overlap = union_clean(source_triangles)
    target, target_overlap = union_clean(quads)
    common = src.intersection(target)
    missing = src.difference(target)
    excess = target.difference(src)
    if common.is_empty or not common.is_valid:
        raise ValueError("invalid intersection")
    force_y = -10.0 * common.area / src.area
    full_moment = moment(src.centroid, -10.)
    overlap_moment = moment(common.centroid, force_y)
    analytic_moment = json.loads(REFERENCE.read_bytes())["analytic_moment_nm"]
    force_error = abs(force_y + 10.) / 10.
    mscale = math.sqrt(sum(v*v for v in full_moment))
    if mscale <= 1e-12:
        raise ValueError("zero moment scale")
    moment_error = math.sqrt(sum((a-b)**2 for a, b in zip(overlap_moment, full_moment))) / mscale
    analytic_scale = math.sqrt(sum(v*v for v in analytic_moment))
    analytic_error = math.sqrt(sum((a-b)**2 for a, b in zip(full_moment, analytic_moment))) / analytic_scale
    sha = lambda p: hashlib.sha256(p.read_bytes()).hexdigest()
    report = {"source_sha256": sha(SOURCE), "mesh_sha256": sha(mesh["model"]),
              "analytic_reference_sha256": sha(REFERENCE), "script_sha256": sha(Path(__file__)),
              "reader_sha256": sha(READER), "precision_grid_mm": GRID_MM,
              "shapely": shapely.__version__, "geos": shapely.geos_version_string,
              "source_triangles": len(source_triangles), "mesh_quads": len(quads),
              "source_area_mm2": src.area, "mesh_area_mm2": target.area,
              "source_minus_mesh_area_mm2": missing.area, "mesh_minus_source_area_mm2": excess.area,
              "source_overlap_area_mm2": src_overlap, "mesh_overlap_area_mm2": target_overlap,
              "source_force_n": [0., -10., 0.], "overlap_force_n": [0., force_y, 0.],
              "source_moment_nm": full_moment, "overlap_moment_nm": overlap_moment,
              "source_vs_analytic_moment_relative_error": analytic_error,
              "overlap_force_relative_error": force_error, "overlap_moment_relative_error": moment_error,
              "gate_relative_tolerance": TOL, "overlap_gate_pass": force_error <= TOL and moment_error <= TOL,
              "qualification": "diagnostic_only",
              "limitations": ["planar polygon operations and finite precision grid are not certified CAD geometry",
                              "no nodal shape-function integration or support mapping",
                              "no compensation for source area not covered by the mesh",
                              "single fixture, no material calibration or mesh qualification"]}
    (OUT / "uniform-source-overlap-feasibility.json").write_text(json.dumps(report, indent=2) + "\n")
    print(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
