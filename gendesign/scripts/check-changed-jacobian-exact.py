#!/usr/bin/env python3
"""Exact dyadic Bernstein determinant check on locally changed Hex8 elements."""
import contextlib,hashlib,io,itertools,json,os,runpy
from pathlib import Path
import numpy as np
ROOT=Path(__file__).resolve().parents[1];OUT=ROOT/'outputs/stage2-benchmarks'
BASE=OUT/'native-six-projected-blend-2x-half-case.json';CASE=OUT/'native-six-relaxed-load-count-2x-case.json';PROBE=OUT/'relaxed-load-count-probe.json'
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
with contextlib.redirect_stdout(io.StringIO()):
    exact=runpy.run_path(str(ROOT/'scripts/check-all-shared-exact.py'))
    floating=runpy.run_path(str(ROOT/'scripts/check-refined-hex-jacobians.py'))
SIGNS=[(-1,-1,-1),(1,-1,-1),(1,1,-1),(-1,1,-1),(-1,-1,1),(1,-1,1),(1,1,1),(-1,1,1)]
TRANS=[[2,0,0],[-1,4,-1],[0,0,2]]
def det(a,b,c):return a[0]*(b[1]*c[2]-b[2]*c[1])-a[1]*(b[0]*c[2]-b[2]*c[0])+a[2]*(b[0]*c[1]-b[1]*c[0])
def coefficients(points):
    grid=[[[0]*3 for _ in range(3)] for _ in range(3)]
    for i,j,k in itertools.product(range(3),repeat=3):
        r,s,t=i-1,j-1,k-1;cols=[[0,0,0] for _ in range(3)]
        for p,(a,b,c) in zip(points,SIGNS,strict=True):
            g=(a*(1+b*s)*(1+c*t),b*(1+a*r)*(1+c*t),c*(1+a*r)*(1+b*s))
            for x in range(3):
                for axis in range(3):cols[axis][x]+=(p[x]-points[0][x])*g[axis]
        grid[i][j][k]=det(*cols)
    return [sum(TRANS[i][a]*TRANS[j][b]*TRANS[k][c]*grid[a][b][c] for a,b,c in itertools.product(range(3),repeat=3)) for i,j,k in itertools.product(range(3),repeat=3)]
cube=[(0,0,0),(1,0,0),(1,1,0),(0,1,0),(0,0,1),(1,0,1),(1,1,1),(0,1,1)]
if not all(x>0 for x in coefficients(cube)):raise ValueError('unit cube')
if not all(x<0 for x in coefficients([(-x,y,z) for x,y,z in cube])):raise ValueError('reflection')
if not all(x==0 for x in coefficients([(x,y,0) for x,y,z in cube])):raise ValueError('collapse')
base=json.loads(BASE.read_bytes());case=json.loads(CASE.read_bytes());probe=json.loads(PROBE.read_bytes())
if probe['candidate_case_sha256']!=sha(CASE) or probe['base_case_sha256']!=sha(BASE) or not probe['jacobian_trial_pass'] or case['mesh']['cells']!=base['mesh']['cells']:raise ValueError('identity')
a=np.asarray(base['mesh']['nodes_m']);b=np.asarray(case['mesh']['nodes_m']);cells=np.asarray(case['mesh']['cells'],dtype=np.int64)
if a.shape!=b.shape or not np.isfinite(b).all():raise ValueError('bad coordinates')
moved=np.any(a!=b,axis=1);changed=np.flatnonzero(np.any(moved[cells],axis=1))
all_mode=os.environ.get('CHECK_ALL_CELLS','0')=='1'
target=np.arange(len(cells)) if all_mode else changed
integer,den=exact['integer_points'](b.tolist());scale=8*(8*den)**3
minimum=None;worst=None;nonpositive=0;cross_errors=[];sample=set(target[np.linspace(0,len(target)-1,min(20,len(target)),dtype=int)].tolist())
for cell in target:
    points=[integer[i] for i in cells[cell]];co=coefficients(points);m=min(co)
    if minimum is None or m<minimum:minimum=m;worst=int(cell)
    nonpositive+=int(m<=0)
    if cell in sample:
        grid=np.empty((1,3,3,3));p=b[cells[cell]][None,:,:]*1000
        for i,j,k in itertools.product(range(3),repeat=3):grid[0,i,j,k]=floating['jacobians'](p,(-1+i,-1+j,-1+k))[0][0]
        floats=floating['bernstein'](grid).reshape(-1);values=np.asarray([float(x)/float(scale)*1e9 for x in co])
        cross_errors.append(float(np.max(np.abs(values-floats)/np.maximum(np.abs(values),1e-30))))
if max(cross_errors)>1e-8:raise ValueError('float cross-check failed')
report={'case_sha256':sha(CASE),'baseline_sha256':sha(BASE),'probe_sha256':sha(PROBE),'script_sha256':sha(Path(__file__)),
        'changed_cells':len(changed),'evaluated_cells':len(target),'whole_mesh_evaluated':all_mode,'moved_nodes':int(moved.sum()),'exact_nonpositive_coefficient_cells':nonpositive,
        'all_evaluated_cells_strictly_positive_coefficients':nonpositive==0,'worst_cell':worst,'minimum_coefficient_mm3':float(minimum)/float(scale)*1e9,
        'integer_grid_denominator_power_of_two':den.bit_length()-1,'floating_crosscheck_cells':len(sample),'max_relative_coefficient_difference':max(cross_errors),
        'unit_reflection_and_collapse_fixtures_passed':True,'qualification':'research_only_unqualified',
        'limitations':['integer arithmetic certifies signs for parsed binary64 coordinates, contingent on correct algorithm',
          'strictly positive determinant is not global element injectivity or pairwise nonintersection',
          'CAD fidelity and material applicability not certified', 'only evaluated cells checked']}
(OUT/('relaxed-load-count-exact-jacobian-whole.json' if all_mode else 'relaxed-load-count-exact-jacobian.json')).write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report,indent=2))
