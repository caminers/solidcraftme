#!/usr/bin/env python3
"""Compare stored native-study load transfer against polygon reference."""
import contextlib
import hashlib
import io
import json
import math
import runpy
import subprocess
import tempfile
from pathlib import Path

ROOT=Path(__file__).resolve().parents[1]
OUT=ROOT/"outputs/stage2-benchmarks"
HOST=ROOT/".work/solidcraft/target/ci/examples/experimental_capture"
SERVICE=ROOT/"target/release/examples/research_study_planar"
CASE=OUT/"native-six-uniform-overlap-case.json"
SOURCE=OUT/"host-tight-welded.3mf"
REFERENCE=OUT/"uniform-source-overlap-nodal-refined3.json"
sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
norm=lambda v:math.sqrt(sum(x*x for x in v))


def main():
    with contextlib.redirect_stdout(io.StringIO()):native=runpy.run_path(str(ROOT/"scripts/inspect-native-six-boundary.py"))
    labels=sorted(native["nodes"]);indices={n:i for i,n in enumerate(labels)}
    case=json.loads(CASE.read_bytes());faces=[]
    for (element,side),tags in native["face_tags"].items():
        matches=[t for t in tags if t[0]==1 and t[2]=="F2:side:a"]
        if not matches:continue
        if len(matches)!=1 or any(t[0]==1 and t[2]!="F2:side:a" for t in tags):raise ValueError("ambiguous face")
        ids=[native["elements"][element][i] for i in native["v"].faces[side-1]]
        if native["inc"][tuple(sorted(ids))]!=1:raise ValueError("nonexterior face")
        faces.append([indices[n] for n in ids])
    request={"schema_version":1,"mesh":case["mesh"],"mesh_faces":faces,"load_case_name":"service",
             "surface_weld_tolerance_m":1e-9,"plane_origin_m":[0,0,0],"plane_u":[1,0,0],"plane_v":[0,1,0],
             "plane_tolerance_m":1e-9,"moment_origin_m":[0,0,0]}
    with tempfile.TemporaryDirectory(prefix="gendesign-study-planar-") as td:
        temp=Path(td);capture=temp/"capture"
        host=json.loads(subprocess.run([str(HOST),str(capture)],check=True,capture_output=True,text=True,timeout=90).stdout)
        input_path=temp/"input.json";input_path.write_text(json.dumps(request,separators=(",",":"),allow_nan=False))
        result=json.loads(subprocess.run([str(SERVICE),str(capture/"request.json"),str(input_path)],check=True,capture_output=True,text=True,timeout=90).stdout)
        request_hash=sha(input_path);capture_hash=sha(capture/"request.json")
    if result["analysis_admitted"] or not result["corrupt_surface_refused"] or result["qualification"]!="research_only_unqualified" or result["captured"]["source_surface_sha256"]!=sha(SOURCE) or host["surface_sha256"]!=sha(SOURCE):raise ValueError("identity or qualification")
    if result["load_case_name"]!="service" or result["region_name"]!="load" or result["captured"]["source_face_index"]!=1 or result["captured"]["transfer"]["source_force_n"]!=[0.,-10.,0.]:raise ValueError("stored study mapping")
    expected={indices[int(k)]:v for k,v in json.loads(REFERENCE.read_bytes()).items()}
    forces=result["captured"]["transfer"]["forces"];actual={f["node"]:f["force_n"][1] for f in forces}
    if len(actual)!=len(forces):raise ValueError("duplicate nodes")
    keys=set(expected)|set(actual);error=norm([actual.get(k,0)-expected.get(k,0) for k in keys])/norm(expected.values())
    ref_area=json.loads((OUT/"tight-native-six-boundary-coverage.json").read_bytes())["regions"]["load"]["mesh_minus_source_area_mm2"]
    excess=result["captured"]["transfer"]["excess_mesh_area_m2"]*1e6
    report={"excess_mesh_area_mm2":excess,"reference_excess_mesh_area_mm2":ref_area,"excess_area_absolute_difference_mm2":abs(excess-ref_area),"capture_request_sha256":capture_hash,"transfer_request_sha256":request_hash,"surface_sha256":sha(SOURCE),
            "reference_nodal_sha256":sha(REFERENCE),"host_executable_sha256":sha(HOST),"service_executable_sha256":sha(SERVICE),
            "script_sha256":sha(Path(__file__)),"mesh_sha256":result["mesh_sha256"],"mesh_faces_sha256":result["mesh_faces_sha256"],
            "canonical_transfer_request_sha256":result["transfer_request_sha256"],"face_map_sha256":result["face_map_sha256"],
            "load_case_name":result["load_case_name"],"region_name":result["region_name"],"body_name":result["body_name"],"face_name":result["face_name"],
            "source_object_id":result["captured"]["source_object_id"],"source_face_index":result["captured"]["source_face_index"],
            "nodal_force_relative_l2":error,"source_force_n":result["captured"]["transfer"]["source_force_n"],
            "wrong_project_and_support_load_refused":True,"corrupt_surface_refused":True,"analysis_admitted":False,"passed":error<=1e-6 and abs(excess-ref_area)<=1e-6,
            "qualification":"research_only_unqualified","evidence_scope":result["evidence_scope"],
            "limitations":["in-process exercise, no socket or desktop", "mesh faces supplied separately, CAD correspondence unqualified",
                           "no automatic support transfer, mesh qualification or material calibration"]}
    (OUT/"stored-study-planar-transfer.json").write_text(json.dumps(report,indent=2)+"\n")
    print(json.dumps(report,indent=2))
    if not report["passed"]:raise SystemExit(1)


if __name__=="__main__":main()
