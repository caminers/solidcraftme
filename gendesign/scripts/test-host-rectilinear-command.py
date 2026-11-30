#!/usr/bin/env python3
"""Exercise the SolidCraft command against a real in-process service."""
import argparse,hashlib,json,subprocess,tempfile
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];HOST=ROOT/'.work/solidcraft/target/ci/debug/examples/inprocess_rectilinear_boundary';OUT=ROOT/'outputs/stage2-benchmarks/host-preparation-mesh-policy-20261027.json'
parser=argparse.ArgumentParser(description=__doc__);parser.add_argument('--host',type=Path,default=HOST);parser.add_argument('--output',type=Path,default=OUT);args=parser.parse_args();HOST=args.host.resolve();OUT=args.output
def sha(path):return hashlib.sha256(path.read_bytes()).hexdigest()
with tempfile.TemporaryDirectory(prefix='gendesign-host-rectilinear-') as td:
    dest=Path(td)/'result';run=subprocess.run([str(HOST),str(dest)],capture_output=True,text=True,timeout=90,check=True);result=json.loads(run.stdout)
    if result!=json.loads((dest/'result.json').read_bytes()) or not result['mesh_policy_selection_checked'] or not result['material_comparison_visible'] or not result['auto_prepared_input_command'] or not result['auto_prepared_input_stale_refused'] or not result['concurrent_preparation_refused'] or not result['prepared_input_command'] or not result['prepared_input_stale_refused'] or not result['captured_objects_command'] or not result['captured_objects_stale_refused'] or not result['generated_mesh_command'] or not result['generated_mesh_stale_refused'] or not result['derived_boundary_command'] or not result['derived_boundary_stale_refused'] or result['preflight_admitted'] is not False:raise ValueError('HOST_COMMAND_INVALID')
    record={'status':'passed','host_example_sha256':sha(HOST),'script_sha256':sha(Path(__file__)),'result':result,'qualification':'in_process_engine_and_service_only','limitations':['transport substituted in-process; no live socket or desktop','synthetic cube and material','captured tessellation only; CAD identity and physical calibration not qualified']}
    OUT.write_text(json.dumps(record,indent=2)+'\n');print(json.dumps(record,indent=2))
