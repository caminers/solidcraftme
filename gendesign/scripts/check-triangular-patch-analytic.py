#!/usr/bin/env python3
"""Compare planar research transfer with closed-form triangular shape integrals."""
import argparse
import hashlib
import json
from pathlib import Path
import random
import subprocess
import tempfile

root = Path(__file__).resolve().parents[1]
p = argparse.ArgumentParser()
p.add_argument('--probe', type=Path, default=root/'target/release/examples/planar_overlap_probe')
args = p.parse_args()
rng = random.Random(20261026)
nodes = [[0,0,0],[1,0,0],[1,1,0],[0,1,0],[0,0,1],[1,0,1],[1,1,1],[0,1,1]]
mesh = {'nodes_m':nodes, 'cells':[[0,1,2,3,4,5,6,7]]}
cases = []
while len(cases) < 200:
    xy = [(rng.uniform(.05,.95),rng.uniform(.05,.95)) for _ in range(3)]
    signed_area = ((xy[1][0]-xy[0][0])*(xy[2][1]-xy[0][1])-(xy[1][1]-xy[0][1])*(xy[2][0]-xy[0][0]))/2
    if abs(signed_area) < .002:
        continue
    if (signed_area > 0) != (len(cases) % 2 == 0): xy.reverse()
    cases.append(xy)
raw = json.dumps(cases,separators=(',',':')).encode()
maximum = 0.0
with tempfile.TemporaryDirectory(prefix='gendesign-triangle-sweep-') as tmp:
    path = Path(tmp)/'input.json'
    for xy in cases:
        tri = [[x,y,1.] for x,y in xy]
        load = {'faces':[[4,5,6,7]], 'source_triangles_m':[tri], 'plane_origin_m':[0,0,1],
                'plane_u':[1,0,0], 'plane_v':[0,1,0], 'plane_tolerance_m':1e-9,
                'resultant_n':[0,0,10], 'moment_origin_m':[0,0,0]}
        path.write_text(json.dumps({'mesh':mesh,'load':load},separators=(',',':')))
        result = json.loads(subprocess.run([args.probe,path],check=True,capture_output=True,text=True,timeout=20).stdout)
        x = sum(v[0] for v in xy)/3
        y = sum(v[1] for v in xy)/3
        xymean = (sum(v[0] for v in xy)*sum(v[1] for v in xy)+sum(a*b for a,b in xy))/12
        expected = [10*(1-x-y+xymean),10*(x-xymean),10*xymean,10*(y-xymean)]
        force = {item['node']:item['force_n'] for item in result['forces']}
        actual = [force.get(i,[0,0,0])[2] for i in range(4,8)]
        differences = [abs(a-b) for a,b in zip(actual,expected)]
        differences += [abs(a-b) for a,b in zip(result['transferred_force_n'],[0,0,10])]
        differences += [abs(a-b) for a,b in zip(result['transferred_moment_nm'],[10*y,-10*x,0])]
        maximum = max(maximum,*differences)
        if max(differences)>1e-9: raise ValueError(f'analytic mismatch: {max(differences)}')
sha = lambda b:hashlib.sha256(b).hexdigest()
report = {'cases':len(cases),'counterclockwise_cases':100,'clockwise_cases':100,'seed':20261026,'input_sha256':sha(raw),'probe_sha256':sha(args.probe.read_bytes()),
          'script_sha256':sha(Path(__file__).read_bytes()),'maximum_absolute_error':maximum,'passed':True,
          'qualification':'experimental_unqualified','limitations':['single planar square face and interior triangles',
          'does not establish clipping correctness, CAD identity, supports, curved faces or physical calibration']}
(root/'outputs/stage2-benchmarks/analytic-triangular-patch-sweep.json').write_text(json.dumps(report,indent=2)+'\n')
print(json.dumps(report,indent=2))
