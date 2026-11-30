#!/usr/bin/env python3
"""Sufficient exact monotonicity screen for each parsed bracket Hex8 cell."""
import argparse
from collections import Counter
from fractions import Fraction
import hashlib
import json
from pathlib import Path

ROOT=Path(__file__).resolve().parents[1]
MESH=ROOT/'outputs/stage2-benchmarks/bracket-chord-expanded-trial-fixed-20261027/mesh.json'
BITS=((0,0,0),(1,0,0),(1,1,0),(0,1,0),(0,0,1),(1,0,1),(1,1,1),(0,1,1))
BY_BITS={b:i for i,b in enumerate(BITS)}

def sha(path):
    with path.open('rb') as f:return hashlib.file_digest(f,'sha256').hexdigest()

def screen(points):
    # F is trilinear on [0,1]^3. Scaling each input coordinate by the
    # corresponding positive axis extent preserves the rectangular domain.
    scales=[max(p[i] for p in points)-min(p[i] for p in points) for i in range(3)]
    if any(x<=0 for x in scales):return None
    product=scales[0]*scales[1]*scales[2]
    minimum=None
    for bits in BITS:
        jac=[]
        for physical in range(3):
            row=[]
            for direction in range(3):
                lo=list(bits);hi=list(bits);lo[direction]=0;hi[direction]=1
                derivative=points[BY_BITS[tuple(hi)]][physical]-points[BY_BITS[tuple(lo)]][physical]
                row.append(derivative*(product//scales[direction]))
            jac.append(row)
        for i in range(3):
            diagonal=2*jac[i][i]
            off=sum(abs(jac[i][j]+jac[j][i]) for j in range(3) if j!=i)
            if diagonal<=off:return None
            margin=Fraction(diagonal-off,diagonal)
            minimum=margin if minimum is None else min(minimum,margin)
    return minimum

def main():
    parser=argparse.ArgumentParser(description=__doc__);parser.add_argument('--output',type=Path,required=True);parser.add_argument('--unresolved',type=Path,required=True);a=parser.parse_args()
    if a.output.exists() or a.unresolved.exists():raise ValueError('OUTPUT_EXISTS')
    cube=[(0,0,0),(2,0,0),(2,3,0),(0,3,0),(0,0,4),(2,0,4),(2,3,4),(0,3,4)]
    if screen(cube) is None or screen([(-x,y,z) for x,y,z in cube]) is not None:raise ValueError('SYNTHETIC_CONTROL_FAILED')
    mesh=json.loads(MESH.read_bytes());ratios=[[float(v).as_integer_ratio() for v in p] for p in mesh['nodes_m']]
    den=max(d for row in ratios for _,d in row);points=[tuple(n*(den//d) for n,d in row) for row in ratios]
    counts=Counter();unresolved=[];minimum=None;minimum_cell=None
    for i,cell in enumerate(mesh['cells']):
        if len(cell)!=8 or len(set(cell))!=8 or any(n<0 or n>=len(points) for n in cell):raise ValueError('CELL_INVALID')
        margin=screen([points[n] for n in cell])
        if margin is None:counts['inconclusive']+=1;unresolved.append(i)
        else:
            counts['strict_monotonicity_certified']+=1
            if minimum is None or margin<minimum:minimum,minimum_cell=margin,i
    with a.unresolved.open('x') as f:json.dump(unresolved,f,separators=(',',':'));f.write('\n')
    report={'status':'completed_sufficient_cell_injectivity_screen','cells':len(mesh['cells']),'counts':dict(counts),'minimum_vertex_margin_fraction':str(minimum) if minimum is not None else None,'minimum_margin_display':float(minimum) if minimum is not None else None,'minimum_cell':minimum_cell,'mesh_sha256':sha(MESH),'unresolved_sha256':sha(a.unresolved),'script_sha256':sha(Path(__file__)),'qualification':'research_only_unqualified',
      'method':'exact dyadic Jacobian at all reference corners; positive strict diagonal dominance of symmetric Jacobian after positive per-axis input scaling; trilinear Jacobian symmetric entries are multiaffine',
      'limitations':['sufficient monotonicity condition; inconclusive is not evidence of a fold','does not prove inter-cell conformity, native CAD correspondence or physical behavior','parsed binary64 coordinates and standard Hex8 ordering assumed','mathematical implementation requires independent audit']}
    with a.output.open('x') as f:json.dump(report,f,indent=2);f.write('\n')
    print(json.dumps(report,indent=2))
if __name__=='__main__':main()
