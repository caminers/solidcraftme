#!/usr/bin/env python3
"""Check Hex8 strict monotonicity independently via exact symmetric minors."""
import argparse
from collections import Counter
import hashlib
import json
from pathlib import Path

ROOT=Path(__file__).resolve().parents[1]
BASE=ROOT/'outputs/stage2-benchmarks'
MESH=BASE/'bracket-chord-expanded-trial-fixed-20261027/mesh.json'
PREVIOUS=BASE/'bracket-cell-monotonicity-20261027.json'
UNRESOLVED=BASE/'bracket-cell-monotonicity-unresolved-20261027.json'
BITS=((0,0,0),(1,0,0),(1,1,0),(0,1,0),(0,0,1),(1,0,1),(1,1,1),(0,1,1))

def sha(p):
    with p.open('rb') as f:return hashlib.file_digest(f,'sha256').hexdigest()

def positive_symmetric_at_corners(points):
    # A separate shape-function derivative construction. Positive diagonal
    # scaling of the parameter box gives physical-coordinate derivatives.
    scales=[max(p[i] for p in points)-min(p[i] for p in points) for i in range(3)]
    if min(scales)<=0:return False
    prod=scales[0]*scales[1]*scales[2]
    for vertex in BITS:
        j=[[0]*3 for _ in range(3)]
        for node,b in zip(points,BITS,strict=True):
            for col in range(3):
                weight=1 if b[col] else -1
                for axis in range(3):
                    if axis!=col:weight*=vertex[axis] if b[axis] else 1-vertex[axis]
                for row in range(3):j[row][col]+=node[row]*weight*(prod//scales[col])
        m=[[j[a][b]+j[b][a] for b in range(3)] for a in range(3)]
        minor2=m[0][0]*m[1][1]-m[0][1]*m[1][0]
        det=(m[0][0]*(m[1][1]*m[2][2]-m[1][2]*m[2][1])
             -m[0][1]*(m[1][0]*m[2][2]-m[1][2]*m[2][0])
             +m[0][2]*(m[1][0]*m[2][1]-m[1][1]*m[2][0]))
        if m[0][0]<=0 or minor2<=0 or det<=0:return False
    return True

def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--output',type=Path,required=True);p.add_argument('--unresolved',type=Path,required=True);a=p.parse_args()
    if a.output.exists() or a.unresolved.exists():raise ValueError('OUTPUT_EXISTS')
    previous=json.loads(PREVIOUS.read_bytes());old=json.loads(UNRESOLVED.read_bytes())
    if previous['mesh_sha256']!=sha(MESH) or previous['unresolved_sha256']!=sha(UNRESOLVED):raise ValueError('INPUT_IDENTITY')
    cube=[(0,0,0),(2,0,0),(2,3,0),(0,3,0),(0,0,4),(2,0,4),(2,3,4),(0,3,4)]
    if not positive_symmetric_at_corners(cube) or positive_symmetric_at_corners([(-x,y,z) for x,y,z in cube]):raise ValueError('CONTROL_FAILED')
    mesh=json.loads(MESH.read_bytes());ratios=[[float(x).as_integer_ratio() for x in p] for p in mesh['nodes_m']];den=max(d for p in ratios for _,d in p)
    points=[tuple(n*(den//d) for n,d in p) for p in ratios];unresolved=[];counts=Counter()
    for idx,cell in enumerate(mesh['cells']):
        if positive_symmetric_at_corners([points[n] for n in cell]):counts['strict_monotonicity_certified']+=1
        else:counts['inconclusive']+=1;unresolved.append(idx)
    if not set(unresolved).issubset(set(old)):raise ValueError('PREVIOUS_CERTIFICATE_CONTRADICTION')
    with a.unresolved.open('x') as f:json.dump(unresolved,f,separators=(',',':'));f.write('\n')
    report={'status':'completed_sufficient_cell_injectivity_screen','counts':dict(counts),'previously_inconclusive':len(old),'newly_certified':len(old)-len(unresolved),'mesh_sha256':sha(MESH),'previous_sha256':sha(PREVIOUS),'unresolved_sha256':sha(a.unresolved),'script_sha256':sha(Path(__file__)),
        'method':'exact leading principal minors for symmetric scaled Jacobian at all eight reference corners; convexity and multiaffine interpolation imply strict positive definiteness throughout',
        'limitations':['sufficient test, not a classification of inconclusive cells','both tests share parsed inputs, standard ordering and scaling convention','no proof of mesh-to-CAD fidelity or physical behavior','independent implementation requires review']}
    with a.output.open('x') as f:json.dump(report,f,indent=2);f.write('\n')
    print(json.dumps(report,indent=2))
if __name__=='__main__':main()
