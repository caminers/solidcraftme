#!/usr/bin/env python3
"""Project explicitly outside support nodes and report resulting research screens."""
import argparse
import hashlib
import json
import math
import subprocess
from pathlib import Path
import numpy as np
import shapely
from shapely.geometry import Point, Polygon
from shapely.ops import nearest_points

ROOT = Path(__file__).resolve().parents[1]
BASE = ROOT / 'outputs/stage2-benchmarks/bracket-index-corrected-boundary-20261027'
PROBE = Path('/tmp/gendesign-stage2-fresh-20261026/release/examples/planar_overlap_probe')
JAC = Path('/tmp/gendesign-stage2-fresh-20261026/release/examples/exact_jacobian_probe')

def sha(p): return hashlib.sha256(p.read_bytes()).hexdigest()

def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--output', type=Path, required=True)
    a = parser.parse_args()
    a.output.mkdir(exist_ok=False)
    receipt = json.loads((BASE/'receipt.json').read_bytes())
    requests = {}
    for row in receipt['results']:
        path = BASE/(row['name']+'-input.json')
        if row['status'] != 'computed' or sha(path) != row['input_sha256']:
            raise ValueError('INPUT_IDENTITY')
        requests[row['name']] = json.loads(path.read_bytes())
    support, load = requests['support'], requests['load']
    if support['mesh'] != load['mesh']: raise ValueError('MESH_MISMATCH')
    nodes = np.array(support['mesh']['nodes_m'])
    l = support['load']; origin, u, v = map(np.asarray,(l['plane_origin_m'],l['plane_u'],l['plane_v']))
    def project(p): return (float((p-origin)@u),float((p-origin)@v))
    polys = [Polygon([project(np.asarray(p)) for p in tri]) for tri in l['source_triangles_m']]
    source = shapely.union_all(polys)
    if any(not p.is_valid or p.area <= 0 for p in polys) or source.is_empty or not source.is_valid: raise ValueError('SOURCE_INVALID')
    support_nodes = set(i for face in l['faces'] for i in face)
    load_nodes = set(i for face in load['load']['faces'] for i in face)
    moves = []
    for i in sorted(support_nodes):
        p = Point(project(nodes[i])); distance = p.distance(source)
        if distance <= 1e-9: continue
        if i in load_nodes or distance > 0.001: raise ValueError('UNSAFE_MOVE')
        q = nearest_points(p, source)[1]
        delta = (q.x-p.x)*u + (q.y-p.y)*v
        nodes[i] += delta
        moves.append({'node':i,'distance_m':float(distance),'delta_m':delta.tolist()})
    if len(moves) != 3: raise ValueError('UNEXPECTED_MOVE_COUNT')
    mesh = support['mesh'];mesh['nodes_m'] = nodes.tolist()
    mesh_path = a.output/'mesh.json';mesh_path.write_text(json.dumps(mesh,separators=(',',':'),allow_nan=False))
    results=[]
    for name, req in requests.items():
        req['mesh'] = mesh
        inp = a.output/(name+'-input.json');out = a.output/(name+'-result.json')
        inp.write_text(json.dumps(req,separators=(',',':'),allow_nan=False))
        p = subprocess.run([str(PROBE),str(inp)],capture_output=True,text=True,timeout=180)
        if p.returncode:
            out.write_text(json.dumps({'error':p.stderr.strip()},indent=2)+'\n');results.append({'name':name,'status':'refused','error':p.stderr.strip()});continue
        data=json.loads(p.stdout);out.write_text(json.dumps(data,indent=2)+'\n')
        norm=lambda v:math.sqrt(sum(x*x for x in v))
        f=norm([x-y for x,y in zip(data['source_force_n'],data['transferred_force_n'])])/norm(data['source_force_n'])
        m=norm([x-y for x,y in zip(data['source_moment_nm'],data['transferred_moment_nm'])])/norm(data['source_moment_nm'])
        screen=data['uncovered_fraction']<=.01 and (data['excess_mesh_fraction']<=.01 if name=='support' else f<=1e-6 and m<=1e-6)
        results.append({'name':name,'status':'computed','uncovered_fraction':data['uncovered_fraction'],'excess_mesh_fraction':data['excess_mesh_fraction'],'relative_force_error':f,'relative_moment_error':m,'screen_passed':screen,'input_sha256':sha(inp),'result_sha256':sha(out)})
    fixture=json.loads((ROOT/'outputs/stage2-benchmarks/native-six-uniform-overlap-case.json').read_bytes());fixture['mesh']=mesh;fixture['constraints']=[];fixture['forces']=[]
    jac_input=a.output/'jacobian-case.json';jac_input.write_text(json.dumps(fixture,separators=(',',':'),allow_nan=False))
    p=subprocess.run([str(JAC),str(jac_input)],capture_output=True,text=True,timeout=180)
    jac_file=a.output/'jacobian.json';jac_file.write_text(p.stdout if p.returncode==0 else json.dumps({'error':p.stderr.strip()}))
    report={'status':'diagnostic_only','moves':moves,'results':results,'jacobian_exit':p.returncode,'jacobian_sha256':sha(jac_file),'mesh_sha256':sha(mesh_path),'baseline_receipt_sha256':sha(BASE/'receipt.json'),'script_sha256':sha(Path(__file__)),'probe_sha256':sha(PROBE),'jacobian_binary_sha256':sha(JAC),'limitations':['nearest floating polygon projection onto captured tessellation','moved surface is not exact CAD','Jacobian positivity does not prove global injectivity','no physical calibration or analysis admission']}
    (a.output/'receipt.json').write_text(json.dumps(report,indent=2)+'\n')
    print(json.dumps(report,indent=2))
if __name__=='__main__': main()
