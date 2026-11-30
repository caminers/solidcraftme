#!/usr/bin/env python3
"""Fixture-specific planar source-overlap uniform load to Hex8 face nodes."""
import contextlib
import hashlib
import io
import json
import math
import runpy
import xml.etree.ElementTree as ET
import zipfile
from collections import defaultdict
from pathlib import Path

import shapely
from shapely.geometry import Polygon
from shapely.ops import unary_union

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "outputs/stage2-benchmarks"
SOURCE = OUT / "host-tight-welded.3mf"
READER = ROOT / "scripts/inspect-native-six-boundary.py"
FEASIBILITY = OUT / "uniform-source-overlap-feasibility.json"
ANALYTIC = OUT / "analytic-load-face-comparison.json"
GRID = 1e-8
SIGNS = [(-1,-1), (1,-1), (1,1), (-1,1)]


def shape_at(quad, point):
    """Inverse a planar bilinear quad; reject points outside its tolerance."""
    u = v = 0.
    for _ in range(30):
        weights = [(1+x*u)*(1+y*v)/4 for x,y in SIGNS]
        du = [x*(1+y*v)/4 for x,y in SIGNS]
        dv = [y*(1+x*u)/4 for x,y in SIGNS]
        residual = [sum(weights[i]*quad[i][j] for i in range(4))-point[j] for j in range(2)]
        a = [sum(du[i]*quad[i][j] for i in range(4)) for j in range(2)]
        b = [sum(dv[i]*quad[i][j] for i in range(4)) for j in range(2)]
        det = a[0]*b[1]-a[1]*b[0]
        if not math.isfinite(det) or abs(det) < 1e-14:
            raise ValueError("degenerate quad map")
        step_u = (residual[0]*b[1]-residual[1]*b[0])/det
        step_v = (a[0]*residual[1]-a[1]*residual[0])/det
        u -= step_u
        v -= step_v
        if max(abs(step_u), abs(step_v)) < 1e-12:
            break
    else:
        raise ValueError("quad inverse did not converge")
    weights = [(1+x*u)*(1+y*v)/4 for x,y in SIGNS]
    error = math.hypot(*(sum(weights[i]*quad[i][j] for i in range(4))-point[j] for j in range(2)))
    if max(abs(u), abs(v)) > 1+1e-6 or error > 1e-8 or min(weights) < -1e-6:
        raise ValueError("point outside quad or inaccurate inverse")
    return weights, error


def polygon(points):
    if any(abs(p[2]) > 1e-7 for p in points):
        raise ValueError("nonplanar face")
    result = shapely.set_precision(Polygon([(p[0], p[1]) for p in points]), GRID)
    if result.is_empty or not result.is_valid or result.area <= 0:
        raise ValueError("invalid polygon")
    return result


def parts(geometry):
    if geometry.geom_type == "Polygon":
        return [geometry]
    if geometry.geom_type in ("GeometryCollection", "MultiPolygon"):
        return [p for g in geometry.geoms for p in parts(g)]
    return []


def subdivide(triangle, depth):
    if depth == 0:
        yield triangle
        return
    a,b,c = triangle
    midpoint = lambda p,q: ((p[0]+q[0])/2,(p[1]+q[1])/2)
    ab,bc,ca = midpoint(a,b),midpoint(b,c),midpoint(c,a)
    for child in ((a,ab,ca),(ab,b,bc),(ca,bc,c),(ab,bc,ca)):
        yield from subdivide(child, depth-1)


def main():
    with contextlib.redirect_stdout(io.StringIO()):
        mesh = runpy.run_path(str(READER))
    with zipfile.ZipFile(SOURCE) as package:
        root = ET.fromstring(package.read("3D/3dmodel.model"))
    if root.get("unit") != "millimeter":
        raise ValueError("units")
    obj = next(o for o in root.iter() if o.tag.endswith("object") and o.get("id") == "2")
    vertices = [[float(v.get(k)) for k in ("x", "y", "z")] for v in obj.iter() if v.tag.endswith("vertex")]
    attr = "{https://github.com/bherbruck/solidcraft/formats/3mf-face-tags/2026/10}face"
    source = unary_union([polygon([vertices[int(t.get(k))] for k in ("v1", "v2", "v3")])
                          for t in obj.iter() if t.tag.endswith("triangle") and t.get(attr) == "1"])
    if source.is_empty or not source.is_valid or source.area <= 0:
        raise ValueError("source patch invalid")
    density = -10. / source.area
    loads = defaultdict(float)
    count = triangles = 0
    integrated_area = max_error = 0.
    for (element, side), tags in mesh["face_tags"].items():
        matching = [t for t in tags if t[0] == 1 and t[2] == "F2:side:a"]
        if not matching:
            continue
        if len(matching) != 1 or any(t[0] == 1 and t[2] != "F2:side:a" for t in tags):
            raise ValueError("ambiguous face tags")
        ids = [mesh["elements"][element][i] for i in mesh["v"].faces[side-1]]
        if mesh["inc"][tuple(sorted(ids))] != 1:
            raise ValueError("nonexterior face")
        quad = [mesh["nodes"][i] for i in ids]
        clipped = polygon(quad).intersection(source)
        count += 1
        for part in parts(clipped):
            if part.area <= 0:
                continue
            tessellation = shapely.constrained_delaunay_triangles(part)
            pieces = [g for g in tessellation.geoms if g.geom_type == "Polygon" and g.area > 0]
            if abs(sum(p.area for p in pieces)-part.area) > 1e-8 * max(1., part.area):
                raise ValueError("intersection triangulation area mismatch")
            for tri in pieces:
                coords = list(tri.exterior.coords)[:3]
                integrated_area += tri.area
                triangles += 1
                for subtriangle in subdivide(coords, 3):
                    for major in range(3):
                        point = [sum(subtriangle[i][j]*(2/3 if i == major else 1/6) for i in range(3)) for j in range(2)]
                        weights, error = shape_at(quad, point)
                        max_error = max(max_error, error)
                        for node, weight in zip(ids, weights):
                            loads[node] += density * tri.area / (64*3) * weight
    force = sum(loads.values())
    mz = sum(mesh["nodes"][node][0]/1000 * fy for node, fy in loads.items())
    overlap = json.loads(FEASIBILITY.read_bytes())
    analytic = json.loads(ANALYTIC.read_bytes())["analytic_moment_nm"][2]
    reference_force = overlap["source_force_n"][1]
    source_moment = overlap["source_moment_nm"][2]
    overlap_force = overlap["overlap_force_n"][1]
    overlap_moment = overlap["overlap_moment_nm"][2]
    norm_force = abs(force-reference_force)/abs(reference_force)
    norm_moment = abs(mz-source_moment)/abs(source_moment)
    overlap_force_error = abs(force-overlap_force)/abs(reference_force)
    overlap_moment_error = abs(mz-overlap_moment)/abs(source_moment)
    analytic_error = abs(mz-analytic)/abs(analytic)
    nodal = {str(node): value for node, value in sorted(loads.items())}
    nodal_bytes = (json.dumps(nodal, sort_keys=True, separators=(",", ":"), allow_nan=False)+"\n").encode()
    (OUT / "uniform-source-overlap-nodal-refined3.json").write_bytes(nodal_bytes)
    sha = lambda p: hashlib.sha256(p.read_bytes()).hexdigest()
    report = {"source_sha256": sha(SOURCE), "mesh_sha256": sha(mesh["model"]),
              "feasibility_sha256": sha(FEASIBILITY), "analytic_sha256": sha(ANALYTIC),
              "script_sha256": sha(Path(__file__)), "nodal_sha256": hashlib.sha256(nodal_bytes).hexdigest(),
              "quad_faces": count, "clipped_triangles": triangles, "loaded_nodes": len(loads),
              "source_area_mm2": source.area, "integrated_area_mm2": integrated_area,
              "density_n_per_mm2": density, "max_inverse_error_mm": max_error,
              "force_n": [0.,force,0.], "moment_nm": [0.,0.,mz],
              "force_relative_error": norm_force, "moment_relative_error": norm_moment,
              "analytic_moment_relative_error": analytic_error,
              "overlap_force_relative_error": overlap_force_error, "overlap_moment_relative_error": overlap_moment_error,
              "gate_pass": norm_force <= 1e-6 and norm_moment <= 1e-6 and analytic_error <= 1e-6
                           and overlap_force_error <= 1e-9 and overlap_moment_error <= 1e-9,
              "qualification": "research_only_unqualified",
              "limitations": ["single planar fixture and finite polygon precision", "source and mesh geometry remain unqualified",
                              "no support-DOF mapping, mesh refinement or calibrated material",
                              "constant traction is applied only to the geometric overlap; missing area is not compensated"]}
    (OUT / "uniform-source-overlap-transfer-refined3.json").write_text(json.dumps(report, indent=2) + "\n")
    print(json.dumps(report, indent=2))
    if not report["gate_pass"]:
        raise SystemExit(1)


if __name__ == "__main__":
    main()
