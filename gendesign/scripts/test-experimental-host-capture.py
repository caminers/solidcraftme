#!/usr/bin/env python3
"""Exercise the native experimental capture request without a service socket."""
import hashlib
import json
import subprocess
import tempfile
import xml.etree.ElementTree as ET
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
EXAMPLE = ROOT / ".work/solidcraft/target/ci/examples/experimental_capture"
INSPECT = ROOT / "target/debug/examples/inspect_surface"
REFERENCE = ROOT / "outputs/stage2-benchmarks/host-tight-welded.3mf"
sha = lambda p: hashlib.sha256(p.read_bytes()).hexdigest()


def main():
    with tempfile.TemporaryDirectory(prefix="gendesign-host-capture-") as td:
        output = Path(td) / "capture"
        result = json.loads(subprocess.run([str(EXAMPLE), str(output)], check=True, capture_output=True, text=True, timeout=90).stdout)
        surface = output / "surface.3mf"
        face_map = json.loads((output / "face-map.json").read_bytes())
        inspection = json.loads(subprocess.run([str(INSPECT), str(surface), "2"], check=True, capture_output=True, text=True, timeout=60).stdout)
        with zipfile.ZipFile(surface) as package:
            root = ET.fromstring(package.read("3D/3dmodel.model"))
        obj = next(o for o in root.iter() if o.tag.endswith("object") and o.get("id") == "2")
        tag_attr = "{https://github.com/bherbruck/solidcraft/formats/3mf-face-tags/2026/10}face"
        tags = {int(t.get(tag_attr)) for t in obj.iter() if t.tag.endswith("triangle")}
        bound_indices = {b["face_index"] for b in face_map["bindings"] if b["object_id"] == 2}
        assert tags == bound_indices == set(range(13))
        assert inspection["triangles"] == 47806 and inspection["vertices"] == 23901
        assert sha(surface) == sha(REFERENCE) == result["surface_sha256"]
        assert result["invalid_tolerance_refused"] and face_map["tessellation"]["tolerance_mm"] == 0.00025
        report = {"surface_sha256": sha(surface), "reference_sha256": sha(REFERENCE),
                  "host_example_sha256": sha(EXAMPLE), "inspector_sha256": sha(INSPECT),
                  "script_sha256": sha(Path(__file__)), "face_tags": sorted(tags),
                  "triangles": inspection["triangles"], "vertices": inspection["vertices"],
                  "tessellation": face_map["tessellation"], "invalid_tolerance_refused": True,
                  "qualification": "experimental_capture_request_only",
                  "limitations": ["in-memory host sink, no service or desktop interaction",
                                  "face-name and tag correspondence is not certified CAD mapping",
                                  "tessellation tolerance is not a verified global CAD error bound"]}
        (ROOT / "outputs/stage2-benchmarks/experimental-host-capture.json").write_text(json.dumps(report, indent=2) + "\n")
        print(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
