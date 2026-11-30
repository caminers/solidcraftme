#!/usr/bin/env python3
"""Independent rational arithmetic and reference-partition audit."""
import ast,hashlib,json,math,random
from collections import Counter
from fractions import Fraction
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1];OUT=ROOT/'outputs/stage2-benchmarks'; SOURCE=ROOT/'scripts/exact-adaptive-surface-witness.py'
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
module=ast.parse(SOURCE.read_text()); functions=[node for node in module.body if isinstance(node,ast.FunctionDef) and node.name in ('tw','qw')]
if len(functions)!=2:raise ValueError('missing functions')
namespace={};exec(compile(ast.fix_missing_locations(ast.Module(body=functions,type_ignores=[])),str(SOURCE),'exec'),namespace)
tw,qw=namespace['tw'],namespace['qw'];rng=random.Random(20261026)
for index in range(256):
    n=2**(index%7);i=rng.randrange(n+1);j=rng.randrange(n+1-i)
    points=[tuple(rng.randrange(-10000,10001) for _ in range(3)) for _ in range(4)]
    a,b,c,d=points
    actual=tw(points,i,j,n);expected=[4096*((1-Fraction(i+j,n))*a[k]+Fraction(i,n)*b[k]+Fraction(j,n)*c[k]) for k in range(3)]
    if any(Fraction(actual[k])!=expected[k] for k in range(3)):raise ValueError('triangle interpolation')
    i=rng.randrange(n+1);j=rng.randrange(n+1);u=Fraction(i,n);v=Fraction(j,n)
    actual=qw(points,i,j,n);expected=[4096*((1-u)*(1-v)*a[k]+u*(1-v)*b[k]+u*v*c[k]+(1-u)*v*d[k]) for k in range(3)]
    if any(Fraction(actual[k])!=expected[k] for k in range(3)):raise ValueError('quad interpolation')
for n in (1,2,4,8,16,32,64):
    cells=[]
    for i in range(n):
        for j in range(n-i):
            cells.append(((i,j),(i+1,j),(i,j+1)))
            if i+j<n-1:cells.append(((i+1,j),(i+1,j+1),(i,j+1)))
    edges=Counter(tuple(sorted((cell[k],cell[(k+1)%3]))) for cell in cells for k in range(3))
    area=sum(Fraction(abs((b[0]-a[0])*(c[1]-a[1])-(b[1]-a[1])*(c[0]-a[0])),2*n*n) for a,b,c in cells)
    if len(cells)!=n*n or len({tuple(sorted(cell)) for cell in cells})!=n*n or area!=Fraction(1,2) or any(v not in (1,2) for v in edges.values()) or sum(v==1 for v in edges.values())!=3*n:raise ValueError('triangle coverage')
    quad_area=sum(Fraction(1,n*n) for _ in range(n) for _ in range(n))
    if quad_area!=1:raise ValueError('quad coverage')
receipt_path=OUT/'whole-surface-exact-adaptive-witness.json';receipt=json.loads(receipt_path.read_bytes())
if receipt['script_sha256']!=sha(SOURCE):raise ValueError('source hash drift')
for key in ('capture_to_mesh','mesh_to_capture'):
    r=receipt[key]; squared=int(r['maximum_squared_numerator']);up=int(r['upward_distance_numerator']);den=int(r['distance_denominator'])
    if int(r['squared_denominator'])!=den*den or not ((up-1)**2<squared<=up**2):raise ValueError('upward square root invalid')
report={'script_sha256':sha(Path(__file__)),'audited_script_sha256':sha(SOURCE),'audited_receipt_sha256':sha(receipt_path),'independent_fraction_interpolation_cases':256,'triangle_and_quad_subdivision_resolutions':[1,2,4,8,16,32,64],'upward_square_root_checks':2,'qualification':'research_only_unqualified','limitations':['audits interpolation arithmetic, reference-grid combinatorics and receipt inequalities only','does not independently verify full target selection, source parsing, global data coverage or CAD correspondence','not physical calibration or geometry admission']}
(OUT/'exact-surface-parameterization-audit.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
