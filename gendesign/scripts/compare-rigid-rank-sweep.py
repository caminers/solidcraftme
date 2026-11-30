#!/usr/bin/env python3
"""Compare single-element solver support refusals with exact rational rank."""
from fractions import Fraction
import hashlib
import json
import os
from pathlib import Path
import random
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
BINARY = Path(os.environ['GENDESIGN_RIGID_PROBE']).resolve()
SEED = 20261026

def sha(data): return hashlib.sha256(data).hexdigest()
def exact_rank(rows):
    a = [[Fraction(x) for x in row] for row in rows]
    rank = 0
    for col in range(6):
        pivot = next((i for i in range(rank, len(a)) if a[i][col] != 0), None)
        if pivot is None: continue
        a[rank], a[pivot] = a[pivot], a[rank]
        value = a[rank][col]
        a[rank] = [x / value for x in a[rank]]
        for i in range(rank+1, len(a)):
            multiplier = a[i][col]
            a[i] = [x-multiplier*y for x,y in zip(a[i],a[rank])]
        rank += 1
    return rank

def main():
    rng = random.Random(SEED)
    hex_nodes = [[4,-3,5],[5,-3,5],[5,-2,5],[4,-2,5],[4,-3,6],[5,-3,6],[5,-2,6],[4,-2,6]]
    tet_nodes = [[4,-3,5],[5,-3,5],[4,-2,5],[4,-3,6]]
    material = {'young_moduli_pa':[2e9]*3, 'shear_moduli_pa':[0.8e9]*3, 'poisson_ratios':[0.25]*3, 'material_to_part':[[1,0,0],[0,1,0],[0,0,1]]}
    cases = []; expected = []
    for kind, nodes, cell in [('hex',hex_nodes,list(range(8))),('tetra',tet_nodes,list(range(4)))]:
        dofs = [(node,axis) for node in range(len(nodes)) for axis in range(3)]
        patterns = [[], dofs] + [rng.sample(dofs, rng.randrange(len(dofs)+1)) for _ in range(238)]
        for pattern in patterns:
            rows = []
            for node,axis in pattern:
                x,y,z = nodes[node]
                rows.append(([1,0,0,0,z,-y],[0,1,0,-z,0,x],[0,0,1,y,-x,0])[axis])
            rank = exact_rank(rows)
            constraints = [{'node':n,'axis':a,'displacement_m':0} for n,a in pattern]
            cases.append({'kind':kind,'case':{'mesh':{'nodes_m':nodes,'cells':[cell]},'material':material,'constraints':constraints,'forces':[]}})
            expected.append((kind,rank))
    payload = json.dumps(cases,separators=(',',':'),allow_nan=False).encode()
    with tempfile.TemporaryDirectory(prefix='rigid-rank-') as td:
        path=Path(td)/'cases.json';path.write_bytes(payload)
        result=json.loads(subprocess.run([str(BINARY),str(path)],capture_output=True,text=True,check=True).stdout)
    if len(result)!=len(cases): raise ValueError('case count mismatch')
    counts={'hex':{'rank_deficient':0,'full_rank':0},'tetra':{'rank_deficient':0,'full_rank':0}}
    mismatches=[]
    for i,((kind,rank),report) in enumerate(zip(expected,result)):
        want='solved' if rank==6 else 'CONSTRAINT_RIGID_MODE'
        counts[kind]['full_rank' if rank==6 else 'rank_deficient']+=1
        for path,value in report.items():
            if value!=want: mismatches.append({'index':i,'kind':kind,'rank':rank,'path':path,'expected':want,'actual':value})
    passed=not mismatches
    report={'seed':SEED,'cases':len(cases),'counts':counts,'mismatches':mismatches[:20], 'mismatch_count':len(mismatches),
            'input_sha256':sha(payload),'script_sha256':sha(Path(__file__).read_bytes()),
            'probe_source_sha256':sha((ROOT/'crates/analysis/examples/rigid_rank_sweep.rs').read_bytes()),
            'hex_source_sha256':sha((ROOT/'crates/analysis/src/fem.rs').read_bytes()),'tetra_source_sha256':sha((ROOT/'crates/analysis/src/tetra.rs').read_bytes()),
            'executable_sha256':sha(BINARY.read_bytes()),'passed':passed,
            'limitations':['single synthetic well-spaced elements','exact rigid-mode rank does not test internal mechanisms or geometric validity','no physical calibration or production worker qualification']}
    (ROOT/'outputs/stage2-benchmarks/rigid-support-rank-sweep.json').write_text(json.dumps(report,indent=2)+'\n')
    print(json.dumps(report,indent=2))
    if not passed: raise SystemExit(1)

if __name__=='__main__': main()
