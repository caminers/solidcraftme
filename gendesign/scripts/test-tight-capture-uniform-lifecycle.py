#!/usr/bin/env python3
"""Exercise native capture and separate unqualified research solver lifecycle."""
import hashlib
import json
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
HOST = ROOT / ".work/solidcraft/target/ci/examples/experimental_capture"
SERVICE = ROOT / "target/debug/examples/research_tight_capture_multicase"
WORKER = ROOT / "target/release/examples/experimental_multicase_direct"
REPLAY = ROOT / "target/release/examples/verify_research_boundary_replay"
CASE = ROOT / "outputs/stage2-benchmarks/native-six-uniform-overlap-case.json"
REFERENCE = ROOT / "outputs/stage2-benchmarks/host-tight-welded.3mf"
sha = lambda p: hashlib.sha256(p.read_bytes()).hexdigest()


def main():
    with tempfile.TemporaryDirectory(prefix="gendesign-tight-lifecycle-") as td:
        capture = Path(td) / "capture"
        host = json.loads(subprocess.run([str(HOST), str(capture)], check=True, capture_output=True, text=True, timeout=90).stdout)
        result = json.loads(subprocess.run([str(SERVICE), str(capture / "request.json"), str(CASE), str(WORKER), str(REPLAY)],
                                           check=True, capture_output=True, text=True, timeout=300).stdout)
        assert host["surface_sha256"] == result["source_surface_sha256"] == sha(REFERENCE)
        assert result["capture_request_sha256"] == sha(capture / "request.json")
        assert result["case_sha256"] == sha(CASE) and result["worker_sha256"] == sha(WORKER)
        assert result["preflight_admitted"] is False and result["qualification"] == "research_only_unqualified"
        assert result["export_verified"] and result["field_ids_and_counts_verified"] and result["no_requests_reported"]
        report = {"script_sha256": sha(Path(__file__)), "host_executable_sha256": sha(HOST),
                  "service_executable_sha256": sha(SERVICE), "host": host, "result": result,
                  "qualification": "research_only_unqualified",
                  "limitations": ["volume mesh is supplied independently and not qualified against this capture",
                                  "uniform y transfer excludes uncovered source area; synthetic z case differs from the captured single load",
                                  "synthetic material is not a calibrated process profile",
                                  "in-process service exercise; no socket or desktop lifecycle"]}
        (ROOT / "outputs/stage2-benchmarks/tight-capture-uniform-lifecycle.json").write_text(json.dumps(report, indent=2) + "\n")
        print(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
