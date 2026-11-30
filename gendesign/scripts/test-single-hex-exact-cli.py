#!/usr/bin/env python3
"""Verify research single-case Hex8 bundle through the diagnostic CLI."""
import hashlib,json,subprocess,tempfile
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];OUT=ROOT/'outputs/stage2-benchmarks'
HOST=ROOT/'.work/solidcraft/target/ci/examples/experimental_capture';EXAMPLE=ROOT/'target/release/examples/research_single_hex_export_cli'
WORKER=ROOT/'target/release/examples/experimental_hex_worker';CLI=ROOT/'target/release/gendesign';FIXTURE=OUT/'native-six-uniform-overlap-case.json'
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
with tempfile.TemporaryDirectory(prefix='gendesign-hex-exact-cli-') as td:
    capture=Path(td)/'capture';subprocess.run([str(HOST),str(capture)],check=True,capture_output=True,text=True,timeout=90)
    run=subprocess.run([str(EXAMPLE),str(capture/'request.json'),str(FIXTURE),str(WORKER),str(CLI),'positive_near'],check=True,capture_output=True,text=True,timeout=90)
    result=json.loads(run.stdout)
report={'result':result,'script_sha256':sha(Path(__file__)),'host_sha256':sha(HOST),'example_sha256':sha(EXAMPLE),'worker_sha256':sha(WORKER),'cli_sha256':sha(CLI),'fixture_sha256':sha(FIXTURE),'qualification':'research_only_unqualified'}
(OUT/'hex-exact-cli-check.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
