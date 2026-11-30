#!/usr/bin/env python3
"""Sufficient exact P-matrix screen for remaining bracket Hex8 cells."""
import argparse
from collections import Counter
import hashlib
import importlib.util
import itertools
import json
from pathlib import Path

ROOT=Path(__file__).resolve().parents[1];BASE=ROOT/'outputs/stage2-benchmarks'
MESH=BASE/'bracket-chord-expanded-trial-fixed-20261027/mesh.json'; PRIOR=BASE/'bracket-cell-preconditioned-monotonicity-20261027.json';TODO=BASE/'bracket-cell-preconditioned-unresolved-20261027.json'
HELPER=ROOT/'scripts/screen-bracket-cell-preconditioned-injectivity.py'
spec=importlib.util.spec_from_file_location('preconditioned',HELPER);h=importlib.util.module_from_spec(spec);spec.loader.exec_module(h)
def sha(p):
    with p.open('rb') as f:return hashlib.file_digest(f,'sha256').hexdigest()
def transform_axis(values,axis):
    out={}
    for a in range(3):
        for b in range(3):
            other=[i for i in range(3) if i!=axis];keys=[]
            for k in range(3):
                x=[0]*3;x[axis]=k;x[other[0]]=a;x[other[1]]=b;keys.append(tuple(x))
            p0,p1,p2=(values[k] for k in keys)
            for k,v in zip(keys,(2*p0,4*p1-p0-p2,2*p2),strict=True):out[k]=v
    return out
def screen(points):
    center=[[0]*3 for _ in range(3)]
    for col in range(3):
        for bits in h.BITS:
            if bits[col]:continue
            other=list(bits);other[col]=1;u=points[h.INDEX[bits]];v=points[h.INDEX[tuple(other)]]
            for row in range(3):center[row][col]+=v[row]-u[row]
    d=h.det(center)
    if d==0:return False
    transform=[[x*(1 if d>0 else -1) for x in row] for row in h.adj(center)]
    polynomials=[{} for _ in range(7)]
    for loc in itertools.product(range(3), repeat=3):
        j=[[0]*3 for _ in range(3)]
        for node,bits in zip(points,h.BITS,strict=True):
            for col in range(3):
                weight=1 if bits[col] else -1
                for axis in range(3):
                    if axis!=col:weight*=loc[axis] if bits[axis] else 2-loc[axis]
                for row in range(3):j[row][col]+=node[row]*weight
        m=[[sum(transform[i][k]*j[k][t] for k in range(3)) for t in range(3)] for i in range(3)]
        values=[m[i][i] for i in range(3)] + [m[i][i]*m[j][j]-m[i][j]*m[j][i] for i,j in ((0,1),(0,2),(1,2))] + [h.det(m)]
        for poly,value in zip(polynomials,values,strict=True):poly[loc]=value
    for poly in polynomials:
        for axis in range(3):poly=transform_axis(poly,axis)
        if min(poly.values())<=0:return False
    return True

def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--output',type=Path,required=True);p.add_argument('--unresolved',type=Path,required=True);a=p.parse_args()
    if a.output.exists() or a.unresolved.exists():raise ValueError('OUTPUT_EXISTS')
    prior=json.loads(PRIOR.read_bytes());todo=json.loads(TODO.read_bytes())
    if prior['mesh_sha256']!=sha(MESH) or prior['unresolved_sha256']!=sha(TODO):raise ValueError('INPUT_IDENTITY')
    cube=[(0,0,0),(2,0,0),(2,3,0),(0,3,0),(0,0,4),(2,0,4),(2,3,4),(0,3,4)]
    if not screen(cube) or not screen([(-x,y,z) for x,y,z in cube]) or screen([(x,y,0) for x,y,z in cube]):raise ValueError('CONTROL_FAILED')
    mesh=json.loads(MESH.read_bytes());ratios=[[float(v).as_integer_ratio() for v in p] for p in mesh['nodes_m']];den=max(d for p in ratios for _,d in p);points=[tuple(n*(den//d) for n,d in p) for p in ratios]
    counts=Counter();remaining=[]
    for index in todo:
        if screen([points[k] for k in mesh['cells'][index]]):counts['p_matrix_certified']+=1
        else:counts['inconclusive']+=1;remaining.append(index)
    with a.unresolved.open('x') as f:json.dump(remaining,f,separators=(',',':'));f.write('\n')
    report={'status':'completed_sufficient_p_matrix_screen','revisited':len(todo),'counts':dict(counts),'mesh_sha256':sha(MESH),'prior_sha256':sha(PRIOR),'input_indices_sha256':sha(TODO),'unresolved_sha256':sha(a.unresolved),'helper_sha256':sha(HELPER),'script_sha256':sha(Path(__file__)),
      'method':'fixed invertible output transform; all seven principal minors bounded by degree-two tensor Bernstein coefficients from exact dyadic evaluations',
      'theorem':'https://fig.if.usp.br/~marchett/fluidos/jacobian-matrix-global-univalence-mapping_gale-nikaido.pdf',
      'limitations':['strict positive coefficients are sufficient only; inconclusive does not mean noninjective','uses P-matrix global univalence on a closed rectangular parameter domain','requires independent audit of polynomial degrees, Bernstein conversion and implementation','parsed binary64 geometry and standard Hex8 ordering only','no native CAD or physical validation']}
    with a.output.open('x') as f:json.dump(report,f,indent=2);f.write('\n')
    print(json.dumps(report,indent=2))
if __name__=='__main__':main()
