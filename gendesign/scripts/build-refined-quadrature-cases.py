#!/usr/bin/env python3
"""Recompute 2x/3x bracket nodal loads with the Rust planar transfer."""
import contextlib
import gc
import hashlib
import importlib.util
import io
import json
import math
import resource
import runpy
import subprocess
import tempfile
import xml.etree.ElementTree as ET
import zipfile
from pathlib import Path

ROOT=Path(__file__).resolve().parents[1]
OUT=ROOT/"outputs/stage2-benchmarks"
BASE=OUT/"native-six-uniform-overlap-case.json"
SOURCE=OUT/"host-tight-welded.3mf"
PROBE=ROOT/"target/release/examples/planar_overlap_probe"
sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
norm=lambda values:math.sqrt(sum(x*x for x in values))
spec=importlib.util.spec_from_file_location("refiner",ROOT/"scripts/refine_hex_uniform.py")
refiner=importlib.util.module_from_spec(spec);spec.loader.exec_module(refiner)


def limit_memory():resource.setrlimit(resource.RLIMIT_AS,(6*1024**3,6*1024**3))


def main():
    with contextlib.redirect_stdout(io.StringIO()):native=runpy.run_path(str(ROOT/"scripts/inspect-native-six-boundary.py"))
    base=json.loads(BASE.read_bytes());labels=sorted(native["nodes"]);indices={n:i for i,n in enumerate(labels)}
    elements=sorted(native["elements"]);cells=[[indices[n] for n in native["elements"][e]] for e in elements]
    if base["mesh"]["cells"]!=cells:raise ValueError("coarse mesh mismatch")
    by_element={e:i for i,e in enumerate(elements)}
    with zipfile.ZipFile(SOURCE) as z:root=ET.fromstring(z.read("3D/3dmodel.model"))
    if root.get("unit")!="millimeter":raise ValueError("source unit")
    obj=next(o for o in root.iter() if o.tag.endswith("object") and o.get("id")=="2")
    points=[[float(v.get(k))/1000 for k in ("x","y","z")] for v in obj.iter() if v.tag.endswith("vertex")]
    tag="{https://github.com/bherbruck/solidcraft/formats/3mf-face-tags/2026/10}face"
    triangles=[[points[int(t.get(k))] for k in ("v1","v2","v3")] for t in obj.iter() if t.tag.endswith("triangle") and t.get(tag)=="1"]
    reports=[]
    for n in (2,3):
        old=OUT/f"native-six-nested{n}-uniform-case.json"
        old_receipt=OUT/f"native-six-nested{n}-uniform-case-report.json"
        prior=json.loads(old_receipt.read_bytes())
        if prior["case_sha256"]!=sha(old) or prior["source_sha256"]!=sha(SOURCE) or prior["native_mesh_sha256"]!=sha(native["model"]):raise ValueError("refinement identity")
        case=json.loads(old.read_bytes())
        positions,refined,grids=refiner.refine(base["mesh"]["nodes_m"],cells,n)
        if case["mesh"]!={"nodes_m":positions,"cells":refined}:raise ValueError("refined mesh mismatch")
        faces=[]
        for (element,side),tags in native["face_tags"].items():
            matches=[t for t in tags if t[0]==1 and t[2]=="F2:side:a"]
            if not matches:continue
            if len(matches)!=1 or any(t[0]==1 and t[2]!="F2:side:a" for t in tags):raise ValueError("ambiguous face")
            faces.extend(refiner.face_children(grids[by_element[element]],side-1,n))
        if len(faces)!=prior["load_faces"]:raise ValueError("face count mismatch")
        request={"mesh":case["mesh"],"load":{"faces":faces,"source_triangles_m":triangles,"plane_origin_m":[0,0,0],
                 "plane_u":[1,0,0],"plane_v":[0,1,0],"plane_tolerance_m":1e-9,"resultant_n":[0,-10,0],"moment_origin_m":[0,0,0]}}
        with tempfile.TemporaryDirectory(prefix="gendesign-refined-transfer-") as td:
            path=Path(td)/"request.json";path.write_text(json.dumps(request,separators=(",",":"),allow_nan=False))
            request_hash=sha(path)
            proc=subprocess.run([str(PROBE),str(path)],check=True,capture_output=True,text=True,timeout=300,preexec_fn=limit_memory)
            result=json.loads(proc.stdout)
        previous={f["node"]:f["force_n"][1] for f in case["forces"]}
        updated={f["node"]:f["force_n"][1] for f in result["forces"]}
        if len(updated)!=len(result["forces"]):raise ValueError("duplicate force node")
        keys=set(previous)|set(updated);scale=norm(updated.values())
        if scale<=1e-12:raise ValueError("force norm zero")
        vector_change=norm([previous.get(k,0)-updated.get(k,0) for k in keys])/scale
        force_error=abs(result["transferred_force_n"][1]+10)/10
        moment_error=abs(result["transferred_moment_nm"][2]-result["source_moment_nm"][2])/abs(result["source_moment_nm"][2])
        case["forces"]=result["forces"]
        output=OUT/f"native-six-nested{n}-refined-quadrature-case.json"
        output.write_text(json.dumps(case,separators=(",",":"),allow_nan=False)+"\n")
        reports.append({"level":n,"original_case_sha256":sha(old),"refined_case_sha256":sha(output),"request_sha256":request_hash,
                        "nodal_force_relative_change":vector_change,"force_relative_error":force_error,"moment_relative_error":moment_error,
                        "source_overlap_candidate_pairs":result["source_candidate_pairs_checked"],"mesh_overlap_candidate_pairs":result["mesh_candidate_pairs_checked"],
                        "loaded_nodes":len(updated),"max_inverse_error_m":result["max_inverse_error_m"],"uncovered_fraction":result["uncovered_fraction"],
                        "load_gate_pass":force_error<=1e-6 and moment_error<=1e-6})
        del case,positions,refined,grids,request,result,previous,updated;gc.collect()
    report={"source_sha256":sha(SOURCE),"probe_sha256":sha(PROBE),"script_sha256":sha(Path(__file__)),"cases":reports,
            "qualification":"research_only_unqualified","limitations":["same coarse-derived geometry and unqualified boundary tags",
            "not an independent source-overlap or CAD qualification", "synthetic material", "quadrature depth is not a general error certificate"]}
    (OUT/"refined-quadrature-loads.json").write_text(json.dumps(report,indent=2)+"\n")
    print(json.dumps(report,indent=2))
    if not all(r["load_gate_pass"] for r in reports):raise SystemExit(1)


if __name__=="__main__":main()
