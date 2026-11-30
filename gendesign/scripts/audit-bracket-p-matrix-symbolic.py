#!/usr/bin/env python3
"""Independent symbolic power-to-Bernstein P-matrix audit for bracket cells."""
import argparse
from collections import Counter
import hashlib
import itertools
import json
from pathlib import Path
import sympy as sp

ROOT=Path(__file__).resolve().parents[1];BASE=ROOT/'outputs/stage2-benchmarks'
MESH=BASE/'bracket-chord-expanded-trial-fixed-20261027/mesh.json';PRIOR=BASE/'bracket-cell-p-matrix-20261027.json';INPUT=BASE/'bracket-cell-preconditioned-unresolved-20261027.json'
BITS=((0,0,0),(1,0,0),(1,1,0),(0,1,0),(0,0,1),(1,0,1),(1,1,1),(0,1,1))

def sha(p):
    with p.open('rb') as f:return hashlib.file_digest(f,'sha256').hexdigest()

def audit(points):
    variables=sp.symbols('x y z'); field=[]
    for axis in range(3):
        expression=0
        for point,bits in zip(points,BITS,strict=True):
            weight=sp.prod(variables[k] if bits[k] else 1-variables[k] for k in range(3))
            expression+=point[axis]*weight
        field.append(sp.expand(expression))
    jac=sp.Matrix(field).jacobian(variables)
    middle=jac.subs({x:sp.Rational(1,2) for x in variables});det=middle.det()
    if det==0:return False,0
    adj=middle.adjugate() * (1 if det>0 else -1);matrix=adj*jac
    minors=[matrix[i,i] for i in range(3)]
    minors += [matrix.extract([i,j],[i,j]).det() for i,j in ((0,1),(0,2),(1,2))]
    minors.append(matrix.det())
    count=0
    for m in minors:
        poly=sp.Poly(m,*variables)
        if any(poly.degree(v)>2 for v in variables):raise ValueError('UNEXPECTED_POLYNOMIAL_DEGREE')
        terms=dict(poly.terms())
        for target in itertools.product(range(3),repeat=3):
            coeff=0
            for exponents,value in terms.items():
                if all(exponents[k]<=target[k] for k in range(3)):
                    weight=sp.prod(sp.Rational(sp.binomial(target[k],exponents[k]),sp.binomial(2,exponents[k])) for k in range(3))
                    coeff+=value*weight
            count+=1
            if coeff<=0:return False,count
    return True,count

def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--output',type=Path,required=True);a=p.parse_args()
    if a.output.exists():raise ValueError('OUTPUT_EXISTS')
    prior=json.loads(PRIOR.read_bytes());todo=json.loads(INPUT.read_bytes())
    if prior['mesh_sha256']!=sha(MESH) or prior['input_indices_sha256']!=sha(INPUT):raise ValueError('INPUT_IDENTITY')
    cube=[(0,0,0),(2,0,0),(2,3,0),(0,3,0),(0,0,4),(2,0,4),(2,3,4),(0,3,4)]
    if not audit(cube)[0] or audit([(x,y,0) for x,y,z in cube])[0]:raise ValueError('CONTROL_FAILED')
    mesh=json.loads(MESH.read_bytes());r=[[float(x).as_integer_ratio() for x in p] for p in mesh['nodes_m']];den=max(d for p in r for _,d in p);nodes=[tuple(n*(den//d) for n,d in p) for p in r]
    counts=Counter();checked=0
    for i in todo:
        passed,n=audit([nodes[k] for k in mesh['cells'][i]]);checked+=n
        counts['certified' if passed else 'inconclusive']+=1
    if counts['certified']!=prior['counts'].get('p_matrix_certified',0):raise ValueError('SCREEN_DISAGREEMENT')
    result={'status':'independent_symbolic_positivity_agreement','cells':len(todo),'counts':dict(counts),'bernstein_coefficients_checked':checked,'sympy_version':sp.__version__,
            'mesh_sha256':sha(MESH),'prior_sha256':sha(PRIOR),'input_indices_sha256':sha(INPUT),'script_sha256':sha(Path(__file__)),
            'limitations':['same binary64 inputs, Hex8 ordering and center-transform concept','agreement does not authenticate input or CAD geometry','P-matrix theorem assumptions and implementation still require review','no physical validation']}
    with a.output.open('x') as f:json.dump(result,f,indent=2);f.write('\n')
    print(json.dumps(result,indent=2))
if __name__=='__main__':main()
