#!/usr/bin/env python3
"""Independently reconstruct worst priority-bound witnesses using Fraction arithmetic."""
import contextlib, hashlib, io, json, runpy
from fractions import Fraction as F
from pathlib import Path
import numpy as np
ROOT=Path(__file__).resolve().parents[1];OUT=ROOT/'outputs/stage2-benchmarks';R=OUT/'whole-surface-exact-projected-witness.json'
sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
with contextlib.redirect_stdout(io.StringIO()):base=runpy.run_path(str(ROOT/'scripts/estimate-surface-patch-upper.py'))
tri=base['triangles'];quad=base['quads'];receipt=json.loads(R.read_bytes())
if receipt['source_sha256']!=sha(base['SOURCE']) or receipt['mesh_model_sha256']!=sha(base['mesh']['model']) or receipt['script_sha256']!=sha(ROOT/'scripts/exact-projected-surface-witness.py'):raise ValueError('identity mismatch')
def vertex(x):return [F(float(v)) for v in x]
def triangle(p,i,j,n):
    if min(i,j)<0 or i+j>n:raise ValueError('invalid triangle parameter')
    return [((n-i-j)*p[0][k]+i*p[1][k]+j*p[2][k])/n for k in range(3)]
def quadrilateral(p,i,j,n):
    if not (0<=i<=n and 0<=j<=n):raise ValueError('invalid quad parameter')
    return [((n-i)*(n-j)*p[0][k]+i*(n-j)*p[1][k]+i*j*p[2][k]+(n-i)*j*p[3][k])/(n*n) for k in range(3)]
def distance(a,b):return sum((x-y)**2 for x,y in zip(a,b))
def check(direction):
    item=receipt[direction];p=item['worst_patch'];src=p['source_element'];n=p['denominator'];params=p['parameter_corners']; target=p['target_witness']
    element=target['element'];u=target['u'];v=target['v'];tn=target['denominator']
    if direction=='capture_to_mesh':
        controls=[triangle([vertex(x) for x in tri[src]],i,j,n) for i,j in params]
        witness=quadrilateral([vertex(x) for x in quad[element]],u,v,tn)
    else:
        controls=[quadrilateral([vertex(x) for x in quad[src]],i,j,n) for i,j in params]
        witness=triangle([vertex(x) for x in tri[element]],u,v,tn)
    exact=max(distance(c,witness) for c in controls);reported=F(int(item['maximum_squared_numerator']),int(item['squared_denominator']))
    if exact!=reported:raise ValueError('worst squared bound mismatch')
    return {'worst_bound_squared_numerator':str(exact.numerator),'worst_bound_squared_denominator':str(exact.denominator),'target_parameters':target,'exact_match':True}
result={'receipt_sha256':sha(R),'script_sha256':sha(Path(__file__)),'capture_to_mesh':check('capture_to_mesh'),'mesh_to_capture':check('mesh_to_capture'),'qualification':'research_only_unqualified','limitations':['reconstructs the two reported worst patches only, not every heap entry','uses the same source reader and element ordering','does not independently validate coverage, exact CAD or material applicability']}
(OUT/'projected-surface-witness-worst-audit.json').write_text(json.dumps(result,indent=2)+'\n');print(json.dumps(result,indent=2))
