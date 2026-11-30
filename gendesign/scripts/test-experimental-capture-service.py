#!/usr/bin/env python3
"""Reproduce native tight capture through in-process service storage and inspection."""
import hashlib
import json
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
HOST = ROOT / ".work/solidcraft/target/ci/examples/experimental_capture"
SERVICE = ROOT / "target/debug/examples/experimental_host_capture"
REFERENCE = ROOT / "outputs/stage2-benchmarks/host-tight-welded.3mf"
sha = lambda p: hashlib.sha256(p.read_bytes()).hexdigest()


def main():
    with tempfile.TemporaryDirectory(prefix="gendesign-capture-service-") as td:
        dest = Path(td) / "capture"
        host = json.loads(subprocess.run([str(HOST), str(dest)], check=True, capture_output=True, text=True, timeout=90).stdout)
        service = json.loads(subprocess.run([str(SERVICE), str(dest / "request.json")], check=True, capture_output=True, text=True, timeout=90).stdout)
        assert sha(dest / "surface.3mf") == sha(REFERENCE) == host["surface_sha256"] == service["surface_sha256"]
        assert service["request_sha256"] == sha(dest / "request.json")
        assert service["invalid_face_map_refused_without_revision"] and service["revision_reopened"]
        assert service["artifact_hashes_verified"] and service["wrong_project_refused"] and not service["analysis_admitted"]
        report = {"host_executable_sha256": sha(HOST), "service_executable_sha256": sha(SERVICE),
                  "script_sha256": sha(Path(__file__)), "reference_sha256": sha(REFERENCE),
                  "host": host, "service": service, "qualification": "in_process_integration_only",
                  "limitations": ["no socket, desktop, real analysis job or external service lifecycle",
                                  "geometry mapping and material calibration remain unqualified"]}
        (ROOT / "outputs/stage2-benchmarks/experimental-capture-service.json").write_text(json.dumps(report, indent=2) + "\n")
        print(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
