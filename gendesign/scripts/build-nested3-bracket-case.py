#!/usr/bin/env python3
"""Subdivide the native bracket and transfer its uniform source-overlap load."""
import contextlib
import hashlib
import importlib.util
import io
import json
import math
import runpy
import xml.etree.ElementTree as ET
import zipfile
from collections import Counter, defaultdict
from pathlib import Path

from shapely.ops import unary_union
import shapely

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "outputs/stage2-benchmarks"
BASE = OUT / "native-six-uniform-overlap-case.json"
SOURCE = OUT / "host-tight-welded.3mf"
READER = ROOT / "scripts/inspect-native-six-boundary.py"


def load_module(name, path):
    spec = importlib.util.spec_from_file_location(name, path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


refiner = load_module("refiner", ROOT/"scripts/refine_hex_uniform.py")
transfer = load_module("transfer", ROOT/"scripts/transfer-uniform-overlap.py")
sha = lambda p: hashlib.sha256(p.read_bytes()).hexdigest()


def main():
    with contextlib.redirect_stdout(io.StringIO()):
        native = runpy.run_path(str(READER))
    baseline = json.loads(BASE.read_bytes())
    labels = sorted(native["nodes"])
    indices = {n:i for i,n in enumerate(labels)}
    nodes = [[x/1000 for x in native["nodes"][n]] for n in labels]
    element_labels = sorted(native["elements"])
    cells = [[indices[n] for n in native["elements"][e]] for e in element_labels]
    if baseline["mesh"] != {"nodes_m":nodes, "cells":cells}:
        raise ValueError("baseline mesh identity mismatch")
    positions, refined, grids = refiner.refine(nodes, cells, 3)
    if positions[:len(nodes)] != nodes or len(refined) != 27*len(cells):
        raise ValueError("refinement identity")
    incidence = Counter(tuple(sorted(cell[k] for k in face)) for cell in refined for face in refiner.FACES)
    if any(n not in (1,2) for n in incidence.values()):
        raise ValueError("nonmanifold refined mesh")
    coarse_incidence = Counter(tuple(sorted(cell[k] for k in face)) for cell in cells for face in refiner.FACES)
    if any(n not in (1,2) for n in coarse_incidence.values()) or sum(n == 1 for n in incidence.values()) != 9*sum(n == 1 for n in coarse_incidence.values()):
        raise ValueError("refinement created unexpected boundary faces")
    by_elem = {e:i for i,e in enumerate(element_labels)}
    support, load = [], []
    for (element, side), tags in native["face_tags"].items():
        for name, target in [("F2:bottom",support), ("F2:side:a",load)]:
            matches = [t for t in tags if t[0] == 1 and t[2] == name]
            if not matches:
                continue
            if len(matches)!=1 or any(t[0] == 1 and t[2] != name for t in tags):
                raise ValueError("ambiguous boundary")
            faces = refiner.face_children(grids[by_elem[element]], side-1, 3)
            if any(incidence[tuple(sorted(face))] != 1 for face in faces):
                raise ValueError("refined face is not exterior")
            target.extend(faces)
    if not support or not load:
        raise ValueError("empty boundary")
    with zipfile.ZipFile(SOURCE) as z:
        xml = ET.fromstring(z.read("3D/3dmodel.model"))
    if xml.get("unit") != "millimeter":
        raise ValueError("source units")
    obj = next(o for o in xml.iter() if o.tag.endswith("object") and o.get("id") == "2")
    points = [[float(v.get(k)) for k in ("x","y","z")] for v in obj.iter() if v.tag.endswith("vertex")]
    attr = "{https://github.com/bherbruck/solidcraft/formats/3mf-face-tags/2026/10}face"
    source = unary_union([transfer.polygon([points[int(t.get(k))] for k in ("v1","v2","v3")])
                          for t in obj.iter() if t.tag.endswith("triangle") and t.get(attr) == "1"])
    if not source.is_valid or source.is_empty or source.area <= 0:
        raise ValueError("source patch invalid")
    density = -10/source.area
    forces = defaultdict(float)
    area = max_error = 0.
    for face in load:
        quad = [[x*1000 for x in positions[i]] for i in face]
        for part in transfer.parts(transfer.polygon(quad).intersection(source)):
            if part.area <= 0:
                continue
            pieces = [p for p in shapely.constrained_delaunay_triangles(part).geoms if p.geom_type == "Polygon" and p.area > 0]
            if abs(sum(p.area for p in pieces)-part.area) > 1e-8*max(1.,part.area):
                raise ValueError("triangulation area mismatch")
            for tri in pieces:
                coords = list(tri.exterior.coords)[:3]
                area += tri.area
                for major in range(3):
                    point = [sum(coords[i][j]*(2/3 if i==major else 1/6) for i in range(3)) for j in range(2)]
                    weights,error = transfer.shape_at(quad,point)
                    max_error = max(max_error,error)
                    for node,w in zip(face,weights):
                        forces[node] += density*tri.area*w/3
    fixed = sorted({i for face in support for i in face})
    case = {"mesh":{"nodes_m":positions,"cells":refined},"material":baseline["material"],
            "constraints":[{"node":i,"axis":axis,"displacement_m":0.} for i in fixed for axis in range(3)],
            "forces":[{"node":i,"force_n":[0.,fy,0.]} for i,fy in sorted(forces.items())]}
    force = sum(forces.values())
    moment = sum(positions[i][0]*fy for i,fy in forces.items())
    source_moment = -10*source.centroid.x/1000
    force_error = abs(force+10)/10
    moment_error = abs(moment-source_moment)/abs(source_moment)
    casepath = OUT/"native-six-nested3-uniform-case.json"
    casepath.write_text(json.dumps(case,separators=(",",":"),allow_nan=False)+"\n")
    report = {"base_case_sha256":sha(BASE),"source_sha256":sha(SOURCE),"native_mesh_sha256":sha(native["model"]),
              "case_sha256":sha(casepath),"script_sha256":sha(Path(__file__)),
              "refiner_sha256":sha(ROOT/"scripts/refine_hex_uniform.py"),"transfer_sha256":sha(ROOT/"scripts/transfer-uniform-overlap.py"),
              "nodes":len(positions),"elements":len(refined),"boundary_faces":sum(v==1 for v in incidence.values()),
              "support_faces":len(support),"load_faces":len(load),"support_nodes":len(fixed),
              "loaded_support_nodes":len(set(fixed)&set(forces)),"max_inverse_error_mm":max_error,
              "source_area_mm2":source.area,"integrated_area_mm2":area,"force_n":[0.,force,0.],
              "moment_nm":[0.,0.,moment],"force_relative_error":force_error,"moment_relative_error":moment_error,
              "load_gate_pass":force_error<=1e-6 and moment_error<=1e-6,
              "qualification":"research_only_unqualified",
              "limitations":["subdivides existing approximate trilinear geometry, not CAD re-meshing",
                             "support and load tags inherit unqualified coarse mapping",
                             "synthetic material and finite polygon precision", "one refinement does not prove convergence"]}
    (OUT/"native-six-nested3-uniform-case-report.json").write_text(json.dumps(report,indent=2)+"\n")
    print(json.dumps(report,indent=2))
    if not report["load_gate_pass"]:
        raise SystemExit(1)


if __name__ == "__main__":
    main()
