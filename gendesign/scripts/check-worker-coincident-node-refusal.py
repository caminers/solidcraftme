#!/usr/bin/env python3
"""Exercise exact coincident-node refusal and manifest-last behavior in the direct worker."""
import argparse
import hashlib
import json
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]

def digest(data):
    return hashlib.sha256(data).hexdigest()

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--worker', required=True, type=Path)
    parser.add_argument('--output', required=True, type=Path)
    args = parser.parse_args()
    if args.output.exists():
        raise ValueError('DESTINATION_EXISTS')
    nodes = [[0,0,0],[1,0,0],[1,1,0],[0,1,0],[0,0,1],[1,0,1],[1,1,1],[0,1,1]]
    constraints = [{'node': i, 'axis': a, 'displacement_m': 0.0} for i in (0,3,4,7) for a in range(3)]
    load = {'name':'load','constraints':constraints,'forces':[{'node':1,'force_n':[1,0,0]}]}
    req = {'schema_version':1,'revision_id':'synthetic-coincident-check','source_surface_sha256':'1'*64,'process_sha256':'2'*64,'experimental_unqualified':True,'study':{'schema_version':1,'mesh':{'nodes_m':nodes,'cells':[[0,1,2,3,4,5,6,7]]},'material':{'young_moduli_pa':[2e9]*3,'shear_moduli_pa':[8e8]*3,'poisson_ratios':[0.25]*3,'material_to_part':[[1,0,0],[0,1,0],[0,0,1]]},'cases':[load]}}
    results = []
    with tempfile.TemporaryDirectory(prefix='worker-coincident-', dir=ROOT/'.work') as td:
        root = Path(td)
        for label in ('valid','coincident'):
            if label == 'coincident':
                req['study']['mesh']['nodes_m'][1] = [-0.0,0.0,0.0]
            raw=json.dumps(req,separators=(',',':'),allow_nan=False).encode()
            inp=root/(label+'.json'); inp.write_bytes(raw); dest=root/label
            run=subprocess.run([str(args.worker.resolve()),str(inp),str(dest)],capture_output=True,text=True,timeout=90)
            exists=(dest/'manifest.json').exists()
            if label == 'valid' and (run.returncode != 0 or not exists):
                raise ValueError('VALID_CONTROL_FAILED: '+run.stderr)
            if label == 'coincident' and (run.returncode == 0 or exists or 'MESH_COINCIDENT_NODES' not in run.stderr):
                raise ValueError('COINCIDENT_NOT_REFUSED: '+run.stderr)
            results.append({'case':label,'input_sha256':digest(raw),'exit_code':run.returncode,'manifest_present':exists,'stderr':run.stderr.strip()})
    result={'status':'passed','results':results,'worker_sha256':digest(args.worker.read_bytes()),'script_sha256':digest(Path(__file__).read_bytes()),'limitations':['single synthetic mesh and material','direct worker only; no service publication, live socket, or desktop','not geometry or material qualification']}
    with args.output.open('x') as f:
        json.dump(result,f,indent=2,allow_nan=False); f.write('\n')
    print(json.dumps(result,indent=2))

if __name__ == '__main__':
    main()
