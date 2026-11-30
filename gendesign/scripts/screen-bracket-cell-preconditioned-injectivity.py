#!/usr/bin/env python3
"""Exact cell injectivity via a fixed inverse-center-Jacobian transform."""
import argparse
from collections import Counter
import hashlib
import json
from pathlib import Path

ROOT=Path(__file__).resolve().parents[1];BASE=ROOT/'outputs/stage2-benchmarks'
MESH=BASE/'bracket-chord-expanded-trial-fixed-20261027/mesh.json'
PRIOR=BASE/'bracket-cell-symmetric-minors-20261027.json'; TODO=BASE/'bracket-cell-symmetric-minors-unresolved-20261027.json'
BITS=((0,0,0),(1,0,0),(1,1,0),(0,1,0),(0,0,1),(1,0,1),(1,1,1),(0,1,1)); INDEX={v:i for i,v in enumerate(BITS)}
def sha(p):
    with p.open('rb') as f:return hashlib.file_digest(f,'sha256').hexdigest()
def det(m):
    return m[0][0]*(m[1][1]*m[2][2]-m[1][2]*m[2][1])-m[0][1]*(m[1][0]*m[2][2]-m[1][2]*m[2][0])+m[0][2]*(m[1][0]*m[2][1]-m[1][1]*m[2][0])
def jac(points,vertex):
    j=[[0]*3 for _ in range(3)]
    for node,b in zip(points,BITS,strict=True):
        for col in range(3):
            weight=1 if b[col] else -1
            for axis in range(3):
                if axis!=col:weight*=vertex[axis] if b[axis] else 1-vertex[axis]
            for row in range(3):j[row][col]+=node[row]*weight
    return j
def adj(m):
    # Adjugate is transposed cofactor matrix.
    out=[]
    for i in range(3):
        row=[]
        for j in range(3):
            rows=[k for k in range(3) if k!=j];cols=[k for k in range(3) if k!=i]
            row.append((-1 if (i+j)%2 else 1)*(m[rows[0]][cols[0]]*m[rows[1]][cols[1]]-m[rows[0]][cols[1]]*m[rows[1]][cols[0]]))
        out.append(row)
    return out
def screen(points):
    # Four times the center Jacobian is the sum of the four parallel edges.
    center=[[0]*3 for _ in range(3)]
    for col in range(3):
        for bits in BITS:
            if bits[col]:continue
            other=list(bits);other[col]=1;u=points[INDEX[bits]];v=points[INDEX[tuple(other)]]
            for row in range(3):center[row][col]+=v[row]-u[row]
    determinant=det(center)
    if determinant==0:return False
    transform=adj(center); sign=1 if determinant>0 else -1
    transform=[[sign*x for x in row] for row in transform]
    for bits in BITS:
        j=jac(points,bits); b=[[sum(transform[i][k]*j[k][c] for k in range(3)) for c in range(3)] for i in range(3)]
        m=[[b[i][j]+b[j][i] for j in range(3)] for i in range(3)]
        if m[0][0]<=0 or m[0][0]*m[1][1]-m[0][1]*m[1][0]<=0 or det(m)<=0:return False
    return True

def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--output',type=Path,required=True);p.add_argument('--unresolved',type=Path,required=True);a=p.parse_args()
    if a.output.exists() or a.unresolved.exists():raise ValueError('OUTPUT_EXISTS')
    prior=json.loads(PRIOR.read_bytes());todo=json.loads(TODO.read_bytes())
    if prior['mesh_sha256']!=sha(MESH) or prior['unresolved_sha256']!=sha(TODO):raise ValueError('INPUT_IDENTITY')
    cube=[(0,0,0),(2,0,0),(2,3,0),(0,3,0),(0,0,4),(2,0,4),(2,3,4),(0,3,4)]
    if not screen(cube) or not screen([(-x,y,z) for x,y,z in cube]) or screen([(x,y,0) for x,y,z in cube]):raise ValueError('CONTROL_FAILED')
    data=json.loads(MESH.read_bytes());r=[[[float(x).as_integer_ratio() for x in point] for point in data['nodes_m']]][0];den=max(d for p in r for _,d in p);points=[tuple(n*(den//d) for n,d in p) for p in r]
    counts=Counter();remaining=[]
    for i in todo:
        if screen([points[k] for k in data['cells'][i]]):counts['preconditioned_strict_monotonicity_certified']+=1
        else:counts['inconclusive']+=1;remaining.append(i)
    with a.unresolved.open('x') as f:json.dump(remaining,f,separators=(',',':'));f.write('\n')
    result={'status':'completed_sufficient_cell_injectivity_screen','revisited':len(todo),'counts':dict(counts),'mesh_sha256':sha(MESH),'prior_sha256':sha(PRIOR),'input_indices_sha256':sha(TODO),'unresolved_sha256':sha(a.unresolved),'script_sha256':sha(Path(__file__)),
        'method':'exact invertible linear output transform from center Jacobian; symmetric transformed Jacobians positive definite at all reference corners; multiaffine interpolation and strict monotonicity',
        'limitations':['sufficient test only; inconclusive is not proof of a fold','does not establish orientation on its own','shares parsed inputs and Hex8 ordering with previous checks','independent audit of implementation needed','no native CAD or physical qualification']}
    with a.output.open('x') as f:json.dump(result,f,indent=2);f.write('\n')
    print(json.dumps(result,indent=2))
if __name__=='__main__':main()
