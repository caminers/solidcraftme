#!/usr/bin/env python3
"""Capture an actual host cuboid and inspect its unqualified research bundle."""
import argparse
import hashlib
import json
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
BUILD = Path('/tmp/gendesign-stage2-fresh-20261026/debug')
HOST = ROOT / '.work/solidcraft/target/ci/debug/examples/experimental_cuboid_capture'
SERVICE = BUILD / 'examples/research_single_hex_export_cli'
WORKER = BUILD / 'examples/experimental_hex_worker'
CLI = BUILD / 'gendesign'

def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()

def run(args):
    return subprocess.run([str(x) for x in args], capture_output=True, text=True, timeout=90)

def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--bundle', type=Path, required=True)
    parser.add_argument('--receipt', type=Path, required=True)
    args = parser.parse_args()
    if args.bundle.exists() or args.receipt.exists():
        raise SystemExit('destination already exists')
    with tempfile.TemporaryDirectory(prefix='gendesign-host-cuboid-') as tmp:
        root = Path(tmp)
        capture = root / 'capture'
        result = run([HOST, capture])
        if result.returncode: raise RuntimeError(result.stderr)
        nodes = [[0,0,0],[.01,0,0],[.01,.01,0],[0,.01,0],[0,0,.01],[.01,0,.01],[.01,.01,.01],[0,.01,.01]]
        case = {'mesh':{'nodes_m':nodes,'cells':[[0,1,2,3,4,5,6,7]]}, 'material':{'young_moduli_pa':[2e9]*3,'shear_moduli_pa':[8e8]*3,'poisson_ratios':[.25]*3,'material_to_part':[[1,0,0],[0,1,0],[0,0,1]]}, 'constraints':[{'node':i,'axis':j,'displacement_m':0} for i in range(4) for j in range(3)], 'forces':[{'node':i,'force_n':[0,0,.25]} for i in range(4,8)]}
        case_file = root/'case.json'
        case_file.write_text(json.dumps(case))
        result = run([SERVICE,capture/'request.json',case_file,WORKER,CLI,'cuboid',args.bundle.resolve()])
        if result.returncode: raise RuntimeError(result.stderr)
        checked = json.loads(result.stdout)
        independent = run([CLI,'inspect-research-jacobian',args.bundle.resolve()])
        if independent.returncode: raise RuntimeError(independent.stderr)
        report = json.loads(independent.stdout)
        assert report['rectilinear_surface_match']['status'] == 'matched_parsed_tessellation_only'
        assert report['rectilinear_surface_match']['report']['source_surface_sha256'] == sha(capture/'surface.3mf')
        assert report['analysis_admitted'] is False
        for node in case['mesh']['nodes_m']: node[0] += .001
        case_file.write_text(json.dumps(case))
        mismatch = run([SERVICE,capture/'request.json',case_file,WORKER,CLI,'cuboid'])
        assert mismatch.returncode and 'CUBOID_MATCH_NOT_ESTABLISHED' in mismatch.stderr
        receipt={'status':'passed','capture_surface_sha256':sha(capture/'surface.3mf'),'bundle_manifest_sha256':sha(args.bundle/'manifest.json'),'host_example_sha256':sha(HOST),'service_example_sha256':sha(SERVICE),'worker_sha256':sha(WORKER),'cli_sha256':sha(CLI),'script_sha256':sha(Path(__file__)),'screen':checked,'shifted_mesh_refused':True,'qualification':'research_only_unqualified','limitations':['synthetic material and nodal loads','in-process service and host capture, no socket or desktop','captured tessellation compared, not exact CAD or tag identity','no physical calibration or analysis admission']}
        args.receipt.write_text(json.dumps(receipt,indent=2)+'\n')
        print(json.dumps(receipt,indent=2))

if __name__ == '__main__': main()
