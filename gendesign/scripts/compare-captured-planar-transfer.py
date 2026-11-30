#!/usr/bin/env python3
"""Compare reusable Rust uniform transfer with the polygon reference fixture."""
import contextlib
import hashlib
import io
import json
import math
import runpy
import subprocess
import tempfile
import xml.etree.ElementTree as ET
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT/"outputs/stage2-benchmarks"
SOURCE = OUT/"host-tight-welded.3mf"
REFERENCE = OUT/"uniform-source-overlap-nodal-refined3.json"
TRANSFER = OUT/"uniform-source-overlap-transfer-refined3.json"
CASE = OUT/"native-six-uniform-overlap-case.json"
READER = ROOT/"scripts/inspect-native-six-boundary.py"
PROBE = ROOT/"target/release/examples/captured_planar_overlap_probe"
sha = lambda p: hashlib.sha256(p.read_bytes()).hexdigest()
norm = lambda v: math.sqrt(sum(x*x for x in v))


def main():
    with contextlib.redirect_stdout(io.StringIO()):
        native = runpy.run_path(str(READER))
    record = json.loads(TRANSFER.read_bytes())
    if record["source_sha256"]!=sha(SOURCE) or record["mesh_sha256"]!=sha(native["model"]) or record["nodal_sha256"]!=sha(REFERENCE):
        raise ValueError("source identities")
    labels = sorted(native["nodes"])
    indices = {n:i for i,n in enumerate(labels)}
    case = json.loads(CASE.read_bytes())
    faces=[]
    for (element,side),tags in native["face_tags"].items():
        matching = [t for t in tags if t[0]==1 and t[2]=="F2:side:a"]
        if not matching:
            continue
        if len(matching)!=1 or any(t[0]==1 and t[2]!="F2:side:a" for t in tags):
            raise ValueError("ambiguous face")
        ids = [native["elements"][element][i] for i in native["v"].faces[side-1]]
        if native["inc"][tuple(sorted(ids))] != 1:
            raise ValueError("nonexterior face")
        faces.append([indices[n] for n in ids])
    with zipfile.ZipFile(SOURCE) as z:
        root=ET.fromstring(z.read("3D/3dmodel.model"))
    if root.get("unit")!="millimeter":raise ValueError("units")
    obj=next(o for o in root.iter() if o.tag.endswith("object") and o.get("id")=="2")
    points=[[float(v.get(k))/1000 for k in ("x","y","z")] for v in obj.iter() if v.tag.endswith("vertex")]
    attr="{https://github.com/bherbruck/solidcraft/formats/3mf-face-tags/2026/10}face"
    triangles=[[points[int(t.get(k))] for k in ("v1","v2","v3")] for t in obj.iter() if t.tag.endswith("triangle") and t.get(attr)=="1"]
    request={"mesh":case["mesh"],"request":{"mesh_faces":faces,"expected_surface_sha256":sha(SOURCE),"source_object_id":2,"source_face_index":1,
             "surface_weld_tolerance_m":1e-9,"plane_origin_m":[0,0,0],"plane_u":[1,0,0],"plane_v":[0,1,0],
             "plane_tolerance_m":1e-9,"resultant_n":[0,-10,0],"moment_origin_m":[0,0,0]}}
    raw=json.dumps(request,separators=(",",":"),allow_nan=False).encode()
    with tempfile.TemporaryDirectory(prefix="gendesign-planar-overlap-") as td:
        inp=Path(td)/"input.json";inp.write_bytes(raw)
        run=subprocess.run([str(PROBE),str(inp),str(SOURCE)],check=True,capture_output=True,text=True,timeout=90)
        captured=json.loads(run.stdout)
        if captured["source_surface_sha256"]!=sha(SOURCE) or captured["source_object_id"]!=2 or captured["source_face_index"]!=1 or captured["source_triangle_count"]!=len(triangles) or captured["self_intersections_checked"]:
            raise ValueError("captured identity or qualification mismatch")
        result=captured["transfer"]
    original=json.loads(REFERENCE.read_bytes())
    previous=json.loads((OUT/"uniform-source-overlap-nodal-refined.json").read_bytes())
    if set(previous)!=set(original):raise ValueError("quadrature reference node mismatch")
    quadrature_change=norm([previous[k]-original[k] for k in original])/norm(original.values())
    expected={indices[int(n)]:value for n,value in original.items()}
    actual={f["node"]:f["force_n"][1] for f in result["forces"]}
    if len(actual)!=len(result["forces"]):raise ValueError("duplicate force node")
    keys=set(expected)|set(actual)
    scale=norm(expected.values())
    if scale<=1e-12:raise ValueError("zero comparison scale")
    vector_error=norm([actual.get(k,0.)-expected.get(k,0.) for k in keys])/scale
    force_error=abs(result["transferred_force_n"][1]+10.)/10.
    analytic=json.loads((OUT/"analytic-load-face-comparison.json").read_bytes())["analytic_moment_nm"][2]
    moment_error=abs(result["transferred_moment_nm"][2]-analytic)/abs(analytic)
    passed=vector_error<=1e-6 and force_error<=1e-6 and moment_error<=1e-6 and quadrature_change<=1e-6
    report={"input_sha256":hashlib.sha256(raw).hexdigest(),"source_sha256":sha(SOURCE),"reference_nodal_sha256":sha(REFERENCE),
            "mesh_sha256":sha(native["model"]),"probe_sha256":sha(PROBE),"script_sha256":sha(Path(__file__)),
            "source_triangles":len(triangles),"source_object_id":captured["source_object_id"],"source_face_index":captured["source_face_index"],"max_weld_displacement_m":captured["max_weld_displacement_m"],"self_intersections_checked":captured["self_intersections_checked"],"faces":len(faces),"rust_loaded_nodes":len(actual),
            "nodal_force_relative_l2":vector_error,"reference_depth2_to_depth3_relative_l2":quadrature_change,"force_relative_error":force_error,"analytic_moment_relative_error":moment_error,
            "source_overlap_candidate_pairs":result["source_candidate_pairs_checked"],"mesh_overlap_candidate_pairs":result["mesh_candidate_pairs_checked"],
            "rust_uncovered_fraction":result["uncovered_fraction"],"max_inverse_error_m":result["max_inverse_error_m"],
            "passed":passed,"qualification":"research_only_unqualified",
            "limitations":["Rust uses unsnapped floats and reference uses a 1e-8 mm polygon grid",
                           "not independently qualified for overlapping triangles or mesh faces",
                           "no general CAD mapping, support or calibration qualification"]}
    (OUT/"captured-planar-transfer-comparison.json").write_text(json.dumps(report,indent=2)+"\n")
    print(json.dumps(report,indent=2))
    if not passed:raise SystemExit(1)


if __name__=="__main__":main()
