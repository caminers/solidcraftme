#!/usr/bin/env python3
"""Fixed exploratory sweep of a captured bracket load-patch displacement."""
import argparse
import hashlib
import json
import math
from pathlib import Path
import subprocess
import numpy as np

ROOT = Path(__file__).resolve().parents[1]
BASE = ROOT/'outputs/stage2-benchmarks/bracket-corrected-support-projection-20261027'
TRIAL = ROOT/'outputs/stage2-benchmarks/bracket-voxel-harmonic-load-projection-20261027'
PROBE = Path('/tmp/gendesign-stage2-fresh-20261026/release/examples/planar_overlap_probe')
JAC = Path('/tmp/gendesign-stage2-fresh-20261026/release/examples/exact_jacobian_probe')
# Declared before the sweep; use the existing exploratory screens, not new acceptance limits.
ALPHAS = (0., .125, .25, .375, .5, .625, .75, .875, 1.)
AREA_LIMIT = .01
FORCE_MOMENT_LIMIT = 1e-6

def sha(path):
    with path.open('rb') as f:
        return hashlib.file_digest(f, 'sha256').hexdigest()

def read_checked(root, name):
    receipt = json.loads((root/'receipt.json').read_bytes())
    row = next(row for row in receipt['results'] if row['name'] == name)
    path = root/(name+'-input.json')
    if sha(path) != row['input_sha256']:
        raise ValueError('INPUT_IDENTITY')
    return json.loads(path.read_bytes())

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--output', type=Path, required=True)
    args = parser.parse_args(); args.output.mkdir()
    baseline = {name:read_checked(BASE,name) for name in ('support','load')}
    endpoint = read_checked(TRIAL,'load')
    if baseline['support']['mesh'] != baseline['load']['mesh'] or baseline['load']['mesh']['cells'] != endpoint['mesh']['cells']:
        raise ValueError('MESH_IDENTITY')
    initial=np.asarray(baseline['load']['mesh']['nodes_m'],dtype=float)
    last=np.asarray(endpoint['mesh']['nodes_m'],dtype=float)
    if initial.shape != last.shape or not np.isfinite(last).all():
        raise ValueError('MESH_COORDINATES_INVALID')
    protected={i for face in baseline['support']['load']['faces'] for i in face}
    if any(not np.array_equal(initial[i],last[i]) for i in protected):
        raise ValueError('PROTECTED_SUPPORT_MOVED')
    jac_fixture=json.loads((BASE/'jacobian-case.json').read_bytes())
    if jac_fixture['mesh'] != baseline['load']['mesh']:
        raise ValueError('JACOBIAN_BASE_MISMATCH')
    rows=[]
    for k,alpha in enumerate(ALPHAS):
        mesh={'nodes_m':(initial+alpha*(last-initial)).tolist(),'cells':baseline['load']['mesh']['cells']}
        meshpath=args.output/f'mesh-{k}.json';meshpath.write_text(json.dumps(mesh,separators=(',',':'),allow_nan=False))
        row={'alpha':alpha,'mesh_sha256':sha(meshpath),'max_node_displacement_m':float(np.linalg.norm((last-initial)*alpha,axis=1).max()),'checks':{}}
        for name in ('support','load'):
            request=baseline[name].copy();request['mesh']=mesh
            inp=args.output/f'{name}-{k}.json';inp.write_text(json.dumps(request,separators=(',',':'),allow_nan=False))
            result=subprocess.run([str(PROBE),str(inp)],capture_output=True,text=True,timeout=180)
            if result.returncode:
                row['checks'][name]={'status':'refused','error':result.stderr.strip(),'input_sha256':sha(inp)}
            else:
                data=json.loads(result.stdout);result_path=args.output/f'{name}-{k}-result.json';result_path.write_text(result.stdout)
                norm=lambda v:math.sqrt(sum(x*x for x in v))
                force_scale=norm(data['source_force_n']);moment_scale=norm(data['source_moment_nm'])
                if force_scale<=0 or moment_scale<=0:raise ValueError('ZERO_REFERENCE_SCALE')
                force=norm([a-b for a,b in zip(data['source_force_n'],data['transferred_force_n'])])/force_scale
                moment=norm([a-b for a,b in zip(data['source_moment_nm'],data['transferred_moment_nm'])])/moment_scale
                row['checks'][name]={'status':'computed','uncovered_fraction':data['uncovered_fraction'],'excess_mesh_fraction':data['excess_mesh_fraction'],
                    'relative_force_error':force,'relative_moment_error':moment,'input_sha256':sha(inp),'result_sha256':sha(result_path)}
        jac=dict(jac_fixture);jac['mesh']=mesh;jacin=args.output/f'jacobian-{k}-input.json';jacin.write_text(json.dumps(jac,separators=(',',':'),allow_nan=False))
        result=subprocess.run([str(JAC),str(jacin)],capture_output=True,text=True,timeout=180)
        if result.returncode:
            row['jacobian']={'status':'refused','error':result.stderr.strip()}
        else:
            data=json.loads(result.stdout);jacout=args.output/f'jacobian-{k}-result.json';jacout.write_text(result.stdout)
            row['jacobian']={'status':'computed','strictly_positive_cells':data['strictly_positive_cells'],'inconclusive_cells':data['inconclusive_cells'],'cells':data['cells'],'result_sha256':sha(jacout)}
        load=row['checks']['load'];support=row['checks']['support'];jac=row['jacobian']
        row['combined_screen_passed']=(load['status']=='computed' and support['status']=='computed' and jac['status']=='computed' and jac['inconclusive_cells']==0 and jac['strictly_positive_cells']==jac['cells'] and load['uncovered_fraction']<=AREA_LIMIT and support['uncovered_fraction']<=AREA_LIMIT and support['excess_mesh_fraction']<=AREA_LIMIT and load['relative_force_error']<=FORCE_MOMENT_LIMIT and load['relative_moment_error']<=FORCE_MOMENT_LIMIT)
        rows.append(row)
    report={'status':'exploratory_only','alphas':ALPHAS,'area_limit':AREA_LIMIT,'relative_force_moment_limit':FORCE_MOMENT_LIMIT,'results':rows,
        'baseline_receipt_sha256':sha(BASE/'receipt.json'),'harmonic_receipt_sha256':sha(TRIAL/'receipt.json'),'probe_sha256':sha(PROBE),'jacobian_probe_sha256':sha(JAC),'script_sha256':sha(Path(__file__)),
        'limitations':['interpolated floating mesh is not a qualified CAD representation','same transfer and Jacobian implementations used for this screen','no proof of global injectivity','no physical material or structural validation']}
    (args.output/'receipt.json').write_text(json.dumps(report,indent=2,allow_nan=False)+'\n')
    print(json.dumps([{'alpha':r['alpha'],'load':r['checks']['load']['status'],'jacobian_inconclusive':r['jacobian'].get('inconclusive_cells'),'combined':r['combined_screen_passed']} for r in rows],indent=2))

if __name__=='__main__':
    main()
