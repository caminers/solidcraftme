#!/usr/bin/env python3
"""Independently reconstruct worst priority-bound witnesses using Fraction arithmetic."""
import contextlib, hashlib, io, json, runpy
from fractions import Fraction as F
from pathlib import Path
import numpy as np
ROOT=Path(__file__).resolve().parents[1];OUT=ROOT/'outputs/stage2-benchmarks';R=OUT/'whole-surface-exact-priority-witness.json'
sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
with contextlib.redirect_stdout(io.StringIO()):base=runpy.run_path(str(ROOT/'scripts/estimate-surface-patch-upper.py'))
tri=base['triangles'];quad=base['quads'];receipt=json.loads(R.read_bytes())
if receipt['source_sha256']!=sha(base['SOURCE']) or receipt['mesh_model_sha256']!=sha(base['mesh']['model']) or receipt['script_sha256']!=sha(ROOT/'scripts/exact-priority-surface-witness.py'):raise ValueError('identity mismatch')
def vertex(x):return [F(float(v)) for v in x]
def triangle(p,i,j,n):
    if min(i,j)<0 or i+j>n:raise ValueError('invalid triangle parameter')
    return [((n-i-j)*p[0][k]+i*p[1][k]+j*p[2][k])/n for k in range(3)]
def quadrilateral(p,i,j,n):
    if not (0<=i<=n and 0<=j<=n):raise ValueError('invalid quad parameter')
    return [((n-i)*(n-j)*p[0][k]+i*(n-j)*p[1][k]+i*j*p[2][k]+(n-i)*j*p[3][k])/(n*n) for k in range(3)]
def distance(a,b):return sum((x-y)**2 for x,y in zip(a,b))
def find_triangle_target(index):
    length=np.max(np.linalg.norm(tri[:,[1,2,0]]-tri[:,[0,1,2]],axis=2),axis=1);required=np.maximum(1,np.ceil(length/2).astype(int));steps=np.array([1<<(int(x)-1).bit_length() for x in required])
    for n0 in np.unique(steps):
        n=int(n0);group=np.flatnonzero(steps==n);count=len(group)
        for i in range(n+1):
            for j in range(n+1-i):
                if index<count:return int(group[index]),i,j,n
                index-=count
    raise ValueError('triangle target index invalid')
def check(direction):
    item=receipt[direction];p=item['worst_patch'];src=p['source_element'];n=p['denominator'];index=p['target_witness_index'];params=p['parameter_corners']
    if direction=='capture_to_mesh':
        controls=[triangle([vertex(x) for x in tri[src]],i,j,n) for i,j in params]
        slot,element=divmod(index,len(quad)); qn=receipt['quad_witness_subdivisions'];u,v=divmod(slot,qn+1);witness=quadrilateral([vertex(x) for x in quad[element]],u,v,qn);target={'quad':element,'u':u,'v':v,'denominator':qn}
    else:
        controls=[quadrilateral([vertex(x) for x in quad[src]],i,j,n) for i,j in params]
        element,u,v,tn=find_triangle_target(index);witness=triangle([vertex(x) for x in tri[element]],u,v,tn);target={'triangle':element,'u':u,'v':v,'denominator':tn}
    exact=max(distance(c,witness) for c in controls);reported=F(int(item['maximum_squared_numerator']),int(item['squared_denominator']))
    if exact!=reported:raise ValueError('worst squared bound mismatch')
    return {'worst_bound_squared_numerator':str(exact.numerator),'worst_bound_squared_denominator':str(exact.denominator),'target_parameters':target,'exact_match':True}
result={'receipt_sha256':sha(R),'script_sha256':sha(Path(__file__)),'capture_to_mesh':check('capture_to_mesh'),'mesh_to_capture':check('mesh_to_capture'),'qualification':'research_only_unqualified','limitations':['reconstructs the two reported worst patches only, not every heap entry','uses the same source reader and element ordering','does not independently validate coverage, exact CAD or material applicability']}
(OUT/'priority-surface-witness-worst-audit.json').write_text(json.dumps(result,indent=2)+'\n');print(json.dumps(result,indent=2))
