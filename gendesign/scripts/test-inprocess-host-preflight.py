#!/usr/bin/env python3
"""Exercise native async capture/preflight against an in-process service."""
import argparse
import hashlib
import json
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
HOST = ROOT/".work/solidcraft/target/ci/debug/examples/inprocess_analysis_preflight"
REFERENCE = ROOT/"outputs/stage2-benchmarks/host-tight-welded.3mf"
sha = lambda p: hashlib.sha256(p.read_bytes()).hexdigest()


def main():
    parser=argparse.ArgumentParser();parser.add_argument('--output',required=True,type=Path);output=parser.parse_args().output
    if output.exists():raise ValueError('DESTINATION_EXISTS')
    with tempfile.TemporaryDirectory(prefix="gendesign-engine-preflight-") as td:
        dest = Path(td)/"result"
        process = subprocess.run([str(HOST),str(dest)],check=True,capture_output=True,text=True,timeout=90)
        result = json.loads(process.stdout)
        assert result == json.loads((dest/"result.json").read_bytes())
        assert result["surface_sha256"] == sha(REFERENCE)
        assert result["capture_and_preflight_async"] and result["tolerance_provenance_retained"]
        assert result["stale_implicit_revision_refused"] and result["explicit_historical_revision_inspected"]
        assert result["revision_reopened"] and result["preflight_admitted"] is False
        assert result["calibration_screen_in_range_and_outside"] and result["calibration_stale_implicit_revision_refused"]
        assert result["calibration_stream_context_visible"]
        assert "BACKEND_NOT_QUALIFIED" in result["blockers"] and "MESH_AND_BOUNDARY_TRANSFER_NOT_QUALIFIED" in result["blockers"]
        report = {"example_sha256":sha(HOST),"reference_sha256":sha(REFERENCE),"script_sha256":sha(Path(__file__)),
                  "result":result,"qualification":"in_process_engine_and_service_only",
                  "limitations":["no local socket or desktop was exercised", "no analysis job or fields produced",
                                 "dispatch time is a single observation, not a UI responsiveness test"]}
        with output.open('x') as f:f.write(json.dumps(report,indent=2)+"\n")
        print(json.dumps(report,indent=2))


if __name__ == "__main__":
    main()
